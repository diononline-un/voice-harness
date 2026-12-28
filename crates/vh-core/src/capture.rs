//! Cross-platform `AudioCaptureSource` recording orchestrator, lock-free SPSC RT audio ring buffers,
//! crash-safe page-flushed **48 kHz Ogg Opus (`.opus`)** writer (`OpusTrackWriter`), and deterministic
//! `FixtureAudioCaptureSource` for headless CI lifecycle tests.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use core::ffi::{c_int, c_uchar};
use rubato::{FftFixedInOut, Resampler};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecRegistry, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia_adapter_libopus::OpusDecoder;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::media::{
    amplitude_to_perceptual_u8, compute_interleaved_dual_peaks_20hz, write_scratch_wav_16k,
    IngestMediaRequest, SCRATCH_SAMPLE_RATE_HZ,
};
use crate::models::{Area, CaptureDetail, CaptureKind, MediaStorageKind, SuggestedDestination};
use crate::search::rebuild_capture_fts;
use crate::service::{normalize_optional_str, VhService};
use crate::source_rules::{
    build_recording_setup_proposal, RecordingSetupProposal, SourceRuleMatchResult,
};
use crate::traits::{
    AudioCaptureSource, AudioInputDevice, AudioOutputDevice, CaptureSessionArtifacts,
    CaptureSessionConfig, DetectedAudioStream,
};

/// Native PipeWire & Opus live capture sample rate (`48,000 Hz`).
pub const LIVE_CAPTURE_SAMPLE_RATE_HZ: u32 = 48_000;

/// 20 ms Opus frame size at 48 kHz (`960` samples per channel).
pub const OPUS_FRAME_SAMPLES_48K: usize = 960;

/// Flush self-framing Ogg Opus pages every 10 packets (`200 ms`) so a sudden power loss
/// or `SIGKILL` loses at most 200 ms and leaves a playable `.opus` file on disk.
pub const OPUS_PAGE_FLUSH_PACKETS: usize = 10;

/// 20 Hz (`50 ms`) waveform peak bucket width at 48 kHz (`2,400` frames).
pub const WAVEFORM_BUCKET_FRAMES_48K: usize = 2_400;

/// Downmixes interleaved multi-channel PCM (`f32`) to mono and resamples deterministically
/// to [`LIVE_CAPTURE_SAMPLE_RATE_HZ`] (48 kHz) via linear interpolation when `src_rate_hz != 48_000`.
pub fn downmix_and_resample_to_48k_mono(
    interleaved: &[f32],
    channels: usize,
    src_rate_hz: u32,
    out: &mut Vec<f32>,
) {
    out.clear();
    if interleaved.is_empty() {
        return;
    }
    let ch = channels.max(1);
    let in_frames = interleaved.len() / ch;
    if in_frames == 0 {
        return;
    }
    let inv_ch = 1.0_f32 / (ch as f32);
    let sample_mono = |frame: usize| -> f32 {
        let base = frame * ch;
        let mut sum = 0.0_f32;
        for c in 0..ch {
            let s = interleaved[base + c];
            if s.is_finite() {
                sum += s;
            }
        }
        (sum * inv_ch).clamp(-1.0, 1.0)
    };

    if src_rate_hz == 0 || src_rate_hz == LIVE_CAPTURE_SAMPLE_RATE_HZ {
        out.reserve(in_frames);
        for frame in 0..in_frames {
            out.push(sample_mono(frame));
        }
        return;
    }

    let step = (src_rate_hz as f64) / (LIVE_CAPTURE_SAMPLE_RATE_HZ as f64);
    let out_frames = (((in_frames as f64) * (LIVE_CAPTURE_SAMPLE_RATE_HZ as f64))
        / (src_rate_hz as f64))
        .round()
        .max(1.0) as usize;
    out.reserve(out_frames);
    let max_idx = in_frames - 1;
    for i in 0..out_frames {
        let pos = (i as f64) * step;
        let idx0 = (pos.floor() as usize).min(max_idx);
        let idx1 = (idx0 + 1).min(max_idx);
        let frac = (pos - (idx0 as f64)).clamp(0.0, 1.0) as f32;
        let s0 = sample_mono(idx0);
        let s1 = sample_mono(idx1);
        out.push(s0 + (s1 - s0) * frac);
    }
}

// ============================================================================
// 1. Lock-Free SPSC Audio Ring Buffer (Safe for PipeWire RT `process()` threads)
// ============================================================================

struct SpscRingShared {
    slots: Box<[UnsafeCell<f32>]>,
    capacity_plus_one: usize,
    write_idx: AtomicUsize,
    read_idx: AtomicUsize,
    has_first_tick: AtomicBool,
    first_graph_tick: AtomicU64,
    latest_level_bits: AtomicU32,
}

// SAFETY: `SpscAudioProducer` is the sole writer to uncommitted slots and `write_idx`,
// while `SpscAudioConsumer` is the sole reader of committed slots and writer to `read_idx`,
// synchronized via `Acquire`/`Release` atomic ordering.
unsafe impl Send for SpscRingShared {}
unsafe impl Sync for SpscRingShared {}

pub struct SpscAudioProducer {
    shared: Arc<SpscRingShared>,
}

pub struct SpscAudioConsumer {
    shared: Arc<SpscRingShared>,
}

#[derive(Clone)]
pub struct SpscLevelObserver {
    shared: Arc<SpscRingShared>,
}

