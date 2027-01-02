//! GitHub Release Update Checker & Linux 1-Click Update Helper.
//!
//! Queries GitHub Releases for `diononline-un/voice-harness`, detects the active Linux
//! installation channel (`AppImage`, `.deb`, `.rpm`, or Arch/source), selects the matching
//! release asset, and downloads update bundles atomically into `<config_dir>/updates/`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::service::VhService;
use crate::transcription::catalog::{
    build_loopback_aware_http_client, build_streaming_download_http_client,
    compute_download_percent_and_speed, DOWNLOAD_PROGRESS_THROTTLE,
};

pub const DEFAULT_GITHUB_REPO: &str = "diononline-un/voice-harness";
pub const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const DEFAULT_GITHUB_API_BASE: &str = "https://api.github.com";
const UPDATER_USER_AGENT: &str = "voice-harness-updater";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxInstallChannel {
    AppImage,
    Deb,
    Rpm,
    ArchOrSource,
    MacOsDmg,
    MacOsAppTarGz,
    WindowsMsi,
    WindowsNsis,
}

pub type InstallChannel = LinuxInstallChannel;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedManifestPlatformEntry {
    pub signature: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedLatestManifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub pub_date: String,
    pub platforms: std::collections::BTreeMap<String, UnifiedManifestPlatformEntry>,
}

/// Parses a multi-OS `latest.json` updater manifest and extracts the entry for `platform_key`
/// (`linux-x86_64`, `darwin-aarch64`, or `windows-x86_64`).
pub fn parse_unified_latest_manifest_json(
    raw: &str,
    platform_key: &str,
) -> VhResult<(String, UnifiedManifestPlatformEntry)> {
    let manifest: UnifiedLatestManifest = serde_json::from_str(raw)
        .map_err(|e| VhError::Validation(format!("Invalid unified latest.json manifest: {e}")))?;
    let entry = manifest.platforms.get(platform_key).cloned().ok_or_else(|| {
        VhError::NotFound(format!(
            "Platform '{platform_key}' not present in latest.json manifest"
        ))
    })?;
    Ok((normalize_version_display(&manifest.version), entry))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub install_channel: LinuxInstallChannel,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_sha256: Option<String>,
    pub linux_update_command: String,
    pub checked_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedUpdateBundle {
    pub version: String,
    pub file_path: String,
    pub bytes_downloaded: u64,
    pub install_channel: LinuxInstallChannel,
    pub next_step_message: String,
    pub applied_in_place: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub version: String,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub bytes_per_sec: u64,
    pub phase: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyUpdateOutcome {
    pub version: String,
    pub install_channel: LinuxInstallChannel,
    pub file_path: String,
    pub applied_in_place: bool,
    pub will_relaunch: bool,
    pub relaunch_binary: Option<String>,
    pub message: String,
    pub fallback_command: Option<String>,
}

/// Parses a SemVer string into `(major, minor, patch)`, stripping an optional leading
/// `v`/`V` and ignoring any pre-release (`-...`) or build metadata (`+...`) suffix.
pub fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = without_v.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn has_prerelease_suffix(raw: &str) -> bool {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = without_v.split('+').next().unwrap_or(without_v);
    without_build.contains('-')
}

fn normalize_version_display(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_string()
}

/// Returns `true` when `latest` represents a strictly newer SemVer version than `current`.
///
/// For equal `(major, minor, patch)` tuples, a stable release (no `-...` pre-release tag)
/// is considered newer than a pre-release build (e.g. `1.6.0-rc1` -> `1.6.0`).
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver_tuple(current), parse_semver_tuple(latest)) else {
        return false;
    };
    if lat != cur {
        return lat > cur;
    }
    has_prerelease_suffix(current) && !has_prerelease_suffix(latest)
}

fn detect_linux_install_channel_from(
    appimage_env: Option<&str>,
    current_exe: Option<&Path>,
    has_debian_version: bool,
    has_rpm_release: bool,
) -> LinuxInstallChannel {
    if appimage_env
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return LinuxInstallChannel::AppImage;
    }

    let exe_under_usr = current_exe
        .map(|exe| exe.starts_with("/usr"))
        .unwrap_or(false);

    if exe_under_usr && has_debian_version {
        return LinuxInstallChannel::Deb;
    }

    if exe_under_usr && has_rpm_release {
        return LinuxInstallChannel::Rpm;
    }

    LinuxInstallChannel::ArchOrSource
}

/// Detects the Linux packaging channel used by the running executable.
pub fn detect_linux_install_channel() -> LinuxInstallChannel {
    let appimage_env = std::env::var("APPIMAGE").ok();
    let current_exe = std::env::current_exe().ok();
    let has_debian_version = Path::new("/etc/debian_version").exists();
    let has_rpm_release =
        Path::new("/etc/fedora-release").exists() || Path::new("/etc/redhat-release").exists();

    detect_linux_install_channel_from(
        appimage_env.as_deref(),
        current_exe.as_deref(),
        has_debian_version,
        has_rpm_release,
    )
}

/// Detects the packaging channel across Linux, macOS, and Windows.
pub fn detect_install_channel() -> InstallChannel {
    #[cfg(target_os = "macos")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if exe.to_string_lossy().contains(".app/Contents/MacOS") {
                return InstallChannel::MacOsAppTarGz;
            }
        }
        return InstallChannel::MacOsDmg;
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                if parent.join("uninstall.exe").is_file() {
                    return InstallChannel::WindowsNsis;
                }
            }
        }
        return InstallChannel::WindowsMsi;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        detect_linux_install_channel()
    }
}

fn asset_has_extension(name: &str, ext_lower: &str) -> bool {
    name.trim().to_ascii_lowercase().ends_with(ext_lower)
}

/// Selects the best GitHub release asset `(name, download_url, size_bytes)` for `channel`.
pub fn select_release_asset_for_channel(
    assets: &[(String, String, u64)],
    channel: LinuxInstallChannel,
) -> Option<(String, String, u64)> {
    let preferred_exts: &[&str] = match channel {
        LinuxInstallChannel::AppImage => &[".appimage", ".deb"],
        LinuxInstallChannel::Deb => &[".deb", ".appimage"],
        LinuxInstallChannel::Rpm => &[".rpm", ".appimage", ".deb"],
        LinuxInstallChannel::ArchOrSource => &[".appimage", ".deb"],
        LinuxInstallChannel::MacOsAppTarGz => &[".app.tar.gz", ".dmg"],
        LinuxInstallChannel::MacOsDmg => &[".dmg", ".app.tar.gz"],
        LinuxInstallChannel::WindowsNsis => &["-setup.exe", ".exe", ".msi"],
        LinuxInstallChannel::WindowsMsi => &[".msi", "-setup.exe", ".exe"],
    };

    for ext in preferred_exts {
        if let Some(found) = assets
            .iter()
            .find(|(name, url, _)| !url.trim().is_empty() && asset_has_extension(name, ext))
        {
            return Some(found.clone());
        }
    }

    None
}

fn shell_quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b'~')
        })
    {
        return arg.to_string();
    }
    let escaped = arg.replace('\'', "'\\''");
    format!("'{escaped}'")
}

fn format_local_target_path(
    asset_name: Option<&str>,
    downloaded_path: Option<&str>,
    default_filename: &str,
) -> String {
    if let Some(path) = downloaded_path.map(str::trim).filter(|s| !s.is_empty()) {
        if path.starts_with('/') || path.starts_with("./") || path.starts_with("../") {
            return shell_quote(path);
        }
        return shell_quote(&format!("./{path}"));
    }

    let name = asset_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_filename);
    if name.starts_with('/') || name.starts_with("./") || name.starts_with("../") {
        shell_quote(name)
    } else {
        shell_quote(&format!("./{name}"))
    }
}

/// Builds a ready-to-run shell/installer command for the release asset.
pub fn build_linux_update_command(
    channel: LinuxInstallChannel,
    asset_name: Option<&str>,
    downloaded_path: Option<&str>,
) -> String {
    match channel {
        LinuxInstallChannel::AppImage => {
            let target =
                format_local_target_path(asset_name, downloaded_path, "voice-harness.AppImage");
            format!("chmod +x {target} && {target}")
        }
        LinuxInstallChannel::Deb => {
            let target = format_local_target_path(asset_name, downloaded_path, "voice-harness.deb");
            format!("sudo apt install -y {target}")
        }
        LinuxInstallChannel::Rpm => {
            let target = format_local_target_path(asset_name, downloaded_path, "voice-harness.rpm");
            format!("sudo dnf install -y {target}")
        }
        LinuxInstallChannel::MacOsDmg => {
            let target = format_local_target_path(asset_name, downloaded_path, "VoiceHarness.dmg");
            format!("open {target}")
        }
        LinuxInstallChannel::MacOsAppTarGz => {
            let target =
                format_local_target_path(asset_name, downloaded_path, "VoiceHarness.app.tar.gz");
            format!("tar -xzf {target} -C /Applications")
        }
        LinuxInstallChannel::WindowsMsi => {
            let target = format_local_target_path(asset_name, downloaded_path, "VoiceHarness.msi");
            format!("msiexec /i {target}")
        }
        LinuxInstallChannel::WindowsNsis => {
            let target =
                format_local_target_path(asset_name, downloaded_path, "VoiceHarness-setup.exe");
            format!("Start-Process {target}")
        }
        LinuxInstallChannel::ArchOrSource => {
            let candidate = downloaded_path
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| asset_name.map(str::trim).filter(|s| !s.is_empty()));
            if let Some(name) = candidate {
                if asset_has_extension(name, ".appimage") {
                    let target = format_local_target_path(
                        asset_name,
                        downloaded_path,
                        "voice-harness.AppImage",
                    );
                    return format!("chmod +x {target} && {target}");
                }
            }
            "git pull --ff-only && cargo build --release".to_string()
        }
    }
}

fn normalize_sha256_hex(raw: &str) -> VhResult<String> {
    let trimmed = raw.trim();
    let hex = if trimmed
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("sha256:"))
    {
        &trimmed[7..]
    } else {
        trimmed
    };
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(VhError::Provider(
            "Invalid SHA-256 digest format for update asset".into(),
        ));
    }
    Ok(hex.to_ascii_lowercase())
}

fn extract_asset_sha256(item: &serde_json::Value) -> VhResult<Option<String>> {
    let Some(raw) = item.get("digest").and_then(|v| v.as_str()).map(str::trim) else {
        return Ok(None);
    };
    if raw.is_empty() {
        return Ok(None);
    }
    if raw
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("sha256:"))
    {
        return normalize_sha256_hex(raw).map(Some);
    }
    Ok(None)
}

fn sha256_finalize_hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn open_regular_file_no_follow(path: &Path) -> VhResult<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(VhError::Validation(format!(
            "Update bundle path '{}' is not a regular file",
            path.display()
        )));
    }
    Ok(file)
}

