//! Native Tauri v2 secondary windows for the Contextual Companion Pill and detachable Live Scratchpad.

use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

pub const COMPANION_PILL_LABEL: &str = "companion-pill";
pub const LIVE_SCRATCHPAD_LABEL: &str = "live-scratchpad";
pub const COMPANION_STATE_EVENT: &str = "vh://companion-state";
pub const COMPANION_ACTION_EVENT: &str = "vh://companion-action";

const COMPANION_PILL_TITLE: &str = "Voice Harness Pill";
const LIVE_SCRATCHPAD_TITLE: &str = "Voice Harness — Live Scratchpad";

const PILL_WIDTH_LOGICAL: f64 = 460.0;
const PILL_HEIGHT_LOGICAL: f64 = 56.0;
const PILL_TOP_MARGIN_LOGICAL: f64 = 14.0;
const SCRATCHPAD_WIDTH_LOGICAL: f64 = 380.0;
const SCRATCHPAD_HEIGHT_LOGICAL: f64 = 460.0;
const SCRATCHPAD_MIN_WIDTH_LOGICAL: f64 = 300.0;
const SCRATCHPAD_MIN_HEIGHT_LOGICAL: f64 = 320.0;
const SCRATCHPAD_MARGIN_LOGICAL: f64 = 24.0;

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct HyprMonitor {
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default)]
    pub transform: u8,
    #[serde(default)]
    pub reserved: [i32; 4],
    #[serde(default)]
    pub focused: bool,
}

fn default_scale() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct HyprClient {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub floating: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub mapped: bool,
}

/// Computes the logical `(width, height)` of a Hyprland monitor respecting rotation and scale.
pub fn compute_hyprland_logical_monitor_size(
    width: u32,
    height: u32,
    scale: f64,
    transform: u8,
) -> (i32, i32) {
    let eff_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let (raw_w, raw_h) = if transform % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    };
    (
        (raw_w as f64 / eff_scale).round().max(1.0) as i32,
        (raw_h as f64 / eff_scale).round().max(1.0) as i32,
    )
}

/// Computes floating `(x, y, w, h)` to center the Companion Pill at the top edge below reserved bars.
pub fn compute_hyprland_pill_geometry(
    mon: &HyprMonitor,
    pill_w: i32,
    pill_h: i32,
    top_margin: i32,
) -> (i32, i32, i32, i32) {
    let (logical_w, _) =
        compute_hyprland_logical_monitor_size(mon.width, mon.height, mon.scale, mon.transform);
    let usable_w = (logical_w - mon.reserved[0] - mon.reserved[2]).max(1);
    let clamped_w = pill_w.min((usable_w - 16).max(240)).min(usable_w);
    let x = mon.x + mon.reserved[0] + ((usable_w - clamped_w) / 2).max(0);
    let y = mon.y + mon.reserved[1] + top_margin.max(0);
    (x, y, clamped_w, pill_h)
}

/// Computes floating `(x, y, w, h)` to dock the Live Scratchpad top-right inside reserved insets.
pub fn compute_hyprland_scratchpad_geometry(
    mon: &HyprMonitor,
    card_w: i32,
    card_h: i32,
    margin: i32,
) -> (i32, i32, i32, i32) {
    let (logical_w, logical_h) =
        compute_hyprland_logical_monitor_size(mon.width, mon.height, mon.scale, mon.transform);
    let usable_w = (logical_w - mon.reserved[0] - mon.reserved[2]).max(1);
    let usable_h = (logical_h - mon.reserved[1] - mon.reserved[3]).max(1);
    let clamped_w = card_w.min((usable_w - margin * 2).max(280)).min(usable_w);
    let clamped_h = card_h.min((usable_h - margin * 2).max(280)).min(usable_h);
    let x = mon.x + mon.reserved[0] + (usable_w - clamped_w - margin).max(0);
    let y = mon.y + mon.reserved[1] + margin.max(0);
    (x, y, clamped_w, clamped_h)
}

