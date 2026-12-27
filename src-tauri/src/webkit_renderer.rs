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
}
