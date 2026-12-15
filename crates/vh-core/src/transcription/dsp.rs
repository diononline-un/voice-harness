//! Pure-Rust 16 kHz DSP pipeline: Silero-compatible frame Voice Activity Detection (VAD),
//! VAD silence-boundary audio chunking (`< max_chunk_bytes`), post-recording dual-track
//! `Mic`/`App` RMS + lag cross-correlation acoustic bleed gating, and maximum-overlap
//! word-to-diarizer speaker attribution with merged interval-union talk-time shares.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::error::{VhError, VhResult};
use crate::media::SCRATCH_SAMPLE_RATE_HZ;
use crate::models::{CaptureKind, NewBlockInput, NewSpeakerInput, WordAnchor};
use crate::transcript::interpolate_word_anchors;

pub const WAV_HEADER_BYTES: usize = 44;
pub const SPEAKER_COLLAR_MS: i64 = 250;
pub const BLOCK_PAUSE_SPLIT_MS: i64 = 1_500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VadOptions {
    pub sample_rate_hz: u32,
    pub frame_ms: u32,
    pub threshold: f32,
    pub min_speech_ms: i64,
    pub min_silence_ms: i64,
    pub speech_pad_ms: i64,
}

impl Default for VadOptions {
    fn default() -> Self {
        Self {
            sample_rate_hz: SCRATCH_SAMPLE_RATE_HZ,
            frame_ms: 20,
            threshold: 0.5,
            min_speech_ms: 250,
            min_silence_ms: 100,
            speech_pad_ms: 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VadSpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub start_sample: usize,
    pub end_sample: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioChunkSlice {
    pub chunk_index: usize,
    pub start_sample: usize,
    pub end_sample: usize,
    pub offset_ms: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BleedGateConfig {
    pub sample_rate_hz: u32,
    /// Short-time analysis window in milliseconds (default `50 ms` = `800` samples @ 16 kHz).
    pub window_ms: u32,
    /// Maximum acoustic speaker-to-mic propagation lag (`25 ms` = `400` samples @ 16 kHz).
    pub max_lag_samples: usize,
    /// Maximum `rms_mic / rms_app` ratio still considered attenuated speaker bleed (`0.55`).
    pub max_bleed_rms_ratio: f32,
    /// Minimum normalized cross-correlation `|ncc|` across `0..=max_lag_samples` (`0.68`).
    pub min_bleed_correlation: f32,
    /// Minimum `App` RMS energy for speaker bleed evaluation (`0.008`).
    pub min_app_rms: f32,
    pub vad_options: VadOptions,
}

impl Default for BleedGateConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: SCRATCH_SAMPLE_RATE_HZ,
            window_ms: 50,
            max_lag_samples: 400, // 25 ms @ 16 kHz
            max_bleed_rms_ratio: 0.55,
            min_bleed_correlation: 0.68,
            min_app_rms: 0.008,
            vad_options: VadOptions::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BleedWindowMetric {
    pub start_ms: i64,
    pub end_ms: i64,
    pub rms_mic: f32,
    pub rms_app: f32,
    pub rms_ratio: f32,
    pub best_lag_samples: usize,
    pub best_lag_ms: f32,
    pub peak_abs_correlation: f32,
    pub suppressed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BleedGateResult {
    pub gated_mic_pcm: Vec<f32>,
    pub pre_gate_mic_spans: Vec<VadSpan>,
    pub surviving_you_spans: Vec<VadSpan>,
    pub windows: Vec<BleedWindowMetric>,
    pub suppressed_window_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiarizerTurn {
    pub speaker_index: usize, // 1-based remote speaker index (1..=8)
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimedWord {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RichTranscribedBlock {
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker_slot_id: Option<String>,
    pub text: String,
    pub words: Vec<WordAnchor>,
}

impl RichTranscribedBlock {
    pub fn to_new_block_input(&self) -> NewBlockInput {
        NewBlockInput {
            start_ms: self.start_ms,
            end_ms: self.end_ms,
            speaker_slot_id: self.speaker_slot_id.clone(),
            text: self.text.clone(),
        }
    }
}

/// Encodes mono 16 kHz `f32` PCM samples into an in-memory 16-bit RIFF WAVE byte vector.
pub fn encode_wav_16k_bytes(samples_16k: &[f32]) -> Vec<u8> {
    let data_len = (samples_16k.len() * 2) as u32;
    let riff_len = 36_u32.saturating_add(data_len);
    let byte_rate = SCRATCH_SAMPLE_RATE_HZ * 2;

    let mut out = Vec::with_capacity(WAV_HEADER_BYTES + samples_16k.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1_u16.to_le_bytes()); // mono
    out.extend_from_slice(&SCRATCH_SAMPLE_RATE_HZ.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes()); // block align
    out.extend_from_slice(&16_u16.to_le_bytes()); // 16-bit
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());

    for &s in samples_16k {
        let clamped = if s.is_finite() {
            s.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let v = (clamped * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Reads a mono (or multi-channel downmixed) RIFF `.wav` file into 16 kHz `f32` PCM samples.
pub fn read_wav_16k_mono(path: &Path) -> VhResult<Vec<f32>> {
    if !path.exists() {
        return Err(VhError::NotFound(format!(
            "Scratch WAV file '{}' not found",
            path.display()
        )));
    }
    let mut raw = Vec::new();
    File::open(path)?.read_to_end(&mut raw)?;
    parse_wav_mono_16k(&raw, path)
}

pub fn parse_wav_mono_16k(raw: &[u8], label_path: &Path) -> VhResult<Vec<f32>> {
    if raw.len() < 44 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return Err(VhError::Validation(format!(
            "Invalid RIFF WAVE header in '{}'",
            label_path.display()
        )));
    }

    let mut pos = 12_usize;
    let mut audio_format: u16 = 1;
    let mut channels: u16 = 1;
    let mut sample_rate: u32 = SCRATCH_SAMPLE_RATE_HZ;
    let mut bits_per_sample: u16 = 16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= raw.len() {
        let chunk_id = &raw[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            raw[pos + 4],
            raw[pos + 5],
            raw[pos + 6],
            raw[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(chunk_len).min(raw.len());

        if chunk_id == b"fmt " && body_end >= body_start + 16 {
            let fmt = &raw[body_start..body_end];
            audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            channels = u16::from_le_bytes([fmt[2], fmt[3]]).max(1);
            sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]).max(1);
            bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
        } else if chunk_id == b"data" {
            data_slice = Some(&raw[body_start..body_end]);
            break;
        }

        // RIFF chunks are word-aligned (2-byte padded)
        pos = body_end + (chunk_len % 2);
    }

    let payload = data_slice.ok_or_else(|| {
        VhError::Validation(format!(
            "WAV file '{}' missing 'data' chunk",
            label_path.display()
        ))
    })?;

    let ch = channels as usize;
    let mut mono: Vec<f32> = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let frame_bytes = 2 * ch;
            let mut v = Vec::with_capacity(payload.len() / frame_bytes.max(1));
            for frame in payload.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for c in 0..ch {
                    let s = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                    sum += (s as f32) / 32768.0;
                }
                v.push(sum / (ch as f32));
            }
            v
        }
        (3, 32) => {
            let frame_bytes = 4 * ch;
            let mut v = Vec::with_capacity(payload.len() / frame_bytes.max(1));
            for frame in payload.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for c in 0..ch {
                    let o = c * 4;
                    let s = f32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]);
                    sum += if s.is_finite() { s } else { 0.0 };
                }
                v.push(sum / (ch as f32));
            }
            v
        }
        (1, 32) => {
            let frame_bytes = 4 * ch;
            let mut v = Vec::with_capacity(payload.len() / frame_bytes.max(1));
            for frame in payload.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for c in 0..ch {
                    let o = c * 4;
                    let s = i32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]);
                    sum += (s as f32) / (i32::MAX as f32);
                }
                v.push(sum / (ch as f32));
            }
            v
        }
        _ => {
            return Err(VhError::Validation(format!(
                "Unsupported WAV PCM format (format={audio_format}, bits={bits_per_sample}) in '{}'",
                label_path.display()
            )));
        }
    };

    if sample_rate != SCRATCH_SAMPLE_RATE_HZ {
        // Linear resample fallback if caller passed non-16kHz WAV directly
        let target_len = ((mono.len() as u64 * SCRATCH_SAMPLE_RATE_HZ as u64)
            / sample_rate as u64) as usize;
        let mut resampled = Vec::with_capacity(target_len);
        let ratio = sample_rate as f64 / SCRATCH_SAMPLE_RATE_HZ as f64;
        for i in 0..target_len {
            let src_pos = i as f64 * ratio;
            let idx = (src_pos.floor() as usize).min(mono.len().saturating_sub(1));
            let next = (idx + 1).min(mono.len().saturating_sub(1));
            let frac = (src_pos - idx as f64) as f32;
            resampled.push(mono[idx] * (1.0 - frac) + mono[next] * frac);
        }
        mono = resampled;
    }

    Ok(mono)
}

#[inline]
pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    ((sum_sq / (samples.len() as f64)).sqrt()) as f32
}