/// Builds Hyprland IPC dispatch commands for floating, sizing, positioning, and pinning a companion window.
/// Note: Hyprland requires NO space after the comma before `address:`, and `pin` is a toggle.
pub fn build_hyprland_float_commands(
    client: &HyprClient,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    should_pin: bool,
    force_reposition: bool,
) -> Vec<String> {
    let mut cmds = Vec::new();
    let addr = client.address.trim();
    if addr.is_empty() {
        return cmds;
    }
    if !client.floating {
        cmds.push(format!("dispatch setfloating address:{addr}"));
    }
    if !client.floating || force_reposition {
        cmds.push(format!("dispatch resizewindowpixel exact {w} {h},address:{addr}"));
        cmds.push(format!("dispatch movewindowpixel exact {x} {y},address:{addr}"));
    }
    if should_pin && !client.pinned {
        cmds.push(format!("dispatch pin address:{addr}"));
    }
    cmds
}

pub fn hyprland_socket_candidates(
    xdg_runtime_dir: Option<&str>,
    sig: Option<&str>,
) -> Vec<std::path::PathBuf> {
    let Some(sig_clean) = sig.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(dir) = xdg_runtime_dir.map(str::trim).filter(|s| !s.is_empty()) {
        out.push(
            std::path::PathBuf::from(dir)
                .join("hypr")
                .join(sig_clean)
                .join(".socket.sock"),
        );
    }
    out.push(
        std::path::PathBuf::from("/tmp/hypr")
            .join(sig_clean)
            .join(".socket.sock"),
    );
    out
}

pub fn resolve_hyprland_socket_path(
    xdg_runtime_dir: Option<&str>,
    sig: Option<&str>,
) -> Option<std::path::PathBuf> {
    hyprland_socket_candidates(xdg_runtime_dir, sig)
        .into_iter()
        .find(|p| p.exists())
}

#[cfg(unix)]
fn send_hyprland_ipc_command(socket_path: &std::path::Path, cmd: &str) -> Option<String> {
    use std::io::{Read, Write};
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream = UnixStream::connect(socket_path).ok()?;
    let timeout = Some(Duration::from_millis(250));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    stream.write_all(cmd.as_bytes()).ok()?;
    let _ = stream.shutdown(Shutdown::Write);
    let mut resp = String::new();
    stream.read_to_string(&mut resp).ok()?;
    Some(resp)
}

#[cfg(unix)]
fn place_companion_window_on_hyprland_socket(
    socket_path: &std::path::Path,
    target_pid: u32,
    title: &str,
    width: i32,
    height: i32,
    is_pill: bool,
    force_reposition: bool,
) -> bool {
    let Some(clients_json) = send_hyprland_ipc_command(socket_path, "j/clients") else {
        return false;
    };
    let Ok(clients) = serde_json::from_str::<Vec<HyprClient>>(&clients_json) else {
        return false;
    };
    let client = clients
        .iter()
        .find(|c| c.title == title && (target_pid == 0 || c.pid == target_pid) && c.mapped)
        .or_else(|| {
            clients
                .iter()
                .find(|c| c.title == title && (target_pid == 0 || c.pid == target_pid))
        });
    let Some(client) = client else {
        return false;
    };

    let Some(monitors_json) = send_hyprland_ipc_command(socket_path, "j/monitors") else {
        return false;
    };
    let Ok(monitors) = serde_json::from_str::<Vec<HyprMonitor>>(&monitors_json) else {
        return false;
    };
    let Some(mon) = monitors.iter().find(|m| m.focused).or_else(|| monitors.first()) else {
        return false;
    };

    let (x, y, w, h) = if is_pill {
        compute_hyprland_pill_geometry(mon, width, height, PILL_TOP_MARGIN_LOGICAL as i32)
    } else {
        compute_hyprland_scratchpad_geometry(mon, width, height, SCRATCHPAD_MARGIN_LOGICAL as i32)
    };

    let cmds = build_hyprland_float_commands(client, x, y, w, h, is_pill, force_reposition);
    for cmd in cmds {
        let _ = send_hyprland_ipc_command(socket_path, &cmd);
    }
    true
}

