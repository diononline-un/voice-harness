//! Opt-in Virtual `Voice Harness Output` Audio Sink + Low-Latency Hardware Passthrough
//! (`docs/ROADMAP_V20_VISION.md` Pillar 2).
//!
//! Exposes a session-owned 48 kHz stereo PipeWire `Audio/Sink` named `Voice Harness Output`
//! (`node.name = "voice-harness-output"`) with:
//! - Intentionally low `priority.session` / `priority.driver` (`100`) so WirePlumber never
//!   auto-switches desktop audio away from hardware speakers/headphones.
//! - Zero feedback-loop guard: passthrough target can NEVER resolve to `voice-harness-output`
//!   or any `voice-harness.*` monitor/node.
//! - Automatic unplug failover to the next active real sink (or System Default) with a calm notice.
//! - Clean teardown on disable or app exit (`object.linger = "false"`).
//! - Headless CI safety: probes PipeWire socket on disk before calling `libpipewire`.

use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::capture::{spsc_ring_pair, SpscAudioConsumer, SpscAudioProducer, LIVE_CAPTURE_SAMPLE_RATE_HZ};
use crate::error::{VhError, VhResult};
use crate::pipewire_linux::resolve_pipewire_socket_path;
use crate::service::{normalize_optional_str, VhService};
use crate::traits::AudioOutputDevice;

pub const VIRTUAL_OUTPUT_NODE_NAME: &str = "voice-harness-output";
pub const VIRTUAL_OUTPUT_DESCRIPTION: &str = "Voice Harness Output";
pub const VIRTUAL_OUTPUT_PLAYBACK_NODE_NAME: &str = "voice-harness-output.passthrough";
pub const VIRTUAL_OUTPUT_MONITOR_NODE_NAME: &str = "voice-harness.virtual-sink-tap";
pub const VIRTUAL_OUTPUT_STREAM_TOKEN: &str = "virtual:voice-harness-output";
pub const VIRTUAL_OUTPUT_QUANTUM_SAMPLES: u32 = 256;
pub const EXTRA_JSON_VIRTUAL_OUTPUT_KEY: &str = "virtual_output_v1";
pub const VIRTUAL_OUTPUT_SIGNAL_THRESHOLD: f32 = 0.008;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VirtualOutputConfig {
    pub enabled: bool,
    pub passthrough_sink_id: Option<String>,
    #[serde(default = "default_true")]
    pub auto_tap_on_record: bool,
}

impl Default for VirtualOutputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            passthrough_sink_id: None,
            auto_tap_on_record: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualOutputStatus {
    pub enabled: bool,
    pub active: bool,
    pub device_name: String,
    pub node_name: String,
    pub passthrough_sink_id: Option<String>,
    pub effective_passthrough_id: String,
    pub effective_passthrough_label: String,
    pub auto_tap_on_record: bool,
    pub live_signal_level: f32,
    pub has_active_signal: bool,
    pub estimated_latency_ms: f32,
    pub failover_notice: Option<String>,
    pub platform_mode: String,
    pub platform_note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafePassthroughResolution {
    pub target_object: Option<String>,
    pub effective_id: String,
    pub effective_label: String,
    pub failed_over: bool,
    pub failover_notice: Option<String>,
}

/// Returns the estimated round-trip quantum latency in milliseconds (`256 / 48000 ≈ 5.33 ms`).
pub fn estimated_passthrough_latency_ms() -> f32 {
    (VIRTUAL_OUTPUT_QUANTUM_SAMPLES as f32 / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32) * 1_000.0
}

/// Hard invariant: returns `true` for any sink ID or node name that could feed
/// `Voice Harness Output` back into itself.
pub fn is_forbidden_passthrough_target(id: &str) -> bool {
    let lower = id.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower == VIRTUAL_OUTPUT_NODE_NAME
        || lower.starts_with(&format!("{VIRTUAL_OUTPUT_NODE_NAME}."))
        || lower.starts_with("voice-harness.")
        || lower.contains(VIRTUAL_OUTPUT_NODE_NAME)
        || lower.contains("voice-harness-app")
        || lower.contains("voice-harness-mic")
        || lower == VIRTUAL_OUTPUT_STREAM_TOKEN
}

/// Resolves a guaranteed feedback-free real hardware passthrough target from `available_sinks`.
///
/// - Explicitly rejects `voice-harness-output` or its own monitor nodes with `VhError::Validation`.
/// - When the requested sink is absent (e.g., unplugged USB headset / Bluetooth DAC), fails over
///   to the first available real sink (or `Follow System Default` if none are listed).
pub fn resolve_safe_passthrough_target(
    requested: Option<&str>,
    available_sinks: &[AudioOutputDevice],
) -> VhResult<SafePassthroughResolution> {
    let real_sinks: Vec<&AudioOutputDevice> = available_sinks
        .iter()
        .filter(|d| {
            d.id != "default" && !d.is_virtual && !is_forbidden_passthrough_target(&d.id)
        })
        .collect();

    if let Some(raw) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        if raw != "default" {
            if is_forbidden_passthrough_target(raw) {
                return Err(VhError::Validation(
                    "Passthrough output cannot target 'Voice Harness Output' (feedback loop prevented)"
                        .into(),
                ));
            }
            if let Some(matched) = real_sinks.iter().find(|d| d.id == raw) {
                return Ok(SafePassthroughResolution {
                    target_object: Some(matched.id.clone()),
                    effective_id: matched.id.clone(),
                    effective_label: matched.name.clone(),
                    failed_over: false,
                    failover_notice: None,
                });
            }
            // Selected hardware output was unplugged / disappeared: fail over safely.
            if let Some(fallback) = real_sinks.first() {
                return Ok(SafePassthroughResolution {
                    target_object: Some(fallback.id.clone()),
                    effective_id: fallback.id.clone(),
                    effective_label: fallback.name.clone(),
                    failed_over: true,
                    failover_notice: Some(format!(
                        "Previous output '{raw}' disconnected — routed passthrough to {}.",
                        fallback.name
                    )),
                });
            }
            return Ok(SafePassthroughResolution {
                target_object: None,
                effective_id: "default".to_string(),
                effective_label: "Follow System Default".to_string(),
                failed_over: true,
                failover_notice: Some(format!(
                    "Previous output '{raw}' disconnected — following System Default."
                )),
            });
        }
    }

    Ok(SafePassthroughResolution {
        target_object: None,
        effective_id: "default".to_string(),
        effective_label: "Follow System Default".to_string(),
        failed_over: false,
        failover_notice: None,
    })
}

