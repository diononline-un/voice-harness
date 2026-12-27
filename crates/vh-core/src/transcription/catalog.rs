//! Bundled `silero-vad-v6.2` GGUF v3 asset, zero-redownload model scanner for
//! `~/.local/share/com.pais.handy/models/` and `~/.cache/huggingface/hub/`,
//! GGUF header verification, and async HTTP `Range`-resumable Hugging Face model downloader.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration as StdDuration, Instant};
use tokio::io::AsyncWriteExt;

use crate::error::{VhError, VhResult};

pub const GGUF_MAGIC: &[u8; 4] = b"GGUF";
pub const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";

pub const BUNDLED_SILERO_VAD_ID: &str = "silero-vad-v6.2";
pub const BUNDLED_SILERO_VAD_FILENAME: &str = "silero-vad-v6.2.gguf";
pub const BUNDLED_SILERO_VAD_GGUF: &[u8] = include_bytes!("../../assets/silero-vad-v6.2.gguf");
pub const BUNDLED_SILERO_VAD_MANIFEST_JSON: &str =
    include_str!("../../assets/silero-vad-v6.2-manifest.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechModelRole {
    Asr,
    Diarize,
    Vad,
}

impl SpeechModelRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asr => "asr",
            Self::Diarize => "diarize",
            Self::Vad => "vad",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAvailability {
    Bundled,
    ReadySharedHandy,
    ReadySharedHf,
    ReadyDownloaded,
    Downloadable,
}

impl ModelAvailability {
    pub fn is_ready(&self) -> bool {
        !matches!(self, Self::Downloadable)
    }

