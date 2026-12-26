//! Maton AI Google Calendar Bridge, Pure-Rust RFC 5545 `.ics` File/URL Fallback,
//! 15-Minute SQLite Cache, and 1-Click `Capture-Meeting` Preparation (Issue #16).

use async_trait::async_trait;
use chrono::{
    DateTime, Datelike, Days, Duration, FixedOffset, NaiveDate, NaiveDateTime, SecondsFormat,
    TimeZone, Timelike, Utc, Weekday,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::time::Duration as StdDuration;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::models::{
    Area, CaptureDetail, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput,
};
use crate::service::VhService;
use crate::traits::{CalendarSource, ExternalCalendarEvent, SecretStore};

pub const MATON_API_KEY_SECRET: &str = "MATON_API_KEY";
pub const GOOGLE_CALENDAR_TOKEN_SECRET: &str = "GOOGLE_CALENDAR_TOKEN";
pub const OUTLOOK_CALENDAR_TOKEN_SECRET: &str = "OUTLOOK_CALENDAR_TOKEN";
pub const DEFAULT_MATON_GOOGLE_CALENDAR_ENDPOINT: &str =
    "https://gateway.maton.ai/google-calendar/calendar/v3/calendars/primary/events";
pub const DEFAULT_GOOGLE_CALENDAR_ENDPOINT: &str =
    "https://www.googleapis.com/calendar/v3/calendars/primary/events";
pub const DEFAULT_OUTLOOK_CALENDAR_ENDPOINT: &str =
    "https://graph.microsoft.com/v1.0/me/calendarview";
pub const CALENDAR_CACHE_TTL_SECONDS: i64 = 900; // 15 minutes

// ============================================================================
// SecretStore Helper (Headless-safe in-memory + env fallback + optional keyring hook)
// ============================================================================

/// Thread-safe `SecretStore` keeping session secrets strictly out of SQLite and
/// plaintext config files, with optional OS keyring backing store and `$ENV` fallback
/// for headless Linux environments.
pub struct EnvOrMemorySecretStore {
    entries: RwLock<HashMap<String, Option<String>>>,
    backing_store: Option<Arc<dyn SecretStore>>,
    allow_env_fallback: bool,
}

impl Default for EnvOrMemorySecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl EnvOrMemorySecretStore {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            backing_store: None,
            allow_env_fallback: true,
        }
    }

    pub fn in_memory_only() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            backing_store: None,
            allow_env_fallback: false,
        }
    }

    pub fn with_backing_store(backing: Arc<dyn SecretStore>, allow_env_fallback: bool) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            backing_store: Some(backing),
            allow_env_fallback,
        }
    }
}

impl SecretStore for EnvOrMemorySecretStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        {
            let guard = self
                .entries
                .read()
                .map_err(|_| VhError::Concurrency("SecretStore read lock poisoned".into()))?;
            if let Some(entry) = guard.get(key) {
                return Ok(entry.clone());
            }
        }

        if let Some(ref backing) = self.backing_store {
            if let Ok(Some(val)) = backing.get_secret(key) {
                let trimmed = val.trim().to_string();
                if !trimmed.is_empty() {
                    return Ok(Some(trimmed));
                }
            }
        }

        if self.allow_env_fallback {
            if let Ok(env_val) = std::env::var(key) {
                let trimmed = env_val.trim().to_string();
                if !trimmed.is_empty() {
                    return Ok(Some(trimmed));
                }
            }
        }

        Ok(None)
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation(format!(
                "Secret '{key}' cannot be empty"
            )));
        }
        {
            let mut guard = self
                .entries
                .write()
                .map_err(|_| VhError::Concurrency("SecretStore write lock poisoned".into()))?;
            guard.insert(key.to_string(), Some(trimmed.to_string()));
        }
        if let Some(ref backing) = self.backing_store {
            let _ = backing.set_secret(key, trimmed);
        }
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        {
            let mut guard = self
                .entries
                .write()
                .map_err(|_| VhError::Concurrency("SecretStore write lock poisoned".into()))?;
            guard.insert(key.to_string(), None);
        }
        if let Some(ref backing) = self.backing_store {
            let _ = backing.delete_secret(key);
        }
        Ok(())
    }
}

// ============================================================================
// Domain Models for Upcoming Calendar & Sources
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalendarProviderKind {
    #[serde(rename = "maton_google")]
    MatonGoogle,
    #[serde(rename = "google_calendar")]
    GoogleCalendar,
    #[serde(rename = "outlook_calendar")]
    OutlookCalendar,
    #[serde(rename = "ics_file")]
    IcsFile,
    #[serde(rename = "ics_url")]
    IcsUrl,
}

impl CalendarProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MatonGoogle => "maton_google",
            Self::GoogleCalendar => "google_calendar",
            Self::OutlookCalendar => "outlook_calendar",
            Self::IcsFile => "ics_file",
            Self::IcsUrl => "ics_url",
        }
    }

    pub fn default_label(&self) -> &'static str {
        match self {
            Self::MatonGoogle => "Maton AI · Google Calendar",
            Self::GoogleCalendar => "Google Calendar",
            Self::OutlookCalendar => "Outlook Calendar",
            Self::IcsFile => "Local .ics schedule",
            Self::IcsUrl => "ICS feed",
        }
    }
}

impl fmt::Display for CalendarProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CalendarProviderKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "maton_google" => Ok(Self::MatonGoogle),
            "google_calendar" => Ok(Self::GoogleCalendar),
            "outlook_calendar" => Ok(Self::OutlookCalendar),
            "ics_file" => Ok(Self::IcsFile),
            "ics_url" => Ok(Self::IcsUrl),
            other => Err(VhError::Validation(format!(
                "Invalid calendar provider '{other}'; expected 'maton_google', 'google_calendar', 'outlook_calendar', 'ics_file', or 'ics_url'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSourceConfig {
    pub id: String,
    pub workspace_id: String,
    pub provider: CalendarProviderKind,
    pub label: String,
    pub endpoint_or_path: String,
    pub enabled: bool,
    pub last_synced_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertCalendarSourceInput {
    pub workspace_id: String,
    pub provider: CalendarProviderKind,
    pub label: Option<String>,
    pub endpoint_or_path: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalendarSyncState {
    Unconfigured,
    Synced,
    Cached,
    OfflineCached,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingCalendarEvent {
    pub id: String,
    pub source_id: Option<String>,
    pub source_provider: String,
    pub source_label: String,
    pub external_id: String,
    pub title: String,
    pub starts_at: String,
    pub ends_at: String,
    pub day_group: String,
    pub time_label: String,
    pub attendees: Vec<String>,
    pub location_or_url: Option<String>,
    pub suggested_area: Area,
    pub suggested_sub_area: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingCalendarSnapshot {
    pub workspace_id: String,
    pub events: Vec<UpcomingCalendarEvent>,
    pub sources: Vec<CalendarSourceConfig>,
    pub has_maton_api_key: bool,
    #[serde(default)]
    pub has_google_calendar_token: bool,
    #[serde(default)]
    pub has_outlook_calendar_token: bool,
    pub sync_state: CalendarSyncState,
    pub status_notice: Option<String>,
    pub last_synced_at: Option<String>,
}

// ============================================================================
// 1. Maton AI Google Calendar Bridge (CalendarSource)
// ============================================================================

pub struct MatonGoogleCalendarSource {
    endpoint_url: String,
    secret_store: Arc<dyn SecretStore>,
}

impl MatonGoogleCalendarSource {
    pub fn new(secret_store: Arc<dyn SecretStore>) -> Self {
        Self::with_endpoint(DEFAULT_MATON_GOOGLE_CALENDAR_ENDPOINT, secret_store)
    }

    pub fn with_endpoint(
        endpoint_url: impl Into<String>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            endpoint_url: endpoint_url.into(),
            secret_store,
        }
    }

    pub async fn fetch_window(
        &self,
        from: DateTime<Utc>,
        horizon_end: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        let api_key = self
            .secret_store
            .get_secret(MATON_API_KEY_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                VhError::Provider("MATON_API_KEY is not set in SecretStore".to_string())
            })?;

        let time_min = from.to_rfc3339_opts(SecondsFormat::Secs, true);
        let time_max = horizon_end.to_rfc3339_opts(SecondsFormat::Secs, true);
        let max_results = limit.max(1).to_string();

        let client = build_http_client(&self.endpoint_url)?;
        let response = client
            .get(&self.endpoint_url)
            .query(&[
                ("singleEvents", "true"),
                ("orderBy", "startTime"),
                ("timeMin", time_min.as_str()),
                ("timeMax", time_max.as_str()),
                ("maxResults", max_results.as_str()),
            ])
            .header("Authorization", format!("Bearer {api_key}"))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Maton AI calendar request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(VhError::Provider(format!(
                "Maton AI calendar returned HTTP {}",
                response.status()
            )));
        }

        let parsed: GoogleCalendarEventsResponse = response
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Maton AI calendar JSON: {e}")))?;

        let mut events: Vec<(DateTime<Utc>, ExternalCalendarEvent)> = Vec::new();
        for (idx, item) in parsed.items.into_iter().enumerate() {
            if item
                .status
                .as_deref()
                .map(|s| s.eq_ignore_ascii_case("cancelled"))
                .unwrap_or(false)
            {
                continue;
            }

            let Some((start_dt, is_all_day)) = item.start.as_ref().and_then(parse_google_time)
            else {
                continue;
            };
            let end_dt = item
                .end
                .as_ref()
                .and_then(parse_google_time)
                .map(|(dt, _)| dt)
                .unwrap_or_else(|| {
                    if is_all_day {
                        start_dt + Duration::days(1)
                    } else {
                        start_dt + Duration::minutes(30)
                    }
                });

            if end_dt <= from || start_dt >= horizon_end {
                continue;
            }

            let title = item
                .summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled meeting")
                .to_string();

            let external_id = item
                .id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("maton-evt-{idx}-{}", start_dt.timestamp()));

            let attendees = item
                .attendees
                .into_iter()
                .filter_map(|a| {
                    let name = a.display_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    let email = a.email.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    match (name, email) {
                        (Some(n), Some(e)) if !n.eq_ignore_ascii_case(e) => {
                            Some(format!("{n} <{e}>"))
                        }
                        (_, Some(e)) => Some(e.to_string()),
                        (Some(n), None) => Some(n.to_string()),
                        (None, None) => None,
                    }
                })
                .collect();

            let location_or_url = item
                .hangout_link
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    item.location
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .map(String::from);

            events.push((
                start_dt,
                ExternalCalendarEvent {
                    external_id,
                    title,
                    starts_at: start_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    ends_at: end_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    attendees,
                    location_or_url,
                    suggested_area: Area::Meetings,
                    suggested_sub_area: Some("Work".into()),
                },
            ));
        }

        events.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.external_id.cmp(&b.1.external_id))
        });
        Ok(events
            .into_iter()
            .take(limit.max(1))
            .map(|(_, ev)| ev)
            .collect())
    }
}

