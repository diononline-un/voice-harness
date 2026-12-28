//! Linux PipeWire native per-application dual-track audio capture adapter (`ADR-0001`, Spec #8,
//! Issue #13, and `docs/research/pipewire-and-tauri-media.md` §1).
//!
//! Key guarantees:
//! 1. **Headless VM / CI safety**: Probes `$PIPEWIRE_REMOTE` / `$XDG_RUNTIME_DIR/pipewire-0` on disk
//!    before touching `libpipewire`; returns `Ok(vec![])` in `< 1 ms` when no daemon is running.
//! 2. **Merged `Node` + `Client` identity precedence**:
//!    `client["pipewire.access.portal.app_id"]` / `client["pipewire.sec.app-id"]`
//!    -> `node/client["application.id"]`
//!    -> normalized lowercase basename of `node/client["application.process.binary"]`
//!    (solving the Chromium/Electron Discord `"WEBRTC VoiceEngine"` trap while never using volatile
//!    PID or browser tab `media.name` as a **Source Rule** key).
//! 3. **Non-intrusive private virtual mixer + passive link topology**:
//!    Session-scoped `adapter` (`factory.name = "support.null-audio-sink"`,
//!    `media.class = "Stream/Input/Audio"`, `object.linger = "false"`) + `link-factory` tees
//!    (`link.passive = "true"`, `object.linger = "false"`), never altering the desktop's default
//!    audio sink and tearing down all links + virtual mixer cleanly on `stop_session`.

use async_trait::async_trait;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
use std::time::Duration;

#[cfg(any(test, all(target_os = "linux", feature = "pipewire-linux")))]
use crate::capture::{spsc_ring_pair, OPUS_FRAME_SAMPLES_48K};
#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
use crate::capture::{LIVE_CAPTURE_SAMPLE_RATE_HZ, SpscAudioProducer};
use crate::capture::{
    FinalizedOpusArtifact, OpusTrackWriter, SpscAudioConsumer, SpscLevelObserver,
};
use crate::error::{VhError, VhResult};
#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
use crate::models::CaptureKind;
use crate::source_rules::{normalize_binary_basename, prioritize_detected_streams};
use crate::traits::{
    AudioCaptureSource, AudioInputDevice, AudioOutputDevice, CaptureSessionArtifacts,
    CaptureSessionConfig, DetectedAudioStream,
};
#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
use crate::pipewire_virtual_sink::{
    build_virtual_output_monitor_capture_props, VIRTUAL_OUTPUT_NODE_NAME,
    VIRTUAL_OUTPUT_STREAM_TOKEN,
};
use crate::pipewire_virtual_sink::is_forbidden_passthrough_target;

// ============================================================================
// 1. Merged `Node` + `Client` Identity Resolution & Stream Prioritization
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPipewireIdentity {
    pub canonical_key: String,
    pub portal_app_id: Option<String>,
    pub application_id: Option<String>,
    pub binary_name: Option<String>,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPipewireNodeSnapshot {
    pub node_id: u32,
    pub client_id: Option<u32>,
    pub media_class: String,
    pub is_active: bool,
    pub props: BTreeMap<String, String>,
}

fn non_empty_prop<'a>(props: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    props
        .get(key)
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn is_generic_webrtc_or_engine_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower == "webrtc voiceengine"
        || lower == "chromium"
        || lower == "chromium input"
        || lower == "pipewire"
        || lower.starts_with("voice-harness")
}

fn humanize_identifier_label(id_or_binary: &str) -> String {
    let trimmed = id_or_binary.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("discord") {
        return "Discord".into();
    }
    if lower.contains("brave") {
        return "Brave".into();
    }
    if lower.contains("google.chrome") || lower == "chrome" || lower == "google-chrome" {
        return "Google Chrome".into();
    }
    if lower.contains("slack") {
        return "Slack".into();
    }
    if lower.contains("firefox") {
        return "Firefox".into();
    }
    if lower.contains("zoom") {
        return "Zoom".into();
    }
    if lower.contains("obsproject") || lower == "obs" {
        return "OBS Studio".into();
    }
    if lower.contains("spotify") {
        return "Spotify".into();
    }

    // Extract clean tail segment from reverse-DNS ID (e.g., `org.telegram.desktop` -> `Telegram`)
    let segment = trimmed
        .rsplit('.')
        .find(|seg| {
            !seg.is_empty()
                && !matches!(
                    seg.to_ascii_lowercase().as_str(),
                    "desktop" | "browser" | "client" | "app"
                )
        })
        .unwrap_or(trimmed);

    let mut chars = segment.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Application".into(),
    }
}

/// Resolves stable application identity across merged PipeWire `Node` + owning `Client` property
/// dictionaries using strict precedence:
/// 1. `client["pipewire.access.portal.app_id"]` or `client["pipewire.sec.app-id"]`
/// 2. `node["application.id"]` or `client["application.id"]`
/// 3. Normalized lowercase basename of `node["application.process.binary"]` or `client["application.process.binary"]`
/// 4. Clean display name preferring `client["application.name"]` when `node["application.name"] == "WEBRTC VoiceEngine"`
///
/// Never uses volatile `application.process.id` (PID) or tab `media.name` as a **Source Rule** key.
pub fn resolve_pipewire_app_identity(
    node_props: &BTreeMap<String, String>,
    client_props: &BTreeMap<String, String>,
) -> Option<ResolvedPipewireIdentity> {
    if let Some(node_name) = non_empty_prop(node_props, "node.name") {
        if node_name.starts_with("voice-harness.") || is_forbidden_passthrough_target(node_name) {
            return None;
        }
    }

    let portal_app_id = non_empty_prop(client_props, "pipewire.access.portal.app_id")
        .or_else(|| non_empty_prop(client_props, "pipewire.sec.app-id"))
        .or_else(|| non_empty_prop(node_props, "pipewire.access.portal.app_id"))
        .map(str::to_string);

    let application_id = non_empty_prop(node_props, "application.id")
        .or_else(|| non_empty_prop(client_props, "application.id"))
        .map(str::to_string);

    let binary_name = non_empty_prop(node_props, "application.process.binary")
        .or_else(|| non_empty_prop(client_props, "application.process.binary"))
        .and_then(normalize_binary_basename);

    let client_app_name = non_empty_prop(client_props, "application.name")
        .filter(|n| !is_generic_webrtc_or_engine_name(n));
    let node_app_name = non_empty_prop(node_props, "application.name")
        .filter(|n| !is_generic_webrtc_or_engine_name(n));

    let canonical_key = if let Some(ref portal) = portal_app_id {
        portal.clone()
    } else if let Some(ref app_id) = application_id {
        app_id.clone()
    } else if let Some(ref bin) = binary_name {
        bin.clone()
    } else if let Some(name) = client_app_name.or(node_app_name) {
        name.to_ascii_lowercase()
    } else {
        return None;
    };

    let display_name = if let Some(c_name) = client_app_name {
        c_name.to_string()
    } else if let Some(n_name) = node_app_name {
        n_name.to_string()
    } else if let Some(ref portal) = portal_app_id {
        humanize_identifier_label(portal)
    } else if let Some(ref app_id) = application_id {
        humanize_identifier_label(app_id)
    } else if let Some(ref bin) = binary_name {
        humanize_identifier_label(bin)
    } else {
        humanize_identifier_label(&canonical_key)
    };

    Some(ResolvedPipewireIdentity {
        canonical_key,
        portal_app_id,
        application_id,
        binary_name,
        display_name,
    })
}

