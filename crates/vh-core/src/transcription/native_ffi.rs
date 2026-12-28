//! Dynamic FFI bridge to `handy-computer/transcribe.cpp` (`libtranscribe.so` v0.6.x).
//!
//! Uses `libc::dlopen` / `libc::dlsym` at runtime so `vh-core` builds cleanly with zero
//! compile-time C++ dependency while running real local GGUF ASR (Parakeet Ultra, Whisper,
//! Cohere Transcribe 2, etc.) and real neural speaker diarization (Sortformer 4spk / Nemotron)
//! whenever `libtranscribe.so` and GGUF weights are present on disk.

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_float, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::error::{VhError, VhResult};
use crate::transcription::catalog::build_loopback_aware_http_client;
use crate::transcription::dsp::{DiarizerTurn, TimedWord};

pub const TRANSCRIBE_RUNTIME_VERSION: &str = "0.6.0";
pub const TRANSCRIBE_LINUX_X86_64_URL: &str = "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-linux-x86_64-cpu-vulkan.tar.gz";
pub const TRANSCRIBE_LINUX_AARCH64_URL: &str = "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-linux-aarch64-cpu-vulkan.tar.gz";
pub const TRANSCRIBE_MACOS_ARM64_URL: &str = "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-macos-arm64-metal.tar.gz";
pub const TRANSCRIBE_WINDOWS_X64_URL: &str = "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-windows-x86_64-cpu-vulkan.zip";

const TRANSCRIBE_OK: c_int = 0;
const TRANSCRIBE_BACKEND_AUTO: c_int = 0;
const TRANSCRIBE_BACKEND_CPU: c_int = 1;
const TRANSCRIBE_TIMESTAMPS_AUTO: c_int = 1;

#[repr(C)]
struct TranscribeModelLoadParams {
    struct_size: u64,
    backend: c_int,
    device: *mut c_void,
    no_mmap: bool,
    metadata_only: bool,
}

#[repr(C)]
struct TranscribeRunParams {
    struct_size: u64,
    task: c_int,
    timestamps: c_int,
    pnc: c_int,
    itn: c_int,
    diarize: c_int,
    language: *const c_char,
    target_language: *const c_char,
    keep_special_tags: bool,
    family: *const c_void,
    spec_k_drafts: i32,
    vocabulary: *const *const c_char,
    n_vocabulary: i32,
    prompt: *const c_char,
    prefix: *const c_char,
    transcript_style: c_int,
}

#[repr(C)]
struct TranscribeSegment {
    struct_size: u64,
    t0_ms: i64,
    t1_ms: i64,
    first_word: c_int,
    n_words: c_int,
    first_token: c_int,
    n_tokens: c_int,
    text: *const c_char,
    speaker_id: i32,
}

#[repr(C)]
struct TranscribeWord {
    struct_size: u64,
    t0_ms: i64,
    t1_ms: i64,
    seg_index: c_int,
    first_token: c_int,
    n_tokens: c_int,
    text: *const c_char,
}

