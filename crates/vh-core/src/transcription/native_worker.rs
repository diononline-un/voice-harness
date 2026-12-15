//! Isolated `--worker` native GGUF speech-to-text & diarization engine powered by
//! `transcribe-cpp` `0.6.0` (vendored GGML C/C++).
//!
//! Invoked via `voice-harness --worker ...` from `LocalTranscribeCppBackend`:
//! - Redirects file descriptor `1` (`stdout`) to `stderr` during native C++/GGML init & inference
//!   so rogue native stdout writes can never corrupt the single-line `WorkerJsonResponse` frame.
//! - Uses `BackendMask::for_backend(Backend::Cpu)` under `--cpu-only` (preventing GPU driver init)
//!   and `init_backends_default()` under `--vulkan`.
//! - Segments long recordings at VAD silence boundaries (`<= 28 s`) via bundled `silero-vad-v6.2`
//!   so every curated GGUF architecture (`Parakeet`, `Cohere Transcribe 2`, `Whisper`, `Qwen3-ASR`,
//!   `Canary`, `SenseVoice`, `Granite`, `Voxtral`) decodes cleanly without hitting 30 s hard caps.
//! - Optionally runs `Nemotron-3-Diarization` on `--app-wav` when `--diarize-model` is present.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::error::{VhError, VhResult};
use crate::media::SCRATCH_SAMPLE_RATE_HZ;
use crate::models::CaptureKind;
use crate::transcript::interpolate_word_anchors;

use super::backends::{
    apply_linux_glibc_arena_tuning, WorkerJsonResponse, WorkerJsonWord,
};
use super::catalog::ensure_bundled_silero_vad_on_disk;
use super::dsp::{read_wav_16k_mono, DiarizerTurn};

#[derive(Debug, Clone)]
pub struct WorkerCliArgs {
    pub cpu_only: bool,
    pub model_path: PathBuf,
    pub vad_model_path: Option<PathBuf>,
    pub diarize_model_path: Option<PathBuf>,
    pub capture_kind: CaptureKind,
    pub capture_id: String,
    pub mic_wav_path: PathBuf,
    pub app_wav_path: Option<PathBuf>,
    pub language: Option<String>,
    pub vocabulary_hints: Vec<String>,
}

impl WorkerCliArgs {
    pub fn parse<I, S>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let tokens: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
        let mut cpu_only = true;
        let mut model_path: Option<PathBuf> = None;
        let mut vad_model_path: Option<PathBuf> = None;
        let mut diarize_model_path: Option<PathBuf> = None;
        let mut capture_kind = CaptureKind::CaptureSingle;
        let mut capture_id = String::from("cap-worker");
        let mut mic_wav_path: Option<PathBuf> = None;
        let mut app_wav_path: Option<PathBuf> = None;
        let mut language: Option<String> = None;
        let mut vocabulary_hints: Vec<String> = Vec::new();

        let mut i = 0;
        while i < tokens.len() {
            match tokens[i].as_str() {
                "--worker" => {}
                "--cpu-only" => cpu_only = true,
                "--vulkan" => cpu_only = false,
                "--model" => {
                    i += 1;
                    model_path = tokens.get(i).map(PathBuf::from);
                }
                "--vad-model" => {
                    i += 1;
                    vad_model_path = tokens.get(i).map(PathBuf::from);
                }
                "--diarize-model" => {
                    i += 1;
                    diarize_model_path = tokens.get(i).map(PathBuf::from);
                }
                "--capture-kind" => {
                    i += 1;
                    if let Some(raw) = tokens.get(i) {
                        capture_kind = raw.parse::<CaptureKind>().unwrap_or(CaptureKind::CaptureSingle);
                    }
                }
                "--capture-id" => {
                    i += 1;
                    if let Some(raw) = tokens.get(i) {
                        capture_id = raw.clone();
                    }
                }
                "--mic-wav" => {
                    i += 1;
                    mic_wav_path = tokens.get(i).map(PathBuf::from);
                }
                "--app-wav" => {
                    i += 1;
                    app_wav_path = tokens.get(i).map(PathBuf::from);
                }
                "--language" => {
                    i += 1;
                    if let Some(raw) = tokens.get(i) {
                        let trimmed = raw.trim();
                        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
                            language = Some(trimmed.to_string());
                        }
                    }
                }
                "--vocab-hints" => {
                    i += 1;
                    if let Some(raw) = tokens.get(i) {
                        vocabulary_hints = raw
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .collect();
                    }
                }
                _ => {}
            }
            i += 1;
        }

        let model_path = model_path.ok_or_else(|| "Missing required --model <gguf_path>".to_string())?;
        let mic_wav_path =
            mic_wav_path.ok_or_else(|| "Missing required --mic-wav <wav_path>".to_string())?;

        Ok(Self {
            cpu_only,
            model_path,
            vad_model_path,
            diarize_model_path,
            capture_kind,
            capture_id,
            mic_wav_path,
            app_wav_path,
            language,
            vocabulary_hints,
        })
    }
}