#[inline]
fn compute_zero_crossing_rate(samples: &[f32]) -> f32 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut crossings = 0_usize;
    for pair in samples.windows(2) {
        if (pair[0] >= 0.0 && pair[1] < 0.0) || (pair[0] < 0.0 && pair[1] >= 0.0) {
            crossings += 1;
        }
    }
    crossings as f32 / (samples.len() - 1) as f32
}

/// Pure-Rust Silero-compatible frame VAD (`min_speech_ms = 250`, `min_silence_ms = 100`,
/// `speech_pad_ms = 30`) combining adaptive noise-floor SNR, RMS energy, and AC/zero-crossing
/// checks to identify speech spans `[start_ms, end_ms]` on 16 kHz mono PCM.
pub fn detect_speech_vad(samples_16k: &[f32], opts: &VadOptions) -> Vec<VadSpan> {
    if samples_16k.is_empty() {
        return Vec::new();
    }
    let sr = opts.sample_rate_hz.max(1_000) as usize;
    let frame_ms = opts.frame_ms.max(10) as usize;
    let frame_samples = ((sr * frame_ms) / 1_000).max(1);
    let total_samples = samples_16k.len();
    let total_ms = ((total_samples as i64) * 1_000) / (sr as i64);

    let mut frame_rms: Vec<f32> = Vec::with_capacity(total_samples.div_ceil(frame_samples));
    let mut frame_zcr: Vec<f32> = Vec::with_capacity(frame_rms.capacity());

    for chunk in samples_16k.chunks(frame_samples) {
        // Remove local DC offset before RMS so pure DC bias isn't mistaken for speech
        let mean: f32 = chunk.iter().copied().sum::<f32>() / (chunk.len() as f32);
        let ac_sum_sq: f64 = chunk
            .iter()
            .map(|&s| {
                let d = (s - mean) as f64;
                d * d
            })
            .sum();
        let ac_rms = ((ac_sum_sq / (chunk.len() as f64)).sqrt()) as f32;
        frame_rms.push(ac_rms);
        frame_zcr.push(compute_zero_crossing_rate(chunk));
    }

    // Adaptive 5th-percentile noise floor across frames (robust even when speech occupies >85% of clip)
    let mut sorted_rms = frame_rms.clone();
    sorted_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p05_idx = (sorted_rms.len() * 5) / 100;
    let noise_floor = sorted_rms
        .get(p05_idx)
        .copied()
        .unwrap_or(0.0)
        .clamp(0.0001, 0.004);

    // Threshold scales around `opts.threshold` (default 0.5 -> ~0.008 minimum AC RMS / -42 dBFS or 2.5x noise floor)
    let scale = (opts.threshold.clamp(0.1, 0.95)) * 2.0;
    let energy_gate = (0.008 * scale).max(noise_floor * 2.5 * scale);

    let frame_dur_ms = frame_ms as i64;
    let min_speech_frames = ((opts.min_speech_ms.max(frame_dur_ms) + frame_dur_ms - 1)
        / frame_dur_ms) as usize;
    let min_silence_frames = ((opts.min_silence_ms.max(frame_dur_ms) + frame_dur_ms - 1)
        / frame_dur_ms) as usize;

    let active_flags: Vec<bool> = frame_rms
        .iter()
        .zip(frame_zcr.iter())
        .map(|(&rms, &zcr)| rms >= energy_gate && zcr <= 0.85)
        .collect();

    // Hysteresis hangover state machine
    let mut raw_frame_spans: Vec<(usize, usize)> = Vec::new();
    let mut in_speech = false;
    let mut speech_start_f = 0_usize;
    let mut silence_run = 0_usize;

    for (idx, &is_speech) in active_flags.iter().enumerate() {
        if is_speech {
            if !in_speech {
                in_speech = true;
                speech_start_f = idx;
            }
            silence_run = 0;
        } else if in_speech {
            silence_run += 1;
            if silence_run >= min_silence_frames {
                let end_f = idx + 1 - silence_run;
                if end_f.saturating_sub(speech_start_f) >= min_speech_frames {
                    raw_frame_spans.push((speech_start_f, end_f));
                }
                in_speech = false;
                silence_run = 0;
            }
        }
    }

    if in_speech {
        let end_f = active_flags.len().saturating_sub(silence_run);
        if end_f.saturating_sub(speech_start_f) >= min_speech_frames {
            raw_frame_spans.push((speech_start_f, end_f));
        }
    }

    // Apply `speech_pad_ms` and merge touching/overlapping padded spans
    let pad_ms = opts.speech_pad_ms.max(0);
    let mut padded_ms: Vec<(i64, i64)> = Vec::with_capacity(raw_frame_spans.len());
    for (sf, ef) in raw_frame_spans {
        let s_ms = ((sf as i64) * frame_dur_ms - pad_ms).clamp(0, total_ms);
        let e_ms = ((ef as i64) * frame_dur_ms + pad_ms).clamp(s_ms, total_ms);
        if let Some(last) = padded_ms.last_mut() {
            if s_ms <= last.1 {
                last.1 = last.1.max(e_ms);
                continue;
            }
        }
        padded_ms.push((s_ms, e_ms));
    }

    padded_ms
        .into_iter()
        .filter(|(s, e)| e > s)
        .map(|(start_ms, end_ms)| {
            let start_sample = (((start_ms as u128) * (sr as u128)) / 1_000) as usize;
            let end_sample = ((((end_ms as u128) * (sr as u128)) / 1_000) as usize)
                .min(total_samples)
                .max(start_sample);
            VadSpan {
                start_ms,
                end_ms,
                start_sample: start_sample.min(total_samples),
                end_sample,
            }
        })
        .collect()
}