#[derive(Debug, Deserialize)]
struct GoogleCalendarEventsResponse {
    #[serde(default)]
    items: Vec<GoogleCalendarItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleCalendarItem {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    start: Option<GoogleEventTime>,
    #[serde(default)]
    end: Option<GoogleEventTime>,
    #[serde(default)]
    attendees: Vec<GoogleAttendee>,
    #[serde(default)]
    hangout_link: Option<String>,
    #[serde(default)]
    location: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEventTime {
    #[serde(default)]
    date_time: Option<String>,
    #[serde(default)]
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleAttendee {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

#[async_trait]
impl CalendarSource for MatonGoogleCalendarSource {
    fn source_kind(&self) -> &str {
        "maton_google"
    }

    async fn fetch_upcoming(
        &self,
        from: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        self.fetch_window(from, end_of_tomorrow_utc(from), limit)
            .await
    }
}

fn parse_google_time(t: &GoogleEventTime) -> Option<(DateTime<Utc>, bool)> {
    if let Some(ref dt_str) = t.date_time {
        if let Ok(dt) = DateTime::parse_from_rfc3339(dt_str.trim()) {
            return Some((dt.with_timezone(&Utc), false));
        }
    }
    if let Some(ref date_str) = t.date {
        if let Ok(naive_date) = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d") {
            let dt = naive_date.and_hms_opt(0, 0, 0)?.and_utc();
            return Some((dt, true));
        }
    }
    None
}

// ============================================================================
// 1b. Direct Google Calendar API v3 & Outlook / Microsoft Graph Calendar
// ============================================================================

pub struct DirectGoogleCalendarSource {
    endpoint_url: String,
    secret_store: Arc<dyn SecretStore>,
}

impl DirectGoogleCalendarSource {
    pub fn with_endpoint(
        endpoint_url: impl Into<String>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            endpoint_url: endpoint_url.into(),
            secret_store,
        }
    }

    pub async fn fetch_window(
        &self,
        from: DateTime<Utc>,
        horizon_end: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        let token = self
            .secret_store
            .get_secret(GOOGLE_CALENDAR_TOKEN_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                VhError::Provider("GOOGLE_CALENDAR_TOKEN is not set in SecretStore".to_string())
            })?;

        let time_min = from.to_rfc3339_opts(SecondsFormat::Secs, true);
        let time_max = horizon_end.to_rfc3339_opts(SecondsFormat::Secs, true);
        let max_results = limit.max(1).to_string();

        let client = build_http_client(&self.endpoint_url)?;
        let response = client
            .get(&self.endpoint_url)
            .query(&[
                ("singleEvents", "true"),
                ("orderBy", "startTime"),
                ("timeMin", time_min.as_str()),
                ("timeMax", time_max.as_str()),
                ("maxResults", max_results.as_str()),
            ])
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Google Calendar API request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(VhError::Provider(format!(
                "Google Calendar API returned HTTP {}",
                response.status()
            )));
        }

        let parsed: GoogleCalendarEventsResponse = response
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Google Calendar JSON: {e}")))?;

        let mut events: Vec<(DateTime<Utc>, ExternalCalendarEvent)> = Vec::new();
        for (idx, item) in parsed.items.into_iter().enumerate() {
            if item
                .status
                .as_deref()
                .map(|s| s.eq_ignore_ascii_case("cancelled"))
                .unwrap_or(false)
            {
                continue;
            }
            let Some((start_dt, is_all_day)) = item.start.as_ref().and_then(parse_google_time)
            else {
                continue;
            };
            let end_dt = item
                .end
                .as_ref()
                .and_then(parse_google_time)
                .map(|(dt, _)| dt)
                .unwrap_or_else(|| {
                    if is_all_day {
                        start_dt + Duration::days(1)
                    } else {
                        start_dt + Duration::minutes(30)
                    }
                });
            if end_dt <= from || start_dt >= horizon_end {
                continue;
            }
            let title = item
                .summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled meeting")
                .to_string();
            let external_id = item
                .id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("gcal-evt-{idx}-{}", start_dt.timestamp()));
            let attendees = item
                .attendees
                .into_iter()
                .filter_map(|a| {
                    let name = a.display_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    let email = a.email.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    match (name, email) {
                        (Some(n), Some(e)) if !n.eq_ignore_ascii_case(e) => {
                            Some(format!("{n} <{e}>"))
                        }
                        (_, Some(e)) => Some(e.to_string()),
                        (Some(n), None) => Some(n.to_string()),
                        (None, None) => None,
                    }
                })
                .collect();
            let location_or_url = item
                .hangout_link
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    item.location
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .map(String::from);

            events.push((
                start_dt,
                ExternalCalendarEvent {
                    external_id,
                    title,
                    starts_at: start_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    ends_at: end_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    attendees,
                    location_or_url,
                    suggested_area: Area::Meetings,
                    suggested_sub_area: Some("Work".into()),
                },
            ));
        }

        events.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.external_id.cmp(&b.1.external_id))
        });
        Ok(events
            .into_iter()
            .take(limit.max(1))
            .map(|(_, ev)| ev)
            .collect())
    }
}

pub struct OutlookGraphCalendarSource {
    endpoint_url: String,
    secret_store: Arc<dyn SecretStore>,
}

impl OutlookGraphCalendarSource {
    pub fn with_endpoint(
        endpoint_url: impl Into<String>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            endpoint_url: endpoint_url.into(),
            secret_store,
        }
    }

    pub async fn fetch_window(
        &self,
        from: DateTime<Utc>,
        horizon_end: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        let token = self
            .secret_store
            .get_secret(OUTLOOK_CALENDAR_TOKEN_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                VhError::Provider("OUTLOOK_CALENDAR_TOKEN is not set in SecretStore".to_string())
            })?;

        let start_dt_str = from.to_rfc3339_opts(SecondsFormat::Secs, true);
        let end_dt_str = horizon_end.to_rfc3339_opts(SecondsFormat::Secs, true);
        let top_str = limit.max(1).to_string();

        let client = build_http_client(&self.endpoint_url)?;
        let response = client
            .get(&self.endpoint_url)
            .query(&[
                ("startDateTime", start_dt_str.as_str()),
                ("endDateTime", end_dt_str.as_str()),
                ("$top", top_str.as_str()),
                ("$orderby", "start/dateTime"),
            ])
            .header("Authorization", format!("Bearer {token}"))
            .header("Prefer", "outlook.timezone=\"UTC\"")
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Outlook Graph calendar request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(VhError::Provider(format!(
                "Outlook Graph calendar returned HTTP {}",
                response.status()
            )));
        }

        let parsed: OutlookCalendarEventsResponse = response
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Outlook Graph calendar JSON: {e}")))?;

        let mut events: Vec<(DateTime<Utc>, ExternalCalendarEvent)> = Vec::new();
        for (idx, item) in parsed.value.into_iter().enumerate() {
            if item.is_cancelled.unwrap_or(false) {
                continue;
            }
            let Some(start_dt) = item.start.as_ref().and_then(parse_outlook_time) else {
                continue;
            };
            let end_dt = item
                .end
                .as_ref()
                .and_then(parse_outlook_time)
                .unwrap_or_else(|| start_dt + Duration::minutes(30));
            if end_dt <= from || start_dt >= horizon_end {
                continue;
            }

            let title = item
                .subject
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled meeting")
                .to_string();
            let external_id = item
                .id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("outlook-evt-{idx}-{}", start_dt.timestamp()));
            let attendees = item
                .attendees
                .into_iter()
                .filter_map(|a| {
                    let addr = a.email_address?;
                    let name = addr.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    let email = addr
                        .address
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    match (name, email) {
                        (Some(n), Some(e)) if !n.eq_ignore_ascii_case(e) => {
                            Some(format!("{n} <{e}>"))
                        }
                        (_, Some(e)) => Some(e.to_string()),
                        (Some(n), None) => Some(n.to_string()),
                        (None, None) => None,
                    }
                })
                .collect();
            let location_or_url = item
                .online_meeting
                .and_then(|m| m.join_url)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    item.online_meeting_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                })
                .or_else(|| {
                    item.location
                        .and_then(|l| l.display_name)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                });

            events.push((
                start_dt,
                ExternalCalendarEvent {
                    external_id,
                    title,
                    starts_at: start_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    ends_at: end_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    attendees,
                    location_or_url,
                    suggested_area: Area::Meetings,
                    suggested_sub_area: Some("Work".into()),
                },
            ));
        }

        events.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.external_id.cmp(&b.1.external_id))
        });
        Ok(events
            .into_iter()
            .take(limit.max(1))
            .map(|(_, ev)| ev)
            .collect())
    }
}