/// PipeWire properties for the opt-in `Voice Harness Output` virtual `Audio/Sink`.
/// `priority.session` and `priority.driver` stay at `100` (well below hardware sinks at `1000+`)
/// so WirePlumber never auto-switches system audio onto this device.
pub fn build_virtual_output_sink_props() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("factory.name".into(), "support.null-audio-sink".into()),
        ("media.class".into(), "Audio/Sink".into()),
        ("node.name".into(), VIRTUAL_OUTPUT_NODE_NAME.into()),
        ("node.description".into(), VIRTUAL_OUTPUT_DESCRIPTION.into()),
        ("node.nick".into(), VIRTUAL_OUTPUT_DESCRIPTION.into()),
        ("node.virtual".into(), "true".into()),
        ("audio.channels".into(), "2".into()),
        ("audio.position".into(), "FL,FR".into()),
        ("audio.rate".into(), LIVE_CAPTURE_SAMPLE_RATE_HZ.to_string()),
        (
            "node.latency".into(),
            format!("{VIRTUAL_OUTPUT_QUANTUM_SAMPLES}/{LIVE_CAPTURE_SAMPLE_RATE_HZ}"),
        ),
        ("priority.session".into(), "100".into()),
        ("priority.driver".into(), "100".into()),
        ("object.linger".into(), "false".into()),
    ])
}

/// PipeWire properties for tapping the `.monitor` ports of `Voice Harness Output` into Track 1.
pub fn build_virtual_output_monitor_capture_props(target_ref: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("media.type".into(), "Audio".into()),
        ("media.category".into(), "Capture".into()),
        ("media.role".into(), "Production".into()),
        ("stream.capture.sink".into(), "true".into()),
        ("node.name".into(), VIRTUAL_OUTPUT_MONITOR_NODE_NAME.into()),
        (
            "node.latency".into(),
            format!("{VIRTUAL_OUTPUT_QUANTUM_SAMPLES}/{LIVE_CAPTURE_SAMPLE_RATE_HZ}"),
        ),
        ("node.want-driver".into(), "true".into()),
        ("node.dont-fallback".into(), "true".into()),
        ("target.object".into(), target_ref.trim().to_string()),
    ])
}

/// PipeWire properties for the low-latency passthrough playback stream targeting real hardware.
/// Omits `target.object` when following system default, and rejects any self-targeting ID.
pub fn build_virtual_output_passthrough_playback_props(
    real_sink_target: Option<&str>,
) -> VhResult<BTreeMap<String, String>> {
    let mut map = BTreeMap::from([
        ("media.type".into(), "Audio".into()),
        ("media.category".into(), "Playback".into()),
        ("media.role".into(), "Communication".into()),
        ("node.name".into(), VIRTUAL_OUTPUT_PLAYBACK_NODE_NAME.into()),
        (
            "node.description".into(),
            "Voice Harness Output Passthrough".into(),
        ),
        (
            "node.latency".into(),
            format!("{VIRTUAL_OUTPUT_QUANTUM_SAMPLES}/{LIVE_CAPTURE_SAMPLE_RATE_HZ}"),
        ),
        ("node.dont-reconnect".into(), "false".into()),
    ]);
    if let Some(target) = real_sink_target.map(str::trim).filter(|s| !s.is_empty()) {
        if target != "default" {
            if is_forbidden_passthrough_target(target) {
                return Err(VhError::Validation(
                    "Refusing to attach passthrough playback to Voice Harness Output".into(),
                ));
            }
            map.insert("target.object".into(), target.to_string());
        }
    }
    Ok(map)
}