/// Splits 16 kHz mono audio strictly at VAD silence boundaries (or local minimum-energy frames
/// when uninterrupted speech exceeds `max_chunk_bytes`) so every encoded 16-bit WAV chunk is
/// guaranteed `< max_chunk_bytes`.
pub fn find_vad_silence_chunks(
    samples_16k: &[f32],
    vad_opts: &VadOptions,
    max_chunk_bytes: usize,
) -> Vec<AudioChunkSlice> {
    let sr = vad_opts.sample_rate_hz.max(1_000) as usize;
    // Strictly `< max_chunk_bytes`: WAV is 44 bytes header + 2 bytes per sample.
    let usable_payload_bytes = max_chunk_bytes.saturating_sub(WAV_HEADER_BYTES + 1);
    let max_samples = (usable_payload_bytes / 2).max(sr / 10); // at least 100 ms per chunk

    if samples_16k.is_empty() {
        return vec![AudioChunkSlice {
            chunk_index: 0,
            start_sample: 0,
            end_sample: 0,
            offset_ms: 0,
            duration_ms: 0,
        }];
    }

    if samples_16k.len() <= max_samples {
        let dur_ms = ((samples_16k.len() as i64) * 1_000) / (sr as i64);
        return vec![AudioChunkSlice {
            chunk_index: 0,
            start_sample: 0,
            end_sample: samples_16k.len(),
            offset_ms: 0,
            duration_ms: dur_ms,
        }];
    }

    let spans = detect_speech_vad(samples_16k, vad_opts);

    // Collect candidate VAD silence split sample positions (midpoints of silence gaps between speech spans,
    // plus leading silence end and trailing silence start).
    let mut silence_split_points: Vec<usize> = Vec::new();
    for pair in spans.windows(2) {
        if pair[1].start_sample > pair[0].end_sample {
            let mid = pair[0].end_sample + (pair[1].start_sample - pair[0].end_sample) / 2;
            silence_split_points.push(mid);
        }
    }
    if let Some(last_span) = spans.last() {
        if last_span.end_sample + (sr / 10) < samples_16k.len() {
            silence_split_points.push(last_span.end_sample);
        }
    }
    silence_split_points.sort_unstable();
    silence_split_points.dedup();

    let mut chunks = Vec::new();
    let mut cursor = 0_usize;

    while cursor < samples_16k.len() {
        let remaining = samples_16k.len() - cursor;
        if remaining <= max_samples {
            let offset_ms = ((cursor as i64) * 1_000) / (sr as i64);
            let end_ms = ((samples_16k.len() as i64) * 1_000) / (sr as i64);
            chunks.push(AudioChunkSlice {
                chunk_index: chunks.len(),
                start_sample: cursor,
                end_sample: samples_16k.len(),
                offset_ms,
                duration_ms: (end_ms - offset_ms).max(0),
            });
            break;
        }

        let hard_limit = cursor + max_samples;
        let min_preferred = cursor + (max_samples / 4).max(1);

        // Prefer the latest VAD silence midpoint inside `(cursor, hard_limit]`
        let vad_split = silence_split_points
            .iter()
            .copied()
            .filter(|&pt| pt > min_preferred && pt <= hard_limit)
            .next_back()
            .or_else(|| {
                silence_split_points
                    .iter()
                    .copied()
                    .filter(|&pt| pt > cursor && pt <= hard_limit)
                    .next_back()
            });

        let split_at = match vad_split {
            Some(pt) => pt,
            None => find_lowest_rms_split_point(samples_16k, cursor, hard_limit, sr),
        };

        let safe_split = split_at.clamp(cursor + 1, hard_limit);
        let offset_ms = ((cursor as i64) * 1_000) / (sr as i64);
        let end_ms = ((safe_split as i64) * 1_000) / (sr as i64);
        chunks.push(AudioChunkSlice {
            chunk_index: chunks.len(),
            start_sample: cursor,
            end_sample: safe_split,
            offset_ms,
            duration_ms: (end_ms - offset_ms).max(0),
        });
        cursor = safe_split;
    }

    chunks
}