#[repr(C)]
struct TranscribeSpeakerSegment {
    struct_size: u64,
    t0_ms: i64,
    t1_ms: i64,
    speaker_id: i32,
    p: c_float,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeRuntimeStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub runtime_dir: Option<String>,
    pub loaded_model_path: Option<String>,
    pub loaded_backend: Option<String>,
    pub last_load_ms: Option<u64>,
    pub download_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeAsrResult {
    pub full_text: String,
    pub words: Vec<TimedWord>,
    pub detected_language: Option<String>,
    pub backend_label: String,
    pub load_ms: u64,
    pub inference_ms: u64,
}

type FnVersion = unsafe extern "C" fn() -> *const c_char;
type FnStatusString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnInitBackends = unsafe extern "C" fn(*const c_char) -> c_int;
type FnModelLoadParamsInit = unsafe extern "C" fn(*mut TranscribeModelLoadParams);
type FnRunParamsInit = unsafe extern "C" fn(*mut TranscribeRunParams);
type FnSegmentInit = unsafe extern "C" fn(*mut TranscribeSegment);
type FnWordInit = unsafe extern "C" fn(*mut TranscribeWord);
type FnSpeakerSegmentInit = unsafe extern "C" fn(*mut TranscribeSpeakerSegment);
type FnOpen = unsafe extern "C" fn(
    *const c_char,
    *const TranscribeModelLoadParams,
    *const c_void,
    *mut *mut c_void,
) -> c_int;
type FnSessionFree = unsafe extern "C" fn(*mut c_void);
type FnGetModel = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnModelBackend = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnRun =
    unsafe extern "C" fn(*mut c_void, *const c_float, c_int, *const TranscribeRunParams) -> c_int;
type FnFullText = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnDetectedLang = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnCount = unsafe extern "C" fn(*const c_void) -> c_int;
type FnGetSegment = unsafe extern "C" fn(*const c_void, c_int, *mut TranscribeSegment) -> c_int;
type FnGetWord = unsafe extern "C" fn(*const c_void, c_int, *mut TranscribeWord) -> c_int;
type FnModelLoadFile = unsafe extern "C" fn(
    *const c_char,
    *const TranscribeModelLoadParams,
    *mut *mut c_void,
) -> c_int;
type FnModelFree = unsafe extern "C" fn(*mut c_void);
type FnDiarizeSessionInit =
    unsafe extern "C" fn(*mut c_void, *const c_void, *mut *mut c_void) -> c_int;
type FnDiarizeSessionFree = unsafe extern "C" fn(*mut c_void);
type FnDiarizeRun =
    unsafe extern "C" fn(*mut c_void, *const c_float, c_int, *const c_void) -> c_int;
type FnDiarizeGetSegment =
    unsafe extern "C" fn(*const c_void, c_int, *mut TranscribeSpeakerSegment) -> c_int;

struct LoadedLib {
    _handle: *mut c_void,
    runtime_dir: PathBuf,
    version: String,
    status_string: FnStatusString,
    model_load_params_init: FnModelLoadParamsInit,
    run_params_init: FnRunParamsInit,
    segment_init: FnSegmentInit,
    word_init: FnWordInit,
    speaker_segment_init: FnSpeakerSegmentInit,
    open: FnOpen,
    session_free: FnSessionFree,
    get_model: FnGetModel,
    model_backend: FnModelBackend,
    run: FnRun,
    full_text: FnFullText,
    detected_language: FnDetectedLang,
    n_segments: FnCount,
    n_words: FnCount,
    get_segment: FnGetSegment,
    get_word: FnGetWord,
    model_load_file: FnModelLoadFile,
    model_free: FnModelFree,
    diarize_session_init: Option<FnDiarizeSessionInit>,
    diarize_session_free: Option<FnDiarizeSessionFree>,
    diarize_run: Option<FnDiarizeRun>,
    diarize_n_segments: Option<FnCount>,
    diarize_get_segment: Option<FnDiarizeGetSegment>,
}

// SAFETY: Access to `LoadedLib` and its cached sessions is strictly serialized behind a `Mutex`.
unsafe impl Send for LoadedLib {}
unsafe impl Sync for LoadedLib {}

struct WarmAsrSession {
    model_path: PathBuf,
    prefer_cpu_only: bool,
    backend_label: String,
    load_ms: u64,
    session: *mut c_void,
}

unsafe impl Send for WarmAsrSession {}

struct WarmDiarizeSession {
    model_path: PathBuf,
    prefer_cpu_only: bool,
    model: *mut c_void,
    session: *mut c_void,
}

unsafe impl Send for WarmDiarizeSession {}

struct NativeEngineState {
    lib: Option<LoadedLib>,
    warm_asr: Option<WarmAsrSession>,
    warm_diarize: Option<WarmDiarizeSession>,
    vulkan_asr_blacklisted: bool,
}

static ENGINE_STATE: OnceLock<Mutex<NativeEngineState>> = OnceLock::new();

fn state_lock() -> &'static Mutex<NativeEngineState> {
    ENGINE_STATE.get_or_init(|| {
        Mutex::new(NativeEngineState {
            lib: None,
            warm_asr: None,
            warm_diarize: None,
            vulkan_asr_blacklisted: false,
        })
    })
}

/// Frees any warm ASR and diarization native sessions (releasing VRAM/RAM weights) and clears
/// the session-scoped Vulkan ASR blacklist so updated compute/model settings take effect immediately.
pub fn unload_warm_native_sessions() {
    let Ok(mut state) = state_lock().lock() else {
        return;
    };
    let old_asr = state.warm_asr.take();
    let old_diarize = state.warm_diarize.take();
    if let Some(lib) = state.lib.as_ref() {
        if let Some(asr) = old_asr {
            unsafe {
                (lib.session_free)(asr.session);
            }
        }
        if let Some(diarize) = old_diarize {
            unsafe {
                if let Some(free_fn) = lib.diarize_session_free {
                    free_fn(diarize.session);
                }
                (lib.model_free)(diarize.model);
            }
        }
    }
    state.vulkan_asr_blacklisted = false;
}

pub fn native_runtime_library_filename() -> &'static str {
    native_runtime_library_filename_for_os(std::env::consts::OS)
}

pub fn native_runtime_library_filename_for_os(os: &str) -> &'static str {
    match os {
        "macos" => "libtranscribe.dylib",
        "windows" => "transcribe.dll",
        _ => "libtranscribe.so",
    }
}

pub fn native_runtime_download_url_for_target(os: &str, arch: &str) -> &'static str {
    match (os, arch) {
        ("macos", _) => TRANSCRIBE_MACOS_ARM64_URL,
        ("windows", _) => TRANSCRIBE_WINDOWS_X64_URL,
        (_, "aarch64") => TRANSCRIBE_LINUX_AARCH64_URL,
        _ => TRANSCRIBE_LINUX_X86_64_URL,
    }
}

pub fn runtime_download_url_for_host() -> &'static str {
    native_runtime_download_url_for_target(std::env::consts::OS, std::env::consts::ARCH)
}