/// Lock-free stereo passthrough buffer used by the live PipeWire monitor -> hardware playback tee
/// and deterministic zero-XRun unit verification.
pub struct StereoPassthroughRing {
    left_prod: SpscAudioProducer,
    left_cons: SpscAudioConsumer,
    right_prod: SpscAudioProducer,
    right_cons: SpscAudioConsumer,
    xrun_count: AtomicU32,
    latest_rms_bits: AtomicU32,
}

impl StereoPassthroughRing {
    pub fn new(capacity_frames: usize) -> Self {
        let cap = capacity_frames.max((VIRTUAL_OUTPUT_QUANTUM_SAMPLES as usize) * 8);
        let (left_prod, left_cons, _) = spsc_ring_pair(cap);
        let (right_prod, right_cons, _) = spsc_ring_pair(cap);
        Self {
            left_prod,
            left_cons,
            right_prod,
            right_cons,
            xrun_count: AtomicU32::new(0),
            latest_rms_bits: AtomicU32::new(0.0_f32.to_bits()),
        }
    }

    pub fn push_interleaved(&mut self, interleaved_fl_fr: &[f32]) -> usize {
        let frames = interleaved_fl_fr.len() / 2;
        if frames == 0 {
            return 0;
        }
        let mut l_scratch = [0.0_f32; 512];
        let mut r_scratch = [0.0_f32; 512];
        let mut energy = 0.0_f64;
        let mut pushed_total = 0_usize;
        let mut idx = 0_usize;
        while idx < frames {
            let chunk = (frames - idx).min(512);
            for i in 0..chunk {
                let l = interleaved_fl_fr[(idx + i) * 2];
                let r = interleaved_fl_fr[(idx + i) * 2 + 1];
                l_scratch[i] = if l.is_finite() { l } else { 0.0 };
                r_scratch[i] = if r.is_finite() { r } else { 0.0 };
                let mono = 0.5 * (f64::from(l_scratch[i]) + f64::from(r_scratch[i]));
                energy += mono * mono;
            }
            let pl = self.left_prod.push_rt(None, &l_scratch[..chunk]);
            let pr = self.right_prod.push_rt(None, &r_scratch[..chunk]);
            let min_p = pl.min(pr);
            pushed_total += min_p;
            if min_p < chunk {
                self.xrun_count.fetch_add(1, Ordering::Relaxed);
            }
            idx += chunk;
        }
        let rms = (energy / frames as f64).sqrt().clamp(0.0, 1.0) as f32;
        self.latest_rms_bits.store(rms.to_bits(), Ordering::Relaxed);
        pushed_total
    }

    pub fn pop_interleaved(&mut self, dst_fl_fr: &mut [f32]) -> usize {
        let frames = dst_fl_fr.len() / 2;
        if frames == 0 {
            return 0;
        }
        let avail = self.left_cons.available().min(self.right_cons.available());
        let to_read = frames.min(avail);
        if to_read < frames {
            dst_fl_fr[to_read * 2..].fill(0.0);
        }
        let mut l_scratch = [0.0_f32; 512];
        let mut r_scratch = [0.0_f32; 512];
        let mut done = 0_usize;
        while done < to_read {
            let chunk = (to_read - done).min(512);
            let lr = self.left_cons.pop_into(&mut l_scratch[..chunk]);
            let rr = self.right_cons.pop_into(&mut r_scratch[..chunk]);
            let got = lr.min(rr);
            for i in 0..got {
                dst_fl_fr[(done + i) * 2] = l_scratch[i];
                dst_fl_fr[(done + i) * 2 + 1] = r_scratch[i];
            }
            done += got;
            if got < chunk {
                break;
            }
        }
        done
    }

    pub fn xrun_count(&self) -> u32 {
        self.xrun_count.load(Ordering::Relaxed)
    }

