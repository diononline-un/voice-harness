//! Linux Wayland WebKitGTK DMA-BUF renderer policy (Section 3.4 of PipeWire & Tauri Media Research).
//!
//! - On WebKitGTK `>= 2.54`, damage-tracked partial-frame compositing causes flicker/ghosting if
//!   `WEBKIT_DISABLE_DMABUF_RENDERER=1` is used; instead we set `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`
//!   so the accelerated compositor stays active while placing its swapchain in POSIX shared memory.
//! - On WebKitGTK `< 2.54`, we fall back to `WEBKIT_DISABLE_DMABUF_RENDERER=1`.
//! - Any explicit user/environment override of either variable is respected unchanged.

use std::env;

pub const WEBKIT_SHM_ENV_KEY: &str = "WEBKIT_DMABUF_RENDERER_FORCE_SHM";
pub const WEBKIT_DISABLE_DMABUF_ENV_KEY: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebkitDmabufPolicy {
    PreserveUserEnv,
    NoOverride,
    ForceShm,
    DisableDmabuf,
}

#[cfg(target_os = "linux")]
extern "C" {
    fn webkit_get_major_version() -> u32;
    fn webkit_get_minor_version() -> u32;
}

/// Queries the linked runtime WebKitGTK `(major, minor)` version on Linux.
pub fn runtime_webkitgtk_version() -> (u32, u32) {
    #[cfg(target_os = "linux")]
    unsafe {
        (webkit_get_major_version(), webkit_get_minor_version())
    }
    #[cfg(not(target_os = "linux"))]
    {
        (0, 0)
    }
}

/// Detects whether the proprietary NVIDIA Linux kernel driver is active.
/// AMD and Intel Mesa drivers support hardware DMA-BUF compositing in WebKitGTK natively
/// (enabling smooth 60–240 Hz VRR scrolling and 0 FPS idle), whereas NVIDIA Wayland
/// sessions historically require the SHM or DMA-BUF fallback depending on WebKitGTK version.
pub fn is_nvidia_linux_driver_loaded() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new("/sys/module/nvidia").exists()
            || std::path::Path::new("/proc/driver/nvidia/version").exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// GPU-aware WebKitGTK DMA-BUF policy selector.
pub fn select_webkit_dmabuf_policy_for_gpu(
    target_os: &str,
    wayland_display: Option<&str>,
    xdg_session_type: Option<&str>,
    existing_webkit_shm: Option<&str>,
    existing_webkit_disable: Option<&str>,
    webkit_version: (u32, u32),
    is_nvidia: bool,
) -> WebkitDmabufPolicy {
    if target_os != "linux" {
        return WebkitDmabufPolicy::NoOverride;
    }
    if existing_webkit_shm.is_some() || existing_webkit_disable.is_some() {
        return WebkitDmabufPolicy::PreserveUserEnv;
    }
    let is_wayland = wayland_display.is_some_and(|v| !v.trim().is_empty())
        || xdg_session_type.is_some_and(|v| v.trim().eq_ignore_ascii_case("wayland"));
    if !is_wayland {
        return WebkitDmabufPolicy::NoOverride;
    }

    // Only force software/SHM fallback on proprietary NVIDIA drivers; keep full GPU DMA-BUF
    // hardware compositing on AMD/Intel Mesa for high-FPS Wayland scrolling & adaptive sync.
    if !is_nvidia {
        return WebkitDmabufPolicy::NoOverride;
    }

    if webkit_version >= (2, 54) {
        WebkitDmabufPolicy::ForceShm
    } else {
        WebkitDmabufPolicy::DisableDmabuf
    }
}

/// Pure policy selector matching Section 3.4 of `docs/research/pipewire-and-tauri-media.md`
/// (assumes NVIDIA safeguard path for backwards-compatible callers).
pub fn select_webkit_dmabuf_policy(
    target_os: &str,
    wayland_display: Option<&str>,
    xdg_session_type: Option<&str>,
    existing_webkit_shm: Option<&str>,
    existing_webkit_disable: Option<&str>,
    webkit_version: (u32, u32),
) -> WebkitDmabufPolicy {
    select_webkit_dmabuf_policy_for_gpu(
        target_os,
        wayland_display,
        xdg_session_type,
        existing_webkit_shm,
        existing_webkit_disable,
        webkit_version,
        true,
    )
}