/// Discovers an installed native `transcribe.cpp` runtime directory from env, app data root, or user data dir.
pub fn discover_native_runtime_dir(app_data_root: Option<&Path>) -> Option<PathBuf> {
    let lib_name = native_runtime_library_filename();
    if let Ok(env_dir) = std::env::var("VH_TRANSCRIBE_RUNTIME_DIR") {
        let p = PathBuf::from(env_dir.trim());
        if p.join(lib_name).is_file() {
            return Some(p);
        }
    }

    let mut search_roots = Vec::new();
    if let Some(root) = app_data_root {
        search_roots.push(root.join("runtime"));
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        if !local_app.trim().is_empty() {
            search_roots.push(
                PathBuf::from(local_app.trim())
                    .join("voice-harness")
                    .join("runtime"),
            );
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            search_roots.push(PathBuf::from(xdg.trim()).join("voice-harness").join("runtime"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            search_roots.push(
                PathBuf::from(home.trim())
                    .join("Library")
                    .join("Application Support")
                    .join("voice-harness")
                    .join("runtime"),
            );
            search_roots.push(
                PathBuf::from(home.trim())
                    .join(".local")
                    .join("share")
                    .join("voice-harness")
                    .join("runtime"),
            );
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            search_roots.push(dir.join("runtime"));
            search_roots.push(dir.to_path_buf());
        }
    }

    for root in search_roots {
        if root.join(lib_name).is_file() {
            return Some(root);
        }
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let candidate = entry.path();
                if candidate.is_dir() && candidate.join(lib_name).is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn get_native_runtime_status(app_data_root: Option<&Path>) -> NativeRuntimeStatus {
    let dir = discover_native_runtime_dir(app_data_root);
    let guard = state_lock().lock().ok();
    let (version, loaded_model_path, loaded_backend, last_load_ms) = match guard.as_ref() {
        Some(st) => (
            st.lib.as_ref().map(|l| l.version.clone()),
            st.warm_asr
                .as_ref()
                .map(|w| w.model_path.to_string_lossy().to_string()),
            st.warm_asr.as_ref().map(|w| w.backend_label.clone()),
            st.warm_asr.as_ref().map(|w| w.load_ms),
        ),
        None => (None, None, None, None),
    };

    NativeRuntimeStatus {
        installed: dir.is_some(),
        version: version.or_else(|| dir.as_ref().map(|_| TRANSCRIBE_RUNTIME_VERSION.to_string())),
        runtime_dir: dir.map(|p| p.to_string_lossy().to_string()),
        loaded_model_path,
        loaded_backend,
        last_load_ms,
        download_url: runtime_download_url_for_host().to_string(),
    }
}

/// Downloads and unpacks the official `transcribe.cpp` native runtime into
/// `<app_data_root>/runtime/` if not already installed.
pub async fn ensure_native_runtime_installed(app_data_root: &Path) -> VhResult<NativeRuntimeStatus> {
    if discover_native_runtime_dir(Some(app_data_root)).is_some() {
        return Ok(get_native_runtime_status(Some(app_data_root)));
    }

    let runtime_root = app_data_root.join("runtime");
    tokio::fs::create_dir_all(&runtime_root).await?;
    let url = runtime_download_url_for_host();
    let is_zip = url.to_ascii_lowercase().ends_with(".zip");
    let archive_path = runtime_root.join(if is_zip {
        "transcribe-native.zip"
    } else {
        "transcribe-native.tar.gz"
    });
    let lib_name = native_runtime_library_filename();

    let client = build_loopback_aware_http_client(url)?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| VhError::Provider(format!("Failed to download native ASR runtime: {e}")))?;
    if !resp.status().is_success() {
        return Err(VhError::Provider(format!(
            "Native ASR runtime download returned HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| VhError::Provider(format!("Failed reading runtime archive bytes: {e}")))?;
    tokio::fs::write(&archive_path, &bytes).await?;

    let status = if is_zip {
        let zip_esc = archive_path.to_string_lossy().replace('\'', "''");
        let dst_esc = runtime_root.to_string_lossy().replace('\'', "''");
        tokio::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("Expand-Archive -LiteralPath '{zip_esc}' -DestinationPath '{dst_esc}' -Force"),
            ])
            .status()
            .await
            .map_err(|e| {
                VhError::Provider(format!("Failed invoking PowerShell Expand-Archive: {e}"))
            })?
    } else {
        tokio::process::Command::new("tar")
            .arg("-xzf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&runtime_root)
            .status()
            .await
            .map_err(|e| VhError::Provider(format!("Failed invoking tar to unpack runtime: {e}")))?
    };
    let _ = tokio::fs::remove_file(&archive_path).await;
    if !status.success() {
        return Err(VhError::Provider(format!(
            "Failed unpacking native ASR runtime archive (exit {status})"
        )));
    }

    let st = get_native_runtime_status(Some(app_data_root));
    if !st.installed {
        return Err(VhError::Provider(format!(
            "Runtime archive extracted, but {lib_name} was not found"
        )));
    }
    Ok(st)
}

#[cfg(unix)]
unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &str) -> VhResult<T> {
    let cname = CString::new(name).map_err(|_| VhError::Validation("Interior NUL symbol".into()))?;
    let ptr = libc::dlsym(handle, cname.as_ptr());
    if ptr.is_null() {
        return Err(VhError::Provider(format!(
            "Missing symbol '{name}' in {}",
            native_runtime_library_filename()
        )));
    }
    Ok(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
}

#[cfg(unix)]
unsafe fn load_opt_sym<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let cname = CString::new(name).ok()?;
    let ptr = libc::dlsym(handle, cname.as_ptr());
    if ptr.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
    }
}

#[cfg(windows)]
unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &str) -> VhResult<T> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    let cname = CString::new(name).map_err(|_| VhError::Validation("Interior NUL symbol".into()))?;
    let proc = GetProcAddress(handle, cname.as_ptr().cast::<u8>());
    let Some(func) = proc else {
        return Err(VhError::Provider(format!(
            "Missing symbol '{name}' in {}",
            native_runtime_library_filename()
        )));
    };
    let ptr: *mut c_void = func as *const () as *mut c_void;
    Ok(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
}

#[cfg(windows)]
unsafe fn load_opt_sym<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    let cname = CString::new(name).ok()?;
    let func = GetProcAddress(handle, cname.as_ptr().cast::<u8>())?;
    let ptr: *mut c_void = func as *const () as *mut c_void;
    Some(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
}

#[cfg(unix)]
fn ensure_lib_loaded<'a>(
    state: &'a mut NativeEngineState,
    runtime_dir: &Path,
) -> VhResult<&'a LoadedLib> {
    if state.lib.is_none() {
        let lib_name = native_runtime_library_filename();
        let so_path = runtime_dir.join(lib_name);
        let c_so = CString::new(so_path.to_string_lossy().as_bytes())
            .map_err(|_| VhError::Validation(format!("Invalid {lib_name} path")))?;
        let c_dir = CString::new(runtime_dir.to_string_lossy().as_bytes())
            .map_err(|_| VhError::Validation("Invalid runtime directory path".into()))?;

        // SAFETY: Loading the verified official `libtranscribe.so` / `libtranscribe.dylib` C shared library.
        let lib = unsafe {
            let handle = libc::dlopen(c_so.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if handle.is_null() {
                let err_ptr = libc::dlerror();
                let msg = if err_ptr.is_null() {
                    "unknown dlopen error".to_string()
                } else {
                    CStr::from_ptr(err_ptr).to_string_lossy().into_owned()
                };
                return Err(VhError::Provider(format!(
                    "Failed to dlopen {}: {msg}",
                    so_path.display()
                )));
            }
            init_loaded_lib(handle, runtime_dir, &c_dir)?
        };
        state.lib = Some(lib);
    }
    let _ = &state.lib.as_ref().unwrap().runtime_dir;
    Ok(state.lib.as_ref().unwrap())
}

#[cfg(windows)]
fn ensure_lib_loaded<'a>(
    state: &'a mut NativeEngineState,
    runtime_dir: &Path,
) -> VhResult<&'a LoadedLib> {
    use windows_sys::Win32::System::LibraryLoader::{LoadLibraryW, SetDllDirectoryW};
    if state.lib.is_none() {
        let lib_name = native_runtime_library_filename();
        let dll_path = runtime_dir.join(lib_name);
        let mut dir_w: Vec<u16> = runtime_dir.to_string_lossy().encode_utf16().collect();
        dir_w.push(0);
        let mut dll_w: Vec<u16> = dll_path.to_string_lossy().encode_utf16().collect();
        dll_w.push(0);
        let c_dir = CString::new(runtime_dir.to_string_lossy().as_bytes())
            .map_err(|_| VhError::Validation("Invalid runtime directory path".into()))?;

        // SAFETY: Register `runtime_dir` so sibling `ggml*.dll` dependencies resolve cleanly, then load `transcribe.dll`.
        let lib = unsafe {
            let _ = SetDllDirectoryW(dir_w.as_ptr());
            let handle = LoadLibraryW(dll_w.as_ptr());
            if handle.is_null() {
                return Err(VhError::Provider(format!(
                    "Failed to LoadLibraryW {}",
                    dll_path.display()
                )));
            }
            init_loaded_lib(handle, runtime_dir, &c_dir)?
        };
        state.lib = Some(lib);
    }
    let _ = &state.lib.as_ref().unwrap().runtime_dir;
    Ok(state.lib.as_ref().unwrap())
}