fn find_lowest_rms_split_point(
    samples: &[f32],
    cursor: usize,
    hard_limit: usize,
    sr: usize,
) -> usize {
    let frame = (sr * 20 / 1_000).max(32); // 20 ms window
    let search_start = (cursor + (hard_limit - cursor) / 2).min(hard_limit.saturating_sub(frame));
    if search_start + frame >= hard_limit {
        return hard_limit;
    }
    let mut best_pos = hard_limit;
    let mut best_rms = f32::MAX;
    let mut p = search_start;
    while p + frame <= hard_limit {
        let r = compute_rms(&samples[p..p + frame]);
        if r <= best_rms {
            best_rms = r;
            best_pos = p + frame / 2;
        }
        p += frame;
    }
    best_pos.clamp(cursor + 1, hard_limit)
}

/// Post-recording dual-track open-speaker bleed gate (`Capture-Meeting`):
/// Evaluates short-time windows inside active `Mic` VAD spans, computing `rms_mic / rms_app`
/// and normalized cross-correlation across acoustic propagation lags `0..=25 ms` (`0..=400`
/// samples @ 16 kHz). Suppresses delayed, attenuated echoes of `App` while preserving genuine
/// `You` speech and simultaneous `You + App` cross-talk.
pub fn gate_mic_acoustic_bleed(
    mic_16k: &[f32],
    app_16k: &[f32],
    config: &BleedGateConfig,
) -> BleedGateResult {
    let pre_gate_mic_spans = detect_speech_vad(mic_16k, &config.vad_options);
    if mic_16k.is_empty() || app_16k.is_empty() || pre_gate_mic_spans.is_empty() {
        return BleedGateResult {
            gated_mic_pcm: mic_16k.to_vec(),
            surviving_you_spans: pre_gate_mic_spans.clone(),
            pre_gate_mic_spans,
            windows: Vec::new(),
            suppressed_window_count: 0,
        };
    }

    let sr = config.sample_rate_hz.max(1_000) as usize;
    let win_samples = ((sr * config.window_ms.max(20) as usize) / 1_000).max(160);
    let max_lag = config.max_lag_samples;

    // Mark samples covered by pre-gate Mic VAD spans so we only inspect active Mic regions
    let mut gated_mic = mic_16k.to_vec();
    let mut metrics = Vec::new();
    let mut suppressed_count = 0_usize;

    let num_windows = mic_16k.len().div_ceil(win_samples);
    for w_idx in 0..num_windows {
        let s0 = w_idx * win_samples;
        let s1 = (s0 + win_samples).min(mic_16k.len());
        if s1 <= s0 {
            continue;
        }

        // Only evaluate windows that overlap at least one pre-gate Mic VAD speech span
        let overlaps_vad = pre_gate_mic_spans
            .iter()
            .any(|sp| s0 < sp.end_sample && s1 > sp.start_sample);
        if !overlaps_vad {
            continue;
        }

        let start_ms = ((s0 as i64) * 1_000) / (sr as i64);
        let end_ms = ((s1 as i64) * 1_000) / (sr as i64);

        let rms_mic_full = compute_rms(&mic_16k[s0..s1]);
        let app_end_direct = s1.min(app_16k.len());
        let rms_app_direct = if s0 < app_end_direct {
            compute_rms(&app_16k[s0..app_end_direct])
        } else {
            0.0
        };

        // Search acoustic propagation lags `0..=max_lag` (`m[n] ≈ alpha * a[n - lag]`)
        let mut best_lag = 0_usize;
        let mut peak_abs_corr = 0.0_f32;
        let mut best_rms_mic = rms_mic_full;
        let mut best_rms_app = rms_app_direct;

        if rms_mic_full > 1e-5 {
            for lag in 0..=max_lag {
                let n_start = s0.max(lag);
                let n_end = s1.min(app_16k.len().saturating_add(lag));
                if n_end <= n_start + 32 {
                    continue;
                }
                let len = n_end - n_start;
                let mic_slice = &mic_16k[n_start..n_end];
                let app_slice = &app_16k[(n_start - lag)..(n_end - lag)];

                let mut dot = 0.0_f64;
                let mut e_m = 0.0_f64;
                let mut e_a = 0.0_f64;
                for i in 0..len {
                    let m = mic_slice[i] as f64;
                    let a = app_slice[i] as f64;
                    dot += m * a;
                    e_m += m * m;
                    e_a += a * a;
                }
                if e_m <= 1e-12 || e_a <= 1e-12 {
                    continue;
                }
                let denom = (e_m * e_a).sqrt();
                let abs_ncc = (dot.abs() / denom) as f32;
                if abs_ncc > peak_abs_corr {
                    peak_abs_corr = abs_ncc;
                    best_lag = lag;
                    best_rms_mic = ((e_m / (len as f64)).sqrt()) as f32;
                    best_rms_app = ((e_a / (len as f64)).sqrt()) as f32;
                }
            }
        }

        let rms_ratio = if best_rms_app > 1e-6 {
            best_rms_mic / best_rms_app
        } else {
            f32::INFINITY
        };

        let is_bleed = best_rms_app >= config.min_app_rms
            && rms_ratio <= config.max_bleed_rms_ratio
            && peak_abs_corr >= config.min_bleed_correlation;

        if is_bleed {
            suppressed_count += 1;
            for sample in &mut gated_mic[s0..s1] {
                *sample = 0.0;
            }
        }

        metrics.push(BleedWindowMetric {
            start_ms,
            end_ms,
            rms_mic: best_rms_mic,
            rms_app: best_rms_app,
            rms_ratio: if rms_ratio.is_finite() {
                rms_ratio
            } else {
                999.0
            },
            best_lag_samples: best_lag,
            best_lag_ms: (best_lag as f32 * 1_000.0) / (sr as f32),
            peak_abs_correlation: peak_abs_corr,
            suppressed: is_bleed,
        });
    }

    let surviving_you_spans = detect_speech_vad(&gated_mic, &config.vad_options);

    BleedGateResult {
        gated_mic_pcm: gated_mic,
        pre_gate_mic_spans,
        surviving_you_spans,
        windows: metrics,
        suppressed_window_count: suppressed_count,
    }
}