impl SpscLevelObserver {
    pub fn latest_level(&self) -> f32 {
        f32::from_bits(self.shared.latest_level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    pub fn set_level(&self, level: f32) {
        self.shared
            .latest_level_bits
            .store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn first_graph_tick(&self) -> Option<u64> {
        if self.shared.has_first_tick.load(Ordering::Acquire) {
            Some(self.shared.first_graph_tick.load(Ordering::Relaxed))
        } else {
            None
        }
    }
}

pub fn spsc_ring_pair(
    capacity_samples: usize,
) -> (SpscAudioProducer, SpscAudioConsumer, SpscLevelObserver) {
    let cap = capacity_samples.max(OPUS_FRAME_SAMPLES_48K * 4);
    let total_slots = cap + 1;
    let mut vec = Vec::with_capacity(total_slots);
    for _ in 0..total_slots {
        vec.push(UnsafeCell::new(0.0_f32));
    }
    let shared = Arc::new(SpscRingShared {
        slots: vec.into_boxed_slice(),
        capacity_plus_one: total_slots,
        write_idx: AtomicUsize::new(0),
        read_idx: AtomicUsize::new(0),
        has_first_tick: AtomicBool::new(false),
        first_graph_tick: AtomicU64::new(0),
        latest_level_bits: AtomicU32::new(0.0_f32.to_bits()),
    });
    (
        SpscAudioProducer {
            shared: Arc::clone(&shared),
        },
        SpscAudioConsumer {
            shared: Arc::clone(&shared),
        },
        SpscLevelObserver { shared },
    )
}

impl SpscAudioProducer {
    /// Realtime-safe push: zero allocations, zero mutexes, zero syscalls.
    pub fn push_rt(&mut self, graph_tick: Option<u64>, samples: &[f32]) -> usize {
        if let Some(tick) = graph_tick {
            if !self.shared.has_first_tick.load(Ordering::Relaxed) {
                self.shared.first_graph_tick.store(tick, Ordering::Relaxed);
                self.shared.has_first_tick.store(true, Ordering::Release);
            }
        }

        if samples.is_empty() {
            return 0;
        }

        let mut peak = 0.0_f32;
        for &s in samples {
            if s.is_finite() {
                peak = peak.max(s.abs());
            }
        }
        self.shared
            .latest_level_bits
            .store(peak.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);

        let n = self.shared.capacity_plus_one;
        let write = self.shared.write_idx.load(Ordering::Relaxed);
        let read = self.shared.read_idx.load(Ordering::Acquire);
        let used = (write + n - read) % n;
        let free = (n - 1).saturating_sub(used);
        let to_write = samples.len().min(free);

        for (i, &sample) in samples.iter().take(to_write).enumerate() {
            let slot = (write + i) % n;
            // SAFETY: `slot` is strictly in `[write, read - 1)` modulo `n` and owned by producer.
            unsafe {
                *self.shared.slots[slot].get() = if sample.is_finite() { sample } else { 0.0 };
            }
        }

        let next_write = (write + to_write) % n;
        self.shared.write_idx.store(next_write, Ordering::Release);
        to_write
    }
}

impl SpscAudioConsumer {
    pub fn available(&self) -> usize {
        let n = self.shared.capacity_plus_one;
        let write = self.shared.write_idx.load(Ordering::Acquire);
        let read = self.shared.read_idx.load(Ordering::Relaxed);
        (write + n - read) % n
    }

    pub fn pop_into(&mut self, dst: &mut [f32]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        let n = self.shared.capacity_plus_one;
        let write = self.shared.write_idx.load(Ordering::Acquire);
        let read = self.shared.read_idx.load(Ordering::Relaxed);
        let avail = (write + n - read) % n;
        let to_read = dst.len().min(avail);

        for (i, out_slot) in dst.iter_mut().take(to_read).enumerate() {
            let slot = (read + i) % n;
            // SAFETY: `slot` was committed by producer before `write_idx` Release store.
            unsafe {
                *out_slot = *self.shared.slots[slot].get();
            }
        }

        let next_read = (read + to_read) % n;
        self.shared.read_idx.store(next_read, Ordering::Release);
        to_read
    }

    pub fn discard_all(&mut self) {
        let write = self.shared.write_idx.load(Ordering::Acquire);
        self.shared.read_idx.store(write, Ordering::Release);
    }
}

// ============================================================================
// 2. Crash-Safe Page-Flushed 48 kHz Ogg Opus (`.opus`) Writer (RFC 3533 + RFC 7845)
// ============================================================================

#[derive(Debug, Clone)]
pub struct FinalizedOpusArtifact {
    pub path: PathBuf,
    pub channels: u8,
    pub sample_rate_hz: u32,
    pub total_frames: u64,
    pub duration_ms: i64,
    pub waveform_peaks_20hz: Vec<u8>,
}

fn ogg_crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &b in bytes {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04c1_1db7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn write_ogg_page<W: Write>(
    writer: &mut W,
    header_type: u8,
    granule_pos: u64,
    serial_no: u32,
    page_seq: &mut u32,
    packets: &[Vec<u8>],
) -> VhResult<()> {
    let mut lacing = Vec::with_capacity(packets.len() * 2);
    let mut payload_len = 0_usize;
    for pkt in packets {
        let mut rem = pkt.len();
        payload_len += rem;
        while rem >= 255 {
            lacing.push(255_u8);
            rem -= 255;
        }
        lacing.push(rem as u8);
    }

    if lacing.len() > 255 {
        // Split cleanly into sub-pages if packet lacing ever exceeds 255 segments
        let mid = packets.len() / 2;
        write_ogg_page(
            writer,
            header_type & !0x04,
            granule_pos,
            serial_no,
            page_seq,
            &packets[..mid],
        )?;
        return write_ogg_page(
            writer,
            header_type & !0x02,
            granule_pos,
            serial_no,
            page_seq,
            &packets[mid..],
        );
    }

    let mut page = Vec::with_capacity(27 + lacing.len() + payload_len);
    page.extend_from_slice(b"OggS");
    page.push(0); // stream_structure_version = 0
    page.push(header_type);
    page.extend_from_slice(&granule_pos.to_le_bytes());
    page.extend_from_slice(&serial_no.to_le_bytes());
    page.extend_from_slice(&page_seq.to_le_bytes());
    page.extend_from_slice(&0_u32.to_le_bytes()); // CRC placeholder at bytes 22..26
    page.push(lacing.len() as u8);
    page.extend_from_slice(&lacing);
    for pkt in packets {
        page.extend_from_slice(pkt);
    }

    let crc = ogg_crc32(&page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());

    writer.write_all(&page)?;
    *page_seq = page_seq.wrapping_add(1);
    Ok(())
}

pub struct OpusTrackWriter {
    path: PathBuf,
    channels: u8,
    encoder: *mut opusic_sys::OpusEncoder,
    writer: BufWriter<File>,
    serial_no: u32,
    page_seq: u32,
    pre_skip: u16,
    pcm_accum: Vec<f32>,
    pending_packets: Vec<Vec<u8>>,
    encoded_pcm_frames: u64,
    total_input_frames: u64,
    bucket_frames: usize,
    bucket_peak_ch0: f32,
    bucket_peak_ch1: f32,
    waveform_peaks_20hz: Vec<u8>,
    last_mic_level: f32,
    last_app_level: f32,
}

// SAFETY: `OpusEncoder` state is owned exclusively by `OpusTrackWriter` and never aliased.
unsafe impl Send for OpusTrackWriter {}

impl Drop for OpusTrackWriter {
    fn drop(&mut self) {
        if !self.encoder.is_null() {
            unsafe {
                opusic_sys::opus_encoder_destroy(self.encoder);
            }
            self.encoder = std::ptr::null_mut();
        }
    }
}

impl OpusTrackWriter {
    pub fn create(path: impl AsRef<Path>, channels: u8, serial_no: u32) -> VhResult<Self> {
        if !matches!(channels, 1 | 2) {
            return Err(VhError::Validation(format!(
                "OpusTrackWriter supports 1 (mono) or 2 (dual-track) channels, got {channels}"
            )));
        }
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut err: c_int = 0;
        let encoder = unsafe {
            opusic_sys::opus_encoder_create(
                LIVE_CAPTURE_SAMPLE_RATE_HZ as i32,
                channels as c_int,
                opusic_sys::OPUS_APPLICATION_AUDIO,
                &mut err,
            )
        };
        if err != opusic_sys::OPUS_OK || encoder.is_null() {
            return Err(VhError::Provider(format!(
                "Failed to initialize 48 kHz libopus encoder (code {err})"
            )));
        }

        let mut pre_skip: u16 = 312;
        unsafe {
            let target_bitrate: opusic_sys::opus_int32 = 48_000 * i32::from(channels);
            let _ = opusic_sys::opus_encoder_ctl(
                encoder,
                opusic_sys::OPUS_SET_BITRATE_REQUEST,
                target_bitrate,
            );
            let mut lookahead: opusic_sys::opus_int32 = 0;
            if opusic_sys::opus_encoder_ctl(
                encoder,
                opusic_sys::OPUS_GET_LOOKAHEAD_REQUEST,
                &mut lookahead,
            ) == opusic_sys::OPUS_OK
                && lookahead >= 0
            {
                pre_skip = lookahead as u16;
            }
        }

        let file = File::create(&path)?;
        let mut writer = BufWriter::new(file);
        let serial = if serial_no == 0 { 0x5648_4531 } else { serial_no };
        let mut page_seq = 0_u32;

        // RFC 7845 §5.1 Identification Header (`OpusHead`, 19 bytes on BOS page)
        let mut opus_head = Vec::with_capacity(19);
        opus_head.extend_from_slice(b"OpusHead");
        opus_head.push(1); // version 1
        opus_head.push(channels);
        opus_head.extend_from_slice(&pre_skip.to_le_bytes());
        opus_head.extend_from_slice(&LIVE_CAPTURE_SAMPLE_RATE_HZ.to_le_bytes());
        opus_head.extend_from_slice(&0_i16.to_le_bytes()); // output gain = 0 dB
        opus_head.push(0); // channel mapping family 0 (mono / stereo)
        write_ogg_page(&mut writer, 0x02, 0, serial, &mut page_seq, &[opus_head])?;

        // RFC 7845 §5.2 Comment Header (`OpusTags`)
        let vendor = b"voice-harness";
        let comment = b"ENCODER=Voice Harness E1 48kHz Opus";
        let mut opus_tags = Vec::with_capacity(16 + vendor.len() + comment.len());
        opus_tags.extend_from_slice(b"OpusTags");
        opus_tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
        opus_tags.extend_from_slice(vendor);
        opus_tags.extend_from_slice(&1_u32.to_le_bytes());
        opus_tags.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        opus_tags.extend_from_slice(comment);
        write_ogg_page(&mut writer, 0x00, 0, serial, &mut page_seq, &[opus_tags])?;
        writer.flush()?;

        Ok(Self {
            path,
            channels,
            encoder,
            writer,
            serial_no: serial,
            page_seq,
            pre_skip,
            pcm_accum: Vec::with_capacity(OPUS_FRAME_SAMPLES_48K * usize::from(channels) * 2),
            pending_packets: Vec::with_capacity(OPUS_PAGE_FLUSH_PACKETS),
            encoded_pcm_frames: 0,
            total_input_frames: 0,
            bucket_frames: 0,
            bucket_peak_ch0: 0.0,
            bucket_peak_ch1: 0.0,
            waveform_peaks_20hz: Vec::new(),
            last_mic_level: 0.0,
            last_app_level: 0.0,
        })
    }

    pub fn live_levels(&self) -> (f32, f32) {
        (self.last_mic_level, self.last_app_level)
    }

    pub fn write_mono_48k(&mut self, mic_samples: &[f32]) -> VhResult<()> {
        if self.channels != 1 {
            return Err(VhError::Validation(
                "write_mono_48k requires a 1-channel OpusTrackWriter".into(),
            ));
        }
        if mic_samples.is_empty() {
            return Ok(());
        }

        let mut peak = 0.0_f32;
        for &raw in mic_samples {
            let s = if raw.is_finite() {
                raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            peak = peak.max(s.abs());
            self.pcm_accum.push(s);
            self.bucket_peak_ch0 = self.bucket_peak_ch0.max(s.abs());
            self.bucket_frames += 1;
            if self.bucket_frames >= WAVEFORM_BUCKET_FRAMES_48K {
                self.waveform_peaks_20hz
                    .push(amplitude_to_perceptual_u8(self.bucket_peak_ch0));
                self.bucket_frames = 0;
                self.bucket_peak_ch0 = 0.0;
            }
        }
        self.last_mic_level = peak;
        self.last_app_level = 0.0;
        self.total_input_frames += mic_samples.len() as u64;
        self.encode_ready_frames(false)
    }

    /// Writes dual-track 48 kHz frames (`Ch0` = `Mic`, `Ch1` = `App`), padding any temporarily
    /// silent/shorter stream with sample-accurate `0.0` silence so timelines never drift.
    pub fn write_dual_48k(&mut self, mic_samples: &[f32], app_samples: &[f32]) -> VhResult<()> {
        if self.channels != 2 {
            return Err(VhError::Validation(
                "write_dual_48k requires a 2-channel OpusTrackWriter".into(),
            ));
        }
        let frames = mic_samples.len().max(app_samples.len());
        if frames == 0 {
            return Ok(());
        }

        let mut mic_peak = 0.0_f32;
        let mut app_peak = 0.0_f32;

        for i in 0..frames {
            let m_raw = mic_samples.get(i).copied().unwrap_or(0.0);
            let a_raw = app_samples.get(i).copied().unwrap_or(0.0);
            let m = if m_raw.is_finite() {
                m_raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let a = if a_raw.is_finite() {
                a_raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            mic_peak = mic_peak.max(m.abs());
            app_peak = app_peak.max(a.abs());

            self.pcm_accum.push(m);
            self.pcm_accum.push(a);

            self.bucket_peak_ch0 = self.bucket_peak_ch0.max(m.abs());
            self.bucket_peak_ch1 = self.bucket_peak_ch1.max(a.abs());
            self.bucket_frames += 1;
            if self.bucket_frames >= WAVEFORM_BUCKET_FRAMES_48K {
                self.waveform_peaks_20hz
                    .push(amplitude_to_perceptual_u8(self.bucket_peak_ch0));
                self.waveform_peaks_20hz
                    .push(amplitude_to_perceptual_u8(self.bucket_peak_ch1));
                self.bucket_frames = 0;
                self.bucket_peak_ch0 = 0.0;
                self.bucket_peak_ch1 = 0.0;
            }
        }

        self.last_mic_level = mic_peak;
        self.last_app_level = app_peak;
        self.total_input_frames += frames as u64;
        self.encode_ready_frames(false)
    }

    fn encode_one_20ms_frame(
        encoder: *mut opusic_sys::OpusEncoder,
        frame_interleaved: &[f32],
    ) -> VhResult<Vec<u8>> {
        let mut packet_buf = vec![0_u8; 4_000];
        let encoded_len = unsafe {
            opusic_sys::opus_encode_float(
                encoder,
                frame_interleaved.as_ptr(),
                OPUS_FRAME_SAMPLES_48K as c_int,
                packet_buf.as_mut_ptr() as *mut c_uchar,
                packet_buf.len() as i32,
            )
        };
        if encoded_len < 0 {
            return Err(VhError::Provider(format!(
                "libopus opus_encode_float failed (code {encoded_len})"
            )));
        }
        packet_buf.truncate(encoded_len as usize);
        Ok(packet_buf)
    }

    fn encode_ready_frames(&mut self, force_flush_page: bool) -> VhResult<()> {
        let ch = usize::from(self.channels);
        let samples_per_frame = OPUS_FRAME_SAMPLES_48K * ch;

        while self.pcm_accum.len() >= samples_per_frame {
            let pkt =
                Self::encode_one_20ms_frame(self.encoder, &self.pcm_accum[..samples_per_frame])?;
            self.pcm_accum.drain(..samples_per_frame);
            self.encoded_pcm_frames += OPUS_FRAME_SAMPLES_48K as u64;
            self.pending_packets.push(pkt);

            if self.pending_packets.len() >= OPUS_PAGE_FLUSH_PACKETS {
                let granule = u64::from(self.pre_skip) + self.encoded_pcm_frames;
                write_ogg_page(
                    &mut self.writer,
                    0x00,
                    granule,
                    self.serial_no,
                    &mut self.page_seq,
                    &self.pending_packets,
                )?;
                self.pending_packets.clear();
                self.writer.flush()?;
            }
        }

        if force_flush_page && !self.pending_packets.is_empty() {
            let granule = u64::from(self.pre_skip) + self.encoded_pcm_frames;
            write_ogg_page(
                &mut self.writer,
                0x00,
                granule,
                self.serial_no,
                &mut self.page_seq,
                &self.pending_packets,
            )?;
            self.pending_packets.clear();
            self.writer.flush()?;
        }

        Ok(())
    }

    pub fn finalize(mut self) -> VhResult<FinalizedOpusArtifact> {
        let ch = usize::from(self.channels);
        let samples_per_frame = OPUS_FRAME_SAMPLES_48K * ch;

        // Ensure at least 1 audio frame exists even if stopped instantaneously
        if self.total_input_frames == 0 && self.pcm_accum.is_empty() {
            self.pcm_accum.resize(samples_per_frame, 0.0);
            self.total_input_frames = OPUS_FRAME_SAMPLES_48K as u64;
        }

        // Pad remaining lookahead (`pre_skip`) + tail alignment to a 20 ms frame boundary
        let lookahead_samples = usize::from(self.pre_skip) * ch;
        self.pcm_accum
            .extend(std::iter::repeat_n(0.0_f32, lookahead_samples));
        let rem = self.pcm_accum.len() % samples_per_frame;
        if rem != 0 {
            self.pcm_accum
                .extend(std::iter::repeat_n(0.0_f32, samples_per_frame - rem));
        }

        while self.pcm_accum.len() >= samples_per_frame {
            // Flush intermediate pages as normal (non-EOS) pages, keeping the final packet(s) for EOS
            if self.pending_packets.len() >= OPUS_PAGE_FLUSH_PACKETS
                && self.pcm_accum.len() > samples_per_frame
            {
                let granule = u64::from(self.pre_skip) + self.encoded_pcm_frames;
                write_ogg_page(
                    &mut self.writer,
                    0x00,
                    granule,
                    self.serial_no,
                    &mut self.page_seq,
                    &self.pending_packets,
                )?;
                self.pending_packets.clear();
            }
            let pkt =
                Self::encode_one_20ms_frame(self.encoder, &self.pcm_accum[..samples_per_frame])?;
            self.pcm_accum.drain(..samples_per_frame);
            self.encoded_pcm_frames += OPUS_FRAME_SAMPLES_48K as u64;
            self.pending_packets.push(pkt);
        }

        if self.bucket_frames > 0 {
            self.waveform_peaks_20hz
                .push(amplitude_to_perceptual_u8(self.bucket_peak_ch0));
            if self.channels == 2 {
                self.waveform_peaks_20hz
                    .push(amplitude_to_perceptual_u8(self.bucket_peak_ch1));
            }
            self.bucket_frames = 0;
        }

        // RFC 7845 §4 end-trimming: final EOS page granule position equals `pre_skip + total_input_frames`
        let eos_granule = u64::from(self.pre_skip) + self.total_input_frames;
        write_ogg_page(
            &mut self.writer,
            0x04,
            eos_granule,
            self.serial_no,
            &mut self.page_seq,
            &self.pending_packets,
        )?;
        self.pending_packets.clear();
        self.writer.flush()?;

        let duration_ms = ((self.total_input_frames as f64
            / LIVE_CAPTURE_SAMPLE_RATE_HZ as f64)
            * 1_000.0)
            .round()
            .max(1.0) as i64;

        Ok(FinalizedOpusArtifact {
            path: self.path.clone(),
            channels: self.channels,
            sample_rate_hz: LIVE_CAPTURE_SAMPLE_RATE_HZ,
            total_frames: self.total_input_frames,
            duration_ms,
            waveform_peaks_20hz: self.waveform_peaks_20hz.clone(),
        })
    }
}

// ============================================================================
// 3. Deterministic Headless `FixtureAudioCaptureSource` (Seam 1 & Seam 2 Tests)
// ============================================================================

struct FixtureSessionHandle {
    paused: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    mic_obs: SpscLevelObserver,
    app_obs: Option<SpscLevelObserver>,
    worker_join: Option<std::thread::JoinHandle<VhResult<FinalizedOpusArtifact>>>,
}

pub struct FixtureAudioCaptureSource {
    streams: Mutex<Vec<DetectedAudioStream>>,
    sessions: Mutex<HashMap<String, FixtureSessionHandle>>,
}

impl Default for FixtureAudioCaptureSource {
    fn default() -> Self {
        Self::new()
    }
}

impl FixtureAudioCaptureSource {
    pub fn new() -> Self {
        Self {
            streams: Mutex::new(Vec::new()),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_streams(streams: Vec<DetectedAudioStream>) -> Self {
        Self {
            streams: Mutex::new(streams),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_streams(&self, streams: Vec<DetectedAudioStream>) {
        if let Ok(mut guard) = self.streams.lock() {
            *guard = streams;
        }
    }
}

#[async_trait]
impl AudioCaptureSource for FixtureAudioCaptureSource {
    async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
        let guard = self
            .streams
            .lock()
            .map_err(|_| VhError::Concurrency("Fixture stream mutex poisoned".into()))?;
        Ok(guard.clone())
    }

    async fn list_input_devices(&self) -> VhResult<Vec<AudioInputDevice>> {
        Ok(vec![
            AudioInputDevice {
                id: "default".to_string(),
                name: "System Default".to_string(),
                description: "Follows active desktop microphone".to_string(),
                is_default: true,
            },
            AudioInputDevice {
                id: "alsa_input.usb-Shure_MV7-00.mono-fallback".to_string(),
                name: "Shure MV7 USB Microphone".to_string(),
                description: "USB Audio · Mono 48 kHz".to_string(),
                is_default: false,
            },
        ])
    }

    async fn list_output_devices(&self) -> VhResult<Vec<AudioOutputDevice>> {
        Ok(vec![
            AudioOutputDevice {
                id: "default".to_string(),
                name: "Follow System Default".to_string(),
                description: "Routes passthrough to active desktop speakers or headphones".to_string(),
                is_default: true,
                is_virtual: false,
            },
            AudioOutputDevice {
                id: "alsa_output.usb-studio-headphones".to_string(),
                name: "USB-C Studio Headphones".to_string(),
                description: "USB Audio · Stereo 48 kHz".to_string(),
                is_default: false,
                is_virtual: false,
            },
            AudioOutputDevice {
                id: "alsa_output.pci-desktop-monitors".to_string(),
                name: "Desktop Monitors".to_string(),
                description: "Line Out · Stereo 48 kHz".to_string(),
                is_default: false,
                is_virtual: false,
            },
        ])
    }

    async fn start_session(&self, config: CaptureSessionConfig) -> VhResult<()> {
        let is_dual = config.capture_kind == CaptureKind::CaptureMeeting
            && !config.selected_stream_node_ids.is_empty();
        let channels = if is_dual { 2_u8 } else { 1_u8 };
        fs::create_dir_all(&config.output_dir)?;
        let out_path = config
            .output_dir
            .join(format!("{}.opus", config.session_id));

        let writer = OpusTrackWriter::create(&out_path, channels, 0x5648_1300)?;
        let (mut mic_prod, mut mic_cons, mic_obs) = spsc_ring_pair(48_000 * 8);
        let (mut app_prod_opt, mut app_cons_opt, app_obs_opt) = if is_dual {
            let (p, c, o) = spsc_ring_pair(48_000 * 8);
            (Some(p), Some(c), Some(o))
        } else {
            (None, None, None)
        };

        let paused = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));

        // Seed an immediate deterministic 400 ms burst through the lock-free SPSC rings so
        // headless tests see live levels and non-empty 48 kHz `.opus` audio without sleeping!
        let initial_frames = (LIVE_CAPTURE_SAMPLE_RATE_HZ as usize * 400) / 1_000; // 19,200 frames
        let mut init_mic = Vec::with_capacity(initial_frames);
        let mut init_app = Vec::with_capacity(initial_frames);
        for i in 0..initial_frames {
            let t = i as f32 / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32;
            init_mic.push((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.55);
            // Leave the last 60 ms silent on App track to exercise sample-accurate silence padding
            if i < initial_frames - 2_880 {
                init_app.push((2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.42);
            }
        }
        let _ = mic_prod.push_rt(Some(0), &init_mic);
        if let Some(ref mut ap) = app_prod_opt {
            let _ = ap.push_rt(Some(0), &init_app);
        }

        let paused_worker = Arc::clone(&paused);
        let stop_worker = Arc::clone(&stop_flag);
        let mic_obs_worker = mic_obs.clone();
        let app_obs_worker = app_obs_opt.clone();

        let worker_join = std::thread::spawn(move || -> VhResult<FinalizedOpusArtifact> {
            let mut opus_writer = writer;
            let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K];
            let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K];
            let mut phase_idx: usize = initial_frames;

            // Drain initial seeded SPSC burst immediately
            loop {
                let m_avail = mic_cons.available();
                let a_avail = app_cons_opt.as_ref().map(|c| c.available()).unwrap_or(0);
                if m_avail == 0 && a_avail == 0 {
                    break;
                }
                let m_read = mic_cons.pop_into(&mut mic_buf);
                if let Some(ref mut ac) = app_cons_opt {
                    let a_read = ac.pop_into(&mut app_buf);
                    opus_writer.write_dual_48k(&mic_buf[..m_read], &app_buf[..a_read])?;
                } else {
                    opus_writer.write_mono_48k(&mic_buf[..m_read])?;
                }
            }

            while !stop_worker.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(20));
                if stop_worker.load(Ordering::Acquire) {
                    break;
                }
                if paused_worker.load(Ordering::Acquire) {
                    mic_obs_worker.set_level(0.0);
                    if let Some(ref ao) = app_obs_worker {
                        ao.set_level(0.0);
                    }
                    continue;
                }

                // Synthesize 20 ms (`960` frames @ 48 kHz) through SPSC producer -> consumer
                let mut synth_m = [0.0_f32; OPUS_FRAME_SAMPLES_48K];
                let mut synth_a = [0.0_f32; OPUS_FRAME_SAMPLES_48K];
                for i in 0..OPUS_FRAME_SAMPLES_48K {
                    let t = (phase_idx + i) as f32 / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32;
                    synth_m[i] = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.55;
                    synth_a[i] = (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.42;
                }
                phase_idx = phase_idx.wrapping_add(OPUS_FRAME_SAMPLES_48K);

                let _ = mic_prod.push_rt(Some(phase_idx as u64), &synth_m);
                let m_read = mic_cons.pop_into(&mut mic_buf);
                if let (Some(ref mut ap), Some(ref mut ac)) = (&mut app_prod_opt, &mut app_cons_opt)
                {
                    let _ = ap.push_rt(Some(phase_idx as u64), &synth_a);
                    let a_read = ac.pop_into(&mut app_buf);
                    opus_writer.write_dual_48k(&mic_buf[..m_read], &app_buf[..a_read])?;
                } else {
                    opus_writer.write_mono_48k(&mic_buf[..m_read])?;
                }
            }

            opus_writer.finalize()
        });

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| VhError::Concurrency("Fixture session mutex poisoned".into()))?;
        guard.insert(
            config.session_id,
            FixtureSessionHandle {
                paused,
                stop_flag,
                mic_obs,
                app_obs: app_obs_opt,
                worker_join: Some(worker_join),
            },
        );
        Ok(())
    }

    async fn pause_session(&self, session_id: &str) -> VhResult<()> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| VhError::Concurrency("Fixture session mutex poisoned".into()))?;
        let sess = guard
            .get(session_id)
            .ok_or_else(|| VhError::NotFound(format!("Session '{session_id}' not found")))?;
        sess.paused.store(true, Ordering::Release);
        sess.mic_obs.set_level(0.0);
        if let Some(ref ao) = sess.app_obs {
            ao.set_level(0.0);
        }
        Ok(())
    }

    async fn resume_session(&self, session_id: &str) -> VhResult<()> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| VhError::Concurrency("Fixture session mutex poisoned".into()))?;
        let sess = guard
            .get(session_id)
            .ok_or_else(|| VhError::NotFound(format!("Session '{session_id}' not found")))?;
        sess.paused.store(false, Ordering::Release);
        sess.mic_obs.set_level(0.55);
        if let Some(ref ao) = sess.app_obs {
            ao.set_level(0.42);
        }
        Ok(())
    }

    async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
        let mut handle = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| VhError::Concurrency("Fixture session mutex poisoned".into()))?;
            guard
                .remove(session_id)
                .ok_or_else(|| VhError::NotFound(format!("Session '{session_id}' not found")))?
        };
        handle.stop_flag.store(true, Ordering::Release);
        let finalized = match handle.worker_join.take() {
            Some(jh) => jh
                .join()
                .map_err(|_| VhError::Concurrency("Opus writer worker thread panicked".into()))??,
            None => {
                return Err(VhError::Validation(
                    "Recording session worker already stopped".into(),
                ))
            }
        };