    pub fn latest_rms(&self) -> f32 {
        f32::from_bits(self.latest_rms_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }
}

/// Computes `(platform_mode, platform_note)` for the running operating system.
pub fn platform_virtual_output_info() -> (&'static str, &'static str) {
    if cfg!(target_os = "macos") {
        (
            "coreaudio_process_tap",
            "macOS 14.2+ uses CoreAudio Process Tap directly with zero driver install. Optional HAL virtual device is supported for browser routing.",
        )
    } else if cfg!(target_os = "windows") {
        (
            "wasapi_process_loopback",
            "Windows uses WASAPI Process Loopback directly with zero driver install. Optional virtual audio cable passthrough is supported.",
        )
    } else {
        (
            "pipewire_virtual_sink",
            "Select 'Voice Harness Output' in Google Meet, Teams Web, Discord, or Zoom for clean Track 1 capture with low-latency passthrough to your real output.",
        )
    }
}

// ============================================================================
// Runtime Manager (Headless-Safe + Live Linux PipeWire Virtual Sink Loop)
// ============================================================================

#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
enum VirtualSinkCmd {
    Retarget(Option<String>),
    Shutdown,
}

struct RuntimeInner {
    active: bool,
    effective_passthrough_id: String,
    effective_passthrough_label: String,
    failover_notice: Option<String>,
    stop_flag: Arc<AtomicBool>,
    signal_rms_bits: Arc<AtomicU32>,
    #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
    cmd_tx: Option<pipewire::channel::Sender<VirtualSinkCmd>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Default for RuntimeInner {
    fn default() -> Self {
        Self {
            active: false,
            effective_passthrough_id: "default".to_string(),
            effective_passthrough_label: "Follow System Default".to_string(),
            failover_notice: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            signal_rms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
            cmd_tx: None,
            thread: None,
        }
    }
}

pub struct VirtualOutputRuntimeManager {
    inner: Mutex<RuntimeInner>,
}

impl Default for VirtualOutputRuntimeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualOutputRuntimeManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RuntimeInner::default()),
        }
    }

    pub fn is_active(&self) -> bool {
        self.inner.lock().map(|g| g.active).unwrap_or(false)
    }

    pub fn live_signal_level(&self) -> f32 {
        self.inner
            .lock()
            .map(|g| {
                f32::from_bits(g.signal_rms_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
            })
            .unwrap_or(0.0)
    }

    pub fn apply(
        &self,
        config: &VirtualOutputConfig,
        available_sinks: &[AudioOutputDevice],
    ) -> VhResult<VirtualOutputStatus> {
        let resolution =
            resolve_safe_passthrough_target(config.passthrough_sink_id.as_deref(), available_sinks)?;
        let (platform_mode, platform_note) = platform_virtual_output_info();

        if !config.enabled {
            self.shutdown();
            return Ok(VirtualOutputStatus {
                enabled: false,
                active: false,
                device_name: VIRTUAL_OUTPUT_DESCRIPTION.to_string(),
                node_name: VIRTUAL_OUTPUT_NODE_NAME.to_string(),
                passthrough_sink_id: config.passthrough_sink_id.clone(),
                effective_passthrough_id: resolution.effective_id,
                effective_passthrough_label: resolution.effective_label,
                auto_tap_on_record: config.auto_tap_on_record,
                live_signal_level: 0.0,
                has_active_signal: false,
                estimated_latency_ms: estimated_passthrough_latency_ms(),
                failover_notice: resolution.failover_notice,
                platform_mode: platform_mode.to_string(),
                platform_note: platform_note.to_string(),
            });
        }

        let has_pw_socket = resolve_pipewire_socket_path(None, None).is_some();

        let mut guard = self
            .inner
            .lock()
            .map_err(|_| VhError::Concurrency("VirtualOutput manager mutex poisoned".into()))?;
        guard.effective_passthrough_id = resolution.effective_id.clone();
        guard.effective_passthrough_label = resolution.effective_label.clone();
        guard.failover_notice = resolution.failover_notice.clone();

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        if has_pw_socket {
            if let Some(ref tx) = guard.cmd_tx {
                let _ = tx.send(VirtualSinkCmd::Retarget(resolution.target_object.clone()));
                guard.active = true;
            } else {
                match pw_virtual::spawn_virtual_output_thread(
                    resolution.target_object.clone(),
                    Arc::clone(&guard.stop_flag),
                    Arc::clone(&guard.signal_rms_bits),
                ) {
                    Ok((tx, jh)) => {
                        guard.stop_flag.store(false, Ordering::Release);
                        guard.cmd_tx = Some(tx);
                        guard.thread = Some(jh);
                        guard.active = true;
                    }
                    Err(err) => {
                        guard.active = false;
                        guard.failover_notice = Some(err.to_string());
                    }
                }
            }
        } else {
            guard.active = false;
        }

        #[cfg(not(all(target_os = "linux", feature = "pipewire-linux")))]
        {
            let _ = has_pw_socket;
            guard.active = false;
        }

        let rms = f32::from_bits(guard.signal_rms_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let active = guard.active;
        let failover_notice = guard.failover_notice.clone();
        Ok(VirtualOutputStatus {
            enabled: config.enabled,
            active,
            device_name: VIRTUAL_OUTPUT_DESCRIPTION.to_string(),
            node_name: VIRTUAL_OUTPUT_NODE_NAME.to_string(),
            passthrough_sink_id: config.passthrough_sink_id.clone(),
            effective_passthrough_id: resolution.effective_id,
            effective_passthrough_label: resolution.effective_label,
            auto_tap_on_record: config.auto_tap_on_record,
            live_signal_level: rms,
            has_active_signal: active && rms >= VIRTUAL_OUTPUT_SIGNAL_THRESHOLD,
            estimated_latency_ms: estimated_passthrough_latency_ms(),
            failover_notice,
            platform_mode: platform_mode.to_string(),
            platform_note: platform_note.to_string(),
        })
    }

    pub fn snapshot(&self, config: &VirtualOutputConfig) -> VirtualOutputStatus {
        let (platform_mode, platform_note) = platform_virtual_output_info();
        let guard = self.inner.lock();
        match guard {
            Ok(g) => {
                let rms = if g.active {
                    f32::from_bits(g.signal_rms_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                VirtualOutputStatus {
                    enabled: config.enabled,
                    active: g.active && config.enabled,
                    device_name: VIRTUAL_OUTPUT_DESCRIPTION.to_string(),
                    node_name: VIRTUAL_OUTPUT_NODE_NAME.to_string(),
                    passthrough_sink_id: config.passthrough_sink_id.clone(),
                    effective_passthrough_id: g.effective_passthrough_id.clone(),
                    effective_passthrough_label: g.effective_passthrough_label.clone(),
                    auto_tap_on_record: config.auto_tap_on_record,
                    live_signal_level: rms,
                    has_active_signal: g.active
                        && config.enabled
                        && rms >= VIRTUAL_OUTPUT_SIGNAL_THRESHOLD,
                    estimated_latency_ms: estimated_passthrough_latency_ms(),
                    failover_notice: g.failover_notice.clone(),
                    platform_mode: platform_mode.to_string(),
                    platform_note: platform_note.to_string(),
                }
            }
            Err(_) => VirtualOutputStatus {
                enabled: config.enabled,
                active: false,
                device_name: VIRTUAL_OUTPUT_DESCRIPTION.to_string(),
                node_name: VIRTUAL_OUTPUT_NODE_NAME.to_string(),
                passthrough_sink_id: config.passthrough_sink_id.clone(),
                effective_passthrough_id: "default".to_string(),
                effective_passthrough_label: "Follow System Default".to_string(),
                auto_tap_on_record: config.auto_tap_on_record,
                live_signal_level: 0.0,
                has_active_signal: false,
                estimated_latency_ms: estimated_passthrough_latency_ms(),
                failover_notice: None,
                platform_mode: platform_mode.to_string(),
                platform_note: platform_note.to_string(),
            },
        }
    }

    pub fn shutdown(&self) {
        let jh = if let Ok(mut g) = self.inner.lock() {
            g.active = false;
            g.stop_flag.store(true, Ordering::Release);
            g.signal_rms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
            if let Some(tx) = g.cmd_tx.take() {
                let _ = tx.send(VirtualSinkCmd::Shutdown);
            }
            g.thread.take()
        } else {
            None
        };
        if let Some(handle) = jh {
            let _ = handle.join();
        }
    }
}

impl Drop for VirtualOutputRuntimeManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

static GLOBAL_VIRTUAL_OUTPUT: OnceLock<VirtualOutputRuntimeManager> = OnceLock::new();

pub fn global_virtual_output_manager() -> &'static VirtualOutputRuntimeManager {
    GLOBAL_VIRTUAL_OUTPUT.get_or_init(VirtualOutputRuntimeManager::new)
}

/// Tears down the session-owned `Voice Harness Output` PipeWire virtual sink cleanly.
/// Call from Tauri `RunEvent::Exit`.
pub fn shutdown_virtual_output_sink() {
    if let Some(mgr) = GLOBAL_VIRTUAL_OUTPUT.get() {
        mgr.shutdown();
    }
}

#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
mod pw_virtual {
    use super::*;
    use pipewire as pw;
    use pw::spa;
    use spa::pod::Pod;
    use spa::utils::Direction;
    use std::cell::RefCell;
    use std::mem;
    use std::rc::Rc;

    fn props_box(map: &BTreeMap<String, String>) -> pw::properties::PropertiesBox {
        map.iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<pw::properties::PropertiesBox>()
    }

    fn build_f32_stereo_48k_pod() -> VhResult<Vec<u8>> {
        let mut info = spa::param::audio::AudioInfoRaw::new();
        info.set_format(spa::param::audio::AudioFormat::F32LE);
        info.set_rate(LIVE_CAPTURE_SAMPLE_RATE_HZ);
        info.set_channels(2);
        let obj = spa::pod::Object {
            type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
            id: spa::param::ParamType::EnumFormat.as_raw(),
            properties: info.into(),
        };
        let bytes = spa::pod::serialize::PodSerializer::serialize(
            std::io::Cursor::new(Vec::new()),
            &spa::pod::Value::Object(obj),
        )
        .map_err(|e| VhError::Provider(format!("SPA stereo format pod failed: {e}")))?
        .0
        .into_inner();
        Ok(bytes)
    }

    pub(super) fn spawn_virtual_output_thread(
        initial_target: Option<String>,
        stop_flag: Arc<AtomicBool>,
        signal_rms_bits: Arc<AtomicU32>,
    ) -> VhResult<(
        pw::channel::Sender<VirtualSinkCmd>,
        std::thread::JoinHandle<()>,
    )> {
        let (cmd_tx, cmd_rx) = pw::channel::channel::<VirtualSinkCmd>();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<VhResult<()>>(1);

        let jh = std::thread::Builder::new()
            .name("vh-virtual-sink".into())
            .spawn(move || {
                pw::init();
                let init = (|| -> VhResult<(
                    pw::main_loop::MainLoopRc,
                    pw::context::ContextRc,
                    pw::core::CoreRc,
                    Vec<u8>,
                )> {
                    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| {
                        VhError::Provider(format!("PipeWire MainLoop init failed: {e}"))
                    })?;
                    let context = pw::context::ContextRc::new(&mainloop, None).map_err(|e| {
                        VhError::Provider(format!("PipeWire Context init failed: {e}"))
                    })?;
                    let core = context.connect_rc(None).map_err(|e| {
                        VhError::Provider(format!("PipeWire Core connect failed: {e}"))
                    })?;
                    let pod_bytes = build_f32_stereo_48k_pod()?;
                    Ok((mainloop, context, core, pod_bytes))
                })();

                let (mainloop, _context, core, pod_bytes) = match init {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };

                let sink_props = props_box(&build_virtual_output_sink_props());
                let sink_proxy = match core.create_object::<pw::node::Node>("adapter", &sink_props) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(VhError::Provider(format!(
                            "Failed to create '{VIRTUAL_OUTPUT_DESCRIPTION}' PipeWire sink: {e}"
                        ))));
                        return;
                    }
                };

                // Shared lock-free stereo passthrough queue between monitor capture & hardware playback.
                let ring = Rc::new(RefCell::new(StereoPassthroughRing::new(48_000 / 2)));

                // Capture stream tapping Voice Harness Output `.monitor`
                let cap_props =
                    props_box(&build_virtual_output_monitor_capture_props(VIRTUAL_OUTPUT_NODE_NAME));
                let cap_stream = match pw::stream::StreamBox::new(
                    &core,
                    VIRTUAL_OUTPUT_MONITOR_NODE_NAME,
                    cap_props,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = core.destroy_object(sink_proxy);
                        let _ = ready_tx.send(Err(VhError::Provider(format!(
                            "Failed to create virtual sink monitor stream: {e}"
                        ))));
                        return;
                    }
                };

                let ring_cap = Rc::clone(&ring);
                let rms_cap = Arc::clone(&signal_rms_bits);
                let cap_listener = match cap_stream
                    .add_local_listener_with_user_data(())
                    .process(move |stream, _| {
                        let Some(mut buf) = stream.dequeue_buffer() else {
                            return;
                        };
                        let datas = buf.datas_mut();
                        if datas.is_empty() {
                            return;
                        }
                        let data = &mut datas[0];
                        let offset = data.chunk().offset() as usize;
                        let size = data.chunk().size() as usize;
                        let Some(raw) = data.data() else {
                            return;
                        };
                        let start = offset.min(raw.len());
                        let end = start.saturating_add(size).min(raw.len());
                        let valid = &raw[start..end];
                        let floats_count = valid.len() / mem::size_of::<f32>();
                        if floats_count < 2 {
                            return;
                        }
                        let mut scratch = [0.0_f32; 1024];
                        let mut idx = 0;
                        let mut out_len = 0;
                        for bytes in valid.chunks_exact(4).take(floats_count) {
                            scratch[out_len] =
                                f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                            out_len += 1;
                            if out_len == scratch.len() {
                                if let Ok(mut r) = ring_cap.try_borrow_mut() {
                                    r.push_interleaved(&scratch[..out_len]);
                                    rms_cap.store(r.latest_rms().to_bits(), Ordering::Relaxed);
                                }
                                out_len = 0;
                            }
                            idx += 1;
                        }
                        if out_len >= 2 && idx > 0 {
                            let even = out_len & !1;
                            if let Ok(mut r) = ring_cap.try_borrow_mut() {
                                r.push_interleaved(&scratch[..even]);
                                rms_cap.store(r.latest_rms().to_bits(), Ordering::Relaxed);
                            }
                        }
                    })
                    .register()
                {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = core.destroy_object(sink_proxy);
                        let _ = ready_tx.send(Err(VhError::Provider(format!(
                            "Failed to register virtual sink monitor listener: {e}"
                        ))));
                        return;
                    }
                };

                if let Some(pod) = Pod::from_bytes(&pod_bytes) {
                    let mut params = [pod];
                    let _ = cap_stream.connect(
                        Direction::Input,
                        None,
                        pw::stream::StreamFlags::AUTOCONNECT
                            | pw::stream::StreamFlags::MAP_BUFFERS
                            | pw::stream::StreamFlags::RT_PROCESS,
                        &mut params,
                    );
                }

                // Helper to create/rebind the low-latency hardware passthrough playback stream.
                let playback_holder: Rc<
                    RefCell<Option<(pw::stream::StreamBox<'static>, pw::stream::StreamListener<()>)>>,
                > = Rc::new(RefCell::new(None));

                fn build_passthrough_stream(
                    core: &pw::core::CoreRc,
                    ring: &Rc<RefCell<StereoPassthroughRing>>,
                    pod_bytes: &[u8],
                    target: Option<&str>,
                ) -> VhResult<(pw::stream::StreamBox<'static>, pw::stream::StreamListener<()>)> {
                    let safe_target = target.filter(|t| !is_forbidden_passthrough_target(t));
                    let pb_props =
                        props_box(&build_virtual_output_passthrough_playback_props(safe_target)?);
                    let pb_stream = pw::stream::StreamBox::new(
                        core,
                        VIRTUAL_OUTPUT_PLAYBACK_NODE_NAME,
                        pb_props,
                    )
                    .map_err(|e| {
                        VhError::Provider(format!("Failed to create passthrough stream: {e}"))
                    })?;
                    let ring_pb = Rc::clone(ring);
                    let listener = pb_stream
                        .add_local_listener_with_user_data(())
                        .process(move |stream, _| {
                            let Some(mut buf) = stream.dequeue_buffer() else {
                                return;
                            };
                            let datas = buf.datas_mut();
                            if datas.is_empty() {
                                return;
                            }
                            let data = &mut datas[0];
                            let stride = mem::size_of::<f32>() * 2;
                            if let Some(raw) = data.data() {
                                let max_frames = raw.len() / stride;
                                let want_frames =
                                    max_frames.min(VIRTUAL_OUTPUT_QUANTUM_SAMPLES as usize * 2);
                                let mut scratch = [0.0_f32; 1024];
                                let mut written_frames = 0_usize;
                                while written_frames < want_frames {
                                    let chunk_frames = (want_frames - written_frames).min(512);
                                    let sample_len = chunk_frames * 2;
                                    if let Ok(mut r) = ring_pb.try_borrow_mut() {
                                        r.pop_interleaved(&mut scratch[..sample_len]);
                                    } else {
                                        scratch[..sample_len].fill(0.0);
                                    }
                                    for i in 0..sample_len {
                                        let b = scratch[i].to_le_bytes();
                                        let off = (written_frames * 2 + i) * 4;
                                        raw[off..off + 4].copy_from_slice(&b);
                                    }
                                    written_frames += chunk_frames;
                                }
                                let chunk = data.chunk_mut();
                                *chunk.offset_mut() = 0;
                                *chunk.stride_mut() = stride as i32;
                                *chunk.size_mut() = (written_frames * stride) as u32;
                            }
                        })
                        .register()
                        .map_err(|e| {
                            VhError::Provider(format!("Failed to register passthrough listener: {e}"))
                        })?;

                    if let Some(pod) = Pod::from_bytes(pod_bytes) {
                        let mut params = [pod];
                        let _ = pb_stream.connect(
                            Direction::Output,
                            None,
                            pw::stream::StreamFlags::AUTOCONNECT
                                | pw::stream::StreamFlags::MAP_BUFFERS
                                | pw::stream::StreamFlags::RT_PROCESS,
                            &mut params,
                        );
                    }
                    // Safety: playback_holder is dropped strictly before `core` exits.
                    Ok(unsafe { mem::transmute((pb_stream, listener)) })
                }

                if let Ok(pb) =
                    build_passthrough_stream(&core, &ring, &pod_bytes, initial_target.as_deref())
                {
                    *playback_holder.borrow_mut() = Some(pb);
                }

                let loop_quit = mainloop.clone();
                let pb_for_cmd = Rc::clone(&playback_holder);
                let core_for_cmd = core.clone();
                let ring_for_cmd = Rc::clone(&ring);
                let pod_for_cmd = pod_bytes.clone();
                let stop_cmd = Arc::clone(&stop_flag);
                let _attached = cmd_rx.attach(mainloop.loop_(), move |cmd| match cmd {
                    VirtualSinkCmd::Retarget(new_target) => {
                        *pb_for_cmd.borrow_mut() = None;
                        let safe = new_target
                            .as_deref()
                            .filter(|t| !is_forbidden_passthrough_target(t));
                        if let Ok(pb) =
                            build_passthrough_stream(&core_for_cmd, &ring_for_cmd, &pod_for_cmd, safe)
                        {
                            *pb_for_cmd.borrow_mut() = Some(pb);
                        }
                    }
                    VirtualSinkCmd::Shutdown => {
                        stop_cmd.store(true, Ordering::Release);
                        loop_quit.quit();
                    }
                });

                let _ = ready_tx.send(Ok(()));
                mainloop.run();

                drop(_attached);
                *playback_holder.borrow_mut() = None;
                drop(cap_listener);
                drop(cap_stream);
                let _ = core.destroy_object(sink_proxy);
                signal_rms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
            })
            .map_err(|e| VhError::Provider(format!("Failed to spawn virtual sink thread: {e}")))?;

        match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok((cmd_tx, jh)),
            Ok(Err(e)) => {
                let _ = jh.join();
                Err(e)
            }
            Err(_) => {
                let _ = cmd_tx.send(VirtualSinkCmd::Shutdown);
                let _ = jh.join();
                Err(VhError::Provider(
                    "Timed out initializing PipeWire virtual output sink".into(),
                ))
            }
        }
    }
}

