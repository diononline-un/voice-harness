use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::error::{VhError, VhResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureKind {
    #[serde(rename = "Capture-Single")]
    CaptureSingle,
    #[serde(rename = "Capture-Meeting")]
    CaptureMeeting,
}

impl CaptureKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CaptureSingle => "Capture-Single",
            Self::CaptureMeeting => "Capture-Meeting",
        }
    }
}

impl fmt::Display for CaptureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CaptureKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "Capture-Single" => Ok(Self::CaptureSingle),
            "Capture-Meeting" => Ok(Self::CaptureMeeting),
            other => Err(VhError::Validation(format!(
                "Invalid Capture Kind '{other}'; expected 'Capture-Single' or 'Capture-Meeting'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    Unsorted,
    Meetings,
    Recordings,
    Conversations,
    Journal,
}

impl Area {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unsorted => "Unsorted",
            Self::Meetings => "Meetings",
            Self::Recordings => "Recordings",
            Self::Conversations => "Conversations",
            Self::Journal => "Journal",
        }
    }

    pub fn default_capture_kind(&self) -> CaptureKind {
        match self {
            Self::Meetings | Self::Conversations => CaptureKind::CaptureMeeting,
            Self::Recordings | Self::Journal | Self::Unsorted => CaptureKind::CaptureSingle,
        }
    }

    pub fn validate_sub_area(&self, sub_area: Option<&str>) -> VhResult<()> {
        if let Some(sub) = sub_area {
            let trimmed = sub.trim();
            if trimmed.is_empty() {
                return Err(VhError::Validation("Sub-area cannot be empty".into()));
            }
            if *self == Self::Unsorted {
                return Err(VhError::Validation(
                    "Unsorted captures cannot be assigned a sub-area".into(),
                ));
            }
            if *self == Self::Meetings
                && !matches!(trimmed, "Work" | "Professional" | "Private")
            {
                return Err(VhError::Validation(format!(
                    "Invalid Meetings sub-area '{trimmed}'; expected 'Work', 'Professional', or 'Private'"
                )));
            }
        }
        Ok(())
    }
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Area {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "Unsorted" => Ok(Self::Unsorted),
            "Meetings" => Ok(Self::Meetings),
            "Recordings" => Ok(Self::Recordings),
            "Conversations" => Ok(Self::Conversations),
            "Journal" => Ok(Self::Journal),
            other => Err(VhError::Validation(format!("Invalid Area '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaType {
    #[serde(rename = "audio")]
    Audio,
    #[serde(rename = "video")]
    Video,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
        }
    }
}

impl FromStr for MediaType {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "audio" => Ok(Self::Audio),
            "video" => Ok(Self::Video),
            other => Err(VhError::Validation(format!("Invalid media_type '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaStorageKind {
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "linked")]
    Linked,
    #[serde(rename = "removed")]
    Removed,
}

impl MediaStorageKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::Linked => "linked",
            Self::Removed => "removed",
        }
    }
}

impl FromStr for MediaStorageKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "managed" => Ok(Self::Managed),
            "linked" => Ok(Self::Linked),
            "removed" => Ok(Self::Removed),
            other => Err(VhError::Validation(format!(
                "Invalid media_storage_kind '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKey {
    #[serde(rename = "carbon")]
    Carbon,
    #[serde(rename = "smoke-glass")]
    SmokeGlass,
    #[serde(rename = "white-glass")]
    WhiteGlass,
    #[serde(rename = "midnight")]
    Midnight,
    #[serde(rename = "paper")]
    Paper,
}

impl ThemeKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Carbon => "carbon",
            Self::SmokeGlass => "smoke-glass",
            Self::WhiteGlass => "white-glass",
            Self::Midnight => "midnight",
            Self::Paper => "paper",
        }
    }
}

impl FromStr for ThemeKey {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "carbon" => Ok(Self::Carbon),
            "smoke-glass" => Ok(Self::SmokeGlass),
            "white-glass" => Ok(Self::WhiteGlass),
            "midnight" => Ok(Self::Midnight),
            "paper" => Ok(Self::Paper),
            other => Err(VhError::Validation(format!("Invalid theme '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentKey {
    #[serde(rename = "copper")]
    Copper,
    #[serde(rename = "teal")]
    Teal,
    #[serde(rename = "cobalt")]
    Cobalt,
}

impl AccentKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Copper => "copper",
            Self::Teal => "teal",
            Self::Cobalt => "cobalt",
        }
    }
}