/// Entrypoint called from `src-tauri/src/main.rs` when `--worker` is present in `std::env::args()`.
/// Returns an OS process exit code (`0` on success, `1` on error with message on `stderr`).
pub fn run_cli_worker_from_env() -> i32 {
    run_cli_worker_from_args(std::env::args().skip(1))
}

pub fn run_cli_worker_from_args<I, S>(args: I) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    apply_linux_glibc_arena_tuning();

    let parsed = match WorkerCliArgs::parse(args) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("[voice-harness --worker] argument error: {msg}");
            return 1;
        }
    };

    // Duplicate stdout fd for clean JSON protocol output and point fd 1 -> stderr during FFI calls
    let mut json_writer = match redirect_stdout_to_stderr() {
        Ok(w) => w,
        Err(msg) => {
            eprintln!("[voice-harness --worker] stdout guard error: {msg}");
            return 1;
        }
    };

    match execute_worker_inference(&parsed) {
        Ok(response) => match serde_json::to_vec(&response) {
            Ok(bytes) => {
                if let Err(err) = json_writer.write_all(&bytes).and_then(|_| json_writer.write_all(b"\n")).and_then(|_| json_writer.flush()) {
                    eprintln!("[voice-harness --worker] failed writing JSON response: {err}");
                    1
                } else {
                    0
                }
            }
            Err(err) => {
                eprintln!("[voice-harness --worker] JSON serialization failed: {err}");
                1
            }
        },
        Err(err) => {
            eprintln!("[voice-harness --worker] {err}");
            1
        }
    }
}

#[cfg(unix)]
fn redirect_stdout_to_stderr() -> Result<Box<dyn Write>, String> {
    use std::os::unix::io::FromRawFd;
    // SAFETY: `dup(1)` duplicates stdout before `dup2(2, 1)` redirects fd 1 to stderr.
    unsafe {
        let saved_fd = libc::dup(libc::STDOUT_FILENO);
        if saved_fd < 0 {
            return Err(format!("dup(STDOUT_FILENO) failed: {}", std::io::Error::last_os_error()));
        }
        if libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) < 0 {
            let err = std::io::Error::last_os_error();
            let _ = libc::close(saved_fd);
            return Err(format!("dup2(STDERR, STDOUT) failed: {err}"));
        }
        Ok(Box::new(File::from_raw_fd(saved_fd)))
    }
}

#[cfg(not(unix))]
fn redirect_stdout_to_stderr() -> Result<Box<dyn Write>, String> {
    Ok(Box::new(std::io::stdout()))
}

fn measure_process_peak_rss_mib() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: zero-initialized `libc::rusage` populated by `getrusage(RUSAGE_SELF, ...)`.
        unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            if libc::getrusage(libc::RUSAGE_SELF, &mut usage) == 0 && usage.ru_maxrss > 0 {
                // On Linux `ru_maxrss` is reported in kilobytes.
                return Some(((usage.ru_maxrss as u64) / 1024).max(1) as u32);
            }
        }
    }
    None
}

