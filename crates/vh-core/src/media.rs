//! Audio & video Capture probing, hybrid 16 kHz scratch extraction (`symphonia` + `libopus` + `rubato`
//! primary path with `ffmpeg` CLI fallback), and 20 Hz perceptual `u8` waveform peak generation.

use chrono::{DateTime, Utc};
use rubato::{FftFixedInOut, Resampler};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{
    CodecRegistry, CodecType, DecoderOptions, CODEC_TYPE_NULL,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, Track};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia_adapter_libopus::OpusDecoder;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::models::{Area, CaptureDetail, CaptureKind, MediaStorageKind, MediaType};
use crate::service::{
    attach_tag_in_conn, normalize_optional_str, normalize_tag, rebuild_capture_fts, VhService,
};

/// Files strictly larger than 100 MiB (`100 * 1024 * 1024` bytes) default to `Link in-place`
/// (`MediaStorageKind::Linked`) to prevent multi-gigabyte disk duplication.
pub const LINK_IN_PLACE_THRESHOLD_BYTES: u64 = 100 * 1024 * 1024;

/// Target sample rate for post-recording STT / Silero-VAD scratch audio (`16,000 Hz`).
pub const SCRATCH_SAMPLE_RATE_HZ: u32 = 16_000;

/// 20 Hz waveform peak resolution = 50 ms buckets = 800 samples at 16,000 Hz.
pub const WAVEFORM_BUCKET_SAMPLES_16K: usize = 800;

