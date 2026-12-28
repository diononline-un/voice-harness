//! Linux/Wayland DE+EN safe Clipboard-Preserve + Paste keystroke injector.
//!
//! Inspired by `handy.computer`'s Linux paste pipeline:
//! - Serializes `save -> write -> wait(60ms) -> paste -> wait(180ms) -> restore` via `PASTE_LOCK`.
//! - Always invokes `wl-copy` with `stdout(Stdio::null())` and `stderr(Stdio::null())` so its
//!   background selection daemon never hangs waiting on inherited pipes.
//! - Uses a compositor-aware chain (`wtype` on wlroots -> `dotool` -> `ydotool` with UID socket
//!   verification and v0.x/v1.x syntax auto-probe -> graceful `clipboard_only` fallback).

use serde::{Deserialize, Serialize};
use std::env;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

const PASTE_PRE_DELAY_MS: u64 = 60;
const PASTE_POST_DELAY_MS: u64 = 180;

static PASTE_LOCK: Mutex<()> = Mutex::new(());
static YDOTOOL_IS_V1: OnceLock<bool> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteShortcutStyle {
    #[default]
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
}

impl PasteShortcutStyle {
    pub fn from_pref(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ctrl_shift_v" | "ctrl+shift+v" => Self::CtrlShiftV,
            "shift_insert" | "shift+insert" => Self::ShiftInsert,
            _ => Self::CtrlV,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CtrlV => "ctrl_v",
            Self::CtrlShiftV => "ctrl_shift_v",
            Self::ShiftInsert => "shift_insert",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationPasteResult {
    pub pasted: bool,
    pub method: String,
    pub clipboard_restored: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SavedClipboard {
    Text(String),
    Empty,
    Unavailable,
}

/// Ensures the user's previous clipboard contents are restored on drop unless explicitly
/// disarmed (e.g., when intentionally leaving dictated text on the clipboard for `clipboard_only`).
struct ClipboardRestoreGuard {
    saved_regular: SavedClipboard,
    saved_primary: Option<SavedClipboard>,
    armed: bool,
}

impl ClipboardRestoreGuard {
    fn restore_now(mut self) -> bool {
        self.armed = false;
        self.perform_restore()
    }

    fn disarm(mut self) {
        self.armed = false;
    }

    fn perform_restore(&self) -> bool {
        let regular_ok = restore_wayland_clipboard(&self.saved_regular, false);
        let primary_ok = match &self.saved_primary {
            Some(saved) => restore_wayland_clipboard(saved, true),
            None => true,
        };
        regular_ok && primary_ok
    }
}

impl Drop for ClipboardRestoreGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.perform_restore();
        }
    }
}

/// Detects whether `ydotool key --help` belongs to v1.x (numeric `keycode:state` syntax)
/// versus v0.x (symbolic `ctrl+v` syntax), scanning BOTH stdout and stderr.
pub fn detect_ydotool_v1_from_help(stdout: &str, stderr: &str) -> bool {
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    combined.contains("<keycode>:<pressed>")
        || combined.contains("keycode:state")
        || combined.contains("input-event-codes")
        || combined.contains("1:1 1:0")
        || combined.contains("key_esc")
        || combined.contains("keycodes")
}

pub fn build_wtype_args(style: PasteShortcutStyle) -> Vec<&'static str> {
    match style {
        PasteShortcutStyle::CtrlV => vec!["-M", "ctrl", "-k", "v", "-m", "ctrl"],
        PasteShortcutStyle::CtrlShiftV => {
            vec!["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"]
        }
        PasteShortcutStyle::ShiftInsert => vec!["-M", "shift", "-k", "Insert", "-m", "shift"],
    }
}

pub fn build_ydotool_args(style: PasteShortcutStyle, is_v1: bool) -> Vec<&'static str> {
    if is_v1 {
        match style {
            PasteShortcutStyle::CtrlV => vec!["key", "29:1", "47:1", "47:0", "29:0"],
            PasteShortcutStyle::CtrlShiftV => {
                vec!["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
            }
            PasteShortcutStyle::ShiftInsert => vec!["key", "42:1", "110:1", "110:0", "42:0"],
        }
    } else {
        match style {
            PasteShortcutStyle::CtrlV => vec!["key", "ctrl+v"],
            PasteShortcutStyle::CtrlShiftV => vec!["key", "ctrl+shift+v"],
            PasteShortcutStyle::ShiftInsert => vec!["key", "shift+Insert"],
        }
    }
}