#[derive(Debug, Deserialize)]
struct OutlookCalendarEventsResponse {
    #[serde(default)]
    value: Vec<OutlookCalendarItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookCalendarItem {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    is_cancelled: Option<bool>,
    #[serde(default)]
    start: Option<OutlookEventTime>,
    #[serde(default)]
    end: Option<OutlookEventTime>,
    #[serde(default)]
    attendees: Vec<OutlookAttendee>,
    #[serde(default)]
    online_meeting: Option<OutlookOnlineMeeting>,
    #[serde(default)]
    online_meeting_url: Option<String>,
    #[serde(default)]
    location: Option<OutlookLocation>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookEventTime {
    #[serde(default)]
    date_time: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookAttendee {
    #[serde(default)]
    email_address: Option<OutlookEmailAddress>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookEmailAddress {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookOnlineMeeting {
    #[serde(default)]
    join_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlookLocation {
    #[serde(default)]
    display_name: Option<String>,
}

fn parse_outlook_time(t: &OutlookEventTime) -> Option<DateTime<Utc>> {
    let raw = t.date_time.as_deref()?.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    // Microsoft Graph returns UTC strings without trailing Z, e.g. `2026-12-27T10:00:00.0000000`
    let trimmed = raw.trim_end_matches('Z');
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(Utc.from_utc_datetime(&ndt));
        }
    }
    if let Ok(nd) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return nd.and_hms_opt(0, 0, 0).map(|ndt| Utc.from_utc_datetime(&ndt));
    }
    None
}

// ============================================================================
// 2. Read-Only Local `.ics` File & `.ics` URL Fallback (CalendarSource)
// ============================================================================

#[derive(Debug, Clone)]
enum IcsTarget {
    File(PathBuf),
    Url(String),
}

#[derive(Debug, Clone)]
pub struct IcsCalendarSource {
    target: IcsTarget,
}

pub fn normalize_ics_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("webcals://") {
        format!("https://{}", &trimmed["webcals://".len()..])
    } else if lower.starts_with("webcal://") {
        format!("https://{}", &trimmed["webcal://".len()..])
    } else {
        trimmed.to_string()
    }
}

impl IcsCalendarSource {
    pub fn from_file(path: impl Into<PathBuf>) -> Self {
        let raw_buf: PathBuf = path.into();
        let expanded = raw_buf
            .to_str()
            .map(crate::context::expand_tilde_path)
            .unwrap_or(raw_buf);
        Self {
            target: IcsTarget::File(expanded),
        }
    }

    pub fn from_url(url: impl Into<String>) -> Self {
        Self {
            target: IcsTarget::Url(normalize_ics_url(&url.into())),
        }
    }

    pub async fn fetch_window(
        &self,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        let raw_ics = match &self.target {
            IcsTarget::File(path) => tokio::fs::read_to_string(path).await.map_err(|e| {
                VhError::Provider(format!("Failed to read .ics file '{}': {e}", path.display()))
            })?,
            IcsTarget::Url(url) => {
                let normalized_url = normalize_ics_url(url);
                let client = build_http_client(&normalized_url)?;
                let resp = client
                    .get(&normalized_url)
                    .header("Accept", "text/calendar, text/plain, */*")
                    .send()
                    .await
                    .map_err(|e| VhError::Provider(format!("Failed to fetch .ics URL: {e}")))?;
                if !resp.status().is_success() {
                    return Err(VhError::Provider(format!(
                        "ICS feed returned HTTP {}",
                        resp.status()
                    )));
                }
                resp.text()
                    .await
                    .map_err(|e| VhError::Provider(format!("Failed to read .ics body: {e}")))?
            }
        };

        parse_ics_events_in_window(&raw_ics, from, until, limit)
    }
}

#[async_trait]
impl CalendarSource for IcsCalendarSource {
    fn source_kind(&self) -> &str {
        match self.target {
            IcsTarget::File(_) => "ics_file",
            IcsTarget::Url(_) => "ics_url",
        }
    }

    async fn fetch_upcoming(
        &self,
        from: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        self.fetch_window(from, end_of_tomorrow_utc(from), limit)
            .await
    }
}

/// Pure-Rust RFC 5545 `VCALENDAR` / `VEVENT` parser handling line unfolding,
/// UTC `Z`, `TZID`, and `VALUE=DATE` timestamps, `STATUS:CANCELLED` filtering,
/// and today/tomorrow horizon filtering sorted ascending by `starts_at`.
pub fn parse_ics_events(
    raw_ics: &str,
    from: DateTime<Utc>,
    limit: usize,
) -> VhResult<Vec<ExternalCalendarEvent>> {
    parse_ics_events_in_window(raw_ics, from, end_of_tomorrow_utc(from), limit)
}

/// Pure-Rust RFC 5545 `VCALENDAR` / `VEVENT` parser for an arbitrary `[from, until)` window,
/// supporting `RRULE` (`FREQ=DAILY` / `FREQ=WEEKLY`, `INTERVAL`, `COUNT`, `UNTIL`, `BYDAY`)
/// and `EXDATE` exclusions.
pub fn parse_ics_events_in_window(
    raw_ics: &str,
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    limit: usize,
) -> VhResult<Vec<ExternalCalendarEvent>> {
    let lines = unfold_ics_lines(raw_ics);
    let tz_offsets = extract_vtimezone_offsets(&lines);

    let mut in_vevent = false;
    let mut uid: Option<String> = None;
    let mut summary: Option<String> = None;
    let mut status: Option<String> = None;
    let mut dtstart: Option<(DateTime<Utc>, bool)> = None;
    let mut dtend: Option<DateTime<Utc>> = None;
    let mut duration_secs: Option<i64> = None;
    let mut location: Option<String> = None;
    let mut url: Option<String> = None;
    let mut attendees: Vec<String> = Vec::new();
    let mut rrule: Option<String> = None;
    let mut exdates: Vec<DateTime<Utc>> = Vec::new();
    let mut event_seq: usize = 0;

    let mut results: Vec<(DateTime<Utc>, ExternalCalendarEvent)> = Vec::new();

    for line in &lines {
        let trimmed = line.trim_end();
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_vevent = true;
            uid = None;
            summary = None;
            status = None;
            dtstart = None;
            dtend = None;
            duration_secs = None;
            location = None;
            url = None;
            attendees.clear();
            rrule = None;
            exdates.clear();
            continue;
        }

        if trimmed.eq_ignore_ascii_case("END:VEVENT") {
            if in_vevent {
                event_seq += 1;
                let is_cancelled = status
                    .as_deref()
                    .map(|s| s.trim().eq_ignore_ascii_case("CANCELLED"))
                    .unwrap_or(false);

                if !is_cancelled {
                    if let Some((start_dt, is_all_day)) = dtstart {
                        let resolved_end = dtend.unwrap_or_else(|| {
                            if let Some(secs) = duration_secs {
                                Duration::try_seconds(secs.max(60))
                                    .and_then(|d| start_dt.checked_add_signed(d))
                                    .unwrap_or(start_dt)
                            } else if is_all_day {
                                start_dt
                                    .checked_add_signed(Duration::days(1))
                                    .unwrap_or(start_dt)
                            } else {
                                start_dt
                                    .checked_add_signed(Duration::minutes(30))
                                    .unwrap_or(start_dt)
                            }
                        });

                        let title = summary
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Untitled meeting")
                            .to_string();
                        let base_uid = uid
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .unwrap_or_else(|| {
                                format!("ics-evt-{event_seq}-{}", start_dt.timestamp())
                            });
                        let location_or_url = url
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                location.as_deref().map(str::trim).filter(|s| !s.is_empty())
                            })
                            .map(String::from);

                        let event_span = (resolved_end - start_dt).max(Duration::minutes(1));

                        if let Some(ref rrule_raw) = rrule {
                            let occurrences = expand_rrule_occurrences(
                                start_dt,
                                is_all_day,
                                event_span,
                                rrule_raw,
                                &exdates,
                                from,
                                until,
                                &tz_offsets,
                            );
                            for occ_start in occurrences {
                                let occ_end = occ_start
                                    .checked_add_signed(event_span)
                                    .unwrap_or(DateTime::<Utc>::MAX_UTC);
                                let occ_id = format!("{base_uid}#{}", occ_start.timestamp());
                                results.push((
                                    occ_start,
                                    ExternalCalendarEvent {
                                        external_id: occ_id,
                                        title: title.clone(),
                                        starts_at: occ_start
                                            .to_rfc3339_opts(SecondsFormat::Secs, true),
                                        ends_at: occ_end
                                            .to_rfc3339_opts(SecondsFormat::Secs, true),
                                        attendees: attendees.clone(),
                                        location_or_url: location_or_url.clone(),
                                        suggested_area: Area::Meetings,
                                        suggested_sub_area: Some("Work".into()),
                                    },
                                ));
                            }
                        } else if !is_exdate(&exdates, start_dt, is_all_day)
                            && resolved_end > from
                            && start_dt < until
                        {
                            results.push((
                                start_dt,
                                ExternalCalendarEvent {
                                    external_id: base_uid,
                                    title,
                                    starts_at: start_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                                    ends_at: resolved_end
                                        .to_rfc3339_opts(SecondsFormat::Secs, true),
                                    attendees: attendees.clone(),
                                    location_or_url,
                                    suggested_area: Area::Meetings,
                                    suggested_sub_area: Some("Work".into()),
                                },
                            ));
                        }
                    }
                }
            }
            in_vevent = false;
            continue;
        }

