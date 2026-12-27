//! Background call-activity listener, V4L2 camera probe, and 15-minute calendar reverse-matching.
//!
//! Evaluates live audio streams (`AudioCaptureSource`), optional Linux V4L2 camera state,
//! and cached workspace calendar events (`UpcomingCalendarEvent`) to produce deterministic
//! `CallDetectionProposal` payloads for either notification prompts or timed auto-record countdowns.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calendar::UpcomingCalendarEvent;
use crate::capture::RecordingLifecycleState;
use crate::error::VhResult;
use crate::service::VhService;
use crate::traits::DetectedAudioStream;

/// Storage key under `app_settings.extra_json` for persisted call-listener preferences.
pub const EXTRA_JSON_LISTENER_KEY: &str = "call_listener_v1";

/// Default look-ahead / reverse-match window in minutes for calendar event matching.
pub const CALENDAR_REVERSE_MATCH_WINDOW_MINUTES: i64 = 15;

const KNOWN_CONFERENCING_APPS: &[&str] = &[
    "zoom", "teams", "meet", "discord", "slack", "webex", "jitsi", "whereby", "huddle", "facetime",
    "signal",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenerMode {
    Off,
    #[default]
    Notify,
    AutoRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListenerConfig {
    pub mode: ListenerMode,
    pub monitor_mic_streams: bool,
    pub monitor_camera_v4l2: bool,
    pub min_capture_seconds: u32,
    pub auto_record_countdown_secs: u32,
    pub auto_stop_countdown_secs: u32,
    pub desktop_notifications_enabled: bool,
    pub ignored_apps: Vec<String>,
}

impl Default for ListenerConfig {
    fn default() -> Self {
        Self {
            mode: ListenerMode::Notify,
            monitor_mic_streams: true,
            monitor_camera_v4l2: true,
            min_capture_seconds: 30,
            auto_record_countdown_secs: 5,
            auto_stop_countdown_secs: 9,
            desktop_notifications_enabled: true,
            ignored_apps: vec![
                "spotify".to_string(),
                "vlc".to_string(),
                "mpv".to_string(),
                "rhythmbox".to_string(),
                "firefox-media".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallDetectionProposal {
    pub detection_key: String,
    pub mode: ListenerMode,
    pub trigger_reason: String,
    pub app_display_name: String,
    pub stream_node_id: Option<String>,
    pub camera_active: bool,
    pub matched_calendar_event_id: Option<String>,
    pub matched_calendar_title: Option<String>,
    pub matched_attendees: Vec<String>,
    pub matched_meeting_url: Option<String>,
    pub suggested_title: String,
    pub countdown_secs: u32,
}

/// Checks whether any V4L2 camera device (`/dev/video*`) is currently open by a process.
///
/// Inspects `/sys/class/video4linux` first so headless containers and systems without cameras
/// return `false` immediately, then scans readable `/proc/<pid>/fd` links without requiring root
/// privileges or panicking on transient process exits / permission errors.
pub fn detect_v4l2_camera_in_use() -> bool {
    #[cfg(target_os = "linux")]
    {
        detect_v4l2_camera_in_use_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(any(target_os = "linux", test))]
fn is_v4l2_device_name(name: &str) -> bool {
    name.strip_prefix("video")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(any(target_os = "linux", test))]
fn is_v4l2_video_device_path(path: &std::path::Path) -> bool {
    path.to_str()
        .and_then(|s| s.strip_prefix("/dev/"))
        .is_some_and(is_v4l2_device_name)
}

#[cfg(target_os = "linux")]
fn detect_v4l2_camera_in_use_linux() -> bool {
    let Ok(v4l_entries) = std::fs::read_dir("/sys/class/video4linux") else {
        return false;
    };
    let has_video_dev = v4l_entries
        .flatten()
        .any(|entry| entry.file_name().to_str().is_some_and(is_v4l2_device_name));
    if !has_video_dev {
        return false;
    }

    let self_pid = std::process::id();
    let Ok(proc_entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in proc_entries.flatten() {
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        let Ok(pid) = name_str.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        let Ok(fd_entries) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd_entry in fd_entries.flatten() {
            if std::fs::read_link(fd_entry.path())
                .is_ok_and(|target| is_v4l2_video_device_path(&target))
            {
                return true;
            }
        }
    }
    false
}

/// Reverse-matches an active or imminent calendar meeting around `now`.
///
/// Matches any event where `now` is within `[starts_at - window_minutes, ends_at]` OR within
/// `15` minutes after `starts_at`. All-day events (duration >= 23 hours) and solo events with
/// zero attendees and no meeting URL (`location_or_url`) are ignored.
pub fn match_calendar_event_within_window<'a>(
    events: &'a [UpcomingCalendarEvent],
    now: DateTime<Utc>,
    window_minutes: i64,
) -> Option<&'a UpcomingCalendarEvent> {
    let lead_window = Duration::minutes(window_minutes.max(0));
    let post_start_window = Duration::minutes(15);
    let all_day_threshold = Duration::hours(23);

    let mut best_match: Option<(&'a UpcomingCalendarEvent, i64)> = None;

    for ev in events {
        let Ok(start_fixed) = DateTime::parse_from_rfc3339(ev.starts_at.trim()) else {
            continue;
        };
        let Ok(end_fixed) = DateTime::parse_from_rfc3339(ev.ends_at.trim()) else {
            continue;
        };
        let start = start_fixed.with_timezone(&Utc);
        let end = end_fixed.with_timezone(&Utc);

        if end.signed_duration_since(start) >= all_day_threshold {
            continue;
        }

        let has_attendees = ev.attendees.iter().any(|a| !a.trim().is_empty());
        let has_meeting_url = ev
            .location_or_url
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        if !has_attendees && !has_meeting_url {
            continue;
        }

        let in_scheduled_window = now >= (start - lead_window) && now <= end;
        let within_post_start = now >= start && now <= (start + post_start_window);
        if !(in_scheduled_window || within_post_start) {
            continue;
        }

        let distance_secs = now.signed_duration_since(start).num_seconds().abs();
        match best_match {
            None => best_match = Some((ev, distance_secs)),
            Some((_, best_dist)) if distance_secs < best_dist => {
                best_match = Some((ev, distance_secs));
            }
            _ => {}
        }
    }

    best_match.map(|(ev, _)| ev)
}

fn stream_identity_fields(stream: &DetectedAudioStream) -> [Option<&str>; 4] {
    [
        Some(stream.display_name.as_str()),
        stream.binary_name.as_deref(),
        stream.application_id.as_deref(),
        stream.portal_app_id.as_deref(),
    ]
}

fn is_stream_ignored(stream: &DetectedAudioStream, ignored_apps: &[String]) -> bool {
    let fields = stream_identity_fields(stream);
    ignored_apps.iter().any(|raw_pattern| {
        let pattern = raw_pattern.trim().to_ascii_lowercase();
        if pattern.is_empty() {
            return false;
        }
        fields
            .iter()
            .flatten()
            .any(|field| field.to_ascii_lowercase().contains(&pattern))
    })
}

fn is_known_conferencing_app(stream: &DetectedAudioStream) -> bool {
    let fields = stream_identity_fields(stream);
    KNOWN_CONFERENCING_APPS.iter().any(|needle| {
        fields
            .iter()
            .flatten()
            .any(|field| field.to_ascii_lowercase().contains(needle))
    })
}

fn resolve_app_display_name(stream: &DetectedAudioStream) -> String {
    let trimmed = stream.display_name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if let Some(bin) = stream
        .binary_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return bin.to_string();
    }
    if let Some(app_id) = stream
        .application_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return app_id.to_string();
    }
    if let Some(portal_id) = stream
        .portal_app_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return portal_id.to_string();
    }
    "Active Call".to_string()
}

/// Evaluates detected audio streams, camera activity, and calendar events against `ListenerConfig`
/// to decide whether a call-capture proposal should be surfaced.
pub fn evaluate_call_detection(
    cfg: &ListenerConfig,
    streams: &[DetectedAudioStream],
    events: &[UpcomingCalendarEvent],
    camera_active: bool,
    now: DateTime<Utc>,
) -> Option<CallDetectionProposal> {
    if cfg.mode == ListenerMode::Off {
        return None;
    }

    let eligible_streams: Vec<&DetectedAudioStream> = streams
        .iter()
        .filter(|stream| !is_stream_ignored(stream, &cfg.ignored_apps))
        .collect();

    let effective_camera_active = cfg.monitor_camera_v4l2 && camera_active;

    let selected: Option<(&DetectedAudioStream, String)> = if cfg.monitor_mic_streams {
        // 1. Prefer duplex streams from known conferencing apps, then any duplex stream.
        if let Some(stream) = eligible_streams
            .iter()
            .copied()
            .find(|s| s.has_active_output && s.has_active_mic && is_known_conferencing_app(s))
            .or_else(|| {
                eligible_streams
                    .iter()
                    .copied()
                    .find(|s| s.has_active_output && s.has_active_mic)
            })
        {
            let app_name = resolve_app_display_name(stream);
            Some((stream, format!("Duplex call audio detected ({app_name})")))
        } else if let Some(stream) = eligible_streams
            .iter()
            .copied()
            .find(|s| is_known_conferencing_app(s) && (s.has_active_output || s.has_active_mic))
        {
            let app_name = resolve_app_display_name(stream);
            Some((
                stream,
                format!("Active conferencing audio detected ({app_name})"),
            ))
        } else if effective_camera_active {
            eligible_streams
                .iter()
                .copied()
                .find(|s| s.has_active_mic)
                .map(|stream| (stream, "Camera + Microphone active".to_string()))
        } else {
            None
        }
    } else if effective_camera_active {
        eligible_streams
            .iter()
            .copied()
            .find(|s| s.has_active_mic)
            .map(|stream| (stream, "Camera + Microphone active".to_string()))
    } else {
        None
    };

    let (matched_stream, trigger_reason) = selected?;

    let app_display_name = resolve_app_display_name(matched_stream);
    let stream_node_id = {
        let trimmed = matched_stream.node_id.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    };

    let matched_event =
        match_calendar_event_within_window(events, now, CALENDAR_REVERSE_MATCH_WINDOW_MINUTES);

    let stream_key = stream_node_id
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| app_display_name.to_ascii_lowercase());
    let event_key = matched_event.map(|ev| ev.id.as_str()).unwrap_or("adhoc");
    let detection_key = format!("call:{stream_key}:{event_key}");

    let suggested_title = matched_event
        .map(|ev| ev.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{app_display_name} Call"));

    let countdown_secs = match cfg.mode {
        ListenerMode::AutoRecord => cfg.auto_record_countdown_secs,
        ListenerMode::Notify | ListenerMode::Off => 0,
    };

    Some(CallDetectionProposal {
        detection_key,
        mode: cfg.mode,
        trigger_reason,
        app_display_name,
        stream_node_id,
        camera_active: effective_camera_active,
        matched_calendar_event_id: matched_event.map(|ev| ev.id.clone()),
        matched_calendar_title: matched_event.map(|ev| ev.title.clone()),
        matched_attendees: matched_event
            .map(|ev| ev.attendees.clone())
            .unwrap_or_default(),
        matched_meeting_url: matched_event.and_then(|ev| ev.location_or_url.clone()),
        suggested_title,
        countdown_secs,
    })
}

impl VhService {
    /// Reads persisted call-listener configuration from `app_settings.extra_json`.
    pub fn get_listener_config(&self) -> VhResult<ListenerConfig> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT extra_json FROM app_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let config = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get(EXTRA_JSON_LISTENER_KEY).cloned())
            .and_then(|sub| serde_json::from_value::<ListenerConfig>(sub).ok())
            .unwrap_or_default();
        Ok(config)
    }

    /// Persists updated call-listener configuration under `app_settings.extra_json`.
    pub fn update_listener_config(&self, config: ListenerConfig) -> VhResult<ListenerConfig> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT extra_json FROM app_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let mut root_map = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(s).ok())
            .unwrap_or_default();
        root_map.insert(
            EXTRA_JSON_LISTENER_KEY.into(),
            serde_json::to_value(&config)?,
        );
        let updated_json = serde_json::to_string(&Value::Object(root_map))?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![updated_json],
        )?;
        Ok(config)
    }

    /// Polls live audio streams, V4L2 camera state, and cached calendar events for active call
    /// detection. Returns `Ok(None)` when the listener is `Off` or a recording session is active.
    pub async fn poll_call_listener(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<Option<CallDetectionProposal>> {
        let cfg = self.get_listener_config()?;
        if cfg.mode == ListenerMode::Off {
            return Ok(None);
        }

        let recording_status = self.get_recording_status()?;
        if recording_status.state != RecordingLifecycleState::Idle {
            return Ok(None);
        }

        let streams = self.list_capture_streams().await?;
        let calendar_events = self.get_cached_upcoming_calendar(workspace_id, now)?.events;
        let camera_active = if cfg.monitor_camera_v4l2 {
            detect_v4l2_camera_in_use()
        } else {
            false
        };

        Ok(evaluate_call_detection(
            &cfg,
            &streams,
            &calendar_events,
            camera_active,
            now,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;

    use crate::calendar::EnvOrMemorySecretStore;
    use crate::capture::{CaptureWorkbenchPrefs, FixtureAudioCaptureSource, StartRecordingRequest};
    use crate::models::Area;

    fn make_stream(
        node_id: &str,
        display_name: &str,
        binary_name: Option<&str>,
        application_id: Option<&str>,
        portal_app_id: Option<&str>,
        has_active_output: bool,
        has_active_mic: bool,
    ) -> DetectedAudioStream {
        DetectedAudioStream {
            node_id: node_id.to_string(),
            portal_app_id: portal_app_id.map(str::to_string),
            application_id: application_id.map(str::to_string),
            binary_name: binary_name.map(str::to_string),
            display_name: display_name.to_string(),
            has_active_output,
            has_active_mic,
        }
    }

    fn make_event(
        id: &str,
        title: &str,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
        attendees: &[&str],
        location_or_url: Option<&str>,
    ) -> UpcomingCalendarEvent {
        UpcomingCalendarEvent {
            id: id.to_string(),
            source_id: Some("cal-src-1".to_string()),
            source_provider: "ics".to_string(),
            source_label: "Work".to_string(),
            external_id: format!("ext-{id}"),
            title: title.to_string(),
            starts_at: starts_at.to_rfc3339(),
            ends_at: ends_at.to_rfc3339(),
            day_group: "Today".to_string(),
            time_label: "10:00".to_string(),
            attendees: attendees.iter().map(|s| (*s).to_string()).collect(),
            location_or_url: location_or_url.map(str::to_string),
            suggested_area: Area::Meetings,
            suggested_sub_area: None,
        }
    }

    fn fixed_now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-10-15T10:00:00Z")
            .expect("valid RFC 3339 test timestamp")
            .with_timezone(&Utc)
    }

    #[test]
    fn listener_config_defaults_and_serde_roundtrip() {
        let default_cfg = ListenerConfig::default();
        assert_eq!(default_cfg.mode, ListenerMode::Notify);
        assert!(default_cfg.monitor_mic_streams);
        assert!(default_cfg.monitor_camera_v4l2);
        assert_eq!(default_cfg.min_capture_seconds, 30);
        assert_eq!(default_cfg.auto_record_countdown_secs, 5);
        assert_eq!(default_cfg.auto_stop_countdown_secs, 9);
        assert!(default_cfg.desktop_notifications_enabled);
        assert_eq!(
            default_cfg.ignored_apps,
            vec!["spotify", "vlc", "mpv", "rhythmbox", "firefox-media"]
        );

        assert_eq!(
            serde_json::to_string(&ListenerMode::Off).unwrap(),
            "\"off\""
        );
        assert_eq!(
            serde_json::to_string(&ListenerMode::Notify).unwrap(),
            "\"notify\""
        );
        assert_eq!(
            serde_json::to_string(&ListenerMode::AutoRecord).unwrap(),
            "\"auto_record\""
        );

        // Partial JSON should backfill defaults cleanly via #[serde(default)].
        let parsed: ListenerConfig =
            serde_json::from_str(r#"{"mode":"auto_record","minCaptureSeconds":45}"#).unwrap();
        assert_eq!(parsed.mode, ListenerMode::AutoRecord);
        assert_eq!(parsed.min_capture_seconds, 45);
        assert_eq!(parsed.auto_record_countdown_secs, 5);
        assert_eq!(parsed.auto_stop_countdown_secs, 9);
        assert!(parsed.monitor_mic_streams);
    }

    #[test]
    fn listener_config_sqlite_roundtrip_preserves_other_extra_json_keys() {
        let dir = tempfile::tempdir().unwrap();
        let svc = VhService::open(dir.path().join("vh.sqlite"), dir.path().join("cfg"))
            .unwrap()
            .with_secret_store(Arc::new(EnvOrMemorySecretStore::new()));

        // Seed another extra_json entry first.
        svc.update_capture_workbench_prefs(CaptureWorkbenchPrefs {
            auto_meeting_monitor: true,
            auto_start_on_rule_match: false,
            copy_dictation_to_clipboard: true,
            preferred_mic_device_id: Some("mic-usb-1".to_string()),
            ..Default::default()
        })
        .unwrap();

        assert_eq!(
            svc.get_listener_config().unwrap(),
            ListenerConfig::default()
        );

        let custom = ListenerConfig {
            mode: ListenerMode::AutoRecord,
            monitor_mic_streams: true,
            monitor_camera_v4l2: false,
            min_capture_seconds: 60,
            auto_record_countdown_secs: 7,
            auto_stop_countdown_secs: 12,
            desktop_notifications_enabled: false,
            ignored_apps: vec!["spotify".to_string(), "obs".to_string()],
        };
        let saved = svc.update_listener_config(custom.clone()).unwrap();
        assert_eq!(saved, custom);
        assert_eq!(svc.get_listener_config().unwrap(), custom);

        // Ensure unrelated extra_json settings remain intact.
        let prefs = svc.get_capture_workbench_prefs().unwrap();
        assert!(prefs.auto_meeting_monitor);
        assert_eq!(prefs.preferred_mic_device_id.as_deref(), Some("mic-usb-1"));
    }

    #[test]
    fn ignored_apps_filter_blocks_spotify_even_when_duplex_or_camera_active() {
        let cfg = ListenerConfig::default();
        let now = fixed_now();

        let spotify_duplex = make_stream(
            "node-spotify",
            "Spotify",
            Some("spotify"),
            Some("com.spotify.Client"),
            Some("com.spotify.Client"),
            true,
            true,
        );
        let vlc_stream = make_stream(
            "node-vlc",
            "VLC Media Player",
            Some("vlc"),
            None,
            None,
            true,
            true,
        );

        assert!(evaluate_call_detection(&cfg, &[spotify_duplex], &[], true, now).is_none());
        assert!(evaluate_call_detection(&cfg, &[vlc_stream], &[], true, now).is_none());
    }

    #[test]
    fn duplex_stream_and_conferencing_app_and_camera_detection() {
        let now = fixed_now();
        let cfg = ListenerConfig::default();

        // Duplex Discord call triggers with Notify mode and 0s countdown.
        let discord = make_stream(
            "node-discord-1",
            "Discord",
            Some("Discord"),
            Some("com.discordapp.Discord"),
            None,
            true,
            true,
        );
        let proposal = evaluate_call_detection(&cfg, &[discord.clone()], &[], false, now)
            .expect("duplex Discord stream should trigger");
        assert_eq!(proposal.mode, ListenerMode::Notify);
        assert_eq!(proposal.countdown_secs, 0);
        assert_eq!(proposal.app_display_name, "Discord");
        assert_eq!(proposal.stream_node_id.as_deref(), Some("node-discord-1"));
        assert!(proposal.trigger_reason.contains("Duplex"));
        assert!(proposal.trigger_reason.contains("Discord"));
        assert_eq!(proposal.suggested_title, "Discord Call");
        assert_eq!(proposal.detection_key, "call:node-discord-1:adhoc");
        assert!(!proposal.camera_active);

        // ListenerMode::Off never triggers.
        let off_cfg = ListenerConfig {
            mode: ListenerMode::Off,
            ..ListenerConfig::default()
        };
        assert!(evaluate_call_detection(&off_cfg, &[discord], &[], true, now).is_none());

        // Known conferencing app with output-only still triggers.
        let zoom_output_only = make_stream(
            "node-zoom-2",
            "Zoom Workplace",
            Some("zoom"),
            None,
            None,
            true,
            false,
        );
        let zoom_proposal = evaluate_call_detection(&cfg, &[zoom_output_only], &[], false, now)
            .expect("active conferencing app should trigger");
        assert_eq!(zoom_proposal.app_display_name, "Zoom Workplace");
        assert_eq!(zoom_proposal.countdown_secs, 0);

        // Non-conferencing app with mic-only does NOT trigger without camera,
        // but DOES trigger when V4L2 camera is active.
        let browser_mic = make_stream(
            "node-chrome-9",
            "Chromium",
            Some("chromium"),
            None,
            None,
            false,
            true,
        );
        assert!(evaluate_call_detection(&cfg, &[browser_mic.clone()], &[], false, now).is_none());
        let cam_proposal = evaluate_call_detection(&cfg, &[browser_mic], &[], true, now)
            .expect("camera + active mic should trigger");
        assert!(cam_proposal.camera_active);
        assert_eq!(cam_proposal.trigger_reason, "Camera + Microphone active");
        assert_eq!(cam_proposal.app_display_name, "Chromium");
    }

    #[test]
    fn calendar_reverse_match_within_15_minutes_and_ignores_solo_and_all_day() {
        let now = fixed_now();

        // All-day event (24h) with attendees and URL must be ignored.
        let all_day = make_event(
            "ev-allday",
            "Company Offsite",
            now - Duration::hours(10),
            now + Duration::hours(14),
            &["alice@example.com", "bob@example.com"],
            Some("https://meet.google.com/all-day"),
        );

        // Solo event (0 attendees, no meeting URL) must be ignored.
        let solo = make_event(
            "ev-solo",
            "Focus Block",
            now - Duration::minutes(5),
            now + Duration::minutes(55),
            &[],
            None,
        );

        // Too far in the future (+25 min > 15 min window).
        let future = make_event(
            "ev-future",
            "Later Sync",
            now + Duration::minutes(25),
            now + Duration::minutes(55),
            &["alice@example.com"],
            Some("https://zoom.us/j/999"),
        );

        assert!(match_calendar_event_within_window(
            &[all_day.clone(), solo.clone(), future.clone()],
            now,
            15
        )
        .is_none());

        // Upcoming meeting starting in 10 minutes matches.
        let upcoming = make_event(
            "ev-upcoming",
            "Architecture Review",
            now + Duration::minutes(10),
            now + Duration::minutes(40),
            &["alice@example.com", "dion@example.com"],
            Some("https://meet.google.com/abc-defg-hij"),
        );
        let events_batch = [all_day.clone(), solo.clone(), future, upcoming.clone()];
        let matched = match_calendar_event_within_window(&events_batch, now, 15)
            .expect("event starting in 10 minutes should match");
        assert_eq!(matched.id, "ev-upcoming");

        // Zero-duration event started 10 minutes ago still matches via 15-minute post-start window
        // when it has a meeting URL even with 0 attendees.
        let just_started_url_only = make_event(
            "ev-url-only",
            "Quick Huddle",
            now - Duration::minutes(10),
            now - Duration::minutes(10),
            &[],
            Some("https://whereby.com/team"),
        );
        let url_only_batch = [just_started_url_only];
        let matched_url_only = match_calendar_event_within_window(&url_only_batch, now, 15)
            .expect("event within 15m after start with meeting URL should match");
        assert_eq!(matched_url_only.id, "ev-url-only");

        // Event that started 20 minutes ago and ended 16 minutes ago does not match.
        let ended = make_event(
            "ev-ended",
            "Finished Standup",
            now - Duration::minutes(20),
            now - Duration::minutes(16),
            &["alice@example.com"],
            Some("https://meet.google.com/old"),
        );
        assert!(match_calendar_event_within_window(&[ended], now, 15).is_none());
    }

    #[test]
    fn auto_record_mode_uses_5s_countdown_and_enriches_from_calendar() {
        let now = fixed_now();
        let auto_cfg = ListenerConfig {
            mode: ListenerMode::AutoRecord,
            ..ListenerConfig::default()
        };
        let notify_cfg = ListenerConfig {
            mode: ListenerMode::Notify,
            ..ListenerConfig::default()
        };

        let discord = make_stream(
            "node-42",
            "Discord",
            Some("Discord"),
            None,
            None,
            true,
            true,
        );
        let meeting = make_event(
            "ev-design-sync",
            "Weekly Design Sync",
            now - Duration::minutes(3),
            now + Duration::minutes(27),
            &["maya@example.com", "liam@example.com"],
            Some("https://meet.google.com/xyz-123"),
        );

        let auto_proposal = evaluate_call_detection(
            &auto_cfg,
            &[discord.clone()],
            &[meeting.clone()],
            false,
            now,
        )
        .expect("AutoRecord should emit proposal");
        assert_eq!(auto_proposal.mode, ListenerMode::AutoRecord);
        assert_eq!(auto_proposal.countdown_secs, 5);
        assert_eq!(
            auto_proposal.matched_calendar_event_id.as_deref(),
            Some("ev-design-sync")
        );
        assert_eq!(
            auto_proposal.matched_calendar_title.as_deref(),
            Some("Weekly Design Sync")
        );
        assert_eq!(
            auto_proposal.matched_attendees,
            vec!["maya@example.com", "liam@example.com"]
        );
        assert_eq!(
            auto_proposal.matched_meeting_url.as_deref(),
            Some("https://meet.google.com/xyz-123")
        );
        assert_eq!(auto_proposal.suggested_title, "Weekly Design Sync");
        assert_eq!(auto_proposal.detection_key, "call:node-42:ev-design-sync");

        let notify_proposal =
            evaluate_call_detection(&notify_cfg, &[discord], &[meeting], false, now)
                .expect("Notify should emit proposal");
        assert_eq!(notify_proposal.mode, ListenerMode::Notify);
        assert_eq!(notify_proposal.countdown_secs, 0);
        assert_eq!(notify_proposal.detection_key, auto_proposal.detection_key);
    }

    #[test]
    fn v4l2_device_path_helper_and_probe_are_safe() {
        assert!(is_v4l2_video_device_path(Path::new("/dev/video0")));
        assert!(is_v4l2_video_device_path(Path::new("/dev/video12")));
        assert!(!is_v4l2_video_device_path(Path::new("/dev/video")));
        assert!(!is_v4l2_video_device_path(Path::new("/dev/video0a")));
        assert!(!is_v4l2_video_device_path(Path::new("/dev/null")));
        // Must never panic regardless of host environment.
        let _ = detect_v4l2_camera_in_use();
    }

    #[tokio::test]
    async fn poll_call_listener_respects_mode_and_active_recording() {
        let dir = tempfile::tempdir().unwrap();
        let now = fixed_now();
        let discord = make_stream(
            "node-discord-live",
            "Discord",
            Some("Discord"),
            None,
            None,
            true,
            true,
        );
        let source = Arc::new(FixtureAudioCaptureSource::with_streams(vec![discord]));
        let svc = VhService::open(dir.path().join("vh.sqlite"), dir.path().join("cfg"))
            .unwrap()
            .with_secret_store(Arc::new(EnvOrMemorySecretStore::new()))
            .with_capture_source(source);
        let ws = svc.create_workspace("Test WS", now).unwrap();

        // Default Notify mode detects the live duplex Discord stream.
        let proposal = svc
            .poll_call_listener(&ws.id, now)
            .await
            .unwrap()
            .expect("should detect active duplex stream");
        assert_eq!(proposal.app_display_name, "Discord");
        assert_eq!(proposal.mode, ListenerMode::Notify);
        assert_eq!(proposal.countdown_secs, 0);

        // Off mode suppresses detection.
        svc.update_listener_config(ListenerConfig {
            mode: ListenerMode::Off,
            ..ListenerConfig::default()
        })
        .unwrap();
        assert!(svc.poll_call_listener(&ws.id, now).await.unwrap().is_none());

        // AutoRecord mode emits 5s countdown, then suppresses once recording is active.
        svc.update_listener_config(ListenerConfig {
            mode: ListenerMode::AutoRecord,
            ..ListenerConfig::default()
        })
        .unwrap();
        let auto_proposal = svc
            .poll_call_listener(&ws.id, now)
            .await
            .unwrap()
            .expect("AutoRecord should detect active duplex stream");
        assert_eq!(auto_proposal.countdown_secs, 5);

        svc.start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Discord Call".to_string()),
                capture_kind: None,
                selected_stream_node_ids: Some(vec!["node-discord-live".to_string()]),
                mic_device_id: None,
                target_area: Some(Area::Meetings),
                target_sub_area: None,
                lock_rule_destination: Some(true),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();

        assert!(svc.poll_call_listener(&ws.id, now).await.unwrap().is_none());
        let _ = svc.stop_recording_session(now).await.unwrap();
    }
}
