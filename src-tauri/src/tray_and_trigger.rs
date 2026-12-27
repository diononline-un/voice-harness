//! Wayland-native system tray, Unix control socket CLI forwarding, and SIGUSR2 trigger.

use std::env;
use std::path::PathBuf;
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

#[cfg(unix)]
use std::{
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

pub const GLOBAL_DICTATE_TOGGLE_EVENT: &str = "vh://global-dictate-toggle";
pub const GLOBAL_RECORDING_TOGGLE_EVENT: &str = "vh://global-recording-toggle";
pub const GLOBAL_RECORDING_CANCEL_EVENT: &str = "vh://global-recording-cancel";
pub const TRAY_ID: &str = "vh-main-tray";

#[cfg(unix)]
static SOCKET_OWNED: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static SIGUSR2_FLAG: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static SIGUSR2_INSTALLED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliControlCommand {
    ToggleDictate,
    ToggleRecording,
    Cancel,
    Show,
}

impl CliControlCommand {
    fn wire_command(self) -> &'static str {
        match self {
            Self::ToggleDictate => "toggle_dictate",
            Self::ToggleRecording => "toggle_recording",
            Self::Cancel => "cancel",
            Self::Show => "show",
        }
    }

    fn parse_wire_command(raw: &str) -> Option<Self> {
        match raw.trim() {
            "toggle_dictate" => Some(Self::ToggleDictate),
            "toggle_recording" => Some(Self::ToggleRecording),
            "cancel" => Some(Self::Cancel),
            "show" => Some(Self::Show),
            _ => None,
        }
    }
}

pub fn parse_cli_control_command(args: &[String]) -> Option<CliControlCommand> {
    args.iter().find_map(|arg| match arg.as_str() {
        "--toggle-dictate" => Some(CliControlCommand::ToggleDictate),
        "--toggle-recording" => Some(CliControlCommand::ToggleRecording),
        "--cancel" => Some(CliControlCommand::Cancel),
        "--show" => Some(CliControlCommand::Show),
        _ => None,
    })
}

pub fn has_start_hidden_flag(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--start-hidden")
}

pub fn control_socket_path() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("voice-harness.ctl.sock");
        }
    }
    #[cfg(unix)]
    {
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/voice-harness-{uid}.ctl.sock"))
    }
    #[cfg(not(unix))]
    {
        env::temp_dir().join("voice-harness.ctl.sock")
    }
}

#[cfg(unix)]
fn forward_command_to_socket(path: &Path, cmd: CliControlCommand) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let timeout = Some(Duration::from_millis(250));
    let _ = stream.set_write_timeout(timeout);
    let _ = stream.set_read_timeout(timeout);
    let payload = format!("{}\n", cmd.wire_command());
    stream.write_all(payload.as_bytes()).is_ok() && stream.flush().is_ok()
}

pub fn try_forward_cli_command(args: &[String]) -> bool {
    #[cfg(unix)]
    {
        parse_cli_control_command(args)
            .is_some_and(|cmd| forward_command_to_socket(&control_socket_path(), cmd))
    }
    #[cfg(not(unix))]
    {
        let _ = args;
        false
    }
}

#[cfg(unix)]
fn bind_control_socket(path: &Path) -> std::io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(std::io::Error::new(
                ErrorKind::AddrInUse,
                "control socket already active",
            ));
        }
        let _ = std::fs::remove_file(path);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

#[cfg(unix)]
fn read_control_command(stream: UnixStream) -> Option<CliControlCommand> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let mut line = String::new();
    let mut reader = BufReader::new(stream.take(256));
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    CliControlCommand::parse_wire_command(&line)
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn toggle_or_show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false) {
            let _ = win.hide();
        } else {
            show_main_window(app);
        }
    }
}

pub fn start_control_socket_listener(app: tauri::AppHandle) {
    #[cfg(unix)]
    {
        let path = control_socket_path();
        let Ok(listener) = bind_control_socket(&path) else {
            return;
        };
        SOCKET_OWNED.store(true, Ordering::Release);
        let _ = std::thread::Builder::new()
            .name("vh-ctl-sock".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    match read_control_command(stream) {
                        Some(CliControlCommand::ToggleDictate) => {
                            let _ = app.emit(GLOBAL_DICTATE_TOGGLE_EVENT, ());
                        }
                        Some(CliControlCommand::ToggleRecording) => {
                            let _ = app.emit(GLOBAL_RECORDING_TOGGLE_EVENT, ());
                        }
                        Some(CliControlCommand::Cancel) => {
                            let _ = app.emit(GLOBAL_RECORDING_CANCEL_EVENT, ());
                        }
                        Some(CliControlCommand::Show) => show_main_window(&app),
                        None => {}
                    }
                }
            });
    }
    #[cfg(not(unix))]
    let _ = app;
}