        Ok(CaptureSessionArtifacts {
            session_id: session_id.to_string(),
            app_track_path: if finalized.channels == 2 {
                Some(finalized.path.clone())
            } else {
                None
            },
            primary_media_path: finalized.path,
            duration_ms: finalized.duration_ms,
            waveform_peaks_20hz: finalized.waveform_peaks_20hz,
        })
    }

    fn read_live_levels(&self, session_id: &str) -> (f32, f32) {
        let Ok(guard) = self.sessions.lock() else {
            return (0.0, 0.0);
        };
        let Some(sess) = guard.get(session_id) else {
            return (0.0, 0.0);
        };
        if sess.paused.load(Ordering::Acquire) {
            return (0.0, 0.0);
        }
        let mic = sess.mic_obs.latest_level();
        let app = sess
            .app_obs
            .as_ref()
            .map(|o| o.latest_level())
            .unwrap_or(0.0);
        (mic, app)
    }
}

// ============================================================================
// 4. Recording Orchestrator & `VhService` Lifecycle API
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordingLifecycleState {
    Idle,
    Recording,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSessionStatus {
    pub state: RecordingLifecycleState,
    pub session_id: Option<String>,
    pub workspace_id: Option<String>,
    pub title: Option<String>,
    pub elapsed_ms: i64,
    pub mic_level: f32,
    pub app_level: f32,
    #[serde(default)]
    pub mic_silent_secs: u32,
    #[serde(default)]
    pub app_silent_secs: u32,
    pub capture_kind: CaptureKind,
    pub selected_streams: Vec<DetectedAudioStream>,
    pub target_area: Area,
    pub target_sub_area: Option<String>,
    pub matched_rule_label: Option<String>,
}

impl Default for RecordingSessionStatus {
    fn default() -> Self {
        Self {
            state: RecordingLifecycleState::Idle,
            session_id: None,
            workspace_id: None,
            title: None,
            elapsed_ms: 0,
            mic_level: 0.0,
            app_level: 0.0,
            mic_silent_secs: 0,
            app_silent_secs: 0,
            capture_kind: CaptureKind::CaptureSingle,
            selected_streams: Vec::new(),
            target_area: Area::Unsorted,
            target_sub_area: None,
            matched_rule_label: None,
        }
    }
}

fn default_paste_shortcut_style() -> String {
    "ctrl_v".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CaptureWorkbenchPrefs {
    pub auto_meeting_monitor: bool,
    pub auto_start_on_rule_match: bool,
    pub copy_dictation_to_clipboard: bool,
    pub preferred_mic_device_id: Option<String>,
    #[serde(default)]
    pub auto_paste_dictation: bool,
    #[serde(default = "default_paste_shortcut_style", alias = "pasteShortcutMode")]
    pub paste_shortcut_style: String,
    #[serde(default = "default_true")]
    pub auto_wrap_meetings: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray_on_close: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default = "default_true")]
    pub auto_tag_on_transcribe: bool,
    #[serde(default = "default_true")]
    pub companion_pill_enabled: bool,
}