fn verify_file_sha256_no_follow(path: &Path, expected_sha256: &str) -> VhResult<()> {
    let expected = normalize_sha256_hex(expected_sha256)?;
    let mut file = open_regular_file_no_follow(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = sha256_finalize_hex(hasher);
    if actual != expected {
        return Err(VhError::Provider(format!(
            "Update bundle SHA-256 checksum mismatch (expected {expected}, got {actual})"
        )));
    }
    Ok(())
}

/// Parses a GitHub Releases API JSON payload (`/repos/{owner}/{repo}/releases/latest`)
/// into a normalized [`AppUpdateInfo`] structure.
pub fn parse_github_release_json(
    body: &serde_json::Value,
    current_version: &str,
    channel: LinuxInstallChannel,
    now: DateTime<Utc>,
) -> VhResult<AppUpdateInfo> {
    let tag_name = body
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            VhError::Provider("GitHub release payload is missing a valid 'tag_name' field".into())
        })?;

    let latest_version = normalize_version_display(tag_name);
    let normalized_current = normalize_version_display(current_version);
    let update_available = is_newer_version(&normalized_current, &latest_version);

    let release_name = body
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| tag_name.to_string());

    let release_url = body
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases/tag/{tag_name}")
        });

    let release_notes = body
        .get("body")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let published_at = body
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut asset_digests: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    let assets: Vec<(String, String, u64)> =
        if let Some(items) = body.get("assets").and_then(|v| v.as_array()) {
            let mut parsed = Vec::new();
            for item in items {
                let Some(name) = item.get("name").and_then(|v| v.as_str()).map(str::trim) else {
                    continue;
                };
                let Some(url) = item
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                else {
                    continue;
                };
                if name.is_empty() || url.is_empty() {
                    continue;
                }
                let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                if let Some(sha) = extract_asset_sha256(item)? {
                    asset_digests.insert(name.to_string(), sha);
                }
                parsed.push((name.to_string(), url.to_string(), size));
            }
            parsed
        } else {
            Vec::new()
        };

    let selected = select_release_asset_for_channel(&assets, channel);
    let (asset_name, asset_download_url, asset_size_bytes, asset_sha256) = match selected {
        Some((name, url, size)) => {
            let sha = asset_digests.remove(&name);
            (Some(name), Some(url), Some(size), sha)
        }
        None => (None, None, None, None),
    };

    let linux_update_command = build_linux_update_command(channel, asset_name.as_deref(), None);

    Ok(AppUpdateInfo {
        current_version: normalized_current,
        latest_version,
        update_available,
        release_name,
        release_url,
        release_notes,
        published_at,
        install_channel: channel,
        asset_name,
        asset_download_url,
        asset_size_bytes,
        asset_sha256,
        linux_update_command,
        checked_at: now.to_rfc3339(),
    })
}

fn sanitize_asset_filename(asset_name: Option<&str>, download_url: &str) -> VhResult<String> {
    let raw = asset_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            download_url
                .split('?')
                .next()
                .and_then(|u| u.rsplit('/').next())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .ok_or_else(|| VhError::Validation("Update asset is missing a valid filename".into()))?;

    if raw.contains('/') || raw.contains('\\') || raw == "." || raw == ".." {
        return Err(VhError::Validation(format!(
            "Unsafe update asset filename '{raw}'"
        )));
    }

    let file_name = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or_else(|| VhError::Validation(format!("Unsafe update asset filename '{raw}'")))?;

    Ok(file_name.to_string())
}

#[cfg(unix)]
async fn set_executable_permissions(path: &Path) -> VhResult<()> {
    use std::os::unix::fs::PermissionsExt;
    tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).await?;
    Ok(())
}

#[cfg(not(unix))]
async fn set_executable_permissions(_path: &Path) -> VhResult<()> {
    Ok(())
}

async fn try_apply_appimage_in_place(downloaded_path: &Path, target_appimage: &Path) -> bool {
    let resolved_target = match tokio::fs::symlink_metadata(target_appimage).await {
        Ok(meta) if meta.file_type().is_symlink() => {
            match tokio::fs::canonicalize(target_appimage).await {
                Ok(canon) => canon,
                Err(_) => return false,
            }
        }
        Ok(_) => target_appimage.to_path_buf(),
        Err(_) => return false,
    };

    let Ok(meta) = tokio::fs::metadata(&resolved_target).await else {
        return false;
    };
    if !meta.is_file() || meta.permissions().readonly() {
        return false;
    }
    let Some(parent) = resolved_target.parent() else {
        return false;
    };
    let Some(file_name) = resolved_target.file_name().and_then(|s| s.to_str()) else {
        return false;
    };

    let staged_path = parent.join(format!(".{file_name}.vh-update.part"));
    if tokio::fs::copy(downloaded_path, &staged_path)
        .await
        .is_err()
    {
        let _ = tokio::fs::remove_file(&staged_path).await;
        return false;
    }

    if set_executable_permissions(&staged_path).await.is_err() {
        let _ = tokio::fs::remove_file(&staged_path).await;
        return false;
    }

    if tokio::fs::rename(&staged_path, &resolved_target)
        .await
        .is_err()
    {
        let _ = tokio::fs::remove_file(&staged_path).await;
        return false;
    }

    true
}

fn try_copy_replace_sync(src: &Path, dst: &Path) -> VhResult<()> {
    let parent = dst
        .parent()
        .ok_or_else(|| VhError::Validation("Target AppImage path has no parent directory".into()))?;
    std::fs::create_dir_all(parent)?;
    let file_name = dst
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| VhError::Validation("Target AppImage path has no filename".into()))?;
    let staged_path = parent.join(format!(".{file_name}.vh-update.part"));
    if let Err(err) = std::fs::copy(src, &staged_path) {
        let _ = std::fs::remove_file(&staged_path);
        return Err(err.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(err) =
            std::fs::set_permissions(&staged_path, std::fs::Permissions::from_mode(0o755))
        {
            let _ = std::fs::remove_file(&staged_path);
            return Err(err.into());
        }
    }
    if let Err(err) = std::fs::rename(&staged_path, dst) {
        let _ = std::fs::remove_file(&staged_path);
        return Err(err.into());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxPromotionEnv {
    pub xdg_data_home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub home_dir: Option<PathBuf>,
    pub system_desktop_dirs: Vec<PathBuf>,
}

impl LinuxPromotionEnv {
    pub fn from_process_env() -> Self {
        let non_empty_path = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        };
        Self {
            xdg_data_home: non_empty_path("XDG_DATA_HOME"),
            xdg_config_home: non_empty_path("XDG_CONFIG_HOME"),
            home_dir: non_empty_path("HOME"),
            system_desktop_dirs: vec![
                PathBuf::from("/usr/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
            ],
        }
    }

    fn data_root(&self) -> Option<PathBuf> {
        self.xdg_data_home
            .clone()
            .or_else(|| self.home_dir.as_ref().map(|h| h.join(".local/share")))
    }

    fn config_root(&self) -> Option<PathBuf> {
        self.xdg_config_home
            .clone()
            .or_else(|| self.home_dir.as_ref().map(|h| h.join(".config")))
    }
}

/// Returns the versionless stable user AppImage path (`<data_root>/voice-harness/VoiceHarness.AppImage`).
pub fn resolve_stable_user_appimage_path(
    xdg_data_home: Option<&Path>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    let data_root = xdg_data_home
        .map(Path::to_path_buf)
        .or_else(|| home_dir.map(|h| h.join(".local/share")))?;
    Some(data_root.join("voice-harness").join("VoiceHarness.AppImage"))
}

fn quote_desktop_exec_path(exec_path: &str) -> String {
    let trimmed = exec_path.trim();
    if trimmed.chars().any(|c| c.is_whitespace() || c == '"') {
        let escaped = trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        trimmed.to_string()
    }
}

fn split_desktop_exec_args(exec_value: &str) -> &str {
    let trimmed = exec_value.trim_start();
    if let Some(after_quote) = trimmed.strip_prefix('"') {
        let mut escaped = false;
        for (idx, ch) in after_quote.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return after_quote[idx + 1..].trim();
            }
        }
        ""
    } else {
        match trimmed.find(char::is_whitespace) {
            Some(pos) => trimmed[pos..].trim(),
            None => "",
        }
    }
}

/// Rewrites `Exec=` in a `.desktop` entry belonging to Voice Harness while preserving trailing flags.
/// Returns `Some(updated)` only when the entry belongs to Voice Harness and actually changed.
pub fn rewrite_desktop_entry_exec(content: &str, new_exec_path: &str) -> Option<String> {
    let lower_matches_vh = content.lines().any(|line| {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("Name=") {
            return val.to_ascii_lowercase().contains("voice harness");
        }
        if let Some(val) = trimmed.strip_prefix("Exec=") {
            let lower = val.to_ascii_lowercase();
            return lower.contains("voice-harness")
                || lower.contains("voice.harness")
                || lower.contains("voice harness");
        }
        false
    });
    if !lower_matches_vh {
        return None;
    }

    let quoted_new = quote_desktop_exec_path(new_exec_path);
    let mut changed = false;
    let mut out_lines = Vec::new();
    for line in content.lines() {
        if let Some(exec_val) = line.strip_prefix("Exec=") {
            let trailing = split_desktop_exec_args(exec_val);
            let replacement = if trailing.is_empty() {
                format!("Exec={quoted_new}")
            } else {
                format!("Exec={quoted_new} {trailing}")
            };
            if replacement != line {
                changed = true;
            }
            out_lines.push(replacement);
        } else {
            out_lines.push(line.to_string());
        }
    }

    if !changed {
        return None;
    }
    let mut updated = out_lines.join("\n");
    if content.ends_with('\n') {
        updated.push('\n');
    }
    Some(updated)
}

/// Renders a user-level `.desktop` entry pointing at `exec_path`.
pub fn render_user_app_desktop_entry(exec_path: &str) -> String {
    let exec_token = quote_desktop_exec_path(exec_path);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Voice Harness\n\
         Comment=Local-first AI voice capture, transcription, and archive\n\
         Exec={exec_token}\n\
         Icon=voice-harness\n\
         StartupWMClass=voice-harness\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Utility;\n"
    )
}

fn rewrite_matching_desktop_files_in_dir(dir: &Path, new_exec_str: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut updated_count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("desktop") || !path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(updated) = rewrite_desktop_entry_exec(&raw, new_exec_str) {
            if std::fs::write(&path, updated).is_ok() {
                updated_count += 1;
            }
        }
    }
    updated_count
}

fn dir_contains_matching_desktop_entry(dir: &Path, new_exec_str: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("desktop") || !path.is_file() {
            return false;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return false;
        };
        rewrite_desktop_entry_exec(&raw, new_exec_str).is_some()
            || raw.to_ascii_lowercase().contains("voice harness")
            || raw.to_ascii_lowercase().contains("voice-harness")
    })
}

/// Synchronizes Linux user `.desktop` launchers, autostart entries, XDG overrides, and
/// `~/.local/bin/voice-harness` symlink to point at `new_exec_path`.
pub fn sync_linux_desktop_launchers(new_exec_path: &Path, env: &LinuxPromotionEnv) -> usize {
    let new_exec_str = new_exec_path.to_string_lossy();
    let mut updated = 0usize;

    if let Some(data_root) = env.data_root() {
        let apps_dir = data_root.join("applications");
        let matched_existing = dir_contains_matching_desktop_entry(&apps_dir, &new_exec_str);
        updated += rewrite_matching_desktop_files_in_dir(&apps_dir, &new_exec_str);

        let system_candidates: Vec<&str> = ["Voice Harness.desktop", "voice-harness.desktop"]
            .into_iter()
            .filter(|name| {
                env.system_desktop_dirs
                    .iter()
                    .any(|sys_dir| sys_dir.join(name).is_file())
            })
            .collect();

        if std::fs::create_dir_all(&apps_dir).is_ok() {
            let entry_content = render_user_app_desktop_entry(&new_exec_str);
            if !system_candidates.is_empty() {
                for filename in system_candidates {
                    let override_path = apps_dir.join(filename);
                    if !override_path.exists()
                        && std::fs::write(&override_path, &entry_content).is_ok()
                    {
                        updated += 1;
                    }
                }
            } else if !matched_existing {
                let default_path = apps_dir.join("Voice Harness.desktop");
                if std::fs::write(&default_path, &entry_content).is_ok() {
                    updated += 1;
                }
            }
        }
    }

    if let Some(config_root) = env.config_root() {
        let autostart_dir = config_root.join("autostart");
        updated += rewrite_matching_desktop_files_in_dir(&autostart_dir, &new_exec_str);
    }

    #[cfg(unix)]
    if let Some(home) = env.home_dir.as_deref() {
        let local_bin = home.join(".local/bin");
        if local_bin.is_dir() {
            let link_path = local_bin.join("voice-harness");
            let is_dir = std::fs::symlink_metadata(&link_path)
                .map(|m| m.is_dir())
                .unwrap_or(false);
            if !is_dir {
                let tmp_link = local_bin.join(".voice-harness.vh-link.tmp");
                let _ = std::fs::remove_file(&tmp_link);
                if std::os::unix::fs::symlink(new_exec_path, &tmp_link).is_ok() {
                    if std::fs::rename(&tmp_link, &link_path).is_ok() {
                        updated += 1;
                    } else {
                        let _ = std::fs::remove_file(&tmp_link);
                    }
                }
            }
        }
    }

    updated
}

