//! Unified Transcription Engine & Serial SQLite Job Queue (Issue #12 / Spec #8).
//!
//! Coordinates:
//! - Bundled `silero-vad-v6.2` GGUF v3 + zero-redownload Handy & Hugging Face Hub model discovery
//! - Linux CPU (`AVX-512` / `AVX2`), `MemAvailable`, and Vulkan probing -> Class A / B / C tiers
//! - Post-recording dual-track `Mic`/`App` RMS + cross-correlation open-speaker bleed gating
//! - Local `transcribe-cpp` worker supervisor (`--cpu-only` default, scratch WAV paths on disk)
//! - VAD-silence-chunked (`< 25 MB`) Cloud STT APIs (`Groq Whisper`, `OpenAI Audio`, `Deepgram`)
//! - Strict serial SQLite `jobs` queue (`concurrency == 1`) yielding to active live recording

pub mod backends;
pub mod catalog;
pub mod dsp;
pub mod hardware;
pub mod native_ffi;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use tokio::sync::{Mutex as AsyncMutex, Notify};
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::media::{
    extract_scratch_and_waveform, probe_media_file, write_scratch_wav_16k, AudioTrackAssignment,
    AudioTrackRole, SCRATCH_SAMPLE_RATE_HZ,
};
use crate::models::{CaptureDetail, CaptureKind, TelemetrySnapshot};
use crate::search::rebuild_capture_fts;
use crate::service::VhService;
use crate::traits::{TranscriptionBackend, TranscriptionRequest};
use crate::transcript::interpolate_word_anchors;

pub use backends::{
    apply_linux_glibc_arena_tuning, trim_linux_glibc_arenas, CloudSttBackend, CloudSttConfig,
    LocalTranscribeCppBackend, RichTranscriptionOutput, WorkerJsonResponse, WorkerJsonSegment,
    WorkerJsonWord, WorkerSupervisorConfig, DEFAULT_CLOUD_MAX_CHUNK_BYTES,
};
pub use catalog::{
    compute_file_sha256_hex, compute_sha256_hex, curated_speech_model_catalog,
    detect_system_locale, discover_speech_models, download_speech_model,
    ensure_bundled_silero_vad_on_disk, verify_gguf_bytes, verify_gguf_header,
    DiscoveredSpeechModel, GgufHeaderInfo, ModelAvailability, ModelDownloadOptions,
    ModelDownloadProgress, ModelSearchDirs, SpeechModelCatalogEntry, SpeechModelRole,
    BUNDLED_SILERO_VAD_FILENAME, BUNDLED_SILERO_VAD_GGUF, BUNDLED_SILERO_VAD_ID,
    BUNDLED_SILERO_VAD_MANIFEST_JSON, DEFAULT_HF_BASE_URL,
};
pub use native_ffi::{
    discover_native_runtime_dir, ensure_native_runtime_installed, get_native_runtime_status,
    unload_warm_native_sessions, warm_native_asr_model, NativeRuntimeStatus,
};
pub use dsp::{
    align_app_words_to_diarizer_turns, coalesce_single_prose_blocks, coalesce_you_words_into_blocks,
    compute_merged_interval_union_ms, compute_rms, detect_speech_vad, encode_wav_16k_bytes,
    estimate_acoustic_diarizer_turns, finalize_speakers_and_blocks, find_vad_silence_chunks,
    gate_mic_acoustic_bleed, read_wav_16k_mono, AudioChunkSlice, BleedGateConfig, BleedGateResult,
    BleedWindowMetric, DiarizerTurn, RichTranscribedBlock, TimedWord, VadOptions, VadSpan,
};
pub use crate::traits::TranscriptionJobRequest;
pub use hardware::{
    probe_host_hardware, recommend_for_hardware, CloudSttProvider, HardwareProfile, HardwareTier,
    HardwareTierRecommendation,
};