impl Default for CaptureWorkbenchPrefs {
    fn default() -> Self {
        Self {
            auto_meeting_monitor: false,
            auto_start_on_rule_match: false,
            copy_dictation_to_clipboard: false,
            preferred_mic_device_id: None,
            auto_paste_dictation: false,
            paste_shortcut_style: default_paste_shortcut_style(),
            auto_wrap_meetings: true,
            minimize_to_tray_on_close: true,
            launch_at_login: false,
            auto_tag_on_transcribe: true,
            companion_pill_enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRecordingRequest {
    pub workspace_id: String,
    pub title: Option<String>,
    pub capture_kind: Option<CaptureKind>,
    pub selected_stream_node_ids: Option<Vec<String>>,
    pub mic_device_id: Option<String>,
    pub target_area: Option<Area>,
    pub target_sub_area: Option<String>,
    /// When `false`, files into `Unsorted` with `suggested_destination` populated from any matched Source Rule.
    pub lock_rule_destination: Option<bool>,
    #[serde(default)]
    pub prepared_capture_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoppedRecordingResult {
    pub capture: CaptureDetail,
    pub primary_media_path: PathBuf,
    pub mic_scratch_wav_path: PathBuf,
    pub app_scratch_wav_path: Option<PathBuf>,
    pub queued_job_id: String,
}

struct ActiveRecordingSession {
    session_id: String,
    workspace_id: String,
    title: Option<String>,
    capture_kind: CaptureKind,
    selected_streams: Vec<DetectedAudioStream>,
    target_area: Area,
    target_sub_area: Option<String>,
    matched_rule: Option<SourceRuleMatchResult>,
    prepared_capture_id: Option<String>,
    paused: bool,
    accumulated_ms: i64,
    last_resumed_at: Instant,
    started_at_iso: String,
    last_mic_signal_ms: AtomicU64,
    last_app_signal_ms: AtomicU64,
}

#[derive(Default)]
pub(crate) struct RecordingOrchestrator {
    active: Mutex<Option<ActiveRecordingSession>>,
    starting: AtomicBool,
}

impl RecordingOrchestrator {
    pub(crate) fn new() -> Self {
        Self {
            active: Mutex::new(None),
            starting: AtomicBool::new(false),
        }
    }
}

struct StartingFlagGuard<'a>(&'a AtomicBool);

impl Drop for StartingFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn resample_48k_to_16k(samples: &[f32], src_rate: u32) -> VhResult<Vec<f32>> {
    if samples.is_empty() || src_rate == SCRATCH_SAMPLE_RATE_HZ || src_rate == 0 {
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
    .map_err(|e| VhError::Validation(format!("Resampler init failed: {e}")))?;

    let chunk_in = resampler.input_frames_next();
    let chunk_out = resampler.output_frames_max();
    let delay = resampler.output_delay();

    let mut out = Vec::with_capacity(expected_out + chunk_out * 2);
    let mut out_buf = vec![vec![0.0_f32; chunk_out]; 1];

    let mut pos = 0;
    while pos + chunk_in <= samples.len() {
        let (_, written) = resampler
            .process_into_buffer(&[&samples[pos..pos + chunk_in]], &mut out_buf, None)
            .map_err(|e| VhError::Validation(format!("Resample chunk failed: {e}")))?;
        out.extend_from_slice(&out_buf[0][..written]);
        pos += chunk_in;
    }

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

    if out.len() > delay {
        let end = (delay + expected_out).min(out.len());
        Ok(out[delay..end].to_vec())
    } else {
        Ok(out)
    }
}

/// Splits a 2-channel (`Ch0` = Mic, `Ch1` = App) 48 kHz `.opus` file into separate 16 kHz mono
/// scratch WAVs and interleaved dual-channel 20 Hz perceptual `u8` waveform peaks.
fn split_stereo_opus_to_dual_16k_scratch(
    opus_path: &Path,
    scratch_dir: &Path,
    capture_id: &str,
) -> VhResult<Option<(PathBuf, PathBuf, Vec<u8>)>> {
    let file = File::open(opus_path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("opus");

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| VhError::Provider(format!("Symphonia dual-track Opus probe failed: {e}")))?;

    let mut format = probed.format;
    let Some(track) = format.tracks().first() else {
        return Ok(None);
    };
    let track_id = track.id;
    let params = track.codec_params.clone();
    let ch_count = params.channels.map(|c| c.count()).unwrap_or(1);
    if ch_count < 2 {
        return Ok(None);
    }

    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_all::<OpusDecoder>();
    let mut decoder = registry
        .make(&params, &DecoderOptions::default())
        .map_err(|e| VhError::Provider(format!("OpusDecoder init failed: {e}")))?;

    let mut src_rate = params.sample_rate.unwrap_or(LIVE_CAPTURE_SAMPLE_RATE_HZ);
    let mut ch0_raw = Vec::<f32>::new();
    let mut ch1_raw = Vec::<f32>::new();

    loop {
        let packet = match format.next_packet() {
            Ok(pkt) => pkt,
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        if let Ok(decoded) = decoder.decode(&packet) {
            let spec = *decoded.spec();
            if spec.rate > 0 {
                src_rate = spec.rate;
            }
            let frames = decoded.frames();
            let channels = spec.channels.count().max(2);
            if frames == 0 {
                continue;
            }
            let mut sb = SampleBuffer::<f32>::new(frames as u64, spec);
            sb.copy_interleaved_ref(decoded);
            for frame in sb.samples().chunks_exact(channels) {
                ch0_raw.push(frame[0]);
                ch1_raw.push(frame[1]);
            }
        }
    }

    if ch0_raw.is_empty() && ch1_raw.is_empty() {
        return Ok(None);
    }

    let mic_16k = resample_48k_to_16k(&ch0_raw, src_rate)?;
    let app_16k = resample_48k_to_16k(&ch1_raw, src_rate)?;
    let mic_wav = scratch_dir.join(format!("{capture_id}_mic_16k.wav"));
    let app_wav = scratch_dir.join(format!("{capture_id}_app_16k.wav"));
    write_scratch_wav_16k(&mic_wav, &mic_16k)?;
    write_scratch_wav_16k(&app_wav, &app_16k)?;
    let dual_peaks = compute_interleaved_dual_peaks_20hz(&mic_16k, &app_16k);

    Ok(Some((mic_wav, app_wav, dual_peaks)))
}

const SILENCE_SIGNAL_THRESHOLD: f32 = 0.012;

fn build_status_snapshot(
    sess: &ActiveRecordingSession,
    capture_source: &dyn AudioCaptureSource,
) -> RecordingSessionStatus {
    let elapsed_ms = if sess.paused {
        sess.accumulated_ms
    } else {
        sess.accumulated_ms
            .saturating_add(sess.last_resumed_at.elapsed().as_millis() as i64)
    };
    let (mic_level, app_level) = if sess.paused {
        (0.0, 0.0)
    } else {
        capture_source.read_live_levels(&sess.session_id)
    };
    let state = if sess.paused {
        RecordingLifecycleState::Paused
    } else {
        RecordingLifecycleState::Recording
    };
    let (mic_silent_secs, app_silent_secs) = if state == RecordingLifecycleState::Recording {
        let elapsed_u64 = elapsed_ms.max(0) as u64;
        let mic_silent = if mic_level >= SILENCE_SIGNAL_THRESHOLD {
            sess.last_mic_signal_ms
                .store(elapsed_u64, Ordering::Relaxed);
            0
        } else {
            let last = sess.last_mic_signal_ms.load(Ordering::Relaxed);
            (elapsed_u64.saturating_sub(last) / 1_000) as u32
        };
        let app_silent = if sess.capture_kind == CaptureKind::CaptureMeeting {
            if app_level >= SILENCE_SIGNAL_THRESHOLD {
                sess.last_app_signal_ms
                    .store(elapsed_u64, Ordering::Relaxed);
                0
            } else {
                let last = sess.last_app_signal_ms.load(Ordering::Relaxed);
                (elapsed_u64.saturating_sub(last) / 1_000) as u32
            }
        } else {
            0
        };
        (mic_silent, app_silent)
    } else {
        (0, 0)
    };

    RecordingSessionStatus {
        state,
        session_id: Some(sess.session_id.clone()),
        workspace_id: Some(sess.workspace_id.clone()),
        title: sess.title.clone(),
        elapsed_ms,
        mic_level,
        app_level,
        mic_silent_secs,
        app_silent_secs,
        capture_kind: sess.capture_kind,
        selected_streams: sess.selected_streams.clone(),
        target_area: sess.target_area,
        target_sub_area: sess.target_sub_area.clone(),
        matched_rule_label: sess.matched_rule.as_ref().map(|m| m.rule_label.clone()),
    }
}

impl VhService {
    pub async fn list_capture_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
        let raw = self.capture_source().list_streams().await?;
        Ok(crate::source_rules::prioritize_detected_streams(raw))
    }

    pub async fn list_audio_input_devices(&self) -> VhResult<Vec<AudioInputDevice>> {
        self.capture_source().list_input_devices().await
    }

    /// Evaluates live audio streams against enabled **Source Rules** to pre-select stream(s),
    /// **Capture Kind**, and target **Area** / sub-area — strictly WITHOUT auto-starting capture.
    pub async fn inspect_recording_setup(
        &self,
        workspace_id: &str,
    ) -> VhResult<RecordingSetupProposal> {
        let streams = self.capture_source().list_streams().await?;
        let rules = self.list_source_rules(workspace_id)?;
        Ok(build_recording_setup_proposal(streams, rules))
    }

    pub fn get_recording_status(&self) -> VhResult<RecordingSessionStatus> {
        let guard = self
            .recording_orchestrator()
            .active
            .lock()
            .map_err(|_| VhError::Concurrency("Recording orchestrator mutex poisoned".into()))?;
        match guard.as_ref() {
            Some(sess) => Ok(build_status_snapshot(sess, self.capture_source().as_ref())),
            None => Ok(RecordingSessionStatus::default()),
        }
    }

    pub async fn start_recording_session(
        &self,
        req: StartRecordingRequest,
        now: DateTime<Utc>,
    ) -> VhResult<RecordingSessionStatus> {
        if self
            .recording_orchestrator()
            .starting
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(VhError::Validation("Recording is already starting".into()));
        }
        let _starting_guard = StartingFlagGuard(&self.recording_orchestrator().starting);

        {
            let guard = self
                .recording_orchestrator()
                .active
                .lock()
                .map_err(|_| {
                    VhError::Concurrency("Recording orchestrator mutex poisoned".into())
                })?;
            if guard.is_some() {
                return Err(VhError::Validation(
                    "A recording session is already active; stop it before starting a new session"
                        .into(),
                ));
            }
        }

        let proposal = self.inspect_recording_setup(&req.workspace_id).await?;
        let mut selected_ids = match req.selected_stream_node_ids {
            Some(explicit_ids) => explicit_ids,
            None => proposal.preselected_stream_node_ids.clone(),
        };

        let capture_kind = req.capture_kind.unwrap_or_else(|| {
            if !selected_ids.is_empty() {
                CaptureKind::CaptureMeeting
            } else {
                CaptureKind::CaptureSingle
            }
        });

        let mut selected_streams: Vec<DetectedAudioStream> = proposal
            .detected_streams
            .iter()
            .filter(|s| selected_ids.contains(&s.node_id))
            .cloned()
            .collect();

        // Auto-tap the opt-in `Voice Harness Output` virtual sink for Track 1 during meetings.
        if capture_kind == CaptureKind::CaptureMeeting {
            if let Ok(vo_cfg) = self.get_virtual_output_config() {
                let vo_status =
                    crate::pipewire_virtual_sink::global_virtual_output_manager().snapshot(&vo_cfg);
                let token = crate::pipewire_virtual_sink::VIRTUAL_OUTPUT_STREAM_TOKEN;
                let already_selected = selected_ids.iter().any(|id| id == token);
                if vo_cfg.enabled
                    && vo_cfg.auto_tap_on_record
                    && !already_selected
                    && (vo_status.has_active_signal || selected_ids.is_empty())
                {
                    selected_ids.insert(0, token.to_string());
                    selected_streams.insert(
                        0,
                        DetectedAudioStream {
                            node_id: token.to_string(),
                            portal_app_id: None,
                            application_id: Some("io.diononline.voice-harness.output".into()),
                            binary_name: None,
                            display_name: crate::pipewire_virtual_sink::VIRTUAL_OUTPUT_DESCRIPTION
                                .to_string(),
                            has_active_output: true,
                            has_active_mic: false,
                        },
                    );
                }
            }
        }

        let lock_rule = req.lock_rule_destination.unwrap_or(true);
        let (target_area, target_sub_area) = match req.target_area {
            Some(explicit_area) => {
                let sub = if explicit_area == Area::Unsorted {
                    None
                } else {
                    normalize_optional_str(req.target_sub_area)
                };
                explicit_area.validate_sub_area(sub.as_deref())?;
                (explicit_area, sub)
            }
            None if lock_rule && proposal.matched_rule.is_some() => (
                proposal.suggested_area,
                proposal.suggested_sub_area.clone(),
            ),
            None => (Area::Unsorted, None),
        };

        let session_id = format!("rec-{}", Uuid::new_v4());
        let live_output_dir = self.scratch_dir().join("live_sessions");
        fs::create_dir_all(&live_output_dir)?;

        let mut effective_mic = normalize_optional_str(req.mic_device_id)
            .or_else(|| {
                self.get_capture_workbench_prefs()
                    .ok()
                    .and_then(|p| normalize_optional_str(p.preferred_mic_device_id))
            })
            .filter(|id| id != "default");

        // Verify preferred/selected mic still exists live so an unplugged headset falls back to System Default.
        if let Some(wanted_id) = effective_mic.clone() {
            if let Ok(live_devices) = self.capture_source().list_input_devices().await {
                let exists = live_devices
                    .iter()
                    .any(|d| d.id != "default" && d.id == wanted_id);
                if !exists {
                    effective_mic = None;
                }
            }
        }

        let prepared_capture_id = normalize_optional_str(req.prepared_capture_id);

        let session_cfg = CaptureSessionConfig {
            session_id: session_id.clone(),
            capture_kind,
            mic_device_id: effective_mic,
            selected_stream_node_ids: if capture_kind == CaptureKind::CaptureMeeting {
                selected_ids
            } else {
                Vec::new()
            },
            output_dir: live_output_dir,
            sample_rate_hz: LIVE_CAPTURE_SAMPLE_RATE_HZ,
        };

        self.capture_source().start_session(session_cfg).await?;
        self.set_recording_active(true);

        if let Some(ref prep_id) = prepared_capture_id {
            let _ = self.snapshot_pre_meeting_notes(prep_id);
        }

        let active_sess = ActiveRecordingSession {
            session_id,
            workspace_id: req.workspace_id,
            title: normalize_optional_str(req.title),
            capture_kind,
            selected_streams,
            target_area,
            target_sub_area,
            matched_rule: proposal.matched_rule,
            prepared_capture_id,
            paused: false,
            accumulated_ms: 0,
            last_resumed_at: Instant::now(),
            started_at_iso: now.to_rfc3339(),
            last_mic_signal_ms: AtomicU64::new(0),
            last_app_signal_ms: AtomicU64::new(0),
        };

        let snapshot = build_status_snapshot(&active_sess, self.capture_source().as_ref());
        let mut guard = self
            .recording_orchestrator()
            .active
            .lock()
            .map_err(|_| VhError::Concurrency("Recording orchestrator mutex poisoned".into()))?;
        *guard = Some(active_sess);
        Ok(snapshot)
    }

    pub async fn pause_recording_session(&self) -> VhResult<RecordingSessionStatus> {
        let session_id = {
            let guard = self
                .recording_orchestrator()
                .active
                .lock()
                .map_err(|_| {
                    VhError::Concurrency("Recording orchestrator mutex poisoned".into())
                })?;
            let sess = guard.as_ref().ok_or_else(|| {
                VhError::Validation("No active recording session to pause".into())
            })?;
            if sess.paused {
                return Ok(build_status_snapshot(sess, self.capture_source().as_ref()));
            }
            sess.session_id.clone()
        };

        self.capture_source().pause_session(&session_id).await?;

        let mut guard = self
            .recording_orchestrator()
            .active
            .lock()
            .map_err(|_| VhError::Concurrency("Recording orchestrator mutex poisoned".into()))?;
        let sess = guard
            .as_mut()
            .ok_or_else(|| VhError::Validation("No active recording session to pause".into()))?;
        if !sess.paused {
            sess.accumulated_ms = sess
                .accumulated_ms
                .saturating_add(sess.last_resumed_at.elapsed().as_millis() as i64);
            sess.paused = true;
        }
        Ok(build_status_snapshot(sess, self.capture_source().as_ref()))
    }

    pub async fn resume_recording_session(&self) -> VhResult<RecordingSessionStatus> {
        let session_id = {
            let guard = self
                .recording_orchestrator()
                .active
                .lock()
                .map_err(|_| {
                    VhError::Concurrency("Recording orchestrator mutex poisoned".into())
                })?;
            let sess = guard.as_ref().ok_or_else(|| {
                VhError::Validation("No active recording session to resume".into())
            })?;
            if !sess.paused {
                return Ok(build_status_snapshot(sess, self.capture_source().as_ref()));
            }
            sess.session_id.clone()
        };

        self.capture_source().resume_session(&session_id).await?;

        let mut guard = self
            .recording_orchestrator()
            .active
            .lock()
            .map_err(|_| VhError::Concurrency("Recording orchestrator mutex poisoned".into()))?;
        let sess = guard
            .as_mut()
            .ok_or_else(|| VhError::Validation("No active recording session to resume".into()))?;
        if sess.paused {
            sess.paused = false;
            sess.last_resumed_at = Instant::now();
        }
        Ok(build_status_snapshot(sess, self.capture_source().as_ref()))
    }

    pub async fn stop_recording_session(
        &self,
        now: DateTime<Utc>,
    ) -> VhResult<StoppedRecordingResult> {
        let sess = {
            let mut guard = self
                .recording_orchestrator()
                .active
                .lock()
                .map_err(|_| {
                    VhError::Concurrency("Recording orchestrator mutex poisoned".into())
                })?;
            guard.take().ok_or_else(|| {
                VhError::Validation("No active recording session to stop".into())
            })?
        };

        let stop_res = self.capture_source().stop_session(&sess.session_id).await;
        self.set_recording_active(false);
        let artifacts = stop_res?;

        // Always remove the temporary un-ingested live session file, including on early error paths.
        struct TempMediaCleanup(PathBuf);
        impl Drop for TempMediaCleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _temp_media_cleanup = TempMediaCleanup(artifacts.primary_media_path.clone());

        let app_names: Vec<String> = sess
            .selected_streams
            .iter()
            .map(|s| s.display_name.clone())
            .collect();
        let default_title = match (&sess.title, sess.capture_kind, app_names.first()) {
            (Some(custom), _, _) => custom.clone(),
            (None, CaptureKind::CaptureMeeting, Some(primary_app)) => {
                format!("{primary_app} Session")
            }
            (None, CaptureKind::CaptureMeeting, None) => "Dual-Track Session".into(),
            (None, CaptureKind::CaptureSingle, _) => "Voice Note".into(),
        };

        let ingest_res = self.ingest_media(
            IngestMediaRequest {
                workspace_id: sess.workspace_id.clone(),
                source_path: artifacts.primary_media_path.clone(),
                title: Some(default_title),
                area: Some(sess.target_area),
                sub_area: sess.target_sub_area.clone(),
                folder: None,
                capture_kind: Some(sess.capture_kind),
                storage_kind: Some(MediaStorageKind::Managed),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(sess.started_at_iso),
            },
            now,
        )?;

        let capture_id = ingest_res.capture.id.clone();
        let mut mic_scratch_wav_path = ingest_res.mic_scratch_wav_path;
        let mut app_scratch_wav_path = ingest_res.app_scratch_wav_path;

        let dual_split = if sess.capture_kind == CaptureKind::CaptureMeeting {
            split_stereo_opus_to_dual_16k_scratch(
                &artifacts.primary_media_path,
                self.scratch_dir(),
                &capture_id,
            )?
        } else {
            None
        };

        let source_label = if sess.capture_kind == CaptureKind::CaptureMeeting {
            if app_names.is_empty() {
                "Dual-track Mic + App · 48 kHz (.opus)".to_string()
            } else {
                format!("{} + Mic · Dual-track 48 kHz (.opus)", app_names.join(" + "))
            }
        } else {
            "Default Mic · Mono 48 kHz (.opus)".to_string()
        };

        let suggested_dest = if sess.target_area == Area::Unsorted {
            if let Some(ref matched) = sess.matched_rule {
                Some(SuggestedDestination {
                    area: matched.rule.target_area,
                    sub_area: matched.rule.target_sub_area.clone(),
                    rule: matched.rule_label.clone(),
                })
            } else if sess.capture_kind == CaptureKind::CaptureSingle {
                Some(SuggestedDestination {
                    area: Area::Journal,
                    sub_area: None,
                    rule: "Single microphone -> Journal".into(),
                })
            } else {
                None
            }
        } else {
            None
        };

        let effective_selection =
            self.resolve_effective_transcription_selection(&sess.workspace_id, &capture_id)?;
        let queued_job_id = format!("job-{}", Uuid::new_v4());
        let ts = now.to_rfc3339();

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;

            if let Some((mic_wav, app_wav, dual_peaks)) = dual_split {
                mic_scratch_wav_path = mic_wav;
                app_scratch_wav_path = Some(app_wav);

                let peaks_to_store = if !dual_peaks.is_empty() {
                    dual_peaks
                } else {
                    artifacts.waveform_peaks_20hz.clone()
                };

                tx.execute(
                    "UPDATE captures
                     SET source_label = ?1,
                         waveform_peaks_20hz = ?2,
                         waveform_channels = 2,
                         suggested_area = ?3,
                         suggested_sub_area = ?4,
                         suggested_rule = ?5
                     WHERE id = ?6",
                    params![
                        source_label,
                        peaks_to_store,
                        suggested_dest.as_ref().map(|d| d.area.as_str()),
                        suggested_dest.as_ref().and_then(|d| d.sub_area.as_deref()),
                        suggested_dest.as_ref().map(|d| d.rule.as_str()),
                        capture_id,
                    ],
                )?;

                let existing_speakers: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM speakers WHERE capture_id = ?1",
                    params![capture_id],
                    |r| r.get(0),
                )?;
                let remote_label = app_names
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "App / Speakers".into());
                if existing_speakers == 0 {
                    let dur = ingest_res.capture.duration_ms.max(artifacts.duration_ms);
                    tx.execute(
                        "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                         VALUES (?1, ?2, 'spk-you', 'You (Mic)', 1, '--spk-1', ?3)",
                        params![format!("spk-{}", Uuid::new_v4()), capture_id, dur / 2],
                    )?;
                    tx.execute(
                        "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                         VALUES (?1, ?2, 'spk-app', ?3, 0, '--spk-2', ?4)",
                        params![
                            format!("spk-{}", Uuid::new_v4()),
                            capture_id,
                            remote_label,
                            dur - (dur / 2)
                        ],
                    )?;
                }
            } else {
                tx.execute(
                    "UPDATE captures
                     SET source_label = ?1,
                         suggested_area = ?2,
                         suggested_sub_area = ?3,
                         suggested_rule = ?4
                     WHERE id = ?5",
                    params![
                        source_label,
                        suggested_dest.as_ref().map(|d| d.area.as_str()),
                        suggested_dest.as_ref().and_then(|d| d.sub_area.as_deref()),
                        suggested_dest.as_ref().map(|d| d.rule.as_str()),
                        capture_id,
                    ],
                )?;
            }

            let vocab_hints =
                crate::memory::active_workspace_vocab_terms_in_conn(&tx, &sess.workspace_id)
                    .unwrap_or_default();
            let job_payload = serde_json::json!({
                "captureId": capture_id,
                "captureKind": sess.capture_kind.as_str(),
                "selection": effective_selection,
                "micScratchWavPath": mic_scratch_wav_path,
                "appScratchWavPath": app_scratch_wav_path,
                "vocabularyHints": vocab_hints,
                "mediaPath": ingest_res.capture.media_path,
            });
            tx.execute(
                "INSERT INTO jobs (
                    id, workspace_id, capture_id, job_kind, status, priority,
                    payload_json, attempts, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, 'transcribe_capture', 'queued', 10, ?4, 0, ?5, ?5)",
                params![
                    queued_job_id,
                    sess.workspace_id,
                    capture_id,
                    job_payload.to_string(),
                    ts,
                ],
            )?;

            if let Some(ref prep_id) = sess.prepared_capture_id {
                if prep_id != &capture_id {
                    let prep_row: Option<(String, Option<String>, Option<String>, i64)> = tx
                        .query_row(
                            "SELECT COALESCE(meeting_notes_md, ''),
                                    pre_meeting_notes_snapshot,
                                    media_path,
                                    duration_ms
                             FROM captures
                             WHERE id = ?1",
                            params![prep_id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                        )
                        .optional()?;

                    if let Some((notes_md, snapshot_md, prep_media_path, prep_duration_ms)) =
                        prep_row
                    {
                        tx.execute(
                            "UPDATE captures
                             SET meeting_notes_md = ?1,
                                 pre_meeting_notes_snapshot = ?2
                             WHERE id = ?3",
                            params![notes_md, snapshot_md, capture_id],
                        )?;
                        rebuild_capture_fts(&tx, &capture_id)?;

                        let non_empty_blocks: i64 = tx.query_row(
                            "SELECT COUNT(*)
                             FROM transcript_blocks
                             WHERE capture_id = ?1 AND TRIM(text) != ''",
                            params![prep_id],
                            |r| r.get(0),
                        )?;
                        let has_media = prep_media_path
                            .as_deref()
                            .map(str::trim)
                            .is_some_and(|p| !p.is_empty())
                            || prep_duration_ms > 0;
                        if non_empty_blocks == 0 && !has_media {
                            tx.execute("DELETE FROM captures WHERE id = ?1", params![prep_id])?;
                            tx.execute(
                                "DELETE FROM archive_fts WHERE capture_id = ?1",
                                params![prep_id],
                            )?;
                        }
                    }
                }
            }

            tx.commit()?;
        }

        // Remove temporary un-ingested live session file now that `ingest_media` copied it into `media/`
        drop(_temp_media_cleanup);

        let capture = self.get_capture_detail(&capture_id, now)?;
        Ok(StoppedRecordingResult {
            capture,
            primary_media_path: PathBuf::from(
                ingest_res
                    .capture
                    .media_path
                    .unwrap_or_else(|| artifacts.primary_media_path.to_string_lossy().into_owned()),
            ),
            mic_scratch_wav_path,
            app_scratch_wav_path,
            queued_job_id,
        })
    }