/// Aggregates raw PipeWire `Stream/Output/Audio` and `Stream/Input/Audio` nodes with their owning
/// `Client` metadata, merging output + mic activity per canonical application identity and ranking
/// active duplex calls (`output + mic`) above output-only playback streams.
pub fn aggregate_pipewire_streams(
    nodes: &[RawPipewireNodeSnapshot],
    clients: &HashMap<u32, BTreeMap<String, String>>,
) -> Vec<DetectedAudioStream> {
    let empty_props = BTreeMap::new();
    let mut grouped: BTreeMap<String, DetectedAudioStream> = BTreeMap::new();

    for node in nodes {
        let is_output = node.media_class == "Stream/Output/Audio";
        let is_input = node.media_class == "Stream/Input/Audio";
        if !is_output && !is_input {
            continue;
        }

        let client_props = node
            .client_id
            .and_then(|cid| clients.get(&cid))
            .unwrap_or(&empty_props);

        let Some(identity) = resolve_pipewire_app_identity(&node.props, client_props) else {
            continue;
        };

        let key_lower = identity.canonical_key.to_ascii_lowercase();
        let entry = grouped
            .entry(key_lower)
            .or_insert_with(|| DetectedAudioStream {
                node_id: node.node_id.to_string(),
                portal_app_id: identity.portal_app_id.clone(),
                application_id: identity.application_id.clone(),
                binary_name: identity.binary_name.clone(),
                display_name: identity.display_name.clone(),
                has_active_output: false,
                has_active_mic: false,
            });

        // Prefer an output node ID as the primary tee target over an input-only node ID
        if is_output && !entry.has_active_output {
            entry.node_id = node.node_id.to_string();
        }
        if entry.portal_app_id.is_none() && identity.portal_app_id.is_some() {
            entry.portal_app_id = identity.portal_app_id;
        }
        if entry.application_id.is_none() && identity.application_id.is_some() {
            entry.application_id = identity.application_id;
        }
        if entry.binary_name.is_none() && identity.binary_name.is_some() {
            entry.binary_name = identity.binary_name;
        }
        if is_output && node.is_active {
            entry.has_active_output = true;
        }
        if is_input && node.is_active {
            entry.has_active_mic = true;
        }
    }

    prioritize_detected_streams(grouped.into_values().collect())
}

// ============================================================================
// 2. Non-Intrusive Virtual Mixer & Passive Tee Link Property Builders
// ============================================================================

/// Builds a session-scoped PipeWire `node.name` for the private virtual mixer so concurrent or
/// rapid restart sessions never collide on a hardcoded node name.
pub fn private_virtual_mixer_node_name(session_id: &str) -> String {
    let short_id: String = session_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(16)
        .collect();
    if short_id.is_empty() {
        "voice-harness.app-capture".to_string()
    } else {
        format!("voice-harness.app-capture-{short_id}")
    }
}

/// Builds exact PipeWire properties for the session-scoped private virtual mixer (`adapter` /
/// `support.null-audio-sink`).
///
/// Using `media.class = "Stream/Input/Audio"` hides the mixer from desktop speaker pickers and
/// prevents WirePlumber from ever switching the user's default audio output sink.
pub fn build_private_virtual_mixer_props(session_id: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("factory.name".into(), "support.null-audio-sink".into()),
        ("media.class".into(), "Stream/Input/Audio".into()),
        ("node.name".into(), private_virtual_mixer_node_name(session_id)),
        (
            "node.description".into(),
            format!("Voice Harness App Capture ({session_id})"),
        ),
        ("node.virtual".into(), "true".into()),
        ("audio.channels".into(), "2".into()),
        ("audio.position".into(), "FL,FR".into()),
        ("object.linger".into(), "false".into()),
    ])
}

/// Builds exact PipeWire properties for the `App` `pw::stream::Stream` connected to the private
/// virtual mixer (`stream.capture.sink = "false"`, `node.want-driver = "true"`, `media.role = "Production"`).
pub fn build_app_capture_stream_props(virtual_mixer_target: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("media.type".into(), "Audio".into()),
        ("media.category".into(), "Capture".into()),
        ("media.role".into(), "Production".into()),
        ("stream.capture.sink".into(), "false".into()),
        ("node.want-driver".into(), "true".into()),
        ("node.dont-fallback".into(), "true".into()),
        ("node.name".into(), "voice-harness.app-stream".into()),
        ("target.object".into(), virtual_mixer_target.to_string()),
    ])
}

/// Builds exact PipeWire properties for the `Mic` `pw::stream::Stream` targeting the selected or
/// default `Audio/Source`.
pub fn build_mic_capture_stream_props(mic_target: Option<&str>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::from([
        ("media.type".into(), "Audio".into()),
        ("media.category".into(), "Capture".into()),
        ("media.role".into(), "Production".into()),
        ("stream.capture.sink".into(), "false".into()),
        ("node.want-driver".into(), "true".into()),
        ("node.name".into(), "voice-harness.mic-stream".into()),
    ]);
    if let Some(target) = mic_target.map(str::trim).filter(|s| !s.is_empty()) {
        map.insert("target.object".into(), target.to_string());
    }
    map
}

/// Builds exact PipeWire `link-factory` properties passively teeing an application
/// `Stream/Output/Audio` port into our private virtual mixer (`link.passive = "true"`,
/// `object.linger = "false"`).
pub fn build_passive_tee_link_props(
    output_node_id: u32,
    output_port_id: u32,
    input_node_id: u32,
    input_port_id: u32,
) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("link.output.node".into(), output_node_id.to_string()),
        ("link.output.port".into(), output_port_id.to_string()),
        ("link.input.node".into(), input_node_id.to_string()),
        ("link.input.port".into(), input_port_id.to_string()),
        ("link.passive".into(), "true".into()),
        ("object.linger".into(), "false".into()),
    ])
}

// ============================================================================
// 3. Headless Socket Probe (<1 ms Safe Exit When No PipeWire Daemon Exists)
// ============================================================================