    pub fn ui_label(&self) -> &'static str {
        match self {
            Self::Bundled => "Ready · Bundled",
            Self::ReadySharedHandy | Self::ReadySharedHf => "Ready · Shared cache",
            Self::ReadyDownloaded => "Ready · Local",
            Self::Downloadable => "Download",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufHeaderInfo {
    pub version: u32,
    pub tensor_count: u64,
    pub metadata_kv_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechModelCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub role: SpeechModelRole,
    pub quantization: String,
    pub filename: String,
    pub aliases: Vec<String>,
    pub size_mib: f32,
    pub license: String,
    pub supports_word_timestamps: bool,
    pub hf_repo: String,
    pub hf_revision: String,
    pub expected_sha256: Option<String>,
    pub bundled: bool,
}

impl SpeechModelCatalogEntry {
    pub fn resolve_url(&self, base_url: &str) -> String {
        let base = base_url.trim_end_matches('/');
        format!(
            "{base}/{}/resolve/{}/{}",
            self.hf_repo, self.hf_revision, self.filename
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSpeechModel {
    pub id: String,
    pub display_name: String,
    pub role: SpeechModelRole,
    pub quantization: String,
    pub filename: String,
    pub size_mib: f32,
    pub license: String,
    pub supports_word_timestamps: bool,
    pub hf_repo: String,
    pub hf_revision: String,
    pub download_url: String,
    pub expected_sha256: Option<String>,
    pub availability: ModelAvailability,
    pub availability_label: String,
    pub local_path: Option<String>,
    pub gguf_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadOptions {
    pub base_url: String,
    pub expected_sha256: Option<String>,
}

impl Default for ModelDownloadOptions {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_HF_BASE_URL.to_string(),
            expected_sha256: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelSearchDirs {
    pub handy_models_dir: Option<PathBuf>,
    pub hf_cache_dir: Option<PathBuf>,
    pub app_models_dir: Option<PathBuf>,
}

impl ModelSearchDirs {
    pub fn from_env_and_app_dir(app_models_dir: PathBuf) -> Self {
        let home = env::var("HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let xdg_data = env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")));

        let handy_models_dir = xdg_data.map(|d| d.join("com.pais.handy").join("models"));

        let hf_cache_dir = env::var("HF_HUB_CACHE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env::var("HF_HOME")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(|p| PathBuf::from(p).join("hub"))
            })
            .or_else(|| {
                home.as_ref()
                    .map(|h| h.join(".cache").join("huggingface").join("hub"))
            });

        Self {
            handy_models_dir,
            hf_cache_dir,
            app_models_dir: Some(app_models_dir),
        }
    }
}

/// Verifies a GGUF v2/v3 header in-memory (`"GGUF"` magic bytes + version + counts).
pub fn verify_gguf_bytes(bytes: &[u8]) -> VhResult<GgufHeaderInfo> {
    if bytes.len() < 24 {
        return Err(VhError::Validation(format!(
            "Invalid GGUF header: expected at least 24 bytes, got {}",
            bytes.len()
        )));
    }
    if &bytes[0..4] != GGUF_MAGIC {
        return Err(VhError::Validation(
            "Invalid GGUF file: missing 'GGUF' magic header bytes".into(),
        ));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if !matches!(version, 2 | 3) {
        return Err(VhError::Validation(format!(
            "Unsupported GGUF version {version}; expected v2 or v3"
        )));
    }
    let tensor_count = u64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    let metadata_kv_count = u64::from_le_bytes([
        bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
    ]);
    Ok(GgufHeaderInfo {
        version,
        tensor_count,
        metadata_kv_count,
    })
}

/// Opens `path` read-only and verifies the first 24 bytes carry a valid GGUF v2/v3 header.
pub fn verify_gguf_header(path: &Path) -> VhResult<GgufHeaderInfo> {
    let mut f = File::open(path)?;
    let mut header = [0_u8; 24];
    let n = f.read(&mut header)?;
    verify_gguf_bytes(&header[..n])
}

/// Materializes the bundled `silero-vad-v6.2.gguf` resource into `app_models_dir` if missing,
/// guaranteeing 100% offline VAD availability on first launch before any ASR download.
pub fn ensure_bundled_silero_vad_on_disk(app_models_dir: &Path) -> VhResult<PathBuf> {
    let header = verify_gguf_bytes(BUNDLED_SILERO_VAD_GGUF)?;
    debug_assert_eq!(header.version, 3);
    fs::create_dir_all(app_models_dir)?;
    let dest = app_models_dir.join(BUNDLED_SILERO_VAD_FILENAME);
    if !dest.exists() || verify_gguf_header(&dest).is_err() {
        fs::write(&dest, BUNDLED_SILERO_VAD_GGUF)?;
    }
    Ok(dest)
}

/// Curated E1 speech model catalog aligned with `handy-models` `0.5.0` and `transcribe-cpp` `0.6.0`.
/// Uses direct Hugging Face resolve URLs (`huggingface.co/handy-computer/*-gguf`) exclusively —
/// never `blob.handy.computer`.
pub fn curated_speech_model_catalog() -> Vec<SpeechModelCatalogEntry> {
    let bundled_sha = compute_sha256_hex(BUNDLED_SILERO_VAD_GGUF);
    vec![
        SpeechModelCatalogEntry {
            id: BUNDLED_SILERO_VAD_ID.into(),
            display_name: "Silero VAD v6.2".into(),
            role: SpeechModelRole::Vad,
            quantization: "F32".into(),
            filename: "silero-vad-v6.2-F32.gguf".into(),
            aliases: vec![BUNDLED_SILERO_VAD_FILENAME.into()],
            size_mib: 1.2,
            license: "MIT".into(),
            supports_word_timestamps: false,
            hf_repo: "handy-computer/silero-vad-v6.2-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: Some(bundled_sha),
            bundled: true,
        },
        SpeechModelCatalogEntry {
            id: "parakeet-ultra-Q8_0".into(),
            display_name: "Parakeet Ultra".into(),
            role: SpeechModelRole::Asr,
            quantization: "Q8_0".into(),
            filename: "parakeet-ultra-Q8_0.gguf".into(),
            aliases: vec!["parakeet-ultra.gguf".into()],
            size_mib: 706.1,
            license: "CC-BY-4.0".into(),
            supports_word_timestamps: true,
            hf_repo: "handy-computer/parakeet-ultra-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "cohere-transcribe-2.0-nano".into(),
            display_name: "Cohere Transcribe 2.0 Nano".into(),
            role: SpeechModelRole::Asr,
            quantization: "Q8_0".into(),
            filename: "cohere-transcribe-2.0-nano-Q8_0.gguf".into(),
            aliases: vec!["cohere-transcribe-2.0-nano.gguf".into()],
            size_mib: 503.3,
            license: "Apache-2.0".into(),
            supports_word_timestamps: true,
            hf_repo: "handy-computer/cohere-transcribe-2.0-nano-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "cohere-transcribe-2.0".into(),
            display_name: "Cohere Transcribe 2.0".into(),
            role: SpeechModelRole::Asr,
            quantization: "Q8_0".into(),
            filename: "cohere-transcribe-2.0-Q8_0.gguf".into(),
            aliases: vec!["cohere-transcribe-2.0.gguf".into()],
            size_mib: 2243.4,
            license: "Apache-2.0".into(),
            supports_word_timestamps: true,
            hf_repo: "handy-computer/cohere-transcribe-2.0-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "parakeet-primeline".into(),
            display_name: "Parakeet Primeline (DE+)".into(),
            role: SpeechModelRole::Asr,
            quantization: "Q8_0".into(),
            filename: "parakeet-primeline-Q8_0.gguf".into(),
            aliases: vec!["parakeet-primeline.gguf".into()],
            size_mib: 706.1,
            license: "CC-BY-4.0".into(),
            supports_word_timestamps: true,
            hf_repo: "handy-computer/parakeet-primeline-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "Nemotron-3-Diarization".into(),
            display_name: "Nemotron 3 Diarization (8spk)".into(),
            role: SpeechModelRole::Diarize,
            quantization: "Q8_0".into(),
            filename: "Nemotron-3-Diarization-Q8_0.gguf".into(),
            aliases: vec!["Nemotron-3-Diarization.gguf".into()],
            size_mib: 109.0,
            license: "OpenMDW-1.1".into(),
            supports_word_timestamps: false,
            hf_repo: "handy-computer/Nemotron-3-Diarization-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "diar_streaming_sortformer_4spk-v2.1".into(),
            display_name: "Sortformer Diarizer 4spk v2.1 (Legacy)".into(),
            role: SpeechModelRole::Diarize,
            quantization: "Q8_0".into(),
            filename: "diar_streaming_sortformer_4spk-v2.1-Q8_0.gguf".into(),
            aliases: vec!["diar_streaming_sortformer_4spk-v2.1.gguf".into()],
            size_mib: 139.0,
            license: "NVIDIA Open Model".into(),
            supports_word_timestamps: false,
            hf_repo: "handy-computer/diar_streaming_sortformer_4spk-v2.1-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
        SpeechModelCatalogEntry {
            id: "whisper-large-v3-turbo".into(),
            display_name: "Whisper Large v3 Turbo".into(),
            role: SpeechModelRole::Asr,
            quantization: "Q8_0".into(),
            filename: "whisper-large-v3-turbo-Q8_0.gguf".into(),
            aliases: vec!["whisper-large-v3-turbo.gguf".into()],
            size_mib: 845.3,
            license: "MIT".into(),
            supports_word_timestamps: false,
            hf_repo: "handy-computer/whisper-large-v3-turbo-gguf".into(),
            hf_revision: "main".into(),
            expected_sha256: None,
            bundled: false,
        },
    ]
}

/// Detects the user's primary BCP-47 short language code (e.g. `"de"`, `"en"`, `"fr"`)
/// from standard Linux locale environment variables.
pub fn detect_system_locale() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(raw) = env::var(key) {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("C")
                || trimmed.eq_ignore_ascii_case("POSIX")
            {
                continue;
            }
            let code = trimmed
                .split(['_', '-', '.'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()) {
                return code;
            }
        }
    }
    "en".to_string()
}

fn find_valid_gguf_in_flat_dir(
    dir: &Path,
    primary_filename: &str,
    aliases: &[String],
) -> Option<(PathBuf, GgufHeaderInfo)> {
    if !dir.is_dir() {
        return None;
    }
    let candidates = std::iter::once(primary_filename)
        .chain(aliases.iter().map(String::as_str));
    for name in candidates {
        let candidate = dir.join(name);
        if candidate.is_file() {
            if let Ok(hdr) = verify_gguf_header(&candidate) {
                return Some((candidate, hdr));
            }
        }
    }
    None
}

fn find_valid_gguf_in_hf_cache(
    hf_cache_dir: &Path,
    hf_repo: &str,
    primary_filename: &str,
    aliases: &[String],
) -> Option<(PathBuf, GgufHeaderInfo)> {
    if !hf_cache_dir.is_dir() {
        return None;
    }
    let repo_dir_name = format!("models--{}", hf_repo.replace('/', "--"));
    let repo_root = hf_cache_dir.join(repo_dir_name);
    let snapshots_dir = repo_root.join("snapshots");
    if !snapshots_dir.is_dir() {
        return None;
    }

    // 1. Check pinned `refs/main` snapshot commit first if present
    let refs_main = repo_root.join("refs").join("main");
    if let Ok(rev) = fs::read_to_string(&refs_main) {
        let rev_trimmed = rev.trim();
        if !rev_trimmed.is_empty() {
            let snap_dir = snapshots_dir.join(rev_trimmed);
            if let Some(found) = find_valid_gguf_in_flat_dir(&snap_dir, primary_filename, aliases) {
                return Some(found);
            }
        }
    }

    // 2. Scan any existing snapshot directory in deterministic sorted order
    let mut snap_entries: Vec<PathBuf> = fs::read_dir(&snapshots_dir)
        .ok()?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_dir())
        .collect();
    snap_entries.sort();

    for snap_dir in snap_entries {
        if let Some(found) = find_valid_gguf_in_flat_dir(&snap_dir, primary_filename, aliases) {
            return Some(found);
        }
    }

    None
}

/// Scans `~/.local/share/com.pais.handy/models/` (strictly read-only!),
/// `~/.cache/huggingface/hub/` (zero-copy HF Hub snapshots), and `app_models_dir`
/// while reporting bundled `silero-vad-v6.2` out-of-the-box.
pub fn discover_speech_models(
    handy_models_dir: Option<&Path>,
    hf_cache_dir: Option<&Path>,
    app_models_dir: Option<&Path>,
) -> VhResult<Vec<DiscoveredSpeechModel>> {
    let catalog = curated_speech_model_catalog();
    let mut matched_paths: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::with_capacity(catalog.len());

    for entry in catalog {
        let download_url = entry.resolve_url(DEFAULT_HF_BASE_URL);
        debug_assert!(!download_url.contains("blob.handy.computer"));

        if entry.bundled {
            let bundled_hdr = verify_gguf_bytes(BUNDLED_SILERO_VAD_GGUF)?;
            let local_path = app_models_dir
                .and_then(|dir| {
                    find_valid_gguf_in_flat_dir(dir, &entry.filename, &entry.aliases)
                        .map(|(p, _)| p)
                })
                .map(|p| p.to_string_lossy().into_owned());
            if let Some(ref lp) = local_path {
                matched_paths.insert(PathBuf::from(lp));
            }
            let availability = ModelAvailability::Bundled;
            out.push(DiscoveredSpeechModel {
                id: entry.id,
                display_name: entry.display_name,
                role: entry.role,
                quantization: entry.quantization,
                filename: entry.filename,
                size_mib: entry.size_mib,
                license: entry.license,
                supports_word_timestamps: entry.supports_word_timestamps,
                hf_repo: entry.hf_repo,
                hf_revision: entry.hf_revision,
                download_url,
                expected_sha256: entry.expected_sha256,
                availability,
                availability_label: availability.ui_label().to_string(),
                local_path,
                gguf_version: Some(bundled_hdr.version),
            });
            continue;
        }

        // Priority 1: Hugging Face Hub shared cache (`~/.cache/huggingface/hub`)
        if let Some(hf_dir) = hf_cache_dir {
            if let Some((path, hdr)) = find_valid_gguf_in_hf_cache(
                hf_dir,
                &entry.hf_repo,
                &entry.filename,
                &entry.aliases,
            ) {
                matched_paths.insert(path.clone());
                let availability = ModelAvailability::ReadySharedHf;
                out.push(DiscoveredSpeechModel {
                    id: entry.id,
                    display_name: entry.display_name,
                    role: entry.role,
                    quantization: entry.quantization,
                    filename: entry.filename,
                    size_mib: entry.size_mib,
                    license: entry.license,
                    supports_word_timestamps: entry.supports_word_timestamps,
                    hf_repo: entry.hf_repo,
                    hf_revision: entry.hf_revision,
                    download_url,
                    expected_sha256: entry.expected_sha256,
                    availability,
                    availability_label: availability.ui_label().to_string(),
                    local_path: Some(path.to_string_lossy().into_owned()),
                    gguf_version: Some(hdr.version),
                });
                continue;
            }
        }

        // Priority 2: Read-only Handy models dir (`~/.local/share/com.pais.handy/models`)
        if let Some(handy_dir) = handy_models_dir {
            if let Some((path, hdr)) =
                find_valid_gguf_in_flat_dir(handy_dir, &entry.filename, &entry.aliases)
            {
                matched_paths.insert(path.clone());
                let availability = ModelAvailability::ReadySharedHandy;
                out.push(DiscoveredSpeechModel {
                    id: entry.id,
                    display_name: entry.display_name,
                    role: entry.role,
                    quantization: entry.quantization,
                    filename: entry.filename,
                    size_mib: entry.size_mib,
                    license: entry.license,
                    supports_word_timestamps: entry.supports_word_timestamps,
                    hf_repo: entry.hf_repo,
                    hf_revision: entry.hf_revision,
                    download_url,
                    expected_sha256: entry.expected_sha256,
                    availability,
                    availability_label: availability.ui_label().to_string(),
                    local_path: Some(path.to_string_lossy().into_owned()),
                    gguf_version: Some(hdr.version),
                });
                continue;
            }
        }

        // Priority 3: Voice Harness managed app models dir
        if let Some(app_dir) = app_models_dir {
            if let Some((path, hdr)) =
                find_valid_gguf_in_flat_dir(app_dir, &entry.filename, &entry.aliases)
            {
                matched_paths.insert(path.clone());
                let availability = ModelAvailability::ReadyDownloaded;
                out.push(DiscoveredSpeechModel {
                    id: entry.id,
                    display_name: entry.display_name,
                    role: entry.role,
                    quantization: entry.quantization,
                    filename: entry.filename,
                    size_mib: entry.size_mib,
                    license: entry.license,
                    supports_word_timestamps: entry.supports_word_timestamps,
                    hf_repo: entry.hf_repo,
                    hf_revision: entry.hf_revision,
                    download_url,
                    expected_sha256: entry.expected_sha256,
                    availability,
                    availability_label: availability.ui_label().to_string(),
                    local_path: Some(path.to_string_lossy().into_owned()),
                    gguf_version: Some(hdr.version),
                });
                continue;
            }
        }

        let availability = ModelAvailability::Downloadable;
        out.push(DiscoveredSpeechModel {
            id: entry.id,
            display_name: entry.display_name,
            role: entry.role,
            quantization: entry.quantization,
            filename: entry.filename,
            size_mib: entry.size_mib,
            license: entry.license,
            supports_word_timestamps: entry.supports_word_timestamps,
            hf_repo: entry.hf_repo,
            hf_revision: entry.hf_revision,
            download_url,
            expected_sha256: entry.expected_sha256,
            availability,
            availability_label: availability.ui_label().to_string(),
            local_path: None,
            gguf_version: None,
        });
    }

    // Also discover any custom user-dropped `.gguf` files in Handy's dir (read-only)
    if let Some(handy_dir) = handy_models_dir {
        if handy_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(handy_dir) {
                let mut extras: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|entry| entry.path()))
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .and_then(|x| x.to_str())
                                .map(|x| x.eq_ignore_ascii_case("gguf"))
                                .unwrap_or(false)
                            && !matched_paths.contains(p)
                    })
                    .collect();
                extras.sort();
                for custom_path in extras {
                    if let Ok(hdr) = verify_gguf_header(&custom_path) {
                        let fname = custom_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom.gguf")
                            .to_string();
                        let stem = custom_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom-gguf")
                            .to_string();
                        let bytes_len = fs::metadata(&custom_path).map(|m| m.len()).unwrap_or(0);
                        let size_mib = (bytes_len as f32 / (1024.0 * 1024.0)).max(0.1);
                        let availability = ModelAvailability::ReadySharedHandy;
                        out.push(DiscoveredSpeechModel {
                            id: stem.clone(),
                            display_name: stem,
                            role: SpeechModelRole::Asr,
                            quantization: if fname.contains("Q8_0") {
                                "Q8_0".into()
                            } else {
                                "Custom".into()
                            },
                            filename: fname.clone(),
                            size_mib,
                            license: "Custom".into(),
                            supports_word_timestamps: true,
                            hf_repo: "custom/local".into(),
                            hf_revision: "local".into(),
                            download_url: String::new(),
                            expected_sha256: None,
                            availability,
                            availability_label: availability.ui_label().to_string(),
                            local_path: Some(custom_path.to_string_lossy().into_owned()),
                            gguf_version: Some(hdr.version),
                        });
                    }
                }
            }
        }
    }

    Ok(out)
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn compute_file_sha256_hex(path: &Path) -> VhResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 32 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