#[cfg(feature = "native-stt")]
fn execute_worker_inference(args: &WorkerCliArgs) -> Result<WorkerJsonResponse, String> {
    use transcribe_cpp::{
        disable_logging, init_backends_default, init_backends_with, Backend, BackendMask,
        DiarizeOptions, Model, ModelOptions, RunOptions, SessionOptions, Transcript, VadOptions,
    };

    disable_logging();

    if !args.model_path.is_file() {
        return Err(format!(
            "Local GGUF model file '{}' does not exist on disk",
            args.model_path.display()
        ));
    }

    if args.cpu_only {
        init_backends_with(None::<&Path>, BackendMask::for_backend(Backend::Cpu))
            .map_err(|e| format!("Failed to initialize CPU backend: {e}"))?;
    } else {
        init_backends_default()
            .map_err(|e| format!("Failed to initialize compute backends: {e}"))?;
    }

    let started = Instant::now();
    let mic_pcm = read_wav_16k_mono(&args.mic_wav_path)
        .map_err(|e| format!("Failed reading mic WAV '{}': {e}", args.mic_wav_path.display()))?;
    let app_pcm_opt = match (args.capture_kind, args.app_wav_path.as_deref()) {
        (CaptureKind::CaptureMeeting, Some(p)) if p.is_file() => Some(
            read_wav_16k_mono(p)
                .map_err(|e| format!("Failed reading app WAV '{}': {e}", p.display()))?,
        ),
        _ => None,
    };

    let mut vad_session_opt = args
        .vad_model_path
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(|vad_path| {
            let vad_opts = ModelOptions {
                backend: Backend::Cpu,
                ..Default::default()
            };
            Model::load_with(vad_path, &vad_opts)
                .ok()
                .and_then(|m| m.vad_session().ok())
        });

    let asr_model_opts = ModelOptions {
        backend: if args.cpu_only {
            Backend::Cpu
        } else {
            Backend::Auto
        },
        ..Default::default()
    };
    let asr_model = Model::load_with(&args.model_path, &asr_model_opts)
        .map_err(|e| format!("Failed to load ASR GGUF '{}': {e}", args.model_path.display()))?;

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 16) as i32)
        .unwrap_or(4);
    let mut asr_session = asr_model
        .session_with(&SessionOptions {
            n_threads: threads,
            ..Default::default()
        })
        .map_err(|e| format!("Failed to open ASR session: {e}"))?;

    let run_opts = RunOptions {
        language: args.language.clone(),
        vocabulary: args.vocabulary_hints.clone(),
        ..Default::default()
    };

    let transcribe_track = |pcm: &[f32],
                            vad_sess: &mut Option<transcribe_cpp::VadSession>,
                            asr_sess: &mut transcribe_cpp::Session|
     -> Result<Vec<WorkerJsonWord>, String> {
        if pcm.is_empty() {
            return Ok(Vec::new());
        }

        // Segment speech via Silero VAD (`max_speech_ms = 28_000`) so silence is skipped
        // and long recordings never exceed 30-second encoder windows.
        let spans_samples: Vec<(usize, usize)> = if let Some(ref mut vad) = vad_sess {
            let vad_cfg = VadOptions {
                max_speech_ms: 28_000,
                min_silence_ms: 350,
                speech_pad_ms: 160,
                ..Default::default()
            };
            match vad.run(pcm, &vad_cfg) {
                Ok(res) => res
                    .segments
                    .into_iter()
                    .filter_map(|seg| {
                        let s = (seg.start_sample.max(0) as usize).min(pcm.len());
                        let e = (seg.end_sample.max(0) as usize).min(pcm.len());
                        (e > s + 320).then_some((s, e))
                    })
                    .collect(),
                Err(_) => chunk_fixed_windows(pcm.len(), 28 * SCRATCH_SAMPLE_RATE_HZ as usize),
            }
        } else {
            chunk_fixed_windows(pcm.len(), 28 * SCRATCH_SAMPLE_RATE_HZ as usize)
        };

        let mut words_out = Vec::new();
        for (start_sample, end_sample) in spans_samples {
            let slice = &pcm[start_sample..end_sample];
            let offset_ms = ((start_sample as i64) * 1_000) / (SCRATCH_SAMPLE_RATE_HZ as i64);
            let span_end_ms = ((end_sample as i64) * 1_000) / (SCRATCH_SAMPLE_RATE_HZ as i64);

            let transcript: Transcript = match asr_sess.run(slice, &run_opts) {
                Ok(t) => t,
                Err(transcribe_cpp::Error::Unsupported(_)) if run_opts.language.is_some() => {
                    let mut fallback_opts = run_opts.clone();
                    fallback_opts.language = None;
                    match asr_sess.run(slice, &fallback_opts) {
                        Ok(t) => t,
                        Err(err) => {
                            if let Some(partial) = err.partial() {
                                partial.clone()
                            } else {
                                return Err(format!("ASR run failed: {err}"));
                            }
                        }
                    }
                }
                Err(transcribe_cpp::Error::InputTooShort(_)) => continue,
                Err(err) => {
                    if let Some(partial) = err.partial() {
                        partial.clone()
                    } else {
                        return Err(format!("ASR run failed: {err}"));
                    }
                }
            };

            append_transcript_words(&mut words_out, &transcript, offset_ms, span_end_ms);
        }

        Ok(words_out)
    };

    let mic_words = transcribe_track(&mic_pcm, &mut vad_session_opt, &mut asr_session)?;
    let app_words = match app_pcm_opt.as_deref() {
        Some(app_pcm) => transcribe_track(app_pcm, &mut vad_session_opt, &mut asr_session)?,
        None => Vec::new(),
    };

    // Release ASR session & model before optional Nemotron diarization to minimize peak RSS
    drop(asr_session);
    drop(asr_model);

    let mut diarizer_turns: Vec<DiarizerTurn> = Vec::new();
    if let (Some(app_pcm), Some(diar_path)) =
        (app_pcm_opt.as_deref(), args.diarize_model_path.as_deref())
    {
        if !app_words.is_empty() && diar_path.is_file() {
            let diar_opts = ModelOptions {
                backend: Backend::Cpu,
                ..Default::default()
            };
            if let Ok(diar_model) = Model::load_with(diar_path, &diar_opts) {
                if let Ok(mut diar_sess) = diar_model.diarize_session() {
                    if let Ok(segs) = diar_sess.run(app_pcm, &DiarizeOptions::default()) {
                        for seg in segs {
                            if seg.t1_ms > seg.t0_ms {
                                diarizer_turns.push(DiarizerTurn {
                                    speaker_index: seg.speaker_id.max(1) as usize,
                                    start_ms: seg.t0_ms,
                                    end_ms: seg.t1_ms,
                                });
                            }
                        }
                        diarizer_turns.sort_by_key(|t| (t.start_ms, t.end_ms));
                    }
                }
            }
        }
    }

    let audio_secs = (mic_pcm
        .len()
        .max(app_pcm_opt.as_ref().map(|a| a.len()).unwrap_or(0)) as f32
        / SCRATCH_SAMPLE_RATE_HZ as f32)
        .max(0.1);
    let elapsed_secs = started.elapsed().as_secs_f32().max(0.001);
    let rtf_x = (audio_secs / elapsed_secs).clamp(0.1, 250.0);

    Ok(WorkerJsonResponse {
        native_inference: true,
        model_label: None,
        rtf_x: Some(rtf_x),
        peak_rss_mib: measure_process_peak_rss_mib(),
        mic_words,
        app_words,
        diarizer_turns,
        blocks: Vec::new(),
    })
}