        if !in_vevent {
            continue;
        }

        let Some((prop_name, params_map, raw_val)) = parse_ics_property_line(trimmed) else {
            continue;
        };

        match prop_name.as_str() {
            "UID" => {
                uid = Some(unescape_ics_text(raw_val));
            }
            "SUMMARY" => {
                summary = Some(unescape_ics_text(raw_val).replace('\n', " "));
            }
            "STATUS" => {
                status = Some(raw_val.trim().to_string());
            }
            "DTSTART" => {
                dtstart = parse_ics_datetime(raw_val, &params_map, &tz_offsets);
            }
            "DTEND" => {
                dtend = parse_ics_datetime(raw_val, &params_map, &tz_offsets).map(|(dt, _)| dt);
            }
            "DURATION" => {
                duration_secs = parse_ics_duration_secs(raw_val.trim());
            }
            "LOCATION" => {
                location = Some(unescape_ics_text(raw_val));
            }
            "URL" => {
                url = Some(raw_val.trim().to_string());
            }
            "RRULE" => {
                rrule = Some(raw_val.trim().to_string());
            }
            "EXDATE" => {
                for part in raw_val.split(',') {
                    if let Some((dt, _)) = parse_ics_datetime(part, &params_map, &tz_offsets) {
                        exdates.push(dt);
                    }
                }
            }
            "ATTENDEE" => {
                let email = strip_mailto(raw_val.trim());
                let cn = params_map
                    .get("CN")
                    .map(|s| unescape_ics_text(s))
                    .filter(|s| !s.trim().is_empty());
                let formatted = match (cn, email.is_empty()) {
                    (Some(name), false) if !name.eq_ignore_ascii_case(email) => {
                        format!("{name} <{email}>")
                    }
                    (Some(name), _) => name,
                    (None, false) => email.to_string(),
                    (None, true) => continue,
                };
                attendees.push(formatted);
            }
            _ => {}
        }
    }

    results.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.external_id.cmp(&b.1.external_id))
    });
    Ok(results
        .into_iter()
        .take(limit.max(1))
        .map(|(_, ev)| ev)
        .collect())
}

fn is_exdate(exdates: &[DateTime<Utc>], occ_start: DateTime<Utc>, is_all_day: bool) -> bool {
    if is_all_day {
        let occ_date = occ_start.date_naive();
        exdates.iter().any(|ex| ex.date_naive() == occ_date)
    } else {
        exdates.iter().any(|ex| *ex == occ_start)
    }
}