/// Lightweight pure-Rust acoustic diarization fallback for headless environments without
/// `Nemotron-3-Diarization-Q8_0.gguf` loaded in an external `transcribe-cpp` worker:
/// clusters `App` VAD utterances into `1..=8` speaker turns using normalized zero-crossing /
/// pitch-proxy & RMS centroid features.
pub fn estimate_acoustic_diarizer_turns(
    app_16k: &[f32],
    vad_opts: &VadOptions,
) -> Vec<DiarizerTurn> {
    let spans = detect_speech_vad(app_16k, vad_opts);
    if spans.is_empty() {
        return Vec::new();
    }

    let mut centroids: Vec<f32> = Vec::new();
    let mut turns = Vec::with_capacity(spans.len());

    for sp in spans {
        let slice = &app_16k[sp.start_sample..sp.end_sample];
        let zcr = compute_zero_crossing_rate(slice);
        // Cluster by spectral ZCR centroid if markedly distinct (> 0.09 delta), capped at 8 speakers
        let mut assigned_idx = None;
        for (idx, &c) in centroids.iter().enumerate() {
            if (zcr - c).abs() <= 0.09 {
                assigned_idx = Some(idx + 1);
                break;
            }
        }
        let spk_num = match assigned_idx {
            Some(n) => n,
            None if centroids.len() < 8 => {
                centroids.push(zcr);
                centroids.len()
            }
            None => 1,
        };
        turns.push(DiarizerTurn {
            speaker_index: spk_num,
            start_ms: sp.start_ms,
            end_ms: sp.end_ms,
        });
    }

    turns
}