#[cfg(not(feature = "native-stt"))]
fn execute_worker_inference(_args: &WorkerCliArgs) -> Result<WorkerJsonResponse, String> {
    Err("voice-harness was compiled without the 'native-stt' Cargo feature".into())
}

#[cfg(feature = "native-stt")]
fn chunk_fixed_windows(total_samples: usize, window_samples: usize) -> Vec<(usize, usize)> {
    let step = window_samples.max(16_000);
    let mut out = Vec::new();
    let mut cur = 0;
    while cur < total_samples {
        let end = (cur + step).min(total_samples);
        if end > cur {
            out.push((cur, end));
        }
        cur = end;
    }
    out
}

#[cfg(feature = "native-stt")]
fn append_transcript_words(
    out: &mut Vec<WorkerJsonWord>,
    transcript: &transcribe_cpp::Transcript,
    offset_ms: i64,
    span_end_ms: i64,
) {
    if !transcript.words.is_empty() {
        for w in &transcript.words {
            let clean = w.text.trim();
            if clean.is_empty() {
                continue;
            }
            let start_ms = offset_ms + w.t0_ms.max(0);
            let end_ms = (offset_ms + w.t1_ms.max(w.t0_ms)).max(start_ms + 20);
            out.push(WorkerJsonWord {
                text: clean.to_string(),
                start_ms,
                end_ms,
            });
        }
        return;
    }

    if !transcript.segments.is_empty() {
        for seg in &transcript.segments {
            let clean = seg.text.trim();
            if clean.is_empty() {
                continue;
            }
            let s0 = offset_ms + seg.t0_ms.max(0);
            let s1 = if seg.t1_ms > seg.t0_ms {
                offset_ms + seg.t1_ms
            } else {
                span_end_ms.max(s0 + 100)
            };
            for anchor in interpolate_word_anchors(clean, s0, s1) {
                out.push(WorkerJsonWord {
                    text: anchor.text,
                    start_ms: anchor.start_ms,
                    end_ms: anchor.end_ms,
                });
            }
        }
        return;
    }

    let clean_text = transcript.text.trim();
    if !clean_text.is_empty() {
        let end_ms = span_end_ms.max(offset_ms + 100);
        for anchor in interpolate_word_anchors(clean_text, offset_ms, end_ms) {
            out.push(WorkerJsonWord {
                text: anchor.text,
                start_ms: anchor.start_ms,
                end_ms: anchor.end_ms,
            });
        }
    }
}