pub(crate) fn build_loopback_aware_http_client(target_url: &str) -> VhResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder().timeout(StdDuration::from_secs(60));
    let lower = target_url.to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
    {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| VhError::Provider(format!("Failed to initialize HTTP client: {e}")))
}

/// HTTP client for large streaming downloads (GGUF models, native runtimes, release bundles).
/// Uses connect + per-read stall timeouts instead of a 60s total-request timeout so multi-GB
/// downloads complete reliably on any connection speed.
pub(crate) fn build_streaming_download_http_client(target_url: &str) -> VhResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(StdDuration::from_secs(30))
        .read_timeout(StdDuration::from_secs(120));
    let lower = target_url.to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
    {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| VhError::Provider(format!("Failed to initialize download HTTP client: {e}")))
}

/// Minimum interval between intermediate streaming download progress callbacks.
pub(crate) const DOWNLOAD_PROGRESS_THROTTLE: StdDuration = StdDuration::from_millis(100);

/// Computes clamped download percentage (`0.0..=100.0`) and throughput (`bytes_per_sec`)
/// based only on bytes transferred in the current session (`session_bytes`) so resumed
/// downloads do not report inflated speed spikes.
pub(crate) fn compute_download_percent_and_speed(
    downloaded: u64,
    total_bytes: Option<u64>,
    session_bytes: u64,
    elapsed: StdDuration,
) -> (f32, u64) {
    let percent = total_bytes
        .filter(|&t| t > 0)
        .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0) as f32)
        .unwrap_or(0.0);
    let bytes_per_sec = if session_bytes == 0 || elapsed.is_zero() {
        0
    } else {
        let secs = elapsed.as_secs_f64().max(0.001);
        ((session_bytes as f64) / secs).min(u64::MAX as f64) as u64
    };
    (percent, bytes_per_sec)
}