/// Maps each `App` word `[w.start_ms, w.end_ms]` to a diarizer speaker turn (`1..=8`) by
/// maximum temporal overlap `max(0, min(w.t1, s.t1) - max(w.t0, s.t0))` with a `250 ms`
/// nearest-turn collar, coalescing consecutive same-speaker words into chronological blocks.
pub fn align_app_words_to_diarizer_turns(
    words: &[TimedWord],
    turns: &[DiarizerTurn],
    collar_ms: i64,
    max_pause_ms: i64,
) -> Vec<RichTranscribedBlock> {
    if words.is_empty() {
        return Vec::new();
    }

    let mut attributed_words: Vec<(usize, &TimedWord)> = Vec::with_capacity(words.len());

    for w in words {
        let mut best_spk: Option<usize> = None;
        let mut best_overlap: i64 = 0;

        for t in turns {
            let ov = (w.end_ms.min(t.end_ms) - w.start_ms.max(t.start_ms)).max(0);
            if ov > best_overlap {
                best_overlap = ov;
                best_spk = Some(t.speaker_index.clamp(1, 8));
            }
        }

        if best_spk.is_none() {
            let mut nearest_gap = i64::MAX;
            for t in turns {
                let gap = (w.start_ms - t.end_ms).max(t.start_ms - w.end_ms).max(0);
                if gap <= collar_ms && gap < nearest_gap {
                    nearest_gap = gap;
                    best_spk = Some(t.speaker_index.clamp(1, 8));
                }
            }
        }

        attributed_words.push((best_spk.unwrap_or(1), w));
    }

    let mut blocks: Vec<RichTranscribedBlock> = Vec::new();
    for (spk_idx, w) in attributed_words {
        let slot_id = format!("spk-app-{spk_idx}");
        let anchor = WordAnchor {
            text: w.text.clone(),
            start_ms: w.start_ms,
            end_ms: w.end_ms.max(w.start_ms),
        };

        if let Some(last) = blocks.last_mut() {
            let same_spk = last.speaker_slot_id.as_deref() == Some(slot_id.as_str());
            let pause_ms = w.start_ms - last.end_ms;
            if same_spk && pause_ms <= max_pause_ms {
                last.end_ms = last.end_ms.max(anchor.end_ms);
                if !last.text.is_empty() {
                    last.text.push(' ');
                }
                last.text.push_str(&w.text);
                last.words.push(anchor);
                continue;
            }
        }

        blocks.push(RichTranscribedBlock {
            start_ms: anchor.start_ms,
            end_ms: anchor.end_ms,
            speaker_slot_id: Some(slot_id),
            text: w.text.clone(),
            words: vec![anchor],
        });
    }

    blocks
}