/// Backwards-compatible helper checking whether SHM would be forced on WebKitGTK >= 2.54.
pub fn should_force_webkit_shm(
    target_os: &str,
    wayland_display: Option<&str>,
    xdg_session_type: Option<&str>,
    existing_webkit_shm: Option<&str>,
) -> bool {
    select_webkit_dmabuf_policy(
        target_os,
        wayland_display,
        xdg_session_type,
        existing_webkit_shm,
        None,
        (2, 54),
    ) == WebkitDmabufPolicy::ForceShm
}

/// Applies the Wayland WebKitGTK renderer safeguard before GTK/WebKit initialization.
pub fn apply_linux_wayland_webkit_safeguard() -> WebkitDmabufPolicy {
    let wayland_display = env::var("WAYLAND_DISPLAY").ok();
    let xdg_session = env::var("XDG_SESSION_TYPE").ok();
    let existing_shm = env::var(WEBKIT_SHM_ENV_KEY).ok();
    let existing_disable = env::var(WEBKIT_DISABLE_DMABUF_ENV_KEY).ok();
    let version = runtime_webkitgtk_version();
    let is_nvidia = is_nvidia_linux_driver_loaded();

    let policy = select_webkit_dmabuf_policy_for_gpu(
        env::consts::OS,
        wayland_display.as_deref(),
        xdg_session.as_deref(),
        existing_shm.as_deref(),
        existing_disable.as_deref(),
        version,
        is_nvidia,
    );

    match policy {
        WebkitDmabufPolicy::ForceShm => {
            env::set_var(WEBKIT_SHM_ENV_KEY, "1");
        }
        WebkitDmabufPolicy::DisableDmabuf => {
            env::set_var(WEBKIT_DISABLE_DMABUF_ENV_KEY, "1");
        }
        WebkitDmabufPolicy::PreserveUserEnv | WebkitDmabufPolicy::NoOverride => {}
    }

    policy
}