impl VhService {
    pub async fn list_audio_output_devices(&self) -> VhResult<Vec<AudioOutputDevice>> {
        let mut devices = self.capture_source().list_output_devices().await?;
        devices.retain(|d| d.id == "default" || (!d.is_virtual && !is_forbidden_passthrough_target(&d.id)));
        if !devices.iter().any(|d| d.id == "default") {
            devices.insert(
                0,
                AudioOutputDevice {
                    id: "default".to_string(),
                    name: "Follow System Default".to_string(),
                    description: "Routes passthrough to active desktop speakers or headphones"
                        .to_string(),
                    is_default: true,
                    is_virtual: false,
                },
            );
        }
        Ok(devices)
    }

    pub fn get_virtual_output_config(&self) -> VhResult<VirtualOutputConfig> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .ok();
        let Some(json_str) = raw else {
            return Ok(VirtualOutputConfig::default());
        };
        let root: serde_json::Value =
            serde_json::from_str(&json_str).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(sub) = root.get(EXTRA_JSON_VIRTUAL_OUTPUT_KEY) {
            if let Ok(parsed) = serde_json::from_value::<VirtualOutputConfig>(sub.clone()) {
                return Ok(parsed);
            }
        }
        Ok(VirtualOutputConfig::default())
    }

    pub fn get_virtual_output_status(&self) -> VhResult<VirtualOutputStatus> {
        let cfg = self.get_virtual_output_config()?;
        Ok(global_virtual_output_manager().snapshot(&cfg))
    }

    pub async fn update_virtual_output_config(
        &self,
        mut config: VirtualOutputConfig,
    ) -> VhResult<VirtualOutputStatus> {
        config.passthrough_sink_id = normalize_optional_str(config.passthrough_sink_id);
        let available = self.list_audio_output_devices().await?;
        let status = global_virtual_output_manager().apply(&config, &available)?;

        {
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
            root_map.insert(
                EXTRA_JSON_VIRTUAL_OUTPUT_KEY.into(),
                serde_json::to_value(&config)?,
            );
            let updated_json = serde_json::to_string(&serde_json::Value::Object(root_map))?;
            conn.execute(
                "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
                params![updated_json],
            )?;
        }

        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_real_sinks() -> Vec<AudioOutputDevice> {
        vec![
            AudioOutputDevice {
                id: "default".into(),
                name: "Follow System Default".into(),
                description: "Default output".into(),
                is_default: true,
                is_virtual: false,
            },
            AudioOutputDevice {
                id: "alsa_output.usb-headset".into(),
                name: "USB-C Studio Headphones".into(),
                description: "USB Audio".into(),
                is_default: false,
                is_virtual: false,
            },
            AudioOutputDevice {
                id: "alsa_output.pci-monitors".into(),
                name: "Desktop Monitors".into(),
                description: "Line Out".into(),
                is_default: false,
                is_virtual: false,
            },
            AudioOutputDevice {
                id: VIRTUAL_OUTPUT_NODE_NAME.into(),
                name: VIRTUAL_OUTPUT_DESCRIPTION.into(),
                description: "Virtual".into(),
                is_default: false,
                is_virtual: true,
            },
        ]
    }

    #[test]
    fn rejects_feedback_loop_and_fails_over_on_unplugged_sink() {
        let sinks = sample_real_sinks();
        assert!(is_forbidden_passthrough_target("voice-harness-output"));
        assert!(is_forbidden_passthrough_target("voice-harness-output.monitor"));
        assert!(is_forbidden_passthrough_target("voice-harness.virtual-sink-tap"));
        assert!(!is_forbidden_passthrough_target("alsa_output.usb-headset"));

        assert!(resolve_safe_passthrough_target(Some("voice-harness-output"), &sinks).is_err());
        assert!(build_virtual_output_passthrough_playback_props(Some("voice-harness-output")).is_err());

        let exact = resolve_safe_passthrough_target(Some("alsa_output.usb-headset"), &sinks).unwrap();
        assert_eq!(exact.effective_id, "alsa_output.usb-headset");
        assert!(!exact.failed_over);

        let failover = resolve_safe_passthrough_target(Some("bluez_output.unplugged"), &sinks).unwrap();
        assert!(failover.failed_over);
        assert_eq!(failover.effective_id, "alsa_output.usb-headset");
        assert!(failover.failover_notice.unwrap().contains("disconnected"));
    }

    #[test]
    fn virtual_sink_props_prevent_wireplumber_hijack_and_stay_under_latency_budget() {
        let props = build_virtual_output_sink_props();
        assert_eq!(props.get("media.class").map(String::as_str), Some("Audio/Sink"));
        assert_eq!(
            props.get("node.name").map(String::as_str),
            Some(VIRTUAL_OUTPUT_NODE_NAME)
        );
        assert_eq!(props.get("object.linger").map(String::as_str), Some("false"));
        let prio: u32 = props.get("priority.session").unwrap().parse().unwrap();
        assert!(prio <= 100, "Virtual sink priority must stay low so desktop audio is never hijacked");
        assert!(estimated_passthrough_latency_ms() < 15.0);
    }

    #[test]
    fn stereo_passthrough_ring_transfers_cleanly_with_zero_xruns() {
        let mut ring = StereoPassthroughRing::new(4096);
        let mut src = Vec::with_capacity(512);
        let mut dst = vec![0.0_f32; 512];
        for i in 0..256 {
            let v = ((i as f32) * 0.05).sin() * 0.4;
            src.push(v);
            src.push(-v);
        }
        assert_eq!(ring.push_interleaved(&src), 256);
        assert_eq!(ring.pop_interleaved(&mut dst), 256);
        assert_eq!(ring.xrun_count(), 0);
        assert!(ring.latest_rms() < 0.01, "Balanced L/R inverse sums to ~0 mono RMS");
        assert!((dst[10] - src[10]).abs() < 1e-6);
        assert!((dst[11] - src[11]).abs() < 1e-6);
    }
}