fn build_dotool_script(style: PasteShortcutStyle) -> &'static str {
    match style {
        PasteShortcutStyle::CtrlV => "key ctrl+v\n",
        PasteShortcutStyle::CtrlShiftV => "key ctrl+shift+v\n",
        PasteShortcutStyle::ShiftInsert => "key shift+insert\n",
    }
}

fn is_gnome_or_kde_desktop() -> bool {
    let desktop = format!(
        "{}:{}",
        env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        env::var("XDG_SESSION_DESKTOP").unwrap_or_default()
    )
    .to_ascii_lowercase();
    desktop.contains("gnome") || desktop.contains("kde") || desktop.contains("plasma")
}

fn read_wayland_clipboard(primary: bool) -> SavedClipboard {
    let mut cmd = Command::new("wl-paste");
    if primary {
        cmd.arg("--primary");
    }
    cmd.arg("--no-newline").stdin(Stdio::null());
    match cmd.output() {
        Ok(out) if out.status.success() => {
            SavedClipboard::Text(String::from_utf8_lossy(&out.stdout).into_owned())
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
            if err.contains("nothing is copied") || err.contains("no selection") {
                SavedClipboard::Empty
            } else {
                SavedClipboard::Unavailable
            }
        }
        Err(_) => SavedClipboard::Unavailable,
    }
}

/// Writes UTF-8 text to Wayland clipboard via `wl-copy`, closing stdout/stderr (`Stdio::null()`)
/// so the forked selection owner never hangs waiting on inherited pipe file descriptors.
fn write_wayland_clipboard(text: &str, primary: bool) -> Result<(), String> {
    let mut cmd = Command::new("wl-copy");
    if primary {
        cmd.arg("--primary");
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch wl-copy: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to wl-copy stdin: {e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for wl-copy: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("wl-copy exited with status {status}"))
    }
}

fn clear_wayland_clipboard(primary: bool) -> bool {
    let mut cmd = Command::new("wl-copy");
    if primary {
        cmd.arg("--primary");
    }
    cmd.arg("--clear")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success()).unwrap_or(false)
}

fn restore_wayland_clipboard(saved: &SavedClipboard, primary: bool) -> bool {
    match saved {
        SavedClipboard::Text(prev) => write_wayland_clipboard(prev, primary).is_ok(),
        SavedClipboard::Empty => clear_wayland_clipboard(primary),
        SavedClipboard::Unavailable => false,
    }
}

#[cfg(unix)]
fn current_process_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

#[cfg(unix)]
fn is_trusted_socket_path(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let uid = meta.uid();
    if uid == 0 {
        return true;
    }
    current_process_uid().is_some_and(|cur| uid == cur)
}

#[cfg(not(unix))]
fn is_trusted_socket_path(path: &Path) -> bool {
    path.exists()
}

fn discover_ydotool_socket() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("YDOTOOL_SOCKET") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if is_trusted_socket_path(&p) {
                return Some(p);
            }
        }
    }

    let mut candidates = Vec::with_capacity(3);
    if let Ok(runtime_dir) = env::var("XDG_RUNTIME_DIR") {
        if !runtime_dir.trim().is_empty() {
            candidates.push(PathBuf::from(runtime_dir).join(".ydotool_socket"));
        }
    }
    candidates.push(PathBuf::from("/tmp/.ydotool_socket"));
    candidates.push(PathBuf::from("/run/ydotoold/socket"));

    candidates.into_iter().find(|p| is_trusted_socket_path(p))
}

fn probe_ydotool_is_v1() -> bool {
    *YDOTOOL_IS_V1.get_or_init(|| {
        Command::new("ydotool")
            .args(["key", "--help"])
            .stdin(Stdio::null())
            .output()
            .map(|out| {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                detect_ydotool_v1_from_help(&stdout, &stderr)
            })
            .unwrap_or(true)
    })
}

fn try_paste_wtype(style: PasteShortcutStyle) -> bool {
    Command::new("wtype")
        .args(build_wtype_args(style))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success()).unwrap_or(false)
}

