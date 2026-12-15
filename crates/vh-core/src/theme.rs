use notify::event::{AccessKind, AccessMode};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::VhResult;

pub const THEME_CSS_FILENAME: &str = "theme.css";

pub const DEFAULT_THEME_CSS: &str = "/* Voice Harness User CSS Canvas (~/.config/voice-harness/theme.css)\n   Override tokens or tune Wayland glass opacity and blur here. */\n:root {\n  --tile-opacity: 0.76;\n  --glass-blur: 16px;\n}\n";

pub struct ThemeWatcherHandle {
    pub(crate) _watcher: RecommendedWatcher,
}

pub fn theme_css_path(config_dir: &Path) -> PathBuf {
    config_dir.join(THEME_CSS_FILENAME)
}

pub fn ensure_theme_css_file(config_dir: &Path) -> VhResult<PathBuf> {
    fs::create_dir_all(config_dir)?;
    let path = theme_css_path(config_dir);
    if !path.exists() {
        fs::write(&path, DEFAULT_THEME_CSS)?;
    }
    Ok(path)
}

pub fn read_theme_css(config_dir: &Path) -> VhResult<String> {
    let path = ensure_theme_css_file(config_dir)?;
    Ok(fs::read_to_string(path)?)
}

pub fn write_theme_css(config_dir: &Path, css: &str) -> VhResult<PathBuf> {
    fs::create_dir_all(config_dir)?;
    let path = theme_css_path(config_dir);
    fs::write(&path, css)?;
    Ok(path)
}

pub fn watch_theme_css<F>(config_dir: &Path, on_change: F) -> VhResult<ThemeWatcherHandle>
where
    F: Fn(String) + Send + 'static,
{
    let target_path = ensure_theme_css_file(config_dir)?;
    let watched_dir = config_dir.to_path_buf();
    let mut last_emitted = fs::read_to_string(&target_path).ok();

    let mut watcher = RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            let Ok(event) = res else {
                return;
            };
            let is_close_write = matches!(
                event.kind,
                EventKind::Access(AccessKind::Close(AccessMode::Write))
            );
            let relevant_kind = is_close_write
                || matches!(
                    event.kind,
                    EventKind::Modify(_) | EventKind::Create(_) | EventKind::Any
                );
            if !relevant_kind {
                return;
            }
            let touches_theme = event.paths.iter().any(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name == THEME_CSS_FILENAME)
            });
            if !touches_theme {
                return;
            }
            if let Ok(contents) = fs::read_to_string(&target_path) {
                // Ignore transient 0-byte O_TRUNC Modify events before write/close completes
                if contents.is_empty() && !is_close_write {
                    return;
                }
                if last_emitted.as_deref() != Some(contents.as_str()) {
                    last_emitted = Some(contents.clone());
                    on_change(contents);
                }
            }
        },
        Config::default(),
    )?;

    watcher.watch(&watched_dir, RecursiveMode::NonRecursive)?;
    Ok(ThemeWatcherHandle { _watcher: watcher })
}