/// Atomically installs `source_appimage` into the stable user path and syncs desktop launchers.
pub async fn promote_appimage_to_stable_install(
    source_appimage: &Path,
    env: &LinuxPromotionEnv,
) -> VhResult<PathBuf> {
    let stable_path =
        resolve_stable_user_appimage_path(env.xdg_data_home.as_deref(), env.home_dir.as_deref())
            .ok_or_else(|| {
                VhError::Validation("Could not resolve stable user AppImage directory".into())
            })?;

    let same_canonical = match (
        tokio::fs::canonicalize(source_appimage).await,
        tokio::fs::canonicalize(&stable_path).await,
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };

    if !same_canonical {
        let src = source_appimage.to_path_buf();
        let dst = stable_path.clone();
        tokio::task::spawn_blocking(move || try_copy_replace_sync(&src, &dst))
            .await
            .map_err(|e| VhError::Concurrency(format!("AppImage promotion task failed: {e}")))??;
    }

    let _ = sync_linux_desktop_launchers(&stable_path, env);
    Ok(stable_path)
}

/// Self-promotes a running AppImage launched out of `<config_dir>/updates/` (for example by an
/// older `v1.9.0` updater) to the versionless stable user path and updates all desktop launchers.
pub fn promote_running_update_appimage_if_needed_with_env(
    config_dir: &Path,
    running_appimage: Option<&Path>,
    env: &LinuxPromotionEnv,
) -> Option<PathBuf> {
    let running = running_appimage?.to_path_buf();
    if !running.is_file() {
        return None;
    }
    let updates_dir = config_dir.join("updates");
    let running_canon = std::fs::canonicalize(&running).unwrap_or_else(|_| running.clone());
    let updates_canon = std::fs::canonicalize(&updates_dir).unwrap_or(updates_dir);
    if !running_canon.starts_with(&updates_canon) {
        return None;
    }
    let stable_path =
        resolve_stable_user_appimage_path(env.xdg_data_home.as_deref(), env.home_dir.as_deref())?;
    let same_canonical = std::fs::canonicalize(&stable_path)
        .ok()
        .is_some_and(|st| st == running_canon);
    if !same_canonical {
        try_copy_replace_sync(&running, &stable_path).ok()?;
    }
    let _ = sync_linux_desktop_launchers(&stable_path, env);
    Some(stable_path)
}

/// Linux startup entrypoint for self-promoting an AppImage launched from `<config_dir>/updates/`.
pub fn promote_running_update_appimage_if_needed(config_dir: &Path) -> Option<PathBuf> {
    let running = std::env::var("APPIMAGE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let env = LinuxPromotionEnv::from_process_env();
    promote_running_update_appimage_if_needed_with_env(config_dir, running.as_deref(), &env)
}

async fn finalize_downloaded_bundle(
    info: &AppUpdateInfo,
    final_path: &Path,
    safe_name: &str,
    bytes_downloaded: u64,
    appimage_target: Option<&Path>,
) -> DownloadedUpdateBundle {
    let final_path_str = final_path.to_string_lossy().into_owned();

    if info.install_channel == LinuxInstallChannel::AppImage
        && asset_has_extension(safe_name, ".appimage")
    {
        if let Some(target_appimage) = appimage_target {
            if try_apply_appimage_in_place(final_path, target_appimage).await {
                let target_str = target_appimage.to_string_lossy().into_owned();
                return DownloadedUpdateBundle {
                    version: info.latest_version.clone(),
                    file_path: target_str.clone(),
                    bytes_downloaded,
                    install_channel: info.install_channel,
                    next_step_message: format!(
                        "Updated AppImage in place at {target_str}. Restart Voice Harness to launch v{}.",
                        info.latest_version
                    ),
                    applied_in_place: true,
                    asset_sha256: info.asset_sha256.clone(),
                };
            }

            let target_str = target_appimage.to_string_lossy();
            let swap_cmd = format!(
                "mv {} {} && {}",
                shell_quote(&final_path_str),
                shell_quote(&target_str),
                shell_quote(&target_str)
            );
            return DownloadedUpdateBundle {
                version: info.latest_version.clone(),
                file_path: final_path_str,
                bytes_downloaded,
                install_channel: info.install_channel,
                next_step_message: format!(
                    "Downloaded v{} to {}. Could not overwrite {} in place; swap manually with: {swap_cmd}",
                    info.latest_version,
                    final_path.display(),
                    target_appimage.display()
                ),
                applied_in_place: false,
                asset_sha256: info.asset_sha256.clone(),
            };
        }
    }

    let install_cmd =
        build_linux_update_command(info.install_channel, Some(safe_name), Some(&final_path_str));
    let next_step_message = format!(
        "Downloaded v{} to {}. Install or launch with: {install_cmd}",
        info.latest_version, final_path_str
    );

    DownloadedUpdateBundle {
        version: info.latest_version.clone(),
        file_path: final_path_str,
        bytes_downloaded,
        install_channel: info.install_channel,
        next_step_message,
        applied_in_place: false,
        asset_sha256: info.asset_sha256.clone(),
    }
}

fn build_relaunch_spec_with_system_bin(
    bundle: &DownloadedUpdateBundle,
    appimage_env: Option<&str>,
    current_exe: Option<&Path>,
    system_bin: &Path,
) -> Option<(PathBuf, Vec<String>)> {
    let clean_appimage = appimage_env
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let clean_bundle_path = bundle.file_path.trim();

    match bundle.install_channel {
        LinuxInstallChannel::AppImage => {
            if bundle.applied_in_place {
                if let Some(target) = clean_appimage {
                    return Some((target, Vec::new()));
                }
            }
            if !clean_bundle_path.is_empty() && asset_has_extension(clean_bundle_path, ".appimage")
            {
                return Some((PathBuf::from(clean_bundle_path), Vec::new()));
            }
            if let Some(target) = clean_appimage {
                return Some((target, Vec::new()));
            }
            current_exe.map(|p| (p.to_path_buf(), Vec::new()))
        }
        LinuxInstallChannel::Deb | LinuxInstallChannel::Rpm => {
            if system_bin.is_file() {
                Some((system_bin.to_path_buf(), Vec::new()))
            } else {
                current_exe.map(|p| (p.to_path_buf(), Vec::new()))
            }
        }
        LinuxInstallChannel::ArchOrSource => {
            if !clean_bundle_path.is_empty() && asset_has_extension(clean_bundle_path, ".appimage")
            {
                Some((PathBuf::from(clean_bundle_path), Vec::new()))
            } else {
                current_exe.map(|p| (p.to_path_buf(), Vec::new()))
            }
        }
        LinuxInstallChannel::MacOsDmg
        | LinuxInstallChannel::MacOsAppTarGz
        | LinuxInstallChannel::WindowsMsi
        | LinuxInstallChannel::WindowsNsis => current_exe.map(|p| (p.to_path_buf(), Vec::new())),
    }
}

/// Computes the executable path and arguments to relaunch Voice Harness after applying `bundle`.
pub fn build_relaunch_spec(
    bundle: &DownloadedUpdateBundle,
    appimage_env: Option<&str>,
    current_exe: Option<&Path>,
) -> Option<(PathBuf, Vec<String>)> {
    build_relaunch_spec_with_system_bin(
        bundle,
        appimage_env,
        current_exe,
        Path::new("/usr/bin/voice-harness"),
    )
}

fn sanitize_appimage_env_list_with_appdir(raw: &str, appdir: Option<&str>) -> Option<String> {
    let clean_appdir = appdir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/'));
    let kept: Vec<&str> = raw
        .split(':')
        .map(str::trim)
        .filter(|entry| {
            !entry.is_empty()
                && !entry.starts_with("/tmp/.mount_")
                && !clean_appdir.is_some_and(|dir| entry.starts_with(dir))
        })
        .collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join(":"))
    }
}

#[cfg(test)]
fn sanitize_appimage_env_list(raw: &str) -> Option<String> {
    sanitize_appimage_env_list_with_appdir(raw, None)
}

fn sanitize_version_for_filename(version: &str) -> String {
    let cleaned: String = version
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "latest".to_string()
    } else {
        cleaned
    }
}

fn is_private_owned_dir(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // SAFETY: geteuid has no preconditions and cannot fail.
        let euid = unsafe { libc::geteuid() };
        if meta.uid() != euid || (meta.permissions().mode() & 0o077) != 0 {
            return false;
        }
    }
    true
}

fn create_private_staging_dir() -> VhResult<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && is_private_owned_dir(p))
        .or_else(|| {
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
        })
        .unwrap_or_else(std::env::temp_dir);

    for _ in 0..4 {
        let candidate = base.join(format!("voice-harness-stage-{}", Uuid::new_v4()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Err(VhError::Provider(
        "Failed to create exclusive update staging directory".into(),
    ))
}

fn stage_package_sync(
    src: &Path,
    staging_file_name: &str,
    expected_sha256: Option<&str>,
) -> VhResult<(PathBuf, PathBuf)> {
    let expected = expected_sha256.map(normalize_sha256_hex).transpose()?;
    let staging_dir = create_private_staging_dir()?;
    let dst = staging_dir.join(staging_file_name);

    let copy_res = (|| -> VhResult<()> {
        let mut src_file = open_regular_file_no_follow(src)?;
        let mut dst_opts = std::fs::OpenOptions::new();
        dst_opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            dst_opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let mut dst_file = dst_opts.open(&dst)?;

        let mut hasher = Sha256::new();
        let mut buf = [0_u8; 64 * 1024];
        loop {
            let n = src_file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            dst_file.write_all(&buf[..n])?;
        }
        dst_file.sync_all()?;

        if let Some(ref exp) = expected {
            let actual = sha256_finalize_hex(hasher);
            if &actual != exp {
                return Err(VhError::Provider(format!(
                    "Update bundle SHA-256 checksum mismatch (expected {exp}, got {actual})"
                )));
            }
        }
        Ok(())
    })();

    if let Err(err) = copy_res {
        let _ = std::fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    Ok((staging_dir, dst))
}

async fn stage_package_for_privileged_install(
    src: &Path,
    staging_file_name: &str,
    expected_sha256: Option<&str>,
) -> VhResult<(PathBuf, PathBuf)> {
    let src = src.to_path_buf();
    let file_name = staging_file_name.to_string();
    let expected = expected_sha256.map(str::to_string);
    tokio::task::spawn_blocking(move || stage_package_sync(&src, &file_name, expected.as_deref()))
        .await
        .map_err(|e| VhError::Concurrency(format!("Staging task failed: {e}")))?
}

/// Spawns `binary` as a detached process with null stdio and stale AppImage mount environment
/// variables cleared so a relaunched `.AppImage` mounts cleanly into a fresh runtime directory.
pub fn spawn_detached_relaunch(binary: &Path, args: &[String]) -> VhResult<()> {
    if binary.as_os_str().is_empty() {
        return Err(VhError::Validation(
            "Relaunch binary path cannot be empty".into(),
        ));
    }

    let current_appdir = std::env::var("APPDIR").ok();
    let mut cmd = std::process::Command::new(binary);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    for key in [
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "APPIMAGE_EXTRACT_AND_RUN",
        "GTK_DATA_PREFIX",
        "GTK_EXE_PREFIX",
        "GTK_PATH",
        "GTK_IM_MODULE_FILE",
        "GDK_PIXBUF_MODULE_FILE",
        "GSETTINGS_SCHEMA_DIR",
        "GIO_MODULE_DIR",
        "GST_PLUGIN_SCANNER",
        "GST_PLUGIN_SCANNER_1_0",
        "GST_PTP_HELPER_1_0",
        "GST_REGISTRY_REUSE_PLUGIN_SCANNER",
        "GST_REGISTRY_1_0",
    ] {
        cmd.env_remove(key);
    }

    for key in [
        "LD_LIBRARY_PATH",
        "GIO_EXTRA_MODULES",
        "GI_TYPELIB_PATH",
        "XDG_DATA_DIRS",
        "QT_PLUGIN_PATH",
        "GST_PLUGIN_SYSTEM_PATH",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        "GST_PLUGIN_PATH",
        "GST_PLUGIN_PATH_1_0",
    ] {
        if let Ok(val) = std::env::var(key) {
            match sanitize_appimage_env_list_with_appdir(&val, current_appdir.as_deref()) {
                Some(cleaned) => {
                    cmd.env(key, cleaned);
                }
                None => {
                    cmd.env_remove(key);
                }
            }
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    cmd.spawn().map_err(|e| {
        VhError::Provider(format!(
            "Failed to spawn relaunch binary '{}': {e}",
            binary.display()
        ))
    })?;

    Ok(())
}

/// Spawns the relaunch binary described by an [`ApplyUpdateOutcome`] right before exiting the app.
pub fn execute_relaunch_for_outcome(outcome: &ApplyUpdateOutcome) -> VhResult<()> {
    if !outcome.will_relaunch {
        return Err(VhError::Validation(
            "Update outcome does not permit automatic relaunch".into(),
        ));
    }
    let binary = outcome
        .relaunch_binary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            VhError::Validation("Update outcome is missing a relaunch binary path".into())
        })?;
    spawn_detached_relaunch(Path::new(binary), &["--relaunch".to_string()])
}

fn find_executable_in_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        let Ok(meta) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if (meta.permissions().mode() & 0o111) == 0 {
                continue;
            }
        }
        return Some(candidate);
    }
    None
}