pub const GST_PLUGIN_SYSTEM_PATH_1_0_KEY: &str = "GST_PLUGIN_SYSTEM_PATH_1_0";
pub const GST_PLUGIN_SYSTEM_PATH_KEY: &str = "GST_PLUGIN_SYSTEM_PATH";
pub const GST_PLUGIN_PATH_1_0_KEY: &str = "GST_PLUGIN_PATH_1_0";
pub const GST_PLUGIN_SCANNER_1_0_KEY: &str = "GST_PLUGIN_SCANNER_1_0";
pub const GST_PLUGIN_SCANNER_KEY: &str = "GST_PLUGIN_SCANNER";
pub const GST_REGISTRY_REUSE_SCANNER_KEY: &str = "GST_REGISTRY_REUSE_PLUGIN_SCANNER";
pub const GST_REGISTRY_1_0_KEY: &str = "GST_REGISTRY_1_0";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GstreamerAppImageEnvPlan {
    pub set_vars: Vec<(&'static str, String)>,
    pub remove_vars: Vec<&'static str>,
    pub create_dir: Option<std::path::PathBuf>,
}

fn non_empty_trimmed(val: Option<&str>) -> Option<&str> {
    val.map(str::trim).filter(|s| !s.is_empty())
}

fn references_appimage_mount(raw: &str, appdir: &str) -> bool {
    raw.split(':').any(|entry| {
        let trimmed = entry.trim();
        !trimmed.is_empty()
            && (trimmed.starts_with(appdir) || trimmed.starts_with("/tmp/.mount_"))
    })
}

fn has_empty_or_stale_legacy_segment(raw: &str, appdir: &str) -> bool {
    raw.split(':').any(|entry| {
        let trimmed = entry.trim();
        trimmed.is_empty()
            || trimmed.starts_with(appdir)
            || trimmed.starts_with("/tmp/.mount_")
            || trimmed.ends_with("/usr/lib/gstreamer")
    })
}

/// Pure planner for Linux AppImage GStreamer environment variables.
///
/// Ensures `GST_PLUGIN_SYSTEM_PATH_1_0` never points to a missing directory (which causes
/// WebKitGTK's `MediaPlayerPrivateGStreamer` to find 0 plugins and crash `WebKitWebProcess`)
/// and isolates the AppImage's GStreamer registry cache from the host distro cache.
#[allow(clippy::too_many_arguments)]
pub fn plan_linux_gstreamer_appimage_env(
    target_os: &str,
    appdir: Option<&str>,
    existing_sys_path_1_0: Option<&str>,
    existing_sys_path: Option<&str>,
    existing_plugin_path_1_0: Option<&str>,
    existing_scanner_1_0: Option<&str>,
    existing_scanner_1_0_exists: bool,
    existing_scanner: Option<&str>,
    existing_scanner_exists: bool,
    existing_registry_1_0: Option<&str>,
    xdg_cache_home: Option<&str>,
    home_dir: Option<&str>,
    has_bundled_plugins: bool,
    bundled_scanner_path: Option<&str>,
    host_plugin_dir: Option<&str>,
) -> GstreamerAppImageEnvPlan {
    let mut plan = GstreamerAppImageEnvPlan::default();
    if target_os != "linux" {
        return plan;
    }
    let Some(clean_appdir) = non_empty_trimmed(appdir) else {
        return plan;
    };
    let clean_appdir = clean_appdir.trim_end_matches('/');
    let bundled_plugins_dir = format!("{clean_appdir}/usr/lib/gstreamer-1.0");

    if has_bundled_plugins {
        plan.set_vars
            .push((GST_PLUGIN_SYSTEM_PATH_1_0_KEY, bundled_plugins_dir.clone()));
        plan.set_vars
            .push((GST_PLUGIN_PATH_1_0_KEY, bundled_plugins_dir));

        if let Some(legacy_sys) = existing_sys_path {
            if legacy_sys.trim().is_empty()
                || has_empty_or_stale_legacy_segment(legacy_sys, clean_appdir)
            {
                plan.remove_vars.push(GST_PLUGIN_SYSTEM_PATH_KEY);
            }
        }

        if let Some(scanner) = non_empty_trimmed(bundled_scanner_path) {
            let preserve_1_0 = existing_scanner_1_0_exists
                && non_empty_trimmed(existing_scanner_1_0)
                    .is_some_and(|s| !references_appimage_mount(s, clean_appdir));
            let preserve_legacy = existing_scanner_exists
                && non_empty_trimmed(existing_scanner)
                    .is_some_and(|s| !references_appimage_mount(s, clean_appdir));
            if !preserve_1_0 {
                plan.set_vars
                    .push((GST_PLUGIN_SCANNER_1_0_KEY, scanner.to_string()));
            }
            if !preserve_legacy {
                plan.set_vars
                    .push((GST_PLUGIN_SCANNER_KEY, scanner.to_string()));
            }
            plan.set_vars
                .push((GST_REGISTRY_REUSE_SCANNER_KEY, "yes".to_string()));
        }

        if non_empty_trimmed(existing_registry_1_0).is_none() {
            let cache_root = non_empty_trimmed(xdg_cache_home)
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    non_empty_trimmed(home_dir).map(|h| std::path::PathBuf::from(h).join(".cache"))
                });
            if let Some(root) = cache_root {
                let reg_dir = root.join("voice-harness").join("gstreamer-1.0");
                let reg_file = reg_dir.join("registry.appimage.bin");
                plan.create_dir = Some(reg_dir);
                plan.set_vars
                    .push((GST_REGISTRY_1_0_KEY, reg_file.to_string_lossy().into_owned()));
            }
        }
    } else {
        if let Some(sys_1_0) = existing_sys_path_1_0 {
            if references_appimage_mount(sys_1_0, clean_appdir) {
                plan.remove_vars.push(GST_PLUGIN_SYSTEM_PATH_1_0_KEY);
            }
        }
        if let Some(sys_legacy) = existing_sys_path {
            if references_appimage_mount(sys_legacy, clean_appdir) {
                plan.remove_vars.push(GST_PLUGIN_SYSTEM_PATH_KEY);
            }
        }
        if non_empty_trimmed(existing_plugin_path_1_0).is_none() {
            if let Some(host_dir) = non_empty_trimmed(host_plugin_dir) {
                plan.set_vars
                    .push((GST_PLUGIN_PATH_1_0_KEY, host_dir.to_string()));
            }
        }
    }

    plan
}

