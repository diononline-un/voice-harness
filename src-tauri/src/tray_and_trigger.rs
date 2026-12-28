//! Wayland-native system tray, Unix control socket CLI forwarding, and SIGUSR2 trigger.

use std::env;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

#[cfg(unix)]
use std::{
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        io::AsRawFd,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    time::Duration,
};
#[cfg(not(unix))]
use std::time::Duration;

pub const GLOBAL_DICTATE_TOGGLE_EVENT: &str = "vh://global-dictate-toggle";
pub const GLOBAL_RECORDING_TOGGLE_EVENT: &str = "vh://global-recording-toggle";
pub const GLOBAL_RECORDING_CANCEL_EVENT: &str = "vh://global-recording-cancel";
pub const TRAY_ID: &str = "vh-main-tray";

const TRAY_BRAND_ICON: tauri::image::Image<'static> =
    tauri::include_image!("icons/128x128.png");

static MINIMIZE_TO_TRAY_ON_CLOSE: AtomicBool = AtomicBool::new(true);
static QUITTING_APP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
static SOCKET_OWNED: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static SIGUSR2_FLAG: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static SIGUSR2_INSTALLED: AtomicBool = AtomicBool::new(false);

pub fn set_minimize_to_tray_on_close(enabled: bool) {
    MINIMIZE_TO_TRAY_ON_CLOSE.store(enabled, Ordering::Release);
}

pub fn should_hide_on_window_close() -> bool {
    MINIMIZE_TO_TRAY_ON_CLOSE.load(Ordering::Acquire) && !QUITTING_APP.load(Ordering::Acquire)
}

pub fn mark_app_quitting() {
    QUITTING_APP.store(true, Ordering::Release);
}

pub fn is_app_quitting() -> bool {
    QUITTING_APP.load(Ordering::Acquire)
}

pub fn render_linux_autostart_desktop_entry(exec_path: &str) -> String {
    let trimmed = exec_path.trim();
    let exec_token = if trimmed.is_empty() {
        "voice-harness".to_string()
    } else if trimmed.chars().any(|c| c.is_whitespace() || c == '"') {
        let escaped = trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        trimmed.to_string()
    };
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Voice Harness\n\
         Comment=Local-first AI voice capture, transcription, and archive\n\
         Exec={exec_token} --start-hidden\n\
         Icon=voice-harness\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Utility;\n\
         StartupNotify=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

pub fn render_macos_launch_agent_plist(exec_path: &str) -> String {
    let trimmed = if exec_path.trim().is_empty() {
        "/Applications/Voice Harness.app/Contents/MacOS/voice-harness"
    } else {
        exec_path.trim()
    };
    let esc = trimmed
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key><string>io.voiceharness.desktop</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{esc}</string>\n\
             <string>--start-hidden</string>\n\
           </array>\n\
           <key>RunAtLoad</key><true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

pub fn build_windows_autostart_reg_args(exec_path: &str) -> Vec<String> {
    let trimmed = if exec_path.trim().is_empty() {
        "voice-harness.exe"
    } else {
        exec_path.trim()
    };
    vec![
        "add".to_string(),
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run".to_string(),
        "/v".to_string(),
        "VoiceHarness".to_string(),
        "/t".to_string(),
        "REG_SZ".to_string(),
        "/d".to_string(),
        format!("\"{trimmed}\" --start-hidden"),
        "/f".to_string(),
    ]
}

pub fn windows_control_pipe_name() -> &'static str {
    r"\\.\pipe\voice-harness-ctl"
}

#[cfg(any(target_os = "linux", test))]
fn resolve_linux_autostart_entry_path(
    xdg_config_home: Option<&str>,
    home_dir: Option<&str>,
) -> Result<PathBuf, String> {
    let config_root = xdg_config_home
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home_dir
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .ok_or_else(|| "Neither XDG_CONFIG_HOME nor HOME is set".to_string())?;
    Ok(config_root.join("autostart").join("voice-harness.desktop"))
}

pub fn sync_linux_login_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let xdg_cfg = env::var("XDG_CONFIG_HOME").ok();
        let home = env::var("HOME").ok();
        let desktop_path =
            resolve_linux_autostart_entry_path(xdg_cfg.as_deref(), home.as_deref())?;

        if enabled {
            let exec_path = env::var("APPIMAGE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    env::current_exe()
                        .ok()
                        .map(|p| p.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| "voice-harness".to_string());
            if let Some(parent) = desktop_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create autostart directory: {e}"))?;
            }
            let content = render_linux_autostart_desktop_entry(&exec_path);
            std::fs::write(&desktop_path, content)
                .map_err(|e| format!("Failed to write autostart desktop entry: {e}"))?;
        } else if let Err(e) = std::fs::remove_file(&desktop_path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("Failed to remove autostart desktop entry: {e}"));
            }
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let home = env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
        let plist_path = PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("io.voiceharness.desktop.plist");
        if enabled {
            let exec_path = env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(parent) = plist_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create LaunchAgents dir: {e}"))?;
            }
            std::fs::write(&plist_path, render_macos_launch_agent_plist(&exec_path))
                .map_err(|e| format!("Failed to write LaunchAgent plist: {e}"))?;
        } else if let Err(e) = std::fs::remove_file(&plist_path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("Failed to remove LaunchAgent plist: {e}"));
            }
        }
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        if enabled {
            let exec_path = env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let _ = std::process::Command::new("reg")
                .args(build_windows_autostart_reg_args(&exec_path))
                .output();
        } else {
            let _ = std::process::Command::new("reg")
                .args([
                    "delete",
                    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                    "/v",
                    "VoiceHarness",
                    "/f",
                ])
                .output();
        }
        return Ok(());
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        Ok(())
    }
}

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
    #[cfg(target_os = "macos")]
    {
        if let Ok(tmp) = env::var("TMPDIR") {
            let trimmed = tmp.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("voice-harness.ctl.sock");
            }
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

pub fn instance_lock_path() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("voice-harness.instance.lock");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(tmp) = env::var("TMPDIR") {
            let trimmed = tmp.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("voice-harness.instance.lock");
            }
        }
    }
    #[cfg(unix)]
    {
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/voice-harness-{uid}.instance.lock"))
    }
    #[cfg(not(unix))]
    {
        env::temp_dir().join("voice-harness.instance.lock")
    }
}

