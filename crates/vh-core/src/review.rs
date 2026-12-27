//! Personal Review Mode (Mon/Fri Self-Coaching & Private Tone Mirror),
//! Morning Braindump & Evening "Speak it down" Rituals, and Calendar Deadline Push.
//!
//! All self-coaching signals (filler words, hedging phrases, prep contradiction hints,
//! and meeting tone classification) are computed deterministically and locally from
//! SQLite archive data with zero external LLM calls.

use chrono::{DateTime, Duration, NaiveDate, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::calendar::{GOOGLE_CALENDAR_TOKEN_SECRET, OUTLOOK_CALENDAR_TOKEN_SECRET};
use crate::error::{VhError, VhResult};
use crate::hub::{resolve_due_hint_to_iso, CommitmentItem, UpsertCommitmentInput};
use crate::service::VhService;
use crate::transcription::catalog::build_loopback_aware_http_client;

/// Storage key inside `app_settings.extra_json` for persisted ritual & review preferences.
pub const EXTRA_JSON_RITUAL_KEY: &str = "ritual_review_config_v1";

const DEFAULT_GOOGLE_CALENDAR_API_BASE: &str = "https://www.googleapis.com";
const DEFAULT_OUTLOOK_GRAPH_API_BASE: &str = "https://graph.microsoft.com";

// ============================================================================
// Domain Models
// ============================================================================

fn default_review_days() -> Vec<String> {
    vec!["Mon".to_string(), "Fri".to_string()]
}

fn default_true() -> bool {
    true
}

fn default_morning_braindump_time() -> String {
    "07:30".to_string()
}

fn default_evening_shutdown_time() -> String {
    "17:30".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RitualAndReviewConfig {
    #[serde(default = "default_review_days")]
    pub review_days: Vec<String>,
    #[serde(default = "default_true")]
    pub morning_braindump_enabled: bool,
    #[serde(default = "default_morning_braindump_time")]
    pub morning_braindump_time: String,
    #[serde(default = "default_true")]
    pub evening_shutdown_enabled: bool,
    #[serde(default = "default_evening_shutdown_time")]
    pub evening_shutdown_time: String,
    #[serde(default = "default_true")]
    pub private_coaching_enabled: bool,
    #[serde(default = "default_true")]
    pub private_tone_mirror_enabled: bool,
    #[serde(default)]
    pub auto_push_deadlines_to_calendar: bool,
}

impl Default for RitualAndReviewConfig {
    fn default() -> Self {
        Self {
            review_days: default_review_days(),
            morning_braindump_enabled: true,
            morning_braindump_time: default_morning_braindump_time(),
            evening_shutdown_enabled: true,
            evening_shutdown_time: default_evening_shutdown_time(),
            private_coaching_enabled: true,
            private_tone_mirror_enabled: true,
            auto_push_deadlines_to_calendar: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillerWordHit {
    pub word: String,
    pub count: usize,
    pub example_capture_id: String,
    pub example_capture_title: String,
    pub example_excerpt: String,
    pub source_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillerWordReport {
    pub total_spoken_words: usize,
    pub total_filler_count: usize,
    /// Integer tenths per 100 words (e.g. `42` represents `4.2` fillers per 100 words).
    pub filler_rate_per_100_words_tenths: usize,
    pub top_fillers: Vec<FillerWordHit>,
    pub hedging_phrase_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepContradictionHint {
    pub capture_id: String,
    pub capture_title: String,
    pub source_ms: i64,
    pub spoken_phrase: String,
    pub prior_capture_id: String,
    pub prior_capture_title: String,
    pub shared_topic: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingToneItem {
    pub capture_id: String,
    pub title: String,
    pub recorded_at: String,
    /// One of `"constructive"`, `"neutral"`, or `"high_friction"`.
    pub tone: String,
    pub signal_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowParticipationMeeting {
    pub capture_id: String,
    pub title: String,
    pub recorded_at: String,
    pub duration_ms: i64,
    pub self_talk_percent: u8,
    pub open_commitments_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReviewSnapshot {
    pub workspace_id: String,
    pub period_days: u32,
    pub generated_at: String,
    pub total_meetings: usize,
    pub total_meeting_ms: i64,
    pub low_participation_meetings: Vec<LowParticipationMeeting>,
    pub zero_outcome_meetings_count: usize,
    pub follow_up_resolved_count: usize,
    pub recurring_topics: Vec<String>,
    pub filler_report: FillerWordReport,
    pub prep_contradictions: Vec<PrepContradictionHint>,
    pub tone_items: Vec<MeetingToneItem>,
    pub high_friction_count: usize,
    pub constructive_count: usize,
    pub personal_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RitualEntryRecord {
    pub id: String,
    pub workspace_id: String,
    /// `"morning_braindump"` or `"evening_shutdown"`.
    pub kind: String,
    pub capture_id: Option<String>,
    pub raw_text: String,
    pub extracted_commitment_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitRitualResult {
    pub entry: RitualEntryRecord,
    pub created_commitments: Vec<CommitmentItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarDeadlinePushResult {
    pub commitment_id: String,
    /// `"google_calendar"`, `"outlook_calendar"`, or `"ics_export"`.
    pub provider: String,
    pub external_event_id: String,
    pub event_url: Option<String>,
    pub ics_content: Option<String>,
    pub message: String,
}

// ============================================================================
// Pure Deterministic Analysis & Formatting Helpers
// ============================================================================

const SINGLE_WORD_FILLERS: &[&str] = &[
    "ähm",
    "äh",
    "quasi",
    "halt",
    "eigentlich",
    "irgendwie",
    "sozusagen",
    "also",
    "basically",
    "actually",
    "literally",
];

const TWO_WORD_FILLERS: &[(&str, &str, &str)] =
    &[("kind", "of", "kind of"), ("sort", "of", "sort of")];

const HEDGING_PHRASES: &[&str] = &[
    "muss ich mir noch ansehen",
    "müsste ich mal gucken",
    "muesste ich mal gucken",
    "weiß ich gerade nicht",
    "weiss ich gerade nicht",
    "bin mir nicht sicher",
    "i need to look into",
    "not sure right now",
];

const FRICTION_CUES: &[&str] = &[
    "eskalation",
    "kritisch",
    "blocker",
    "problem",
    "verzug",
    "unzufrieden",
    "urgent",
    "blocked",
    "escalat",
    "frustrat",
    "delayed",
];

const CONSTRUCTIVE_CUES: &[&str] = &[
    "einverstanden",
    "super",
    "abgeschlossen",
    "gelöst",
    "geloest",
    "agreed",
    "shipped",
    "great",
    "resolved",
];

fn tokenize_words_lower(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter_map(|raw| {
            let trimmed = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’');
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_lowercase())
            }
        })
        .collect()
}

fn normalize_phrase_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_was_space = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' || ch == '’' {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            last_was_space = false;
        } else if !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }
    out.trim().to_string()
}

fn truncate_excerpt(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out = String::new();
    for ch in trimmed.chars().take(max_chars.saturating_sub(1)) {
        out.push(ch);
    }
    format!("{}…", out.trim_end())
}

/// Scans self-spoken transcript blocks `(capture_id, capture_title, start_ms, text)` for
/// DE + EN filler words and hedging/evasive phrases.
pub fn analyze_filler_words_for_self_blocks(
    blocks: &[(String, String, i64, String)],
) -> FillerWordReport {
    let mut total_spoken_words: usize = 0;
    let mut total_filler_count: usize = 0;
    let mut hedging_phrase_count: usize = 0;
    let mut hits: HashMap<String, FillerWordHit> = HashMap::new();

    for (capture_id, capture_title, start_ms, text) in blocks {
        let tokens = tokenize_words_lower(text);
        total_spoken_words += tokens.len();

        let mut record_hit = |canonical: &str| {
            total_filler_count += 1;
            hits.entry(canonical.to_string())
                .and_modify(|h| h.count += 1)
                .or_insert_with(|| FillerWordHit {
                    word: canonical.to_string(),
                    count: 1,
                    example_capture_id: capture_id.clone(),
                    example_capture_title: capture_title.clone(),
                    example_excerpt: truncate_excerpt(text, 160),
                    source_ms: *start_ms,
                });
        };

        for tok in &tokens {
            if let Some(&matched) = SINGLE_WORD_FILLERS.iter().find(|&&f| tok == f) {
                record_hit(matched);
            }
        }

        if tokens.len() >= 2 {
            for idx in 0..(tokens.len() - 1) {
                for &(first, second, label) in TWO_WORD_FILLERS {
                    if tokens[idx] == first && tokens[idx + 1] == second {
                        record_hit(label);
                    }
                }
            }
        }

        let normalized = normalize_phrase_text(text);
        if !normalized.is_empty() {
            for &phrase in HEDGING_PHRASES {
                let occurrences = normalized.matches(phrase).count();
                hedging_phrase_count += occurrences;
            }
        }
    }

    let filler_rate_per_100_words_tenths = if total_spoken_words == 0 {
        0
    } else {
        let numerator = (total_filler_count as u128) * 1000 + (total_spoken_words as u128 / 2);
        (numerator / (total_spoken_words as u128)) as usize
    };

    let mut top_fillers: Vec<FillerWordHit> = hits.into_values().collect();
    top_fillers.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));

    FillerWordReport {
        total_spoken_words,
        total_filler_count,
        filler_rate_per_100_words_tenths,
        top_fillers,
        hedging_phrase_count,
    }
}

/// Pure deterministic local tone mirror classifying a meeting's overall transcript as
/// `"constructive"`, `"neutral"`, or `"high_friction"` with a short signal summary.
pub fn classify_meeting_tone(all_text: &str, block_count: usize) -> (&'static str, String) {
    if block_count == 0 && all_text.trim().is_empty() {
        return ("neutral", "No transcript blocks available yet.".to_string());
    }

    let tokens = tokenize_words_lower(all_text);
    let mut friction_hits: usize = 0;
    let mut constructive_hits: usize = 0;
    let mut matched_friction: Vec<&'static str> = Vec::new();
    let mut matched_constructive: Vec<&'static str> = Vec::new();

    for tok in &tokens {
        for &cue in FRICTION_CUES {
            if tok.starts_with(cue) {
                friction_hits += 1;
                if !matched_friction.contains(&cue) {
                    matched_friction.push(cue);
                }
                break;
            }
        }
        for &cue in CONSTRUCTIVE_CUES {
            let is_match = if cue == "super" {
                tok == "super"
            } else {
                tok.starts_with(cue)
            };
            if is_match {
                constructive_hits += 1;
                let display_cue = if cue == "geloest" { "gelöst" } else { cue };
                if !matched_constructive.contains(&display_cue) {
                    matched_constructive.push(display_cue);
                }
                break;
            }
        }
    }

    if friction_hits > constructive_hits {
        let cues = matched_friction.join(", ");
        (
            "high_friction",
            format!(
                "Friction cues ({cues}): {friction_hits} friction vs {constructive_hits} constructive across {block_count} blocks"
            ),
        )
    } else if constructive_hits > friction_hits {
        let cues = matched_constructive.join(", ");
        (
            "constructive",
            format!(
                "Constructive cues ({cues}): {constructive_hits} constructive vs {friction_hits} friction across {block_count} blocks"
            ),
        )
    } else {
        (
            "neutral",
            format!(
                "Balanced tone ({constructive_hits} constructive, {friction_hits} friction across {block_count} blocks)"
            ),
        )
    }
}

fn strip_leading_list_marker(line: &str) -> &str {
    let mut s = line.trim_start();

    // Handle markdown checkboxes such as "- [ ] ", "* [x] ", "[ ] "
    for prefix in [
        "- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "[ ] ", "[x] ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }

    // Handle standard bullet characters
    for prefix in ["- ", "* ", "• ", "– ", "— ", "+ "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }

    // Handle numbered lists like "1. ", "12) "
    let bytes = s.as_bytes();
    let mut digit_end = 0;
    while digit_end < bytes.len() && bytes[digit_end].is_ascii_digit() {
        digit_end += 1;
    }
    if digit_end > 0 && digit_end < bytes.len() {
        let delim = bytes[digit_end];
        if (delim == b'.' || delim == b')') && bytes.get(digit_end + 1).copied() == Some(b' ') {
            s = &s[digit_end + 2..];
            return s.trim_start();
        }
    }

    s
}

fn split_line_into_sentences(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();

    for i in 0..chars.len() {
        let ch = chars[i];
        let is_boundary_punct = matches!(ch, '.' | '!' | '?' | ';');
        let next_is_space_or_end = i + 1 >= chars.len() || chars[i + 1].is_whitespace();

        if is_boundary_punct && next_is_space_or_end {
            // Avoid splitting abbreviations like "z. B." or ordinal numbers like "1. Mai"
            let keep_inline = if ch == '.' {
                let prev_word = current.split_whitespace().last().unwrap_or("");
                prev_word.chars().count() <= 2
                    && (prev_word.chars().all(|c| c.is_ascii_digit())
                        || matches!(
                            prev_word.to_lowercase().as_str(),
                            "z" | "b" | "dr" | "nr" | "ca"
                        ))
            } else {
                false
            };

            if keep_inline {
                current.push(ch);
            } else {
                if ch == '?' {
                    current.push(ch);
                }
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_string());
                }
                current.clear();
            }
        } else {
            current.push(ch);
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn is_trivial_ritual_fragment(text: &str) -> bool {
    let alnum_count = text.chars().filter(|c| c.is_alphanumeric()).count();
    if alnum_count < 4 {
        return true;
    }
    let lower = normalize_phrase_text(text);
    matches!(
        lower.as_str(),
        "ok" | "okay"
            | "ja"
            | "nein"
            | "yes"
            | "no"
            | "hm"
            | "hmm"
            | "ähm"
            | "gut"
            | "alles klar"
            | "fertig"
            | "done"
            | "nothing else"
            | "nichts weiter"
    )
}

/// Splits a spoken or typed morning braindump / evening shutdown dump by newlines,
/// list markers, or sentence boundaries into clean actionable items, filtering out
/// trivial filler fragments shorter than 4 characters.
pub fn parse_ritual_dump_into_tasks(raw_text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for raw_line in raw_text.lines() {
        let stripped = strip_leading_list_marker(raw_line).trim();
        if stripped.is_empty() {
            continue;
        }

        for sentence in split_line_into_sentences(stripped) {
            let cleaned = strip_leading_list_marker(&sentence)
                .trim()
                .trim_end_matches(|c: char| matches!(c, '.' | ';' | ','))
                .trim();
            if is_trivial_ritual_fragment(cleaned) {
                continue;
            }
            let dedup_key = cleaned.to_lowercase();
            if seen.insert(dedup_key) {
                items.push(cleaned.to_string());
            }
        }
    }

    items
}

fn escape_ics_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out
}

/// Builds a valid RFC 5545 `VCALENDAR` reminder for a commitment with a 15-minute
/// `VEVENT`, `[VH] ...` summary, and a 10-minute `VALARM`.
pub fn build_reminder_ics(commitment: &CommitmentItem, start_dt: DateTime<Utc>) -> String {
    let end_dt = start_dt + Duration::minutes(15);
    let dt_fmt = "%Y%m%dT%H%M%SZ";
    let dt_start = start_dt.format(dt_fmt).to_string();
    let dt_end = end_dt.format(dt_fmt).to_string();
    let dt_stamp = Utc::now().format(dt_fmt).to_string();
    let uid = format!("vh-commitment-{}@voice-harness.local", commitment.id);
    let summary = escape_ics_text(&format!("[VH] {}", commitment.text.trim()));

    let mut desc_parts = vec![format!("Direction: {}", commitment.direction)];
    if !commitment.owner_name.trim().is_empty() {
        desc_parts.push(format!("Owner: {}", commitment.owner_name.trim()));
    }
    if let Some(ref proj) = commitment.project_name {
        if !proj.trim().is_empty() {
            desc_parts.push(format!("Project: {}", proj.trim()));
        }
    }
    if let Some(ref cap) = commitment.capture_title {
        if !cap.trim().is_empty() {
            desc_parts.push(format!("Source: {}", cap.trim()));
        }
    }
    if !commitment.evidence_quote.trim().is_empty() {
        desc_parts.push(format!("Quote: {}", commitment.evidence_quote.trim()));
    }
    let description = escape_ics_text(&desc_parts.join("\n"));

    [
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Voice Harness//Commitment Reminder//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        "BEGIN:VEVENT".to_string(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{dt_stamp}"),
        format!("DTSTART:{dt_start}"),
        format!("DTEND:{dt_end}"),
        format!("SUMMARY:{summary}"),
        format!("DESCRIPTION:{description}"),
        "BEGIN:VALARM".to_string(),
        "TRIGGER:-PT10M".to_string(),
        "ACTION:DISPLAY".to_string(),
        format!("DESCRIPTION:{summary}"),
        "END:VALARM".to_string(),
        "END:VEVENT".to_string(),
        "END:VCALENDAR".to_string(),
        String::new(),
    ]
    .join("\r\n")
}

// ============================================================================
// Internal Review Analytics Helpers
// ============================================================================

struct CaptureReviewRow {
    id: String,
    title: String,
    capture_kind: String,
    area: String,
    folder: Option<String>,
    duration_ms: i64,
    recorded_at: String,
    recorded_dt: Option<DateTime<Utc>>,
}

struct BlockReviewRow {
    start_ms: i64,
    end_ms: i64,
    speaker_id: Option<String>,
    text: String,
}

struct SpeakerReviewRow {
    id: String,
    is_self: bool,
    talk_ms: i64,
}

fn parse_rfc3339_utc(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn is_topic_stopword(word: &str) -> bool {
    matches!(
        word,
        "aber"
            | "about"
            | "after"
            | "alle"
            | "alles"
            | "also"
            | "ansehen"
            | "auch"
            | "because"
            | "been"
            | "beim"
            | "besprechung"
            | "call"
            | "check"
            | "daily"
            | "dann"
            | "dass"
            | "dazu"
            | "dein"
            | "dem"
            | "denn"
            | "der"
            | "des"
            | "diese"
            | "dieser"
            | "dieses"
            | "doch"
            | "durch"
            | "eigentlich"
            | "eine"
            | "einem"
            | "einen"
            | "einer"
            | "from"
            | "für"
            | "fuer"
            | "gerade"
            | "gucken"
            | "habe"
            | "haben"
            | "halt"
            | "have"
            | "heute"
            | "hier"
            | "into"
            | "irgendwie"
            | "jetzt"
            | "just"
            | "kann"
            | "kein"
            | "keine"
            | "know"
            | "like"
            | "look"
            | "machen"
            | "mehr"
            | "mein"
            | "meeting"
            | "mich"
            | "mit"
            | "morgen"
            | "muss"
            | "müsste"
            | "muesste"
            | "nach"
            | "need"
            | "nicht"
            | "noch"
            | "note"
            | "notes"
            | "oder"
            | "over"
            | "project"
            | "projekt"
            | "quasi"
            | "really"
            | "review"
            | "right"
            | "schon"
            | "sehr"
            | "sein"
            | "sicher"
            | "sind"
            | "some"
            | "sozusagen"
            | "standup"
            | "status"
            | "sure"
            | "sync"
            | "team"
            | "termin"
            | "that"
            | "them"
            | "then"
            | "there"
            | "these"
            | "they"
            | "this"
            | "über"
            | "ueber"
            | "update"
            | "very"
            | "wann"
            | "weekly"
            | "weiß"
            | "weiss"
            | "wenn"
            | "werde"
            | "what"
            | "when"
            | "where"
            | "which"
            | "wird"
            | "with"
            | "woche"
            | "would"
            | "your"
    )
}

fn extract_significant_topic_tokens(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in text.split_whitespace() {
        let cleaned = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
        if cleaned.chars().count() < 4 {
            continue;
        }
        let lower = cleaned.to_lowercase();
        if is_topic_stopword(&lower) {
            continue;
        }
        if seen.insert(lower.clone()) {
            out.push((lower, cleaned.to_string()));
        }
    }
    out
}

fn load_capture_tags_and_projects(
    conn: &Connection,
    capture_id: &str,
    folder: Option<&str>,
) -> VhResult<Vec<String>> {
    let mut topics = Vec::new();
    let mut seen = HashSet::new();

    if let Some(f) = folder.map(str::trim).filter(|s| !s.is_empty()) {
        if seen.insert(f.to_lowercase()) {
            topics.push(f.to_string());
        }
    }

    let mut proj_stmt = conn.prepare(
        "SELECT p.name
         FROM capture_projects cp
         JOIN projects p ON p.id = cp.project_id
         WHERE cp.capture_id = ?1",
    )?;
    let proj_rows: Vec<String> = proj_stmt
        .query_map(params![capture_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for p in proj_rows {
        let trimmed = p.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
            topics.push(trimmed.to_string());
        }
    }

    let mut tag_stmt = conn.prepare(
        "SELECT t.name
         FROM capture_tags ct
         JOIN tags t ON t.id = ct.tag_id
         WHERE ct.capture_id = ?1",
    )?;
    let tag_rows: Vec<String> = tag_stmt
        .query_map(params![capture_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for t in tag_rows {
        let trimmed = t.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
            topics.push(trimmed.to_string());
        }
    }

    Ok(topics)
}

fn load_capture_blocks(conn: &Connection, capture_id: &str) -> VhResult<Vec<BlockReviewRow>> {
    let mut stmt = conn.prepare(
        "SELECT start_ms, end_ms, speaker_id, text
         FROM transcript_blocks
         WHERE capture_id = ?1
         ORDER BY seq ASC, start_ms ASC",
    )?;
    let rows = stmt
        .query_map(params![capture_id], |r| {
            Ok(BlockReviewRow {
                start_ms: r.get(0)?,
                end_ms: r.get(1)?,
                speaker_id: r.get(2)?,
                text: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn load_capture_speakers(conn: &Connection, capture_id: &str) -> VhResult<Vec<SpeakerReviewRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, is_self, talk_ms
         FROM speakers
         WHERE capture_id = ?1",
    )?;
    let rows = stmt
        .query_map(params![capture_id], |r| {
            Ok(SpeakerReviewRow {
                id: r.get(0)?,
                is_self: r.get::<_, i64>(1)? != 0,
                talk_ms: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn load_commitment_by_id(conn: &Connection, commitment_id: &str) -> VhResult<CommitmentItem> {
    conn.query_row(
        "SELECT cm.id, cm.workspace_id, cm.capture_id, c.title,
                cm.project_id, p.name, cm.person_id, per.name,
                cm.direction, cm.text, cm.owner_name, cm.evidence_quote,
                cm.source_ms, cm.deadline_at, cm.status, cm.times_deferred,
                cm.confirmed, cm.created_at, cm.updated_at
         FROM commitments cm
         LEFT JOIN captures c ON c.id = cm.capture_id
         LEFT JOIN projects p ON p.id = cm.project_id
         LEFT JOIN persons per ON per.id = cm.person_id
         WHERE cm.id = ?1",
        params![commitment_id],
        |r| {
            Ok(CommitmentItem {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                capture_id: r.get(2)?,
                capture_title: r.get(3)?,
                project_id: r.get(4)?,
                project_name: r.get(5)?,
                person_id: r.get(6)?,
                person_name: r.get(7)?,
                direction: r.get(8)?,
                text: r.get(9)?,
                owner_name: r.get(10)?,
                evidence_quote: r.get(11)?,
                source_ms: r.get(12)?,
                deadline_at: r.get(13)?,
                status: r.get(14)?,
                times_deferred: r.get(15)?,
                confirmed: r.get::<_, i64>(16)? != 0,
                created_at: r.get(17)?,
                updated_at: r.get(18)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| VhError::NotFound(format!("Commitment '{commitment_id}' not found")))
}

fn resolve_commitment_calendar_start(
    commitment: &CommitmentItem,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    if let Some(ref deadline) = commitment.deadline_at {
        let trimmed = deadline.trim();
        if let Some(dt) = parse_rfc3339_utc(trimmed) {
            return dt;
        }
        if let Ok(nd) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
            if let Some(ndt) = nd.and_hms_opt(9, 0, 0) {
                return ndt.and_utc();
            }
        }
    }
    let tomorrow = (now + Duration::days(1)).date_naive();
    tomorrow
        .and_hms_opt(9, 0, 0)
        .map(|ndt| ndt.and_utc())
        .unwrap_or_else(|| now + Duration::days(1))
}

fn save_commitment_calendar_link(
    conn: &Connection,
    commitment_id: &str,
    provider: &str,
    external_event_id: &str,
    event_url: Option<&str>,
    synced_at: &str,
) -> VhResult<()> {
    conn.execute(
        "INSERT INTO commitment_calendar_links
            (commitment_id, provider, external_event_id, event_url, synced_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(commitment_id) DO UPDATE SET
            provider = excluded.provider,
            external_event_id = excluded.external_event_id,
            event_url = excluded.event_url,
            synced_at = excluded.synced_at",
        params![
            commitment_id,
            provider,
            external_event_id,
            event_url,
            synced_at
        ],
    )?;
    Ok(())
}

// ============================================================================
// VhService Review, Ritual & Calendar Deadline Push Operations
// ============================================================================

impl VhService {
    /// Reads persisted ritual & personal review configuration from
    /// `app_settings.extra_json["ritual_review_config_v1"]`.
    pub fn get_ritual_review_config(&self) -> VhResult<RitualAndReviewConfig> {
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
            .and_then(|v| v.get(EXTRA_JSON_RITUAL_KEY).cloned())
            .and_then(|sub| serde_json::from_value::<RitualAndReviewConfig>(sub).ok())
            .unwrap_or_default();

        Ok(config)
    }

    /// Persists updated ritual & personal review configuration inside
    /// `app_settings.extra_json["ritual_review_config_v1"]`, preserving all sibling keys.
    pub fn update_ritual_review_config(
        &self,
        mut config: RitualAndReviewConfig,
    ) -> VhResult<RitualAndReviewConfig> {
        config.review_days = config
            .review_days
            .into_iter()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .collect();
        if config.morning_braindump_time.trim().is_empty() {
            config.morning_braindump_time = default_morning_braindump_time();
        } else {
            config.morning_braindump_time = config.morning_braindump_time.trim().to_string();
        }
        if config.evening_shutdown_time.trim().is_empty() {
            config.evening_shutdown_time = default_evening_shutdown_time();
        } else {
            config.evening_shutdown_time = config.evening_shutdown_time.trim().to_string();
        }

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
            EXTRA_JSON_RITUAL_KEY.to_string(),
            serde_json::to_value(&config)?,
        );
        let updated_json = serde_json::to_string(&Value::Object(root_map))?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![updated_json],
        )?;
        Ok(config)
    }

    /// Computes the local Mon/Fri Personal Review & Self-Coaching snapshot for a workspace.
    pub fn get_weekly_review(
        &self,
        workspace_id: &str,
        period_days: u32,
        now: DateTime<Utc>,
    ) -> VhResult<WeeklyReviewSnapshot> {
        let effective_days = period_days.max(1);
        let since_dt = now - Duration::days(effective_days as i64);
        let since_iso = since_dt.to_rfc3339_opts(SecondsFormat::Secs, true);
        let generated_at = now.to_rfc3339_opts(SecondsFormat::Secs, true);

        let config = self.get_ritual_review_config()?;
        let conn = self.lock_conn()?;

        // Load all workspace captures so we can both filter the active period and
        // check prior meetings for prep contradiction hints.
        let mut cap_stmt = conn.prepare(
            "SELECT id, title, capture_kind, area, folder, duration_ms, recorded_at
             FROM captures
             WHERE workspace_id = ?1
             ORDER BY recorded_at DESC, created_at DESC",
        )?;
        let all_captures: Vec<CaptureReviewRow> = cap_stmt
            .query_map(params![workspace_id], |r| {
                let recorded_at: String = r.get(6)?;
                let recorded_dt = parse_rfc3339_utc(&recorded_at);
                Ok(CaptureReviewRow {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    capture_kind: r.get(2)?,
                    area: r.get(3)?,
                    folder: r.get(4)?,
                    duration_ms: r.get(5)?,
                    recorded_at,
                    recorded_dt,
                })
            })?
            .collect::<Result<_, _>>()?;

        // Preload blocks, speakers, and structured topics for all workspace captures.
        let mut blocks_by_cap: HashMap<String, Vec<BlockReviewRow>> = HashMap::new();
        let mut speakers_by_cap: HashMap<String, Vec<SpeakerReviewRow>> = HashMap::new();
        let mut topics_by_cap: HashMap<String, Vec<String>> = HashMap::new();

        for cap in &all_captures {
            blocks_by_cap.insert(cap.id.clone(), load_capture_blocks(&conn, &cap.id)?);
            speakers_by_cap.insert(cap.id.clone(), load_capture_speakers(&conn, &cap.id)?);
            topics_by_cap.insert(
                cap.id.clone(),
                load_capture_tags_and_projects(&conn, &cap.id, cap.folder.as_deref())?,
            );
        }

        let is_in_period = |cap: &CaptureReviewRow| -> bool {
            match cap.recorded_dt {
                Some(dt) => dt >= since_dt,
                None => cap.recorded_at.as_str() >= since_iso.as_str(),
            }
        };

        let period_meetings: Vec<&CaptureReviewRow> = all_captures
            .iter()
            .filter(|c| {
                (c.capture_kind == "Capture-Meeting" || c.area == "Meetings") && is_in_period(c)
            })
            .collect();

        let total_meetings = period_meetings.len();
        let total_meeting_ms: i64 = period_meetings.iter().map(|c| c.duration_ms.max(0)).sum();

        let mut low_participation_meetings: Vec<LowParticipationMeeting> = Vec::new();
        let mut zero_outcome_meetings_count: usize = 0;
        let mut structured_topic_counts: HashMap<String, (String, usize)> = HashMap::new();
        let mut title_topic_counts: HashMap<String, (String, usize)> = HashMap::new();
        let mut self_blocks_for_fillers: Vec<(String, String, i64, String)> = Vec::new();
        let mut prep_contradictions: Vec<PrepContradictionHint> = Vec::new();
        let mut tone_items: Vec<MeetingToneItem> = Vec::new();

        for cap in &period_meetings {
            let speakers = speakers_by_cap
                .get(&cap.id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let blocks = blocks_by_cap.get(&cap.id).map(Vec::as_slice).unwrap_or(&[]);
            let structured_topics = topics_by_cap.get(&cap.id).map(Vec::as_slice).unwrap_or(&[]);

            let self_speaker_ids: HashSet<&str> = speakers
                .iter()
                .filter(|s| s.is_self)
                .map(|s| s.id.as_str())
                .collect();

            let spk_self_ms: i64 = speakers
                .iter()
                .filter(|s| s.is_self)
                .map(|s| s.talk_ms.max(0))
                .sum();
            let spk_other_ms: i64 = speakers
                .iter()
                .filter(|s| !s.is_self)
                .map(|s| s.talk_ms.max(0))
                .sum();

            let mut blk_self_count: usize = 0;
            let mut blk_other_count: usize = 0;
            let mut blk_self_ms: i64 = 0;
            let mut blk_other_ms: i64 = 0;

            for blk in blocks {
                let dur = (blk.end_ms - blk.start_ms).max(0);
                if let Some(ref spk_id) = blk.speaker_id {
                    if self_speaker_ids.contains(spk_id.as_str()) {
                        blk_self_count += 1;
                        blk_self_ms += dur;
                        self_blocks_for_fillers.push((
                            cap.id.clone(),
                            cap.title.clone(),
                            blk.start_ms,
                            blk.text.clone(),
                        ));
                    } else {
                        blk_other_count += 1;
                        blk_other_ms += dur;
                    }
                }
            }

            let effective_self_ms = if spk_self_ms > 0 {
                spk_self_ms
            } else {
                blk_self_ms
            };
            let effective_other_ms = if spk_other_ms > 0 {
                spk_other_ms
            } else {
                blk_other_ms
            };
            let total_talk_ms = effective_self_ms + effective_other_ms;

            let self_talk_percent: u8 = if total_talk_ms > 0 {
                (((effective_self_ms as u128) * 100) / (total_talk_ms as u128)).min(100) as u8
            } else {
                0
            };

            let low_share = cap.duration_ms >= 60_000
                && total_talk_ms > 0
                && (effective_self_ms as u128) * 100 < (total_talk_ms as u128) * 5;
            let zero_self_with_others = blk_self_count == 0 && blk_other_count > 0;

            let open_commitments_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM commitments WHERE capture_id = ?1 AND status = 'open'",
                params![cap.id],
                |r| r.get(0),
            )?;

            if low_share || zero_self_with_others {
                low_participation_meetings.push(LowParticipationMeeting {
                    capture_id: cap.id.clone(),
                    title: cap.title.clone(),
                    recorded_at: cap.recorded_at.clone(),
                    duration_ms: cap.duration_ms,
                    self_talk_percent,
                    open_commitments_count: open_commitments_count.max(0) as usize,
                });
            }

            // Zero-outcome meeting check (0 tasks and 0 commitments)
            let task_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM tasks WHERE capture_id = ?1",
                params![cap.id],
                |r| r.get(0),
            )?;
            let total_comm_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM commitments WHERE capture_id = ?1",
                params![cap.id],
                |r| r.get(0),
            )?;
            if task_count == 0 && total_comm_count == 0 {
                zero_outcome_meetings_count += 1;
            }

            // Recurring topic tallies (deduplicated per meeting)
            let mut seen_structured = HashSet::new();
            for topic in structured_topics {
                let key = topic.to_lowercase();
                if seen_structured.insert(key.clone()) {
                    structured_topic_counts
                        .entry(key)
                        .and_modify(|(_, cnt)| *cnt += 1)
                        .or_insert_with(|| (topic.clone(), 1));
                }
            }
            for (lower, display) in extract_significant_topic_tokens(&cap.title) {
                title_topic_counts
                    .entry(lower)
                    .and_modify(|(_, cnt)| *cnt += 1)
                    .or_insert((display, 1));
            }

            // Private Tone Mirror
            if config.private_tone_mirror_enabled {
                let all_text = blocks
                    .iter()
                    .map(|b| b.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let (tone, signal_summary) = classify_meeting_tone(&all_text, blocks.len());
                tone_items.push(MeetingToneItem {
                    capture_id: cap.id.clone(),
                    title: cap.title.clone(),
                    recorded_at: cap.recorded_at.clone(),
                    tone: tone.to_string(),
                    signal_summary,
                });
            }

            // Prep Contradiction Detection (self blocks ONLY)
            if config.private_coaching_enabled {
                let mut seen_prior_pairs: HashSet<(String, String)> = HashSet::new();
                for blk in blocks {
                    let is_self_block = blk
                        .speaker_id
                        .as_deref()
                        .map(|id| self_speaker_ids.contains(id))
                        .unwrap_or(false);
                    if !is_self_block {
                        continue;
                    }

                    let normalized_block = normalize_phrase_text(&blk.text);
                    let has_hedging = HEDGING_PHRASES
                        .iter()
                        .any(|phrase| normalized_block.contains(phrase));
                    if !has_hedging {
                        continue;
                    }

                    let block_tokens = extract_significant_topic_tokens(&blk.text);
                    let cur_title_tokens = extract_significant_topic_tokens(&cap.title);
                    let cur_structured_lower: Vec<(String, String)> = structured_topics
                        .iter()
                        .map(|t| (t.to_lowercase(), t.clone()))
                        .collect();

                    for prior in &all_captures {
                        if prior.id == cap.id {
                            continue;
                        }
                        let is_strictly_earlier = match (prior.recorded_dt, cap.recorded_dt) {
                            (Some(p_dt), Some(c_dt)) => p_dt < c_dt,
                            _ => prior.recorded_at < cap.recorded_at,
                        };
                        if !is_strictly_earlier {
                            continue;
                        }

                        let prior_structured = topics_by_cap
                            .get(&prior.id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        let prior_blocks = blocks_by_cap
                            .get(&prior.id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);

                        let mut prior_vocab: HashMap<String, String> = HashMap::new();
                        for t in prior_structured {
                            prior_vocab
                                .entry(t.to_lowercase())
                                .or_insert_with(|| t.clone());
                        }
                        for (low, disp) in extract_significant_topic_tokens(&prior.title) {
                            prior_vocab.entry(low).or_insert(disp);
                        }
                        for pb in prior_blocks {
                            for (low, disp) in extract_significant_topic_tokens(&pb.text) {
                                prior_vocab.entry(low).or_insert(disp);
                            }
                        }

                        // Priority 1: Topic token spoken directly in the hedging block
                        let shared_topic = block_tokens
                            .iter()
                            .find_map(|(low, disp)| {
                                prior_vocab.get(low).map(|prior_disp| {
                                    if prior_disp.chars().any(char::is_uppercase) {
                                        prior_disp.clone()
                                    } else {
                                        disp.clone()
                                    }
                                })
                            })
                            // Priority 2: Shared tag / project / folder between meetings
                            .or_else(|| {
                                cur_structured_lower.iter().find_map(|(low, disp)| {
                                    if prior_structured.iter().any(|pt| pt.to_lowercase() == *low) {
                                        Some(disp.clone())
                                    } else {
                                        None
                                    }
                                })
                            })
                            // Priority 3: Shared significant title topic
                            .or_else(|| {
                                cur_title_tokens.iter().find_map(|(low, disp)| {
                                    prior_vocab.get(low).map(|_| disp.clone())
                                })
                            });

                        if let Some(topic) = shared_topic {
                            let pair_key = (cap.id.clone(), prior.id.clone());
                            if seen_prior_pairs.insert(pair_key) {
                                prep_contradictions.push(PrepContradictionHint {
                                    capture_id: cap.id.clone(),
                                    capture_title: cap.title.clone(),
                                    source_ms: blk.start_ms,
                                    spoken_phrase: truncate_excerpt(&blk.text, 160),
                                    prior_capture_id: prior.id.clone(),
                                    prior_capture_title: prior.title.clone(),
                                    shared_topic: topic,
                                });
                            }
                            break;
                        }
                    }
                }
            }
        }

        // Count commitments resolved (`done`) inside the period
        let mut done_stmt = conn.prepare(
            "SELECT updated_at FROM commitments WHERE workspace_id = ?1 AND status = 'done'",
        )?;
        let done_timestamps: Vec<String> = done_stmt
            .query_map(params![workspace_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let follow_up_resolved_count = done_timestamps
            .into_iter()
            .filter(|ts| match parse_rfc3339_utc(ts) {
                Some(dt) => dt >= since_dt,
                None => ts.as_str() >= since_iso.as_str(),
            })
            .count();

        // Build recurring topics list (preferring structured tags/projects/folders, falling back to titles)
        let mut recurring_pairs: Vec<(String, usize)> = structured_topic_counts
            .into_values()
            .filter(|(_, cnt)| *cnt >= 2)
            .collect();
        if recurring_pairs.is_empty() {
            recurring_pairs = title_topic_counts
                .into_values()
                .filter(|(_, cnt)| *cnt >= 2)
                .collect();
        }
        recurring_pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let recurring_topics: Vec<String> = recurring_pairs
            .into_iter()
            .take(6)
            .map(|(name, _)| name)
            .collect();

        let filler_report = if config.private_coaching_enabled {
            analyze_filler_words_for_self_blocks(&self_blocks_for_fillers)
        } else {
            FillerWordReport::default()
        };

        let high_friction_count = tone_items
            .iter()
            .filter(|t| t.tone == "high_friction")
            .count();
        let constructive_count = tone_items
            .iter()
            .filter(|t| t.tone == "constructive")
            .count();

        let total_minutes = total_meeting_ms / 60_000;
        let filler_rate_str = format!(
            "{}.{}",
            filler_report.filler_rate_per_100_words_tenths / 10,
            filler_report.filler_rate_per_100_words_tenths % 10
        );
        let personal_summary = format!(
            "Last {effective_days}d: {total_meetings} meetings ({total_minutes} min total), \
             {follow_up_resolved_count} follow-ups resolved, {} low-participation calls, \
             {zero_outcome_meetings_count} zero-outcome meetings. \
             Self-speech filler rate: {filler_rate_str}/100 words ({} hedging cues, {} prep hints). \
             Tone mirror: {constructive_count} constructive, {high_friction_count} high-friction.",
            low_participation_meetings.len(),
            filler_report.hedging_phrase_count,
            prep_contradictions.len(),
        );

        Ok(WeeklyReviewSnapshot {
            workspace_id: workspace_id.to_string(),
            period_days: effective_days,
            generated_at,
            total_meetings,
            total_meeting_ms,
            low_participation_meetings,
            zero_outcome_meetings_count,
            follow_up_resolved_count,
            recurring_topics,
            filler_report,
            prep_contradictions,
            tone_items,
            high_friction_count,
            constructive_count,
            personal_summary,
        })
    }

    /// Saves a morning braindump or evening shutdown ritual entry and extracts open
    /// `i_owe` commitments with deterministic DE/EN deadline resolution.
    pub fn submit_ritual_dump(
        &self,
        workspace_id: &str,
        kind: &str,
        raw_text: &str,
        capture_id: Option<String>,
        now: DateTime<Utc>,
    ) -> VhResult<SubmitRitualResult> {
        let normalized_kind = kind.trim().to_lowercase();
        if !matches!(
            normalized_kind.as_str(),
            "morning_braindump" | "evening_shutdown"
        ) {
            return Err(VhError::Validation(format!(
                "Invalid ritual kind '{kind}'; expected 'morning_braindump' or 'evening_shutdown'"
            )));
        }

        let trimmed_text = raw_text.trim();
        if trimmed_text.is_empty() {
            return Err(VhError::Validation(
                "Ritual dump text cannot be empty".to_string(),
            ));
        }

        let extracted_items = parse_ritual_dump_into_tasks(trimmed_text);
        let mut created_commitments = Vec::with_capacity(extracted_items.len());

        for item_text in extracted_items {
            let resolved_deadline = resolve_due_hint_to_iso(&item_text, now);
            let commitment = self.upsert_commitment(
                UpsertCommitmentInput {
                    workspace_id: workspace_id.to_string(),
                    capture_id: capture_id.clone(),
                    project_id: None,
                    person_id: None,
                    direction: Some("i_owe".to_string()),
                    text: item_text.clone(),
                    owner_name: Some("You".to_string()),
                    evidence_quote: Some(item_text.clone()),
                    source_ms: Some(0),
                    deadline_at: resolved_deadline,
                    due_hint: Some(item_text),
                },
                now,
            )?;
            created_commitments.push(commitment);
        }

        let id = format!("rit-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let extracted_count = created_commitments.len();

        {
            let conn = self.lock_conn()?;
            conn.execute(
                "INSERT INTO ritual_entries
                    (id, workspace_id, kind, capture_id, raw_text, extracted_commitment_count, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    workspace_id,
                    normalized_kind,
                    capture_id,
                    trimmed_text,
                    extracted_count as i64,
                    created_at
                ],
            )?;
        }

        let entry = RitualEntryRecord {
            id,
            workspace_id: workspace_id.to_string(),
            kind: normalized_kind,
            capture_id,
            raw_text: trimmed_text.to_string(),
            extracted_commitment_count: extracted_count,
            created_at,
        };

        Ok(SubmitRitualResult {
            entry,
            created_commitments,
        })
    }

    /// Lists recent ritual entries for a workspace ordered newest-first.
    pub fn list_ritual_entries(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> VhResult<Vec<RitualEntryRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, kind, capture_id, raw_text, extracted_commitment_count, created_at
             FROM ritual_entries
             WHERE workspace_id = ?1
             ORDER BY created_at DESC, rowid DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![workspace_id, limit.max(1) as i64], |r| {
                Ok(RitualEntryRecord {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    kind: r.get(2)?,
                    capture_id: r.get(3)?,
                    raw_text: r.get(4)?,
                    extracted_commitment_count: r.get::<_, i64>(5)?.max(0) as usize,
                    created_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Pushes a commitment's deadline as a 15-minute `[VH]` calendar reminder to Google Calendar,
    /// Outlook / Microsoft Graph Calendar, or generates a downloadable RFC 5545 `.ics` fallback
    /// when no OAuth token is configured. Updates an existing calendar link in place instead of
    /// creating duplicates.
    pub async fn push_commitment_to_calendar(
        &self,
        commitment_id: &str,
        preferred_provider: Option<&str>,
        api_base_override: Option<&str>,
        now: DateTime<Utc>,
    ) -> VhResult<CalendarDeadlinePushResult> {
        let normalized_pref = match preferred_provider.map(|s| s.trim().to_lowercase()) {
            None => None,
            Some(s) if s.is_empty() => None,
            Some(s)
                if matches!(
                    s.as_str(),
                    "google_calendar" | "outlook_calendar" | "ics_export"
                ) =>
            {
                Some(s)
            }
            Some(other) => {
                return Err(VhError::Validation(format!(
                    "Invalid preferred calendar provider '{other}'; expected 'google_calendar', 'outlook_calendar', or 'ics_export'"
                )));
            }
        };

        let (commitment, existing_link): (
            CommitmentItem,
            Option<(String, String, Option<String>)>,
        ) = {
            let conn = self.lock_conn()?;
            let cmt = load_commitment_by_id(&conn, commitment_id)?;
            let link = conn
                .query_row(
                    "SELECT provider, external_event_id, event_url
                     FROM commitment_calendar_links
                     WHERE commitment_id = ?1",
                    params![commitment_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            (cmt, link)
        };

        let start_dt = resolve_commitment_calendar_start(&commitment, now);
        let end_dt = start_dt + Duration::minutes(15);
        let summary = format!("[VH] {}", commitment.text.trim());
        let description = if commitment.evidence_quote.trim().is_empty() {
            format!(
                "Voice Harness commitment ({}) — Owner: {}",
                commitment.direction,
                if commitment.owner_name.trim().is_empty() {
                    "You"
                } else {
                    commitment.owner_name.trim()
                }
            )
        } else {
            format!(
                "Voice Harness commitment ({})\nQuote: {}",
                commitment.direction,
                commitment.evidence_quote.trim()
            )
        };

        let google_token = self
            .secret_store()
            .get_secret(GOOGLE_CALENDAR_TOKEN_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let outlook_token = self
            .secret_store()
            .get_secret(OUTLOOK_CALENDAR_TOKEN_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let synced_at = now.to_rfc3339_opts(SecondsFormat::Secs, true);

        let use_google = normalized_pref.as_deref() != Some("ics_export")
            && normalized_pref.as_deref() != Some("outlook_calendar")
            && google_token.is_some();

        let use_outlook = !use_google
            && normalized_pref.as_deref() != Some("ics_export")
            && normalized_pref.as_deref() != Some("google_calendar")
            && outlook_token.is_some();

        if use_google {
            let token = google_token.expect("checked is_some above");
            let base = api_base_override
                .unwrap_or(DEFAULT_GOOGLE_CALENDAR_API_BASE)
                .trim_end_matches('/');

            let existing_google_id = existing_link.as_ref().and_then(|(prov, ext_id, _)| {
                if prov == "google_calendar" && !ext_id.trim().is_empty() {
                    Some(ext_id.clone())
                } else {
                    None
                }
            });

            let (url, is_update) = match &existing_google_id {
                Some(ext_id) => (
                    format!("{base}/calendar/v3/calendars/primary/events/{ext_id}"),
                    true,
                ),
                None => (
                    format!("{base}/calendar/v3/calendars/primary/events"),
                    false,
                ),
            };

            let body = json!({
                "summary": summary,
                "description": description,
                "start": {
                    "dateTime": start_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    "timeZone": "UTC"
                },
                "end": {
                    "dateTime": end_dt.to_rfc3339_opts(SecondsFormat::Secs, true),
                    "timeZone": "UTC"
                },
                "reminders": {
                    "useDefault": false,
                    "overrides": [
                        { "method": "popup", "minutes": 10 }
                    ]
                }
            });

            let client = build_loopback_aware_http_client(&url)?;
            let req = if is_update {
                client.put(&url)
            } else {
                client.post(&url)
            };

            let resp = req
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    VhError::Provider(format!("Google Calendar push request failed: {e}"))
                })?;

            let status = resp.status();
            let resp_text = resp.text().await.map_err(|e| {
                VhError::Provider(format!("Failed reading Google Calendar response: {e}"))
            })?;
            if !status.is_success() {
                return Err(VhError::Provider(format!(
                    "Google Calendar returned HTTP {status}: {resp_text}"
                )));
            }

            let parsed: Value = serde_json::from_str(&resp_text).map_err(|e| {
                VhError::Provider(format!("Invalid Google Calendar response JSON: {e}"))
            })?;
            let external_event_id = parsed
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or(existing_google_id)
                .unwrap_or_else(|| format!("gcal-{}", Uuid::new_v4()));
            let event_url = parsed
                .get("htmlLink")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);

            {
                let conn = self.lock_conn()?;
                save_commitment_calendar_link(
                    &conn,
                    &commitment.id,
                    "google_calendar",
                    &external_event_id,
                    event_url.as_deref(),
                    &synced_at,
                )?;
            }

            let verb = if is_update { "Updated" } else { "Created" };
            return Ok(CalendarDeadlinePushResult {
                commitment_id: commitment.id,
                provider: "google_calendar".to_string(),
                external_event_id,
                event_url,
                ics_content: None,
                message: format!("{verb} Google Calendar reminder block."),
            });
        }

        if use_outlook {
            let token = outlook_token.expect("checked is_some above");
            let base = api_base_override
                .unwrap_or(DEFAULT_OUTLOOK_GRAPH_API_BASE)
                .trim_end_matches('/');

            let existing_outlook_id = existing_link.as_ref().and_then(|(prov, ext_id, _)| {
                if prov == "outlook_calendar" && !ext_id.trim().is_empty() {
                    Some(ext_id.clone())
                } else {
                    None
                }
            });

            let (url, is_update) = match &existing_outlook_id {
                Some(ext_id) => (format!("{base}/v1.0/me/events/{ext_id}"), true),
                None => (format!("{base}/v1.0/me/events"), false),
            };

            let body = json!({
                "subject": summary,
                "body": {
                    "contentType": "Text",
                    "content": description
                },
                "start": {
                    "dateTime": start_dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
                    "timeZone": "UTC"
                },
                "end": {
                    "dateTime": end_dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
                    "timeZone": "UTC"
                },
                "isReminderOn": true,
                "reminderMinutesBeforeStart": 10
            });

            let client = build_loopback_aware_http_client(&url)?;
            let req = if is_update {
                client.patch(&url)
            } else {
                client.post(&url)
            };

            let resp = req
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    VhError::Provider(format!("Outlook Calendar push request failed: {e}"))
                })?;

            let status = resp.status();
            let resp_text = resp.text().await.map_err(|e| {
                VhError::Provider(format!("Failed reading Outlook Calendar response: {e}"))
            })?;
            if !status.is_success() {
                return Err(VhError::Provider(format!(
                    "Outlook Calendar returned HTTP {status}: {resp_text}"
                )));
            }

            let parsed: Value = serde_json::from_str(&resp_text).map_err(|e| {
                VhError::Provider(format!("Invalid Outlook Calendar response JSON: {e}"))
            })?;
            let external_event_id = parsed
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or(existing_outlook_id)
                .unwrap_or_else(|| format!("outlook-{}", Uuid::new_v4()));
            let event_url = parsed
                .get("webLink")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);

            {
                let conn = self.lock_conn()?;
                save_commitment_calendar_link(
                    &conn,
                    &commitment.id,
                    "outlook_calendar",
                    &external_event_id,
                    event_url.as_deref(),
                    &synced_at,
                )?;
            }

            let verb = if is_update { "Updated" } else { "Created" };
            return Ok(CalendarDeadlinePushResult {
                commitment_id: commitment.id,
                provider: "outlook_calendar".to_string(),
                external_event_id,
                event_url,
                ics_content: None,
                message: format!("{verb} Outlook Calendar reminder block."),
            });
        }

        // Offline / ICS fallback when no matching OAuth calendar token is available
        let ics_content = build_reminder_ics(&commitment, start_dt);
        let external_event_id = existing_link
            .and_then(|(prov, ext_id, _)| {
                if prov == "ics_export" && !ext_id.trim().is_empty() {
                    Some(ext_id)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| format!("vh-commitment-{}", commitment.id));

        {
            let conn = self.lock_conn()?;
            save_commitment_calendar_link(
                &conn,
                &commitment.id,
                "ics_export",
                &external_event_id,
                None,
                &synced_at,
            )?;
        }

        Ok(CalendarDeadlinePushResult {
            commitment_id: commitment.id,
            provider: "ics_export".to_string(),
            external_event_id,
            event_url: None,
            ics_content: Some(ics_content),
            message: "No OAuth calendar token configured; generated RFC 5545 .ics reminder."
                .to_string(),
        })
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::EnvOrMemorySecretStore;
    use crate::models::{
        Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
        NewSpeakerInput,
    };
    use chrono::TimeZone;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn test_service() -> (TempDir, VhService) {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("archive.sqlite");
        let cfg_dir = dir.path().join("config");
        let svc = VhService::open(&db_path, &cfg_dir)
            .expect("open service")
            .with_secret_store(Arc::new(EnvOrMemorySecretStore::in_memory_only()));
        (dir, svc)
    }

    fn sample_meeting_input(
        workspace_id: &str,
        title: &str,
        folder: Option<&str>,
        tags: Vec<&str>,
        duration_ms: i64,
        recorded_at: DateTime<Utc>,
        speakers: Vec<NewSpeakerInput>,
        blocks: Vec<NewBlockInput>,
    ) -> NewCaptureInput {
        NewCaptureInput {
            workspace_id: workspace_id.to_string(),
            title: title.to_string(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Meetings),
            sub_area: Some("Work".to_string()),
            folder: folder.map(String::from),
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "PipeWire".to_string(),
            asr_model: "cohere-transcribe-2.0".to_string(),
            duration_ms,
            waveform_peaks_20hz: vec![],
            tags: tags.into_iter().map(String::from).collect(),
            speakers,
            blocks,
            suggested_destination: None,
            recorded_at: Some(recorded_at.to_rfc3339_opts(SecondsFormat::Secs, true)),
        }
    }

    #[test]
    fn config_persistence_preserves_sibling_extra_json_keys() {
        let (_dir, svc) = test_service();

        // Seed an unrelated sibling key inside app_settings.extra_json
        {
            let conn = svc.lock_conn().expect("lock");
            conn.execute(
                "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
                params![r#"{"unrelated_feature":{"enabled":true,"count":7}}"#],
            )
            .expect("seed sibling extra_json");
        }

        // Default config loads cleanly when key is not present yet
        let defaults = svc.get_ritual_review_config().expect("default config");
        assert_eq!(defaults.review_days, vec!["Mon", "Fri"]);
        assert!(defaults.morning_braindump_enabled);
        assert_eq!(defaults.morning_braindump_time, "07:30");
        assert!(defaults.evening_shutdown_enabled);
        assert_eq!(defaults.evening_shutdown_time, "17:30");
        assert!(defaults.private_coaching_enabled);
        assert!(defaults.private_tone_mirror_enabled);
        assert!(!defaults.auto_push_deadlines_to_calendar);

        let updated = RitualAndReviewConfig {
            review_days: vec!["Mon".into(), "Wed".into(), "Fri".into()],
            morning_braindump_enabled: true,
            morning_braindump_time: "08:00".into(),
            evening_shutdown_enabled: false,
            evening_shutdown_time: "18:15".into(),
            private_coaching_enabled: true,
            private_tone_mirror_enabled: false,
            auto_push_deadlines_to_calendar: true,
        };

        let saved = svc
            .update_ritual_review_config(updated.clone())
            .expect("update config");
        assert_eq!(saved, updated);

        let reloaded = svc.get_ritual_review_config().expect("reload config");
        assert_eq!(reloaded, updated);

        // Verify sibling extra_json key was preserved intact
        let raw_extra: String = svc
            .lock_conn()
            .expect("lock")
            .query_row(
                "SELECT extra_json FROM app_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .expect("query extra_json");
        let parsed: Value = serde_json::from_str(&raw_extra).expect("parse extra_json");
        assert_eq!(parsed["unrelated_feature"]["enabled"], json!(true));
        assert_eq!(parsed["unrelated_feature"]["count"], json!(7));
        assert_eq!(
            parsed[EXTRA_JSON_RITUAL_KEY]["autoPushDeadlinesToCalendar"],
            json!(true)
        );
    }

    #[test]
    fn filler_word_and_hedging_analysis_de_and_en() {
        let blocks = vec![
            (
                "cap-1".to_string(),
                "Weekly Sync".to_string(),
                12_000,
                "Ähm, also wir haben das quasi eigentlich schon fertig, halt irgendwie im Branch. Muss ich mir noch ansehen.".to_string(),
            ),
            (
                "cap-2".to_string(),
                "Architecture Review".to_string(),
                45_000,
                "Basically we actually kind of shipped it, sort of literally yesterday, but I need to look into the benchmarks, not sure right now.".to_string(),
            ),
        ];

        let report = analyze_filler_words_for_self_blocks(&blocks);

        // DE fillers: ähm(1), also(1), quasi(1), eigentlich(1), halt(1), irgendwie(1) = 6
        // EN fillers: basically(1), actually(1), kind of(1), sort of(1), literally(1) = 5
        assert_eq!(report.total_filler_count, 11);
        assert!(report.total_spoken_words >= 35);
        assert!(report.filler_rate_per_100_words_tenths > 200);
        // Hedging phrases: "muss ich mir noch ansehen", "i need to look into", "not sure right now"
        assert_eq!(report.hedging_phrase_count, 3);

        let filler_words: HashSet<&str> =
            report.top_fillers.iter().map(|h| h.word.as_str()).collect();
        assert!(filler_words.contains("ähm"));
        assert!(filler_words.contains("quasi"));
        assert!(filler_words.contains("kind of"));
        assert!(filler_words.contains("sort of"));
        assert!(filler_words.contains("basically"));

        let aehm = report
            .top_fillers
            .iter()
            .find(|h| h.word == "ähm")
            .expect("ähm hit");
        assert_eq!(aehm.example_capture_id, "cap-1");
        assert_eq!(aehm.source_ms, 12_000);
    }

    #[test]
    fn prep_contradiction_detected_when_prior_meeting_covered_topic() {
        let (_dir, svc) = test_service();
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 15, 0, 0).unwrap();
        let ws = svc.create_workspace("Work", now).expect("ws");

        let prior_cap = svc
            .create_capture(
                sample_meeting_input(
                    &ws.id,
                    "Billing Migration Kickoff",
                    Some("Billing"),
                    vec!["billing"],
                    1_200_000,
                    now - Duration::days(4),
                    vec![
                        NewSpeakerInput {
                            slot_id: "self".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(400_000),
                        },
                        NewSpeakerInput {
                            slot_id: "lisa".into(),
                            name: "Lisa".into(),
                            is_self: false,
                            color_var: "--spk-2".into(),
                            talk_ms: Some(800_000),
                        },
                    ],
                    vec![NewBlockInput {
                        start_ms: 5_000,
                        end_ms: 15_000,
                        speaker_slot_id: Some("lisa".into()),
                        text: "Wir haben das Stripe Pricing Modell und die Migration besprochen."
                            .into(),
                    }],
                ),
                now - Duration::days(4),
            )
            .expect("prior capture");

        let current_cap = svc
            .create_capture(
                sample_meeting_input(
                    &ws.id,
                    "Client Follow-up",
                    Some("Billing"),
                    vec!["billing"],
                    900_000,
                    now - Duration::days(1),
                    vec![
                        NewSpeakerInput {
                            slot_id: "self".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(300_000),
                        },
                        NewSpeakerInput {
                            slot_id: "client".into(),
                            name: "Kunde".into(),
                            is_self: false,
                            color_var: "--spk-2".into(),
                            talk_ms: Some(600_000),
                        },
                    ],
                    vec![NewBlockInput {
                        start_ms: 32_000,
                        end_ms: 42_000,
                        speaker_slot_id: Some("self".into()),
                        text: "Zum Stripe Pricing muss ich mir noch ansehen, was wir da festgelegt haben."
                            .into(),
                    }],
                ),
                now - Duration::days(1),
            )
            .expect("current capture");

        let review = svc
            .get_weekly_review(&ws.id, 7, now)
            .expect("weekly review");
        assert_eq!(review.prep_contradictions.len(), 1);
        let hint = &review.prep_contradictions[0];
        assert_eq!(hint.capture_id, current_cap.id);
        assert_eq!(hint.prior_capture_id, prior_cap.id);
        assert_eq!(hint.source_ms, 32_000);
        assert!(hint
            .spoken_phrase
            .to_lowercase()
            .contains("muss ich mir noch ansehen"));
        assert!(
            hint.shared_topic.eq_ignore_ascii_case("stripe")
                || hint.shared_topic.eq_ignore_ascii_case("pricing")
                || hint.shared_topic.eq_ignore_ascii_case("billing")
        );
    }

    #[test]
    fn weekly_review_computes_low_participation_tone_and_zero_outcome_metrics() {
        let (_dir, svc) = test_service();
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 16, 0, 0).unwrap();
        let ws = svc.create_workspace("Work", now).expect("ws");

        // Meeting 1: Low participation (0 self blocks, 10 min duration), high friction, zero outcome
        let cap_low = svc
            .create_capture(
                sample_meeting_input(
                    &ws.id,
                    "Vendor Escalation Call",
                    Some("Platform"),
                    vec!["infra"],
                    600_000,
                    now - Duration::days(2),
                    vec![
                        NewSpeakerInput {
                            slot_id: "self".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(10_000), // 1.6% talk share
                        },
                        NewSpeakerInput {
                            slot_id: "other".into(),
                            name: "Alex".into(),
                            is_self: false,
                            color_var: "--spk-2".into(),
                            talk_ms: Some(590_000),
                        },
                    ],
                    vec![NewBlockInput {
                        start_ms: 1_000,
                        end_ms: 15_000,
                        speaker_slot_id: Some("other".into()),
                        text: "Das ist ein kritischer Blocker, wir sind massiv im Verzug und die Eskalation läuft, ähm quasi halt.".into(),
                    }],
                ),
                now - Duration::days(2),
            )
            .expect("cap_low");

        // Meeting 2: Active participation, constructive tone, with a resolved commitment
        let cap_good = svc
            .create_capture(
                sample_meeting_input(
                    &ws.id,
                    "Sprint Demo & Release",
                    Some("Platform"),
                    vec!["infra"],
                    1_800_000,
                    now - Duration::days(1),
                    vec![
                        NewSpeakerInput {
                            slot_id: "self".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(900_000),
                        },
                        NewSpeakerInput {
                            slot_id: "other".into(),
                            name: "Sara".into(),
                            is_self: false,
                            color_var: "--spk-2".into(),
                            talk_ms: Some(900_000),
                        },
                    ],
                    vec![
                        NewBlockInput {
                            start_ms: 2_000,
                            end_ms: 10_000,
                            speaker_slot_id: Some("self".into()),
                            text: "Super, das Feature ist abgeschlossen und gelöst. Wir sind uns einverstanden.".into(),
                        },
                        NewBlockInput {
                            start_ms: 11_000,
                            end_ms: 20_000,
                            speaker_slot_id: Some("other".into()),
                            text: "Great work, agreed and shipped on time.".into(),
                        },
                    ],
                ),
                now - Duration::days(1),
            )
            .expect("cap_good");

        let cmt = svc
            .upsert_commitment(
                UpsertCommitmentInput {
                    workspace_id: ws.id.clone(),
                    capture_id: Some(cap_good.id.clone()),
                    project_id: None,
                    person_id: None,
                    direction: Some("i_owe".into()),
                    text: "Publish release notes".into(),
                    owner_name: Some("You".into()),
                    evidence_quote: None,
                    source_ms: Some(5_000),
                    deadline_at: None,
                    due_hint: Some("heute".into()),
                },
                now - Duration::days(1),
            )
            .expect("create commitment");

        svc.update_commitment_status(&cmt.id, "done", None, now - Duration::hours(2))
            .expect("mark done");

        let review = svc
            .get_weekly_review(&ws.id, 7, now)
            .expect("weekly review");

        assert_eq!(review.total_meetings, 2);
        assert_eq!(review.total_meeting_ms, 2_400_000);
        assert_eq!(review.zero_outcome_meetings_count, 1);
        assert_eq!(review.follow_up_resolved_count, 1);
        assert_eq!(review.low_participation_meetings.len(), 1);
        assert_eq!(review.low_participation_meetings[0].capture_id, cap_low.id);
        assert!(review.low_participation_meetings[0].self_talk_percent < 5);

        // Verify filler analysis ran ONLY on self blocks (Alex's "ähm quasi halt" must be ignored!)
        assert_eq!(review.filler_report.total_filler_count, 0);

        // Verify tone mirror counts
        assert_eq!(review.high_friction_count, 1);
        assert_eq!(review.constructive_count, 1);
        assert_eq!(review.tone_items.len(), 2);

        // Recurring topics across both meetings
        assert!(review
            .recurring_topics
            .iter()
            .any(|t| t == "Platform" || t == "infra"));
    }

    #[test]
    fn morning_braindump_and_evening_shutdown_create_commitments_with_de_en_deadlines() {
        let (_dir, svc) = test_service();
        // Saturday 2026-12-26 08:00 UTC -> morgen = 2026-12-27, Donnerstag = 2026-12-31, Friday = 2027-01-01
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 8, 0, 0).unwrap();
        let ws = svc.create_workspace("Personal", now).expect("ws");

        let morning = svc
            .submit_ritual_dump(
                &ws.id,
                "morning_braindump",
                "- Angebot an Lisa bis Donnerstag schicken\n- ok\n- Send updated roadmap by tomorrow\n",
                None,
                now,
            )
            .expect("submit morning braindump");

        assert_eq!(morning.entry.kind, "morning_braindump");
        assert_eq!(morning.entry.extracted_commitment_count, 2);
        assert_eq!(morning.created_commitments.len(), 2);
        assert_eq!(morning.created_commitments[0].direction, "i_owe");
        assert_eq!(
            morning.created_commitments[0].deadline_at.as_deref(),
            Some("2026-12-31T17:00:00Z")
        );
        assert_eq!(
            morning.created_commitments[1].deadline_at.as_deref(),
            Some("2026-12-27T17:00:00Z")
        );

        let evening = svc
            .submit_ritual_dump(
                &ws.id,
                "evening_shutdown",
                "PR #88 reviewen bis Freitag. Ja. Rechnung in 3 Tagen prüfen.",
                None,
                now + Duration::hours(9),
            )
            .expect("submit evening shutdown");

        assert_eq!(evening.entry.kind, "evening_shutdown");
        assert_eq!(evening.created_commitments.len(), 2);
        assert_eq!(
            evening.created_commitments[0].deadline_at.as_deref(),
            Some("2027-01-01T17:00:00Z")
        );
        assert_eq!(
            evening.created_commitments[1].deadline_at.as_deref(),
            Some("2026-12-29T17:00:00Z")
        );

        let entries = svc.list_ritual_entries(&ws.id, 10).expect("list entries");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, "evening_shutdown");
        assert_eq!(entries[1].kind, "morning_braindump");
    }

    async fn spawn_mock_google_calendar_server(
    ) -> (String, Arc<Mutex<Vec<(String, String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let recorded: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_clone = Arc::clone(&recorded);

        tokio::spawn(async move {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let recorded_req = Arc::clone(&recorded_clone);
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut content_len: usize = 0;

                    loop {
                        let Ok(n) = stream.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let headers_str = String::from_utf8_lossy(&buf[..pos]);
                                for line in headers_str.lines() {
                                    let lower_line = line.to_ascii_lowercase();
                                    if let Some(val) = lower_line.strip_prefix("content-length:") {
                                        content_len = val.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                        if let Some(end) = header_end {
                            if buf.len() >= end + content_len {
                                break;
                            }
                        }
                    }

                    let end = header_end.unwrap_or(buf.len());
                    let head = String::from_utf8_lossy(&buf[..end]).to_string();
                    let body = String::from_utf8_lossy(&buf[end..]).to_string();
                    let first_line = head.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("").to_string();

                    recorded_req
                        .lock()
                        .expect("lock recorded")
                        .push((method, path, body));

                    let resp_body = r#"{"id":"gcal-evt-42","htmlLink":"https://calendar.google.com/event?eid=42"}"#;
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.flush().await;
                });
            }
        });

        (format!("http://{addr}"), recorded)
    }

    #[tokio::test]
    async fn calendar_push_google_post_then_put_and_offline_ics_fallback() {
        let (_dir, svc) = test_service();
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 12, 0, 0).unwrap();
        let ws = svc.create_workspace("Work", now).expect("ws");

        let cmt = svc
            .upsert_commitment(
                UpsertCommitmentInput {
                    workspace_id: ws.id.clone(),
                    capture_id: None,
                    project_id: None,
                    person_id: None,
                    direction: Some("i_owe".into()),
                    text: "Send architecture spec to Dana".into(),
                    owner_name: Some("You".into()),
                    evidence_quote: Some("I will send the spec tomorrow".into()),
                    source_ms: Some(0),
                    deadline_at: Some("2026-12-28T10:00:00Z".into()),
                    due_hint: None,
                },
                now,
            )
            .expect("commitment");

        // 1. Offline fallback when no OAuth token is stored -> generates valid RFC 5545 .ics
        let ics_res = svc
            .push_commitment_to_calendar(&cmt.id, None, None, now)
            .await
            .expect("ics fallback push");
        assert_eq!(ics_res.provider, "ics_export");
        assert!(ics_res.event_url.is_none());
        let ics = ics_res.ics_content.as_deref().expect("ics content");
        assert!(ics.contains("BEGIN:VCALENDAR"));
        assert!(ics.contains("BEGIN:VEVENT"));
        assert!(ics.contains("SUMMARY:[VH] Send architecture spec to Dana"));
        assert!(ics.contains("DTSTART:20261228T100000Z"));
        assert!(ics.contains("DTEND:20261228T101500Z"));
        assert!(ics.contains("BEGIN:VALARM"));
        assert!(ics.contains("TRIGGER:-PT10M"));
        assert!(ics.contains("END:VCALENDAR"));

        // 2. Store Google Calendar OAuth token and push to loopback mock HTTP server
        let (base_url, recorded) = spawn_mock_google_calendar_server().await;
        svc.secret_store()
            .set_secret(GOOGLE_CALENDAR_TOKEN_SECRET, "test-gcal-token")
            .expect("set google token");

        let first_push = svc
            .push_commitment_to_calendar(&cmt.id, Some("google_calendar"), Some(&base_url), now)
            .await
            .expect("first google push");
        assert_eq!(first_push.provider, "google_calendar");
        assert_eq!(first_push.external_event_id, "gcal-evt-42");
        assert_eq!(
            first_push.event_url.as_deref(),
            Some("https://calendar.google.com/event?eid=42")
        );
        assert!(first_push.ics_content.is_none());

        // 3. Second push for the same commitment updates via PUT instead of duplicating via POST
        let second_push = svc
            .push_commitment_to_calendar(&cmt.id, Some("google_calendar"), Some(&base_url), now)
            .await
            .expect("second google push");
        assert_eq!(second_push.provider, "google_calendar");
        assert_eq!(second_push.external_event_id, "gcal-evt-42");

        let calls = recorded.lock().expect("lock calls");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, "POST");
        assert_eq!(calls[0].1, "/calendar/v3/calendars/primary/events");
        assert!(calls[0].2.contains("[VH] Send architecture spec to Dana"));
        assert_eq!(calls[1].0, "PUT");
        assert_eq!(
            calls[1].1,
            "/calendar/v3/calendars/primary/events/gcal-evt-42"
        );
    }
}
