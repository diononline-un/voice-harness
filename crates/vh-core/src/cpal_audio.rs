//! Shared `cpal 0.18` live capture implementation for macOS (CoreAudio Mic + Process Tap loopback)
//! and Windows (WASAPI Mic + Device Loopback).
//!
//! All `cpal::Stream` handles stay owned on a dedicated session worker thread so COM/CoreAudio
//! objects never cross thread boundaries unsafely. When no physical device is present (e.g.
//! headless CI runners), sessions remain valid and finalize a silent 20 ms `.opus` container.

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, DeviceId, Sample, SampleFormat, Stream, StreamConfig, I24, U24};

use crate::capture::{
    downmix_and_resample_to_48k_mono, spsc_ring_pair, FinalizedOpusArtifact, OpusTrackWriter,
    SpscAudioProducer, SpscLevelObserver, LIVE_CAPTURE_SAMPLE_RATE_HZ, OPUS_FRAME_SAMPLES_48K,
};
use crate::error::{VhError, VhResult};
use crate::models::CaptureKind;
use crate::pipewire_linux::drain_capture_rings;
use crate::traits::{
    AudioInputDevice, AudioOutputDevice, CaptureSessionArtifacts, CaptureSessionConfig,
};

fn is_virtual_output_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("voice harness output")
        || n.contains("blackhole")
        || n.contains("vb-audio")
        || n.contains("cable input")
        || n.contains("voicemeeter")
        || n.contains("virtual audio")
}

pub(crate) fn enumerate_input_devices(os_hint: &str) -> Vec<AudioInputDevice> {
    let mut out = vec![AudioInputDevice {
        id: "default".into(),
        name: "System Default".into(),
        description: format!("Follows {os_hint} default input device"),
        is_default: true,
    }];
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());
    let Ok(devices) = host.input_devices() else {
        return out;
    };
    for dev in devices {
        let Ok(id_obj) = dev.id() else {
            continue;
        };
        let id_str = id_obj.to_string();
        let (name, description) = match dev.description() {
            Ok(desc) => (
                desc.name().to_string(),
                desc.manufacturer().unwrap_or(os_hint).to_string(),
            ),
            Err(_) => (id_str.clone(), os_hint.to_string()),
        };
        let is_default = default_id.as_deref() == Some(id_str.as_str());
        out.push(AudioInputDevice {
            id: id_str,
            name,
            description,
            is_default,
        });
    }
    out
}

pub(crate) fn enumerate_output_devices(os_hint: &str) -> Vec<AudioOutputDevice> {
    let mut out = vec![AudioOutputDevice {
        id: "default".into(),
        name: "Follow System Default".into(),
        description: format!("Follows {os_hint} default output device"),
        is_default: true,
        is_virtual: false,
    }];
    let host = cpal::default_host();
    let default_id = host
        .default_output_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());
    let Ok(devices) = host.output_devices() else {
        return out;
    };
    for dev in devices {
        let Ok(id_obj) = dev.id() else {
            continue;
        };
        let id_str = id_obj.to_string();
        let (name, description) = match dev.description() {
            Ok(desc) => (
                desc.name().to_string(),
                desc.manufacturer().unwrap_or(os_hint).to_string(),
            ),
            Err(_) => (id_str.clone(), os_hint.to_string()),
        };
        if name.to_ascii_lowercase().contains("voice harness output") {
            continue;
        }
        let is_virtual = is_virtual_output_name(&name);
        let is_default = default_id.as_deref() == Some(id_str.as_str());
        out.push(AudioOutputDevice {
            id: id_str,
            name,
            description,
            is_default,
            is_virtual,
        });
    }
    out
}

fn push_converted_chunk<T: Sample + Copy>(
    data: &[T],
    channels: usize,
    src_rate_hz: u32,
    paused: &AtomicBool,
    scratch_f32: &mut Vec<f32>,
    scratch_mono: &mut Vec<f32>,
    prod: &mut SpscAudioProducer,
) where
    f32: cpal::FromSample<T>,
{
    if paused.load(Ordering::Acquire) || data.is_empty() {
        return;
    }
    scratch_f32.clear();
    scratch_f32.reserve(data.len());
    for &sample in data {
        scratch_f32.push(sample.to_sample::<f32>());
    }
    downmix_and_resample_to_48k_mono(scratch_f32, channels, src_rate_hz, scratch_mono);
    if !scratch_mono.is_empty() {
        let _ = prod.push_rt(None, scratch_mono);
    }
}