/// Validates an HTTP `206 Partial Content` `Content-Range` header (`bytes <start>-<end>/<total|*>`)
/// against the requested resume offset `expected_start`.
///
/// Returns `Ok(Some(total))` or `Ok(None)` (when total is `*`) if the server's range starts
/// cleanly at `expected_start`; returns `Err` otherwise so callers can safely discard the
/// stale `.part` file and restart from byte 0.
pub fn validate_content_range_for_resume(
    header_value: Option<&str>,
    expected_start: u64,
) -> VhResult<Option<u64>> {
    let raw = header_value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            VhError::Validation("HTTP 206 response is missing a Content-Range header".into())
        })?;

    let (unit, rest) = raw.split_once(char::is_whitespace).ok_or_else(|| {
        VhError::Validation(format!("Malformed Content-Range header '{raw}'"))
    })?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return Err(VhError::Validation(format!(
            "Unsupported Content-Range unit '{unit}'"
        )));
    }

    let (range_part, total_part) = rest.trim().split_once('/').ok_or_else(|| {
        VhError::Validation(format!("Malformed Content-Range header '{raw}'"))
    })?;
    let (start_str, end_str) = range_part.trim().split_once('-').ok_or_else(|| {
        VhError::Validation(format!("Malformed Content-Range span '{range_part}'"))
    })?;

    let start = start_str.trim().parse::<u64>().map_err(|_| {
        VhError::Validation(format!("Invalid Content-Range start in '{raw}'"))
    })?;
    let end = end_str.trim().parse::<u64>().map_err(|_| {
        VhError::Validation(format!("Invalid Content-Range end in '{raw}'"))
    })?;

    if start != expected_start {
        return Err(VhError::Validation(format!(
            "Content-Range start {start} does not match expected resume offset {expected_start}"
        )));
    }
    if end < start {
        return Err(VhError::Validation(format!(
            "Content-Range end {end} precedes start {start}"
        )));
    }

    let total_trimmed = total_part.trim();
    if total_trimmed == "*" {
        return Ok(None);
    }
    let total = total_trimmed.parse::<u64>().map_err(|_| {
        VhError::Validation(format!("Invalid Content-Range total in '{raw}'"))
    })?;
    if end >= total {
        return Err(VhError::Validation(format!(
            "Content-Range end {end} is out of bounds for total {total}"
        )));
    }

    Ok(Some(total))
}

