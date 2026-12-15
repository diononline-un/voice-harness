//! Linux Wayland WebKitGTK DMA-BUF SHM safeguard.
//!
//! On Wayland compositors (Hyprland, niri, Sway), WebKitGTK's DMA-BUF renderer can
//! produce black video frames or compositor stalls on certain drivers unless
//! `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` is set when the user has not explicitly
//! configured it.

use std::env;

pub const WEBKIT_SHM_ENV_KEY: &str = "WEBKIT_DMABUF_RENDERER_FORCE_SHM";

/// Determines whether the Wayland SHM fallback should be applied given environment snapshots.
pub fn should_force_webkit_shm(
    target_os: &str,
    wayland_display: Option<&str>,
    xdg_session_type: Option<&str>,
    existing_webkit_shm: Option<&str>,
) -> bool {
    if target_os != "linux" {
        return false;
    }
    if existing_webkit_shm.is_some() {
        return false;
    }
    let is_wayland = wayland_display.is_some_and(|v| !v.trim().is_empty())
        || xdg_session_type.is_some_and(|v| v.trim().eq_ignore_ascii_case("wayland"));
    is_wayland
}

/// Applies `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` on Linux Wayland if not already present.
pub fn apply_linux_wayland_webkit_safeguard() -> bool {
    let wayland_display = env::var("WAYLAND_DISPLAY").ok();
    let xdg_session = env::var("XDG_SESSION_TYPE").ok();
    let existing = env::var(WEBKIT_SHM_ENV_KEY).ok();

    if should_force_webkit_shm(
        env::consts::OS,
        wayland_display.as_deref(),
        xdg_session.as_deref(),
        existing.as_deref(),
    ) {
        env::set_var(WEBKIT_SHM_ENV_KEY, "1");
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enables_shm_on_linux_wayland_when_unset() {
        assert!(should_force_webkit_shm(
            "linux",
            Some("wayland-1"),
            None,
            None
        ));
        assert!(should_force_webkit_shm(
            "linux",
            None,
            Some("wayland"),
            None
        ));
    }

    #[test]
    fn preserves_explicit_user_override_or_non_wayland_sessions() {
        assert!(!should_force_webkit_shm(
            "linux",
            Some("wayland-1"),
            Some("wayland"),
            Some("0")
        ));
        assert!(!should_force_webkit_shm("linux", None, Some("x11"), None));
        assert!(!should_force_webkit_shm(
            "macos",
            Some("wayland-1"),
            Some("wayland"),
            None
        ));
    }
}