    pub fn get_capture_workbench_prefs(&self) -> VhResult<CaptureWorkbenchPrefs> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .ok();
        let Some(json_str) = raw else {
            return Ok(CaptureWorkbenchPrefs::default());
        };
        let root: serde_json::Value =
            serde_json::from_str(&json_str).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(sub) = root.get("capturePrefs") {
            if let Ok(parsed) = serde_json::from_value::<CaptureWorkbenchPrefs>(sub.clone()) {
                return Ok(parsed);
            }
        }
        Ok(CaptureWorkbenchPrefs::default())
    }

    pub fn update_capture_workbench_prefs(
        &self,
        prefs: CaptureWorkbenchPrefs,
    ) -> VhResult<CaptureWorkbenchPrefs> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .ok();
        let mut root_map = raw
            .as_deref()
            .and_then(|s| {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(s).ok()
            })
            .unwrap_or_default();
        root_map.insert("capturePrefs".into(), serde_json::to_value(&prefs)?);
        let updated_json = serde_json::to_string(&serde_json::Value::Object(root_map))?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![updated_json],
        )?;
        Ok(prefs)
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::*;

    #[test]
    fn capture_workbench_prefs_deserializes_legacy_json_with_dictation_defaults() {
        let legacy = r#"{"autoMeetingMonitor":true,"copyDictationToClipboard":true}"#;
        let parsed: CaptureWorkbenchPrefs = serde_json::from_str(legacy).unwrap();
        assert!(parsed.auto_meeting_monitor);
        assert!(parsed.copy_dictation_to_clipboard);
        assert!(!parsed.auto_paste_dictation);
        assert_eq!(parsed.paste_shortcut_style, "ctrl_v");
        assert!(parsed.auto_wrap_meetings);
        assert!(parsed.minimize_to_tray_on_close);
        assert!(!parsed.launch_at_login);
        assert!(parsed.auto_tag_on_transcribe);
        assert!(parsed.companion_pill_enabled);

        let explicit_off: CaptureWorkbenchPrefs = serde_json::from_str(
            r#"{"autoWrapMeetings":false,"minimizeToTrayOnClose":false,"launchAtLogin":true,"autoTagOnTranscribe":false,"companionPillEnabled":false}"#,
        )
        .unwrap();
        assert!(!explicit_off.auto_wrap_meetings);
        assert!(!explicit_off.minimize_to_tray_on_close);
        assert!(explicit_off.launch_at_login);
        assert!(!explicit_off.auto_tag_on_transcribe);
        assert!(!explicit_off.companion_pill_enabled);

        let defaults = CaptureWorkbenchPrefs::default();
        assert!(!defaults.auto_paste_dictation);
        assert_eq!(defaults.paste_shortcut_style, "ctrl_v");
        assert!(defaults.auto_wrap_meetings);
        assert!(defaults.minimize_to_tray_on_close);
        assert!(!defaults.launch_at_login);
        assert!(defaults.auto_tag_on_transcribe);
        assert!(defaults.companion_pill_enabled);
    }

    #[test]
    fn companion_pill_enabled_persists_in_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
            .unwrap();
        let initial = svc.get_capture_workbench_prefs().unwrap();
        assert!(initial.companion_pill_enabled);

        let mut updated = initial;
        updated.companion_pill_enabled = false;
        let saved = svc.update_capture_workbench_prefs(updated).unwrap();
        assert!(!saved.companion_pill_enabled);

        let reloaded = svc.get_capture_workbench_prefs().unwrap();
        assert!(!reloaded.companion_pill_enabled);
    }

    struct StubLevelCaptureSource {
        levels: Mutex<(f32, f32)>,
    }

    impl StubLevelCaptureSource {
        fn new(mic: f32, app: f32) -> Self {
            Self {
                levels: Mutex::new((mic, app)),
            }
        }

        fn set_levels(&self, mic: f32, app: f32) {
            *self.levels.lock().unwrap() = (mic, app);
        }
    }

    #[async_trait]
    impl AudioCaptureSource for StubLevelCaptureSource {
        async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
            Ok(Vec::new())
        }

        async fn start_session(&self, _config: CaptureSessionConfig) -> VhResult<()> {
            Ok(())
        }

        async fn pause_session(&self, _session_id: &str) -> VhResult<()> {
            Ok(())
        }

        async fn resume_session(&self, _session_id: &str) -> VhResult<()> {
            Ok(())
        }

        async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
            Ok(CaptureSessionArtifacts {
                session_id: session_id.to_string(),
                primary_media_path: PathBuf::new(),
                app_track_path: None,
                duration_ms: 0,
                waveform_peaks_20hz: Vec::new(),
            })
        }

        fn read_live_levels(&self, _session_id: &str) -> (f32, f32) {
            *self.levels.lock().unwrap()
        }
    }

    fn make_active_session(capture_kind: CaptureKind) -> ActiveRecordingSession {
        ActiveRecordingSession {
            session_id: "rec-silence-test".into(),
            workspace_id: "ws-test".into(),
            title: Some("Silence Meter Test".into()),
            capture_kind,
            selected_streams: Vec::new(),
            target_area: Area::Meetings,
            target_sub_area: None,
            matched_rule: None,
            prepared_capture_id: None,
            paused: false,
            accumulated_ms: 0,
            last_resumed_at: Instant::now(),
            started_at_iso: "2026-01-01T00:00:00Z".into(),
            last_mic_signal_ms: AtomicU64::new(0),
            last_app_signal_ms: AtomicU64::new(0),
        }
    }

    #[test]
    fn status_snapshot_tracks_mic_and_app_silence_meters() {
        let source = StubLevelCaptureSource::new(0.0, 0.0);
        let mut meeting = make_active_session(CaptureKind::CaptureMeeting);

        meeting.accumulated_ms = 5_200;
        meeting.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&meeting, &source);
        assert_eq!(snap.mic_silent_secs, 5);
        assert_eq!(snap.app_silent_secs, 5);

        // Below-threshold level does not reset silence counters
        source.set_levels(0.011, 0.011);
        meeting.accumulated_ms = 6_200;
        meeting.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&meeting, &source);
        assert_eq!(snap.mic_silent_secs, 6);
        assert_eq!(snap.app_silent_secs, 6);

        // Mic signal at threshold resets mic_silent_secs while app remains silent
        source.set_levels(0.012, 0.0);
        meeting.accumulated_ms = 7_200;
        meeting.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&meeting, &source);
        assert_eq!(snap.mic_silent_secs, 0);
        assert_eq!(snap.app_silent_secs, 7);

        // Mic returns to silence while app signal arrives
        source.set_levels(0.0, 0.05);
        meeting.accumulated_ms = 10_500;
        meeting.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&meeting, &source);
        assert_eq!(snap.mic_silent_secs, 3);
        assert_eq!(snap.app_silent_secs, 0);

        // Paused session reports 0 silence on both tracks
        meeting.paused = true;
        meeting.accumulated_ms = 20_500;
        let snap = build_status_snapshot(&meeting, &source);
        assert_eq!(snap.state, RecordingLifecycleState::Paused);
        assert_eq!(snap.mic_silent_secs, 0);
        assert_eq!(snap.app_silent_secs, 0);

        // CaptureSingle tracks mic_silent_secs and keeps app_silent_secs == 0
        source.set_levels(0.0, 0.0);
        let mut single = make_active_session(CaptureKind::CaptureSingle);
        single.accumulated_ms = 8_200;
        single.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&single, &source);
        assert_eq!(snap.mic_silent_secs, 8);
        assert_eq!(snap.app_silent_secs, 0);

        source.set_levels(0.08, 0.0);
        single.accumulated_ms = 9_200;
        single.last_resumed_at = Instant::now();
        let snap = build_status_snapshot(&single, &source);
        assert_eq!(snap.mic_silent_secs, 0);
        assert_eq!(snap.app_silent_secs, 0);

        let idle = RecordingSessionStatus::default();
        assert_eq!(idle.mic_silent_secs, 0);
        assert_eq!(idle.app_silent_secs, 0);
    }

    struct InspectingCaptureSource {
        live_devices: Vec<AudioInputDevice>,
        recorded_mic_ids: Mutex<Vec<Option<String>>>,
        start_delay_ms: u64,
        corrupt_stop_dir: Option<PathBuf>,
    }

    #[async_trait]
    impl AudioCaptureSource for InspectingCaptureSource {
        async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
            Ok(Vec::new())
        }

        async fn list_input_devices(&self) -> VhResult<Vec<AudioInputDevice>> {
            Ok(self.live_devices.clone())
        }

        async fn start_session(&self, config: CaptureSessionConfig) -> VhResult<()> {
            if self.start_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.start_delay_ms)).await;
            }
            self.recorded_mic_ids
                .lock()
                .unwrap()
                .push(config.mic_device_id);
            Ok(())
        }

        async fn pause_session(&self, _session_id: &str) -> VhResult<()> {
            Ok(())
        }

        async fn resume_session(&self, _session_id: &str) -> VhResult<()> {
            Ok(())
        }

        async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
            let base = self
                .corrupt_stop_dir
                .clone()
                .unwrap_or_else(std::env::temp_dir);
            let path = base.join(format!("{session_id}.opus"));
            if self.corrupt_stop_dir.is_some() {
                fs::write(&path, b"not-a-valid-opus-file")?;
            }
            Ok(CaptureSessionArtifacts {
                session_id: session_id.to_string(),
                primary_media_path: path,
                app_track_path: None,
                duration_ms: 100,
                waveform_peaks_20hz: vec![10],
            })
        }
    }

    #[tokio::test]
    async fn unplugged_preferred_mic_falls_back_to_system_default() {
        let dir = tempfile::TempDir::new().unwrap();
        let now = Utc::now();
        let source = Arc::new(InspectingCaptureSource {
            live_devices: vec![
                AudioInputDevice {
                    id: "default".into(),
                    name: "System Default".into(),
                    description: "Default".into(),
                    is_default: true,
                },
                AudioInputDevice {
                    id: "alsa_input.connected-mic".into(),
                    name: "Connected Mic".into(),
                    description: "USB".into(),
                    is_default: false,
                },
            ],
            recorded_mic_ids: Mutex::new(Vec::new()),
            start_delay_ms: 0,
            corrupt_stop_dir: None,
        });
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
            .unwrap()
            .with_capture_source(source.clone());
        let ws = svc.create_workspace("Mic Fallback WS", now).unwrap();

        let mut prefs = svc.get_capture_workbench_prefs().unwrap();
        prefs.preferred_mic_device_id = Some("alsa_input.unplugged-headset".into());
        svc.update_capture_workbench_prefs(prefs).unwrap();

        svc.start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Unplugged Mic Test".into()),
                capture_kind: Some(CaptureKind::CaptureSingle),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: Some(Area::Journal),
                target_sub_area: None,
                lock_rule_destination: Some(false),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();

        let recorded = source.recorded_mic_ids.lock().unwrap().clone();
        assert_eq!(recorded, vec![None]);
    }

    #[tokio::test]
    async fn concurrent_start_recording_session_rejects_second_caller() {
        let dir = tempfile::TempDir::new().unwrap();
        let now = Utc::now();
        let source = Arc::new(InspectingCaptureSource {
            live_devices: vec![],
            recorded_mic_ids: Mutex::new(Vec::new()),
            start_delay_ms: 80,
            corrupt_stop_dir: None,
        });
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
            .unwrap()
            .with_capture_source(source.clone());
        let ws = svc.create_workspace("Race Guard WS", now).unwrap();

        let make_req = || StartRecordingRequest {
            workspace_id: ws.id.clone(),
            title: Some("Double Click".into()),
            capture_kind: Some(CaptureKind::CaptureSingle),
            selected_stream_node_ids: Some(vec![]),
            mic_device_id: None,
            target_area: Some(Area::Journal),
            target_sub_area: None,
            lock_rule_destination: Some(false),
            prepared_capture_id: None,
        };

        let (r1, r2) = tokio::join!(
            svc.start_recording_session(make_req(), now),
            svc.start_recording_session(make_req(), now),
        );
        let ok_count = usize::from(r1.is_ok()) + usize::from(r2.is_ok());
        assert_eq!(ok_count, 1, "Exactly one concurrent start must succeed");
        let err = r1.err().or_else(|| r2.err()).unwrap();
        assert!(
            err.to_string().contains("already starting")
                || err.to_string().contains("already active"),
            "Unexpected concurrent start error: {err}"
        );
        assert_eq!(source.recorded_mic_ids.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn stop_recording_transfers_prepared_notes_and_cleans_empty_placeholder() {
        let dir = tempfile::TempDir::new().unwrap();
        let now = Utc::now();
        let fixture = Arc::new(FixtureAudioCaptureSource::new());
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
            .unwrap()
            .with_capture_source(fixture);
        let ws = svc.create_workspace("Hybrid Notes WS", now).unwrap();

        let prepared = svc
            .prepare_capture_from_event(&ws.id, "Q3 Architecture Sync", Some("Work".into()), now)
            .unwrap();
        svc.update_capture_meeting_notes(&prepared.id, "- Pre-meeting agenda bullet")
            .unwrap();

        svc.start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Q3 Architecture Sync".into()),
                capture_kind: Some(CaptureKind::CaptureSingle),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: Some(Area::Meetings),
                target_sub_area: Some("Work".into()),
                lock_rule_destination: Some(false),
                prepared_capture_id: Some(prepared.id.clone()),
            },
            now,
        )
        .await
        .unwrap();

        // User keeps editing Hybrid Notes during the live recording
        svc.update_capture_meeting_notes(
            &prepared.id,
            "- Pre-meeting agenda bullet\n- Live decision: ship v1.7.1",
        )
        .unwrap();

        let stopped = svc.stop_recording_session(now).await.unwrap();
        assert_ne!(stopped.capture.id, prepared.id);
        assert_eq!(
            stopped.capture.pre_meeting_notes_snapshot.as_deref(),
            Some("- Pre-meeting agenda bullet")
        );
        assert_eq!(
            stopped.capture.meeting_notes_md,
            "- Pre-meeting agenda bullet\n- Live decision: ship v1.7.1"
        );
        // Empty calendar placeholder must be deleted cleanly
        assert!(svc.get_capture_detail(&prepared.id, now).is_err());

        // Transferred Hybrid Notes must be immediately searchable in workspace FTS
        let hits = svc.search_workspace(&ws.id, "v1.7.1", 10).unwrap();
        assert!(
            hits.iter().any(|h| h.capture_id == stopped.capture.id),
            "Transferred meeting_notes_md should be indexed in archive_fts"
        );
    }

    #[tokio::test]
    async fn stop_recording_removes_temp_media_on_ingest_failure() {
        let dir = tempfile::TempDir::new().unwrap();
        let now = Utc::now();
        let source = Arc::new(InspectingCaptureSource {
            live_devices: vec![],
            recorded_mic_ids: Mutex::new(Vec::new()),
            start_delay_ms: 0,
            corrupt_stop_dir: Some(dir.path().to_path_buf()),
        });
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
            .unwrap()
            .with_capture_source(source);
        let ws = svc.create_workspace("Temp Cleanup WS", now).unwrap();

        let started = svc
            .start_recording_session(
                StartRecordingRequest {
                    workspace_id: ws.id.clone(),
                    title: Some("Corrupt Stop".into()),
                    capture_kind: Some(CaptureKind::CaptureSingle),
                    selected_stream_node_ids: Some(vec![]),
                    mic_device_id: None,
                    target_area: Some(Area::Journal),
                    target_sub_area: None,
                    lock_rule_destination: Some(false),
                    prepared_capture_id: None,
                },
                now,
            )
            .await
            .unwrap();
        let expected_temp = dir.path().join(format!(
            "{}.opus",
            started.session_id.as_deref().unwrap()
        ));

        let err = svc.stop_recording_session(now).await;
        assert!(err.is_err(), "Corrupt opus file must fail ingest_media");
        assert!(
            !expected_temp.exists(),
            "Temporary live session file must be deleted on stop_recording_session error"
        );
    }

    #[test]
    fn downmix_and_resample_to_48k_mono_handles_stereo_nan_and_44k1() {
        let mut out = Vec::new();
        // 48 kHz stereo passthrough + NaN sanitization
        let stereo_48k = vec![0.5, -0.5, 0.8, 0.4, f32::NAN, 0.6];
        downmix_and_resample_to_48k_mono(&stereo_48k, 2, 48_000, &mut out);
        assert_eq!(out.len(), 3);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[1] - 0.6).abs() < 1e-6);
        assert!((out[2] - 0.3).abs() < 1e-6);

        // 44.1 kHz mono (441 frames = 10 ms) -> 48 kHz (480 frames = 10 ms)
        let mono_44k1: Vec<f32> = (0..441).map(|i| (i as f32) / 440.0).collect();
        downmix_and_resample_to_48k_mono(&mono_44k1, 1, 44_100, &mut out);
        assert_eq!(out.len(), 480);
        assert!((out[0] - 0.0).abs() < 1e-5);
        assert!((out[479] - 1.0).abs() < 1e-2);
    }
}