fn is_existing_socket_path(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        meta.file_type().is_socket()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

pub fn resolve_pipewire_socket_path(
    pipewire_remote_override: Option<&str>,
    runtime_dir_override: Option<&str>,
) -> Option<PathBuf> {
    let remote_env = std::env::var("PIPEWIRE_REMOTE").ok();
    let remote_name = pipewire_remote_override
        .or(remote_env.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("pipewire-0");

    let remote_as_path = Path::new(remote_name);
    if remote_as_path.is_absolute() {
        return is_existing_socket_path(remote_as_path).then(|| remote_as_path.to_path_buf());
    }

    if let Some(explicit_dir) = runtime_dir_override {
        let trimmed = explicit_dir.trim();
        if trimmed.is_empty() {
            return None;
        }
        let candidate = Path::new(trimmed).join(remote_name);
        return is_existing_socket_path(&candidate).then_some(candidate);
    }

    for env_key in ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"] {
        if let Ok(dir) = std::env::var(env_key) {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                let candidate = Path::new(trimmed).join(remote_name);
                if is_existing_socket_path(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

// ============================================================================
// 4. Native Linux `pipewire-rs` (`0.10`) Adapter Implementation
// ============================================================================

#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
enum PwSessionCommand {
    Terminate,
}

struct ActivePipewireSession {
    paused: Arc<AtomicBool>,
    stop_writer: Arc<AtomicBool>,
    mic_obs: SpscLevelObserver,
    app_obs: Option<SpscLevelObserver>,
    #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
    pw_cmd_tx: Option<pipewire::channel::Sender<PwSessionCommand>>,
    pw_thread: Option<std::thread::JoinHandle<()>>,
    writer_thread: Option<std::thread::JoinHandle<VhResult<FinalizedOpusArtifact>>>,
}

pub struct LinuxPipewireCaptureSource {
    pipewire_remote_override: Option<String>,
    runtime_dir_override: Option<String>,
    sessions: Mutex<HashMap<String, ActivePipewireSession>>,
}

impl Default for LinuxPipewireCaptureSource {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxPipewireCaptureSource {
    pub fn new() -> Self {
        Self {
            pipewire_remote_override: None,
            runtime_dir_override: None,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_runtime_env(
        pipewire_remote: Option<&str>,
        runtime_dir: Option<&str>,
    ) -> Self {
        Self {
            pipewire_remote_override: pipewire_remote.map(str::to_string),
            runtime_dir_override: runtime_dir.map(str::to_string),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn has_live_daemon_socket(&self) -> bool {
        resolve_pipewire_socket_path(
            self.pipewire_remote_override.as_deref(),
            self.runtime_dir_override.as_deref(),
        )
        .is_some()
    }
}

#[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
mod pw_native {
    use super::*;
    use pipewire as pw;
    use pw::spa;
    use pw::types::ObjectType;
    use spa::pod::Pod;
    use spa::utils::Direction;
    use std::cell::{Cell, RefCell};
    use std::mem;
    use std::rc::Rc;

    pub(super) fn props_box_from_map(
        map: &BTreeMap<String, String>,
    ) -> pw::properties::PropertiesBox {
        map.iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<pw::properties::PropertiesBox>()
    }

    fn dict_to_btreemap(dict: &spa::utils::dict::DictRef) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (k, v) in dict.iter() {
            out.insert(k.to_string(), v.to_string());
        }
        out
    }

    fn do_roundtrip(mainloop: &pw::main_loop::MainLoopRc, core: &pw::core::CoreRc) -> VhResult<()> {
        let done = Rc::new(Cell::new(false));
        let done_clone = Rc::clone(&done);
        let loop_clone = mainloop.clone();

        let pending = core
            .sync(0)
            .map_err(|e| VhError::Provider(format!("PipeWire core.sync failed: {e}")))?;

        let _core_listener = core
            .add_listener_local()
            .done(move |id, seq| {
                if id == pw::core::PW_ID_CORE && seq == pending {
                    done_clone.set(true);
                    loop_clone.quit();
                }
            })
            .register();

        // Fail-safe timeout timer so a wedged PipeWire daemon can never hang a thread
        let loop_timeout = mainloop.clone();
        let done_timeout = Rc::clone(&done);
        let timer = mainloop.loop_().add_timer(move |_| {
            done_timeout.set(true);
            loop_timeout.quit();
        });
        let _ = timer.update_timer(Some(Duration::from_millis(1_500)), None);

        while !done.get() {
            mainloop.run();
        }
        Ok(())
    }

    pub(super) fn enumerate_graph_streams_blocking() -> VhResult<Vec<DetectedAudioStream>> {
        pw::init();
        let mainloop = pw::main_loop::MainLoopRc::new(None)
            .map_err(|e| VhError::Provider(format!("PipeWire MainLoop init failed: {e}")))?;
        let context = pw::context::ContextRc::new(&mainloop, None)
            .map_err(|e| VhError::Provider(format!("PipeWire Context init failed: {e}")))?;
        let core = context
            .connect_rc(None)
            .map_err(|e| VhError::Provider(format!("PipeWire Core connect failed: {e}")))?;
        let registry = core
            .get_registry_rc()
            .map_err(|e| VhError::Provider(format!("PipeWire Registry bind failed: {e}")))?;

        let nodes_state: Rc<RefCell<HashMap<u32, RawPipewireNodeSnapshot>>> =
            Rc::new(RefCell::new(HashMap::new()));
        let clients_state: Rc<RefCell<HashMap<u32, BTreeMap<String, String>>>> =
            Rc::new(RefCell::new(HashMap::new()));
        let bound_proxies: Rc<RefCell<Vec<Box<dyn std::any::Any>>>> =
            Rc::new(RefCell::new(Vec::new()));

        let reg_for_cb = registry.clone();
        let nodes_cb = Rc::clone(&nodes_state);
        let clients_cb = Rc::clone(&clients_state);
        let proxies_cb = Rc::clone(&bound_proxies);

        let _reg_listener = registry
            .add_listener_local()
            .global(move |global| {
                let global_props = global.props.map(dict_to_btreemap).unwrap_or_default();
                if global.type_ == ObjectType::Node {
                    let media_class = global_props
                        .get("media.class")
                        .cloned()
                        .unwrap_or_default();
                    if media_class != "Stream/Output/Audio" && media_class != "Stream/Input/Audio" {
                        return;
                    }
                    let cid = global_props
                        .get("client.id")
                        .and_then(|s| s.parse::<u32>().ok());
                    let node_id = global.id;
                    nodes_cb.borrow_mut().insert(
                        node_id,
                        RawPipewireNodeSnapshot {
                            node_id,
                            client_id: cid,
                            media_class,
                            is_active: true,
                            props: global_props,
                        },
                    );
                    if let Ok(node_proxy) = reg_for_cb.bind::<pw::node::Node, _>(global) {
                        let nodes_info = Rc::clone(&nodes_cb);
                        let listener = node_proxy
                            .add_listener_local()
                            .info(move |info| {
                                let mut map = nodes_info.borrow_mut();
                                if let Some(snap) = map.get_mut(&node_id) {
                                    snap.is_active = !matches!(
                                        info.state(),
                                        pw::node::NodeState::Suspended
                                            | pw::node::NodeState::Error(_)
                                    );
                                    if let Some(p) = info.props() {
                                        for (k, v) in p.iter() {
                                            snap.props.insert(k.to_string(), v.to_string());
                                        }
                                        if snap.client_id.is_none() {
                                            snap.client_id = snap
                                                .props
                                                .get("client.id")
                                                .and_then(|s| s.parse::<u32>().ok());
                                        }
                                    }
                                }
                            })
                            .register();
                        proxies_cb
                            .borrow_mut()
                            .push(Box::new((node_proxy, listener)));
                    }
                } else if global.type_ == ObjectType::Client {
                    let client_id = global.id;
                    clients_cb.borrow_mut().insert(client_id, global_props);
                    if let Ok(client_proxy) = reg_for_cb.bind::<pw::client::Client, _>(global) {
                        let clients_info = Rc::clone(&clients_cb);
                        let listener = client_proxy
                            .add_listener_local()
                            .info(move |info| {
                                if let Some(p) = info.props() {
                                    let mut map = clients_info.borrow_mut();
                                    let entry = map.entry(client_id).or_default();
                                    for (k, v) in p.iter() {
                                        entry.insert(k.to_string(), v.to_string());
                                    }
                                }
                            })
                            .register();
                        proxies_cb
                            .borrow_mut()
                            .push(Box::new((client_proxy, listener)));
                    }
                }
            })
            .register();

        // Roundtrip #1 discovers globals & binds Node/Client proxies;
        // Roundtrip #2 drains full Node::info and Client::info property dictionaries.
        do_roundtrip(&mainloop, &core)?;
        do_roundtrip(&mainloop, &core)?;

        let nodes_vec: Vec<RawPipewireNodeSnapshot> =
            nodes_state.borrow().values().cloned().collect();
        let clients_map = clients_state.borrow().clone();
        drop(bound_proxies);

        Ok(aggregate_pipewire_streams(&nodes_vec, &clients_map))
    }

    pub(super) fn enumerate_input_devices_blocking() -> VhResult<Vec<AudioInputDevice>> {
        pw::init();
        let mainloop = pw::main_loop::MainLoopRc::new(None)
            .map_err(|e| VhError::Provider(format!("PipeWire MainLoop init failed: {e}")))?;
        let context = pw::context::ContextRc::new(&mainloop, None)
            .map_err(|e| VhError::Provider(format!("PipeWire Context init failed: {e}")))?;
        let core = context
            .connect_rc(None)
            .map_err(|e| VhError::Provider(format!("PipeWire Core connect failed: {e}")))?;
        let registry = core
            .get_registry_rc()
            .map_err(|e| VhError::Provider(format!("PipeWire Registry bind failed: {e}")))?;

        let sources: Rc<RefCell<Vec<AudioInputDevice>>> = Rc::new(RefCell::new(Vec::new()));
        let sources_cb = Rc::clone(&sources);

        let _reg_listener = registry
            .add_listener_local()
            .global(move |global| {
                if global.type_ != ObjectType::Node {
                    return;
                }
                let global_props = global.props.map(dict_to_btreemap).unwrap_or_default();
                let media_class = global_props
                    .get("media.class")
                    .map(String::as_str)
                    .unwrap_or("");
                if media_class != "Audio/Source" && media_class != "Audio/Source/Virtual" {
                    return;
                }
                let node_name = global_props
                    .get("node.name")
                    .cloned()
                    .unwrap_or_else(|| format!("node-{}", global.id));
                let display_name = global_props
                    .get("node.description")
                    .or_else(|| global_props.get("node.nick"))
                    .or_else(|| global_props.get("device.description"))
                    .cloned()
                    .unwrap_or_else(|| node_name.clone());
                let desc = global_props
                    .get("device.product.name")
                    .or_else(|| global_props.get("media.class"))
                    .cloned()
                    .unwrap_or_else(|| "PipeWire Audio Input".to_string());
                sources_cb.borrow_mut().push(AudioInputDevice {
                    id: node_name,
                    name: display_name,
                    description: desc,
                    is_default: false,
                });
            })
            .register();

        do_roundtrip(&mainloop, &core)?;

        let mut list = vec![AudioInputDevice {
            id: "default".to_string(),
            name: "System Default".to_string(),
            description: "Follows active desktop microphone".to_string(),
            is_default: true,
        }];
        let mut discovered = sources.borrow().clone();
        discovered.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        discovered.dedup_by(|a, b| a.id == b.id);
        list.extend(discovered);
        Ok(list)
    }

    pub(super) fn enumerate_output_devices_blocking() -> VhResult<Vec<AudioOutputDevice>> {
        pw::init();
        let mainloop = pw::main_loop::MainLoopRc::new(None)
            .map_err(|e| VhError::Provider(format!("PipeWire MainLoop init failed: {e}")))?;
        let context = pw::context::ContextRc::new(&mainloop, None)
            .map_err(|e| VhError::Provider(format!("PipeWire Context init failed: {e}")))?;
        let core = context
            .connect_rc(None)
            .map_err(|e| VhError::Provider(format!("PipeWire Core connect failed: {e}")))?;
        let registry = core
            .get_registry_rc()
            .map_err(|e| VhError::Provider(format!("PipeWire Registry bind failed: {e}")))?;

        let sinks: Rc<RefCell<Vec<AudioOutputDevice>>> = Rc::new(RefCell::new(Vec::new()));
        let sinks_cb = Rc::clone(&sinks);

        let _reg_listener = registry
            .add_listener_local()
            .global(move |global| {
                if global.type_ != ObjectType::Node {
                    return;
                }
                let global_props = global.props.map(dict_to_btreemap).unwrap_or_default();
                let media_class = global_props
                    .get("media.class")
                    .map(String::as_str)
                    .unwrap_or("");
                if media_class != "Audio/Sink" {
                    return;
                }
                let node_name = global_props
                    .get("node.name")
                    .cloned()
                    .unwrap_or_else(|| format!("sink-{}", global.id));
                let is_virtual = global_props
                    .get("node.virtual")
                    .map(|v| v == "true")
                    .unwrap_or(false)
                    || is_forbidden_passthrough_target(&node_name);
                if is_forbidden_passthrough_target(&node_name) {
                    return;
                }
                let display_name = global_props
                    .get("node.description")
                    .or_else(|| global_props.get("node.nick"))
                    .or_else(|| global_props.get("device.description"))
                    .cloned()
                    .unwrap_or_else(|| node_name.clone());
                let desc = global_props
                    .get("device.product.name")
                    .or_else(|| global_props.get("media.class"))
                    .cloned()
                    .unwrap_or_else(|| "PipeWire Audio Output".to_string());
                sinks_cb.borrow_mut().push(AudioOutputDevice {
                    id: node_name,
                    name: display_name,
                    description: desc,
                    is_default: false,
                    is_virtual,
                });
            })
            .register();

        do_roundtrip(&mainloop, &core)?;

        let mut list = vec![AudioOutputDevice {
            id: "default".to_string(),
            name: "Follow System Default".to_string(),
            description: "Routes passthrough to active desktop speakers or headphones".to_string(),
            is_default: true,
            is_virtual: false,
        }];
        let mut discovered = sinks.borrow().clone();
        discovered.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        discovered.dedup_by(|a, b| a.id == b.id);
        list.extend(discovered);
        Ok(list)
    }

    fn build_f32_mono_48k_pod_bytes() -> VhResult<Vec<u8>> {
        let mut audio_info = spa::param::audio::AudioInfoRaw::new();
        audio_info.set_format(spa::param::audio::AudioFormat::F32LE);
        audio_info.set_rate(LIVE_CAPTURE_SAMPLE_RATE_HZ);
        audio_info.set_channels(1);

        let obj = spa::pod::Object {
            type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
            id: spa::param::ParamType::EnumFormat.as_raw(),
            properties: audio_info.into(),
        };
        let bytes = spa::pod::serialize::PodSerializer::serialize(
            std::io::Cursor::new(Vec::new()),
            &spa::pod::Value::Object(obj),
        )
        .map_err(|e| VhError::Provider(format!("Failed to serialize SPA F32LE format pod: {e}")))?
        .0
        .into_inner();
        Ok(bytes)
    }

    fn push_stream_buffer_to_spsc(
        stream: &pw::stream::Stream,
        channels: u32,
        producer: &mut SpscAudioProducer,
    ) {
        let tick = stream.time().ok().map(|t| t.ticks());
        let Some(mut buffer) = stream.dequeue_buffer() else {
            return;
        };
        let datas = buffer.datas_mut();
        if datas.is_empty() {
            return;
        }
        let data = &mut datas[0];
        let chunk_offset = data.chunk().offset() as usize;
        let byte_size = data.chunk().size() as usize;
        let ch = channels.max(1) as usize;
        let total_floats = byte_size / mem::size_of::<f32>();
        if total_floats == 0 {
            return;
        }
        let Some(raw_bytes) = data.data() else {
            return;
        };
        let offset = chunk_offset.min(raw_bytes.len());
        let end = offset.saturating_add(total_floats * 4).min(raw_bytes.len());
        let valid_bytes = &raw_bytes[offset..end];

        // Stack-buffered conversion (`<= 512` frames per chunk) — zero heap allocation in RT thread!
        let mut scratch = [0.0_f32; 512];
        let mut count = 0_usize;
        if ch == 1 {
            for b in valid_bytes.chunks_exact(4) {
                scratch[count] = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                count += 1;
                if count == scratch.len() {
                    let _ = producer.push_rt(tick, &scratch);
                    count = 0;
                }
            }
        } else {
            let frame_bytes = ch * 4;
            let inv = 1.0 / (ch as f32);
            for frame in valid_bytes.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for b in frame.chunks_exact(4) {
                    sum += f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                }
                scratch[count] = sum * inv;
                count += 1;
                if count == scratch.len() {
                    let _ = producer.push_rt(tick, &scratch);
                    count = 0;
                }
            }
        }
        if count > 0 {
            let _ = producer.push_rt(tick, &scratch[..count]);
        }
    }

    pub(super) fn spawn_pipewire_capture_thread(
        config: CaptureSessionConfig,
        mic_prod: SpscAudioProducer,
        app_prod_opt: Option<SpscAudioProducer>,
        cmd_rx: pw::channel::Receiver<PwSessionCommand>,
        ready_tx: std::sync::mpsc::SyncSender<VhResult<()>>,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            pw::init();
            let setup_res = (|| -> VhResult<(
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
                let pod_bytes = build_f32_mono_48k_pod_bytes()?;
                Ok((mainloop, context, core, pod_bytes))
            })();

            let (mainloop, _context, core, pod_bytes) = match setup_res {
                Ok(t) => t,
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };

            let use_virtual_output_tap = config
                .selected_stream_node_ids
                .iter()
                .any(|s| s.trim() == VIRTUAL_OUTPUT_STREAM_TOKEN);
            let target_node_ids: Vec<u32> = config
                .selected_stream_node_ids
                .iter()
                .filter_map(|s| s.trim().parse::<u32>().ok())
                .collect();

            let mut virtual_mixer_proxy: Option<pw::node::Node> = None;
            let mut passive_links: Vec<pw::link::Link> = Vec::new();
            let mut _app_stream_holder = None;

            struct StreamState {
                format: spa::param::audio::AudioInfoRaw,
                producer: SpscAudioProducer,
            }

            if config.capture_kind == CaptureKind::CaptureMeeting
                && use_virtual_output_tap
                && app_prod_opt.is_some()
            {
                let tap_props = props_box_from_map(&build_virtual_output_monitor_capture_props(
                    VIRTUAL_OUTPUT_NODE_NAME,
                ));
                if let (Ok(app_stream), Some(app_prod)) = (
                    pw::stream::StreamBox::new(&core, "voice-harness-app", tap_props),
                    app_prod_opt,
                ) {
                    let app_state = StreamState {
                        format: Default::default(),
                        producer: app_prod,
                    };
                    if let Ok(app_listener) = app_stream
                        .add_local_listener_with_user_data(app_state)
                        .param_changed(|_, state, id, param| {
                            if let Some(pod) = param {
                                if id == spa::param::ParamType::Format.as_raw() {
                                    let _ = state.format.parse(pod);
                                }
                            }
                        })
                        .process(|stream, state| {
                            let ch = state.format.channels().max(1);
                            push_stream_buffer_to_spsc(stream, ch, &mut state.producer);
                        })
                        .register()
                    {
                        if let Some(pod) = Pod::from_bytes(&pod_bytes) {
                            let mut params = [pod];
                            let _ = app_stream.connect(
                                Direction::Input,
                                None,
                                pw::stream::StreamFlags::AUTOCONNECT
                                    | pw::stream::StreamFlags::MAP_BUFFERS
                                    | pw::stream::StreamFlags::DONT_RECONNECT
                                    | pw::stream::StreamFlags::RT_PROCESS,
                                &mut params,
                            );
                        }
                        _app_stream_holder = Some((app_stream, app_listener));
                    }
                }
            } else if config.capture_kind == CaptureKind::CaptureMeeting
                && !target_node_ids.is_empty()
                && app_prod_opt.is_some()
            {
                let mixer_node_name = private_virtual_mixer_node_name(&config.session_id);
                let mixer_props =
                    props_box_from_map(&build_private_virtual_mixer_props(&config.session_id));
                match core.create_object::<pw::node::Node>("adapter", &mixer_props) {
                    Ok(mixer_node) => {
                        let _ = do_roundtrip(&mainloop, &core);

                        // Discover virtual mixer global ID + input ports and target app output ports
                        let mixer_node_id: Rc<Cell<Option<u32>>> = Rc::new(Cell::new(None));
                        let mixer_serial: Rc<RefCell<Option<String>>> =
                            Rc::new(RefCell::new(None));
                        let ports: Rc<RefCell<Vec<(u32, u32, String, String)>>> =
                            Rc::new(RefCell::new(Vec::new()));

                        if let Ok(registry) = core.get_registry() {
                            let m_id = Rc::clone(&mixer_node_id);
                            let m_ser = Rc::clone(&mixer_serial);
                            let p_list = Rc::clone(&ports);
                            let expected_mixer_name = mixer_node_name.clone();
                            let _reg_l = registry
                                .add_listener_local()
                                .global(move |global| {
                                    let Some(props) = global.props else {
                                        return;
                                    };
                                    if global.type_ == ObjectType::Node
                                        && props.get("node.name")
                                            == Some(expected_mixer_name.as_str())
                                    {
                                        m_id.set(Some(global.id));
                                        if let Some(ser) = props.get("object.serial") {
                                            *m_ser.borrow_mut() = Some(ser.to_string());
                                        }
                                    } else if global.type_ == ObjectType::Port {
                                        if let (Some(nid_s), Some(dir), Some(ch)) = (
                                            props.get("node.id"),
                                            props.get("port.direction"),
                                            props.get("audio.channel"),
                                        ) {
                                            if let Ok(nid) = nid_s.parse::<u32>() {
                                                p_list.borrow_mut().push((
                                                    global.id,
                                                    nid,
                                                    dir.to_string(),
                                                    ch.to_string(),
                                                ));
                                            }
                                        }
                                    }
                                })
                                .register();
                            let _ = do_roundtrip(&mainloop, &core);
                        }

                        if let Some(in_node_id) = mixer_node_id.get() {
                            let discovered_ports = ports.borrow();
                            let mixer_in_ports: Vec<(u32, &str)> = discovered_ports
                                .iter()
                                .filter(|(_, nid, dir, _)| *nid == in_node_id && dir == "in")
                                .map(|(pid, _, _, ch)| (*pid, ch.as_str()))
                                .collect();

                            for &out_node_id in &target_node_ids {
                                for (out_pid, nid, dir, out_ch) in discovered_ports.iter() {
                                    if *nid != out_node_id || dir != "out" {
                                        continue;
                                    }
                                    let matched_in = mixer_in_ports
                                        .iter()
                                        .find(|(_, in_ch)| *in_ch == out_ch.as_str())
                                        .or_else(|| mixer_in_ports.first());
                                    if let Some(&(in_pid, _)) = matched_in {
                                        let link_props =
                                            props_box_from_map(&build_passive_tee_link_props(
                                                out_node_id,
                                                *out_pid,
                                                in_node_id,
                                                in_pid,
                                            ));
                                        if let Ok(link) = core
                                            .create_object::<pw::link::Link>(
                                                "link-factory",
                                                &link_props,
                                            )
                                        {
                                            passive_links.push(link);
                                        }
                                    }
                                }
                            }
                            let _ = do_roundtrip(&mainloop, &core);
                        }

                        let target_ref = mixer_serial
                            .borrow()
                            .clone()
                            .unwrap_or_else(|| mixer_node_name.clone());
                        let app_props =
                            props_box_from_map(&build_app_capture_stream_props(&target_ref));
                        if let (Ok(app_stream), Some(app_prod)) = (
                            pw::stream::StreamBox::new(&core, "voice-harness-app", app_props),
                            app_prod_opt,
                        ) {
                            let app_state = StreamState {
                                format: Default::default(),
                                producer: app_prod,
                            };
                            if let Ok(app_listener) = app_stream
                                .add_local_listener_with_user_data(app_state)
                                .param_changed(|_, state, id, param| {
                                    if let Some(pod) = param {
                                        if id == spa::param::ParamType::Format.as_raw() {
                                            let _ = state.format.parse(pod);
                                        }
                                    }
                                })
                                .process(|stream, state| {
                                    let ch = state.format.channels().max(1);
                                    push_stream_buffer_to_spsc(stream, ch, &mut state.producer);
                                })
                                .register()
                            {
                                if let Some(pod) = Pod::from_bytes(&pod_bytes) {
                                    let mut params = [pod];
                                    let _ = app_stream.connect(
                                        Direction::Input,
                                        None,
                                        pw::stream::StreamFlags::AUTOCONNECT
                                            | pw::stream::StreamFlags::MAP_BUFFERS
                                            | pw::stream::StreamFlags::DONT_RECONNECT
                                            | pw::stream::StreamFlags::RT_PROCESS,
                                        &mut params,
                                    );
                                }
                                _app_stream_holder = Some((app_stream, app_listener));
                            }
                        }

                        virtual_mixer_proxy = Some(mixer_node);
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(VhError::Provider(format!(
                            "Failed to create private PipeWire support.null-audio-sink: {err}"
                        ))));
                        return;
                    }
                }
            }

            // Connect Microphone stream (`Ch0`)
            let mic_props = props_box_from_map(&build_mic_capture_stream_props(
                config.mic_device_id.as_deref(),
            ));
            let mic_stream = match pw::stream::StreamBox::new(&core, "voice-harness-mic", mic_props)
            {
                Ok(s) => s,
                Err(err) => {
                    let _ = ready_tx.send(Err(VhError::Provider(format!(
                        "Failed to create PipeWire microphone stream: {err}"
                    ))));
                    return;
                }
            };

            struct MicState {
                format: spa::param::audio::AudioInfoRaw,
                producer: SpscAudioProducer,
            }
            let mic_listener = match mic_stream
                .add_local_listener_with_user_data(MicState {
                    format: Default::default(),
                    producer: mic_prod,
                })
                .param_changed(|_, state, id, param| {
                    if let Some(pod) = param {
                        if id == spa::param::ParamType::Format.as_raw() {
                            let _ = state.format.parse(pod);
                        }
                    }
                })
                .process(|stream, state| {
                    let ch = state.format.channels().max(1);
                    push_stream_buffer_to_spsc(stream, ch, &mut state.producer);
                })
                .register()
            {
                Ok(l) => l,
                Err(err) => {
                    let _ = ready_tx.send(Err(VhError::Provider(format!(
                        "Failed to register PipeWire microphone listener: {err}"
                    ))));
                    return;
                }
            };

            if let Some(pod) = Pod::from_bytes(&pod_bytes) {
                let mut params = [pod];
                if let Err(err) = mic_stream.connect(
                    Direction::Input,
                    None,
                    pw::stream::StreamFlags::AUTOCONNECT
                        | pw::stream::StreamFlags::MAP_BUFFERS
                        | pw::stream::StreamFlags::RT_PROCESS,
                    &mut params,
                ) {
                    let _ = ready_tx.send(Err(VhError::Provider(format!(
                        "Failed to connect PipeWire microphone stream: {err}"
                    ))));
                    return;
                }
            }

            let loop_quit = mainloop.clone();
            let _attached_rx = cmd_rx.attach(mainloop.loop_(), move |cmd| match cmd {
                PwSessionCommand::Terminate => loop_quit.quit(),
            });

            let _ = ready_tx.send(Ok(()));
            mainloop.run();

            // Clean deterministic teardown: destroy all passive tee links + private virtual mixer
            drop(mic_listener);
            drop(mic_stream);
            drop(_app_stream_holder);
            for link in passive_links {
                let _ = core.destroy_object(link);
            }
            if let Some(mixer) = virtual_mixer_proxy {
                let _ = core.destroy_object(mixer);
            }
            let _ = do_roundtrip(&mainloop, &core);
        })
    }
}

#[async_trait]
impl AudioCaptureSource for LinuxPipewireCaptureSource {
    async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
        // CRITICAL HEADLESS SAFETY: Check disk socket before invoking libpipewire (<1 ms fast return).
        if !self.has_live_daemon_socket() {
            return Ok(Vec::new());
        }

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        {
            tokio::task::spawn_blocking(pw_native::enumerate_graph_streams_blocking)
                .await
                .map_err(|e| VhError::Concurrency(format!("PipeWire enumeration join error: {e}")))?
        }

        #[cfg(not(all(target_os = "linux", feature = "pipewire-linux")))]
        {
            Ok(Vec::new())
        }
    }

    async fn list_input_devices(&self) -> VhResult<Vec<AudioInputDevice>> {
        let fallback = || {
            vec![AudioInputDevice {
                id: "default".to_string(),
                name: "System Default".to_string(),
                description: "Follows active desktop microphone".to_string(),
                is_default: true,
            }]
        };
        if !self.has_live_daemon_socket() {
            return Ok(fallback());
        }

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        {
            tokio::task::spawn_blocking(pw_native::enumerate_input_devices_blocking)
                .await
                .map_err(|e| VhError::Concurrency(format!("PipeWire device join error: {e}")))?
        }

        #[cfg(not(all(target_os = "linux", feature = "pipewire-linux")))]
        {
            Ok(fallback())
        }
    }

    async fn list_output_devices(&self) -> VhResult<Vec<AudioOutputDevice>> {
        let fallback = || {
            vec![AudioOutputDevice {
                id: "default".to_string(),
                name: "Follow System Default".to_string(),
                description: "Routes passthrough to active desktop speakers or headphones"
                    .to_string(),
                is_default: true,
                is_virtual: false,
            }]
        };
        if !self.has_live_daemon_socket() {
            return Ok(fallback());
        }

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        {
            tokio::task::spawn_blocking(pw_native::enumerate_output_devices_blocking)
                .await
                .map_err(|e| VhError::Concurrency(format!("PipeWire output device join error: {e}")))?
        }

        #[cfg(not(all(target_os = "linux", feature = "pipewire-linux")))]
        {
            Ok(fallback())
        }
    }

    async fn start_session(&self, config: CaptureSessionConfig) -> VhResult<()> {
        if !self.has_live_daemon_socket() {
            return Err(VhError::Provider(
                "No running PipeWire daemon socket found ($PIPEWIRE_REMOTE / $XDG_RUNTIME_DIR/pipewire-0)"
                    .into(),
            ));
        }

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        {
            let is_dual = config.capture_kind == CaptureKind::CaptureMeeting
                && !config.selected_stream_node_ids.is_empty();
            let channels = if is_dual { 2_u8 } else { 1_u8 };
            std::fs::create_dir_all(&config.output_dir)?;
            let out_path = config
                .output_dir
                .join(format!("{}.opus", config.session_id));

            let writer = OpusTrackWriter::create(&out_path, channels, 0x5648_5057)?;
            let (mic_prod, mut mic_cons, mic_obs) = spsc_ring_pair(48_000 * 8);
            let (app_prod_opt, mut app_cons_opt, app_obs_opt) = if is_dual {
                let (p, c, o) = spsc_ring_pair(48_000 * 8);
                (Some(p), Some(c), Some(o))
            } else {
                (None, None, None)
            };

            let paused = Arc::new(AtomicBool::new(false));
            let stop_writer = Arc::new(AtomicBool::new(false));

            let (pw_cmd_tx, pw_cmd_rx) = pipewire::channel::channel::<PwSessionCommand>();
            let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<VhResult<()>>(1);
            let session_id = config.session_id.clone();

            let pw_thread = pw_native::spawn_pipewire_capture_thread(
                config,
                mic_prod,
                app_prod_opt,
                pw_cmd_rx,
                ready_tx,
            );

            match ready_rx.recv_timeout(Duration::from_secs(3)) {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    let _ = pw_thread.join();
                    drop(writer);
                    let _ = std::fs::remove_file(&out_path);
                    return Err(err);
                }
                Err(_) => {
                    let _ = pw_cmd_tx.send(PwSessionCommand::Terminate);
                    let _ = pw_thread.join();
                    drop(writer);
                    let _ = std::fs::remove_file(&out_path);
                    return Err(VhError::Provider(
                        "Timed out initializing PipeWire capture session".into(),
                    ));
                }
            }

            let paused_w = Arc::clone(&paused);
            let stop_w = Arc::clone(&stop_writer);
            let mic_obs_w = mic_obs.clone();
            let app_obs_w = app_obs_opt.clone();

            // Non-RT writer thread: drains SPSC ring buffers in lockstep (holding small jitter
            // skew without padding zeros) and flushes 48 kHz `.opus` pages.
            let writer_thread = std::thread::spawn(move || -> VhResult<FinalizedOpusArtifact> {
                let mut opus_writer = writer;
                let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];
                let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];

                while !stop_w.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(20));
                    if paused_w.load(Ordering::Acquire) {
                        mic_cons.discard_all();
                        if let Some(ref mut ac) = app_cons_opt {
                            ac.discard_all();
                        }
                        mic_obs_w.set_level(0.0);
                        if let Some(ref ao) = app_obs_w {
                            ao.set_level(0.0);
                        }
                        continue;
                    }

                    drain_capture_rings(
                        &mut mic_cons,
                        &mut app_cons_opt,
                        &mut mic_buf,
                        &mut app_buf,
                        &mut opus_writer,
                        false,
                    )?;
                }

                // Final drain on stop — never flush buffered frames if the session was paused.
                if paused_w.load(Ordering::Acquire) {
                    mic_cons.discard_all();
                    if let Some(ref mut ac) = app_cons_opt {
                        ac.discard_all();
                    }
                } else {
                    drain_capture_rings(
                        &mut mic_cons,
                        &mut app_cons_opt,
                        &mut mic_buf,
                        &mut app_buf,
                        &mut opus_writer,
                        true,
                    )?;
                }

                opus_writer.finalize()
            });

            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| VhError::Concurrency("PipeWire sessions mutex poisoned".into()))?;
            guard.insert(
                session_id,
                ActivePipewireSession {
                    paused,
                    stop_writer,
                    mic_obs,
                    app_obs: app_obs_opt,
                    pw_cmd_tx: Some(pw_cmd_tx),
                    pw_thread: Some(pw_thread),
                    writer_thread: Some(writer_thread),
                },
            );
            Ok(())
        }

        #[cfg(not(all(target_os = "linux", feature = "pipewire-linux")))]
        {
            let _ = config;
            Err(VhError::Provider(
                "PipeWire capture support is disabled on this build target".into(),
            ))
        }
    }

    async fn pause_session(&self, session_id: &str) -> VhResult<()> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| VhError::Concurrency("PipeWire sessions mutex poisoned".into()))?;
        let sess = guard
            .get(session_id)
            .ok_or_else(|| VhError::NotFound(format!("PipeWire session '{session_id}' not found")))?;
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
            .map_err(|_| VhError::Concurrency("PipeWire sessions mutex poisoned".into()))?;
        let sess = guard
            .get(session_id)
            .ok_or_else(|| VhError::NotFound(format!("PipeWire session '{session_id}' not found")))?;
        sess.paused.store(false, Ordering::Release);
        Ok(())
    }

    async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
        let mut sess = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| VhError::Concurrency("PipeWire sessions mutex poisoned".into()))?;
            guard.remove(session_id).ok_or_else(|| {
                VhError::NotFound(format!("PipeWire session '{session_id}' not found"))
            })?
        };

        #[cfg(all(target_os = "linux", feature = "pipewire-linux"))]
        if let Some(tx) = sess.pw_cmd_tx.take() {
            let _ = tx.send(PwSessionCommand::Terminate);
        }

        if let Some(pw_jh) = sess.pw_thread.take() {
            let _ = pw_jh.join();
        }

        sess.stop_writer.store(true, Ordering::Release);
        let finalized = match sess.writer_thread.take() {
            Some(w_jh) => w_jh
                .join()
                .map_err(|_| VhError::Concurrency("PipeWire Opus writer thread panicked".into()))??,
            None => {
                return Err(VhError::Validation(
                    "PipeWire writer thread already stopped".into(),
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

/// Maximum single-sided skew (200 ms @ 48 kHz) buffered in dual-track mode before padding
/// silence on an idle/silent track during active capture.
pub const DUAL_TRACK_JITTER_WATERMARK_FRAMES: usize = 9_600;

pub fn drain_capture_rings(
    mic_cons: &mut SpscAudioConsumer,
    app_cons_opt: &mut Option<SpscAudioConsumer>,
    mic_buf: &mut [f32],
    app_buf: &mut [f32],
    opus_writer: &mut OpusTrackWriter,
    final_flush: bool,
) -> VhResult<()> {
    loop {
        let m_avail = mic_cons.available();
        if let Some(ref mut ac) = app_cons_opt {
            let a_avail = ac.available();
            if m_avail == 0 && a_avail == 0 {
                break;
            }
            if !final_flush {
                if m_avail > 0 && a_avail > 0 {
                    let chunk = m_avail
                        .min(a_avail)
                        .min(mic_buf.len())
                        .min(app_buf.len());
                    if chunk == 0 {
                        break;
                    }
                    let m_read = mic_cons.pop_into(&mut mic_buf[..chunk]);
                    let a_read = ac.pop_into(&mut app_buf[..chunk]);
                    if m_read == 0 && a_read == 0 {
                        break;
                    }
                    opus_writer.write_dual_48k(&mic_buf[..m_read], &app_buf[..a_read])?;
                } else if m_avail > DUAL_TRACK_JITTER_WATERMARK_FRAMES {
                    let excess = (m_avail - DUAL_TRACK_JITTER_WATERMARK_FRAMES).min(mic_buf.len());
                    if excess == 0 {
                        break;
                    }
                    let m_read = mic_cons.pop_into(&mut mic_buf[..excess]);
                    if m_read == 0 {
                        break;
                    }
                    opus_writer.write_dual_48k(&mic_buf[..m_read], &[])?;
                } else if a_avail > DUAL_TRACK_JITTER_WATERMARK_FRAMES {
                    let excess = (a_avail - DUAL_TRACK_JITTER_WATERMARK_FRAMES).min(app_buf.len());
                    if excess == 0 {
                        break;
                    }
                    let a_read = ac.pop_into(&mut app_buf[..excess]);
                    if a_read == 0 {
                        break;
                    }
                    opus_writer.write_dual_48k(&[], &app_buf[..a_read])?;
                } else {
                    break;
                }
            } else {
                let chunk = mic_buf.len().min(app_buf.len());
                if chunk == 0 {
                    break;
                }
                let m_read = if m_avail > 0 {
                    mic_cons.pop_into(&mut mic_buf[..chunk])
                } else {
                    0
                };
                let a_read = if a_avail > 0 {
                    ac.pop_into(&mut app_buf[..chunk])
                } else {
                    0
                };
                if m_read == 0 && a_read == 0 {
                    break;
                }
                opus_writer.write_dual_48k(&mic_buf[..m_read], &app_buf[..a_read])?;
            }
        } else {
            if m_avail == 0 {
                break;
            }
            let m_read = mic_cons.pop_into(mic_buf);
            if m_read == 0 {
                break;
            }
            opus_writer.write_mono_48k(&mic_buf[..m_read])?;
        }
    }
    Ok(())
}

pub fn default_platform_capture_source() -> Arc<dyn AudioCaptureSource> {
    #[cfg(target_os = "macos")]
    {
        return Arc::new(crate::coreaudio_macos::MacOsCoreAudioCaptureSource::new());
    }
    #[cfg(target_os = "windows")]
    {
        return Arc::new(crate::wasapi_windows::WindowsWasapiCaptureSource::new());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Arc::new(LinuxPipewireCaptureSource::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn drain_capture_rings_holds_jitter_skew_and_writes_locked_pairs_without_drift() {
        let dir = TempDir::new().unwrap();
        let opus_path = dir.path().join("jitter_locked.opus");
        let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x1122_3344).unwrap();

        let (mut mic_prod, mut mic_cons, _) = spsc_ring_pair(96_000);
        let (mut app_prod, app_cons, _) = spsc_ring_pair(96_000);
        let mut app_cons_opt = Some(app_cons);
        let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];
        let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];

        // 40 ms of Mic arrives before App (below 200 ms / 9600-frame watermark): must wait.
        let chunk_40ms = vec![0.25_f32; OPUS_FRAME_SAMPLES_48K * 2];
        assert_eq!(mic_prod.push_rt(None, &chunk_40ms), chunk_40ms.len());
        drain_capture_rings(
            &mut mic_cons,
            &mut app_cons_opt,
            &mut mic_buf,
            &mut app_buf,
            &mut writer,
            false,
        )
        .unwrap();
        assert_eq!(
            mic_cons.available(),
            chunk_40ms.len(),
            "Mic samples within 200ms jitter watermark must remain buffered instead of padding App with zeros"
        );

        // App catches up with 20 ms: only the overlapping 20 ms pair is written, leaving 20 ms Mic held.
        let chunk_20ms = vec![0.35_f32; OPUS_FRAME_SAMPLES_48K];
        assert_eq!(app_prod.push_rt(None, &chunk_20ms), chunk_20ms.len());
        drain_capture_rings(
            &mut mic_cons,
            &mut app_cons_opt,
            &mut mic_buf,
            &mut app_buf,
            &mut writer,
            false,
        )
        .unwrap();
        assert_eq!(mic_cons.available(), OPUS_FRAME_SAMPLES_48K);
        assert_eq!(app_cons_opt.as_ref().unwrap().available(), 0);

        // App delivers the second 20 ms: both rings drain cleanly with zero injected silence.
        assert_eq!(app_prod.push_rt(None, &chunk_20ms), chunk_20ms.len());
        drain_capture_rings(
            &mut mic_cons,
            &mut app_cons_opt,
            &mut mic_buf,
            &mut app_buf,
            &mut writer,
            false,
        )
        .unwrap();
        assert_eq!(mic_cons.available(), 0);
        assert_eq!(app_cons_opt.as_ref().unwrap().available(), 0);

        let finalized = writer.finalize().unwrap();
        assert_eq!(finalized.total_frames, chunk_40ms.len() as u64);
    }

    #[test]
    fn drain_capture_rings_pads_zeros_above_watermark_and_on_final_flush() {
        let dir = TempDir::new().unwrap();
        let opus_path = dir.path().join("watermark_pad.opus");
        let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x5566_7788).unwrap();

        let (mut mic_prod, mut mic_cons, _) = spsc_ring_pair(96_000);
        let (_app_prod, app_cons, _) = spsc_ring_pair(96_000);
        let mut app_cons_opt = Some(app_cons);
        let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];
        let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];

        // 240 ms (11,520 frames) of Mic with silent App -> drains 1,920 excess frames, holds 9,600.
        let frames_240ms = DUAL_TRACK_JITTER_WATERMARK_FRAMES + (OPUS_FRAME_SAMPLES_48K * 2);
        let mic_data = vec![0.4_f32; frames_240ms];
        assert_eq!(mic_prod.push_rt(None, &mic_data), frames_240ms);
        drain_capture_rings(
            &mut mic_cons,
            &mut app_cons_opt,
            &mut mic_buf,
            &mut app_buf,
            &mut writer,
            false,
        )
        .unwrap();
        assert_eq!(mic_cons.available(), DUAL_TRACK_JITTER_WATERMARK_FRAMES);

        // Final flush on stop drains the remaining buffered 9,600 frames.
        drain_capture_rings(
            &mut mic_cons,
            &mut app_cons_opt,
            &mut mic_buf,
            &mut app_buf,
            &mut writer,
            true,
        )
        .unwrap();
        assert_eq!(mic_cons.available(), 0);

        let finalized = writer.finalize().unwrap();
        assert_eq!(finalized.total_frames, frames_240ms as u64);
    }

    #[test]
    fn virtual_mixer_node_name_is_session_scoped_and_excluded_from_detected_apps() {
        let mixer_a = build_private_virtual_mixer_props("rec-alpha-1111");
        let mixer_b = build_private_virtual_mixer_props("rec-beta-2222");
        let name_a = mixer_a.get("node.name").unwrap();
        let name_b = mixer_b.get("node.name").unwrap();

        assert!(name_a.starts_with("voice-harness.app-capture-"));
        assert!(name_b.starts_with("voice-harness.app-capture-"));
        assert_ne!(name_a, name_b);
        assert!(resolve_pipewire_app_identity(&mixer_a, &BTreeMap::new()).is_none());
    }
}