fn open_input_stream_any_format(
    device: &Device,
    config: StreamConfig,
    sample_format: SampleFormat,
    paused: Arc<AtomicBool>,
    mut prod: SpscAudioProducer,
    label: &'static str,
) -> Option<Stream> {
    let channels = usize::from(config.channels.max(1));
    let src_rate = config.sample_rate;
    let err_fn = move |err| {
        eprintln!("[voice-harness/cpal] {label} stream error: {err}");
    };
    let mut f32_buf = Vec::with_capacity(OPUS_FRAME_SAMPLES_48K * channels);
    let mut mono_buf = Vec::with_capacity(OPUS_FRAME_SAMPLES_48K * 2);

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _| {
                if !paused.load(Ordering::Acquire) && !data.is_empty() {
                    downmix_and_resample_to_48k_mono(data, channels, src_rate, &mut mono_buf);
                    if !mono_buf.is_empty() {
                        let _ = prod.push_rt(None, &mono_buf);
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::F64 => device.build_input_stream(
            config,
            move |data: &[f64], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |data: &[i16], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I24 => device.build_input_stream(
            config,
            move |data: &[I24], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            config,
            move |data: &[i32], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            config,
            move |data: &[u16], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::U24 => device.build_input_stream(
            config,
            move |data: &[U24], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::U8 => device.build_input_stream(
            config,
            move |data: &[u8], _| {
                push_converted_chunk(
                    data,
                    channels,
                    src_rate,
                    &paused,
                    &mut f32_buf,
                    &mut mono_buf,
                    &mut prod,
                );
            },
            err_fn,
            None,
        ),
        _ => return None,
    }
    .ok()?;

    if stream.play().is_err() {
        return None;
    }
    Some(stream)
}

pub(crate) struct CpalCaptureSession {
    paused: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    mic_obs: SpscLevelObserver,
    app_obs: Option<SpscLevelObserver>,
    channels: u8,
    out_path: std::path::PathBuf,
    worker: Mutex<Option<JoinHandle<VhResult<FinalizedOpusArtifact>>>>,
}

impl CpalCaptureSession {
    pub(crate) fn start(config: CaptureSessionConfig, serial: u32) -> VhResult<Self> {
        std::fs::create_dir_all(&config.output_dir)?;
        let out_path = config.output_dir.join(format!("{}.opus", config.session_id));
        let want_loopback = config.capture_kind == CaptureKind::CaptureMeeting;

        let paused = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (mic_prod, mut mic_cons, mic_obs) =
            spsc_ring_pair(LIVE_CAPTURE_SAMPLE_RATE_HZ as usize * 2);
        let (app_prod_opt, mut app_cons_opt, app_obs) = if want_loopback {
            let (ap, ac, ao) = spsc_ring_pair(LIVE_CAPTURE_SAMPLE_RATE_HZ as usize * 2);
            (Some(ap), Some(ac), Some(ao))
        } else {
            (None, None, None)
        };

        let preferred_mic_id = config.preferred_mic_device_id.clone();

        // Probe whether loopback is genuinely available before creating the Opus header channel count.
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<VhResult<u8>>();
        let out_path_thread = out_path.clone();
        let paused_thread = Arc::clone(&paused);
        let stop_thread = Arc::clone(&stop_flag);
        let worker_name = format!("vh-cpal-{}", &config.session_id.chars().take(8).collect::<String>());

        let handle = thread::Builder::new()
            .name(worker_name)
            .spawn(move || {
                // Keep host and streams strictly inside this worker thread (WASAPI/COM thread affinity).
                let host = cpal::default_host();
                let mic_device = preferred_mic_id
                    .as_deref()
                    .filter(|s| !s.trim().is_empty() && *s != "default")
                    .and_then(|raw| DeviceId::from_str(raw).ok())
                    .and_then(|id| host.device_by_id(&id))
                    .or_else(|| host.default_input_device());

                let mic_stream = mic_device.and_then(|dev| {
                    let supported = dev.default_input_config().ok()?;
                    let cfg = supported.config();
                    let fmt = supported.sample_format();
                    open_input_stream_any_format(
                        &dev,
                        cfg,
                        fmt,
                        Arc::clone(&paused_thread),
                        mic_prod,
                        "mic",
                    )
                });

                let app_stream = if let Some(app_prod) = app_prod_opt {
                    host.default_output_device().and_then(|out_dev| {
                        let supported = out_dev.default_output_config().ok()?;
                        let cfg = supported.config();
                        let fmt = supported.sample_format();
                        open_input_stream_any_format(
                            &out_dev,
                            cfg,
                            fmt,
                            Arc::clone(&paused_thread),
                            app_prod,
                            "loopback",
                        )
                    })
                } else {
                    None
                };

                let channels = if app_stream.is_some() { 2_u8 } else { 1_u8 };
                if app_stream.is_none() {
                    app_cons_opt = None;
                }

                let mut opus_writer = match OpusTrackWriter::create(&out_path_thread, channels, serial) {
                    Ok(w) => w,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return Err(VhError::Provider("Failed creating OpusTrackWriter".into()));
                    }
                };
                let _ = ready_tx.send(Ok(channels));

                let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];
                let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];

                while !stop_thread.load(Ordering::Acquire) {
                    if let Err(err) = drain_capture_rings(
                        &mut mic_cons,
                        &mut app_cons_opt,
                        &mut mic_buf,
                        &mut app_buf,
                        &mut opus_writer,
                        false,
                    ) {
                        eprintln!("[voice-harness/cpal] drain error: {err}");
                    }
                    thread::sleep(Duration::from_millis(15));
                }

                // Stop live callbacks before performing the final Opus flush.
                drop(mic_stream);
                drop(app_stream);

                drain_capture_rings(
                    &mut mic_cons,
                    &mut app_cons_opt,
                    &mut mic_buf,
                    &mut app_buf,
                    &mut opus_writer,
                    true,
                )?;
                opus_writer.finalize()
            })
            .map_err(|e| VhError::Concurrency(format!("Failed spawning cpal worker: {e}")))?;

        let actual_channels = ready_rx
            .recv()
            .map_err(|_| VhError::Provider("cpal capture worker exited during startup".into()))??;

        Ok(Self {
            paused,
            stop_flag,
            mic_obs,
            app_obs: if actual_channels == 2 { app_obs } else { None },
            channels: actual_channels,
            out_path,
            worker: Mutex::new(Some(handle)),
        })
    }

    pub(crate) fn pause(&self) {
        self.paused.store(true, Ordering::Release);
        self.mic_obs.set_level(0.0);
        if let Some(ref ao) = self.app_obs {
            ao.set_level(0.0);
        }
    }

    pub(crate) fn resume(&self) {
        self.paused.store(false, Ordering::Release);
    }

    pub(crate) fn read_levels(&self) -> (f32, f32) {
        if self.paused.load(Ordering::Acquire) {
            return (0.0, 0.0);
        }
        (
            self.mic_obs.latest_level(),
            self.app_obs.as_ref().map(|o| o.latest_level()).unwrap_or(0.0),
        )
    }

    pub(crate) fn stop(self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
        self.stop_flag.store(true, Ordering::Release);
        let handle = self
            .worker
            .lock()
            .map_err(|_| VhError::Concurrency("cpal worker mutex poisoned".into()))?
            .take();
        let artifact = match handle {
            Some(h) => h
                .join()
                .map_err(|_| VhError::Concurrency("cpal capture worker panicked".into()))??,
            None => FinalizedOpusArtifact {
                path: self.out_path.clone(),
                channels: self.channels,
                sample_rate_hz: LIVE_CAPTURE_SAMPLE_RATE_HZ,
                total_frames: 0,
                duration_ms: 20,
                waveform_peaks_20hz: vec![0],
            },
        };
        Ok(CaptureSessionArtifacts {
            session_id: session_id.to_string(),
            app_track_path: if self.channels == 2 {
                Some(artifact.path.clone())
            } else {
                None
            },
            primary_media_path: artifact.path,
            duration_ms: artifact.duration_ms,
            waveform_peaks_20hz: artifact.waveform_peaks_20hz,
        })
    }
}