/// Verifies that the linked C++/GGML `transcribe-cpp` `0.6.0` engine loads the bundled
/// 1.2 MiB `silero-vad-v6.2.gguf` v3 asset and executes a real `VadSession::run` pass.
pub fn verify_native_silero_vad_inference(temp_models_dir: &Path) -> VhResult<usize> {
    #[cfg(feature = "native-stt")]
    {
        use transcribe_cpp::{disable_logging, Backend, Model, ModelOptions, VadOptions};

        disable_logging();
        let vad_path = ensure_bundled_silero_vad_on_disk(temp_models_dir)?;
        let model = Model::load_with(
            &vad_path,
            &ModelOptions {
                backend: Backend::Cpu,
                ..Default::default()
            },
        )
        .map_err(|e| VhError::Provider(format!("Native Silero VAD load failed: {e}")))?;
        let mut vad = model
            .vad_session()
            .map_err(|e| VhError::Provider(format!("Native Silero VAD session init failed: {e}")))?;

        // 1.0 s of silence at 16 kHz -> 0 speech segments, non-empty frame probability vector
        let silence = vec![0.0_f32; SCRATCH_SAMPLE_RATE_HZ as usize];
        let res = vad
            .run(&silence, &VadOptions::default())
            .map_err(|e| VhError::Provider(format!("Native Silero VAD run failed: {e}")))?;
        if res.probs.is_empty() {
            return Err(VhError::Provider(
                "Expected non-empty Silero VAD frame probabilities".into(),
            ));
        }
        if !res.segments.is_empty() {
            return Err(VhError::Provider(
                "Expected zero VAD speech segments on pure digital silence".into(),
            ));
        }
        Ok(res.probs.len())
    }
    #[cfg(not(feature = "native-stt"))]
    {
        let _ = temp_models_dir;
        Ok(0)
    }
}