#[cfg(unix)]
struct SingleInstanceGuard {
    _file: std::fs::File,
}

#[cfg(unix)]
fn try_acquire_instance_lock_at(path: &Path) -> Option<SingleInstanceGuard> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .ok()?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    // SAFETY: Valid open file descriptor held inside SingleInstanceGuard; non-blocking flock.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return None;
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    let _ = file.flush();
    Some(SingleInstanceGuard { _file: file })
}

#[cfg(target_os = "windows")]
struct SingleInstanceGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(target_os = "windows")]
unsafe impl Send for SingleInstanceGuard {}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null()
            && self.handle != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
        {
            // SAFETY: Valid mutex handle owned exclusively by this guard.
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn try_acquire_instance_lock() -> Option<SingleInstanceGuard> {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name_w: Vec<u16> = "Local\\VoiceHarnessSingleInstance\0".encode_utf16().collect();
    // SAFETY: Valid NUL-terminated UTF-16 mutex name.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name_w.as_ptr()) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }
    Some(SingleInstanceGuard { handle })
}

#[cfg(unix)]
fn try_acquire_instance_lock() -> Option<SingleInstanceGuard> {
    try_acquire_instance_lock_at(&instance_lock_path())
}

#[cfg(not(any(unix, target_os = "windows")))]
struct SingleInstanceGuard;

#[cfg(not(any(unix, target_os = "windows")))]
fn try_acquire_instance_lock() -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

static INSTANCE_GUARD: OnceLock<Mutex<Option<SingleInstanceGuard>>> = OnceLock::new();

fn instance_guard_slot() -> &'static Mutex<Option<SingleInstanceGuard>> {
    INSTANCE_GUARD.get_or_init(|| Mutex::new(None))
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

pub fn forward_command_to_running_instance(cmd: CliControlCommand) -> bool {
    #[cfg(unix)]
    {
        forward_command_to_socket(&control_socket_path(), cmd)
    }
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        let Ok(mut pipe) = std::fs::OpenOptions::new()
            .write(true)
            .open(windows_control_pipe_name())
        else {
            return false;
        };
        let payload = format!("{}\n", cmd.wire_command());
        pipe.write_all(payload.as_bytes()).is_ok() && pipe.flush().is_ok()
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = cmd;
        false
    }
}

fn forward_command_with_retry(cmd: CliControlCommand, attempts: usize, delay: Duration) -> bool {
    for attempt in 0..attempts {
        if forward_command_to_running_instance(cmd) {
            return true;
        }
        if attempt + 1 < attempts {
            std::thread::sleep(delay);
        }
    }
    false
}