fn parse_rrule_weekday(token: &str) -> Option<Weekday> {
    let clean = token.trim().to_ascii_uppercase();
    let suffix = if clean.len() >= 2 {
        &clean[clean.len() - 2..]
    } else {
        clean.as_str()
    };
    match suffix {
        "MO" => Some(Weekday::Mon),
        "TU" => Some(Weekday::Tue),
        "WE" => Some(Weekday::Wed),
        "TH" => Some(Weekday::Thu),
        "FR" => Some(Weekday::Fri),
        "SA" => Some(Weekday::Sat),
        "SU" => Some(Weekday::Sun),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_rrule_occurrences(
    dtstart: DateTime<Utc>,
    is_all_day: bool,
    event_span: Duration,
    rrule_raw: &str,
    exdates: &[DateTime<Utc>],
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    tz_offsets: &HashMap<String, i32>,
) -> Vec<DateTime<Utc>> {
    const MAX_RRULE_STEPS: usize = 500;

    let mut freq: Option<String> = None;
    let mut interval: i64 = 1;
    let mut count: Option<usize> = None;
    let mut rrule_until: Option<DateTime<Utc>> = None;
    let mut byday: Vec<Weekday> = Vec::new();

    for part in rrule_raw.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => freq = Some(v.trim().to_ascii_uppercase()),
            "INTERVAL" => {
                let iv_trimmed = v.trim();
                if let Ok(iv) = iv_trimmed.parse::<i64>() {
                    interval = iv.max(1);
                } else if !iv_trimmed.is_empty() && iv_trimmed.chars().all(|c| c.is_ascii_digit()) {
                    interval = i64::MAX;
                }
            }
            "COUNT" => {
                if let Ok(c) = v.trim().parse::<usize>() {
                    count = Some(c);
                }
            }
            "UNTIL" => {
                if let Some((dt, all_day_until)) =
                    parse_ics_datetime(v.trim(), &HashMap::new(), tz_offsets)
                {
                    rrule_until = Some(if all_day_until {
                        dt + Duration::days(1) - Duration::seconds(1)
                    } else {
                        dt
                    });
                }
            }
            "BYDAY" => {
                for tok in v.split(',') {
                    if let Some(wd) = parse_rrule_weekday(tok) {
                        if !byday.contains(&wd) {
                            byday.push(wd);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let freq_str = freq.as_deref().unwrap_or("");
    let mut out = Vec::new();

    if freq_str != "DAILY" && freq_str != "WEEKLY" {
        if !is_exdate(exdates, dtstart, is_all_day)
            && dtstart
                .checked_add_signed(event_span)
                .map(|end| end > from)
                .unwrap_or(true)
            && dtstart < until
        {
            out.push(dtstart);
        }
        return out;
    }

    if freq_str == "WEEKLY" && !byday.is_empty() {
        let ordered_days = [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ];
        let start_date = dtstart.date_naive();
        let start_time = dtstart.time();
        let mut week_monday = start_date
            .checked_sub_days(Days::new(u64::from(
                start_date.weekday().num_days_from_monday(),
            )))
            .unwrap_or(start_date);

        let week_step_days_opt = interval.checked_mul(7);
        if count.is_none() {
            if let Some(week_step_days) = week_step_days_opt {
                let earliest_needed = from
                    .checked_sub_signed(event_span)
                    .unwrap_or(from)
                    .date_naive();
                let diff_days = (earliest_needed - week_monday).num_days();
                if diff_days > week_step_days {
                    let skip_weeks = (diff_days / week_step_days) - 1;
                    if let Some(next_monday) = skip_weeks
                        .checked_mul(week_step_days)
                        .and_then(|d| u64::try_from(d).ok())
                        .and_then(|d| week_monday.checked_add_days(Days::new(d)))
                    {
                        week_monday = next_monday;
                    }
                }
            }
        }

        let mut total_occ = 0usize;
        let mut steps = 0usize;
        'outer: loop {
            if steps >= MAX_RRULE_STEPS {
                break;
            }
            steps += 1;

            for wd in ordered_days {
                if !byday.contains(&wd) {
                    continue;
                }
                let Some(occ_date) =
                    week_monday.checked_add_days(Days::new(u64::from(wd.num_days_from_monday())))
                else {
                    break 'outer;
                };
                let occ_start = occ_date.and_time(start_time).and_utc();
                if occ_start < dtstart {
                    continue;
                }
                if let Some(ru) = rrule_until {
                    if occ_start > ru {
                        break 'outer;
                    }
                }
                if occ_start >= until {
                    break 'outer;
                }
                total_occ += 1;
                if let Some(max_c) = count {
                    if total_occ > max_c {
                        break 'outer;
                    }
                }
                if !is_exdate(exdates, occ_start, is_all_day)
                    && occ_start
                        .checked_add_signed(event_span)
                        .map(|end| end > from)
                        .unwrap_or(true)
                    && occ_start < until
                {
                    out.push(occ_start);
                }
            }
            let Some(next_monday) = week_step_days_opt
                .and_then(|d| u64::try_from(d).ok())
                .and_then(|d| week_monday.checked_add_days(Days::new(d)))
            else {
                break;
            };
            week_monday = next_monday;
            if week_monday
                .and_hms_opt(0, 0, 0)
                .map(|ndt| ndt.and_utc() >= until)
                .unwrap_or(true)
            {
                break;
            }
        }
        return out;
    }

    let step_days_opt = if freq_str == "WEEKLY" {
        interval.checked_mul(7)
    } else {
        Some(interval)
    };
    let mut cur = dtstart;

    if count.is_none()
        && cur
            .checked_add_signed(event_span)
            .map(|end| end < from)
            .unwrap_or(false)
    {
        if let Some(step_days) = step_days_opt {
            let earliest_needed = from.checked_sub_signed(event_span).unwrap_or(from);
            let diff_days = (earliest_needed - cur).num_days();
            if diff_days > step_days {
                let skip_steps = (diff_days / step_days) - 1;
                if let Some(next_cur) = skip_steps
                    .checked_mul(step_days)
                    .and_then(Duration::try_days)
                    .and_then(|d| cur.checked_add_signed(d))
                {
                    cur = next_cur;
                }
            }
        }
    }

    let mut total_occ = 0usize;
    let mut steps = 0usize;
    loop {
        if steps >= MAX_RRULE_STEPS {
            break;
        }
        steps += 1;

        if let Some(ru) = rrule_until {
            if cur > ru {
                break;
            }
        }
        if cur >= until {
            break;
        }
        total_occ += 1;
        if let Some(max_c) = count {
            if total_occ > max_c {
                break;
            }
        }
        if !is_exdate(exdates, cur, is_all_day)
            && cur
                .checked_add_signed(event_span)
                .map(|end| end > from)
                .unwrap_or(true)
            && cur < until
        {
            out.push(cur);
        }
        let Some(next_cur) = step_days_opt
            .and_then(Duration::try_days)
            .and_then(|d| cur.checked_add_signed(d))
        else {
            break;
        };
        cur = next_cur;
    }

    out
}

fn unfold_ics_lines(raw_ics: &str) -> Vec<String> {
    let normalized = raw_ics.replace("\r\n", "\n").replace('\r', "\n");
    let mut logical_lines: Vec<String> = Vec::new();
    for raw_line in normalized.split('\n') {
        if let Some(rest) = raw_line
            .strip_prefix(' ')
            .or_else(|| raw_line.strip_prefix('\t'))
        {
            if let Some(prev) = logical_lines.last_mut() {
                prev.push_str(rest);
                continue;
            }
        }
        if !raw_line.is_empty() {
            logical_lines.push(raw_line.to_string());
        }
    }
    logical_lines
}

fn parse_ics_property_line(line: &str) -> Option<(String, HashMap<String, String>, &str)> {
    let mut in_quotes = false;
    let mut colon_idx = None;
    for (idx, ch) in line.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ':' && !in_quotes {
            colon_idx = Some(idx);
            break;
        }
    }
    let idx = colon_idx?;
    let left = &line[..idx];
    let right = &line[idx + 1..];

    // Split left into property name and ;PARAM=VALUE segments respecting quotes
    let mut segments: Vec<&str> = Vec::new();
    let mut seg_start = 0;
    let mut quoted = false;
    for (i, ch) in left.char_indices() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch == ';' && !quoted {
            segments.push(&left[seg_start..i]);
            seg_start = i + 1;
        }
    }
    segments.push(&left[seg_start..]);

    let prop_name = segments.first()?.trim().to_ascii_uppercase();
    if prop_name.is_empty() {
        return None;
    }

    let mut params_map = HashMap::new();
    for param_seg in segments.iter().skip(1) {
        if let Some((k, v)) = param_seg.split_once('=') {
            let key = k.trim().to_ascii_uppercase();
            let val = v.trim().trim_matches('"').to_string();
            params_map.insert(key, val);
        }
    }

    Some((prop_name, params_map, right))
}

fn unescape_ics_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn strip_mailto(raw: &str) -> &str {
    if raw.len() >= 7 && raw[..7].eq_ignore_ascii_case("mailto:") {
        &raw[7..]
    } else {
        raw
    }
}

fn extract_vtimezone_offsets(lines: &[String]) -> HashMap<String, i32> {
    let mut map = HashMap::new();
    let mut in_vtz = false;
    let mut current_tzid: Option<String> = None;
    let mut standard_offset: Option<i32> = None;
    let mut fallback_offset: Option<i32> = None;
    let mut in_standard = false;

    for line in lines {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VTIMEZONE") {
            in_vtz = true;
            current_tzid = None;
            standard_offset = None;
            fallback_offset = None;
            in_standard = false;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VTIMEZONE") {
            if let Some(tzid) = current_tzid.take() {
                if let Some(off) = standard_offset.or(fallback_offset) {
                    map.insert(tzid, off);
                }
            }
            in_vtz = false;
            continue;
        }
        if !in_vtz {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("BEGIN:STANDARD") {
            in_standard = true;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:STANDARD") {
            in_standard = false;
            continue;
        }
        if let Some((prop, _, val)) = parse_ics_property_line(trimmed) {
            if prop == "TZID" {
                current_tzid = Some(val.trim().to_string());
            } else if prop == "TZOFFSETTO" {
                if let Some(secs) = parse_utc_offset_secs(val.trim()) {
                    if in_standard {
                        standard_offset = Some(secs);
                    } else if fallback_offset.is_none() {
                        fallback_offset = Some(secs);
                    }
                }
            }
        }
    }

    map
}

fn parse_utc_offset_secs(raw: &str) -> Option<i32> {
    let s = raw.trim().trim_start_matches("UTC").trim_start_matches("GMT");
    if s.is_empty() {
        return Some(0);
    }
    let (sign, digits) = if let Some(rest) = s.strip_prefix('-') {
        (-1, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1, rest)
    } else {
        return None;
    };
    let clean: String = digits.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() == 4 {
        let hh: i32 = clean[0..2].parse().ok()?;
        let mm: i32 = clean[2..4].parse().ok()?;
        Some(sign * (hh * 3600 + mm * 60))
    } else if clean.len() == 6 {
        let hh: i32 = clean[0..2].parse().ok()?;
        let mm: i32 = clean[2..4].parse().ok()?;
        let ss: i32 = clean[4..6].parse().ok()?;
        Some(sign * (hh * 3600 + mm * 60 + ss))
    } else {
        None
    }
}

fn resolve_tzid_offset_secs(
    tzid: &str,
    month: u32,
    vtz_map: &HashMap<String, i32>,
) -> i32 {
    if let Some(&secs) = vtz_map.get(tzid) {
        return secs;
    }
    if let Some(secs) = parse_utc_offset_secs(tzid) {
        return secs;
    }

    // Northern-hemisphere approximate DST check (April..=October) for common IANA zones
    let is_dst = (4..=10).contains(&month);
    match tzid.trim() {
        "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT" | "Z" => 0,
        "Europe/London" | "Europe/Dublin" | "Europe/Lisbon" => {
            if is_dst { 3600 } else { 0 }
        }
        "Europe/Berlin"
        | "Europe/Amsterdam"
        | "Europe/Paris"
        | "Europe/Zurich"
        | "Europe/Vienna"
        | "Europe/Madrid"
        | "Europe/Rome"
        | "Europe/Stockholm"
        | "Europe/Warsaw"
        | "Europe/Brussels"
        | "CET" => {
            if is_dst { 2 * 3600 } else { 3600 }
        }
        "Europe/Helsinki" | "Europe/Athens" | "Europe/Bucharest" | "EET" => {
            if is_dst { 3 * 3600 } else { 2 * 3600 }
        }
        "America/New_York" | "America/Toronto" | "US/Eastern" => {
            if is_dst { -4 * 3600 } else { -5 * 3600 }
        }
        "America/Chicago" | "US/Central" => {
            if is_dst { -5 * 3600 } else { -6 * 3600 }
        }
        "America/Denver" | "US/Mountain" => {
            if is_dst { -6 * 3600 } else { -7 * 3600 }
        }
        "America/Phoenix" => -7 * 3600,
        "America/Los_Angeles" | "America/Vancouver" | "US/Pacific" => {
            if is_dst { -7 * 3600 } else { -8 * 3600 }
        }
        "Asia/Tokyo" | "Asia/Seoul" => 9 * 3600,
        "Asia/Shanghai" | "Asia/Singapore" | "Asia/Hong_Kong" | "Asia/Taipei" => 8 * 3600,
        "Asia/Kolkata" | "Asia/Calcutta" => 5 * 3600 + 1800,
        "Australia/Sydney" | "Australia/Melbourne" => {
            // Southern hemisphere DST (Oct..=Mar)
            if !is_dst { 11 * 3600 } else { 10 * 3600 }
        }
        _ => 0,
    }
}

fn parse_ics_datetime(
    raw_val: &str,
    params_map: &HashMap<String, String>,
    vtz_map: &HashMap<String, i32>,
) -> Option<(DateTime<Utc>, bool)> {
    let v = raw_val.trim();
    let is_date_param = params_map
        .get("VALUE")
        .map(|s| s.eq_ignore_ascii_case("DATE"))
        .unwrap_or(false);

    if is_date_param || (v.len() == 8 && v.chars().all(|c| c.is_ascii_digit())) {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_hms_opt(0, 0, 0)?.and_utc(), true));
    }

    if let Some(stripped_z) = v.strip_suffix('Z').or_else(|| v.strip_suffix('z')) {
        let ndt = NaiveDateTime::parse_from_str(stripped_z, "%Y%m%dT%H%M%S")
            .or_else(|_| NaiveDateTime::parse_from_str(stripped_z, "%Y%m%dT%H%M"))
            .ok()?;
        return Some((ndt.and_utc(), false));
    }

    let ndt = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M"))
        .ok()?;

    if let Some(tzid) = params_map.get("TZID") {
        let offset_secs = resolve_tzid_offset_secs(tzid, ndt.month(), vtz_map);
        if let Some(offset) = FixedOffset::east_opt(offset_secs) {
            if let Some(local_dt) = offset.from_local_datetime(&ndt).single() {
                return Some((local_dt.with_timezone(&Utc), false));
            }
        }
    }

    Some((ndt.and_utc(), false))
}

fn parse_ics_duration_secs(raw: &str) -> Option<i64> {
    const MAX_ICS_DURATION_SECS: i64 = 366 * 86_400;
    let s = raw.strip_prefix('P').or_else(|| raw.strip_prefix("+P"))?;
    let mut total: i64 = 0;
    let mut num_buf = String::new();
    let mut in_time = false;
    for ch in s.chars() {
        if ch == 'T' {
            in_time = true;
        } else if ch.is_ascii_digit() {
            num_buf.push(ch);
        } else {
            if num_buf.is_empty() {
                return None;
            }
            let n: i64 = num_buf.parse().unwrap_or(i64::MAX);
            num_buf.clear();
            let add_secs = match (in_time, ch) {
                (false, 'W') => n.saturating_mul(7 * 86_400),
                (false, 'D') => n.saturating_mul(86_400),
                (true, 'H') => n.saturating_mul(3600),
                (true, 'M') => n.saturating_mul(60),
                (true, 'S') => n,
                _ => return None,
            };
            total = total.saturating_add(add_secs).min(MAX_ICS_DURATION_SECS);
        }
    }
    if total > 0 {
        Some(total)
    } else {
        None
    }
}

// ============================================================================
// 3. 15-Minute SQLite Cache, Offline Sync & 1-Click Capture-Meeting on VhService
// ============================================================================

impl VhService {
    pub fn set_maton_api_key(&self, api_key: &str) -> VhResult<()> {
        self.secret_store()
            .set_secret(MATON_API_KEY_SECRET, api_key)
    }

    pub fn clear_maton_api_key(&self) -> VhResult<()> {
        self.secret_store().delete_secret(MATON_API_KEY_SECRET)
    }

    pub fn has_maton_api_key(&self) -> VhResult<bool> {
        Ok(self
            .secret_store()
            .get_secret(MATON_API_KEY_SECRET)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false))
    }

    pub fn set_google_calendar_token(&self, token: &str) -> VhResult<()> {
        self.secret_store()
            .set_secret(GOOGLE_CALENDAR_TOKEN_SECRET, token)
    }

    pub fn clear_google_calendar_token(&self) -> VhResult<()> {
        self.secret_store()
            .delete_secret(GOOGLE_CALENDAR_TOKEN_SECRET)
    }

    pub fn has_google_calendar_token(&self) -> VhResult<bool> {
        Ok(self
            .secret_store()
            .get_secret(GOOGLE_CALENDAR_TOKEN_SECRET)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false))
    }

    pub fn set_outlook_calendar_token(&self, token: &str) -> VhResult<()> {
        self.secret_store()
            .set_secret(OUTLOOK_CALENDAR_TOKEN_SECRET, token)
    }

    pub fn clear_outlook_calendar_token(&self) -> VhResult<()> {
        self.secret_store()
            .delete_secret(OUTLOOK_CALENDAR_TOKEN_SECRET)
    }

    pub fn has_outlook_calendar_token(&self) -> VhResult<bool> {
        Ok(self
            .secret_store()
            .get_secret(OUTLOOK_CALENDAR_TOKEN_SECRET)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false))
    }

    pub fn list_calendar_sources(&self, workspace_id: &str) -> VhResult<Vec<CalendarSourceConfig>> {
        let conn = self.lock_conn()?;
        load_calendar_sources_in_conn(&conn, workspace_id)
    }

    pub fn upsert_calendar_source(
        &self,
        input: UpsertCalendarSourceInput,
        now: DateTime<Utc>,
    ) -> VhResult<CalendarSourceConfig> {
        let conn = self.lock_conn()?;
        let ws_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![input.workspace_id],
            |r| r.get(0),
        )?;
        if ws_exists == 0 {
            return Err(VhError::NotFound(format!(
                "Workspace '{}' not found",
                input.workspace_id
            )));
        }

        let endpoint_or_path = match input.provider {
            CalendarProviderKind::MatonGoogle => input
                .endpoint_or_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_MATON_GOOGLE_CALENDAR_ENDPOINT)
                .to_string(),
            CalendarProviderKind::GoogleCalendar => input
                .endpoint_or_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_GOOGLE_CALENDAR_ENDPOINT)
                .to_string(),
            CalendarProviderKind::OutlookCalendar => input
                .endpoint_or_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_OUTLOOK_CALENDAR_ENDPOINT)
                .to_string(),
            CalendarProviderKind::IcsFile => input
                .endpoint_or_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VhError::Validation(format!(
                        "{} requires a non-empty file path or feed URL",
                        input.provider.default_label()
                    ))
                })?
                .to_string(),
            CalendarProviderKind::IcsUrl => {
                let raw = input
                    .endpoint_or_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        VhError::Validation(format!(
                            "{} requires a non-empty file path or feed URL",
                            input.provider.default_label()
                        ))
                    })?;
                normalize_ics_url(raw)
            }
        };

        let label = input
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| input.provider.default_label())
            .to_string();
        let enabled = input.enabled.unwrap_or(true);
        let created_at = now.to_rfc3339();

        // Reuse existing singleton source row for OAuth/API providers or identical endpoint/path
        let existing: Option<(String, String, String)> = if matches!(
            input.provider,
            CalendarProviderKind::MatonGoogle
                | CalendarProviderKind::GoogleCalendar
                | CalendarProviderKind::OutlookCalendar
        ) {
            conn.query_row(
                "SELECT id, endpoint_or_path, created_at FROM calendar_sources
                 WHERE workspace_id = ?1 AND provider = ?2
                 LIMIT 1",
                params![input.workspace_id, input.provider.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT id, endpoint_or_path, created_at FROM calendar_sources
                 WHERE workspace_id = ?1 AND provider = ?2 AND endpoint_or_path = ?3
                 LIMIT 1",
                params![input.workspace_id, input.provider.as_str(), endpoint_or_path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        };

        if let Some((existing_id, old_endpoint, orig_created_at)) = existing {
            let clear_sync = old_endpoint != endpoint_or_path;
            if clear_sync {
                conn.execute(
                    "UPDATE calendar_sources
                     SET label = ?1, endpoint_or_path = ?2, enabled = ?3, last_synced_at = NULL
                     WHERE id = ?4",
                    params![label, endpoint_or_path, i32::from(enabled), existing_id],
                )?;
                conn.execute(
                    "DELETE FROM calendar_cache WHERE source_id = ?1",
                    params![existing_id],
                )?;
            } else {
                conn.execute(
                    "UPDATE calendar_sources
                     SET label = ?1, endpoint_or_path = ?2, enabled = ?3
                     WHERE id = ?4",
                    params![label, endpoint_or_path, i32::from(enabled), existing_id],
                )?;
            }

            let last_synced_at: Option<String> = conn
                .query_row(
                    "SELECT last_synced_at FROM calendar_sources WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();

            return Ok(CalendarSourceConfig {
                id: existing_id,
                workspace_id: input.workspace_id,
                provider: input.provider,
                label,
                endpoint_or_path,
                enabled,
                last_synced_at,
                created_at: orig_created_at,
            });
        }

        let id = format!("calsrc-{}", Uuid::new_v4());
        conn.execute(
            "INSERT INTO calendar_sources
                (id, workspace_id, provider, label, endpoint_or_path, enabled, last_synced_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7)",
            params![
                id,
                input.workspace_id,
                input.provider.as_str(),
                label,
                endpoint_or_path,
                i32::from(enabled),
                created_at,
            ],
        )?;

        Ok(CalendarSourceConfig {
            id,
            workspace_id: input.workspace_id,
            provider: input.provider,
            label,
            endpoint_or_path,
            enabled,
            last_synced_at: None,
            created_at,
        })
    }

    pub fn remove_calendar_source(&self, source_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let removed = conn.execute(
            "DELETE FROM calendar_sources WHERE id = ?1",
            params![source_id],
        )?;
        if removed == 0 {
            return Err(VhError::NotFound(format!(
                "Calendar source '{source_id}' not found"
            )));
        }
        Ok(())
    }

    /// Synchronous SQLite-only reader used on cold startup so UI bootstrap never
    /// waits on external network requests.
    pub fn get_cached_upcoming_calendar(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<UpcomingCalendarSnapshot> {
        let has_key = self.has_maton_api_key()?;
        let has_google = self.has_google_calendar_token()?;
        let has_outlook = self.has_outlook_calendar_token()?;
        let conn = self.lock_conn()?;
        let sources = load_calendar_sources_in_conn(&conn, workspace_id)?;
        let enabled_count = sources.iter().filter(|s| s.enabled).count();
        let events = load_cached_events_in_conn(&conn, workspace_id, now)?;
        let last_synced_at = latest_synced_at(&sources);

        let sync_state = if enabled_count == 0 && events.is_empty() {
            CalendarSyncState::Unconfigured
        } else {
            CalendarSyncState::Cached
        };

        Ok(UpcomingCalendarSnapshot {
            workspace_id: workspace_id.to_string(),
            events,
            sources,
            has_maton_api_key: has_key,
            has_google_calendar_token: has_google,
            has_outlook_calendar_token: has_outlook,
            sync_state,
            status_notice: None,
            last_synced_at,
        })
    }

    /// Lists upcoming scheduled events for today & tomorrow across all enabled
    /// Workspace calendar sources.
    ///
    /// - Returns SQLite-cached rows with ZERO network I/O when `fetched_at` is
    ///   `< 15 minutes` (`900 seconds`) old and `!force_refresh`.
    /// - Falls back quietly to cached SQLite rows (with a non-intrusive status notice)
    ///   when offline, unreachable, or API token is unset.
    pub async fn list_upcoming_calendar(
        &self,
        workspace_id: &str,
        force_refresh: bool,
        now: DateTime<Utc>,
    ) -> VhResult<UpcomingCalendarSnapshot> {
        self.list_calendar_view_internal(workspace_id, None, force_refresh, now)
            .await
    }

    /// Lists scheduled events across `horizon_days` (clamped to `1..=31`, e.g. 7-day Calendar View),
    /// sharing the 31-day SQLite cache and 15-minute TTL.
    pub async fn list_calendar_view(
        &self,
        workspace_id: &str,
        horizon_days: u32,
        force_refresh: bool,
        now: DateTime<Utc>,
    ) -> VhResult<UpcomingCalendarSnapshot> {
        let clamped_days = horizon_days.clamp(1, 31);
        self.list_calendar_view_internal(workspace_id, Some(clamped_days), force_refresh, now)
            .await
    }

    async fn list_calendar_view_internal(
        &self,
        workspace_id: &str,
        horizon_days_opt: Option<u32>,
        force_refresh: bool,
        now: DateTime<Utc>,
    ) -> VhResult<UpcomingCalendarSnapshot> {
        let has_key = self.has_maton_api_key()?;
        let has_google = self.has_google_calendar_token()?;
        let has_outlook = self.has_outlook_calendar_token()?;
        let sources = self.list_calendar_sources(workspace_id)?;
        let enabled_sources: Vec<CalendarSourceConfig> =
            sources.iter().filter(|s| s.enabled).cloned().collect();

        let view_until = match horizon_days_opt {
            Some(days) => end_of_horizon_utc(now, days),
            None => end_of_tomorrow_utc(now),
        };
        let sync_until = now + Duration::days(31);

        if enabled_sources.is_empty() {
            let conn = self.lock_conn()?;
            let events = load_cached_events_in_window_in_conn(&conn, workspace_id, now, view_until)?;
            return Ok(UpcomingCalendarSnapshot {
                workspace_id: workspace_id.to_string(),
                events,
                sources,
                has_maton_api_key: has_key,
                has_google_calendar_token: has_google,
                has_outlook_calendar_token: has_outlook,
                sync_state: CalendarSyncState::Unconfigured,
                status_notice: None,
                last_synced_at: None,
            });
        }

        let mut used_cache = false;
        let mut did_fresh_sync = false;
        let mut offline_or_missing_reason: Option<String> = None;

        for src in &enabled_sources {
            if !force_refresh && self.is_source_cache_fresh(&src.id, src.last_synced_at.as_deref(), now)? {
                used_cache = true;
                continue;
            }

            if src.provider == CalendarProviderKind::MatonGoogle && !has_key {
                offline_or_missing_reason =
                    Some("Maton API key not set · showing cached schedule".to_string());
                continue;
            }
            if src.provider == CalendarProviderKind::GoogleCalendar && !has_google {
                offline_or_missing_reason =
                    Some("Google Calendar token not set · showing cached schedule".to_string());
                continue;
            }
            if src.provider == CalendarProviderKind::OutlookCalendar && !has_outlook {
                offline_or_missing_reason =
                    Some("Outlook Calendar token not set · showing cached schedule".to_string());
                continue;
            }

            let fetch_res = match src.provider {
                CalendarProviderKind::MatonGoogle => {
                    let adapter = MatonGoogleCalendarSource::with_endpoint(
                        src.endpoint_or_path.clone(),
                        self.secret_store().clone(),
                    );
                    adapter.fetch_window(now, sync_until, 200).await
                }
                CalendarProviderKind::GoogleCalendar => {
                    let adapter = DirectGoogleCalendarSource::with_endpoint(
                        src.endpoint_or_path.clone(),
                        self.secret_store().clone(),
                    );
                    adapter.fetch_window(now, sync_until, 200).await
                }
                CalendarProviderKind::OutlookCalendar => {
                    let adapter = OutlookGraphCalendarSource::with_endpoint(
                        src.endpoint_or_path.clone(),
                        self.secret_store().clone(),
                    );
                    adapter.fetch_window(now, sync_until, 200).await
                }
                CalendarProviderKind::IcsFile => {
                    let adapter = IcsCalendarSource::from_file(&src.endpoint_or_path);
                    adapter.fetch_window(now, sync_until, 200).await
                }
                CalendarProviderKind::IcsUrl => {
                    let adapter = IcsCalendarSource::from_url(src.endpoint_or_path.clone());
                    adapter.fetch_window(now, sync_until, 200).await
                }
            };

            match fetch_res {
                Ok(fetched) => {
                    self.replace_source_cache(&src.id, workspace_id, &fetched, now)?;
                    did_fresh_sync = true;
                }
                Err(_) => {
                    offline_or_missing_reason =
                        Some("Offline · showing cached schedule".to_string());
                }
            }
        }

        let conn = self.lock_conn()?;
        let refreshed_sources = load_calendar_sources_in_conn(&conn, workspace_id)?;
        let events = load_cached_events_in_window_in_conn(&conn, workspace_id, now, view_until)?;
        let last_synced_at = latest_synced_at(&refreshed_sources);

        let (sync_state, status_notice) = if let Some(reason) = offline_or_missing_reason {
            let notice = if events.is_empty() && reason.starts_with("Offline") {
                "Calendar unreachable · working offline".to_string()
            } else if events.is_empty() && reason.starts_with("Maton API key") {
                "Add Maton API key in Calendar to sync".to_string()
            } else {
                reason
            };
            (CalendarSyncState::OfflineCached, Some(notice))
        } else if did_fresh_sync {
            (CalendarSyncState::Synced, None)
        } else if used_cache {
            (CalendarSyncState::Cached, None)
        } else {
            (CalendarSyncState::Unconfigured, None)
        };

        Ok(UpcomingCalendarSnapshot {
            workspace_id: workspace_id.to_string(),
            events,
            sources: refreshed_sources,
            has_maton_api_key: has_key,
            has_google_calendar_token: has_google,
            has_outlook_calendar_token: has_outlook,
            sync_state,
            status_notice,
            last_synced_at,
        })
    }

    pub fn import_ics_content(
        &self,
        workspace_id: &str,
        label: Option<String>,
        raw_ics: &str,
        now: DateTime<Utc>,
    ) -> VhResult<CalendarSourceConfig> {
        {
            let conn = self.lock_conn()?;
            let ws_exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
                params![workspace_id],
                |r| r.get(0),
            )?;
            if ws_exists == 0 {
                return Err(VhError::NotFound(format!(
                    "Workspace '{workspace_id}' not found"
                )));
            }
        }

        let trimmed = raw_ics.trim();
        if !trimmed.to_ascii_uppercase().contains("BEGIN:VCALENDAR") {
            return Err(VhError::Validation(
                "Invalid ICS content: missing BEGIN:VCALENDAR".into(),
            ));
        }

        // Validate parse over 365 days, and cache 31 days immediately
        let _validated = parse_ics_events_in_window(trimmed, now, now + Duration::days(365), 100)?;
        let cache_events = parse_ics_events_in_window(trimmed, now, now + Duration::days(31), 200)?;

        let calendars_dir = self.config_dir().join("calendars");
        std::fs::create_dir_all(&calendars_dir)?;

        let raw_slug = label
            .as_deref()
            .unwrap_or("imported-ics")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>();
        let clean_slug = raw_slug.trim_matches('-');
        let slug = if clean_slug.is_empty() {
            "imported-ics"
        } else {
            clean_slug
        };
        let short_uid = &Uuid::new_v4().to_string()[..8];
        let file_path = calendars_dir.join(format!("{slug}-{short_uid}.ics"));
        std::fs::write(&file_path, trimmed)?;

        let mut source = self.upsert_calendar_source(
            UpsertCalendarSourceInput {
                workspace_id: workspace_id.to_string(),
                provider: CalendarProviderKind::IcsFile,
                label: label.or_else(|| Some("Imported .ics schedule".to_string())),
                endpoint_or_path: Some(file_path.to_string_lossy().into_owned()),
                enabled: Some(true),
            },
            now,
        )?;
        self.replace_source_cache(&source.id, workspace_id, &cache_events, now)?;
        source.last_synced_at = Some(now.to_rfc3339());
        Ok(source)
    }

    fn is_source_cache_fresh(
        &self,
        source_id: &str,
        source_last_synced_at: Option<&str>,
        now: DateTime<Utc>,
    ) -> VhResult<bool> {
        let conn = self.lock_conn()?;
        let latest_fetched: Option<String> = conn
            .query_row(
                "SELECT MAX(fetched_at) FROM calendar_cache WHERE source_id = ?1",
                params![source_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();

        let candidate_ts = latest_fetched.as_deref().or(source_last_synced_at);
        let Some(ts_str) = candidate_ts else {
            return Ok(false);
        };
        let Ok(parsed) = DateTime::parse_from_rfc3339(ts_str) else {
            return Ok(false);
        };
        let age_secs = (now - parsed.with_timezone(&Utc)).num_seconds();
        Ok((0..CALENDAR_CACHE_TTL_SECONDS).contains(&age_secs))
    }

    fn replace_source_cache(
        &self,
        source_id: &str,
        workspace_id: &str,
        events: &[ExternalCalendarEvent],
        now: DateTime<Utc>,
    ) -> VhResult<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let fetched_at = now.to_rfc3339();

        tx.execute(
            "DELETE FROM calendar_cache WHERE source_id = ?1",
            params![source_id],
        )?;

        for ev in events {
            let id = format!("calevt-{}", Uuid::new_v4());
            let attendees_json = serde_json::to_string(&ev.attendees)?;
            tx.execute(
                "INSERT INTO calendar_cache
                    (id, source_id, workspace_id, external_id, title, starts_at, ends_at, attendees_json, location_or_url, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    source_id,
                    workspace_id,
                    ev.external_id,
                    ev.title,
                    ev.starts_at,
                    ev.ends_at,
                    attendees_json,
                    ev.location_or_url,
                    fetched_at,
                ],
            )?;
        }

        tx.execute(
            "UPDATE calendar_sources SET last_synced_at = ?1 WHERE id = ?2",
            params![fetched_at, source_id],
        )?;

        tx.commit()?;
        Ok(())
    }

    /// 1-click creation of a pre-titled `Capture-Meeting` in the `Meetings` Area
    /// from either a cached calendar event ID / external ID or an event title.
    pub fn prepare_capture_from_event(
        &self,
        workspace_id: &str,
        event_id_or_title: &str,
        sub_area: Option<String>,
        now: DateTime<Utc>,
    ) -> VhResult<CaptureDetail> {
        let lookup = event_id_or_title.trim();
        if lookup.is_empty() {
            return Err(VhError::Validation(
                "Event identifier or title cannot be empty".into(),
            ));
        }

        let cached_match: Option<(String, Option<String>)> = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT cc.title, cs.label
                 FROM calendar_cache cc
                 LEFT JOIN calendar_sources cs ON cs.id = cc.source_id
                 WHERE cc.workspace_id = ?1 AND (cc.id = ?2 OR cc.external_id = ?2)
                 LIMIT 1",
                params![workspace_id, lookup],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        };

        let (resolved_title, source_label) = match cached_match {
            Some((title, Some(src_lbl))) => (title, format!("Scheduled · {src_lbl}")),
            Some((title, None)) => (title, "Scheduled meeting".to_string()),
            None => (lookup.to_string(), "Scheduled meeting".to_string()),
        };

        let normalized_sub = sub_area
            .and_then(|s| {
                let t = s.trim().to_string();
                if t.is_empty() {
                    None
                } else {
                    Some(t)
                }
            })
            .or_else(|| Some("Work".to_string()));
        Area::Meetings.validate_sub_area(normalized_sub.as_deref())?;

        self.create_capture(
            NewCaptureInput {
                workspace_id: workspace_id.to_string(),
                title: resolved_title,
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: normalized_sub,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label,
                asr_model: "cohere-transcribe-2.0 · Q8_0 (CPU)".into(),
                duration_ms: 0,
                waveform_peaks_20hz: Vec::new(),
                tags: Vec::new(),
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(0),
                }],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 0,
                    speaker_slot_id: Some("spk-you".into()),
                    text: String::new(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
    }
}

// ============================================================================
// Internal Helpers
// ============================================================================

fn end_of_tomorrow_utc(from: DateTime<Utc>) -> DateTime<Utc> {
    end_of_horizon_utc(from, 2)
}

fn end_of_horizon_utc(from: DateTime<Utc>, horizon_days: u32) -> DateTime<Utc> {
    let days = u64::from(horizon_days.max(1));
    let target_day = from
        .date_naive()
        .checked_add_days(Days::new(days))
        .unwrap_or_else(|| from.date_naive());
    target_day
        .and_hms_opt(0, 0, 0)
        .map(|ndt| ndt.and_utc())
        .unwrap_or_else(|| from + Duration::days(days as i64))
}

fn build_http_client(url: &str) -> VhResult<reqwest::Client> {
    let lower = url.to_ascii_lowercase();
    let is_loopback = lower.contains("://127.0.0.1")
        || lower.contains("://localhost")
        || lower.contains("://[::1]");

    let mut builder = reqwest::Client::builder()
        .connect_timeout(StdDuration::from_secs(4))
        .timeout(StdDuration::from_secs(8))
        .user_agent("voice-harness/0.1");

    if is_loopback {
        builder = builder.no_proxy();
    }

    builder
        .build()
        .map_err(|e| VhError::Provider(format!("Failed to initialize HTTP client: {e}")))
}

fn load_calendar_sources_in_conn(
    conn: &Connection,
    workspace_id: &str,
) -> VhResult<Vec<CalendarSourceConfig>> {
    let mut stmt = conn.prepare(
        "SELECT id, workspace_id, provider, label, endpoint_or_path, enabled, last_synced_at, created_at
         FROM calendar_sources
         WHERE workspace_id = ?1
         ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![workspace_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)? != 0,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, String>(7)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let r = row?;
        out.push(CalendarSourceConfig {
            id: r.0,
            workspace_id: r.1,
            provider: CalendarProviderKind::from_str(&r.2)?,
            label: r.3,
            endpoint_or_path: r.4,
            enabled: r.5,
            last_synced_at: r.6,
            created_at: r.7,
        });
    }
    Ok(out)
}

fn load_cached_events_in_conn(
    conn: &Connection,
    workspace_id: &str,
    now: DateTime<Utc>,
) -> VhResult<Vec<UpcomingCalendarEvent>> {
    load_cached_events_in_window_in_conn(conn, workspace_id, now, end_of_tomorrow_utc(now))
}

fn load_cached_events_in_window_in_conn(
    conn: &Connection,
    workspace_id: &str,
    now: DateTime<Utc>,
    horizon_end: DateTime<Utc>,
) -> VhResult<Vec<UpcomingCalendarEvent>> {
    let mut stmt = conn.prepare(
        "SELECT cc.id,
                cc.source_id,
                COALESCE(cs.provider, 'local_cache'),
                COALESCE(cs.label, 'Local schedule'),
                cc.external_id,
                cc.title,
                cc.starts_at,
                cc.ends_at,
                cc.attendees_json,
                cc.location_or_url
         FROM calendar_cache cc
         LEFT JOIN calendar_sources cs ON cs.id = cc.source_id
         WHERE cc.workspace_id = ?1
           AND (cc.source_id IS NULL OR COALESCE(cs.enabled, 0) = 1)
         ORDER BY cc.starts_at ASC, cc.title ASC",
    )?;

    let raw_rows = stmt.query_map(params![workspace_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, Option<String>>(8)?,
            r.get::<_, Option<String>>(9)?,
        ))
    })?;

    let mut events = Vec::new();
    for row_res in raw_rows {
        let r = row_res?;
        let Ok(start_dt_fixed) = DateTime::parse_from_rfc3339(&r.6) else {
            continue;
        };
        let start_dt = start_dt_fixed.with_timezone(&Utc);
        let end_dt = DateTime::parse_from_rfc3339(&r.7)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| start_dt + Duration::minutes(30));

        if end_dt <= now || start_dt >= horizon_end {
            continue;
        }

        let (day_group, time_label) = format_event_day_and_time(start_dt, end_dt, now);
        let attendees: Vec<String> = r
            .8
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();

        events.push(UpcomingCalendarEvent {
            id: r.0,
            source_id: r.1,
            source_provider: r.2,
            source_label: r.3,
            external_id: r.4,
            title: r.5,
            starts_at: r.6,
            ends_at: r.7,
            day_group,
            time_label,
            attendees,
            location_or_url: r.9,
            suggested_area: Area::Meetings,
            suggested_sub_area: Some("Work".into()),
        });
    }

    Ok(events)
}