pub fn cleanup_control_socket() {
    #[cfg(unix)]
    if SOCKET_OWNED.swap(false, Ordering::AcqRel) {
        let _ = std::fs::remove_file(control_socket_path());
    }
}

#[cfg(unix)]
extern "C" fn handle_sigusr2(_sig: libc::c_int) {
    SIGUSR2_FLAG.store(true, Ordering::Release);
}

/// Registers ONLY `SIGUSR2` (never `SIGUSR1`, which WebKitGTK's JavaScriptCore GC uses).
pub fn install_sigusr2_trigger(app: tauri::AppHandle) {
    #[cfg(unix)]
    {
        if SIGUSR2_INSTALLED.swap(true, Ordering::AcqRel) {
            return;
        }
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = handle_sigusr2 as *const () as libc::sighandler_t;
            sa.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(libc::SIGUSR2, &sa, std::ptr::null_mut());
        }
        let _ = std::thread::Builder::new()
            .name("vh-sigusr2".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(40));
                if SIGUSR2_FLAG.swap(false, Ordering::AcqRel) {
                    let _ = app.emit(GLOBAL_DICTATE_TOGGLE_EVENT, ());
                }
            });
    }
    #[cfg(not(unix))]
    let _ = app;
}

pub fn tray_tooltip_for_state(state: &str) -> &'static str {
    match state {
        "recording" => "Voice Harness — Recording…",
        "paused" => "Voice Harness — Paused",
        "transcribing" => "Voice Harness — Transcribing…",
        _ => "Voice Harness — Idle",
    }
}

pub fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show", "Show Voice Harness")
        .text("toggle_dictate", "Toggle Dictate")
        .separator()
        .text("quit", "Quit")
        .build()?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(tray_tooltip_for_state("idle"))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "toggle_dictate" => {
                let _ = app.emit(GLOBAL_DICTATE_TOGGLE_EVENT, ());
            }
            "quit" => {
                cleanup_control_socket();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_or_show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

pub fn update_tray_recording_state(app: &tauri::AppHandle, state: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tray_tooltip_for_state(state)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cli_control_command_handles_all_flags() {
        assert_eq!(
            parse_cli_control_command(&["voice-harness".into(), "--toggle-dictate".into()]),
            Some(CliControlCommand::ToggleDictate)
        );
        assert_eq!(
            parse_cli_control_command(&["--toggle-recording".into()]),
            Some(CliControlCommand::ToggleRecording)
        );
        assert_eq!(
            parse_cli_control_command(&["voice-harness".into(), "--cancel".into()]),
            Some(CliControlCommand::Cancel)
        );
        assert_eq!(
            parse_cli_control_command(&["--show".into()]),
            Some(CliControlCommand::Show)
        );
        assert_eq!(
            parse_cli_control_command(&["voice-harness".into(), "--start-hidden".into()]),
            None
        );
        assert!(has_start_hidden_flag(&["voice-harness".into(), "--start-hidden".into()]));
        assert!(!has_start_hidden_flag(&["voice-harness".into()]));
        assert_eq!(tray_tooltip_for_state("recording"), "Voice Harness — Recording…");
        assert_eq!(tray_tooltip_for_state("paused"), "Voice Harness — Paused");
        assert_eq!(tray_tooltip_for_state("transcribing"), "Voice Harness — Transcribing…");
        assert_eq!(tray_tooltip_for_state("idle"), "Voice Harness — Idle");
    }

    #[cfg(unix)]
    #[test]
    fn control_socket_roundtrip_delivers_command_over_unix_socket() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock_path = dir.path().join("test.ctl.sock");
        assert!(!forward_command_to_socket(&sock_path, CliControlCommand::ToggleDictate));

        let listener = bind_control_socket(&sock_path).unwrap();
        let mode = std::fs::metadata(&sock_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let server = std::thread::spawn(move || {
            listener
                .incoming()
                .take(2)
                .flatten()
                .filter_map(read_control_command)
                .collect::<Vec<_>>()
        });

        assert!(forward_command_to_socket(&sock_path, CliControlCommand::ToggleDictate));
        assert!(forward_command_to_socket(&sock_path, CliControlCommand::Show));
        assert_eq!(
            server.join().unwrap(),
            vec![CliControlCommand::ToggleDictate, CliControlCommand::Show]
        );
    }
}