#[cfg(target_os = "linux")]
fn dir_has_so_files(dir: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        name_str.ends_with(".so") || name_str.contains(".so.")
    })
}

/// Applies GStreamer plugin/scanner/registry safeguards when running from a Linux AppImage.
pub fn apply_linux_gstreamer_appimage_safeguard() -> GstreamerAppImageEnvPlan {
    #[cfg(target_os = "linux")]
    {
        let appdir = env::var("APPDIR").ok();
        let existing_sys_path_1_0 = env::var(GST_PLUGIN_SYSTEM_PATH_1_0_KEY).ok();
        let existing_sys_path = env::var(GST_PLUGIN_SYSTEM_PATH_KEY).ok();
        let existing_plugin_path_1_0 = env::var(GST_PLUGIN_PATH_1_0_KEY).ok();
        let existing_scanner_1_0 = env::var(GST_PLUGIN_SCANNER_1_0_KEY).ok();
        let existing_scanner = env::var(GST_PLUGIN_SCANNER_KEY).ok();
        let existing_registry_1_0 = env::var(GST_REGISTRY_1_0_KEY).ok();
        let xdg_cache_home = env::var("XDG_CACHE_HOME").ok();
        let home_dir = env::var("HOME").ok();

        let (has_bundled_plugins, bundled_scanner_path) = match non_empty_trimmed(appdir.as_deref()) {
            Some(dir) => {
                let root = std::path::Path::new(dir.trim_end_matches('/'));
                let plugins_dir = root.join("usr/lib/gstreamer-1.0");
                let has_plugins = dir_has_so_files(&plugins_dir);
                let scanner_candidate = root.join("usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner");
                let scanner_str = scanner_candidate
                    .is_file()
                    .then(|| scanner_candidate.to_string_lossy().into_owned());
                (has_plugins, scanner_str)
            }
            None => (false, None),
        };

        let host_plugin_dir = [
            "/usr/lib/x86_64-linux-gnu/gstreamer-1.0",
            "/usr/lib/aarch64-linux-gnu/gstreamer-1.0",
            "/usr/lib64/gstreamer-1.0",
            "/usr/lib/gstreamer-1.0",
        ]
        .into_iter()
        .find(|candidate| dir_has_so_files(std::path::Path::new(candidate)));

        let existing_scanner_1_0_exists = existing_scanner_1_0
            .as_deref()
            .is_some_and(|p| std::path::Path::new(p).is_file());
        let existing_scanner_exists = existing_scanner
            .as_deref()
            .is_some_and(|p| std::path::Path::new(p).is_file());

        let plan = plan_linux_gstreamer_appimage_env(
            env::consts::OS,
            appdir.as_deref(),
            existing_sys_path_1_0.as_deref(),
            existing_sys_path.as_deref(),
            existing_plugin_path_1_0.as_deref(),
            existing_scanner_1_0.as_deref(),
            existing_scanner_1_0_exists,
            existing_scanner.as_deref(),
            existing_scanner_exists,
            existing_registry_1_0.as_deref(),
            xdg_cache_home.as_deref(),
            home_dir.as_deref(),
            has_bundled_plugins,
            bundled_scanner_path.as_deref(),
            host_plugin_dir,
        );

        if let Some(ref dir) = plan.create_dir {
            let _ = std::fs::create_dir_all(dir);
        }
        for key in &plan.remove_vars {
            env::remove_var(key);
        }
        for (key, val) in &plan.set_vars {
            env::set_var(key, val);
        }
        plan
    }
    #[cfg(not(target_os = "linux"))]
    {
        GstreamerAppImageEnvPlan::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forces_shm_on_webkitgtk_2_54_and_newer_under_wayland() {
        assert_eq!(
            select_webkit_dmabuf_policy("linux", Some("wayland-1"), None, None, None, (2, 54)),
            WebkitDmabufPolicy::ForceShm
        );
        assert_eq!(
            select_webkit_dmabuf_policy("linux", None, Some("wayland"), None, None, (2, 56)),
            WebkitDmabufPolicy::ForceShm
        );
    }

    #[test]
    fn disables_dmabuf_on_webkitgtk_older_than_2_54_under_wayland() {
        assert_eq!(
            select_webkit_dmabuf_policy("linux", Some("wayland-0"), None, None, None, (2, 52)),
            WebkitDmabufPolicy::DisableDmabuf
        );
        assert_eq!(
            select_webkit_dmabuf_policy("linux", None, Some("wayland"), None, None, (2, 44)),
            WebkitDmabufPolicy::DisableDmabuf
        );
    }

    #[test]
    fn preserves_hardware_dmabuf_on_amd_intel_mesa_under_wayland() {
        assert_eq!(
            select_webkit_dmabuf_policy_for_gpu(
                "linux",
                Some("wayland-1"),
                Some("wayland"),
                None,
                None,
                (2, 48),
                false
            ),
            WebkitDmabufPolicy::NoOverride
        );
    }

    #[test]
    fn preserves_explicit_user_overrides_and_skips_non_wayland_sessions() {
        assert_eq!(
            select_webkit_dmabuf_policy(
                "linux",
                Some("wayland-1"),
                Some("wayland"),
                Some("0"),
                None,
                (2, 54)
            ),
            WebkitDmabufPolicy::PreserveUserEnv
        );
        assert_eq!(
            select_webkit_dmabuf_policy(
                "linux",
                Some("wayland-1"),
                Some("wayland"),
                None,
                Some("1"),
                (2, 54)
            ),
            WebkitDmabufPolicy::PreserveUserEnv
        );
        assert_eq!(
            select_webkit_dmabuf_policy("linux", None, Some("x11"), None, None, (2, 54)),
            WebkitDmabufPolicy::NoOverride
        );
        assert_eq!(
            select_webkit_dmabuf_policy(
                "macos",
                Some("wayland-1"),
                Some("wayland"),
                None,
                None,
                (2, 54)
            ),
            WebkitDmabufPolicy::NoOverride
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn queries_linked_runtime_webkitgtk_version_on_linux() {
        let (major, _minor) = runtime_webkitgtk_version();
        assert!(major >= 2, "expected WebKitGTK major >= 2, got {major}");
    }

    #[test]
    fn configures_bundled_gstreamer_plugins_scanner_and_isolated_registry() {
        let plan = plan_linux_gstreamer_appimage_env(
            "linux",
            Some("/tmp/.mount_VoiceH123/"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0:"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer:"),
            None,
            None,
            false,
            None,
            false,
            None,
            Some("/home/user/.cache"),
            Some("/home/user"),
            true,
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner"),
            Some("/usr/lib/x86_64-linux-gnu/gstreamer-1.0"),
        );

        assert!(plan.set_vars.contains(&(
            GST_PLUGIN_SYSTEM_PATH_1_0_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0".to_string()
        )));
        assert!(plan.set_vars.contains(&(
            GST_PLUGIN_PATH_1_0_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0".to_string()
        )));
        assert!(plan.remove_vars.contains(&GST_PLUGIN_SYSTEM_PATH_KEY));
        assert!(plan.set_vars.contains(&(
            GST_PLUGIN_SCANNER_1_0_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner".to_string()
        )));
        assert!(plan.set_vars.contains(&(
            GST_PLUGIN_SCANNER_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner".to_string()
        )));
        assert!(plan
            .set_vars
            .contains(&(GST_REGISTRY_REUSE_SCANNER_KEY, "yes".to_string())));
        assert_eq!(
            plan.create_dir,
            Some(std::path::PathBuf::from(
                "/home/user/.cache/voice-harness/gstreamer-1.0"
            ))
        );
        assert!(plan.set_vars.contains(&(
            GST_REGISTRY_1_0_KEY,
            "/home/user/.cache/voice-harness/gstreamer-1.0/registry.appimage.bin".to_string()
        )));
    }

    #[test]
    fn falls_back_to_host_gstreamer_plugins_when_appimage_lacks_bundled_plugins() {
        let plan = plan_linux_gstreamer_appimage_env(
            "linux",
            Some("/tmp/.mount_VoiceH123"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0:"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer:"),
            None,
            None,
            false,
            None,
            false,
            None,
            None,
            Some("/home/user"),
            false,
            None,
            Some("/usr/lib/x86_64-linux-gnu/gstreamer-1.0"),
        );

        assert!(plan.remove_vars.contains(&GST_PLUGIN_SYSTEM_PATH_1_0_KEY));
        assert!(plan.remove_vars.contains(&GST_PLUGIN_SYSTEM_PATH_KEY));
        assert_eq!(
            plan.set_vars,
            vec![(
                GST_PLUGIN_PATH_1_0_KEY,
                "/usr/lib/x86_64-linux-gnu/gstreamer-1.0".to_string()
            )]
        );
        assert_eq!(plan.create_dir, None);
    }

    #[test]
    fn gstreamer_appimage_planner_noops_outside_linux_appimage_and_preserves_user_registry() {
        let non_appimage = plan_linux_gstreamer_appimage_env(
            "linux",
            None,
            None,
            None,
            None,
            None,
            false,
            None,
            false,
            None,
            None,
            Some("/home/user"),
            true,
            None,
            Some("/usr/lib/x86_64-linux-gnu/gstreamer-1.0"),
        );
        assert_eq!(non_appimage, GstreamerAppImageEnvPlan::default());

        let non_linux = plan_linux_gstreamer_appimage_env(
            "macos",
            Some("/Applications/VoiceHarness.app"),
            None,
            None,
            None,
            None,
            false,
            None,
            false,
            None,
            None,
            Some("/Users/test"),
            true,
            None,
            None,
        );
        assert_eq!(non_linux, GstreamerAppImageEnvPlan::default());

        let custom_reg = plan_linux_gstreamer_appimage_env(
            "linux",
            Some("/tmp/.mount_VoiceH123"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0:"),
            None,
            None,
            Some("/custom/scanner"),
            true,
            Some("/custom/scanner"),
            true,
            Some("/custom/registry.bin"),
            Some("/home/user/.cache"),
            Some("/home/user"),
            true,
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner"),
            None,
        );
        assert_eq!(custom_reg.create_dir, None);
        assert!(!custom_reg
            .set_vars
            .iter()
            .any(|(k, _)| *k == GST_REGISTRY_1_0_KEY));
        assert!(!custom_reg
            .set_vars
            .iter()
            .any(|(k, _)| *k == GST_PLUGIN_SCANNER_1_0_KEY));
        assert!(!custom_reg
            .set_vars
            .iter()
            .any(|(k, _)| *k == GST_PLUGIN_SCANNER_KEY));

        let missing_external_scanner = plan_linux_gstreamer_appimage_env(
            "linux",
            Some("/tmp/.mount_VoiceH123"),
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer-1.0:"),
            None,
            None,
            Some("/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner"),
            false,
            Some("/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner"),
            false,
            None,
            Some("/home/user/.cache"),
            Some("/home/user"),
            true,
            Some("/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner"),
            None,
        );
        assert!(missing_external_scanner.set_vars.contains(&(
            GST_PLUGIN_SCANNER_1_0_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner".to_string()
        )));
        assert!(missing_external_scanner.set_vars.contains(&(
            GST_PLUGIN_SCANNER_KEY,
            "/tmp/.mount_VoiceH123/usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner".to_string()
        )));
    }
}
