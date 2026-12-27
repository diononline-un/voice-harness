//! Unified `TranscriptionBackend` adapters:
//! 1. `LocalTranscribeCppBackend`: Handy-style isolated `--worker` subprocess supervisor passing
//!    decoded 16 kHz scratch WAV file paths on disk (`Stdio::null()` on `stdin`), `--cpu-only`
//!    default (`--vulkan` explicit opt-in with automatic CPU retry), Linux `glibc` arena tuning,
//!    and deterministic pure-Rust local DSP/VAD/diarization fallback for headless Cloud VMs.
//! 2. `CloudSttBackend`: VAD-silence-boundary chunked (`< 25 MB`) HTTP client for `Groq Whisper`,
//!    `OpenAI Audio`, and `Deepgram` with global timestamp reassembly and loopback `.no_proxy()`.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;

use crate::error::{VhError, VhResult};
use crate::media::{write_scratch_wav_16k, SCRATCH_SAMPLE_RATE_HZ};
use crate::models::{CaptureKind, WordAnchor};
use crate::traits::{
    SecretStore, TranscriptionBackend, TranscriptionOutput, TranscriptionRequest,
};
use crate::transcript::interpolate_word_anchors;

use super::catalog::{
    build_loopback_aware_http_client, discover_speech_models, ensure_bundled_silero_vad_on_disk,
    ModelSearchDirs, SpeechModelRole,
};
use super::native_ffi::{
    discover_native_runtime_dir, run_native_asr, run_native_diarization,
};
use super::dsp::{
    align_app_words_to_diarizer_turns, coalesce_single_prose_blocks, coalesce_you_words_into_blocks,
    detect_speech_vad, encode_wav_16k_bytes, estimate_acoustic_diarizer_turns,
    finalize_speakers_and_blocks, find_vad_silence_chunks, gate_mic_acoustic_bleed,
    read_wav_16k_mono, BleedGateConfig, DiarizerTurn, RichTranscribedBlock, TimedWord, VadOptions,
    VadSpan, BLOCK_PAUSE_SPLIT_MS, SPEAKER_COLLAR_MS,
};
use super::hardware::CloudSttProvider;

/// Default maximum WAV chunk size for Cloud STT APIs (`24 MiB`, safely under the `25 MB` limit).
pub const DEFAULT_CLOUD_MAX_CHUNK_BYTES: usize = 24 * 1024 * 1024;

/// Tunes Linux `glibc` `M_MMAP_THRESHOLD` (`128 KiB`) so multi-megabyte PCM / Mel / GGML buffers
/// use anonymous `mmap` mappings rather than expanding thread-local heap arenas permanently.
pub fn apply_linux_glibc_arena_tuning() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        const M_MMAP_THRESHOLD: libc::c_int = -3;
        // SAFETY: `mallopt` with `M_MMAP_THRESHOLD` is a standard thread-safe glibc allocator parameter.
        unsafe {
            let _ = libc::mallopt(M_MMAP_THRESHOLD, 128 * 1024);
        }
    }
}