impl FromStr for AccentKey {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "copper" => Ok(Self::Copper),
            "teal" => Ok(Self::Teal),
            "cobalt" => Ok(Self::Cobalt),
            other => Err(VhError::Validation(format!("Invalid accent '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DateGroup {
    Today,
    Yesterday,
    #[serde(rename = "This Week")]
    ThisWeek,
    Older,
}

impl DateGroup {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Yesterday => "Yesterday",
            Self::ThisWeek => "This Week",
            Self::Older => "Older",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSummary {
    pub id: String,
    pub name: String,
    pub capture_count: usize,
    pub unsorted_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedDestination {
    pub area: Area,
    pub sub_area: Option<String>,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub capture_kind: CaptureKind,
    pub area: Area,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub pinned: bool,
    pub media_type: MediaType,
    pub media_storage_kind: MediaStorageKind,
    pub duration_ms: i64,
    pub tags: Vec<String>,
    #[serde(default)]
    pub speaker_names: Vec<String>,
    pub recorded_at: String,
    pub date_group: DateGroup,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerSummary {
    pub id: String,
    pub slot_id: String,
    pub name: String,
    pub is_self: bool,
    pub color_var: String,
    pub talk_ms: i64,
    pub share_pct: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSegment {
    pub speaker_id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub start_pct: f64,
    pub width_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordAnchor {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptHealRecord {
    pub heal_id: String,
    pub vocab_id: Option<String>,
    pub wrong_variant: String,
    pub canonical_term: String,
    pub previous_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_words_json: Option<String>,
    pub healed_at: String,
    pub occurrences: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptBlock {
    pub id: String,
    pub capture_id: String,
    pub seq: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker_id: Option<String>,
    pub text: String,
    pub editor_note: Option<String>,
    #[serde(default)]
    pub words: Vec<WordAnchor>,
    #[serde(default)]
    pub healed_history: Vec<TranscriptHealRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishProfileSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub model_fit_tier: String,
    #[serde(default)]
    pub model_fit_badge: String,
    #[serde(default)]
    pub system_prompt: String,
    pub default_provider: String,
    pub default_model: String,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishOutputSummary {
    pub id: String,
    pub capture_id: String,
    pub profile_id: Option<String>,
    pub profile_name: String,
    pub version_num: i64,
    pub provider: String,
    pub model: String,
    pub tokens_used: i64,
    pub summary: String,
    pub content_md: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItem {
    pub id: String,
    pub workspace_id: String,
    pub capture_id: String,
    pub capture_title: String,
    pub source_ms: i64,
    pub text: String,
    pub owner: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedSkillSummary {
    pub skill_id: String,
    pub skill_name: String,
    pub stage: String,
    pub feedback: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDetail {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub capture_kind: CaptureKind,
    pub area: Area,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub pinned: bool,
    pub media_type: MediaType,
    pub media_storage_kind: MediaStorageKind,
    pub media_path: Option<String>,
    #[serde(default)]
    pub media_size_bytes: Option<u64>,
    pub source_label: String,
    pub asr_model: String,
    pub duration_ms: i64,
    pub waveform_peaks_20hz: Vec<u8>,
    pub waveform_channels: i64,
    pub suggested_destination: Option<SuggestedDestination>,
    pub tags: Vec<String>,
    pub recorded_at: String,
    pub date_group: DateGroup,
    pub speakers: Vec<SpeakerSummary>,
    pub timeline_segments: Vec<TimelineSegment>,
    pub blocks: Vec<TranscriptBlock>,
    pub polish_outputs: Vec<PolishOutputSummary>,
    pub tasks: Vec<TaskItem>,
    #[serde(default)]
    pub meeting_notes_md: String,
    #[serde(default)]
    pub pre_meeting_notes_snapshot: Option<String>,
    #[serde(default)]
    pub applied_skills: Vec<AppliedSkillSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderGroup {
    pub name: String,
    pub captures: Vec<CaptureSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDateGroup {
    pub group: DateGroup,
    pub captures: Vec<CaptureSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureSortField {
    RecordedAt,
    Title,
    DurationMs,
    Area,
    CaptureKind,
    Pinned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSortRule {
    pub field: CaptureSortField,
    pub direction: SortDirection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupedArchiveView {
    pub pinned: Vec<CaptureSummary>,
    pub folders: Vec<FolderGroup>,
    pub history_groups: Vec<HistoryDateGroup>,
    #[serde(default)]
    pub sorted_captures: Vec<CaptureSummary>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureFilter {
    pub workspace_id: String,
    /// `"All"`, `"Unsorted"`, or one of the four Areas (`"Meetings"`, `"Recordings"`, `"Conversations"`, `"Journal"`).
    pub bucket: Option<String>,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub tag: Option<String>,
    pub pinned_only: bool,
    pub search_query: Option<String>,
    #[serde(default)]
    pub sort_rules: Vec<CaptureSortRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSpeakerInput {
    pub slot_id: String,
    pub name: String,
    pub is_self: bool,
    pub color_var: String,
    pub talk_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBlockInput {
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker_slot_id: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCaptureInput {
    pub workspace_id: String,
    pub title: String,
    pub capture_kind: CaptureKind,
    pub area: Option<Area>,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub pinned: bool,
    pub media_type: MediaType,
    pub media_storage_kind: MediaStorageKind,
    pub media_path: Option<String>,
    pub source_label: String,
    pub asr_model: String,
    pub duration_ms: i64,
    pub waveform_peaks_20hz: Vec<u8>,
    pub tags: Vec<String>,
    pub speakers: Vec<NewSpeakerInput>,
    pub blocks: Vec<NewBlockInput>,
    pub suggested_destination: Option<SuggestedDestination>,
    pub recorded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceState {
    pub theme: ThemeKey,
    pub accent: AccentKey,
    pub tile_opacity: f64,
    pub glass_blur: i64,
    pub custom_css: String,
    pub theme_css_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAppearanceInput {
    pub theme: Option<ThemeKey>,
    pub accent: Option<AccentKey>,
    pub tile_opacity: Option<f64>,
    pub glass_blur: Option<i64>,
    pub custom_css: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HorizonEvent {
    pub id: String,
    pub title: String,
    pub time_label: String,
    pub source_hint: String,
    pub is_live: bool,
    pub default_area: Area,
    pub default_sub_area: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub active_model: String,
    pub cpu_rtf_label: String,
    pub session_polish_tokens: i64,
    pub vocab_term_count: usize,
    pub context_source_count: usize,
    pub pending_memory_cards: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchBootstrap {
    pub workspaces: Vec<WorkspaceSummary>,
    pub active_workspace_id: String,
    pub appearance: AppearanceState,
    pub archive: GroupedArchiveView,
    pub workspace_tags: Vec<String>,
    pub active_capture: Option<CaptureDetail>,
    pub polish_profiles: Vec<PolishProfileSummary>,
    pub workspace_open_tasks: Vec<TaskItem>,
    pub horizon_events: Vec<HorizonEvent>,
    pub telemetry: TelemetrySnapshot,
}