/// 1-click async GGUF model downloader from Hugging Face (`huggingface.co/handy-computer/*-gguf`)
/// with HTTP `Range` resume on `.part` files, streaming progress callback, GGUF header validation,
/// and SHA-256 verification.
pub async fn download_speech_model<F>(
    model_id: &str,
    app_models_dir: &Path,
    options: &ModelDownloadOptions,
    mut on_progress: F,
) -> VhResult<DiscoveredSpeechModel>
where
    F: FnMut(ModelDownloadProgress) + Send,
{
    if options.base_url.to_ascii_lowercase().contains("blob.handy.computer") {
        return Err(VhError::Validation(
            "Downloading from private mirror blob.handy.computer is prohibited; use huggingface.co"
                .into(),
        ));
    }

    let catalog = curated_speech_model_catalog();
    let entry = catalog
        .into_iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| VhError::NotFound(format!("Speech model '{model_id}' is not in catalog")))?;

    tokio::fs::create_dir_all(app_models_dir).await?;

    if entry.bundled {
        let path = ensure_bundled_silero_vad_on_disk(app_models_dir)?;
        let total = BUNDLED_SILERO_VAD_GGUF.len() as u64;
        on_progress(ModelDownloadProgress {
            model_id: entry.id.clone(),
            downloaded_bytes: total,
            total_bytes: Some(total),
            percent: 100,
        });
        let availability = ModelAvailability::Bundled;
        return Ok(DiscoveredSpeechModel {
            id: entry.id.clone(),
            display_name: entry.display_name.clone(),
            role: entry.role,
            quantization: entry.quantization.clone(),
            filename: entry.filename.clone(),
            size_mib: entry.size_mib,
            license: entry.license.clone(),
            supports_word_timestamps: entry.supports_word_timestamps,
            hf_repo: entry.hf_repo.clone(),
            hf_revision: entry.hf_revision.clone(),
            download_url: entry.resolve_url(&options.base_url),
            expected_sha256: entry.expected_sha256,
            availability,
            availability_label: availability.ui_label().to_string(),
            local_path: Some(path.to_string_lossy().into_owned()),
            gguf_version: Some(3),
        });
    }

    let url = entry.resolve_url(&options.base_url);
    let final_path = app_models_dir.join(&entry.filename);
    let part_path = app_models_dir.join(format!("{}.part", entry.filename));

    let mut existing_part_len = tokio::fs::metadata(&part_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let client = build_streaming_download_http_client(&url)?;
    let mut req = client.get(&url);
    if existing_part_len > 0 {
        req = req.header("Range", format!("bytes={existing_part_len}-"));
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| VhError::Provider(format!("Model download request failed for '{url}': {e}")))?;

    if resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing_part_len > 0 {
        // Stale or oversized `.part` file: discard and restart cleanly from byte 0.
        let _ = tokio::fs::remove_file(&part_path).await;
        existing_part_len = 0;
        resp = client.get(&url).send().await.map_err(|e| {
            VhError::Provider(format!("Model download request failed for '{url}': {e}"))
        })?;
    }

    let mut is_partial = false;
    let mut content_range_total: Option<u64> = None;
    if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT && existing_part_len > 0 {
        let cr_header = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok());
        match validate_content_range_for_resume(cr_header, existing_part_len) {
            Ok(total_opt) => {
                is_partial = true;
                content_range_total = total_opt;
            }
            Err(_) => {
                // Mismatched or missing Content-Range on 206: restart from byte 0 to avoid corrupting `.part`.
                drop(resp);
                let _ = tokio::fs::remove_file(&part_path).await;
                existing_part_len = 0;
                resp = client.get(&url).send().await.map_err(|e| {
                    VhError::Provider(format!("Model download request failed for '{url}': {e}"))
                })?;
            }
        }
    }

    let status = resp.status();
    if !status.is_success() {
        return Err(VhError::Provider(format!(
            "Model download returned HTTP {} for '{}'",
            status, url
        )));
    }

    let start_offset = if is_partial { existing_part_len } else { 0 };
    let total_bytes = content_range_total
        .or_else(|| resp.content_length().map(|rem| start_offset.saturating_add(rem)));

    let std_file = if is_partial {
        OpenOptions::new().create(true).append(true).open(&part_path)?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)?
    };
    let mut async_file = tokio::fs::File::from_std(std_file);

    let mut downloaded = start_offset;
    on_progress(ModelDownloadProgress {
        model_id: entry.id.clone(),
        downloaded_bytes: downloaded,
        total_bytes,
        percent: total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
            .unwrap_or(0),
    });
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| VhError::Provider(format!("Model download stream interrupted: {e}")))?
    {
        async_file.write_all(&chunk).await?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.elapsed() >= DOWNLOAD_PROGRESS_THROTTLE {
            let pct = total_bytes
                .filter(|&t| t > 0)
                .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
                .unwrap_or(50);
            on_progress(ModelDownloadProgress {
                model_id: entry.id.clone(),
                downloaded_bytes: downloaded,
                total_bytes,
                percent: pct,
            });
            last_emit = Instant::now();
        }
    }
    async_file.flush().await?;
    drop(async_file);

    // 1. Verify GGUF magic header bytes
    let hdr = match verify_gguf_header(&part_path) {
        Ok(h) => h,
        Err(err) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(err);
        }
    };

    // 2. Verify SHA-256 checksum when configured
    let expected_sha = options
        .expected_sha256
        .as_ref()
        .or(entry.expected_sha256.as_ref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if let Some(ref want_sha) = expected_sha {
        let actual_sha = compute_file_sha256_hex(&part_path)?;
        if &actual_sha != want_sha {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(VhError::Validation(format!(
                "SHA-256 mismatch for '{}': expected {}, got {}",
                entry.filename, want_sha, actual_sha
            )));
        }
    }

    tokio::fs::rename(&part_path, &final_path).await?;

    on_progress(ModelDownloadProgress {
        model_id: entry.id.clone(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 100,
    });

    let availability = ModelAvailability::ReadyDownloaded;
    Ok(DiscoveredSpeechModel {
        id: entry.id,
        display_name: entry.display_name,
        role: entry.role,
        quantization: entry.quantization,
        filename: entry.filename,
        size_mib: entry.size_mib,
        license: entry.license,
        supports_word_timestamps: entry.supports_word_timestamps,
        hf_repo: entry.hf_repo,
        hf_revision: entry.hf_revision,
        download_url: url,
        expected_sha256: expected_sha,
        availability,
        availability_label: availability.ui_label().to_string(),
        local_path: Some(final_path.to_string_lossy().into_owned()),
        gguf_version: Some(hdr.version),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    fn make_valid_gguf_payload(extra_bytes: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(24 + extra_bytes);
        bytes.extend_from_slice(GGUF_MAGIC);
        bytes.extend_from_slice(&3_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        bytes.resize(24 + extra_bytes, 0xAB);
        bytes
    }

    #[test]
    fn validate_content_range_for_resume_accepts_exact_start_and_rejects_mismatches() {
        assert_eq!(
            validate_content_range_for_resume(Some("bytes 128-511/512"), 128).unwrap(),
            Some(512)
        );
        assert_eq!(
            validate_content_range_for_resume(Some("BYTES 128-511/*"), 128).unwrap(),
            None
        );
        assert_eq!(
            validate_content_range_for_resume(Some("bytes 511-511/512"), 511).unwrap(),
            Some(512)
        );

        assert!(validate_content_range_for_resume(None, 128).is_err());
        assert!(validate_content_range_for_resume(Some(""), 128).is_err());
        assert!(validate_content_range_for_resume(Some("bytes 0-511/512"), 128).is_err());
        assert!(validate_content_range_for_resume(Some("bytes 256-511/512"), 128).is_err());
        assert!(validate_content_range_for_resume(Some("bytes 128-100/512"), 128).is_err());
        assert!(validate_content_range_for_resume(Some("bytes 128-512/512"), 128).is_err());
        assert!(validate_content_range_for_resume(Some("bytes */512"), 128).is_err());
        assert!(validate_content_range_for_resume(Some("items 128-511/512"), 128).is_err());
    }

    #[tokio::test]
    async fn download_speech_model_restarts_cleanly_on_mismatched_206_content_range() {
        let tmp = TempDir::new().unwrap();
        let models_dir = tmp.path().join("models");
        fs::create_dir_all(&models_dir).unwrap();

        let payload = make_valid_gguf_payload(256);
        let expected_sha = compute_sha256_hex(&payload);

        // Seed a stale `.part` file so the downloader sends a Range request first.
        let part_path = models_dir.join("Nemotron-3-Diarization-Q8_0.gguf.part");
        fs::write(&part_path, vec![0xFF_u8; 64]).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_srv = payload.clone();

        let server = tokio::spawn(async move {
            for attempt in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0_u8; 1024];
                loop {
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                if attempt == 0 {
                    // Return a mismatched Content-Range start (0 instead of 64).
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len() - 1,
                        payload_srv.len(),
                        payload_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&payload_srv).await;
                } else {
                    let req_text = String::from_utf8_lossy(&req).to_ascii_lowercase();
                    assert!(
                        !req_text.contains("range:"),
                        "Second request after Content-Range mismatch should not send Range"
                    );
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&payload_srv).await;
                }
                let _ = sock.shutdown().await;
            }
        });

        let opts = ModelDownloadOptions {
            base_url: format!("http://{addr}"),
            expected_sha256: Some(expected_sha),
        };
        let mut events = Vec::new();
        let res = download_speech_model("Nemotron-3-Diarization", &models_dir, &opts, |p| {
            events.push(p);
        })
        .await
        .expect("should recover from mismatched 206 by restarting from byte 0");

        server.await.unwrap();
        assert_eq!(res.availability, ModelAvailability::ReadyDownloaded);
        assert_eq!(events.first().map(|p| p.downloaded_bytes), Some(0));
        assert_eq!(events.last().map(|p| p.percent), Some(100));
        let final_bytes = fs::read(models_dir.join("Nemotron-3-Diarization-Q8_0.gguf")).unwrap();
        assert_eq!(final_bytes, payload);
    }
}
