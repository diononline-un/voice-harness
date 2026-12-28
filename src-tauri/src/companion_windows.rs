//! Native Tauri v2 secondary windows for the Contextual Companion Pill and detachable Live Scratchpad.

use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

pub const COMPANION_PILL_LABEL: &str = "companion-pill";
pub const LIVE_SCRATCHPAD_LABEL: &str = "live-scratchpad";
pub const COMPANION_STATE_EVENT: &str = "vh://companion-state";
pub const COMPANION_ACTION_EVENT: &str = "vh://companion-action";

const PILL_WIDTH_LOGICAL: f64 = 420.0;
const PILL_HEIGHT_LOGICAL: f64 = 56.0;
const PILL_TOP_MARGIN_LOGICAL: f64 = 14.0;
const SCRATCHPAD_WIDTH_LOGICAL: f64 = 380.0;
const SCRATCHPAD_HEIGHT_LOGICAL: f64 = 460.0;
const SCRATCHPAD_MIN_WIDTH_LOGICAL: f64 = 300.0;
const SCRATCHPAD_MIN_HEIGHT_LOGICAL: f64 = 320.0;
const SCRATCHPAD_MARGIN_LOGICAL: f64 = 24.0;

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
        .title("Voice Harness Pill")
        .inner_size(PILL_WIDTH_LOGICAL, PILL_HEIGHT_LOGICAL)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create companion pill window: {e}"))?
    };

    position_pill_top_center(app, &win);
    let _ = win.show();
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
        .title("Voice Harness — Live Scratchpad")
        .inner_size(SCRATCHPAD_WIDTH_LOGICAL, SCRATCHPAD_HEIGHT_LOGICAL)
        .min_inner_size(SCRATCHPAD_MIN_WIDTH_LOGICAL, SCRATCHPAD_MIN_HEIGHT_LOGICAL)
        .resizable(true)
        .decorations(false)
        .transparent(true)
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
}