/// Acquires the process-wide single-instance lock, or forwards `args` (defaulting to `--show`)
/// to the already-running instance and returns `false` so the duplicate exits cleanly.
pub fn acquire_single_instance_or_forward(args: &[String]) -> bool {
    let requested_cmd = parse_cli_control_command(args);
    let is_relaunch = args.iter().any(|a| a == "--relaunch");

    let acquired = if is_relaunch {
        let mut found = None;
        for attempt in 0..60 {
            if let Some(guard) = try_acquire_instance_lock() {
                found = Some(guard);
                break;
            }
            if attempt + 1 < 60 {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        found
    } else {
        try_acquire_instance_lock()
    };

    if let Some(guard) = acquired {
        if let Ok(mut slot) = instance_guard_slot().lock() {
            *slot = Some(guard);
        }
        return true;
    }

    let _ = forward_command_with_retry(
        requested_cmd.unwrap_or(CliControlCommand::Show),
        20,
        Duration::from_millis(25),
    );
    false
}

pub fn release_single_instance_lock() {
    if let Ok(mut slot) = instance_guard_slot().lock() {
        *slot = None;
    }
}

pub fn release_single_instance_for_relaunch() {
    mark_app_quitting();
    cleanup_control_socket();
    release_single_instance_lock();
}

pub fn try_forward_cli_command(args: &[String]) -> bool {
    parse_cli_control_command(args).is_some_and(forward_command_to_running_instance)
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

#[cfg(any(unix, target_os = "windows"))]
fn dispatch_control_command(app: &tauri::AppHandle, cmd: CliControlCommand) {
    match cmd {
        CliControlCommand::ToggleDictate => {
            let _ = app.emit(GLOBAL_DICTATE_TOGGLE_EVENT, ());
        }
        CliControlCommand::ToggleRecording => {
            let _ = app.emit(GLOBAL_RECORDING_TOGGLE_EVENT, ());
        }
        CliControlCommand::Cancel => {
            let _ = app.emit(GLOBAL_RECORDING_CANCEL_EVENT, ());
        }
        CliControlCommand::Show => show_main_window(app),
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
                    if let Some(cmd) = read_control_command(stream) {
                        dispatch_control_command(&app, cmd);
                    }
                }
            });
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
        };
        use windows_sys::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        };
        let mut pipe_name_w: Vec<u16> = windows_control_pipe_name().encode_utf16().collect();
        pipe_name_w.push(0);
        let _ = std::thread::Builder::new()
            .name("vh-ctl-pipe".into())
            .spawn(move || loop {
                // SAFETY: Valid NUL-terminated pipe name and synchronous blocking inbound pipe.
                let handle = unsafe {
                    CreateNamedPipeW(
                        pipe_name_w.as_ptr(),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        PIPE_UNLIMITED_INSTANCES,
                        0,
                        512,
                        0,
                        std::ptr::null(),
                    )
                };
                if handle == INVALID_HANDLE_VALUE {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    continue;
                }
                let connected = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
                let ok = connected != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                if ok {
                    let mut buf = [0u8; 256];
                    let mut bytes_read: u32 = 0;
                    let read_ok = unsafe {
                        ReadFile(
                            handle,
                            buf.as_mut_ptr(),
                            buf.len() as u32,
                            &mut bytes_read,
                            std::ptr::null_mut(),
                        )
                    };
                    if read_ok != 0 && bytes_read > 0 {
                        let line = String::from_utf8_lossy(&buf[..bytes_read as usize]);
                        if let Some(cmd) = CliControlCommand::parse_wire_command(&line) {
                            dispatch_control_command(&app, cmd);
                        }
                    }
                    unsafe {
                        let _ = DisconnectNamedPipe(handle);
                    }
                }
                unsafe {
                    let _ = CloseHandle(handle);
                }
            });
    }
    #[cfg(not(any(unix, target_os = "windows")))]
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
        .text("open_scratchpad", "Open Live Scratchpad")
        .separator()
        .text("record_meeting", "Record Meeting")
        .text("toggle_dictate", "Dictate")
        .text("stop_recording", "Stop Recording")
        .separator()
        .text("quit", "Quit Voice Harness")
        .build()?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(TRAY_BRAND_ICON)
        .menu(&menu)
        .tooltip(tray_tooltip_for_state("idle"))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "open_scratchpad" => {
                let _ = crate::companion_windows::dispatch_companion_action(
                    app,
                    serde_json::json!({ "type": "open_scratchpad" }),
                );
            }
            "record_meeting" => {
                let _ = app.emit(GLOBAL_RECORDING_TOGGLE_EVENT, ());
            }
            "toggle_dictate" => {
                let _ = app.emit(GLOBAL_DICTATE_TOGGLE_EVENT, ());
            }
            "stop_recording" => {
                let _ = app.emit(GLOBAL_RECORDING_CANCEL_EVENT, ());
            }
            "quit" => {
                mark_app_quitting();
                crate::companion_windows::hide_all_companion_windows(app);
                cleanup_control_socket();
                release_single_instance_lock();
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
        })
        .build(app)?;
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

    #[test]
    fn should_hide_on_window_close_respects_pref_and_quitting_flag() {
        QUITTING_APP.store(false, Ordering::Release);
        set_minimize_to_tray_on_close(true);
        assert!(should_hide_on_window_close());

        set_minimize_to_tray_on_close(false);
        assert!(!should_hide_on_window_close());

        set_minimize_to_tray_on_close(true);
        mark_app_quitting();
        assert!(!should_hide_on_window_close());

        // Restore process-wide defaults so sibling tests are unaffected.
        QUITTING_APP.store(false, Ordering::Release);
        set_minimize_to_tray_on_close(true);
    }

    #[test]
    fn render_linux_autostart_desktop_entry_formats_exec_and_metadata() {
        let entry = render_linux_autostart_desktop_entry("/usr/bin/voice-harness");
        assert!(entry.contains("[Desktop Entry]"));
        assert!(entry.contains("Name=Voice Harness"));
        assert!(entry.contains("Icon=voice-harness"));
        assert!(entry.contains("Exec=/usr/bin/voice-harness --start-hidden"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));

        let spaced = render_linux_autostart_desktop_entry("/home/dion/My Apps/Voice Harness.AppImage");
        assert!(spaced.contains("Exec=\"/home/dion/My Apps/Voice Harness.AppImage\" --start-hidden"));

        assert_eq!(
            resolve_linux_autostart_entry_path(Some("/tmp/xdg-cfg"), Some("/home/dion")).unwrap(),
            PathBuf::from("/tmp/xdg-cfg/autostart/voice-harness.desktop")
        );
        assert_eq!(
            resolve_linux_autostart_entry_path(None, Some("/home/dion")).unwrap(),
            PathBuf::from("/home/dion/.config/autostart/voice-harness.desktop")
        );
    }

    #[cfg(unix)]
    #[test]
    fn single_instance_lock_blocks_second_holder_and_releases_on_drop() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = dir.path().join("voice-harness.instance.lock");

        let guard1 = try_acquire_instance_lock_at(&lock_path)
            .expect("first lock acquisition should succeed");
        assert!(
            try_acquire_instance_lock_at(&lock_path).is_none(),
            "second lock acquisition must fail while first guard is held"
        );
        let pid_text = std::fs::read_to_string(&lock_path).unwrap();
        assert_eq!(pid_text.trim(), std::process::id().to_string());

        drop(guard1);

        let guard2 = try_acquire_instance_lock_at(&lock_path)
            .expect("lock acquisition should succeed again after drop");
        drop(guard2);
    }

    #[cfg(unix)]
    #[test]
    fn duplicate_launch_without_cli_flag_defaults_to_show_command() {
        let dir = tempfile::TempDir::new().unwrap();
        let sock_path = dir.path().join("test-show.ctl.sock");
        let listener = bind_control_socket(&sock_path).unwrap();

        let server = std::thread::spawn(move || {
            listener
                .incoming()
                .take(2)
                .flatten()
                .filter_map(read_control_command)
                .collect::<Vec<_>>()
        });

        let default_cmd = parse_cli_control_command(&["voice-harness".into()])
            .unwrap_or(CliControlCommand::Show);
        assert!(forward_command_to_socket(&sock_path, default_cmd));

        let dictate_cmd =
            parse_cli_control_command(&["voice-harness".into(), "--toggle-dictate".into()])
                .unwrap_or(CliControlCommand::Show);
        assert!(forward_command_to_socket(&sock_path, dictate_cmd));

        assert_eq!(
            server.join().unwrap(),
            vec![CliControlCommand::Show, CliControlCommand::ToggleDictate]
        );
    }
}