#[cfg(test)]
async fn apply_downloaded_update_with_env(
    bundle: &DownloadedUpdateBundle,
    appimage_env: Option<&str>,
    current_exe: Option<&Path>,
    pkexec_path: Option<&Path>,
    system_bin: &Path,
) -> VhResult<ApplyUpdateOutcome> {
    apply_downloaded_update_with_promotion(
        bundle,
        appimage_env,
        current_exe,
        pkexec_path,
        system_bin,
        None,
    )
    .await
}

async fn apply_downloaded_update_with_promotion(
    bundle: &DownloadedUpdateBundle,
    appimage_env: Option<&str>,
    current_exe: Option<&Path>,
    pkexec_path: Option<&Path>,
    system_bin: &Path,
    promotion_env: Option<&LinuxPromotionEnv>,
) -> VhResult<ApplyUpdateOutcome> {
    let fallback_cmd =
        build_linux_update_command(bundle.install_channel, None, Some(&bundle.file_path));

    if bundle.applied_in_place {
        let relaunch_binary =
            build_relaunch_spec_with_system_bin(bundle, appimage_env, current_exe, system_bin)
                .map(|(p, _)| p.to_string_lossy().into_owned());
        if bundle.install_channel == LinuxInstallChannel::AppImage {
            if let (Some(env), Some(ref relaunch)) = (promotion_env, &relaunch_binary) {
                let _ = sync_linux_desktop_launchers(Path::new(relaunch), env);
            }
        }
        let will_relaunch = relaunch_binary.is_some();
        return Ok(ApplyUpdateOutcome {
            version: bundle.version.clone(),
            install_channel: bundle.install_channel,
            file_path: bundle.file_path.clone(),
            applied_in_place: true,
            will_relaunch,
            relaunch_binary,
            message: if will_relaunch {
                format!(
                    "Updated to v{} in place. Ready to relaunch Voice Harness.",
                    bundle.version
                )
            } else {
                bundle.next_step_message.clone()
            },
            fallback_command: if will_relaunch {
                None
            } else {
                Some(fallback_cmd)
            },
        });
    }

    match bundle.install_channel {
        LinuxInstallChannel::AppImage => {
            let bundle_path = Path::new(&bundle.file_path);
            if asset_has_extension(&bundle.file_path, ".appimage") && bundle_path.is_file() {
                if let Some(ref expected_sha) = bundle.asset_sha256 {
                    verify_file_sha256_no_follow(bundle_path, expected_sha)?;
                }
                if let Some(target) = appimage_env
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(Path::new)
                {
                    if try_apply_appimage_in_place(bundle_path, target).await {
                        if let Some(env) = promotion_env {
                            let _ = sync_linux_desktop_launchers(target, env);
                        }
                        let target_str = target.to_string_lossy().into_owned();
                        return Ok(ApplyUpdateOutcome {
                            version: bundle.version.clone(),
                            install_channel: bundle.install_channel,
                            file_path: target_str.clone(),
                            applied_in_place: true,
                            will_relaunch: true,
                            relaunch_binary: Some(target_str),
                            message: format!(
                                "Updated AppImage in place to v{}. Ready to relaunch.",
                                bundle.version
                            ),
                            fallback_command: None,
                        });
                    }
                }
                if let Some(env) = promotion_env {
                    if let Ok(stable_path) =
                        promote_appimage_to_stable_install(bundle_path, env).await
                    {
                        let stable_str = stable_path.to_string_lossy().into_owned();
                        return Ok(ApplyUpdateOutcome {
                            version: bundle.version.clone(),
                            install_channel: bundle.install_channel,
                            file_path: stable_str.clone(),
                            applied_in_place: true,
                            will_relaunch: true,
                            relaunch_binary: Some(stable_str.clone()),
                            message: format!(
                                "Installed v{} persistently to {stable_str} and updated desktop launchers.",
                                bundle.version
                            ),
                            fallback_command: None,
                        });
                    }
                }
                set_executable_permissions(bundle_path).await?;
                return Ok(ApplyUpdateOutcome {
                    version: bundle.version.clone(),
                    install_channel: bundle.install_channel,
                    file_path: bundle.file_path.clone(),
                    applied_in_place: false,
                    will_relaunch: true,
                    relaunch_binary: Some(bundle.file_path.clone()),
                    message: format!(
                        "Downloaded v{} AppImage is executable and ready to relaunch.",
                        bundle.version
                    ),
                    fallback_command: Some(fallback_cmd),
                });
            }

            Ok(ApplyUpdateOutcome {
                version: bundle.version.clone(),
                install_channel: bundle.install_channel,
                file_path: bundle.file_path.clone(),
                applied_in_place: false,
                will_relaunch: false,
                relaunch_binary: None,
                message: bundle.next_step_message.clone(),
                fallback_command: Some(fallback_cmd),
            })
        }
        LinuxInstallChannel::Deb | LinuxInstallChannel::Rpm => {
            let Some(pkexec) = pkexec_path else {
                return Ok(ApplyUpdateOutcome {
                    version: bundle.version.clone(),
                    install_channel: bundle.install_channel,
                    file_path: bundle.file_path.clone(),
                    applied_in_place: false,
                    will_relaunch: false,
                    relaunch_binary: None,
                    message: format!(
                        "pkexec is not available for automatic package installation. Install v{} manually with: {fallback_cmd}",
                        bundle.version
                    ),
                    fallback_command: Some(fallback_cmd),
                });
            };

            let (ext, pkg_mgr) = match bundle.install_channel {
                LinuxInstallChannel::Deb => ("deb", "apt-get"),
                LinuxInstallChannel::Rpm => ("rpm", "dnf"),
                _ => unreachable!(),
            };

            let safe_version = sanitize_version_for_filename(&bundle.version);
            let staged_file_name = format!("voice-harness-update-{safe_version}.{ext}");
            let (staging_dir, staged_pkg_path) = match stage_package_for_privileged_install(
                Path::new(&bundle.file_path),
                &staged_file_name,
                bundle.asset_sha256.as_deref(),
            )
            .await
            {
                Ok(paths) => paths,
                Err(err) => {
                    return Ok(ApplyUpdateOutcome {
                        version: bundle.version.clone(),
                        install_channel: bundle.install_channel,
                        file_path: bundle.file_path.clone(),
                        applied_in_place: false,
                        will_relaunch: false,
                        relaunch_binary: None,
                        message: format!(
                            "Could not stage package bundle for automatic installation ({err}). Run manually: {fallback_cmd}"
                        ),
                        fallback_command: Some(fallback_cmd),
                    });
                }
            };
            let staged_path_str = staged_pkg_path.to_string_lossy().into_owned();

            let args: Vec<&str> = match bundle.install_channel {
                LinuxInstallChannel::Deb => vec![
                    "env",
                    "DEBIAN_FRONTEND=noninteractive",
                    "apt-get",
                    "install",
                    "-y",
                    &staged_path_str,
                ],
                LinuxInstallChannel::Rpm => vec!["dnf", "install", "-y", &staged_path_str],
                _ => unreachable!(),
            };

            let output = tokio::process::Command::new(pkexec)
                .args(&args)
                .output()
                .await;

            let _ = tokio::fs::remove_dir_all(&staging_dir).await;

            match output {
                Ok(out) if out.status.success() => {
                    let relaunch_binary = build_relaunch_spec_with_system_bin(
                        bundle,
                        appimage_env,
                        current_exe,
                        system_bin,
                    )
                    .map(|(p, _)| p.to_string_lossy().into_owned());
                    let will_relaunch = relaunch_binary.is_some();
                    Ok(ApplyUpdateOutcome {
                        version: bundle.version.clone(),
                        install_channel: bundle.install_channel,
                        file_path: bundle.file_path.clone(),
                        applied_in_place: true,
                        will_relaunch,
                        relaunch_binary,
                        message: format!(
                            "Installed v{} via {pkg_mgr}. Ready to relaunch Voice Harness.",
                            bundle.version
                        ),
                        fallback_command: None,
                    })
                }
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let detail = stderr.trim();
                    let reason = if detail.is_empty() {
                        format!("exit status {}", out.status)
                    } else {
                        detail.chars().take(180).collect::<String>()
                    };
                    Ok(ApplyUpdateOutcome {
                        version: bundle.version.clone(),
                        install_channel: bundle.install_channel,
                        file_path: bundle.file_path.clone(),
                        applied_in_place: false,
                        will_relaunch: false,
                        relaunch_binary: None,
                        message: format!(
                            "Automatic package installation did not complete ({reason}). Run manually: {fallback_cmd}"
                        ),
                        fallback_command: Some(fallback_cmd),
                    })
                }
                Err(err) => Ok(ApplyUpdateOutcome {
                    version: bundle.version.clone(),
                    install_channel: bundle.install_channel,
                    file_path: bundle.file_path.clone(),
                    applied_in_place: false,
                    will_relaunch: false,
                    relaunch_binary: None,
                    message: format!(
                        "Could not invoke pkexec ({err}). Run manually: {fallback_cmd}"
                    ),
                    fallback_command: Some(fallback_cmd),
                }),
            }
        }
        LinuxInstallChannel::ArchOrSource => {
            if asset_has_extension(&bundle.file_path, ".appimage") {
                let bundle_path = Path::new(&bundle.file_path);
                if let Some(ref expected_sha) = bundle.asset_sha256 {
                    verify_file_sha256_no_follow(bundle_path, expected_sha)?;
                }
                if let Some(env) = promotion_env {
                    if let Ok(stable_path) =
                        promote_appimage_to_stable_install(bundle_path, env).await
                    {
                        let stable_str = stable_path.to_string_lossy().into_owned();
                        return Ok(ApplyUpdateOutcome {
                            version: bundle.version.clone(),
                            install_channel: bundle.install_channel,
                            file_path: stable_str.clone(),
                            applied_in_place: true,
                            will_relaunch: true,
                            relaunch_binary: Some(stable_str.clone()),
                            message: format!(
                                "Installed v{} persistently to {stable_str} and updated desktop launchers.",
                                bundle.version
                            ),
                            fallback_command: None,
                        });
                    }
                }
                set_executable_permissions(bundle_path).await?;
                Ok(ApplyUpdateOutcome {
                    version: bundle.version.clone(),
                    install_channel: bundle.install_channel,
                    file_path: bundle.file_path.clone(),
                    applied_in_place: false,
                    will_relaunch: true,
                    relaunch_binary: Some(bundle.file_path.clone()),
                    message: format!(
                        "Marked v{} AppImage executable and ready to relaunch.",
                        bundle.version
                    ),
                    fallback_command: Some(fallback_cmd),
                })
            } else {
                Ok(ApplyUpdateOutcome {
                    version: bundle.version.clone(),
                    install_channel: bundle.install_channel,
                    file_path: bundle.file_path.clone(),
                    applied_in_place: false,
                    will_relaunch: false,
                    relaunch_binary: None,
                    message: bundle.next_step_message.clone(),
                    fallback_command: Some(fallback_cmd),
                })
            }
        }
        LinuxInstallChannel::MacOsDmg
        | LinuxInstallChannel::MacOsAppTarGz
        | LinuxInstallChannel::WindowsMsi
        | LinuxInstallChannel::WindowsNsis => Ok(ApplyUpdateOutcome {
            version: bundle.version.clone(),
            install_channel: bundle.install_channel,
            file_path: bundle.file_path.clone(),
            applied_in_place: false,
            will_relaunch: false,
            relaunch_binary: None,
            message: format!(
                "Downloaded v{} installer. Run: {fallback_cmd}",
                bundle.version
            ),
            fallback_command: Some(fallback_cmd),
        }),
    }
}