#[cfg(any(unix, windows))]
unsafe fn init_loaded_lib(
    handle: *mut c_void,
    runtime_dir: &Path,
    c_dir: &CString,
) -> VhResult<LoadedLib> {
    let fn_version: FnVersion = load_sym(handle, "transcribe_version")?;
    let fn_init_backends: FnInitBackends = load_sym(handle, "transcribe_init_backends")?;
    let status_string: FnStatusString = load_sym(handle, "transcribe_status_string")?;
    let rc = fn_init_backends(c_dir.as_ptr());
    if rc != TRANSCRIBE_OK {
        let s = CStr::from_ptr(status_string(rc))
            .to_string_lossy()
            .into_owned();
        return Err(VhError::Provider(format!(
            "transcribe_init_backends failed ({rc}): {s}"
        )));
    }

    let ver_ptr = fn_version();
    let version = if ver_ptr.is_null() {
        TRANSCRIBE_RUNTIME_VERSION.to_string()
    } else {
        CStr::from_ptr(ver_ptr).to_string_lossy().into_owned()
    };

    Ok(LoadedLib {
        _handle: handle,
        runtime_dir: runtime_dir.to_path_buf(),
        version,
        status_string,
        model_load_params_init: load_sym(handle, "transcribe_model_load_params_init")?,
        run_params_init: load_sym(handle, "transcribe_run_params_init")?,
        segment_init: load_sym(handle, "transcribe_segment_init")?,
        word_init: load_sym(handle, "transcribe_word_init")?,
        speaker_segment_init: load_sym(handle, "transcribe_speaker_segment_init")?,
        open: load_sym(handle, "transcribe_open")?,
        session_free: load_sym(handle, "transcribe_session_free")?,
        get_model: load_sym(handle, "transcribe_get_model")?,
        model_backend: load_sym(handle, "transcribe_model_backend")?,
        run: load_sym(handle, "transcribe_run")?,
        full_text: load_sym(handle, "transcribe_full_text")?,
        detected_language: load_sym(handle, "transcribe_detected_language")?,
        n_segments: load_sym(handle, "transcribe_n_segments")?,
        n_words: load_sym(handle, "transcribe_n_words")?,
        get_segment: load_sym(handle, "transcribe_get_segment")?,
        get_word: load_sym(handle, "transcribe_get_word")?,
        model_load_file: load_sym(handle, "transcribe_model_load_file")?,
        model_free: load_sym(handle, "transcribe_model_free")?,
        diarize_session_init: load_opt_sym(handle, "transcribe_diarize_session_init"),
        diarize_session_free: load_opt_sym(handle, "transcribe_diarize_session_free"),
        diarize_run: load_opt_sym(handle, "transcribe_diarize_run"),
        diarize_n_segments: load_opt_sym(handle, "transcribe_diarize_n_segments"),
        diarize_get_segment: load_opt_sym(handle, "transcribe_diarize_get_segment"),
    })
}