/// Coalesces `You` (`Mic`) words into chronological blocks (`slot_id = "spk-you"`),
/// splitting when intra-speaker silence exceeds `max_pause_ms`.
pub fn coalesce_you_words_into_blocks(
    words: &[TimedWord],
    max_pause_ms: i64,
) -> Vec<RichTranscribedBlock> {
    if words.is_empty() {
        return Vec::new();
    }
    let mut blocks: Vec<RichTranscribedBlock> = Vec::new();
    for w in words {
        let anchor = WordAnchor {
            text: w.text.clone(),
            start_ms: w.start_ms,
            end_ms: w.end_ms.max(w.start_ms),
        };
        if let Some(last) = blocks.last_mut() {
            if w.start_ms - last.end_ms <= max_pause_ms {
                last.end_ms = last.end_ms.max(anchor.end_ms);
                if !last.text.is_empty() {
                    last.text.push(' ');
                }
                last.text.push_str(&w.text);
                last.words.push(anchor);
                continue;
            }
        }
        blocks.push(RichTranscribedBlock {
            start_ms: anchor.start_ms,
            end_ms: anchor.end_ms,
            speaker_slot_id: Some("spk-you".into()),
            text: w.text.clone(),
            words: vec![anchor],
        });
    }
    blocks
}

/// Coalesces `Capture-Single` words into continuous time-marked prose blocks with zero
/// speaker attribution or diarization (`speaker_slot_id = None`).
pub fn coalesce_single_prose_blocks(
    words: &[TimedWord],
    max_pause_ms: i64,
) -> Vec<RichTranscribedBlock> {
    if words.is_empty() {
        return Vec::new();
    }
    let mut blocks: Vec<RichTranscribedBlock> = Vec::new();
    for w in words {
        let anchor = WordAnchor {
            text: w.text.clone(),
            start_ms: w.start_ms,
            end_ms: w.end_ms.max(w.start_ms),
        };
        if let Some(last) = blocks.last_mut() {
            if w.start_ms - last.end_ms <= max_pause_ms {
                last.end_ms = last.end_ms.max(anchor.end_ms);
                if !last.text.is_empty() {
                    last.text.push(' ');
                }
                last.text.push_str(&w.text);
                last.words.push(anchor);
                continue;
            }
        }
        blocks.push(RichTranscribedBlock {
            start_ms: anchor.start_ms,
            end_ms: anchor.end_ms,
            speaker_slot_id: None,
            text: w.text.clone(),
            words: vec![anchor],
        });
    }
    blocks
}