fn try_paste_dotool(style: PasteShortcutStyle) -> bool {
    let Ok(mut child) = Command::new("dotool")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin
            .write_all(build_dotool_script(style).as_bytes())
            .is_err()
        {
            return false;
        }
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn try_paste_ydotool(style: PasteShortcutStyle) -> bool {
    let is_v1 = probe_ydotool_is_v1();
    let mut cmd = Command::new("ydotool");
    if let Some(sock) = discover_ydotool_socket() {
        cmd.env("YDOTOOL_SOCKET", sock);
    }
    cmd.args(build_ydotool_args(style, is_v1))
        .stdin(Stdio::null());

    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    // ydotool can print daemon connection notices to stdout even with exit code 0.
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .to_ascii_lowercase();
    !(combined.contains("unavailable")
        || combined.contains("failed to connect")
        || combined.contains("cannot connect")
        || combined.contains("permission denied")
        || combined.contains("error:"))
}

/// Copies `text` to the Wayland clipboard, sends a compositor-appropriate paste shortcut
/// (`wtype` on wlroots -> `dotool` -> `ydotool`), and restores the previous clipboard.
/// If no paste backend is available, leaves `text` on the clipboard (`clipboard_only`).
pub fn paste_dictated_text(text: &str, style: PasteShortcutStyle) -> DictationPasteResult {
    if text.is_empty() {
        return DictationPasteResult {
            pasted: false,
            method: "noop".to_string(),
            clipboard_restored: true,
            message: "Nothing to paste".to_string(),
        };
    }

    #[cfg(target_os = "macos")]
    {
        let _guard = PASTE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = Command::new("pbpaste")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let copied = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                if let Some(mut stdin) = c.stdin.take() {
                    stdin.write_all(text.as_bytes())?;
                }
                c.wait()
            })
            .map(|s| s.success())
            .unwrap_or(false);
        if !copied {
            return DictationPasteResult {
                pasted: false,
                method: "clipboard_only".to_string(),
                clipboard_restored: false,
                message: "Could not access macOS clipboard".to_string(),
            };
        }
        thread::sleep(Duration::from_millis(PASTE_PRE_DELAY_MS));
        let script = match style {
            PasteShortcutStyle::CtrlShiftV => {
                r#"tell application "System Events" to keystroke "v" using {command down, shift down}"#
            }
            _ => r#"tell application "System Events" to keystroke "v" using {command down}"#,
        };
        let pasted = Command::new("osascript")
            .args(["-e", script])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        thread::sleep(Duration::from_millis(PASTE_POST_DELAY_MS));
        let restored = if let Some(prev) = saved {
            Command::new("pbcopy")
                .stdin(Stdio::piped())
                .spawn()
                .and_then(|mut c| {
                    if let Some(mut stdin) = c.stdin.take() {
                        stdin.write_all(prev.as_bytes())?;
                    }
                    c.wait()
                })
                .map(|s| s.success())
                .unwrap_or(false)
        } else {
            false
        };
        return DictationPasteResult {
            pasted,
            method: if pasted { "osascript" } else { "clipboard_only" }.to_string(),
            clipboard_restored: pasted && restored,
            message: if pasted {
                "Pasted via Cmd+V".to_string()
            } else {
                "Copied to clipboard — press Cmd+V to paste".to_string()
            },
        };
    }

    #[cfg(target_os = "windows")]
    {
        let _guard = PASTE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Clipboard -Raw"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let set_ok = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Set-Clipboard -Value ([Console]::In.ReadToEnd())"])
            .stdin(Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                if let Some(mut stdin) = c.stdin.take() {
                    stdin.write_all(text.as_bytes())?;
                }
                c.wait()
            })
            .map(|s| s.success())
            .unwrap_or(false);
        if !set_ok {
            return DictationPasteResult {
                pasted: false,
                method: "clipboard_only".to_string(),
                clipboard_restored: false,
                message: "Could not access Windows clipboard".to_string(),
            };
        }
        thread::sleep(Duration::from_millis(PASTE_PRE_DELAY_MS));
        let keys = match style {
            PasteShortcutStyle::CtrlShiftV => "^+v",
            PasteShortcutStyle::ShiftInsert => "+{INSERT}",
            PasteShortcutStyle::CtrlV => "^v",
        };
        let ps = format!("Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('{keys}')");
        let pasted = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        thread::sleep(Duration::from_millis(PASTE_POST_DELAY_MS));
        let restored = if pasted {
            if let Some(prev) = saved {
                Command::new("powershell")
                    .args(["-NoProfile", "-Command", "Set-Clipboard -Value ([Console]::In.ReadToEnd())"])
                    .stdin(Stdio::piped())
                    .spawn()
                    .and_then(|mut c| {
                        if let Some(mut stdin) = c.stdin.take() {
                            stdin.write_all(prev.as_bytes())?;
                        }
                        c.wait()
                    })
                    .map(|s| s.success())
                    .unwrap_or(false)
            } else {
                false
            }
        } else {
            false
        };
        return DictationPasteResult {
            pasted,
            method: if pasted { "sendkeys" } else { "clipboard_only" }.to_string(),
            clipboard_restored: restored,
            message: if pasted {
                "Pasted via Ctrl+V".to_string()
            } else {
                "Copied to clipboard — press Ctrl+V to paste".to_string()
            },
        };
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _guard = PASTE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let touch_primary = style == PasteShortcutStyle::ShiftInsert;

        let saved_regular = read_wayland_clipboard(false);
        let saved_primary = if touch_primary {
            Some(read_wayland_clipboard(true))
        } else {
            None
        };

        if let Err(err) = write_wayland_clipboard(text, false) {
            return DictationPasteResult {
                pasted: false,
                method: "unavailable".to_string(),
                clipboard_restored: true,
                message: format!("Clipboard unavailable ({err})"),
            };
        }

        // RAII guard ensures original clipboard is restored on any unwind/panic.
        let restore_guard = ClipboardRestoreGuard {
            saved_regular,
            saved_primary,
            armed: true,
        };

        if touch_primary {
            let _ = write_wayland_clipboard(text, true);
        }

        thread::sleep(Duration::from_millis(PASTE_PRE_DELAY_MS));

        let pasted_method = if !is_gnome_or_kde_desktop() && try_paste_wtype(style) {
            Some("wtype")
        } else if try_paste_dotool(style) {
            Some("dotool")
        } else if try_paste_ydotool(style) {
            Some("ydotool")
        } else {
            None
        };

        if let Some(method) = pasted_method {
            thread::sleep(Duration::from_millis(PASTE_POST_DELAY_MS));
            let clipboard_restored = restore_guard.restore_now();
            DictationPasteResult {
                pasted: true,
                method: method.to_string(),
                clipboard_restored,
                message: format!("Pasted via {method}"),
            }
        } else {
            // Leave dictated text on the clipboard so the user can press Ctrl+V immediately.
            restore_guard.disarm();
            DictationPasteResult {
                pasted: false,
                method: "clipboard_only".to_string(),
                clipboard_restored: false,
                message: "Copied to clipboard — press Ctrl+V to paste".to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_ydotool_v1_vs_v0_from_stdout_and_stderr() {
        assert!(detect_ydotool_v1_from_help(
            "Usage: ydotool key [OPTION]... <keycode>:<pressed>...",
            ""
        ));
        assert!(detect_ydotool_v1_from_help(
            "",
            "Specify Linux input-event-codes keycodes like 1:1 1:0"
        ));
        assert!(!detect_ydotool_v1_from_help(
            "Usage: ydotool key [OPTION]... <key>...\nExample: ydotool key ctrl+v",
            ""
        ));
    }

    #[test]
    fn builds_wtype_args_for_all_shortcut_styles() {
        assert_eq!(
            build_wtype_args(PasteShortcutStyle::CtrlV),
            vec!["-M", "ctrl", "-k", "v", "-m", "ctrl"]
        );
        assert_eq!(
            build_wtype_args(PasteShortcutStyle::CtrlShiftV),
            vec!["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"]
        );
        assert_eq!(
            build_wtype_args(PasteShortcutStyle::ShiftInsert),
            vec!["-M", "shift", "-k", "Insert", "-m", "shift"]
        );
    }

    #[test]
    fn builds_ydotool_args_for_v1_and_v0() {
        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::CtrlV, true),
            vec!["key", "29:1", "47:1", "47:0", "29:0"]
        );
        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::CtrlShiftV, true),
            vec!["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
        );
        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::ShiftInsert, true),
            vec!["key", "42:1", "110:1", "110:0", "42:0"]
        );

        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::CtrlV, false),
            vec!["key", "ctrl+v"]
        );
        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::CtrlShiftV, false),
            vec!["key", "ctrl+shift+v"]
        );
        assert_eq!(
            build_ydotool_args(PasteShortcutStyle::ShiftInsert, false),
            vec!["key", "shift+Insert"]
        );
    }

    #[test]
    fn parses_shortcut_style_pref_with_safe_default() {
        assert_eq!(
            PasteShortcutStyle::from_pref("ctrl_shift_v"),
            PasteShortcutStyle::CtrlShiftV
        );
        assert_eq!(
            PasteShortcutStyle::from_pref("shift_insert"),
            PasteShortcutStyle::ShiftInsert
        );
        assert_eq!(
            PasteShortcutStyle::from_pref("unknown"),
            PasteShortcutStyle::CtrlV
        );
    }
}