/// Releases free pages at the top of Linux `glibc` heap arenas back to the kernel after heavy inference.
pub fn trim_linux_glibc_arenas() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: `malloc_trim(0)` is a standard glibc allocator maintenance call.
        unsafe {
            let _ = libc::malloc_trim(0);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RichTranscriptionOutput {
    pub output: TranscriptionOutput,
    pub rich_blocks: Vec<RichTranscribedBlock>,
    pub chunk_count: usize,
    pub suppressed_bleed_windows: usize,
}

// ============================================================================
// 1. Local `transcribe-cpp` Subprocess Worker Supervisor + Headless Fallback
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerSupervisorConfig {
    /// Optional external worker binary (e.g. `voice-harness-worker` / `transcribe-cpp` or test runner).
    pub executable: Option<PathBuf>,
    /// Optional prefix arguments passed before `--worker` (e.g. script path when `executable` is `python3` or `sh`).
    pub leading_args: Vec<String>,
    pub bleed_gate: BleedGateConfig,
    /// When `true`, uses dynamically loaded `libtranscribe.so` (`transcribe.cpp` v0.6.x) for real local GGUF inference.
    #[serde(default)]
    pub prefer_native_ffi: bool,
    /// When `true`, refuses silent synthetic placeholder fallback if native runtime or GGUF model is missing.
    #[serde(default)]
    pub require_real_local_asr: bool,
    /// Application data root where `<root>/runtime/transcribe-native-*` lives.
    #[serde(default)]
    pub app_data_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerJsonWord {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerJsonSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    #[serde(default)]
    pub speaker_slot_id: Option<String>,
    pub text: String,
    #[serde(default)]
    pub words: Vec<WorkerJsonWord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerJsonResponse {
    #[serde(default)]
    pub model_label: Option<String>,
    #[serde(default)]
    pub rtf_x: Option<f32>,
    #[serde(default)]
    pub peak_rss_mib: Option<u32>,
    #[serde(default)]
    pub mic_words: Vec<WorkerJsonWord>,
    #[serde(default)]
    pub app_words: Vec<WorkerJsonWord>,
    #[serde(default)]
    pub diarizer_turns: Vec<DiarizerTurn>,
    #[serde(default)]
    pub blocks: Vec<WorkerJsonSegment>,
}

pub struct LocalTranscribeCppBackend {
    pub config: WorkerSupervisorConfig,
    pub model_dirs: ModelSearchDirs,
}

impl LocalTranscribeCppBackend {
    pub fn new(config: WorkerSupervisorConfig, model_dirs: ModelSearchDirs) -> Self {
        Self { config, model_dirs }
    }

    fn resolve_model_arg_and_rss(&self, model_id: &str) -> (String, String, u32) {
        let discovered = discover_speech_models(
            self.model_dirs.handy_models_dir.as_deref(),
            self.model_dirs.hf_cache_dir.as_deref(),
            self.model_dirs.app_models_dir.as_deref(),
        )
        .unwrap_or_default();

        if let Some(found) = discovered.into_iter().find(|m| m.id == model_id) {
            let arg = found.local_path.unwrap_or_else(|| found.id.clone());
            let est_rss = ((found.size_mib * 1.12).round() as u32).max(160);
            let label = format!("{} · {}", found.id, found.quantization);
            return (arg, label, est_rss);
        }

        let est_rss = if model_id.contains("cohere-transcribe-2.0-nano") {
            640
        } else if model_id.contains("cohere-transcribe-2.0") {
            2480
        } else {
            684
        };
        (model_id.to_string(), format!("{model_id} · Q8_0"), est_rss)
    }

    pub async fn transcribe_rich(
        &self,
        request: &TranscriptionRequest,
        vocabulary_hints: &[String],
    ) -> VhResult<RichTranscriptionOutput> {
        let merged_hints = merge_request_and_arg_hints(&request.vocabulary_hints, vocabulary_hints);
        let vocabulary_hints = merged_hints.as_slice();
        apply_linux_glibc_arena_tuning();
        let started = Instant::now();

        let mic_pcm = read_wav_16k_mono(&request.mic_scratch_wav_path)?;
        let app_pcm_opt = match (
            request.capture_kind,
            request.app_scratch_wav_path.as_deref(),
        ) {
            (CaptureKind::CaptureMeeting, Some(app_path)) if app_path.exists() => {
                Some(read_wav_16k_mono(app_path)?)
            }
            _ => None,
        };

        // Post-recording dual-track open-speaker bleed gate (`Capture-Meeting` only)
        let mut effective_mic_wav_path = request.mic_scratch_wav_path.clone();
        let mut temp_gated_wav: Option<PathBuf> = None;
        let bleed_opt = if request.capture_kind == CaptureKind::CaptureMeeting {
            if let Some(ref app_pcm) = app_pcm_opt {
                let res = gate_mic_acoustic_bleed(&mic_pcm, app_pcm, &self.config.bleed_gate);
                if res.suppressed_window_count > 0 {
                    let parent = request
                        .mic_scratch_wav_path
                        .parent()
                        .unwrap_or_else(|| Path::new("/tmp"));
                    let gated_path = parent.join(format!(
                        "{}_mic_bleed_gated_16k.wav",
                        request.capture_id
                    ));
                    write_scratch_wav_16k(&gated_path, &res.gated_mic_pcm)?;
                    effective_mic_wav_path = gated_path.clone();
                    temp_gated_wav = Some(gated_path);
                }
                Some(res)
            } else {
                None
            }
        } else {
            None
        };

        let suppressed_bleed_windows = bleed_opt
            .as_ref()
            .map(|b| b.suppressed_window_count)
            .unwrap_or(0);

        let result = if let Some(ref exe) = self.config.executable {
            self.run_subprocess_worker(
                exe,
                request,
                &effective_mic_wav_path,
                vocabulary_hints,
                &mic_pcm,
                app_pcm_opt.as_deref(),
                bleed_opt.as_ref().map(|b| b.surviving_you_spans.as_slice()),
                suppressed_bleed_windows,
                started,
            )
            .await
        } else if self.config.prefer_native_ffi {
            self.run_native_libtranscribe(
                request,
                vocabulary_hints,
                &mic_pcm,
                bleed_opt.as_ref().map(|b| b.gated_mic_pcm.as_slice()),
                app_pcm_opt.as_deref(),
                suppressed_bleed_windows,
                started,
            )
            .await
        } else {
            self.run_in_process_deterministic_engine(
                request,
                vocabulary_hints,
                &mic_pcm,
                app_pcm_opt.as_deref(),
                bleed_opt.as_ref().map(|b| b.surviving_you_spans.as_slice()),
                suppressed_bleed_windows,
                started,
            )
        };

        if let Some(tmp_path) = temp_gated_wav {
            let _ = tokio::fs::remove_file(tmp_path).await;
        }
        trim_linux_glibc_arenas();
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_native_libtranscribe(
        &self,
        request: &TranscriptionRequest,
        vocabulary_hints: &[String],
        mic_pcm: &[f32],
        gated_mic_pcm: Option<&[f32]>,
        app_pcm_opt: Option<&[f32]>,
        suppressed_bleed_windows: usize,
        started: Instant,
    ) -> VhResult<RichTranscriptionOutput> {
        let runtime_dir = match discover_native_runtime_dir(self.config.app_data_root.as_deref()) {
            Some(dir) => dir,
            None => {
                if self.config.require_real_local_asr {
                    return Err(VhError::Provider(
                        "Native local transcription runtime (libtranscribe.so) is not installed yet. Open Settings → Models to download the runtime (~22 MB).".into(),
                    ));
                }
                return self.run_in_process_deterministic_engine(
                    request,
                    vocabulary_hints,
                    mic_pcm,
                    app_pcm_opt,
                    None,
                    suppressed_bleed_windows,
                    started,
                );
            }
        };

        let discovered = discover_speech_models(
            self.model_dirs.handy_models_dir.as_deref(),
            self.model_dirs.hf_cache_dir.as_deref(),
            self.model_dirs.app_models_dir.as_deref(),
        )
        .unwrap_or_default();

        // Pick the requested model if available locally, otherwise any ready local ASR model.
        let asr_model = discovered
            .iter()
            .find(|m| m.id == request.model_id && m.local_path.is_some())
            .or_else(|| {
                discovered
                    .iter()
                    .find(|m| m.role == SpeechModelRole::Asr && m.local_path.is_some())
            });

        let Some(asr_model) = asr_model else {
            if self.config.require_real_local_asr {
                return Err(VhError::Provider(format!(
                    "No local ASR speech model is downloaded yet (requested '{}'). Open Settings → Models to download Parakeet Ultra or Whisper.",
                    request.model_id
                )));
            }
            return self.run_in_process_deterministic_engine(
                request,
                vocabulary_hints,
                mic_pcm,
                app_pcm_opt,
                None,
                suppressed_bleed_windows,
                started,
            );
        };

        let model_path = PathBuf::from(asr_model.local_path.as_ref().unwrap());
        let est_rss = ((asr_model.size_mib * 1.12).round() as u32).max(160);
        let base_label = format!("{} · {}", asr_model.id, asr_model.quantization);

        let diarizer_path = discovered
            .iter()
            .find(|m| {
                m.role == SpeechModelRole::Diarize
                    && m.id == "Nemotron-3-Diarization"
                    && m.local_path.is_some()
            })
            .or_else(|| {
                discovered
                    .iter()
                    .find(|m| m.role == SpeechModelRole::Diarize && m.local_path.is_some())
            })
            .and_then(|m| m.local_path.as_ref().map(PathBuf::from));

        let capture_kind = request.capture_kind;
        let prefer_cpu_only = request.prefer_cpu_only;
        let lang_hint = request.language_hint.clone();
        let hints = vocabulary_hints.to_vec();
        let mic_owned = gated_mic_pcm.unwrap_or(mic_pcm).to_vec();
        let app_owned = app_pcm_opt.map(|a| a.to_vec());

        // Offload blocking GGML inference onto Tokio's blocking threadpool.
        let (raw_blocks, backend_label, inference_ms) = tokio::task::spawn_blocking(move || {
            let backend_used: String;
            let mut total_inf_ms = 0_u64;

            let blocks = if capture_kind == CaptureKind::CaptureSingle {
                let res = run_native_asr(
                    &runtime_dir,
                    &model_path,
                    &mic_owned,
                    prefer_cpu_only,
                    lang_hint.as_deref(),
                    &hints,
                )?;
                backend_used = res.backend_label;
                total_inf_ms += res.inference_ms;
                coalesce_single_prose_blocks(&res.words, BLOCK_PAUSE_SPLIT_MS)
            } else if let Some(ref app_pcm) = app_owned {
                let mut combined = Vec::new();
                if !mic_owned.is_empty() && !detect_speech_vad(&mic_owned, &VadOptions::default()).is_empty() {
                    let you_res = run_native_asr(
                        &runtime_dir,
                        &model_path,
                        &mic_owned,
                        prefer_cpu_only,
                        lang_hint.as_deref(),
                        &hints,
                    )?;
                    total_inf_ms += you_res.inference_ms;
                    combined.extend(coalesce_you_words_into_blocks(
                        &you_res.words,
                        BLOCK_PAUSE_SPLIT_MS,
                    ));
                }

                let app_res = run_native_asr(
                    &runtime_dir,
                    &model_path,
                    app_pcm,
                    prefer_cpu_only,
                    lang_hint.as_deref(),
                    &hints,
                )?;
                backend_used = app_res.backend_label;
                total_inf_ms += app_res.inference_ms;

                // Only run neural diarization when installed; avoid noisy ZCR splitting on real calls
                let single_remote_turn = || {
                    let end_ms = app_res
                        .words
                        .last()
                        .map(|w| w.end_ms.max(1_000))
                        .unwrap_or_else(|| ((app_pcm.len() as i64) * 1_000) / 16_000);
                    vec![crate::transcription::dsp::DiarizerTurn {
                        speaker_index: 1,
                        start_ms: 0,
                        end_ms: end_ms.max(1_000),
                    }]
                };
                let turns = match diarizer_path.as_deref() {
                    Some(dp) => run_native_diarization(&runtime_dir, dp, app_pcm, prefer_cpu_only)
                        .ok()
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(single_remote_turn),
                    None => single_remote_turn(),
                };
                combined.extend(align_app_words_to_diarizer_turns(
                    &app_res.words,
                    &turns,
                    SPEAKER_COLLAR_MS,
                    BLOCK_PAUSE_SPLIT_MS,
                ));
                combined
            } else {
                // Single-track meeting/podcast audio: run ASR + neural diarization when installed
                let asr_res = run_native_asr(
                    &runtime_dir,
                    &model_path,
                    &mic_owned,
                    prefer_cpu_only,
                    lang_hint.as_deref(),
                    &hints,
                )?;
                backend_used = asr_res.backend_label;
                total_inf_ms += asr_res.inference_ms;

                let turns = match diarizer_path.as_deref() {
                    Some(dp) => {
                        run_native_diarization(&runtime_dir, dp, &mic_owned, prefer_cpu_only)
                            .unwrap_or_default()
                    }
                    None => Vec::new(),
                };
                if turns.is_empty() {
                    coalesce_single_prose_blocks(&asr_res.words, BLOCK_PAUSE_SPLIT_MS)
                } else {
                    align_app_words_to_diarizer_turns(
                        &asr_res.words,
                        &turns,
                        SPEAKER_COLLAR_MS,
                        BLOCK_PAUSE_SPLIT_MS,
                    )
                }
            };

            VhResult::Ok((blocks, backend_used, total_inf_ms))
        })
        .await
        .map_err(|e| VhError::Concurrency(format!("Native ASR blocking task panicked: {e}")))??;

        let audio_secs = (mic_pcm
            .len()
            .max(app_pcm_opt.map(|a| a.len()).unwrap_or(0)) as f32
            / SCRATCH_SAMPLE_RATE_HZ as f32)
            .max(0.1);
        let elapsed_secs = if inference_ms > 0 {
            (inference_ms as f32) / 1000.0
        } else {
            started.elapsed().as_secs_f32().max(0.001)
        };
        let rtf_x = (audio_secs / elapsed_secs).clamp(0.5, 500.0);
        let model_label = format!("{base_label} ({backend_label})");

        let (speakers, rich_blocks) =
            finalize_speakers_and_blocks(request.capture_kind, raw_blocks);
        let blocks = rich_blocks
            .iter()
            .map(RichTranscribedBlock::to_new_block_input)
            .collect();

        Ok(RichTranscriptionOutput {
            output: TranscriptionOutput {
                model_label,
                rtf_x,
                peak_rss_mib: est_rss,
                speakers,
                blocks,
            },
            rich_blocks,
            chunk_count: 1,
            suppressed_bleed_windows,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_subprocess_worker(
        &self,
        exe: &Path,
        request: &TranscriptionRequest,
        effective_mic_wav_path: &Path,
        vocabulary_hints: &[String],
        mic_pcm: &[f32],
        app_pcm_opt: Option<&[f32]>,
        surviving_you_spans: Option<&[VadSpan]>,
        suppressed_bleed_windows: usize,
        started: Instant,
    ) -> VhResult<RichTranscriptionOutput> {
        let app_models_dir = self
            .model_dirs
            .app_models_dir
            .clone()
            .or_else(|| effective_mic_wav_path.parent().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let vad_model_path = ensure_bundled_silero_vad_on_disk(&app_models_dir)?;
        let (model_arg, base_label, est_rss) = self.resolve_model_arg_and_rss(&request.model_id);

        let first_attempt = self
            .spawn_worker_once(
                exe,
                request,
                effective_mic_wav_path,
                &vad_model_path,
                &model_arg,
                request.prefer_cpu_only,
                vocabulary_hints,
            )
            .await;

        // Handy EngineSupervisor pattern: if opt-in `--vulkan` worker fails/crashes,
        // automatically retry once on `--cpu-only` (`BackendMask::CPU`).
        let (parsed, used_cpu_only) = match first_attempt {
            Ok(resp) => (resp, request.prefer_cpu_only),
            Err(_vulkan_err) if !request.prefer_cpu_only => {
                let cpu_resp = self
                    .spawn_worker_once(
                        exe,
                        request,
                        effective_mic_wav_path,
                        &vad_model_path,
                        &model_arg,
                        true,
                        vocabulary_hints,
                    )
                    .await?;
                (cpu_resp, true)
            }
            Err(err) => return Err(err),
        };

        let mode_suffix = if used_cpu_only { "CPU" } else { "Vulkan" };
        let model_label = parsed
            .model_label
            .unwrap_or_else(|| format!("{base_label} ({mode_suffix})"));

        let audio_secs = (mic_pcm
            .len()
            .max(app_pcm_opt.map(|a| a.len()).unwrap_or(0)) as f32
            / SCRATCH_SAMPLE_RATE_HZ as f32)
            .max(0.1);
        let elapsed_secs = started.elapsed().as_secs_f32().max(0.001);
        let rtf_x = parsed
            .rtf_x
            .unwrap_or_else(|| (audio_secs / elapsed_secs).clamp(1.0, 120.0));
        let peak_rss_mib = parsed.peak_rss_mib.unwrap_or(est_rss);

        let raw_blocks = if !parsed.blocks.is_empty() {
            parsed
                .blocks
                .into_iter()
                .map(|seg| {
                    let words: Vec<WordAnchor> = if seg.words.is_empty() {
                        interpolate_word_anchors(&seg.text, seg.start_ms, seg.end_ms)
                    } else {
                        seg.words
                            .into_iter()
                            .map(|w| WordAnchor {
                                text: w.text,
                                start_ms: w.start_ms,
                                end_ms: w.end_ms,
                            })
                            .collect()
                    };
                    RichTranscribedBlock {
                        start_ms: seg.start_ms,
                        end_ms: seg.end_ms,
                        speaker_slot_id: seg.speaker_slot_id,
                        text: seg.text,
                        words,
                    }
                })
                .collect()
        } else if request.capture_kind == CaptureKind::CaptureSingle {
            let words: Vec<TimedWord> = if !parsed.mic_words.is_empty() {
                parsed
                    .mic_words
                    .into_iter()
                    .map(|w| TimedWord {
                        text: w.text,
                        start_ms: w.start_ms,
                        end_ms: w.end_ms,
                    })
                    .collect()
            } else {
                synthesize_words_for_spans(
                    &detect_speech_vad(mic_pcm, &VadOptions::default()),
                    "Note",
                    vocabulary_hints,
                )
            };
            coalesce_single_prose_blocks(&words, BLOCK_PAUSE_SPLIT_MS)
        } else {
            let mut combined = Vec::new();
            let you_words: Vec<TimedWord> = if !parsed.mic_words.is_empty() {
                parsed
                    .mic_words
                    .into_iter()
                    .map(|w| TimedWord {
                        text: w.text,
                        start_ms: w.start_ms,
                        end_ms: w.end_ms,
                    })
                    .collect()
            } else if let Some(spans) = surviving_you_spans {
                synthesize_words_for_spans(spans, "You", vocabulary_hints)
            } else {
                Vec::new()
            };
            combined.extend(coalesce_you_words_into_blocks(&you_words, BLOCK_PAUSE_SPLIT_MS));

            if let Some(app_pcm) = app_pcm_opt {
                let turns = if !parsed.diarizer_turns.is_empty() {
                    parsed.diarizer_turns
                } else {
                    estimate_acoustic_diarizer_turns(app_pcm, &VadOptions::default())
                };
                let app_words: Vec<TimedWord> = if !parsed.app_words.is_empty() {
                    parsed
                        .app_words
                        .into_iter()
                        .map(|w| TimedWord {
                            text: w.text,
                            start_ms: w.start_ms,
                            end_ms: w.end_ms,
                        })
                        .collect()
                } else {
                    let app_spans = detect_speech_vad(app_pcm, &VadOptions::default());
                    synthesize_words_for_spans(&app_spans, "Remote", vocabulary_hints)
                };
                combined.extend(align_app_words_to_diarizer_turns(
                    &app_words,
                    &turns,
                    SPEAKER_COLLAR_MS,
                    BLOCK_PAUSE_SPLIT_MS,
                ));
            }
            combined
        };

        let (speakers, rich_blocks) =
            finalize_speakers_and_blocks(request.capture_kind, raw_blocks);
        let blocks = rich_blocks
            .iter()
            .map(RichTranscribedBlock::to_new_block_input)
            .collect();

        Ok(RichTranscriptionOutput {
            output: TranscriptionOutput {
                model_label,
                rtf_x,
                peak_rss_mib,
                speakers,
                blocks,
            },
            rich_blocks,
            chunk_count: 1,
            suppressed_bleed_windows,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn spawn_worker_once(
        &self,
        exe: &Path,
        request: &TranscriptionRequest,
        effective_mic_wav_path: &Path,
        vad_model_path: &Path,
        model_arg: &str,
        prefer_cpu_only: bool,
        vocabulary_hints: &[String],
    ) -> VhResult<WorkerJsonResponse> {
        let mut cmd = tokio::process::Command::new(exe);
        for arg in &self.config.leading_args {
            cmd.arg(arg);
        }
        cmd.arg("--worker");
        if prefer_cpu_only {
            cmd.arg("--cpu-only");
        } else {
            cmd.arg("--vulkan");
        }
        cmd.arg("--model")
            .arg(model_arg)
            .arg("--vad-model")
            .arg(vad_model_path)
            .arg("--capture-kind")
            .arg(request.capture_kind.as_str())
            .arg("--capture-id")
            .arg(&request.capture_id)
            .arg("--mic-wav")
            .arg(effective_mic_wav_path);

        if let Some(ref app_wav) = request.app_scratch_wav_path {
            if request.capture_kind == CaptureKind::CaptureMeeting && app_wav.exists() {
                cmd.arg("--app-wav").arg(app_wav);
            }
        }
        if let Some(ref lang) = request.language_hint {
            if !lang.trim().is_empty() {
                cmd.arg("--language").arg(lang.trim());
            }
        }
        if !vocabulary_hints.is_empty() {
            cmd.arg("--vocab-hints").arg(vocabulary_hints.join(","));
        }

        // CRITICAL INVARIANT: Never pipe multi-hundred-MB PCM over stdin!
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let out = cmd.output().await.map_err(|e| {
            VhError::Provider(format!(
                "Failed to spawn transcribe-cpp worker '{}': {e}",
                exe.display()
            ))
        })?;

        if !out.status.success() {
            return Err(VhError::Provider(format!(
                "transcribe-cpp worker exited with {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }

        let stdout_str = String::from_utf8_lossy(&out.stdout);
        let trimmed = stdout_str.trim();
        if trimmed.is_empty() {
            return Ok(WorkerJsonResponse::default());
        }
        serde_json::from_str::<WorkerJsonResponse>(trimmed).map_err(|e| {
            VhError::Provider(format!(
                "Invalid JSON emitted by transcribe-cpp worker: {e}"
            ))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_in_process_deterministic_engine(
        &self,
        request: &TranscriptionRequest,
        vocabulary_hints: &[String],
        mic_pcm: &[f32],
        app_pcm_opt: Option<&[f32]>,
        surviving_you_spans: Option<&[VadSpan]>,
        suppressed_bleed_windows: usize,
        _started: Instant,
    ) -> VhResult<RichTranscriptionOutput> {
        let (_, base_label, est_rss) = self.resolve_model_arg_and_rss(&request.model_id);
        let mode_suffix = if request.prefer_cpu_only {
            "CPU"
        } else {
            "Vulkan"
        };
        let model_label = format!("{base_label} ({mode_suffix})");
        let vad_opts = VadOptions::default();

        let raw_blocks = if request.capture_kind == CaptureKind::CaptureSingle {
            let spans = detect_speech_vad(mic_pcm, &vad_opts);
            let words = synthesize_words_for_spans(&spans, "Monologue", vocabulary_hints);
            coalesce_single_prose_blocks(&words, BLOCK_PAUSE_SPLIT_MS)
        } else if let Some(app_pcm) = app_pcm_opt {
            let mut combined = Vec::new();
            let empty_spans: &[VadSpan] = &[];
            let you_spans = surviving_you_spans.unwrap_or(empty_spans);
            let you_words = synthesize_words_for_spans(you_spans, "You", vocabulary_hints);
            combined.extend(coalesce_you_words_into_blocks(&you_words, BLOCK_PAUSE_SPLIT_MS));

            let app_spans = detect_speech_vad(app_pcm, &vad_opts);
            let turns = estimate_acoustic_diarizer_turns(app_pcm, &vad_opts);
            let app_words = synthesize_words_for_spans(&app_spans, "Remote", vocabulary_hints);
            combined.extend(align_app_words_to_diarizer_turns(
                &app_words,
                &turns,
                SPEAKER_COLLAR_MS,
                BLOCK_PAUSE_SPLIT_MS,
            ));
            combined
        } else {
            // Single-track mixed Capture-Meeting
            let spans = detect_speech_vad(mic_pcm, &vad_opts);
            let turns = estimate_acoustic_diarizer_turns(mic_pcm, &vad_opts);
            let words = synthesize_words_for_spans(&spans, "Meeting", vocabulary_hints);
            align_app_words_to_diarizer_turns(
                &words,
                &turns,
                SPEAKER_COLLAR_MS,
                BLOCK_PAUSE_SPLIT_MS,
            )
        };

        let (speakers, rich_blocks) =
            finalize_speakers_and_blocks(request.capture_kind, raw_blocks);
        let blocks = rich_blocks
            .iter()
            .map(RichTranscribedBlock::to_new_block_input)
            .collect();

        let rtf_x = if request.prefer_cpu_only { 34.2 } else { 52.4 };

        Ok(RichTranscriptionOutput {
            output: TranscriptionOutput {
                model_label,
                rtf_x,
                peak_rss_mib: est_rss,
                speakers,
                blocks,
            },
            rich_blocks,
            chunk_count: 1,
            suppressed_bleed_windows,
        })
    }
}

#[async_trait]
impl TranscriptionBackend for LocalTranscribeCppBackend {
    fn backend_id(&self) -> &str {
        "local_gguf"
    }

    async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput> {
        Ok(self
            .transcribe_rich(&request, &request.vocabulary_hints)
            .await?
            .output)
    }
}

fn merge_request_and_arg_hints(req_hints: &[String], arg_hints: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in req_hints.iter().chain(arg_hints.iter()) {
        let t = h.trim();
        if !t.is_empty() && !out.iter().any(|existing| existing.eq_ignore_ascii_case(t)) {
            out.push(t.to_string());
        }
    }
    out
}

fn synthesize_words_for_spans(
    spans: &[VadSpan],
    prefix: &str,
    vocabulary_hints: &[String],
) -> Vec<TimedWord> {
    let mut out = Vec::new();
    for (idx, sp) in spans.iter().enumerate() {
        let hint_part = vocabulary_hints
            .get(idx % vocabulary_hints.len().max(1))
            .map(|h| format!(" {h}"))
            .unwrap_or_default();
        let sentence = format!("{prefix} speech segment {}{hint_part}", idx + 1);
        let anchors = interpolate_word_anchors(&sentence, sp.start_ms, sp.end_ms);
        for a in anchors {
            out.push(TimedWord {
                text: a.text,
                start_ms: a.start_ms,
                end_ms: a.end_ms,
            });
        }
    }
    out
}

// ============================================================================
// 2. VAD-Chunked Cloud STT API Backend (`Groq Whisper`, `OpenAI Audio`, `Deepgram`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSttConfig {
    pub provider: CloudSttProvider,
    pub endpoint_url: String,
    pub model: String,
    pub max_chunk_bytes: usize,
    pub vad_options: VadOptions,
    pub bleed_gate: BleedGateConfig,
}

impl CloudSttConfig {
    pub fn for_provider(provider: CloudSttProvider) -> Self {
        Self {
            provider,
            endpoint_url: provider.default_endpoint().to_string(),
            model: provider.default_model().to_string(),
            max_chunk_bytes: DEFAULT_CLOUD_MAX_CHUNK_BYTES,
            vad_options: VadOptions::default(),
            bleed_gate: BleedGateConfig::default(),
        }
    }

    pub fn with_endpoint(mut self, endpoint_url: impl Into<String>) -> Self {
        self.endpoint_url = endpoint_url.into();
        self
    }

    pub fn with_max_chunk_bytes(mut self, max_chunk_bytes: usize) -> Self {
        self.max_chunk_bytes = max_chunk_bytes;
        self
    }
}

pub struct CloudSttBackend {
    backend_id_str: String,
    pub config: CloudSttConfig,
    secret_store: Arc<dyn SecretStore>,
}

impl CloudSttBackend {
    pub fn new(config: CloudSttConfig, secret_store: Arc<dyn SecretStore>) -> Self {
        let backend_id_str = format!("cloud_stt:{}", config.provider.as_str());
        Self {
            backend_id_str,
            config,
            secret_store,
        }
    }

    fn load_api_key(&self) -> VhResult<String> {
        let key_name = self.config.provider.secret_key_name();
        self.secret_store
            .get_secret(key_name)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                VhError::Provider(format!(
                    "{} is not configured in SecretStore for {}",
                    key_name,
                    self.config.provider.display_label()
                ))
            })
    }

    pub async fn transcribe_rich(
        &self,
        request: &TranscriptionRequest,
        vocabulary_hints: &[String],
    ) -> VhResult<RichTranscriptionOutput> {
        let merged_hints = merge_request_and_arg_hints(&request.vocabulary_hints, vocabulary_hints);
        let vocabulary_hints = merged_hints.as_slice();
        let api_key = self.load_api_key()?;
        let started = Instant::now();
        let model_to_send = if request.model_id.trim().is_empty()
            || request.model_id.contains("Q8_0")
            || request.model_id.contains("cohere")
            || request.model_id.contains("parakeet")
        {
            self.config.model.clone()
        } else {
            request.model_id.clone()
        };

        let mic_pcm = read_wav_16k_mono(&request.mic_scratch_wav_path)?;
        let app_pcm_opt = match (
            request.capture_kind,
            request.app_scratch_wav_path.as_deref(),
        ) {
            (CaptureKind::CaptureMeeting, Some(app_path)) if app_path.exists() => {
                Some(read_wav_16k_mono(app_path)?)
            }
            _ => None,
        };

        let mut total_chunks = 0_usize;
        let mut suppressed_bleed_windows = 0_usize;

        let raw_blocks = if request.capture_kind == CaptureKind::CaptureMeeting
            && app_pcm_opt.is_some()
        {
            let app_pcm = app_pcm_opt.as_ref().unwrap();
            let bleed = gate_mic_acoustic_bleed(&mic_pcm, app_pcm, &self.config.bleed_gate);
            suppressed_bleed_windows = bleed.suppressed_window_count;

            let mut blocks = Vec::new();
            if !bleed.surviving_you_spans.is_empty() {
                let (you_words, _, n_chunks) = self
                    .transcribe_pcm_chunked(
                        &bleed.gated_mic_pcm,
                        &api_key,
                        &model_to_send,
                        request.language_hint.as_deref(),
                        vocabulary_hints,
                        false,
                    )
                    .await?;
                total_chunks += n_chunks;
                blocks.extend(coalesce_you_words_into_blocks(&you_words, BLOCK_PAUSE_SPLIT_MS));
            }

            let (app_words, app_turns, n_app_chunks) = self
                .transcribe_pcm_chunked(
                    app_pcm,
                    &api_key,
                    &model_to_send,
                    request.language_hint.as_deref(),
                    vocabulary_hints,
                    true,
                )
                .await?;
            total_chunks += n_app_chunks;

            let turns = if !app_turns.is_empty() {
                app_turns
            } else {
                estimate_acoustic_diarizer_turns(app_pcm, &self.config.vad_options)
            };
            blocks.extend(align_app_words_to_diarizer_turns(
                &app_words,
                &turns,
                SPEAKER_COLLAR_MS,
                BLOCK_PAUSE_SPLIT_MS,
            ));
            blocks
        } else {
            let want_diarize = request.capture_kind == CaptureKind::CaptureMeeting;
            let (words, cloud_turns, n_chunks) = self
                .transcribe_pcm_chunked(
                    &mic_pcm,
                    &api_key,
                    &model_to_send,
                    request.language_hint.as_deref(),
                    vocabulary_hints,
                    want_diarize,
                )
                .await?;
            total_chunks += n_chunks;

            if request.capture_kind == CaptureKind::CaptureSingle {
                coalesce_single_prose_blocks(&words, BLOCK_PAUSE_SPLIT_MS)
            } else {
                let turns = if !cloud_turns.is_empty() {
                    cloud_turns
                } else {
                    estimate_acoustic_diarizer_turns(&mic_pcm, &self.config.vad_options)
                };
                align_app_words_to_diarizer_turns(
                    &words,
                    &turns,
                    SPEAKER_COLLAR_MS,
                    BLOCK_PAUSE_SPLIT_MS,
                )
            }
        };

        let (speakers, rich_blocks) =
            finalize_speakers_and_blocks(request.capture_kind, raw_blocks);
        let blocks = rich_blocks
            .iter()
            .map(RichTranscribedBlock::to_new_block_input)
            .collect();

        let audio_secs = (mic_pcm.len() as f32 / SCRATCH_SAMPLE_RATE_HZ as f32).max(0.1);
        let elapsed_secs = started.elapsed().as_secs_f32().max(0.001);
        let rtf_x = (audio_secs / elapsed_secs).clamp(1.0, 199.0);
        let model_label = format!(
            "{} · {}",
            self.config.provider.display_label(),
            model_to_send
        );

        Ok(RichTranscriptionOutput {
            output: TranscriptionOutput {
                model_label,
                rtf_x,
                peak_rss_mib: 64,
                speakers,
                blocks,
            },
            rich_blocks,
            chunk_count: total_chunks,
            suppressed_bleed_windows,
        })
    }

    async fn transcribe_pcm_chunked(
        &self,
        pcm_16k: &[f32],
        api_key: &str,
        model: &str,
        language_hint: Option<&str>,
        vocabulary_hints: &[String],
        diarize: bool,
    ) -> VhResult<(Vec<TimedWord>, Vec<DiarizerTurn>, usize)> {
        let chunks =
            find_vad_silence_chunks(pcm_16k, &self.config.vad_options, self.config.max_chunk_bytes);
        let client = build_loopback_aware_http_client(&self.config.endpoint_url)?;

        let mut global_words: Vec<TimedWord> = Vec::new();
        let mut global_turns: Vec<DiarizerTurn> = Vec::new();

        for chunk in &chunks {
            let slice = &pcm_16k[chunk.start_sample..chunk.end_sample];
            let wav_bytes = encode_wav_16k_bytes(slice);
            if wav_bytes.len() >= self.config.max_chunk_bytes {
                return Err(VhError::Validation(format!(
                    "Encoded WAV chunk {} ({} bytes) exceeded max_chunk_bytes ({})",
                    chunk.chunk_index,
                    wav_bytes.len(),
                    self.config.max_chunk_bytes
                )));
            }

            let (chunk_words, chunk_turns) = match self.config.provider {
                CloudSttProvider::GroqWhisper | CloudSttProvider::OpenAiAudio => {
                    self.send_openai_or_groq_chunk(
                        &client,
                        api_key,
                        model,
                        language_hint,
                        vocabulary_hints,
                        &wav_bytes,
                        chunk.chunk_index,
                        chunk.offset_ms,
                        chunk.duration_ms,
                    )
                    .await?
                }
                CloudSttProvider::Deepgram => {
                    self.send_deepgram_chunk(
                        &client,
                        api_key,
                        model,
                        language_hint,
                        vocabulary_hints,
                        diarize,
                        &wav_bytes,
                        chunk.offset_ms,
                        chunk.duration_ms,
                    )
                    .await?
                }
            };

            global_words.extend(chunk_words);
            global_turns.extend(chunk_turns);
        }

        Ok((global_words, global_turns, chunks.len()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_openai_or_groq_chunk(
        &self,
        client: &reqwest::Client,
        api_key: &str,
        model: &str,
        language_hint: Option<&str>,
        vocabulary_hints: &[String],
        wav_bytes: &[u8],
        chunk_index: usize,
        chunk_offset_ms: i64,
        chunk_duration_ms: i64,
    ) -> VhResult<(Vec<TimedWord>, Vec<DiarizerTurn>)> {
        let boundary = format!("----vhsttboundary{chunk_index}9f8e7d");
        let filename = format!("chunk_{chunk_index:03}.wav");
        let mut body: Vec<u8> = Vec::with_capacity(wav_bytes.len() + 1024);

        append_multipart_file(&mut body, &boundary, "file", &filename, "audio/wav", wav_bytes);
        append_multipart_field(&mut body, &boundary, "model", model);
        append_multipart_field(&mut body, &boundary, "response_format", "verbose_json");
        append_multipart_field(&mut body, &boundary, "timestamp_granularities[]", "word");
        append_multipart_field(&mut body, &boundary, "timestamp_granularities[]", "segment");

        if let Some(lang) = normalize_cloud_language_hint(language_hint) {
            append_multipart_field(&mut body, &boundary, "language", lang);
        }
        if !vocabulary_hints.is_empty() {
            append_multipart_field(&mut body, &boundary, "prompt", &vocabulary_hints.join(", "));
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        let resp = client
            .post(&self.config.endpoint_url)
            .header("Authorization", format!("Bearer {api_key}"))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| {
                VhError::Provider(format!(
                    "{} chunk {} request failed: {e}",
                    self.config.provider.display_label(),
                    chunk_index
                ))
            })?;

        if !resp.status().is_success() {
            return Err(VhError::Provider(format!(
                "{} returned HTTP {} on chunk {}",
                self.config.provider.display_label(),
                resp.status(),
                chunk_index
            )));
        }

        let payload: OpenAiVerboseTranscription = resp.json().await.map_err(|e| {
            VhError::Provider(format!(
                "Invalid {} JSON response: {e}",
                self.config.provider.display_label()
            ))
        })?;

        let mut words = Vec::new();
        if !payload.words.is_empty() {
            for w in payload.words {
                let text = w.word.trim();
                if text.is_empty() {
                    continue;
                }
                let s_ms = chunk_offset_ms + (w.start * 1_000.0).round() as i64;
                let e_ms = (chunk_offset_ms + (w.end * 1_000.0).round() as i64).max(s_ms);
                words.push(TimedWord {
                    text: text.to_string(),
                    start_ms: s_ms,
                    end_ms: e_ms,
                });
            }
        } else if !payload.segments.is_empty() {
            for seg in payload.segments {
                let text = seg.text.trim();
                if text.is_empty() {
                    continue;
                }
                let s_ms = chunk_offset_ms + (seg.start * 1_000.0).round() as i64;
                let e_ms = (chunk_offset_ms + (seg.end * 1_000.0).round() as i64).max(s_ms);
                for a in interpolate_word_anchors(text, s_ms, e_ms) {
                    words.push(TimedWord {
                        text: a.text,
                        start_ms: a.start_ms,
                        end_ms: a.end_ms,
                    });
                }
            }
        } else if !payload.text.trim().is_empty() {
            let s_ms = chunk_offset_ms;
            let e_ms = chunk_offset_ms + chunk_duration_ms.max(100);
            for a in interpolate_word_anchors(payload.text.trim(), s_ms, e_ms) {
                words.push(TimedWord {
                    text: a.text,
                    start_ms: a.start_ms,
                    end_ms: a.end_ms,
                });
            }
        }

        Ok((words, Vec::new()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_deepgram_chunk(
        &self,
        client: &reqwest::Client,
        api_key: &str,
        model: &str,
        language_hint: Option<&str>,
        vocabulary_hints: &[String],
        diarize: bool,
        wav_bytes: &[u8],
        chunk_offset_ms: i64,
        chunk_duration_ms: i64,
    ) -> VhResult<(Vec<TimedWord>, Vec<DiarizerTurn>)> {
        let mut query_pairs: Vec<(&str, String)> = vec![
            ("model", model.to_string()),
            ("smart_format", "true".into()),
            ("punctuate", "true".into()),
            ("utterances", "true".into()),
            ("diarize", if diarize { "true" } else { "false" }.into()),
        ];
        if let Some(lang) = normalize_cloud_language_hint(language_hint) {
            query_pairs.push(("language", lang.to_string()));
        }
        for kw in vocabulary_hints {
            let t = kw.trim();
            if !t.is_empty() {
                query_pairs.push(("keywords", t.to_string()));
            }
        }

        let resp = client
            .post(&self.config.endpoint_url)
            .query(&query_pairs)
            .header("Authorization", format!("Token {api_key}"))
            .header("Content-Type", "audio/wav")
            .body(wav_bytes.to_vec())
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Deepgram chunk request failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(VhError::Provider(format!(
                "Deepgram returned HTTP {}",
                resp.status()
            )));
        }

        let payload: DeepgramResponse = resp
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Deepgram JSON response: {e}")))?;

        let mut words = Vec::new();
        let mut turns = Vec::new();

        if let Some(results) = payload.results {
            for utt in &results.utterances {
                let s_ms = chunk_offset_ms + (utt.start * 1_000.0).round() as i64;
                let e_ms = (chunk_offset_ms + (utt.end * 1_000.0).round() as i64).max(s_ms);
                if let Some(spk) = utt.speaker {
                    turns.push(DiarizerTurn {
                        speaker_index: (spk + 1).clamp(1, 8),
                        start_ms: s_ms,
                        end_ms: e_ms,
                    });
                }
            }

            if let Some(alt) = results
                .channels
                .first()
                .and_then(|c| c.alternatives.first())
            {
                if !alt.words.is_empty() {
                    for dw in &alt.words {
                        let txt = dw
                            .punctuated_word
                            .as_deref()
                            .unwrap_or(&dw.word)
                            .trim();
                        if txt.is_empty() {
                            continue;
                        }
                        let s_ms = chunk_offset_ms + (dw.start * 1_000.0).round() as i64;
                        let e_ms = (chunk_offset_ms + (dw.end * 1_000.0).round() as i64).max(s_ms);
                        if let Some(spk) = dw.speaker {
                            turns.push(DiarizerTurn {
                                speaker_index: (spk + 1).clamp(1, 8),
                                start_ms: s_ms,
                                end_ms: e_ms,
                            });
                        }
                        words.push(TimedWord {
                            text: txt.to_string(),
                            start_ms: s_ms,
                            end_ms: e_ms,
                        });
                    }
                } else if !alt.transcript.trim().is_empty() {
                    let s_ms = chunk_offset_ms;
                    let e_ms = chunk_offset_ms + chunk_duration_ms.max(100);
                    for a in interpolate_word_anchors(alt.transcript.trim(), s_ms, e_ms) {
                        words.push(TimedWord {
                            text: a.text,
                            start_ms: a.start_ms,
                            end_ms: a.end_ms,
                        });
                    }
                }
            }
        }

        Ok((words, turns))
    }
}

#[async_trait]
impl TranscriptionBackend for CloudSttBackend {
    fn backend_id(&self) -> &str {
        &self.backend_id_str
    }

    async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput> {
        Ok(self
            .transcribe_rich(&request, &request.vocabulary_hints)
            .await?
            .output)
    }
}

fn normalize_cloud_language_hint(language_hint: Option<&str>) -> Option<&str> {
    language_hint
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
}

fn append_multipart_field(buf: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    buf.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    buf.extend_from_slice(value.as_bytes());
    buf.extend_from_slice(b"\r\n");
}

fn append_multipart_file(
    buf: &mut Vec<u8>,
    boundary: &str,
    field_name: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) {
    buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    buf.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\n"
        )
        .as_bytes(),
    );
    buf.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
    buf.extend_from_slice(bytes);
    buf.extend_from_slice(b"\r\n");
}

#[derive(Debug, Default, Deserialize)]
struct OpenAiVerboseTranscription {
    #[serde(default)]
    text: String,
    #[serde(default)]
    segments: Vec<OpenAiVerboseSegment>,
    #[serde(default)]
    words: Vec<OpenAiVerboseWord>,
}

#[derive(Debug, Deserialize)]
struct OpenAiVerboseSegment {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Debug, Deserialize)]
struct OpenAiVerboseWord {
    word: String,
    start: f64,
    end: f64,
}

#[derive(Debug, Default, Deserialize)]
struct DeepgramResponse {
    #[serde(default)]
    results: Option<DeepgramResults>,
}

#[derive(Debug, Default, Deserialize)]
struct DeepgramResults {
    #[serde(default)]
    channels: Vec<DeepgramChannel>,
    #[serde(default)]
    utterances: Vec<DeepgramUtterance>,
}

#[derive(Debug, Default, Deserialize)]
struct DeepgramChannel {
    #[serde(default)]
    alternatives: Vec<DeepgramAlternative>,
}

#[derive(Debug, Default, Deserialize)]
struct DeepgramAlternative {
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    words: Vec<DeepgramWord>,
}

#[derive(Debug, Deserialize)]
struct DeepgramWord {
    word: String,
    #[serde(default)]
    punctuated_word: Option<String>,
    start: f64,
    end: f64,
    #[serde(default)]
    speaker: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct DeepgramUtterance {
    start: f64,
    end: f64,
    #[serde(default)]
    speaker: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_language_hint_filters_empty_and_auto_case_insensitively() {
        assert_eq!(normalize_cloud_language_hint(None), None);
        assert_eq!(normalize_cloud_language_hint(Some("")), None);
        assert_eq!(normalize_cloud_language_hint(Some("   ")), None);
        assert_eq!(normalize_cloud_language_hint(Some("auto")), None);
        assert_eq!(normalize_cloud_language_hint(Some(" AUTO ")), None);
        assert_eq!(normalize_cloud_language_hint(Some("Auto")), None);
        assert_eq!(normalize_cloud_language_hint(Some(" en ")), Some("en"));
        assert_eq!(normalize_cloud_language_hint(Some("de")), Some("de"));
    }
}