impl VhService {
    /// Checks GitHub Releases (`{base}/repos/diononline-un/voice-harness/releases/latest`)
    /// for a newer Voice Harness version.
    ///
    /// When the repository has no published releases yet (HTTP 404), returns a clean
    /// [`AppUpdateInfo`] with `update_available: false` instead of an error.
    pub async fn check_for_app_update(
        &self,
        api_base_override: Option<&str>,
        now: DateTime<Utc>,
    ) -> VhResult<AppUpdateInfo> {
        let base = api_base_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_GITHUB_API_BASE)
            .trim_end_matches('/');
        let url = format!("{base}/repos/{DEFAULT_GITHUB_REPO}/releases/latest");
        let channel = detect_linux_install_channel();

        let client = build_loopback_aware_http_client(&url)?;
        let resp = client
            .get(&url)
            .header("User-Agent", UPDATER_USER_AGENT)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| {
                VhError::Provider(format!("Update check request failed for '{url}': {e}"))
            })?;

        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(AppUpdateInfo {
                current_version: CURRENT_APP_VERSION.to_string(),
                latest_version: CURRENT_APP_VERSION.to_string(),
                update_available: false,
                release_name: format!("v{CURRENT_APP_VERSION}"),
                release_url: format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases"),
                release_notes: "No GitHub releases published yet.".to_string(),
                published_at: None,
                install_channel: channel,
                asset_name: None,
                asset_download_url: None,
                asset_size_bytes: None,
                asset_sha256: None,
                linux_update_command: build_linux_update_command(channel, None, None),
                checked_at: now.to_rfc3339(),
            });
        }

        if !status.is_success() {
            return Err(VhError::Provider(format!(
                "GitHub update check returned HTTP {status} for '{url}'"
            )));
        }

        let payload: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Failed to decode GitHub release JSON: {e}")))?;

        parse_github_release_json(&payload, CURRENT_APP_VERSION, channel, now)
    }

    /// Downloads the release asset described by `info` atomically (`.part` -> rename) into
    /// `<config_dir>/updates/<asset_name>`, sets `0755` permissions on Unix for `.AppImage`
    /// assets, and optionally updates a writable `APPIMAGE` target in place.
    pub async fn download_app_update_asset(
        &self,
        info: &AppUpdateInfo,
    ) -> VhResult<DownloadedUpdateBundle> {
        self.download_app_update_asset_with_progress(info, |_| {})
            .await
    }

    /// Streams the release asset described by `info` into `<config_dir>/updates/<asset_name>`,
    /// emitting throttled (`>= 100ms`) [`UpdateDownloadProgress`] updates (`downloading` ->
    /// `applying` -> `ready`, or `error` on failure).
    pub async fn download_app_update_asset_with_progress<F>(
        &self,
        info: &AppUpdateInfo,
        mut on_progress: F,
    ) -> VhResult<DownloadedUpdateBundle>
    where
        F: FnMut(UpdateDownloadProgress) + Send,
    {
        let download_url = info
            .asset_download_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                VhError::Validation(
                    "No downloadable release asset URL is available for this update".into(),
                )
            })?;

        let safe_name = sanitize_asset_filename(info.asset_name.as_deref(), download_url)?;
        let updates_dir = self.config_dir().join("updates");
        tokio::fs::create_dir_all(&updates_dir).await?;

        let final_path = updates_dir.join(&safe_name);
        let part_path = updates_dir.join(format!("{safe_name}.part"));

        let client = build_streaming_download_http_client(download_url)?;
        let mut resp = match client
            .get(download_url)
            .header("User-Agent", UPDATER_USER_AGENT)
            .header("Accept", "application/octet-stream")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                on_progress(UpdateDownloadProgress {
                    version: info.latest_version.clone(),
                    bytes_downloaded: 0,
                    total_bytes: info.asset_size_bytes,
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Update bundle download request failed for '{download_url}': {e}"
                )));
            }
        };

        let status = resp.status();
        if !status.is_success() {
            on_progress(UpdateDownloadProgress {
                version: info.latest_version.clone(),
                bytes_downloaded: 0,
                total_bytes: info.asset_size_bytes,
                percent: 0.0,
                bytes_per_sec: 0,
                phase: "error".into(),
            });
            return Err(VhError::Provider(format!(
                "Update bundle download returned HTTP {status} for '{download_url}'"
            )));
        }

        let expected_sha256 = info
            .asset_sha256
            .as_deref()
            .map(normalize_sha256_hex)
            .transpose()?;

        let total_bytes = resp.content_length().or(info.asset_size_bytes);
        let _ = tokio::fs::remove_file(&part_path).await;
        let std_part_file = {
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
            }
            opts.open(&part_path)?
        };
        let mut file = tokio::fs::File::from_std(std_part_file);
        let mut hasher = Sha256::new();
        let mut bytes_downloaded: u64 = 0;

        let started_at = Instant::now();
        let mut last_emit = started_at;
        on_progress(UpdateDownloadProgress {
            version: info.latest_version.clone(),
            bytes_downloaded: 0,
            total_bytes,
            percent: 0.0,
            bytes_per_sec: 0,
            phase: "downloading".into(),
        });

        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if let Err(err) = file.write_all(&chunk).await {
                        drop(file);
                        let _ = tokio::fs::remove_file(&part_path).await;
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            bytes_downloaded,
                            total_bytes,
                            bytes_downloaded,
                            started_at.elapsed(),
                        );
                        on_progress(UpdateDownloadProgress {
                            version: info.latest_version.clone(),
                            bytes_downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "error".into(),
                        });
                        return Err(err.into());
                    }
                    hasher.update(&chunk);
                    bytes_downloaded = bytes_downloaded.saturating_add(chunk.len() as u64);
                    if last_emit.elapsed() >= DOWNLOAD_PROGRESS_THROTTLE {
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            bytes_downloaded,
                            total_bytes,
                            bytes_downloaded,
                            started_at.elapsed(),
                        );
                        on_progress(UpdateDownloadProgress {
                            version: info.latest_version.clone(),
                            bytes_downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "downloading".into(),
                        });
                        last_emit = Instant::now();
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    drop(file);
                    let _ = tokio::fs::remove_file(&part_path).await;
                    let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                        bytes_downloaded,
                        total_bytes,
                        bytes_downloaded,
                        started_at.elapsed(),
                    );
                    on_progress(UpdateDownloadProgress {
                        version: info.latest_version.clone(),
                        bytes_downloaded,
                        total_bytes,
                        percent,
                        bytes_per_sec,
                        phase: "error".into(),
                    });
                    return Err(VhError::Provider(format!(
                        "Update bundle download stream interrupted: {err}"
                    )));
                }
            }
        }

        file.flush().await?;
        drop(file);

        if bytes_downloaded == 0 {
            let _ = tokio::fs::remove_file(&part_path).await;
            on_progress(UpdateDownloadProgress {
                version: info.latest_version.clone(),
                bytes_downloaded: 0,
                total_bytes,
                percent: 0.0,
                bytes_per_sec: 0,
                phase: "error".into(),
            });
            return Err(VhError::Provider(
                "Downloaded update bundle was empty (0 bytes)".into(),
            ));
        }

        if let Some(expected_size) = info.asset_size_bytes.filter(|&s| s > 0) {
            if bytes_downloaded != expected_size {
                let _ = tokio::fs::remove_file(&part_path).await;
                on_progress(UpdateDownloadProgress {
                    version: info.latest_version.clone(),
                    bytes_downloaded,
                    total_bytes: Some(expected_size),
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Downloaded update bundle size mismatch (expected {expected_size} bytes, got {bytes_downloaded})"
                )));
            }
        }

        if let Some(ref expected_sha) = expected_sha256 {
            let actual_sha = sha256_finalize_hex(hasher);
            if &actual_sha != expected_sha {
                let _ = tokio::fs::remove_file(&part_path).await;
                on_progress(UpdateDownloadProgress {
                    version: info.latest_version.clone(),
                    bytes_downloaded,
                    total_bytes: Some(bytes_downloaded),
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Downloaded update bundle SHA-256 mismatch (expected {expected_sha}, got {actual_sha})"
                )));
            }
        }

        let (_, final_speed) = compute_download_percent_and_speed(
            bytes_downloaded,
            Some(bytes_downloaded),
            bytes_downloaded,
            started_at.elapsed(),
        );
        on_progress(UpdateDownloadProgress {
            version: info.latest_version.clone(),
            bytes_downloaded,
            total_bytes: Some(bytes_downloaded),
            percent: 100.0,
            bytes_per_sec: final_speed,
            phase: "applying".into(),
        });

        tokio::fs::rename(&part_path, &final_path).await?;

        if asset_has_extension(&safe_name, ".appimage") {
            set_executable_permissions(&final_path).await?;
        }

        let appimage_target = std::env::var("APPIMAGE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let bundle = finalize_downloaded_bundle(
            info,
            &final_path,
            &safe_name,
            bytes_downloaded,
            appimage_target.as_deref(),
        )
        .await;

        on_progress(UpdateDownloadProgress {
            version: info.latest_version.clone(),
            bytes_downloaded,
            total_bytes: Some(bytes_downloaded),
            percent: 100.0,
            bytes_per_sec: final_speed,
            phase: "ready".into(),
        });

        Ok(bundle)
    }

    /// Applies a downloaded update bundle for the active Linux channel (in-place AppImage swap,
    /// `pkexec apt/dnf install -y` for Deb/Rpm with clean fallback, or executable `.AppImage`
    /// launch for Arch/source) and returns the relaunch outcome without terminating the process.
    pub async fn apply_downloaded_update_for_relaunch(
        &self,
        bundle: &DownloadedUpdateBundle,
    ) -> VhResult<ApplyUpdateOutcome> {
        let appimage_env = std::env::var("APPIMAGE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let current_exe = std::env::current_exe().ok();
        let pkexec_path = find_executable_in_path("pkexec");
        #[cfg(target_os = "linux")]
        let promotion_env = Some(LinuxPromotionEnv::from_process_env());
        #[cfg(not(target_os = "linux"))]
        let promotion_env: Option<LinuxPromotionEnv> = None;

        apply_downloaded_update_with_promotion(
            bundle,
            appimage_env.as_deref(),
            current_exe.as_deref(),
            pkexec_path.as_deref(),
            Path::new("/usr/bin/voice-harness"),
            promotion_env.as_ref(),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use tempfile::TempDir;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    async fn spawn_one_shot_http_server(
        status_line: &'static str,
        content_type: &'static str,
        body: Vec<u8>,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_bytes = Vec::with_capacity(1024);
            let mut chunk = [0_u8; 1024];
            loop {
                let n = socket.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                req_bytes.extend_from_slice(&chunk[..n]);
                if req_bytes.windows(4).any(|w| w == b"\r\n\r\n") || req_bytes.len() >= 16_384 {
                    break;
                }
            }
            let req_text = String::from_utf8_lossy(&req_bytes).into_owned();

            let header = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
            let _ = socket.shutdown().await;
            req_text
        });

        (base_url, handle)
    }

    #[test]
    fn semver_parsing_and_comparison_handles_prefixes_and_prereleases() {
        assert_eq!(parse_semver_tuple("v1.6.0"), Some((1, 6, 0)));
        assert_eq!(parse_semver_tuple("V1.6.0"), Some((1, 6, 0)));
        assert_eq!(parse_semver_tuple("1.5.9"), Some((1, 5, 9)));
        assert_eq!(parse_semver_tuple("1.6.0-rc1"), Some((1, 6, 0)));
        assert_eq!(
            parse_semver_tuple("v2.3.4-beta.2+build.99"),
            Some((2, 3, 4))
        );
        assert_eq!(parse_semver_tuple(""), None);
        assert_eq!(parse_semver_tuple("1.6"), None);
        assert_eq!(parse_semver_tuple("1.6.0.1"), None);
        assert_eq!(parse_semver_tuple("not-a-version"), None);

        assert!(is_newer_version("1.5.9", "v1.6.0"));
        assert!(!is_newer_version("1.6.0", "1.6.0"));
        assert!(!is_newer_version("1.6.0", "v1.6.0"));
        assert!(!is_newer_version("1.6.0", "1.5.9"));
        assert!(!is_newer_version("1.6.0", "1.6.0-rc1"));
        assert!(is_newer_version("1.6.0-rc1", "1.6.0"));
        assert!(is_newer_version("1.5.9", "1.6.0-rc1"));
        assert!(!is_newer_version("1.6.0-rc1", "1.6.0-rc1"));
        assert!(!is_newer_version("bad", "1.6.0"));
    }

    #[test]
    fn detects_linux_install_channels_from_environment_and_paths() {
        assert_eq!(
            detect_linux_install_channel_from(
                Some("/opt/VoiceHarness.AppImage"),
                Some(Path::new("/usr/bin/voice-harness")),
                true,
                true
            ),
            LinuxInstallChannel::AppImage
        );
        assert_eq!(
            detect_linux_install_channel_from(
                None,
                Some(Path::new("/usr/bin/voice-harness")),
                true,
                false
            ),
            LinuxInstallChannel::Deb
        );
        assert_eq!(
            detect_linux_install_channel_from(
                None,
                Some(Path::new("/usr/bin/voice-harness")),
                false,
                true
            ),
            LinuxInstallChannel::Rpm
        );
        assert_eq!(
            detect_linux_install_channel_from(
                None,
                Some(Path::new("/home/user/target/release/voice-harness")),
                true,
                true
            ),
            LinuxInstallChannel::ArchOrSource
        );
        assert_eq!(
            detect_linux_install_channel_from(
                None,
                Some(Path::new("/usr/bin/voice-harness")),
                false,
                false
            ),
            LinuxInstallChannel::ArchOrSource
        );
    }

    #[test]
    fn selects_expected_release_asset_for_each_channel_with_fallbacks() {
        let full_assets = vec![
            (
                "voice-harness_1.7.0_amd64.AppImage.sig".to_string(),
                "https://example.test/appimage.sig".to_string(),
                256,
            ),
            (
                "voice-harness_1.7.0_amd64.AppImage".to_string(),
                "https://example.test/voice-harness.AppImage".to_string(),
                42_000_000,
            ),
            (
                "voice-harness_1.7.0_amd64.deb".to_string(),
                "https://example.test/voice-harness.deb".to_string(),
                18_000_000,
            ),
            (
                "voice-harness-1.7.0-1.x86_64.rpm".to_string(),
                "https://example.test/voice-harness.rpm".to_string(),
                19_000_000,
            ),
        ];

        assert_eq!(
            select_release_asset_for_channel(&full_assets, LinuxInstallChannel::AppImage)
                .map(|a| a.0),
            Some("voice-harness_1.7.0_amd64.AppImage".to_string())
        );
        assert_eq!(
            select_release_asset_for_channel(&full_assets, LinuxInstallChannel::Deb).map(|a| a.0),
            Some("voice-harness_1.7.0_amd64.deb".to_string())
        );
        assert_eq!(
            select_release_asset_for_channel(&full_assets, LinuxInstallChannel::Rpm).map(|a| a.0),
            Some("voice-harness-1.7.0-1.x86_64.rpm".to_string())
        );
        assert_eq!(
            select_release_asset_for_channel(&full_assets, LinuxInstallChannel::ArchOrSource)
                .map(|a| a.0),
            Some("voice-harness_1.7.0_amd64.AppImage".to_string())
        );

        let deb_only = vec![(
            "voice-harness_1.7.0_amd64.deb".to_string(),
            "https://example.test/voice-harness.deb".to_string(),
            18_000_000,
        )];
        assert_eq!(
            select_release_asset_for_channel(&deb_only, LinuxInstallChannel::Rpm).map(|a| a.0),
            Some("voice-harness_1.7.0_amd64.deb".to_string())
        );
        assert_eq!(
            select_release_asset_for_channel(&deb_only, LinuxInstallChannel::AppImage).map(|a| a.0),
            Some("voice-harness_1.7.0_amd64.deb".to_string())
        );
        assert_eq!(
            select_release_asset_for_channel(&[], LinuxInstallChannel::Deb),
            None
        );
    }

    #[test]
    fn builds_channel_specific_linux_update_commands() {
        assert_eq!(
            build_linux_update_command(
                LinuxInstallChannel::AppImage,
                Some("voice-harness_1.7.0_amd64.AppImage"),
                None
            ),
            "chmod +x ./voice-harness_1.7.0_amd64.AppImage && ./voice-harness_1.7.0_amd64.AppImage"
        );
        assert_eq!(
            build_linux_update_command(
                LinuxInstallChannel::Deb,
                Some("voice-harness_1.7.0_amd64.deb"),
                Some("/tmp/my updates/voice-harness_1.7.0_amd64.deb")
            ),
            "sudo apt install -y '/tmp/my updates/voice-harness_1.7.0_amd64.deb'"
        );
        assert_eq!(
            build_linux_update_command(
                LinuxInstallChannel::Rpm,
                Some("voice-harness-1.7.0-1.x86_64.rpm"),
                None
            ),
            "sudo dnf install -y ./voice-harness-1.7.0-1.x86_64.rpm"
        );
        assert_eq!(
            build_linux_update_command(LinuxInstallChannel::ArchOrSource, None, None),
            "git pull --ff-only && cargo build --release"
        );
    }

    #[test]
    fn parses_github_release_json_and_roundtrips_serde() {
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 23, 0, 0).unwrap();
        let payload = serde_json::json!({
            "tag_name": "v1.7.0",
            "name": "Voice Harness v1.7.0",
            "html_url": "https://github.com/diononline-un/voice-harness/releases/tag/v1.7.0",
            "body": "Added Linux updater and archive export improvements.",
            "published_at": "2026-12-26T22:30:00Z",
            "assets": [
                {
                    "name": "voice-harness_1.7.0_amd64.AppImage",
                    "browser_download_url": "https://github.com/diononline-un/voice-harness/releases/download/v1.7.0/voice-harness_1.7.0_amd64.AppImage",
                    "size": 52428800
                },
                {
                    "name": "voice-harness_1.7.0_amd64.deb",
                    "browser_download_url": "https://github.com/diononline-un/voice-harness/releases/download/v1.7.0/voice-harness_1.7.0_amd64.deb",
                    "size": 21000000
                }
            ]
        });

        let info = parse_github_release_json(&payload, "1.6.0", LinuxInstallChannel::Deb, now)
            .expect("valid release payload");

        assert_eq!(info.current_version, "1.6.0");
        assert_eq!(info.latest_version, "1.7.0");
        assert!(info.update_available);
        assert_eq!(info.release_name, "Voice Harness v1.7.0");
        assert_eq!(info.install_channel, LinuxInstallChannel::Deb);
        assert_eq!(
            info.asset_name.as_deref(),
            Some("voice-harness_1.7.0_amd64.deb")
        );
        assert_eq!(info.asset_size_bytes, Some(21_000_000));
        assert_eq!(
            info.linux_update_command,
            "sudo apt install -y ./voice-harness_1.7.0_amd64.deb"
        );
        assert_eq!(info.checked_at, now.to_rfc3339());

        let serialized = serde_json::to_string(&info).unwrap();
        assert!(serialized.contains("\"updateAvailable\":true"));
        assert!(serialized.contains("\"installChannel\":\"deb\""));
        let deserialized: AppUpdateInfo = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized, info);
    }

    #[tokio::test]
    async fn check_for_app_update_handles_newer_release_over_loopback() {
        let dir = TempDir::new().unwrap();
        let svc = VhService::open(dir.path().join("vh.sqlite"), dir.path().join("cfg")).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 23, 15, 0).unwrap();

        let body = serde_json::json!({
            "tag_name": "v9.9.9",
            "name": "Voice Harness v9.9.9",
            "html_url": "https://github.com/diononline-un/voice-harness/releases/tag/v9.9.9",
            "body": "Major milestone build.",
            "published_at": "2026-12-26T23:00:00Z",
            "assets": [
                {
                    "name": "voice-harness_9.9.9_amd64.AppImage",
                    "browser_download_url": "https://example.test/voice-harness_9.9.9_amd64.AppImage",
                    "size": 1024
                }
            ]
        })
        .to_string()
        .into_bytes();

        let (base_url, server_handle) =
            spawn_one_shot_http_server("200 OK", "application/json", body).await;

        let info = svc
            .check_for_app_update(Some(&base_url), now)
            .await
            .expect("update check should succeed");

        let req_text = server_handle.await.unwrap();
        let req_lower = req_text.to_ascii_lowercase();
        assert!(req_text.starts_with(&format!(
            "GET /repos/{DEFAULT_GITHUB_REPO}/releases/latest HTTP/"
        )));
        assert!(req_lower.contains("user-agent: voice-harness-updater"));
        assert!(req_lower.contains("accept: application/vnd.github+json"));

        assert_eq!(info.current_version, CURRENT_APP_VERSION);
        assert_eq!(info.latest_version, "9.9.9");
        assert!(info.update_available);
        assert_eq!(
            info.asset_name.as_deref(),
            Some("voice-harness_9.9.9_amd64.AppImage")
        );
        assert_eq!(info.checked_at, now.to_rfc3339());
    }

    #[tokio::test]
    async fn check_for_app_update_handles_404_no_releases_gracefully() {
        let dir = TempDir::new().unwrap();
        let svc = VhService::open(dir.path().join("vh.sqlite"), dir.path().join("cfg")).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 23, 20, 0).unwrap();

        let body = serde_json::json!({ "message": "Not Found" })
            .to_string()
            .into_bytes();
        let (base_url, server_handle) =
            spawn_one_shot_http_server("404 Not Found", "application/json", body).await;

        let info = svc
            .check_for_app_update(Some(&base_url), now)
            .await
            .expect("404 should return clean no-release info");

        let _ = server_handle.await.unwrap();
        assert_eq!(info.current_version, CURRENT_APP_VERSION);
        assert_eq!(info.latest_version, CURRENT_APP_VERSION);
        assert!(!info.update_available);
        assert_eq!(info.release_notes, "No GitHub releases published yet.");
        assert!(info.asset_download_url.is_none());
        assert_eq!(info.checked_at, now.to_rfc3339());
    }

    #[tokio::test]
    async fn download_app_update_asset_downloads_atomically_and_sets_permissions() {
        let dir = TempDir::new().unwrap();
        let cfg_dir = dir.path().join("cfg");
        let svc = VhService::open(dir.path().join("vh.sqlite"), &cfg_dir).unwrap();

        let payload = b"#!/bin/sh\necho voice-harness-appimage-v9.9.9\n".to_vec();
        let (base_url, server_handle) =
            spawn_one_shot_http_server("200 OK", "application/octet-stream", payload.clone()).await;

        let asset_name = "voice-harness_9.9.9_amd64.AppImage".to_string();
        let info = AppUpdateInfo {
            current_version: CURRENT_APP_VERSION.to_string(),
            latest_version: "9.9.9".to_string(),
            update_available: true,
            release_name: "Voice Harness v9.9.9".to_string(),
            release_url: format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases/tag/v9.9.9"),
            release_notes: "Test build".to_string(),
            published_at: None,
            install_channel: LinuxInstallChannel::AppImage,
            asset_name: Some(asset_name.clone()),
            asset_download_url: Some(format!("{base_url}/{asset_name}")),
            asset_size_bytes: Some(payload.len() as u64),
            asset_sha256: None,
            linux_update_command: build_linux_update_command(
                LinuxInstallChannel::AppImage,
                Some(&asset_name),
                None,
            ),
            checked_at: Utc::now().to_rfc3339(),
        };

        let bundle = svc
            .download_app_update_asset(&info)
            .await
            .expect("bundle download should succeed");

        let _ = server_handle.await.unwrap();
        let expected_path = cfg_dir.join("updates").join(&asset_name);
        let part_path = cfg_dir.join("updates").join(format!("{asset_name}.part"));

        assert!(expected_path.is_file());
        assert!(!part_path.exists());
        assert_eq!(std::fs::read(&expected_path).unwrap(), payload);
        assert_eq!(bundle.version, "9.9.9");
        assert_eq!(bundle.bytes_downloaded, payload.len() as u64);
        assert_eq!(bundle.file_path, expected_path.to_string_lossy());
        assert!(!bundle.applied_in_place);
        assert!(bundle.next_step_message.contains(&bundle.file_path));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&expected_path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }

        // Verify in-place AppImage swap helper against a writable temp target.
        let installed_appimage = dir.path().join("VoiceHarness.AppImage");
        std::fs::write(&installed_appimage, b"old-binary").unwrap();
        let swapped = finalize_downloaded_bundle(
            &info,
            &expected_path,
            &asset_name,
            payload.len() as u64,
            Some(&installed_appimage),
        )
        .await;
        assert!(swapped.applied_in_place);
        assert_eq!(swapped.file_path, installed_appimage.to_string_lossy());
        assert_eq!(std::fs::read(&installed_appimage).unwrap(), payload);

        let outcome = apply_downloaded_update_with_env(
            &swapped,
            installed_appimage.to_str(),
            None,
            None,
            Path::new("/nonexistent/voice-harness"),
        )
        .await
        .expect("in-place AppImage apply should succeed");
        assert!(outcome.applied_in_place);
        assert!(outcome.will_relaunch);
        assert_eq!(
            outcome.relaunch_binary.as_deref(),
            installed_appimage.to_str()
        );
        assert!(outcome.fallback_command.is_none());
    }

    #[tokio::test]
    async fn download_app_update_asset_with_progress_throttles_and_emits_lifecycle_phases() {
        let dir = TempDir::new().unwrap();
        let cfg_dir = dir.path().join("cfg");
        let svc = VhService::open(dir.path().join("vh.sqlite"), &cfg_dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");
        let chunk_a = vec![b'A'; 4096];
        let chunk_b = vec![b'B'; 4096];
        let total_len = chunk_a.len() + chunk_b.len();

        let server_handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0_u8; 1024];
            let _ = socket.read(&mut req_buf).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total_len}\r\nConnection: close\r\n\r\n"
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            // Send first half rapidly in small bursts (should be coalesced within 100ms window).
            for part in chunk_a.chunks(512) {
                socket.write_all(part).await.unwrap();
            }
            socket.flush().await.unwrap();
            // Wait past the 100ms throttle window before sending the second half.
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            socket.write_all(&chunk_b).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let asset_name = "voice-harness_1.7.0_amd64.AppImage".to_string();
        let info = AppUpdateInfo {
            current_version: CURRENT_APP_VERSION.to_string(),
            latest_version: "1.7.0".to_string(),
            update_available: true,
            release_name: "Voice Harness v1.7.0".to_string(),
            release_url: format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases/tag/v1.7.0"),
            release_notes: "Progress test".to_string(),
            published_at: None,
            install_channel: LinuxInstallChannel::AppImage,
            asset_name: Some(asset_name.clone()),
            asset_download_url: Some(format!("{base_url}/{asset_name}")),
            asset_size_bytes: Some(total_len as u64),
            asset_sha256: None,
            linux_update_command: build_linux_update_command(
                LinuxInstallChannel::AppImage,
                Some(&asset_name),
                None,
            ),
            checked_at: Utc::now().to_rfc3339(),
        };

        let mut events: Vec<UpdateDownloadProgress> = Vec::new();
        let bundle = svc
            .download_app_update_asset_with_progress(&info, |prog| events.push(prog))
            .await
            .expect("progress download should succeed");
        server_handle.await.unwrap();

        assert_eq!(bundle.bytes_downloaded, total_len as u64);
        assert!(
            events.len() >= 4,
            "Expected initial + throttled mid + applying + ready events, got: {events:?}"
        );
        assert!(
            events.len() <= 8,
            "Expected rapid small chunks to be throttled, got {} events",
            events.len()
        );
        assert_eq!(events.first().unwrap().phase, "downloading");
        assert_eq!(events.first().unwrap().bytes_downloaded, 0);
        assert_eq!(events.first().unwrap().percent, 0.0);

        let phases: Vec<&str> = events.iter().map(|e| e.phase.as_str()).collect();
        assert_eq!(phases[phases.len() - 2], "applying");
        assert_eq!(phases[phases.len() - 1], "ready");
        assert_eq!(events.last().unwrap().percent, 100.0);
        assert_eq!(events.last().unwrap().bytes_downloaded, total_len as u64);

        let serialized = serde_json::to_string(events.last().unwrap()).unwrap();
        assert!(serialized.contains("\"bytesDownloaded\""));
        assert!(serialized.contains("\"bytesPerSec\""));
        assert!(serialized.contains("\"phase\":\"ready\""));
    }

    #[test]
    fn build_relaunch_spec_covers_all_four_linux_channels() {
        let dir = TempDir::new().unwrap();
        let fake_sys_bin = dir.path().join("voice-harness");
        std::fs::write(&fake_sys_bin, b"#!/bin/sh\n").unwrap();
        let missing_sys_bin = dir.path().join("missing-voice-harness");
        let cur_exe = Path::new("/home/user/bin/voice-harness");

        // 1. AppImage applied in place prefers APPIMAGE env path.
        let appimage_in_place = DownloadedUpdateBundle {
            version: "1.7.0".into(),
            file_path: "/tmp/updates/vh.AppImage".into(),
            bytes_downloaded: 100,
            install_channel: LinuxInstallChannel::AppImage,
            next_step_message: String::new(),
            applied_in_place: true,
            asset_sha256: None,
        };
        assert_eq!(
            build_relaunch_spec(&appimage_in_place, Some("/opt/VoiceHarness.AppImage"), Some(cur_exe)),
            Some((PathBuf::from("/opt/VoiceHarness.AppImage"), vec![]))
        );

        // 2. AppImage not applied in place launches downloaded .AppImage.
        let appimage_dl = DownloadedUpdateBundle {
            applied_in_place: false,
            ..appimage_in_place
        };
        assert_eq!(
            build_relaunch_spec(&appimage_dl, Some("/opt/VoiceHarness.AppImage"), Some(cur_exe)),
            Some((PathBuf::from("/tmp/updates/vh.AppImage"), vec![]))
        );

        // 3. Deb & Rpm prefer system binary if present, else current_exe.
        for channel in [LinuxInstallChannel::Deb, LinuxInstallChannel::Rpm] {
            let pkg_bundle = DownloadedUpdateBundle {
                version: "1.7.0".into(),
                file_path: "/tmp/updates/vh.deb".into(),
                bytes_downloaded: 100,
                install_channel: channel,
                next_step_message: String::new(),
                applied_in_place: true,
                asset_sha256: None,
            };
            assert_eq!(
                build_relaunch_spec_with_system_bin(&pkg_bundle, None, Some(cur_exe), &fake_sys_bin),
                Some((fake_sys_bin.clone(), vec![]))
            );
            assert_eq!(
                build_relaunch_spec_with_system_bin(&pkg_bundle, None, Some(cur_exe), &missing_sys_bin),
                Some((cur_exe.to_path_buf(), vec![]))
            );
        }

        // 4. ArchOrSource launches downloaded .AppImage if present, else current_exe.
        let arch_appimage = DownloadedUpdateBundle {
            version: "1.7.0".into(),
            file_path: "/tmp/updates/voice-harness_1.7.0.AppImage".into(),
            bytes_downloaded: 100,
            install_channel: LinuxInstallChannel::ArchOrSource,
            next_step_message: String::new(),
            applied_in_place: false,
            asset_sha256: None,
        };
        assert_eq!(
            build_relaunch_spec(&arch_appimage, None, Some(cur_exe)),
            Some((PathBuf::from("/tmp/updates/voice-harness_1.7.0.AppImage"), vec![]))
        );
        let arch_other = DownloadedUpdateBundle {
            file_path: "/tmp/updates/voice-harness.tar.gz".into(),
            ..arch_appimage
        };
        assert_eq!(
            build_relaunch_spec(&arch_other, None, Some(cur_exe)),
            Some((cur_exe.to_path_buf(), vec![]))
        );
    }

    #[tokio::test]
    async fn apply_downloaded_update_falls_back_cleanly_for_deb_rpm_without_pkexec_and_handles_arch_appimage() {
        let dir = TempDir::new().unwrap();
        let deb_bundle = DownloadedUpdateBundle {
            version: "1.7.0".into(),
            file_path: "/tmp/voice-harness_1.7.0_amd64.deb".into(),
            bytes_downloaded: 1024,
            install_channel: LinuxInstallChannel::Deb,
            next_step_message: String::new(),
            applied_in_place: false,
            asset_sha256: None,
        };

        let deb_fallback = apply_downloaded_update_with_env(
            &deb_bundle,
            None,
            Some(Path::new("/usr/bin/voice-harness")),
            None,
            Path::new("/nonexistent/voice-harness"),
        )
        .await
        .expect("missing pkexec should return clean fallback outcome");
        assert!(!deb_fallback.applied_in_place);
        assert!(!deb_fallback.will_relaunch);
        assert!(deb_fallback.relaunch_binary.is_none());
        assert_eq!(
            deb_fallback.fallback_command.as_deref(),
            Some("sudo apt install -y /tmp/voice-harness_1.7.0_amd64.deb")
        );

        let rpm_bundle = DownloadedUpdateBundle {
            file_path: "/tmp/voice-harness-1.7.0.rpm".into(),
            install_channel: LinuxInstallChannel::Rpm,
            ..deb_bundle.clone()
        };
        let rpm_fallback = apply_downloaded_update_with_env(
            &rpm_bundle,
            None,
            Some(Path::new("/usr/bin/voice-harness")),
            None,
            Path::new("/nonexistent/voice-harness"),
        )
        .await
        .expect("missing pkexec on rpm should return clean fallback outcome");
        assert!(!rpm_fallback.applied_in_place);
        assert!(!rpm_fallback.will_relaunch);
        assert_eq!(
            rpm_fallback.fallback_command.as_deref(),
            Some("sudo dnf install -y /tmp/voice-harness-1.7.0.rpm")
        );

        // ArchOrSource with downloaded .AppImage marks executable and enables relaunch.
        let arch_appimage_path = dir.path().join("voice-harness_1.7.0.AppImage");
        std::fs::write(&arch_appimage_path, b"#!/bin/sh\nexit 0\n").unwrap();
        let arch_bundle = DownloadedUpdateBundle {
            version: "1.7.0".into(),
            file_path: arch_appimage_path.to_string_lossy().into_owned(),
            bytes_downloaded: 16,
            install_channel: LinuxInstallChannel::ArchOrSource,
            next_step_message: String::new(),
            applied_in_place: false,
            asset_sha256: None,
        };
        let arch_outcome = apply_downloaded_update_with_env(
            &arch_bundle,
            None,
            None,
            None,
            Path::new("/nonexistent/voice-harness"),
        )
        .await
        .expect("arch AppImage should be prepared for relaunch");
        assert!(arch_outcome.will_relaunch);
        assert_eq!(
            arch_outcome.relaunch_binary.as_deref(),
            arch_appimage_path.to_str()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&arch_appimage_path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    fn sanitize_appimage_env_list_strips_mount_entries_and_drops_empty_vars() {
        assert_eq!(
            sanitize_appimage_env_list(
                "/tmp/.mount_VoiceHabc/usr/lib:/usr/local/lib:/tmp/.mount_Other/lib"
            ),
            Some("/usr/local/lib".to_string())
        );
        assert_eq!(
            sanitize_appimage_env_list("/tmp/.mount_VoiceHabc/usr/lib/gio/modules"),
            None
        );
        assert_eq!(sanitize_appimage_env_list("::/tmp/.mount_Foo/lib:"), None);
        assert_eq!(
            sanitize_appimage_env_list("/usr/lib:/opt/custom/lib"),
            Some("/usr/lib:/opt/custom/lib".to_string())
        );
    }

    #[test]
    fn sanitize_appimage_env_list_with_appdir_strips_extracted_gtk_and_gstreamer_paths() {
        assert_eq!(
            sanitize_appimage_env_list_with_appdir(
                "/tmp/appimage_extracted_abc/usr/lib/gstreamer-1.0:/tmp/.mount_Old/usr/lib:/usr/lib/x86_64-linux-gnu/gstreamer-1.0",
                Some("/tmp/appimage_extracted_abc/")
            ),
            Some("/usr/lib/x86_64-linux-gnu/gstreamer-1.0".to_string())
        );
        assert_eq!(
            sanitize_appimage_env_list_with_appdir(
                "/tmp/appimage_extracted_abc/usr/share:/usr/share",
                Some("/tmp/appimage_extracted_abc")
            ),
            Some("/usr/share".to_string())
        );
        assert_eq!(
            sanitize_appimage_env_list_with_appdir(
                "/tmp/appimage_extracted_abc/usr/lib/gstreamer-1.0:",
                Some("/tmp/appimage_extracted_abc")
            ),
            None
        );
    }

    #[test]
    fn rewrite_desktop_entry_exec_preserves_flags_quotes_spaces_and_ignores_unrelated() {
        let vh_entry = "[Desktop Entry]\n\
                        Type=Application\n\
                        Name=Voice Harness\n\
                        Exec=/opt/old/voice-harness --start-hidden %U\n\
                        Terminal=false\n";
        let updated = rewrite_desktop_entry_exec(
            vh_entry,
            "/home/user/My Apps/voice-harness/VoiceHarness.AppImage",
        )
        .expect("should rewrite matching Voice Harness desktop entry");
        assert!(updated.contains(
            "Exec=\"/home/user/My Apps/voice-harness/VoiceHarness.AppImage\" --start-hidden %U\n"
        ));
        assert!(updated.contains("Name=Voice Harness\n"));
        assert!(updated.ends_with('\n'));

        // Unrelated .desktop entry must be ignored.
        let other = "[Desktop Entry]\n\
                     Type=Application\n\
                     Name=Firefox\n\
                     Exec=/usr/bin/firefox %u\n";
        assert_eq!(
            rewrite_desktop_entry_exec(other, "/home/user/.local/share/voice-harness/VoiceHarness.AppImage"),
            None
        );

        // Already pointing at the exact same Exec path returns None (no-op).
        let already = "[Desktop Entry]\nName=Voice Harness\nExec=/opt/vh/VoiceHarness.AppImage --start-hidden\n";
        assert_eq!(
            rewrite_desktop_entry_exec(already, "/opt/vh/VoiceHarness.AppImage"),
            None
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn try_apply_appimage_in_place_updates_symlink_target_and_keeps_symlink() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("VoiceHarness-real.AppImage");
        let link = dir.path().join("VoiceHarness.AppImage");
        let downloaded = dir.path().join("downloaded.AppImage");

        std::fs::write(&target, b"old-binary").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        std::fs::write(&downloaded, b"new-v2.1.4-binary").unwrap();

        assert!(try_apply_appimage_in_place(&downloaded, &link).await);
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"new-v2.1.4-binary");
        assert_eq!(std::fs::read(&link).unwrap(), b"new-v2.1.4-binary");
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn arch_or_source_appimage_promotes_persistently_and_syncs_all_launchers() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let data_home = home.join(".local/share");
        let config_home = home.join(".config");
        let apps_dir = data_home.join("applications");
        let autostart_dir = config_home.join("autostart");
        let local_bin = home.join(".local/bin");
        let sys_apps = dir.path().join("sys_applications");

        for p in [&apps_dir, &autostart_dir, &local_bin, &sys_apps] {
            std::fs::create_dir_all(p).unwrap();
        }
        let user_desktop = apps_dir.join("appimagekit_voice-harness.desktop");
        std::fs::write(
            &user_desktop,
            "[Desktop Entry]\nName=Voice Harness\nExec=/opt/old/VoiceHarness-1.9.0.AppImage %U\n",
        )
        .unwrap();
        let autostart_desktop = autostart_dir.join("voice-harness.desktop");
        std::fs::write(
            &autostart_desktop,
            "[Desktop Entry]\nName=Voice Harness\nExec=/opt/old/VoiceHarness-1.9.0.AppImage --start-hidden\n",
        )
        .unwrap();
        let sys_desktop_spaced = sys_apps.join("Voice Harness.desktop");
        std::fs::write(
            &sys_desktop_spaced,
            "[Desktop Entry]\nName=Voice Harness\nExec=voice-harness\n",
        )
        .unwrap();
        let sys_desktop = sys_apps.join("voice-harness.desktop");
        std::fs::write(
            &sys_desktop,
            "[Desktop Entry]\nName=Voice Harness\nExec=/usr/bin/voice-harness\n",
        )
        .unwrap();

        let downloaded = dir.path().join("Voice.Harness_2.1.4_amd64.AppImage");
        std::fs::write(&downloaded, b"#!/bin/sh\necho v2.1.4\n").unwrap();

        let env = LinuxPromotionEnv {
            xdg_data_home: Some(data_home.clone()),
            xdg_config_home: Some(config_home.clone()),
            home_dir: Some(home.clone()),
            system_desktop_dirs: vec![sys_apps],
        };
        let bundle = DownloadedUpdateBundle {
            version: "2.1.4".into(),
            file_path: downloaded.to_string_lossy().into_owned(),
            bytes_downloaded: 22,
            install_channel: LinuxInstallChannel::ArchOrSource,
            next_step_message: String::new(),
            applied_in_place: false,
            asset_sha256: None,
        };

        let outcome = apply_downloaded_update_with_promotion(
            &bundle,
            None,
            None,
            None,
            Path::new("/nonexistent/voice-harness"),
            Some(&env),
        )
        .await
        .expect("ArchOrSource AppImage should promote persistently");

        let expected_stable = data_home.join("voice-harness/VoiceHarness.AppImage");
        assert!(outcome.applied_in_place);
        assert!(outcome.will_relaunch);
        assert!(outcome.fallback_command.is_none());
        assert_eq!(
            outcome.relaunch_binary.as_deref(),
            expected_stable.to_str()
        );
        assert_eq!(
            std::fs::read(&expected_stable).unwrap(),
            b"#!/bin/sh\necho v2.1.4\n"
        );
        assert_eq!(
            std::fs::metadata(&expected_stable)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );

        let expected_str = expected_stable.to_string_lossy();
        let updated_user_desktop = std::fs::read_to_string(&user_desktop).unwrap();
        assert!(updated_user_desktop.contains(&format!("Exec={expected_str} %U")));

        let updated_autostart = std::fs::read_to_string(&autostart_desktop).unwrap();
        assert!(updated_autostart.contains(&format!("Exec={expected_str} --start-hidden")));

        let override_desktop_spaced = apps_dir.join("Voice Harness.desktop");
        assert!(override_desktop_spaced.is_file());
        assert!(std::fs::read_to_string(&override_desktop_spaced)
            .unwrap()
            .contains(&format!("Exec={expected_str}")));

        let override_desktop = apps_dir.join("voice-harness.desktop");
        assert!(override_desktop.is_file());
        let override_content = std::fs::read_to_string(&override_desktop).unwrap();
        assert!(override_content.contains(&format!("Exec={expected_str}")));

        let local_bin_link = local_bin.join("voice-harness");
        assert!(std::fs::symlink_metadata(&local_bin_link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read_link(&local_bin_link).unwrap(), expected_stable);
    }

    #[cfg(unix)]
    #[test]
    fn promote_running_update_appimage_if_needed_promotes_only_from_updates_dir() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let data_home = home.join(".local/share");
        let config_dir = home.join(".config/voice-harness");
        let updates_dir = config_dir.join("updates");
        let local_bin = home.join(".local/bin");
        std::fs::create_dir_all(&updates_dir).unwrap();
        std::fs::create_dir_all(&local_bin).unwrap();

        let env = LinuxPromotionEnv {
            xdg_data_home: Some(data_home.clone()),
            xdg_config_home: Some(home.join(".config")),
            home_dir: Some(home.clone()),
            system_desktop_dirs: Vec::new(),
        };

        // Running outside updates/ is a no-op.
        let regular_app = dir.path().join("VoiceHarness.AppImage");
        std::fs::write(&regular_app, b"regular").unwrap();
        assert_eq!(
            promote_running_update_appimage_if_needed_with_env(
                &config_dir,
                Some(&regular_app),
                &env
            ),
            None
        );

        // Running inside <config_dir>/updates/ self-promotes and heals launchers.
        let update_app = updates_dir.join("Voice.Harness_2.1.4_amd64.AppImage");
        std::fs::write(&update_app, b"#!/bin/sh\necho promoted\n").unwrap();
        let promoted = promote_running_update_appimage_if_needed_with_env(
            &config_dir,
            Some(&update_app),
            &env,
        )
        .expect("update AppImage inside updates/ should self-promote");

        let expected_stable = data_home.join("voice-harness/VoiceHarness.AppImage");
        assert_eq!(promoted, expected_stable);
        assert_eq!(
            std::fs::read(&expected_stable).unwrap(),
            b"#!/bin/sh\necho promoted\n"
        );
        assert_eq!(
            std::fs::metadata(&expected_stable)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        let default_desktop = data_home.join("applications/Voice Harness.desktop");
        assert!(default_desktop.is_file());
        assert!(std::fs::read_to_string(&default_desktop)
            .unwrap()
            .contains(&format!("Exec={}", expected_stable.to_string_lossy())));
        assert_eq!(
            std::fs::read_link(local_bin.join("voice-harness")).unwrap(),
            expected_stable
        );
    }

    #[cfg(unix)]
    #[test]
    fn stage_package_uses_private_0700_dir_rejects_symlinks_and_enforces_sha256() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("voice-harness.deb");
        let bytes = b"fake-deb-payload";
        std::fs::write(&pkg, bytes).unwrap();
        let valid_sha = sha256_finalize_hex(Sha256::new_with_prefix(bytes));

        let (stage_dir, staged_pkg) =
            stage_package_sync(&pkg, "voice-harness-update-2.1.5.deb", Some(&valid_sha))
                .expect("valid package staging should succeed");
        assert_eq!(
            std::fs::metadata(&stage_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&staged_pkg).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(std::fs::read(&staged_pkg).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&stage_dir);

        let wrong_sha = "0".repeat(64);
        assert!(stage_package_sync(&pkg, "bad.deb", Some(&wrong_sha)).is_err());
        assert!(stage_package_sync(&pkg, "bad.deb", Some("sha256:not-hex")).is_err());

        let link = dir.path().join("link.deb");
        std::os::unix::fs::symlink(&pkg, &link).unwrap();
        assert!(stage_package_sync(&link, "link.deb", None).is_err());
    }

    #[test]
    fn parse_github_release_extracts_and_validates_sha256_digest() {
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 23, 0, 0).unwrap();
        let digest_hex = "a".repeat(64);
        let payload = serde_json::json!({
            "tag_name": "v2.2.0",
            "assets": [{
                "name": "voice-harness_2.2.0_amd64.deb",
                "browser_download_url": "https://example.test/vh.deb",
                "size": 123,
                "digest": format!("sha256:{digest_hex}")
            }]
        });
        let info = parse_github_release_json(&payload, "2.1.5", LinuxInstallChannel::Deb, now)
            .expect("valid digest should parse");
        assert_eq!(info.asset_sha256.as_deref(), Some(digest_hex.as_str()));

        let bad_payload = serde_json::json!({
            "tag_name": "v2.2.0",
            "assets": [{
                "name": "voice-harness_2.2.0_amd64.deb",
                "browser_download_url": "https://example.test/vh.deb",
                "size": 123,
                "digest": "sha256:short"
            }]
        });
        assert!(
            parse_github_release_json(&bad_payload, "2.1.5", LinuxInstallChannel::Deb, now)
                .is_err()
        );
    }
}