#[cfg(not(any(unix, windows)))]
fn ensure_lib_loaded<'a>(
    _state: &'a mut NativeEngineState,
    _runtime_dir: &Path,
) -> VhResult<&'a LoadedLib> {
    Err(VhError::Provider(
        "Native libtranscribe FFI is not implemented on this OS".into(),
    ))
}

fn status_msg(lib: &LoadedLib, rc: c_int) -> String {
    unsafe {
        let p = (lib.status_string)(rc);
        if p.is_null() {
            format!("status {rc}")
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

fn ensure_warm_asr_session(
    state: &mut NativeEngineState,
    runtime_dir: &Path,
    model_path: &Path,
    prefer_cpu_only: bool,
) -> VhResult<(String, u64)> {
    ensure_lib_loaded(state, runtime_dir)?;
    let needs_reload = match state.warm_asr.as_ref() {
        Some(w) => w.model_path != model_path || w.prefer_cpu_only != prefer_cpu_only,
        None => true,
    };

    if !needs_reload {
        let w = state.warm_asr.as_ref().unwrap();
        return Ok((w.backend_label.clone(), w.load_ms));
    }

    let lib = state.lib.as_ref().unwrap();
    if let Some(old) = state.warm_asr.take() {
        unsafe {
            (lib.session_free)(old.session);
        }
    }

    let c_model = CString::new(model_path.to_string_lossy().as_bytes())
        .map_err(|_| VhError::Validation("Invalid GGUF model path".into()))?;
    let started = Instant::now();

    let open_with_backend = |backend_req: c_int| -> Result<*mut c_void, c_int> {
        let mut params = TranscribeModelLoadParams {
            struct_size: 0,
            backend: TRANSCRIBE_BACKEND_AUTO,
            device: ptr::null_mut(),
            no_mmap: false,
            metadata_only: false,
        };
        unsafe {
            (lib.model_load_params_init)(&mut params);
            params.backend = backend_req;
            let mut sess: *mut c_void = ptr::null_mut();
            let rc = (lib.open)(c_model.as_ptr(), &params, ptr::null(), &mut sess);
            if rc == TRANSCRIBE_OK && !sess.is_null() {
                Ok(sess)
            } else {
                Err(rc)
            }
        }
    };

    let req_backend = if prefer_cpu_only {
        TRANSCRIBE_BACKEND_CPU
    } else {
        TRANSCRIBE_BACKEND_AUTO
    };
    let sess = match open_with_backend(req_backend) {
        Ok(s) => s,
        Err(_) if !prefer_cpu_only => open_with_backend(TRANSCRIBE_BACKEND_CPU).map_err(|rc| {
            VhError::Provider(format!(
                "Failed to load GGUF model '{}' ({rc}: {})",
                model_path.display(),
                status_msg(lib, rc)
            ))
        })?,
        Err(rc) => {
            return Err(VhError::Provider(format!(
                "Failed to load GGUF model '{}' ({rc}: {})",
                model_path.display(),
                status_msg(lib, rc)
            )));
        }
    };

    let load_ms = started.elapsed().as_millis() as u64;
    let backend_label = unsafe {
        let model_ptr = (lib.get_model)(sess);
        let b_ptr = if model_ptr.is_null() {
            ptr::null()
        } else {
            (lib.model_backend)(model_ptr)
        };
        if b_ptr.is_null() {
            if prefer_cpu_only {
                "CPU".to_string()
            } else {
                "Vulkan".to_string()
            }
        } else {
            CStr::from_ptr(b_ptr).to_string_lossy().into_owned()
        }
    };

    state.warm_asr = Some(WarmAsrSession {
        model_path: model_path.to_path_buf(),
        prefer_cpu_only,
        backend_label: backend_label.clone(),
        load_ms,
        session: sess,
    });
    Ok((backend_label, load_ms))
}

/// Preloads a GGUF ASR model into RAM/VRAM so startup can display real load progress and
/// subsequent dictations start instantly.
pub fn warm_native_asr_model(
    runtime_dir: &Path,
    model_path: &Path,
    prefer_cpu_only: bool,
) -> VhResult<NativeRuntimeStatus> {
    {
        let mut state = state_lock()
            .lock()
            .map_err(|_| VhError::Concurrency("NativeEngineState lock poisoned".into()))?;
        let effective_cpu = prefer_cpu_only || state.vulkan_asr_blacklisted;
        ensure_warm_asr_session(&mut state, runtime_dir, model_path, effective_cpu)?;
    }
    Ok(get_native_runtime_status(runtime_dir.parent().and_then(|p| p.parent())))
}

/// Runs real `libtranscribe.so` inference on 16 kHz mono float32 PCM samples.
pub fn run_native_asr(
    runtime_dir: &Path,
    model_path: &Path,
    pcm_16k: &[f32],
    prefer_cpu_only: bool,
    language_hint: Option<&str>,
    vocabulary_hints: &[String],
) -> VhResult<NativeAsrResult> {
    if pcm_16k.is_empty() {
        return Ok(NativeAsrResult {
            full_text: String::new(),
            words: Vec::new(),
            detected_language: language_hint.map(ToString::to_string),
            backend_label: if prefer_cpu_only { "CPU" } else { "Vulkan" }.into(),
            load_ms: 0,
            inference_ms: 0,
        });
    }

    let mut state = state_lock()
        .lock()
        .map_err(|_| VhError::Concurrency("NativeEngineState lock poisoned".into()))?;
    let effective_cpu = prefer_cpu_only || state.vulkan_asr_blacklisted;
    let (mut backend_label, mut load_ms) =
        ensure_warm_asr_session(&mut state, runtime_dir, model_path, effective_cpu)?;

    let lang_cstr = language_hint
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .and_then(|s| CString::new(s).ok());

    let vocab_cstrs: Vec<CString> = vocabulary_hints
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .take(32)
        .filter_map(|s| CString::new(s).ok())
        .collect();
    let vocab_ptrs: Vec<*const c_char> = vocab_cstrs.iter().map(|c| c.as_ptr()).collect();

    let started = Instant::now();
    let run_once = |lib: &LoadedLib, sess: *mut c_void, lang: Option<&CString>| -> c_int {
        let mut params = TranscribeRunParams {
            struct_size: 0,
            task: 0,
            timestamps: TRANSCRIBE_TIMESTAMPS_AUTO,
            pnc: 0,
            itn: 0,
            diarize: 0,
            language: ptr::null(),
            target_language: ptr::null(),
            keep_special_tags: false,
            family: ptr::null(),
            spec_k_drafts: -1,
            vocabulary: ptr::null(),
            n_vocabulary: 0,
            prompt: ptr::null(),
            prefix: ptr::null(),
            transcript_style: 0,
        };
        unsafe {
            (lib.run_params_init)(&mut params);
            params.timestamps = TRANSCRIBE_TIMESTAMPS_AUTO;
            if let Some(lc) = lang {
                params.language = lc.as_ptr();
            }
            if !vocab_ptrs.is_empty() {
                params.vocabulary = vocab_ptrs.as_ptr();
                params.n_vocabulary = vocab_ptrs.len() as i32;
            }
            (lib.run)(sess, pcm_16k.as_ptr(), pcm_16k.len() as c_int, &params)
        }
    };

    let mut rc = {
        let lib = state.lib.as_ref().unwrap();
        let sess = state.warm_asr.as_ref().unwrap().session;
        run_once(lib, sess, lang_cstr.as_ref())
    };

    // If a language hint isn't accepted by the model, retry with autodetect (NULL).
    if rc != TRANSCRIBE_OK && lang_cstr.is_some() {
        let lib = state.lib.as_ref().unwrap();
        let sess = state.warm_asr.as_ref().unwrap().session;
        rc = run_once(lib, sess, None);
    }

    // If GPU/Vulkan compute failed, blacklist Vulkan for this session, reload on CPU, and retry cleanly.
    if rc != TRANSCRIBE_OK && !effective_cpu {
        state.vulkan_asr_blacklisted = true;
        let (cpu_label, cpu_load_ms) =
            ensure_warm_asr_session(&mut state, runtime_dir, model_path, true)?;
        backend_label = cpu_label;
        load_ms = cpu_load_ms;
        let lib = state.lib.as_ref().unwrap();
        let sess = state.warm_asr.as_ref().unwrap().session;
        rc = run_once(lib, sess, None);
    }

    let lib = state.lib.as_ref().unwrap();
    let sess = state.warm_asr.as_ref().unwrap().session;
    if rc != TRANSCRIBE_OK {
        return Err(VhError::Provider(format!(
            "transcribe_run failed ({rc}: {})",
            status_msg(lib, rc)
        )));
    }
    let inference_ms = started.elapsed().as_millis() as u64;

    let full_text = unsafe {
        let p = (lib.full_text)(sess);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().trim().to_string()
        }
    };

    let detected_language = unsafe {
        let p = (lib.detected_language)(sess);
        if p.is_null() {
            None
        } else {
            let s = CStr::from_ptr(p).to_string_lossy().trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    };

    let mut words = Vec::new();
    let n_words = unsafe { (lib.n_words)(sess) };
    if n_words > 0 {
        for i in 0..n_words {
            let mut row = TranscribeWord {
                struct_size: 0,
                t0_ms: 0,
                t1_ms: 0,
                seg_index: 0,
                first_token: 0,
                n_tokens: 0,
                text: ptr::null(),
            };
            unsafe {
                (lib.word_init)(&mut row);
                if (lib.get_word)(sess, i, &mut row) == TRANSCRIBE_OK && !row.text.is_null() {
                    let text = CStr::from_ptr(row.text).to_string_lossy().trim().to_string();
                    if !text.is_empty() {
                        words.push(TimedWord {
                            text,
                            start_ms: row.t0_ms.max(0),
                            end_ms: row.t1_ms.max(row.t0_ms.max(0) + 10),
                        });
                    }
                }
            }
        }
    }

    // If the model emitted segment-level timestamps without word rows, split segments into timed words.
    if words.is_empty() {
        let n_segs = unsafe { (lib.n_segments)(sess) };
        for i in 0..n_segs {
            let mut seg = TranscribeSegment {
                struct_size: 0,
                t0_ms: 0,
                t1_ms: 0,
                first_word: 0,
                n_words: 0,
                first_token: 0,
                n_tokens: 0,
                text: ptr::null(),
                speaker_id: 0,
            };
            unsafe {
                (lib.segment_init)(&mut seg);
                if (lib.get_segment)(sess, i, &mut seg) == TRANSCRIBE_OK && !seg.text.is_null() {
                    let seg_text = CStr::from_ptr(seg.text).to_string_lossy().trim().to_string();
                    let tokens: Vec<&str> = seg_text.split_whitespace().collect();
                    if !tokens.is_empty() {
                        let start = seg.t0_ms.max(0);
                        let end = seg.t1_ms.max(start + 100);
                        let span = (end - start).max(1);
                        let step = span / tokens.len() as i64;
                        for (idx, tok) in tokens.iter().enumerate() {
                            let w0 = start + step * idx as i64;
                            let w1 = if idx + 1 == tokens.len() {
                                end
                            } else {
                                (w0 + step).max(w0 + 10)
                            };
                            words.push(TimedWord {
                                text: (*tok).to_string(),
                                start_ms: w0,
                                end_ms: w1,
                            });
                        }
                    }
                }
            }
        }
    }

    // Final fallback if the model returned full_text with no timestamps at all.
    if words.is_empty() && !full_text.is_empty() {
        let total_ms = ((pcm_16k.len() as f64 / 16.0).round() as i64).max(200);
        let tokens: Vec<&str> = full_text.split_whitespace().collect();
        let step = (total_ms / tokens.len().max(1) as i64).max(20);
        for (idx, tok) in tokens.iter().enumerate() {
            let w0 = step * idx as i64;
            let w1 = if idx + 1 == tokens.len() {
                total_ms
            } else {
                w0 + step
            };
            words.push(TimedWord {
                text: (*tok).to_string(),
                start_ms: w0,
                end_ms: w1,
            });
        }
    }

    Ok(NativeAsrResult {
        full_text,
        words,
        detected_language,
        backend_label,
        load_ms,
        inference_ms,
    })
}

fn ensure_warm_diarize_session(
    state: &mut NativeEngineState,
    runtime_dir: &Path,
    diarizer_model_path: &Path,
    prefer_cpu_only: bool,
) -> VhResult<(FnDiarizeRun, FnCount, FnDiarizeGetSegment)> {
    ensure_lib_loaded(state, runtime_dir)?;

    let (init_fn, free_fn, run_fn, n_seg_fn, get_seg_fn) = {
        let lib = state.lib.as_ref().unwrap();
        match (
            lib.diarize_session_init,
            lib.diarize_session_free,
            lib.diarize_run,
            lib.diarize_n_segments,
            lib.diarize_get_segment,
        ) {
            (Some(a), Some(b), Some(c), Some(d), Some(e)) => (a, b, c, d, e),
            _ => {
                return Err(VhError::Provider(
                    "Loaded libtranscribe.so does not export DIARIZE symbols".into(),
                ));
            }
        }
    };

    let needs_reload = match state.warm_diarize.as_ref() {
        Some(w) => w.model_path != diarizer_model_path || w.prefer_cpu_only != prefer_cpu_only,
        None => true,
    };

    if !needs_reload {
        return Ok((run_fn, n_seg_fn, get_seg_fn));
    }

    if let Some(old) = state.warm_diarize.take() {
        let model_free = state.lib.as_ref().unwrap().model_free;
        unsafe {
            free_fn(old.session);
            model_free(old.model);
        }
    }
    let lib = state.lib.as_ref().unwrap();

    let c_model = CString::new(diarizer_model_path.to_string_lossy().as_bytes())
        .map_err(|_| VhError::Validation("Invalid diarizer GGUF path".into()))?;

    let load_model = |backend_req: c_int| -> Result<*mut c_void, c_int> {
        let mut params = TranscribeModelLoadParams {
            struct_size: 0,
            backend: TRANSCRIBE_BACKEND_AUTO,
            device: ptr::null_mut(),
            no_mmap: false,
            metadata_only: false,
        };
        unsafe {
            (lib.model_load_params_init)(&mut params);
            params.backend = backend_req;
            let mut model: *mut c_void = ptr::null_mut();
            let rc = (lib.model_load_file)(c_model.as_ptr(), &params, &mut model);
            if rc == TRANSCRIBE_OK && !model.is_null() {
                Ok(model)
            } else {
                Err(rc)
            }
        }
    };

    let req_backend = if prefer_cpu_only {
        TRANSCRIBE_BACKEND_CPU
    } else {
        TRANSCRIBE_BACKEND_AUTO
    };
    let model = match load_model(req_backend) {
        Ok(m) => m,
        Err(_) if !prefer_cpu_only => load_model(TRANSCRIBE_BACKEND_CPU).map_err(|rc| {
            VhError::Provider(format!(
                "Failed to load diarizer model ({rc}: {})",
                status_msg(lib, rc)
            ))
        })?,
        Err(rc) => {
            return Err(VhError::Provider(format!(
                "Failed to load diarizer model ({rc}: {})",
                status_msg(lib, rc)
            )));
        }
    };

    let mut sess: *mut c_void = ptr::null_mut();
    let rc = unsafe { init_fn(model, ptr::null(), &mut sess) };
    if rc != TRANSCRIBE_OK || sess.is_null() {
        unsafe {
            (lib.model_free)(model);
        }
        return Err(VhError::Provider(format!(
            "transcribe_diarize_session_init failed ({rc}: {})",
            status_msg(lib, rc)
        )));
    }

    state.warm_diarize = Some(WarmDiarizeSession {
        model_path: diarizer_model_path.to_path_buf(),
        prefer_cpu_only,
        model,
        session: sess,
    });
    Ok((run_fn, n_seg_fn, get_seg_fn))
}

/// Runs real neural speaker diarization (`Sortformer 4spk` or `Nemotron 3 Diarization`)
/// through `libtranscribe.so` when a diarizer GGUF model is installed locally.
pub fn run_native_diarization(
    runtime_dir: &Path,
    diarizer_model_path: &Path,
    pcm_16k: &[f32],
    prefer_cpu_only: bool,
) -> VhResult<Vec<DiarizerTurn>> {
    if pcm_16k.len() < 320 {
        return Ok(Vec::new());
    }

    let mut state = state_lock()
        .lock()
        .map_err(|_| VhError::Concurrency("NativeEngineState lock poisoned".into()))?;
    let effective_cpu = prefer_cpu_only || state.vulkan_asr_blacklisted;
    let (run_fn, n_seg_fn, get_seg_fn) =
        ensure_warm_diarize_session(&mut state, runtime_dir, diarizer_model_path, effective_cpu)?;

    let mut rc = {
        let sess = state.warm_diarize.as_ref().unwrap().session;
        unsafe { run_fn(sess, pcm_16k.as_ptr(), pcm_16k.len() as c_int, ptr::null()) }
    };

    // If GPU/Vulkan diarization failed, reload once on CPU and retry cleanly.
    if rc != TRANSCRIBE_OK && !effective_cpu {
        ensure_warm_diarize_session(&mut state, runtime_dir, diarizer_model_path, true)?;
        let sess = state.warm_diarize.as_ref().unwrap().session;
        rc = unsafe { run_fn(sess, pcm_16k.as_ptr(), pcm_16k.len() as c_int, ptr::null()) };
    }

    let lib = state.lib.as_ref().unwrap();
    let sess = state.warm_diarize.as_ref().unwrap().session;
    if rc != TRANSCRIBE_OK {
        return Err(VhError::Provider(format!(
            "transcribe_diarize_run failed ({rc}: {})",
            status_msg(lib, rc)
        )));
    }

    let n = unsafe { n_seg_fn(sess) };
    let mut turns = Vec::new();
    for i in 0..n {
        let mut row = TranscribeSpeakerSegment {
            struct_size: 0,
            t0_ms: 0,
            t1_ms: 0,
            speaker_id: 0,
            p: 0.0,
        };
        unsafe {
            (lib.speaker_segment_init)(&mut row);
            if get_seg_fn(sess, i, &mut row) == TRANSCRIBE_OK && row.speaker_id > 0 {
                turns.push(DiarizerTurn {
                    speaker_index: row.speaker_id as usize,
                    start_ms: row.t0_ms.max(0),
                    end_ms: row.t1_ms.max(row.t0_ms.max(0) + 50),
                });
            }
        }
    }
    turns.sort_by_key(|t| (t.start_ms, t.end_ms, t.speaker_index));
    Ok(turns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unload_warm_native_sessions_resets_vulkan_blacklist_safely() {
        {
            let mut state = state_lock().lock().unwrap();
            state.vulkan_asr_blacklisted = true;
        }
        unload_warm_native_sessions();
        let state = state_lock().lock().unwrap();
        assert!(!state.vulkan_asr_blacklisted);
        assert!(state.warm_asr.is_none());
        assert!(state.warm_diarize.is_none());
    }
}