fn apply_linux_tiling_wm_companion_placement(
    title: &'static str,
    width: i32,
    height: i32,
    is_pill: bool,
    force_reposition: bool,
) {
    #[cfg(target_os = "linux")]
    {
        let hypr_sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok();
        let xdg_runtime = std::env::var("XDG_RUNTIME_DIR").ok();
        if let Some(socket_path) =
            resolve_hyprland_socket_path(xdg_runtime.as_deref(), hypr_sig.as_deref())
        {
            let pid = std::process::id();
            let _ = std::thread::Builder::new()
                .name("vh-hypr-place".into())
                .spawn(move || {
                    for attempt in 0..15 {
                        if place_companion_window_on_hyprland_socket(
                            &socket_path,
                            pid,
                            title,
                            width,
                            height,
                            is_pill,
                            force_reposition,
                        ) {
                            break;
                        }
                        if attempt + 1 < 15 {
                            std::thread::sleep(std::time::Duration::from_millis(40));
                        }
                    }
                });
            return;
        }

        if std::env::var_os("SWAYSOCK").is_some() {
            let _ = std::thread::Builder::new()
                .name("vh-sway-place".into())
                .spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(80));
                    let rule = if is_pill {
                        format!(
                            "[title=\"^{title}$\"] floating enable, resize set {width} {height}, sticky enable"
                        )
                    } else {
                        format!("[title=\"^{title}$\"] floating enable, resize set {width} {height}")
                    };
                    let _ = std::process::Command::new("swaymsg").arg(rule).output();
                });
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (title, width, height, is_pill, force_reposition);
    }
}

static LAST_COMPANION_STATE: OnceLock<Mutex<Option<serde_json::Value>>> = OnceLock::new();

fn state_cache() -> &'static Mutex<Option<serde_json::Value>> {
    LAST_COMPANION_STATE.get_or_init(|| Mutex::new(None))
}

pub fn store_companion_state(payload: serde_json::Value) {
    if let Ok(mut guard) = state_cache().lock() {
        *guard = Some(payload);
    }
}

pub fn load_companion_state() -> Option<serde_json::Value> {
    state_cache().lock().ok().and_then(|guard| guard.clone())
}

pub fn is_companion_window_label(label: &str) -> bool {
    matches!(label, COMPANION_PILL_LABEL | LIVE_SCRATCHPAD_LABEL)
}

/// Computes the physical `(x, y)` coordinates to center the Companion Pill along the top edge.
pub fn compute_top_center_pill_position(
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: u32,
    scale_factor: f64,
    pill_w_logical: f64,
    top_margin_logical: f64,
) -> (i32, i32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let pill_w_phys = pill_w_logical * scale;
    let offset_x = ((monitor_w as f64 - pill_w_phys) / 2.0).round() as i32;
    let x = monitor_x + offset_x.max(0);
    let y = monitor_y + (top_margin_logical * scale).round().max(0.0) as i32;
    (x, y)
}

/// Computes the physical `(x, y)` coordinates to dock the Live Scratchpad near the top-right edge.
pub fn compute_top_right_scratchpad_position(
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: u32,
    scale_factor: f64,
    card_w_logical: f64,
    margin_logical: f64,
) -> (i32, i32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let card_w_phys = card_w_logical * scale;
    let margin_phys = margin_logical * scale;
    let offset_x = (monitor_w as f64 - card_w_phys - margin_phys).round() as i32;
    let x = monitor_x + offset_x.max(0);
    let y = monitor_y + margin_phys.round().max(0.0) as i32;
    (x, y)
}