pub const TRANSCRIPTION_JOB_KIND: &str = "transcription";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionBackendMode {
    LocalGguf,
    CloudStt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalComputeTarget {
    CpuOnly,
    Vulkan,
}

impl LocalComputeTarget {
    pub fn prefer_cpu_only(&self) -> bool {
        matches!(self, Self::CpuOnly)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionTargetSelection {
    pub backend_mode: TranscriptionBackendMode,
    pub local_model_id: String,
    pub compute_target: LocalComputeTarget,
    pub cloud_provider: CloudSttProvider,
    pub cloud_model: String,
    pub language_hint: Option<String>,
}

impl Default for TranscriptionTargetSelection {
    fn default() -> Self {
        Self {
            backend_mode: TranscriptionBackendMode::LocalGguf,
            local_model_id: "parakeet-ultra-Q8_0".into(),
            compute_target: LocalComputeTarget::CpuOnly,
            cloud_provider: CloudSttProvider::GroqWhisper,
            cloud_model: CloudSttProvider::GroqWhisper.default_model().into(),
            language_hint: None,
        }
    }
}

impl TranscriptionTargetSelection {
    pub fn display_model_label(&self) -> String {
        match self.backend_mode {
            TranscriptionBackendMode::LocalGguf => {
                let target = if self.compute_target.prefer_cpu_only() {
                    "CPU"
                } else {
                    "Vulkan"
                };
                format!("{} · Q8_0 ({target})", self.local_model_id)
            }
            TranscriptionBackendMode::CloudStt => {
                format!(
                    "{} · {}",
                    self.cloud_provider.display_label(),
                    self.cloud_model
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudProviderKeyStatus {
    pub provider: CloudSttProvider,
    pub label: String,
    pub secret_key_name: String,
    pub has_api_key: bool,
    pub default_model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionJobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl TranscriptionJobStatus {
    pub fn from_db_str(s: &str) -> Self {
        match s {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionJobSummary {
    pub id: String,
    pub workspace_id: Option<String>,
    pub capture_id: String,
    pub capture_title: String,
    pub status: TranscriptionJobStatus,
    pub backend_mode: TranscriptionBackendMode,
    pub model_label: String,
    pub prefer_cpu_only: bool,
    pub rtf_x: Option<f32>,
    pub peak_rss_mib: Option<u32>,
    pub error_message: Option<String>,
    pub attempts: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueTranscriptionInput {
    pub capture_id: String,
    pub mic_scratch_wav_path: Option<PathBuf>,
    pub app_scratch_wav_path: Option<PathBuf>,
    pub override_selection: Option<TranscriptionTargetSelection>,
    #[serde(default)]
    pub vocabulary_hints: Vec<String>,
    #[serde(default)]
    pub priority: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum JobProcessOutcome {
    EmptyQueue,
    YieldedToRecording,
    Processed {
        job: TranscriptionJobSummary,
        capture: CaptureDetail,
        telemetry: TelemetrySnapshot,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionEngineSnapshot {
    pub workspace_id: String,
    pub capture_id: Option<String>,
    pub hardware: HardwareTierRecommendation,
    pub models: Vec<DiscoveredSpeechModel>,
    pub workspace_default: TranscriptionTargetSelection,
    pub capture_override: Option<TranscriptionTargetSelection>,
    pub cloud_providers: Vec<CloudProviderKeyStatus>,
    pub jobs: Vec<TranscriptionJobSummary>,
    pub is_recording_active: bool,
    pub active_running_jobs: usize,
    pub telemetry: TelemetrySnapshot,
    pub runtime: NativeRuntimeStatus,
    pub detected_locale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LastTranscriptionTelemetry {
    pub active_model: String,
    pub cpu_rtf_label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedTranscriptionSettings {
    #[serde(default)]
    workspace_defaults: BTreeMap<String, TranscriptionTargetSelection>,
    #[serde(default)]
    capture_overrides: BTreeMap<String, TranscriptionTargetSelection>,
    #[serde(default)]
    last_telemetry: Option<LastTranscriptionTelemetry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredJobPayload {
    #[serde(default)]
    selection: Option<TranscriptionTargetSelection>,
    mic_scratch_wav_path: PathBuf,
    app_scratch_wav_path: Option<PathBuf>,
    #[serde(default)]
    vocabulary_hints: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredJobResult {
    model_label: String,
    rtf_x: f32,
    peak_rss_mib: u32,
    block_count: usize,
    chunk_count: usize,
    suppressed_bleed_windows: usize,
}

pub(crate) struct TranscriptionRuntimeState {
    pub(crate) serial_inference_lock: AsyncMutex<()>,
    pub(crate) active_inference_count: AtomicUsize,
    pub(crate) max_observed_concurrency: AtomicUsize,
    pub(crate) recording_active: AtomicBool,
    pub(crate) recording_notify: Notify,
    pub(crate) worker_config: RwLock<WorkerSupervisorConfig>,
    pub(crate) cloud_configs: RwLock<HashMap<CloudSttProvider, CloudSttConfig>>,
    pub(crate) custom_backend: RwLock<Option<Arc<dyn TranscriptionBackend>>>,
    pub(crate) hardware_override: RwLock<Option<HardwareProfile>>,
    pub(crate) model_dirs_override: RwLock<Option<ModelSearchDirs>>,
    pub(crate) download_options: RwLock<ModelDownloadOptions>,
    pub(crate) last_telemetry: RwLock<Option<LastTranscriptionTelemetry>>,
}

impl Default for TranscriptionRuntimeState {
    fn default() -> Self {
        let mut cloud = HashMap::new();
        for prov in CloudSttProvider::all() {
            cloud.insert(prov, CloudSttConfig::for_provider(prov));
        }
        Self {
            serial_inference_lock: AsyncMutex::new(()),
            active_inference_count: AtomicUsize::new(0),
            max_observed_concurrency: AtomicUsize::new(0),
            recording_active: AtomicBool::new(false),
            recording_notify: Notify::new(),
            worker_config: RwLock::new(WorkerSupervisorConfig::default()),
            cloud_configs: RwLock::new(cloud),
            custom_backend: RwLock::new(None),
            hardware_override: RwLock::new(None),
            model_dirs_override: RwLock::new(None),
            download_options: RwLock::new(ModelDownloadOptions::default()),
            last_telemetry: RwLock::new(None),
        }
    }
}

struct ActiveJobConcurrencyGuard<'a> {
    state: &'a TranscriptionRuntimeState,
}

impl<'a> ActiveJobConcurrencyGuard<'a> {
    fn enter(state: &'a TranscriptionRuntimeState) -> Self {
        let cur = state.active_inference_count.fetch_add(1, Ordering::SeqCst) + 1;
        state
            .max_observed_concurrency
            .fetch_max(cur, Ordering::SeqCst);
        Self { state }
    }
}

impl Drop for ActiveJobConcurrencyGuard<'_> {
    fn drop(&mut self) {
        self.state
            .active_inference_count
            .fetch_sub(1, Ordering::SeqCst);
    }
}

fn load_persisted_transcription_settings(
    conn: &Connection,
) -> VhResult<PersistedTranscriptionSettings> {
    let raw: Option<String> = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(json_str) = raw else {
        return Ok(PersistedTranscriptionSettings::default());
    };
    let root: serde_json::Value =
        serde_json::from_str(&json_str).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(sub) = root.get("transcription") {
        if let Ok(parsed) = serde_json::from_value::<PersistedTranscriptionSettings>(sub.clone()) {
            return Ok(parsed);
        }
    }
    Ok(PersistedTranscriptionSettings::default())
}

fn save_persisted_transcription_settings(
    conn: &Connection,
    settings: &PersistedTranscriptionSettings,
) -> VhResult<()> {
    let raw: Option<String> = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let mut root_map = raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(s).ok())
        .unwrap_or_default();
    root_map.insert("transcription".into(), serde_json::to_value(settings)?);
    let updated_json = serde_json::to_string(&serde_json::Value::Object(root_map))?;
    conn.execute(
        "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
        params![updated_json],
    )?;
    Ok(())
}

impl VhService {
    pub(crate) fn discover_worker_binary_from_env(&mut self) {
        let Ok(raw_bin) = std::env::var("VH_TRANSCRIBE_WORKER_BIN") else {
            return;
        };
        let trimmed = raw_bin.trim();
        if trimmed.is_empty() {
            return;
        }
        let path = PathBuf::from(trimmed);
        let is_exec = std::fs::metadata(&path)
            .map(|meta| {
                if !meta.is_file() {
                    return false;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    (meta.permissions().mode() & 0o111) != 0
                }
                #[cfg(not(unix))]
                {
                    true
                }
            })
            .unwrap_or(false);
        if is_exec {
            if let Ok(mut guard) = self.transcription_runtime.worker_config.write() {
                guard.executable = Some(path);
            }
        }
    }

    pub fn models_dir(&self) -> PathBuf {
        self.media_dir()
            .parent()
            .unwrap_or_else(|| self.config_dir())
            .join("models")
    }

    pub fn data_root_dir(&self) -> PathBuf {
        self.media_dir()
            .parent()
            .unwrap_or_else(|| self.config_dir())
            .to_path_buf()
    }

    /// Enables real local `libtranscribe.so` inference for desktop/production sessions.
    pub fn enable_native_local_asr(&self, require_real_local_asr: bool) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .worker_config
            .write()
            .map_err(|_| VhError::Concurrency("worker_config lock poisoned".into()))?;
        guard.prefer_native_ffi = true;
        guard.require_real_local_asr = require_real_local_asr;
        guard.app_data_root = Some(self.data_root_dir());
        Ok(())
    }

    pub async fn install_native_runtime(&self) -> VhResult<NativeRuntimeStatus> {
        ensure_native_runtime_installed(&self.data_root_dir()).await
    }

    pub async fn warmup_transcription_model(
        &self,
        workspace_id: &str,
    ) -> VhResult<NativeRuntimeStatus> {
        let data_root = self.data_root_dir();
        let Some(runtime_dir) = discover_native_runtime_dir(Some(&data_root)) else {
            return Ok(get_native_runtime_status(Some(&data_root)));
        };
        let sel = self.get_workspace_transcription_selection(workspace_id)?;
        let models = self.discover_models()?;
        let target = models
            .iter()
            .find(|m| m.id == sel.local_model_id && m.local_path.is_some())
            .or_else(|| {
                models
                    .iter()
                    .find(|m| m.role == SpeechModelRole::Asr && m.local_path.is_some())
            });
        let Some(found) = target else {
            return Ok(get_native_runtime_status(Some(&data_root)));
        };
        let model_path = PathBuf::from(found.local_path.as_ref().unwrap());
        let prefer_cpu = resolve_warmup_prefer_cpu(&sel);
        tokio::task::spawn_blocking(move || {
            warm_native_asr_model(&runtime_dir, &model_path, prefer_cpu)
        })
        .await
        .map_err(|e| VhError::Concurrency(format!("Model warmup task panicked: {e}")))?
    }

    pub(crate) fn latest_transcription_telemetry(&self) -> Option<LastTranscriptionTelemetry> {
        if let Ok(guard) = self.transcription_runtime.last_telemetry.read() {
            if guard.is_some() {
                return guard.clone();
            }
        }
        if let Ok(conn) = self.lock_conn() {
            if let Ok(persisted) = load_persisted_transcription_settings(&conn) {
                return persisted.last_telemetry;
            }
        }
        None
    }

    /// Signals whether live PipeWire audio recording is active.
    /// While `active == true`, the serial transcription queue yields immediately so heavy CPU
    /// GGUF inference never contends with real-time audio capture.
    pub fn set_recording_active(&self, active: bool) {
        self.transcription_runtime
            .recording_active
            .store(active, Ordering::SeqCst);
        if !active {
            self.transcription_runtime.recording_notify.notify_waiters();
        }
    }

    pub fn is_recording_active(&self) -> bool {
        self.transcription_runtime
            .recording_active
            .load(Ordering::SeqCst)
    }

    pub fn active_transcription_concurrency(&self) -> usize {
        self.transcription_runtime
            .active_inference_count
            .load(Ordering::SeqCst)
    }

    pub fn max_observed_transcription_concurrency(&self) -> usize {
        self.transcription_runtime
            .max_observed_concurrency
            .load(Ordering::SeqCst)
    }

    pub fn set_worker_supervisor_config(&self, config: WorkerSupervisorConfig) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .worker_config
            .write()
            .map_err(|_| VhError::Concurrency("worker_config lock poisoned".into()))?;
        *guard = config;
        Ok(())
    }

    pub fn set_cloud_stt_config(&self, config: CloudSttConfig) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .cloud_configs
            .write()
            .map_err(|_| VhError::Concurrency("cloud_configs lock poisoned".into()))?;
        guard.insert(config.provider, config);
        Ok(())
    }

    pub fn set_custom_transcription_backend(
        &self,
        backend: Option<Arc<dyn TranscriptionBackend>>,
    ) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .custom_backend
            .write()
            .map_err(|_| VhError::Concurrency("custom_backend lock poisoned".into()))?;
        *guard = backend;
        Ok(())
    }

    pub fn set_hardware_profile_override(&self, profile: Option<HardwareProfile>) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .hardware_override
            .write()
            .map_err(|_| VhError::Concurrency("hardware_override lock poisoned".into()))?;
        *guard = profile;
        Ok(())
    }

    pub fn set_model_search_dirs_override(&self, dirs: Option<ModelSearchDirs>) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .model_dirs_override
            .write()
            .map_err(|_| VhError::Concurrency("model_dirs_override lock poisoned".into()))?;
        *guard = dirs;
        Ok(())
    }

    pub fn set_model_download_options(&self, options: ModelDownloadOptions) -> VhResult<()> {
        let mut guard = self
            .transcription_runtime
            .download_options
            .write()
            .map_err(|_| VhError::Concurrency("download_options lock poisoned".into()))?;
        *guard = options;
        Ok(())
    }

    fn effective_model_search_dirs(&self) -> VhResult<ModelSearchDirs> {
        let guard = self
            .transcription_runtime
            .model_dirs_override
            .read()
            .map_err(|_| VhError::Concurrency("model_dirs_override lock poisoned".into()))?;
        if let Some(ref custom) = *guard {
            return Ok(custom.clone());
        }
        Ok(ModelSearchDirs::from_env_and_app_dir(self.models_dir()))
    }

    pub fn probe_hardware_tier(&self) -> VhResult<HardwareTierRecommendation> {
        let guard = self
            .transcription_runtime
            .hardware_override
            .read()
            .map_err(|_| VhError::Concurrency("hardware_override lock poisoned".into()))?;
        let profile = guard.clone().unwrap_or_else(probe_host_hardware);
        Ok(recommend_for_hardware(&profile))
    }

    pub fn discover_models(&self) -> VhResult<Vec<DiscoveredSpeechModel>> {
        let dirs = self.effective_model_search_dirs()?;
        discover_speech_models(
            dirs.handy_models_dir.as_deref(),
            dirs.hf_cache_dir.as_deref(),
            dirs.app_models_dir.as_deref(),
        )
    }

    pub async fn download_model_with_progress<F>(
        &self,
        model_id: &str,
        on_progress: F,
    ) -> VhResult<DiscoveredSpeechModel>
    where
        F: FnMut(ModelDownloadProgress) + Send,
    {
        let dirs = self.effective_model_search_dirs()?;
        let app_dir = dirs.app_models_dir.unwrap_or_else(|| self.models_dir());
        let opts = self
            .transcription_runtime
            .download_options
            .read()
            .map_err(|_| VhError::Concurrency("download_options lock poisoned".into()))?
            .clone();
        download_speech_model(model_id, &app_dir, &opts, on_progress).await
    }

    pub fn set_cloud_stt_api_key(
        &self,
        provider: CloudSttProvider,
        api_key: &str,
    ) -> VhResult<bool> {
        self.secret_store()
            .set_secret(provider.secret_key_name(), api_key)?;
        self.has_cloud_stt_api_key(provider)
    }

    pub fn clear_cloud_stt_api_key(&self, provider: CloudSttProvider) -> VhResult<bool> {
        self.secret_store()
            .delete_secret(provider.secret_key_name())?;
        self.has_cloud_stt_api_key(provider)
    }

    pub fn has_cloud_stt_api_key(&self, provider: CloudSttProvider) -> VhResult<bool> {
        Ok(self
            .secret_store()
            .get_secret(provider.secret_key_name())?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false))
    }

    pub fn list_cloud_stt_providers(&self) -> VhResult<Vec<CloudProviderKeyStatus>> {
        let mut out = Vec::with_capacity(3);
        for prov in CloudSttProvider::all() {
            out.push(CloudProviderKeyStatus {
                provider: prov,
                label: prov.display_label().to_string(),
                secret_key_name: prov.secret_key_name().to_string(),
                has_api_key: self.has_cloud_stt_api_key(prov)?,
                default_model: prov.default_model().to_string(),
            });
        }
        Ok(out)
    }

    pub fn get_workspace_transcription_selection(
        &self,
        workspace_id: &str,
    ) -> VhResult<TranscriptionTargetSelection> {
        let conn = self.lock_conn()?;
        let settings = load_persisted_transcription_settings(&conn)?;
        Ok(settings
            .workspace_defaults
            .get(workspace_id)
            .cloned()
            .unwrap_or_default())
    }

    pub fn set_workspace_transcription_selection(
        &self,
        workspace_id: &str,
        selection: TranscriptionTargetSelection,
    ) -> VhResult<TranscriptionTargetSelection> {
        let conn = self.lock_conn()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![workspace_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(VhError::NotFound(format!(
                "Workspace '{workspace_id}' not found"
            )));
        }
        let mut settings = load_persisted_transcription_settings(&conn)?;
        let prev = settings
            .workspace_defaults
            .get(workspace_id)
            .cloned()
            .unwrap_or_default();
        let native_target_changed = prev.compute_target != selection.compute_target
            || prev.local_model_id != selection.local_model_id;
        settings
            .workspace_defaults
            .insert(workspace_id.to_string(), selection.clone());
        save_persisted_transcription_settings(&conn, &settings)?;
        drop(conn);
        if native_target_changed {
            native_ffi::unload_warm_native_sessions();
        }
        Ok(selection)
    }

    pub fn get_capture_transcription_override(
        &self,
        capture_id: &str,
    ) -> VhResult<Option<TranscriptionTargetSelection>> {
        let conn = self.lock_conn()?;
        let settings = load_persisted_transcription_settings(&conn)?;
        Ok(settings.capture_overrides.get(capture_id).cloned())
    }

    pub fn set_capture_transcription_override(
        &self,
        capture_id: &str,
        selection: Option<TranscriptionTargetSelection>,
    ) -> VhResult<Option<TranscriptionTargetSelection>> {
        let conn = self.lock_conn()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM captures WHERE id = ?1",
            params![capture_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(VhError::NotFound(format!(
                "Capture '{capture_id}' not found"
            )));
        }
        let mut settings = load_persisted_transcription_settings(&conn)?;
        match selection {
            Some(ref sel) => {
                settings
                    .capture_overrides
                    .insert(capture_id.to_string(), sel.clone());
            }
            None => {
                settings.capture_overrides.remove(capture_id);
            }
        }
        save_persisted_transcription_settings(&conn, &settings)?;
        Ok(selection)
    }

    pub fn resolve_effective_transcription_selection(
        &self,
        workspace_id: &str,
        capture_id: &str,
    ) -> VhResult<TranscriptionTargetSelection> {
        let conn = self.lock_conn()?;
        let settings = load_persisted_transcription_settings(&conn)?;
        if let Some(cap_ovr) = settings.capture_overrides.get(capture_id) {
            return Ok(cap_ovr.clone());
        }
        if let Some(ws_def) = settings.workspace_defaults.get(workspace_id) {
            return Ok(ws_def.clone());
        }
        Ok(TranscriptionTargetSelection::default())
    }

    /// Enqueues a `Capture` into the SQLite `jobs` table for serial background transcription.
    pub fn enqueue_transcription_job(
        &self,
        input: EnqueueTranscriptionInput,
        now: DateTime<Utc>,
    ) -> VhResult<TranscriptionJobSummary> {
        let (workspace_id, capture_title, capture_kind_str, media_path): (
            String,
            String,
            String,
            Option<String>,
        ) = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT workspace_id, title, capture_kind, media_path FROM captures WHERE id = ?1",
                params![input.capture_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{}' not found", input.capture_id)))?
        };

        let capture_kind = capture_kind_str
            .parse::<CaptureKind>()
            .unwrap_or(CaptureKind::CaptureSingle);

        let selection = match input.override_selection {
            Some(sel) => sel,
            None => self.resolve_effective_transcription_selection(&workspace_id, &input.capture_id)?,
        };

        let (mic_wav, app_wav) = self.resolve_or_prepare_scratch_wavs(
            &input.capture_id,
            capture_kind,
            media_path.as_deref(),
            input.mic_scratch_wav_path,
            input.app_scratch_wav_path,
        )?;

        let merged_hints = {
            let conn = self.lock_conn()?;
            let active_terms =
                crate::memory::active_workspace_vocab_terms_in_conn(&conn, &workspace_id)?;
            merge_vocab_hints_preferring_canonical(&input.vocabulary_hints, &active_terms)
        };

        let payload = StoredJobPayload {
            selection: Some(selection.clone()),
            mic_scratch_wav_path: mic_wav,
            app_scratch_wav_path: app_wav,
            vocabulary_hints: merged_hints,
        };
        let payload_json = serde_json::to_string(&payload)?;

        let job_id = format!("job-{}", Uuid::new_v4());
        let ts = now.to_rfc3339();

        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO jobs
                (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?6, 0, ?7, ?7)",
            params![
                job_id,
                workspace_id,
                input.capture_id,
                TRANSCRIPTION_JOB_KIND,
                input.priority,
                payload_json,
                ts,
            ],
        )?;

        Ok(TranscriptionJobSummary {
            id: job_id,
            workspace_id: Some(workspace_id),
            capture_id: input.capture_id,
            capture_title,
            status: TranscriptionJobStatus::Queued,
            backend_mode: selection.backend_mode,
            model_label: selection.display_model_label(),
            prefer_cpu_only: selection.compute_target.prefer_cpu_only(),
            rtf_x: None,
            peak_rss_mib: None,
            error_message: None,
            attempts: 0,
            created_at: ts.clone(),
            updated_at: ts,
        })
    }

    fn resolve_or_prepare_scratch_wavs(
        &self,
        capture_id: &str,
        capture_kind: CaptureKind,
        media_path: Option<&str>,
        explicit_mic: Option<PathBuf>,
        explicit_app: Option<PathBuf>,
    ) -> VhResult<(PathBuf, Option<PathBuf>)> {
        if let Some(mic_path) = explicit_mic {
            return Ok((mic_path, explicit_app));
        }

        let default_mic = self.scratch_dir().join(format!("{capture_id}_mic_16k.wav"));
        let default_app = self.scratch_dir().join(format!("{capture_id}_app_16k.wav"));
        if default_mic.exists() {
            let app_opt = explicit_app.or_else(|| default_app.exists().then_some(default_app));
            return Ok((default_mic, app_opt));
        }

        if let Some(mp) = media_path {
            let p = Path::new(mp);
            if p.exists() {
                if let Ok(probed) = probe_media_file(p) {
                    let assigns: Vec<AudioTrackAssignment> = probed
                        .audio_tracks
                        .iter()
                        .map(|t| AudioTrackAssignment {
                            stream_index: t.stream_index,
                            role: if probed.audio_tracks.len() >= 2 {
                                t.suggested_role
                            } else {
                                AudioTrackRole::Mixed
                            },
                        })
                        .collect();
                    if let Ok(ext) = extract_scratch_and_waveform(
                        p,
                        self.scratch_dir(),
                        capture_id,
                        &probed.audio_tracks,
                        &assigns,
                    ) {
                        return Ok((ext.mic_scratch_wav_path, ext.app_scratch_wav_path));
                    }
                }
            }
        }

        // Deterministic starter/headless fallback WAV synthesis when media_path is absent
        let sr = SCRATCH_SAMPLE_RATE_HZ as usize;
        let mut mic_samples = vec![0.0_f32; sr * 2];
        for (i, sample) in mic_samples[sr / 5..sr + (sr * 3 / 5)].iter_mut().enumerate() {
            let t = i as f32 / (sr as f32);
            *sample = 0.32 * (2.0 * PI * 220.0 * t).sin();
        }
        write_scratch_wav_16k(&default_mic, &mic_samples)?;

        let app_opt = if capture_kind == CaptureKind::CaptureMeeting {
            let mut app_samples = vec![0.0_f32; sr * 2];
            for (i, sample) in app_samples[sr / 10..sr / 2].iter_mut().enumerate() {
                let t = i as f32 / (sr as f32);
                *sample = 0.30 * (2.0 * PI * 410.0 * t).sin();
            }
            write_scratch_wav_16k(&default_app, &app_samples)?;
            Some(default_app)
        } else {
            None
        };

        Ok((default_mic, app_opt))
    }

    pub fn list_transcription_jobs(
        &self,
        workspace_id: Option<&str>,
    ) -> VhResult<Vec<TranscriptionJobSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT j.id,
                    j.workspace_id,
                    j.capture_id,
                    COALESCE(c.title, 'Capture'),
                    j.status,
                    j.payload_json,
                    j.result_json,
                    j.error_message,
                    j.attempts,
                    j.created_at,
                    j.updated_at
             FROM jobs j
             LEFT JOIN captures c ON c.id = j.capture_id
             WHERE j.job_kind IN (?1, 'transcribe_capture')
               AND (?2 IS NULL OR j.workspace_id = ?2)
             ORDER BY j.created_at DESC, j.rowid DESC",
        )?;

        let rows = stmt.query_map(params![TRANSCRIPTION_JOB_KIND, workspace_id], |r| {
            let status_str: String = r.get(4)?;
            let payload_str: String = r.get(5)?;
            let result_str: Option<String> = r.get(6)?;
            let payload = serde_json::from_str::<StoredJobPayload>(&payload_str).ok();
            let res = result_str
                .as_deref()
                .and_then(|s| serde_json::from_str::<StoredJobResult>(s).ok());

            let sel_opt = payload.as_ref().and_then(|p| p.selection.as_ref());
            let backend_mode = sel_opt
                .map(|s| s.backend_mode)
                .unwrap_or(TranscriptionBackendMode::LocalGguf);
            let prefer_cpu_only = sel_opt
                .map(|s| s.compute_target.prefer_cpu_only())
                .unwrap_or(true);
            let model_label = res
                .as_ref()
                .map(|x| x.model_label.clone())
                .or_else(|| sel_opt.map(|s| s.display_model_label()))
                .unwrap_or_else(|| "parakeet-ultra-Q8_0 · Q8_0 (CPU)".into());

            Ok(TranscriptionJobSummary {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                capture_id: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                capture_title: r.get(3)?,
                status: TranscriptionJobStatus::from_db_str(&status_str),
                backend_mode,
                model_label,
                prefer_cpu_only,
                rtf_x: res.as_ref().map(|x| x.rtf_x),
                peak_rss_mib: res.as_ref().map(|x| x.peak_rss_mib),
                error_message: r.get(7)?,
                attempts: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(VhError::from)
    }

    /// Processes at most ONE queued transcription job under a strict async mutex (`concurrency == 1`),
    /// yielding immediately whenever `is_recording_active() == true`.
    pub async fn process_next_transcription_job(
        &self,
        now: DateTime<Utc>,
    ) -> VhResult<JobProcessOutcome> {
        if self.is_recording_active() {
            return Ok(JobProcessOutcome::YieldedToRecording);
        }

        let _serial_permit = self.transcription_runtime.serial_inference_lock.lock().await;

        // Re-check recording state after acquiring the serial inference lock
        if self.is_recording_active() {
            return Ok(JobProcessOutcome::YieldedToRecording);
        }

        let _concurrency_guard = ActiveJobConcurrencyGuard::enter(&self.transcription_runtime);

        // Claim the next valid queued job atomically in SQLite, marking any poison-pill
        // head jobs (deleted capture or corrupt payload_json) as failed so the queue never wedges.
        let claimed: Option<(String, String, String, CaptureKind, StoredJobPayload)> = {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;
            let ts = now.to_rfc3339();
            let mut claimed_job = None;

            loop {
                let next_row: Option<(String, Option<String>, Option<String>, String)> = tx
                    .query_row(
                        "SELECT id, workspace_id, capture_id, payload_json
                         FROM jobs
                         WHERE job_kind IN (?1, 'transcribe_capture') AND status = 'queued'
                         ORDER BY priority DESC, created_at ASC, rowid ASC
                         LIMIT 1",
                        params![TRANSCRIPTION_JOB_KIND],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()?;

                let Some((job_id, ws_opt, cap_opt, payload_json)) = next_row else {
                    break;
                };

                let capture_id = cap_opt.unwrap_or_default();
                let capture_row: Option<(String, String)> = if capture_id.is_empty() {
                    None
                } else {
                    tx.query_row(
                        "SELECT workspace_id, capture_kind FROM captures WHERE id = ?1",
                        params![capture_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?
                };

                let Some((workspace_id, kind_str)) = capture_row else {
                    let msg = format!(
                        "Capture '{capture_id}' referenced by job '{job_id}' not found"
                    );
                    tx.execute(
                        "UPDATE jobs
                         SET status = 'failed', attempts = attempts + 1, error_message = ?1, updated_at = ?2
                         WHERE id = ?3",
                        params![msg, ts, job_id],
                    )?;
                    continue;
                };

                let payload: StoredJobPayload = match serde_json::from_str(&payload_json) {
                    Ok(p) => p,
                    Err(err) => {
                        let msg = format!(
                            "Invalid payload_json for transcription job '{job_id}': {err}"
                        );
                        tx.execute(
                            "UPDATE jobs
                             SET status = 'failed', attempts = attempts + 1, error_message = ?1, updated_at = ?2
                             WHERE id = ?3",
                            params![msg, ts, job_id],
                        )?;
                        continue;
                    }
                };

                let ws_id = ws_opt.unwrap_or(workspace_id);
                let capture_kind = kind_str
                    .parse::<CaptureKind>()
                    .unwrap_or(CaptureKind::CaptureSingle);

                tx.execute(
                    "UPDATE jobs
                     SET status = 'running', attempts = attempts + 1, updated_at = ?1, error_message = NULL
                     WHERE id = ?2",
                    params![ts, job_id],
                )?;
                claimed_job = Some((job_id, ws_id, capture_id, capture_kind, payload));
                break;
            }

            tx.commit()?;
            claimed_job
        };

        let Some((job_id, workspace_id, capture_id, capture_kind, payload)) = claimed else {
            return Ok(JobProcessOutcome::EmptyQueue);
        };

        let effective_selection = match payload.selection {
            Some(sel) => sel,
            None => self.resolve_effective_transcription_selection(&workspace_id, &capture_id)?,
        };

        // Gather active Harness Memory vocabulary hints for this Workspace (#15)
        let vocab_hints = {
            let conn = self.lock_conn()?;
            let active_terms =
                crate::memory::active_workspace_vocab_terms_in_conn(&conn, &workspace_id)?;
            merge_vocab_hints_preferring_canonical(&payload.vocabulary_hints, &active_terms)
        };

        let prefer_cpu_only = effective_selection.compute_target.prefer_cpu_only();
        let req = TranscriptionRequest {
            capture_id: capture_id.clone(),
            capture_kind,
            mic_scratch_wav_path: payload.mic_scratch_wav_path.clone(),
            app_scratch_wav_path: payload.app_scratch_wav_path.clone(),
            model_id: match effective_selection.backend_mode {
                TranscriptionBackendMode::LocalGguf => effective_selection.local_model_id.clone(),
                TranscriptionBackendMode::CloudStt => effective_selection.cloud_model.clone(),
            },
            language_hint: effective_selection.language_hint.clone(),
            prefer_cpu_only,
            vocabulary_hints: vocab_hints.clone(),
        };

        let exec_res = self
            .execute_selected_backend(&effective_selection, &req, &vocab_hints)
            .await;

        let finished_ts = Utc::now().to_rfc3339();
        let rich = match exec_res {
            Ok(r) => r,
            Err(err) => {
                if let Ok(conn) = self.lock_conn() {
                    let _ = conn.execute(
                        "UPDATE jobs SET status = 'failed', error_message = ?1, updated_at = ?2 WHERE id = ?3",
                        params![err.to_string(), finished_ts, job_id],
                    );
                }
                return Err(err);
            }
        };

        // Persist speakers, transcript_blocks (`words_json`), FTS5 index, job status, and telemetry
        let rtf_prefix = telemetry_rtf_prefix(
            effective_selection.backend_mode,
            &rich.output.model_label,
        );
        let cpu_rtf_label = format!(
            "{rtf_prefix} {:.1}x RTF · {} MiB",
            rich.output.rtf_x, rich.output.peak_rss_mib
        );

        let last_telem = LastTranscriptionTelemetry {
            active_model: rich.output.model_label.clone(),
            cpu_rtf_label,
        };

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;

            tx.execute(
                "DELETE FROM transcript_blocks WHERE capture_id = ?1",
                params![capture_id],
            )?;
            tx.execute(
                "DELETE FROM speakers WHERE capture_id = ?1",
                params![capture_id],
            )?;

            let mut slot_to_speaker_id: HashMap<String, String> = HashMap::new();
            if capture_kind == CaptureKind::CaptureMeeting {
                for spk in &rich.output.speakers {
                    let spk_id = format!("spk-{}", Uuid::new_v4());
                    let talk_ms = spk.talk_ms.unwrap_or_else(|| {
                        rich.output
                            .blocks
                            .iter()
                            .filter(|b| b.speaker_slot_id.as_deref() == Some(spk.slot_id.as_str()))
                            .map(|b| (b.end_ms - b.start_ms).max(0))
                            .sum()
                    });
                    tx.execute(
                        "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            spk_id,
                            capture_id,
                            spk.slot_id,
                            spk.name,
                            i32::from(spk.is_self),
                            spk.color_var,
                            talk_ms,
                        ],
                    )?;
                    slot_to_speaker_id.insert(spk.slot_id.clone(), spk_id);
                }
            }

            for (idx, blk) in rich.output.blocks.iter().enumerate() {
                let blk_id = format!("blk-{}", Uuid::new_v4());
                let speaker_id = if capture_kind == CaptureKind::CaptureMeeting {
                    blk.speaker_slot_id
                        .as_ref()
                        .and_then(|slot| slot_to_speaker_id.get(slot))
                        .cloned()
                } else {
                    None
                };
                let words = rich
                    .rich_blocks
                    .get(idx)
                    .map(|rb| rb.words.clone())
                    .filter(|w| !w.is_empty())
                    .unwrap_or_else(|| {
                        interpolate_word_anchors(&blk.text, blk.start_ms, blk.end_ms)
                    });
                let words_json = serde_json::to_string(&words)?;

                tx.execute(
                    "INSERT INTO transcript_blocks
                        (id, capture_id, seq, start_ms, end_ms, speaker_id, text, words_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        blk_id,
                        capture_id,
                        idx as i64,
                        blk.start_ms,
                        blk.end_ms,
                        speaker_id,
                        blk.text,
                        words_json,
                    ],
                )?;
            }

            tx.execute(
                "UPDATE captures SET asr_model = ?1 WHERE id = ?2",
                params![rich.output.model_label, capture_id],
            )?;

            let job_result = StoredJobResult {
                model_label: rich.output.model_label.clone(),
                rtf_x: rich.output.rtf_x,
                peak_rss_mib: rich.output.peak_rss_mib,
                block_count: rich.output.blocks.len(),
                chunk_count: rich.chunk_count,
                suppressed_bleed_windows: rich.suppressed_bleed_windows,
            };
            let result_json = serde_json::to_string(&job_result)?;
            tx.execute(
                "UPDATE jobs SET status = 'succeeded', result_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![result_json, finished_ts, job_id],
            )?;

            let mut settings = load_persisted_transcription_settings(&tx)?;
            settings.last_telemetry = Some(last_telem.clone());
            save_persisted_transcription_settings(&tx, &settings)?;

            rebuild_capture_fts(&tx, &capture_id)?;
            tx.commit()?;
        }

        if let Ok(mut guard) = self.transcription_runtime.last_telemetry.write() {
            *guard = Some(last_telem);
        }

        // Optional non-fatal transcript analysis hook when explicitly enabled for Workspace
        if let Ok(tracking_settings) = self.get_tracking_settings(&workspace_id) {
            if tracking_settings.enabled && tracking_settings.auto_analyze_on_transcribe {
                if let Err(err) = self
                    .analyze_capture_transcript(&capture_id, true, now)
                    .await
                {
                    eprintln!(
                        "[vh-core] non-fatal auto_analyze_on_transcribe error for {capture_id}: {err}"
                    );
                }
            }
        }

        let capture = self.get_capture_detail(&capture_id, now)?;
        let telemetry = self.get_telemetry(&workspace_id, Some(&capture.asr_model))?;
        let jobs = self.list_transcription_jobs(Some(&workspace_id))?;
        let job = jobs
            .into_iter()
            .find(|j| j.id == job_id)
            .ok_or_else(|| VhError::NotFound(format!("Completed job '{job_id}' missing")))?;

        Ok(JobProcessOutcome::Processed {
            job,
            capture,
            telemetry,
        })
    }

    async fn execute_selected_backend(
        &self,
        selection: &TranscriptionTargetSelection,
        req: &TranscriptionRequest,
        vocab_hints: &[String],
    ) -> VhResult<RichTranscriptionOutput> {
        let custom_opt = self
            .transcription_runtime
            .custom_backend
            .read()
            .map_err(|_| VhError::Concurrency("custom_backend lock poisoned".into()))?
            .clone();

        if let Some(custom) = custom_opt {
            let out = custom.transcribe(req.clone()).await?;
            let rich_blocks: Vec<RichTranscribedBlock> = out
                .blocks
                .iter()
                .map(|b| RichTranscribedBlock {
                    start_ms: b.start_ms,
                    end_ms: b.end_ms,
                    speaker_slot_id: b.speaker_slot_id.clone(),
                    text: b.text.clone(),
                    words: interpolate_word_anchors(&b.text, b.start_ms, b.end_ms),
                })
                .collect();
            return Ok(RichTranscriptionOutput {
                output: out,
                rich_blocks,
                chunk_count: 1,
                suppressed_bleed_windows: 0,
            });
        }

        match selection.backend_mode {
            TranscriptionBackendMode::LocalGguf => {
                let worker_cfg = self
                    .transcription_runtime
                    .worker_config
                    .read()
                    .map_err(|_| VhError::Concurrency("worker_config lock poisoned".into()))?
                    .clone();
                let dirs = self.effective_model_search_dirs()?;
                let backend = LocalTranscribeCppBackend::new(worker_cfg, dirs);
                backend.transcribe_rich(req, vocab_hints).await
            }
            TranscriptionBackendMode::CloudStt => {
                let mut cloud_cfg = self
                    .transcription_runtime
                    .cloud_configs
                    .read()
                    .map_err(|_| VhError::Concurrency("cloud_configs lock poisoned".into()))?
                    .get(&selection.cloud_provider)
                    .cloned()
                    .unwrap_or_else(|| CloudSttConfig::for_provider(selection.cloud_provider));
                if !selection.cloud_model.trim().is_empty() {
                    cloud_cfg.model = selection.cloud_model.trim().to_string();
                }
                let backend = CloudSttBackend::new(cloud_cfg, self.secret_store().clone());
                backend.transcribe_rich(req, vocab_hints).await
            }
        }
    }

    /// Processes queued transcription jobs serially until the queue is empty or recording becomes active.
    pub async fn drain_transcription_queue(
        &self,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<JobProcessOutcome>> {
        let mut outcomes = Vec::new();
        loop {
            let step = self.process_next_transcription_job(now).await?;
            match step {
                JobProcessOutcome::EmptyQueue => break,
                JobProcessOutcome::YieldedToRecording => {
                    outcomes.push(JobProcessOutcome::YieldedToRecording);
                    break;
                }
                processed @ JobProcessOutcome::Processed { .. } => {
                    outcomes.push(processed);
                }
            }
        }
        Ok(outcomes)
    }

    /// Background queue runner that yields asynchronously while `is_recording_active() == true`,
    /// waking automatically when `set_recording_active(false)` is signaled and draining all queued jobs.
    pub async fn wait_until_recording_stops_and_drain(
        &self,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<JobProcessOutcome>> {
        let mut outcomes = Vec::new();
        loop {
            while self.is_recording_active() {
                let notified = self.transcription_runtime.recording_notify.notified();
                if !self.is_recording_active() {
                    break;
                }
                notified.await;
            }

            let step = self.process_next_transcription_job(now).await?;
            match step {
                JobProcessOutcome::EmptyQueue => break,
                JobProcessOutcome::YieldedToRecording => continue,
                processed @ JobProcessOutcome::Processed { .. } => {
                    outcomes.push(processed);
                }
            }
        }
        Ok(outcomes)
    }

    pub fn get_transcription_engine_snapshot(
        &self,
        workspace_id: &str,
        capture_id: Option<&str>,
    ) -> VhResult<TranscriptionEngineSnapshot> {
        let hardware = self.probe_hardware_tier()?;
        let models = self.discover_models()?;
        let workspace_default = self.get_workspace_transcription_selection(workspace_id)?;
        let capture_override = match capture_id {
            Some(cid) if !cid.trim().is_empty() => self.get_capture_transcription_override(cid)?,
            _ => None,
        };
        let cloud_providers = self.list_cloud_stt_providers()?;
        let jobs = self.list_transcription_jobs(Some(workspace_id))?;
        let is_recording_active = self.is_recording_active();
        let active_running_jobs = self.active_transcription_concurrency();
        let telemetry = self.get_telemetry(workspace_id, None)?;
        let runtime = get_native_runtime_status(Some(&self.data_root_dir()));
        let detected_locale = detect_system_locale();

        Ok(TranscriptionEngineSnapshot {
            workspace_id: workspace_id.to_string(),
            capture_id: capture_id.map(str::to_string),
            hardware,
            models,
            workspace_default,
            capture_override,
            cloud_providers,
            jobs,
            is_recording_active,
            active_running_jobs,
            telemetry,
            runtime,
            detected_locale,
        })
    }
}

fn merge_vocab_hints_preferring_canonical(
    explicit_hints: &[String],
    active_canonical_terms: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in explicit_hints {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Upgrade casing if an active Harness Memory canonical term matches case-insensitively
        let resolved = active_canonical_terms
            .iter()
            .find(|c| c.trim().eq_ignore_ascii_case(trimmed))
            .map(|c| c.trim())
            .unwrap_or(trimmed);
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(resolved)) {
            out.push(resolved.to_string());
        }
    }
    for canon in active_canonical_terms {
        let trimmed = canon.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_string());
        }
    }
    out.truncate(64);
    out
}

fn resolve_warmup_prefer_cpu(selection: &TranscriptionTargetSelection) -> bool {
    selection.compute_target.prefer_cpu_only()
}

fn telemetry_rtf_prefix(
    backend_mode: TranscriptionBackendMode,
    model_label: &str,
) -> &'static str {
    match backend_mode {
        TranscriptionBackendMode::LocalGguf => {
            if model_label.to_ascii_lowercase().contains("vulkan") {
                "Vulkan"
            } else {
                "CPU"
            }
        }
        TranscriptionBackendMode::CloudStt => "Cloud",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use chrono::TimeZone;
    use std::sync::Mutex;
    use tempfile::TempDir;

    use crate::models::{Area, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput};
    use crate::traits::TranscriptionOutput;

    struct RecordingMockBackend {
        seen_prefer_cpu: Mutex<Vec<bool>>,
        returned_model_label: String,
    }

    #[async_trait]
    impl TranscriptionBackend for RecordingMockBackend {
        fn backend_id(&self) -> &str {
            "mock_local_backend"
        }

        async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput> {
            self.seen_prefer_cpu
                .lock()
                .unwrap()
                .push(request.prefer_cpu_only);
            Ok(TranscriptionOutput {
                model_label: self.returned_model_label.clone(),
                rtf_x: 24.5,
                peak_rss_mib: 512,
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 1_000,
                    speaker_slot_id: None,
                    text: "Mock transcript line".into(),
                }],
            })
        }
    }

    fn open_test_service() -> (TempDir, VhService) {
        let tmp = TempDir::new().unwrap();
        let svc = VhService::open(tmp.path().join("vh.db"), tmp.path().join("cfg")).unwrap();
        (tmp, svc)
    }

    fn make_single_capture(svc: &VhService, workspace_id: &str, title: &str, now: DateTime<Utc>) -> CaptureDetail {
        svc.create_capture(
            NewCaptureInput {
                workspace_id: workspace_id.to_string(),
                title: title.to_string(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Test Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 2_000,
                waveform_peaks_20hz: vec![20, 40],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: None,
            },
            now,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn warmup_and_selection_honor_explicit_cpu_only_even_on_vulkan_hardware() {
        let (_tmp, svc) = open_test_service();
        let now = Utc.with_ymd_and_hms(2026, 4, 10, 9, 0, 0).unwrap();
        let ws = svc.create_workspace("CPU Only Test", now).unwrap();

        svc.set_hardware_profile_override(Some(HardwareProfile {
            cpu_model: "Test AVX-512 CPU".into(),
            logical_cores: 16,
            available_ram_mib: 32_768,
            total_ram_mib: 65_536,
            has_avx2: true,
            has_avx512: true,
            has_vulkan: true,
            vulkan_device_name: Some("AMD Radeon (Vulkan)".into()),
            has_metal: false,
        }))
        .unwrap();

        let cpu_sel = TranscriptionTargetSelection {
            compute_target: LocalComputeTarget::CpuOnly,
            ..TranscriptionTargetSelection::default()
        };
        let vulkan_sel = TranscriptionTargetSelection {
            compute_target: LocalComputeTarget::Vulkan,
            ..TranscriptionTargetSelection::default()
        };

        assert!(resolve_warmup_prefer_cpu(&cpu_sel));
        assert!(!resolve_warmup_prefer_cpu(&vulkan_sel));

        svc.set_workspace_transcription_selection(&ws.id, cpu_sel)
            .unwrap();
        let cap = make_single_capture(&svc, &ws.id, "CPU Forced Note", now);

        let backend = Arc::new(RecordingMockBackend {
            seen_prefer_cpu: Mutex::new(Vec::new()),
            returned_model_label: "parakeet-ultra-Q8_0 · Q8_0 (CPU)".into(),
        });
        svc.set_custom_transcription_backend(Some(backend.clone()))
            .unwrap();

        svc.enqueue_transcription_job(
            EnqueueTranscriptionInput {
                capture_id: cap.id.clone(),
                ..Default::default()
            },
            now,
        )
        .unwrap();

        let outcome = svc.process_next_transcription_job(now).await.unwrap();
        assert!(matches!(outcome, JobProcessOutcome::Processed { .. }));
        assert_eq!(*backend.seen_prefer_cpu.lock().unwrap(), vec![true]);
    }

    #[tokio::test]
    async fn poison_pill_missing_capture_and_corrupt_payload_fail_cleanly_without_wedging_queue() {
        let (_tmp, svc) = open_test_service();
        let now = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let ws = svc.create_workspace("Queue Hygiene", now).unwrap();

        let corrupt_cap = make_single_capture(&svc, &ws.id, "Corrupt Payload Capture", now);
        let valid_cap = make_single_capture(&svc, &ws.id, "Valid Capture", now);

        let t0 = (now - chrono::Duration::seconds(20)).to_rfc3339();
        let t1 = (now - chrono::Duration::seconds(10)).to_rfc3339();

        // Insert two poison-pill jobs ahead of the valid capture job:
        // 1) missing capture (capture_id IS NULL)
        // 2) corrupt payload_json that fails StoredJobPayload deserialization
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "INSERT INTO jobs
                    (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-poison-missing', ?1, NULL, ?2, 'queued', 100, '{}', 0, ?3, ?3)",
                params![ws.id, TRANSCRIPTION_JOB_KIND, t0],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO jobs
                    (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-poison-corrupt', ?1, ?2, ?3, 'queued', 50, '{not-json', 0, ?4, ?4)",
                params![ws.id, corrupt_cap.id, TRANSCRIPTION_JOB_KIND, t1],
            )
            .unwrap();
        }

        let valid_job = svc
            .enqueue_transcription_job(
                EnqueueTranscriptionInput {
                    capture_id: valid_cap.id.clone(),
                    priority: 0,
                    ..Default::default()
                },
                now,
            )
            .unwrap();

        let outcome = svc.process_next_transcription_job(now).await.unwrap();
        let JobProcessOutcome::Processed { job, capture, .. } = outcome else {
            panic!("Expected valid queued job to run after skipping poison pills");
        };
        assert_eq!(job.id, valid_job.id);
        assert_eq!(job.status, TranscriptionJobStatus::Succeeded);
        assert_eq!(capture.id, valid_cap.id);

        let all_jobs = svc.list_transcription_jobs(Some(&ws.id)).unwrap();
        let missing = all_jobs
            .iter()
            .find(|j| j.id == "job-poison-missing")
            .expect("missing-capture poison job present");
        assert_eq!(missing.status, TranscriptionJobStatus::Failed);
        assert!(missing
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("not found"));

        let corrupt = all_jobs
            .iter()
            .find(|j| j.id == "job-poison-corrupt")
            .expect("corrupt-payload poison job present");
        assert_eq!(corrupt.status, TranscriptionJobStatus::Failed);
        assert!(corrupt
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("Invalid payload_json"));

        // A lone poison-pill job is also marked failed and drains cleanly to EmptyQueue.
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "INSERT INTO jobs
                    (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-poison-lone', ?1, NULL, ?2, 'queued', 0, '{}', 0, ?3, ?3)",
                params![ws.id, TRANSCRIPTION_JOB_KIND, now.to_rfc3339()],
            )
            .unwrap();
        }
        assert_eq!(
            svc.process_next_transcription_job(now).await.unwrap(),
            JobProcessOutcome::EmptyQueue
        );
        let lone = svc
            .list_transcription_jobs(Some(&ws.id))
            .unwrap()
            .into_iter()
            .find(|j| j.id == "job-poison-lone")
            .expect("lone poison job present");
        assert_eq!(lone.status, TranscriptionJobStatus::Failed);
    }

    #[tokio::test]
    async fn telemetry_rtf_prefix_uses_executed_backend_label_on_vulkan_fallback() {
        assert_eq!(
            telemetry_rtf_prefix(
                TranscriptionBackendMode::LocalGguf,
                "parakeet-ultra-Q8_0 · Q8_0 (Vulkan0)"
            ),
            "Vulkan"
        );
        assert_eq!(
            telemetry_rtf_prefix(
                TranscriptionBackendMode::LocalGguf,
                "parakeet-ultra-Q8_0 · Q8_0 (CPU)"
            ),
            "CPU"
        );
        assert_eq!(
            telemetry_rtf_prefix(TranscriptionBackendMode::CloudStt, "Groq Whisper · whisper"),
            "Cloud"
        );

        let (_tmp, svc) = open_test_service();
        let now = Utc.with_ymd_and_hms(2026, 4, 10, 11, 0, 0).unwrap();
        let ws = svc.create_workspace("Telemetry Fallback", now).unwrap();

        svc.set_workspace_transcription_selection(
            &ws.id,
            TranscriptionTargetSelection {
                compute_target: LocalComputeTarget::Vulkan,
                ..TranscriptionTargetSelection::default()
            },
        )
        .unwrap();

        let cap = make_single_capture(&svc, &ws.id, "Vulkan Fallback Note", now);
        svc.set_custom_transcription_backend(Some(Arc::new(RecordingMockBackend {
            seen_prefer_cpu: Mutex::new(Vec::new()),
            returned_model_label: "parakeet-ultra-Q8_0 · Q8_0 (CPU)".into(),
        })))
        .unwrap();

        svc.enqueue_transcription_job(
            EnqueueTranscriptionInput {
                capture_id: cap.id,
                ..Default::default()
            },
            now,
        )
        .unwrap();

        let outcome = svc.process_next_transcription_job(now).await.unwrap();
        let JobProcessOutcome::Processed { telemetry, .. } = outcome else {
            panic!("Expected Processed outcome");
        };
        assert_eq!(telemetry.cpu_rtf_label, "CPU 24.5x RTF · 512 MiB");
    }
}