/// Computes the exact duration (ms) of the merged interval union of `intervals`,
/// preventing double-counting if segments overlap.
pub fn compute_merged_interval_union_ms(intervals: &[(i64, i64)]) -> i64 {
    let mut valid: Vec<(i64, i64)> = intervals
        .iter()
        .copied()
        .filter(|(s, e)| e > s)
        .collect();
    if valid.is_empty() {
        return 0;
    }
    valid.sort_by_key(|(s, e)| (*s, *e));

    let mut merged: Vec<(i64, i64)> = Vec::with_capacity(valid.len());
    for (s, e) in valid {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }

    merged.into_iter().map(|(s, e)| e - s).sum()
}

/// Builds `NewSpeakerInput` rows and chronologically sorted `RichTranscribedBlock` items
/// with exact merged interval-union `talk_ms` for `Capture-Meeting`, or speaker-free prose
/// blocks for `Capture-Single`.
pub fn finalize_speakers_and_blocks(
    capture_kind: CaptureKind,
    mut blocks: Vec<RichTranscribedBlock>,
) -> (Vec<NewSpeakerInput>, Vec<RichTranscribedBlock>) {
    blocks.sort_by_key(|b| (b.start_ms, b.end_ms));

    for b in &mut blocks {
        if b.words.is_empty() && !b.text.trim().is_empty() {
            b.words = interpolate_word_anchors(&b.text, b.start_ms, b.end_ms);
        }
    }

    if capture_kind == CaptureKind::CaptureSingle {
        for b in &mut blocks {
            b.speaker_slot_id = None;
        }
        return (Vec::new(), blocks);
    }

    let mut intervals_by_slot: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    for b in &blocks {
        if let Some(ref slot) = b.speaker_slot_id {
            intervals_by_slot
                .entry(slot.clone())
                .or_default()
                .push((b.start_ms, b.end_ms));
        }
    }

    let mut speakers = Vec::new();
    // Always place `You` (`spk-you`) first if present
    if let Some(you_intervals) = intervals_by_slot.remove("spk-you") {
        let talk_ms = compute_merged_interval_union_ms(&you_intervals);
        speakers.push(NewSpeakerInput {
            slot_id: "spk-you".into(),
            name: "You (Mic)".into(),
            is_self: true,
            color_var: "--spk-1".into(),
            talk_ms: Some(talk_ms),
        });
    }

    let mut color_cycle = 2_usize;
    for (slot_id, ivals) in intervals_by_slot {
        let talk_ms = compute_merged_interval_union_ms(&ivals);
        let display_name = if let Some(num_str) = slot_id.strip_prefix("spk-app-") {
            format!("Speaker {num_str}")
        } else if slot_id == "you" {
            "You (Mic)".into()
        } else {
            format!("Speaker {}", color_cycle - 1)
        };
        let is_self = slot_id == "you";
        let color_idx = ((color_cycle - 1) % 4) + 1;
        color_cycle += 1;
        speakers.push(NewSpeakerInput {
            slot_id,
            name: display_name,
            is_self,
            color_var: format!("--spk-{color_idx}"),
            talk_ms: Some(talk_ms),
        });
    }

    (speakers, blocks)
}