/// Perceptual dBFS floor mapped linearly onto `0..=255` (`[-55 dBFS, 0 dBFS]`).
pub const WAVEFORM_FLOOR_DBFS: f32 = -55.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioTrackRole {
    Mic,
    App,
    Mixed,
    Ignore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrackAssignment {
    pub stream_index: usize,
    pub role: AudioTrackRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedAudioTrack {
    pub stream_index: usize,
    pub track_id: u32,
    pub codec: String,
    pub channels: u32,
    pub sample_rate_hz: u32,
    pub label: Option<String>,
    pub suggested_role: AudioTrackRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbeResult {
    pub path: String,
    pub file_name: String,
    pub extension: String,
    pub file_size_bytes: u64,
    pub media_type: MediaType,
    pub mime_type: String,
    pub duration_ms: i64,
    pub audio_tracks: Vec<ProbedAudioTrack>,
    pub default_storage_kind: MediaStorageKind,
    pub exceeds_copy_threshold: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestMediaRequest {
    pub workspace_id: String,
    pub source_path: PathBuf,
    pub title: Option<String>,
    pub area: Option<Area>,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub capture_kind: Option<CaptureKind>,
    pub storage_kind: Option<MediaStorageKind>,
    pub track_assignments: Vec<AudioTrackAssignment>,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub recorded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestMediaResult {
    pub capture: CaptureDetail,
    pub mic_scratch_wav_path: PathBuf,
    pub app_scratch_wav_path: Option<PathBuf>,
    pub used_ffmpeg_fallback: bool,
}

#[derive(Debug, Clone)]
pub struct ExtractedScratchArtifacts {
    pub mic_scratch_wav_path: PathBuf,
    pub app_scratch_wav_path: Option<PathBuf>,
    pub duration_ms: i64,
    pub waveform_peaks_20hz: Vec<u8>,
    pub waveform_channels: i64,
    pub used_ffmpeg_fallback: bool,
}

pub fn default_storage_kind_for_size(file_size_bytes: u64) -> MediaStorageKind {
    if file_size_bytes > LINK_IN_PLACE_THRESHOLD_BYTES {
        MediaStorageKind::Linked
    } else {
        MediaStorageKind::Managed
    }
}

pub fn mime_type_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "opus" => "audio/opus",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

pub fn media_type_for_extension(ext: &str) -> MediaType {
    match ext {
        "mp4" | "m4v" | "mkv" | "webm" | "mov" => MediaType::Video,
        _ => MediaType::Audio,
    }
}

/// Maps a linear peak amplitude (`0.0..=1.0+`) onto `[-55 dBFS, 0 dBFS] -> 0..=255`.
pub fn amplitude_to_perceptual_u8(peak_abs: f32) -> u8 {
    if !peak_abs.is_finite() || peak_abs <= 1e-5 {
        return 0;
    }
    let db = 20.0 * peak_abs.log10();
    if db <= WAVEFORM_FLOOR_DBFS {
        return 0;
    }
    let norm = ((db - WAVEFORM_FLOOR_DBFS) / (-WAVEFORM_FLOOR_DBFS)).clamp(0.0, 1.0);
    (norm * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Computes 20 Hz (`50 ms` = 800 samples @ 16 kHz) mono perceptual `u8` waveform peaks.
pub fn compute_waveform_peaks_20hz(samples_16k: &[f32]) -> Vec<u8> {
    if samples_16k.is_empty() {
        return Vec::new();
    }
    samples_16k
        .chunks(WAVEFORM_BUCKET_SAMPLES_16K)
        .map(|bucket| {
            let max_abs = bucket.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
            amplitude_to_perceptual_u8(max_abs)
        })
        .collect()
}

/// Computes interleaved 2-channel (`[mic_u8, app_u8, ...]`) 20 Hz perceptual `u8` waveform peaks.
pub fn compute_interleaved_dual_peaks_20hz(ch0_16k: &[f32], ch1_16k: &[f32]) -> Vec<u8> {
    let max_len = ch0_16k.len().max(ch1_16k.len());
    if max_len == 0 {
        return Vec::new();
    }
    let buckets = max_len.div_ceil(WAVEFORM_BUCKET_SAMPLES_16K);
    let mut out = Vec::with_capacity(buckets * 2);
    for b in 0..buckets {
        let start = b * WAVEFORM_BUCKET_SAMPLES_16K;
        let p0 = if start < ch0_16k.len() {
            let end = (start + WAVEFORM_BUCKET_SAMPLES_16K).min(ch0_16k.len());
            let max_abs = ch0_16k[start..end]
                .iter()
                .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
            amplitude_to_perceptual_u8(max_abs)
        } else {
            0
        };
        let p1 = if start < ch1_16k.len() {
            let end = (start + WAVEFORM_BUCKET_SAMPLES_16K).min(ch1_16k.len());
            let max_abs = ch1_16k[start..end]
                .iter()
                .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
            amplitude_to_perceptual_u8(max_abs)
        } else {
            0
        };
        out.push(p0);
        out.push(p1);
    }
    out
}

fn build_codec_registry() -> CodecRegistry {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_all::<OpusDecoder>();
    registry
}

fn codec_type_label(codec: CodecType) -> String {
    use symphonia::core::codecs::*;
    if codec == CODEC_TYPE_OPUS {
        "opus".into()
    } else if codec == CODEC_TYPE_FLAC {
        "flac".into()
    } else if codec == CODEC_TYPE_MP3 || codec == CODEC_TYPE_MP2 || codec == CODEC_TYPE_MP1 {
        "mp3".into()
    } else if codec == CODEC_TYPE_AAC {
        "aac".into()
    } else if codec == CODEC_TYPE_ALAC {
        "alac".into()
    } else if codec == CODEC_TYPE_VORBIS {
        "vorbis".into()
    } else if codec == CODEC_TYPE_EAC3 || codec == CODEC_TYPE_AC4 {
        "eac3".into()
    } else if codec != CODEC_TYPE_NULL {
        "pcm".into()
    } else {
        "unknown".into()
    }
}

fn is_symphonia_audio_track(track: &Track) -> bool {
    track.codec_params.sample_rate.is_some()
        || track.codec_params.channels.is_some()
        || track.codec_params.codec != CODEC_TYPE_NULL
}

fn assign_suggested_roles(tracks: &mut [ProbedAudioTrack]) {
    if tracks.len() >= 2 {
        tracks[0].suggested_role = AudioTrackRole::Mic;
        tracks[1].suggested_role = AudioTrackRole::App;
        for t in tracks.iter_mut().skip(2) {
            t.suggested_role = AudioTrackRole::Ignore;
        }
    } else if let Some(first) = tracks.first_mut() {
        first.suggested_role = AudioTrackRole::Mixed;
    }
}

/// Probes a local `.opus`, `.wav`, `.flac`, `.mp3`, `.mp4`, or `.mkv` file, inspecting file size,
/// container media type, duration, audio tracks, and default storage mode (`> 100 MiB` -> `Linked`).
pub fn probe_media_file(path: impl AsRef<Path>) -> VhResult<MediaProbeResult> {
    let path = path.as_ref();
    if !path.exists() {
        return Err(VhError::NotFound(format!(
            "Media file '{}' does not exist",
            path.display()
        )));
    }
    let meta = fs::metadata(path)?;
    let file_size_bytes = meta.len();
    let exceeds_copy_threshold = file_size_bytes > LINK_IN_PLACE_THRESHOLD_BYTES;
    let default_storage_kind = default_storage_kind_for_size(file_size_bytes);

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("capture")
        .to_string();
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime_type = mime_type_for_path(path).to_string();
    let mut media_type = media_type_for_extension(&extension);

    let symphonia_attempt = probe_via_symphonia(path, &extension);
    let (mut audio_tracks, mut duration_ms) = match symphonia_attempt {
        Ok((tracks, dur_ms)) if !tracks.is_empty() && dur_ms > 0 => (tracks, dur_ms),
        Ok((sym_tracks, sym_dur)) => {
            if let Ok((ff_tracks, ff_dur, has_video)) = probe_via_ffprobe(path) {
                if has_video {
                    media_type = MediaType::Video;
                }
                let tracks = if !ff_tracks.is_empty() {
                    ff_tracks
                } else {
                    sym_tracks
                };
                let dur = if ff_dur > 0 { ff_dur } else { sym_dur };
                (tracks, dur)
            } else {
                (sym_tracks, sym_dur)
            }
        }
        Err(_) => {
            let (ff_tracks, ff_dur, has_video) = probe_via_ffprobe(path)?;
            if has_video {
                media_type = MediaType::Video;
            }
            (ff_tracks, ff_dur)
        }
    };

    assign_suggested_roles(&mut audio_tracks);
    if duration_ms < 0 {
        duration_ms = 0;
    }

    Ok(MediaProbeResult {
        path: path.to_string_lossy().into_owned(),
        file_name,
        extension,
        file_size_bytes,
        media_type,
        mime_type,
        duration_ms,
        audio_tracks,
        default_storage_kind,
        exceeds_copy_threshold,
    })
}

fn probe_via_symphonia(path: &Path, ext: &str) -> Result<(Vec<ProbedAudioTrack>, i64), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if !ext.is_empty() {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;

    let mut format = probed.format;
    let mut tracks = Vec::new();
    let mut max_duration_ms: i64 = 0;
    let mut first_audio_track_id_and_tb = None;

    for track in format.tracks() {
        if !is_symphonia_audio_track(track) {
            continue;
        }
        let cp = &track.codec_params;
        let sample_rate_hz = cp.sample_rate.unwrap_or(48_000);
        let channels = cp.channels.map(|c| c.count() as u32).unwrap_or(1);

        if let (Some(tb), Some(n_frames)) = (cp.time_base, cp.n_frames) {
            let t = tb.calc_time(n_frames);
            let ms = (t.seconds as i64 * 1_000) + (t.frac * 1_000.0).round() as i64;
            max_duration_ms = max_duration_ms.max(ms);
        } else if let Some(n_frames) = cp.n_frames {
            if sample_rate_hz > 0 {
                let ms = ((n_frames as f64 / sample_rate_hz as f64) * 1_000.0).round() as i64;
                max_duration_ms = max_duration_ms.max(ms);
            }
        }

        if first_audio_track_id_and_tb.is_none() {
            first_audio_track_id_and_tb = Some((track.id, cp.time_base, sample_rate_hz));
        }

        let stream_index = tracks.len();
        tracks.push(ProbedAudioTrack {
            stream_index,
            track_id: track.id,
            codec: codec_type_label(cp.codec),
            channels,
            sample_rate_hz,
            label: track.language.clone(),
            suggested_role: AudioTrackRole::Mixed,
        });
    }

    // If header omitted n_frames (common in Ogg Opus & Matroska), scan packet timestamps without decoding
    if max_duration_ms == 0 {
        if let Some((target_id, tb_opt, sr)) = first_audio_track_id_and_tb {
            let mut max_end_ts: u64 = 0;
            loop {
                match format.next_packet() {
                    Ok(pkt) => {
                        if pkt.track_id() == target_id {
                            max_end_ts = max_end_ts.max(pkt.ts().saturating_add(pkt.dur()));
                        }
                    }
                    Err(SymphoniaError::IoError(ref io_err))
                        if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        break;
                    }
                    Err(_) => break,
                }
            }
            if max_end_ts > 0 {
                if let Some(tb) = tb_opt {
                    let t = tb.calc_time(max_end_ts);
                    max_duration_ms =
                        (t.seconds as i64 * 1_000) + (t.frac * 1_000.0).round() as i64;
                } else if sr > 0 {
                    max_duration_ms = ((max_end_ts as f64 / sr as f64) * 1_000.0).round() as i64;
                }
            }
        }
    }

    Ok((tracks, max_duration_ms))
}

fn probe_via_ffprobe(path: &Path) -> VhResult<(Vec<ProbedAudioTrack>, i64, bool)> {
    let output = Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path)
        .output()
        .map_err(|e| {
            VhError::Provider(format!(
                "Failed to spawn ffprobe fallback for '{}': {e}",
                path.display()
            ))
        })?;

    if !output.status.success() {
        return Err(VhError::Validation(format!(
            "Unable to probe media file '{}': {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let root: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let mut duration_ms = root
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .map(|secs| (secs * 1_000.0).round() as i64)
        .unwrap_or(0);

    let mut tracks = Vec::new();
    let mut has_video = false;
    if let Some(streams) = root.get("streams").and_then(|s| s.as_array()) {
        for s in streams {
            let codec_type = s.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
            if codec_type == "video" {
                has_video = true;
                continue;
            }
            if codec_type != "audio" {
                continue;
            }
            if duration_ms == 0 {
                if let Some(d) = s
                    .get("duration")
                    .and_then(|v| v.as_str())
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    duration_ms = (d * 1_000.0).round() as i64;
                }
            }
            let track_id = s.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let codec = s
                .get("codec_name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            let channels = s.get("channels").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let sample_rate_hz = s
                .get("sample_rate")
                .and_then(|v| v.as_str())
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(48_000);
            let label = s
                .get("tags")
                .and_then(|t| t.get("title").or_else(|| t.get("language")))
                .and_then(|v| v.as_str())
                .map(str::to_string);

            let stream_index = tracks.len();
            tracks.push(ProbedAudioTrack {
                stream_index,
                track_id,
                codec,
                channels,
                sample_rate_hz,
                label,
                suggested_role: AudioTrackRole::Mixed,
            });
        }
    }

    Ok((tracks, duration_ms, has_video))
}

#[allow(dead_code)]
enum SymphoniaDecodeError {
    Unsupported(String),
    Fatal(String),
}

fn resample_mono_to_16k(samples: &[f32], src_rate: u32) -> VhResult<Vec<f32>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    if src_rate == SCRATCH_SAMPLE_RATE_HZ || src_rate == 0 {
        return Ok(samples.to_vec());
    }

    let expected_out = ((samples.len() as u64 * SCRATCH_SAMPLE_RATE_HZ as u64
        + (src_rate as u64 / 2))
        / src_rate as u64) as usize;

    let mut resampler = FftFixedInOut::<f32>::new(
        src_rate as usize,
        SCRATCH_SAMPLE_RATE_HZ as usize,
        1024,
        1,
    )
    .map_err(|e| VhError::Validation(format!("Failed to construct 16 kHz resampler: {e}")))?;

    let chunk_in = resampler.input_frames_next();
    let chunk_out = resampler.output_frames_max();
    let delay = resampler.output_delay();

    let mut out = Vec::with_capacity(expected_out + chunk_out * 2);
    let mut out_buf = vec![vec![0.0_f32; chunk_out]; 1];

    let mut pos = 0;
    while pos + chunk_in <= samples.len() {
        let slice = &samples[pos..pos + chunk_in];
        let (_, written) = resampler
            .process_into_buffer(&[slice], &mut out_buf, None)
            .map_err(|e| VhError::Validation(format!("Resample step failed: {e}")))?;
        out.extend_from_slice(&out_buf[0][..written]);
        pos += chunk_in;
    }

    // Pad remainder + enough zero chunks to flush filter output_delay()
    let mut tail = Vec::with_capacity(chunk_in);
    if pos < samples.len() {
        tail.extend_from_slice(&samples[pos..]);
    }
    tail.resize(chunk_in, 0.0);
    let (_, written) = resampler
        .process_into_buffer(&[tail.as_slice()], &mut out_buf, None)
        .map_err(|e| VhError::Validation(format!("Resample tail failed: {e}")))?;
    out.extend_from_slice(&out_buf[0][..written]);

    let zeros = vec![0.0_f32; chunk_in];
    while out.len() < delay + expected_out {
        let (_, written) = resampler
            .process_into_buffer(&[zeros.as_slice()], &mut out_buf, None)
            .map_err(|e| VhError::Validation(format!("Resample flush failed: {e}")))?;
        if written == 0 {
            break;
        }
        out.extend_from_slice(&out_buf[0][..written]);
    }

    let trimmed = if out.len() > delay {
        let end = (delay + expected_out).min(out.len());
        out[delay..end].to_vec()
    } else {
        out
    };
    Ok(trimmed)
}

fn append_decoded_mono(decoded: AudioBufferRef<'_>, dst: &mut Vec<f32>, out_rate: &mut u32) {
    let spec = *decoded.spec();
    if spec.rate > 0 {
        *out_rate = spec.rate;
    }
    let ch_count = spec.channels.count().max(1);
    let frames = decoded.frames();
    if frames == 0 {
        return;
    }
    let mut sample_buf = SampleBuffer::<f32>::new(frames as u64, spec);
    sample_buf.copy_interleaved_ref(decoded);
    let interleaved = sample_buf.samples();

    if ch_count == 1 {
        dst.extend_from_slice(interleaved);
    } else {
        let inv = 1.0 / (ch_count as f32);
        for frame in interleaved.chunks_exact(ch_count) {
            let sum: f32 = frame.iter().copied().sum();
            dst.push(sum * inv);
        }
    }
}

fn decode_streams_via_symphonia(
    path: &Path,
    mic_stream_idx: usize,
    app_stream_idx: Option<usize>,
) -> Result<(Vec<f32>, Option<Vec<f32>>), SymphoniaDecodeError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let file = File::open(path).map_err(|e| SymphoniaDecodeError::Fatal(e.to_string()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if !ext.is_empty() {
        hint.with_extension(&ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| match e {
            SymphoniaError::Unsupported(msg) => SymphoniaDecodeError::Unsupported(msg.to_string()),
            other => SymphoniaDecodeError::Fatal(other.to_string()),
        })?;

    let mut format = probed.format;
    let audio_tracks: Vec<(u32, symphonia::core::codecs::CodecParameters)> = format
        .tracks()
        .iter()
        .filter(|t| is_symphonia_audio_track(t))
        .map(|t| (t.id, t.codec_params.clone()))
        .collect();

    if mic_stream_idx >= audio_tracks.len() {
        return Err(SymphoniaDecodeError::Unsupported(format!(
            "Requested audio stream {mic_stream_idx} not exposed by Symphonia demuxer (found {})",
            audio_tracks.len()
        )));
    }
    if let Some(app_idx) = app_stream_idx {
        if app_idx >= audio_tracks.len() {
            return Err(SymphoniaDecodeError::Unsupported(format!(
                "Requested app audio stream {app_idx} not exposed by Symphonia demuxer"
            )));
        }
    }

    let registry = build_codec_registry();
    let (mic_track_id, ref mic_params) = audio_tracks[mic_stream_idx];
    let mut mic_decoder = registry
        .make(mic_params, &DecoderOptions::default())
        .map_err(|e| match e {
            SymphoniaError::Unsupported(msg) => SymphoniaDecodeError::Unsupported(msg.to_string()),
            other => SymphoniaDecodeError::Fatal(other.to_string()),
        })?;
    let mut mic_rate = mic_params.sample_rate.unwrap_or(48_000);
    let mut mic_raw: Vec<f32> = Vec::new();

    let mut app_decoder_opt = if let Some(app_idx) = app_stream_idx {
        let (app_track_id, ref app_params) = audio_tracks[app_idx];
        let dec = registry
            .make(app_params, &DecoderOptions::default())
            .map_err(|e| match e {
                SymphoniaError::Unsupported(msg) => {
                    SymphoniaDecodeError::Unsupported(msg.to_string())
                }
                other => SymphoniaDecodeError::Fatal(other.to_string()),
            })?;
        let rate = app_params.sample_rate.unwrap_or(48_000);
        Some((app_track_id, dec, rate, Vec::<f32>::new()))
    } else {
        None
    };

    loop {
        let packet = match format.next_packet() {
            Ok(pkt) => pkt,
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                mic_decoder.reset();
                if let Some((_, ref mut dec, _, _)) = app_decoder_opt {
                    dec.reset();
                }
                continue;
            }
            Err(SymphoniaError::Unsupported(msg)) => {
                return Err(SymphoniaDecodeError::Unsupported(msg.to_string()));
            }
            Err(other) => return Err(SymphoniaDecodeError::Fatal(other.to_string())),
        };

        let pid = packet.track_id();
        if pid == mic_track_id {
            match mic_decoder.decode(&packet) {
                Ok(decoded) => append_decoded_mono(decoded, &mut mic_raw, &mut mic_rate),
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::Unsupported(msg)) => {
                    return Err(SymphoniaDecodeError::Unsupported(msg.to_string()));
                }
                Err(other) => return Err(SymphoniaDecodeError::Fatal(other.to_string())),
            }
        } else if let Some((app_id, ref mut app_dec, ref mut app_rate, ref mut app_raw)) =
            app_decoder_opt
        {
            if pid == app_id {
                match app_dec.decode(&packet) {
                    Ok(decoded) => append_decoded_mono(decoded, app_raw, app_rate),
                    Err(SymphoniaError::DecodeError(_)) => continue,
                    Err(SymphoniaError::Unsupported(msg)) => {
                        return Err(SymphoniaDecodeError::Unsupported(msg.to_string()));
                    }
                    Err(other) => return Err(SymphoniaDecodeError::Fatal(other.to_string())),
                }
            }
        }
    }

    let mic_16k = resample_mono_to_16k(&mic_raw, mic_rate)
        .map_err(|e| SymphoniaDecodeError::Fatal(e.to_string()))?;

    let app_16k = if let Some((_, _, app_rate, app_raw)) = app_decoder_opt {
        Some(
            resample_mono_to_16k(&app_raw, app_rate)
                .map_err(|e| SymphoniaDecodeError::Fatal(e.to_string()))?,
        )
    } else {
        None
    };

    Ok((mic_16k, app_16k))
}

fn decode_stream_via_ffmpeg_cli(path: &Path, stream_index: usize) -> VhResult<Vec<f32>> {
    let map_spec = format!("0:a:{stream_index}");
    let output = Command::new("ffmpeg")
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg(&map_spec)
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg(SCRATCH_SAMPLE_RATE_HZ.to_string())
        .arg("-f")
        .arg("f32le")
        .arg("pipe:1")
        .output()
        .map_err(|e| {
            VhError::Provider(format!(
                "Failed to spawn ffmpeg CLI fallback for '{}': {e}",
                path.display()
            ))
        })?;

    if !output.status.success() {
        return Err(VhError::Provider(format!(
            "ffmpeg CLI fallback failed for '{}' (stream {map_spec}): {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let samples: Vec<f32> = output
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    Ok(samples)
}

/// Writes mono 16,000 Hz `f32` samples to a standard 16-bit PCM RIFF `.wav` scratch file.
pub fn write_scratch_wav_16k(path: &Path, samples_16k: &[f32]) -> VhResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let data_len = (samples_16k.len() * 2) as u32;
    let riff_len = 36_u32.saturating_add(data_len);
    let byte_rate = SCRATCH_SAMPLE_RATE_HZ * 2;

    let mut f = File::create(path)?;
    f.write_all(b"RIFF")?;
    f.write_all(&riff_len.to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16_u32.to_le_bytes())?;
    f.write_all(&1_u16.to_le_bytes())?; // PCM
    f.write_all(&1_u16.to_le_bytes())?; // 1 channel (mono)
    f.write_all(&SCRATCH_SAMPLE_RATE_HZ.to_le_bytes())?;
    f.write_all(&byte_rate.to_le_bytes())?;
    f.write_all(&2_u16.to_le_bytes())?; // block align
    f.write_all(&16_u16.to_le_bytes())?; // 16-bit
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;

    let mut pcm_buf = Vec::with_capacity(samples_16k.len() * 2);
    for &s in samples_16k {
        let clamped = if s.is_finite() {
            s.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let v = (clamped * i16::MAX as f32).round() as i16;
        pcm_buf.extend_from_slice(&v.to_le_bytes());
    }
    f.write_all(&pcm_buf)?;
    Ok(())
}

pub fn extract_scratch_and_waveform(
    source_path: &Path,
    scratch_dir: &Path,
    capture_id: &str,
    probed_tracks: &[ProbedAudioTrack],
    track_assignments: &[AudioTrackAssignment],
) -> VhResult<ExtractedScratchArtifacts> {
    if probed_tracks.is_empty() {
        return Err(VhError::Validation(format!(
            "Media file '{}' contains no decodable audio tracks",
            source_path.display()
        )));
    }

    // Resolve Mic vs App stream indices from user assignments (or single mixed stream 0)
    let mut mic_idx: Option<usize> = None;
    let mut app_idx: Option<usize> = None;

    for assign in track_assignments {
        if assign.stream_index >= probed_tracks.len() {
            continue;
        }
        match assign.role {
            AudioTrackRole::Mic if mic_idx.is_none() => mic_idx = Some(assign.stream_index),
            AudioTrackRole::App if app_idx.is_none() => app_idx = Some(assign.stream_index),
            AudioTrackRole::Mixed if mic_idx.is_none() => mic_idx = Some(assign.stream_index),
            _ => {}
        }
    }

    let primary_mic_idx = mic_idx.or(app_idx).unwrap_or(0);
    let secondary_app_idx = if mic_idx.is_some() && app_idx != mic_idx {
        app_idx
    } else {
        None
    };

    let (mic_16k, app_16k_opt, used_ffmpeg_fallback) =
        match decode_streams_via_symphonia(source_path, primary_mic_idx, secondary_app_idx) {
            Ok((m, a)) if !m.is_empty() => (m, a, false),
            Ok(_) | Err(SymphoniaDecodeError::Unsupported(_)) => {
                let m = decode_stream_via_ffmpeg_cli(source_path, primary_mic_idx)?;
                let a = match secondary_app_idx {
                    Some(a_idx) => Some(decode_stream_via_ffmpeg_cli(source_path, a_idx)?),
                    None => None,
                };
                (m, a, true)
            }
            Err(SymphoniaDecodeError::Fatal(_)) => {
                // Attempt ffmpeg CLI rescue even on corrupted container edge cases
                let m = decode_stream_via_ffmpeg_cli(source_path, primary_mic_idx)?;
                let a = match secondary_app_idx {
                    Some(a_idx) => Some(decode_stream_via_ffmpeg_cli(source_path, a_idx)?),
                    None => None,
                };
                (m, a, true)
            }
        };

    let mic_scratch_wav_path = scratch_dir.join(format!("{capture_id}_mic_16k.wav"));
    write_scratch_wav_16k(&mic_scratch_wav_path, &mic_16k)?;

    let (app_scratch_wav_path, waveform_peaks_20hz, waveform_channels, max_frames) =
        if let Some(ref app_16k) = app_16k_opt {
            let app_path = scratch_dir.join(format!("{capture_id}_app_16k.wav"));
            write_scratch_wav_16k(&app_path, app_16k)?;
            let peaks = compute_interleaved_dual_peaks_20hz(&mic_16k, app_16k);
            let frames = mic_16k.len().max(app_16k.len());
            (Some(app_path), peaks, 2_i64, frames)
        } else {
            let peaks = compute_waveform_peaks_20hz(&mic_16k);
            (None, peaks, 1_i64, mic_16k.len())
        };

    let duration_ms = ((max_frames as f64 / SCRATCH_SAMPLE_RATE_HZ as f64) * 1_000.0).round() as i64;

    Ok(ExtractedScratchArtifacts {
        mic_scratch_wav_path,
        app_scratch_wav_path,
        duration_ms,
        waveform_peaks_20hz,
        waveform_channels,
        used_ffmpeg_fallback,
    })
}

impl VhService {
    pub fn probe_media(&self, path: impl AsRef<Path>) -> VhResult<MediaProbeResult> {
        probe_media_file(path)
    }

    pub fn ingest_media(
        &self,
        req: IngestMediaRequest,
        now: DateTime<Utc>,
    ) -> VhResult<IngestMediaResult> {
        let probe = probe_media_file(&req.source_path)?;

        let storage_kind = req.storage_kind.unwrap_or(probe.default_storage_kind);
        if storage_kind == MediaStorageKind::Removed {
            return Err(VhError::Validation(
                "Cannot ingest media with storage_kind = 'removed'".into(),
            ));
        }

        let area = req.area.unwrap_or(Area::Unsorted);
        let sub_area = normalize_optional_str(req.sub_area);
        area.validate_sub_area(sub_area.as_deref())?;
        let folder = normalize_optional_str(req.folder);

        let has_dual_assignment = req
            .track_assignments
            .iter()
            .any(|a| a.role == AudioTrackRole::Mic)
            && req
                .track_assignments
                .iter()
                .any(|a| a.role == AudioTrackRole::App);

        let capture_kind = req.capture_kind.unwrap_or_else(|| {
            if has_dual_assignment {
                CaptureKind::CaptureMeeting
            } else {
                area.default_capture_kind()
            }
        });

        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                req.source_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Imported Capture")
                    .to_string()
            });

        let capture_id = format!("cap-{}", Uuid::new_v4());
        let extracted = extract_scratch_and_waveform(
            &req.source_path,
            self.scratch_dir(),
            &capture_id,
            &probe.audio_tracks,
            &req.track_assignments,
        )?;

        let duration_ms = if extracted.duration_ms > 0 {
            extracted.duration_ms
        } else {
            probe.duration_ms
        };

        let stored_media_path = match storage_kind {
            MediaStorageKind::Managed => {
                fs::create_dir_all(self.media_dir())?;
                let ext = if probe.extension.is_empty() {
                    "bin"
                } else {
                    probe.extension.as_str()
                };
                let dest = self.media_dir().join(format!("{capture_id}.{ext}"));
                fs::copy(&req.source_path, &dest)?;
                dest.to_string_lossy().into_owned()
            }
            MediaStorageKind::Linked => req
                .source_path
                .canonicalize()
                .unwrap_or_else(|_| req.source_path.clone())
                .to_string_lossy()
                .into_owned(),
            MediaStorageKind::Removed => unreachable!(),
        };

        let storage_prefix = match storage_kind {
            MediaStorageKind::Managed => "Copied to Archive",
            MediaStorageKind::Linked => "Linked in-place",
            MediaStorageKind::Removed => "Removed",
        };
        let source_label = if extracted.waveform_channels == 2 {
            format!("{storage_prefix} · {} (Dual-track)", probe.file_name)
        } else {
            format!("{storage_prefix} · {}", probe.file_name)
        };

        let created_at = now.to_rfc3339();
        let recorded_at = req.recorded_at.unwrap_or_else(|| created_at.clone());

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;

            tx.execute(
                "INSERT INTO captures (
                    id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                    media_type, media_storage_kind, media_path, source_label, asr_model,
                    duration_ms, waveform_peaks_20hz, waveform_channels,
                    recorded_at, created_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12, 'parakeet-ultra · Q8_0 (CPU)',
                    ?13, ?14, ?15,
                    ?16, ?17
                )",
                params![
                    capture_id,
                    req.workspace_id,
                    title,
                    capture_kind.as_str(),
                    area.as_str(),
                    sub_area,
                    folder,
                    i32::from(req.pinned),
                    probe.media_type.as_str(),
                    storage_kind.as_str(),
                    stored_media_path,
                    source_label,
                    duration_ms,
                    extracted.waveform_peaks_20hz,
                    extracted.waveform_channels,
                    recorded_at,
                    created_at,
                ],
            )?;

            if capture_kind == CaptureKind::CaptureMeeting && extracted.waveform_channels == 2 {
                tx.execute(
                    "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                     VALUES (?1, ?2, 'spk-you', 'You (Mic)', 1, '--spk-1', ?3)",
                    params![
                        format!("spk-{}", Uuid::new_v4()),
                        capture_id,
                        duration_ms / 2
                    ],
                )?;
                tx.execute(
                    "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                     VALUES (?1, ?2, 'spk-app', 'App / Speakers', 0, '--spk-2', ?3)",
                    params![
                        format!("spk-{}", Uuid::new_v4()),
                        capture_id,
                        duration_ms - (duration_ms / 2)
                    ],
                )?;
            }

            for raw_tag in &req.tags {
                if let Some(tag_name) = normalize_tag(raw_tag) {
                    attach_tag_in_conn(&tx, &req.workspace_id, &capture_id, &tag_name)?;
                }
            }

            rebuild_capture_fts(&tx, &capture_id)?;
            tx.commit()?;
        }

        let capture = self.get_capture_detail(&capture_id, now)?;
        Ok(IngestMediaResult {
            capture,
            mic_scratch_wav_path: extracted.mic_scratch_wav_path,
            app_scratch_wav_path: extracted.app_scratch_wav_path,
            used_ffmpeg_fallback: extracted.used_ffmpeg_fallback,
        })
    }
}