fn is_linux_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn position_pill_top_center(app: &tauri::AppHandle, win: &tauri::WebviewWindow) {
    if is_linux_wayland() {
        return;
    }
    if let Some(monitor) = app.primary_monitor().ok().flatten() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let (x, y) = compute_top_center_pill_position(
            pos.x,
            pos.y,
            size.width,
            scale,
            PILL_WIDTH_LOGICAL,
            PILL_TOP_MARGIN_LOGICAL,
        );
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

fn position_scratchpad_top_right(app: &tauri::AppHandle, win: &tauri::WebviewWindow) {
    if is_linux_wayland() {
        return;
    }
    if let Some(monitor) = app.primary_monitor().ok().flatten() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let (x, y) = compute_top_right_scratchpad_position(
            pos.x,
            pos.y,
            size.width,
            scale,
            SCRATCHPAD_WIDTH_LOGICAL,
            SCRATCHPAD_MARGIN_LOGICAL,
        );
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

pub fn sync_companion_pill(app: &tauri::AppHandle, visible: bool) -> Result<(), String> {
    if !visible {
        if let Some(win) = app.get_webview_window(COMPANION_PILL_LABEL) {
            let _ = win.hide();
        }
        return Ok(());
    }

    let win = if let Some(existing) = app.get_webview_window(COMPANION_PILL_LABEL) {
        existing
    } else {
        WebviewWindowBuilder::new(
            app,
            COMPANION_PILL_LABEL,
            WebviewUrl::App("index.html?view=companion-pill".into()),
        )
        .title(COMPANION_PILL_TITLE)
        .inner_size(PILL_WIDTH_LOGICAL, PILL_HEIGHT_LOGICAL)
        .min_inner_size(PILL_WIDTH_LOGICAL, PILL_HEIGHT_LOGICAL)
        .max_inner_size(PILL_WIDTH_LOGICAL, PILL_HEIGHT_LOGICAL)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create companion pill window: {e}"))?
    };

    position_pill_top_center(app, &win);
    let _ = win.show();
    apply_linux_tiling_wm_companion_placement(
        COMPANION_PILL_TITLE,
        PILL_WIDTH_LOGICAL as i32,
        PILL_HEIGHT_LOGICAL as i32,
        true,
        true,
    );
    if let Some(state) = load_companion_state() {
        let _ = app.emit_to(COMPANION_PILL_LABEL, COMPANION_STATE_EVENT, state);
    }
    Ok(())
}

pub fn open_live_scratchpad(app: &tauri::AppHandle) -> Result<(), String> {
    let mut created = false;
    let win = if let Some(existing) = app.get_webview_window(LIVE_SCRATCHPAD_LABEL) {
        existing
    } else {
        created = true;
        WebviewWindowBuilder::new(
            app,
            LIVE_SCRATCHPAD_LABEL,
            WebviewUrl::App("index.html?view=live-scratchpad".into()),
        )
        .title(LIVE_SCRATCHPAD_TITLE)
        .inner_size(SCRATCHPAD_WIDTH_LOGICAL, SCRATCHPAD_HEIGHT_LOGICAL)
        .min_inner_size(SCRATCHPAD_MIN_WIDTH_LOGICAL, SCRATCHPAD_MIN_HEIGHT_LOGICAL)
        .resizable(true)
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .always_on_top(true)
        .skip_taskbar(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create live scratchpad window: {e}"))?
    };

    if created {
        position_scratchpad_top_right(app, &win);
    }
    let _ = win.show();
    apply_linux_tiling_wm_companion_placement(
        LIVE_SCRATCHPAD_TITLE,
        SCRATCHPAD_WIDTH_LOGICAL as i32,
        SCRATCHPAD_HEIGHT_LOGICAL as i32,
        false,
        created,
    );
    let _ = win.unminimize();
    let _ = win.set_focus();
    if let Some(state) = load_companion_state() {
        let _ = app.emit_to(LIVE_SCRATCHPAD_LABEL, COMPANION_STATE_EVENT, state);
    }
    Ok(())
}

pub fn hide_live_scratchpad(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(LIVE_SCRATCHPAD_LABEL) {
        let _ = win.hide();
    }
    Ok(())
}

pub fn publish_companion_state(
    app: &tauri::AppHandle,
    payload: serde_json::Value,
) -> Result<(), String> {
    store_companion_state(payload.clone());
    for label in [COMPANION_PILL_LABEL, LIVE_SCRATCHPAD_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            if win.is_visible().unwrap_or(false) {
                let _ = app.emit_to(label, COMPANION_STATE_EVENT, payload.clone());
            }
        }
    }
    Ok(())
}

pub fn dispatch_companion_action(
    app: &tauri::AppHandle,
    action: serde_json::Value,
) -> Result<(), String> {
    if let Some(action_type) = action.get("type").and_then(|v| v.as_str()) {
        match action_type {
            "show_main" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            "hide_pill" => {
                let _ = sync_companion_pill(app, false);
            }
            "hide_scratchpad" => {
                let _ = hide_live_scratchpad(app);
            }
            "open_scratchpad" => {
                open_live_scratchpad(app)?;
            }
            _ => {}
        }
    }
    app.emit_to("main", COMPANION_ACTION_EVENT, action)
        .map_err(|e| format!("Failed to forward companion action: {e}"))
}

pub fn hide_all_companion_windows(app: &tauri::AppHandle) {
    for label in [COMPANION_PILL_LABEL, LIVE_SCRATCHPAD_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_position_centers_across_resolutions_and_scale_factors() {
        // 1080p at 1x scale
        assert_eq!(
            compute_top_center_pill_position(0, 0, 1920, 1.0, 420.0, 14.0),
            (750, 14)
        );
        // 4K at 2x scale
        assert_eq!(
            compute_top_center_pill_position(0, 0, 3840, 2.0, 420.0, 14.0),
            (1500, 28)
        );
        // Offset secondary monitor
        assert_eq!(
            compute_top_center_pill_position(1920, 100, 2560, 1.0, 420.0, 14.0),
            (2990, 114)
        );
        // Narrow monitor clamps to monitor origin instead of drifting off-screen left
        assert_eq!(
            compute_top_center_pill_position(50, 20, 300, 1.0, 420.0, 14.0),
            (50, 34)
        );
    }

    #[test]
    fn scratchpad_position_docks_top_right_and_clamps() {
        assert_eq!(
            compute_top_right_scratchpad_position(0, 0, 1920, 1.0, 380.0, 24.0),
            (1516, 24)
        );
        assert_eq!(
            compute_top_right_scratchpad_position(100, 50, 320, 1.0, 380.0, 24.0),
            (100, 74)
        );
    }

    #[test]
    fn identifies_companion_window_labels_and_caches_state() {
        assert!(is_companion_window_label(COMPANION_PILL_LABEL));
        assert!(is_companion_window_label(LIVE_SCRATCHPAD_LABEL));
        assert!(!is_companion_window_label("main"));

        let sample = serde_json::json!({ "recordingState": "recording", "elapsedMs": 12000 });
        store_companion_state(sample.clone());
        assert_eq!(load_companion_state(), Some(sample));
    }

    #[test]
    fn hyprland_pill_geometry_handles_portrait_rotation_scale_and_waybar_reserved() {
        // Landscape 1080p with 32px top Waybar
        let landscape = HyprMonitor {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
            transform: 0,
            reserved: [0, 32, 0, 0],
            focused: true,
        };
        assert_eq!(
            compute_hyprland_pill_geometry(&landscape, 460, 56, 14),
            (730, 46, 460, 56)
        );

        // Portrait 1080x1920 rotated 90° (transform=1) with 40px top bar on secondary monitor
        let portrait = HyprMonitor {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
            transform: 1,
            reserved: [0, 40, 0, 0],
            focused: true,
        };
        assert_eq!(
            compute_hyprland_logical_monitor_size(portrait.width, portrait.height, portrait.scale, portrait.transform),
            (1080, 1920)
        );
        assert_eq!(
            compute_hyprland_pill_geometry(&portrait, 460, 56, 14),
            (1920 + 310, 54, 460, 56)
        );

        // HiDPI 4K at 2x scale
        let hidpi = HyprMonitor {
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
            scale: 2.0,
            transform: 0,
            reserved: [0, 28, 0, 0],
            focused: false,
        };
        assert_eq!(
            compute_hyprland_pill_geometry(&hidpi, 460, 56, 14),
            (730, 42, 460, 56)
        );

        // Narrow monitor clamps pill width
        let narrow = HyprMonitor {
            x: 0,
            y: 0,
            width: 360,
            height: 800,
            scale: 1.0,
            transform: 0,
            reserved: [10, 20, 10, 0],
            focused: true,
        };
        assert_eq!(
            compute_hyprland_pill_geometry(&narrow, 460, 56, 14),
            (10 + 8, 34, 324, 56)
        );

        // Scratchpad docks top-right inside reserved insets
        assert_eq!(
            compute_hyprland_scratchpad_geometry(&portrait, 380, 460, 24),
            (1920 + 1080 - 380 - 24, 40 + 24, 380, 460)
        );
    }

    #[test]
    fn hyprland_float_commands_respect_pin_state_and_comma_syntax() {
        let tiled = HyprClient {
            address: "0xabc123".into(),
            title: COMPANION_PILL_TITLE.into(),
            pid: 42,
            floating: false,
            pinned: false,
            mapped: true,
        };
        assert_eq!(
            build_hyprland_float_commands(&tiled, 730, 46, 460, 56, true, true),
            vec![
                "dispatch setfloating address:0xabc123",
                "dispatch resizewindowpixel exact 460 56,address:0xabc123",
                "dispatch movewindowpixel exact 730 46,address:0xabc123",
                "dispatch pin address:0xabc123",
            ]
        );

        // Already floating & pinned pill skips setfloating and pin (since pin is a toggle!)
        let already_pinned = HyprClient {
            floating: true,
            pinned: true,
            ..tiled.clone()
        };
        assert_eq!(
            build_hyprland_float_commands(&already_pinned, 730, 46, 460, 56, true, true),
            vec![
                "dispatch resizewindowpixel exact 460 56,address:0xabc123",
                "dispatch movewindowpixel exact 730 46,address:0xabc123",
            ]
        );

        // Existing floating scratchpad without force_reposition preserves user move/resize
        let moved_scratchpad = HyprClient {
            title: LIVE_SCRATCHPAD_TITLE.into(),
            floating: true,
            pinned: false,
            ..tiled
        };
        assert!(build_hyprland_float_commands(&moved_scratchpad, 100, 100, 380, 460, false, false).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn hyprland_ipc_roundtrip_over_mock_unix_socket() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        use std::sync::{Arc, Mutex};

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join(".socket.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let received_srv = Arc::clone(&received);

        let server = std::thread::spawn(move || {
            for stream in listener.incoming().take(6).flatten() {
                let mut stream = stream;
                let mut req = String::new();
                let _ = stream.read_to_string(&mut req);
                received_srv.lock().unwrap().push(req.clone());
                let resp = match req.as_str() {
                    "j/clients" => serde_json::json!([
                        {
                            "address": "0xdeadbeef",
                            "title": "Voice Harness Pill",
                            "pid": 1234,
                            "floating": false,
                            "pinned": false,
                            "mapped": true
                        }
                    ])
                    .to_string(),
                    "j/monitors" => serde_json::json!([
                        {
                            "x": 0,
                            "y": 0,
                            "width": 1080,
                            "height": 1920,
                            "scale": 1.0,
                            "transform": 0,
                            "reserved": [0, 36, 0, 0],
                            "focused": true
                        }
                    ])
                    .to_string(),
                    _ => "ok".to_string(),
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        assert!(place_companion_window_on_hyprland_socket(
            &sock_path,
            1234,
            COMPANION_PILL_TITLE,
            460,
            56,
            true,
            true,
        ));
        server.join().unwrap();

        assert_eq!(
            *received.lock().unwrap(),
            vec![
                "j/clients",
                "j/monitors",
                "dispatch setfloating address:0xdeadbeef",
                "dispatch resizewindowpixel exact 460 56,address:0xdeadbeef",
                "dispatch movewindowpixel exact 310 50,address:0xdeadbeef",
                "dispatch pin address:0xdeadbeef",
            ]
        );
    }
}