fn format_event_day_and_time(
    start_dt: DateTime<Utc>,
    end_dt: DateTime<Utc>,
    now: DateTime<Utc>,
) -> (String, String) {
    let today = now.date_naive();
    let tomorrow = today.succ_opt().unwrap_or(today);
    let start_date = start_dt.date_naive();
    let day_group = if start_date <= today {
        "Today".to_string()
    } else if start_date == tomorrow {
        "Tomorrow".to_string()
    } else {
        start_dt.format("%a, %b %-d").to_string()
    };

    let span_secs = (end_dt - start_dt).num_seconds();
    let is_all_day = start_dt.hour() == 0
        && start_dt.minute() == 0
        && start_dt.second() == 0
        && span_secs >= 86_400
        && span_secs % 86_400 == 0;

    let time_label = if is_all_day {
        if day_group == "Today" {
            "All day".to_string()
        } else {
            format!("{day_group} · All day")
        }
    } else {
        let start_hhmm = format!("{:02}:{:02}", start_dt.hour(), start_dt.minute());
        let end_hhmm = format!("{:02}:{:02}", end_dt.hour(), end_dt.minute());
        if day_group == "Today" {
            format!("{start_hhmm}–{end_hhmm}")
        } else if day_group == "Tomorrow" {
            format!("Tomorrow, {start_hhmm}")
        } else {
            format!("{day_group}, {start_hhmm}–{end_hhmm}")
        }
    };

    (day_group, time_label)
}

fn latest_synced_at(sources: &[CalendarSourceConfig]) -> Option<String> {
    sources
        .iter()
        .filter_map(|s| s.last_synced_at.clone())
        .max()
}
