//! Unified Persons (Lightweight CRM) <-> Projects (Topic Clusters) <-> Notes Hub,
//! Bidirectional Commitment Ledger, Deterministic DE/EN Deadline Resolver,
//! Objective Meeting ROI Analytics, Daily Scrub / Pre-Call Briefs, and
//! Private-Note-Firewalled Client-Facing Recaps (Voice Harness v1.4/v1.5).

use chrono::{DateTime, Datelike, Duration, NaiveDate, SecondsFormat, Utc, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::service::VhService;

// ============================================================================
// Domain Models
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonHubSummary {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub email: Option<String>,
    pub role_or_org: String,
    pub notes: String,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub meeting_count: usize,
    pub total_meeting_ms: i64,
    pub open_i_owe_count: usize,
    pub open_they_owe_count: usize,
    pub deferred_count: usize,
    pub capture_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHubSummary {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub description: String,
    pub status: String,
    pub rolling_brief: String,
    pub updated_at: String,
    pub meeting_count: usize,
    pub total_meeting_ms: i64,
    pub open_i_owe_count: usize,
    pub open_they_owe_count: usize,
    pub overdue_count: usize,
    pub deferred_total: i64,
    pub recurring_topics: Vec<String>,
    /// Objective structural signal only (never subjective sentiment/vibe scoring).
    pub async_candidate_notice: Option<String>,
    pub capture_ids: Vec<String>,
    pub person_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitmentItem {
    pub id: String,
    pub workspace_id: String,
    pub capture_id: Option<String>,
    pub capture_title: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub person_id: Option<String>,
    pub person_name: Option<String>,
    pub direction: String, // "i_owe" | "they_owe" | "mutual"
    pub text: String,
    pub owner_name: String,
    pub evidence_quote: String,
    pub source_ms: i64,
    pub deadline_at: Option<String>,
    pub status: String, // "open" | "done" | "deferred" | "cancelled" | "resolved_in_call"
    pub times_deferred: i64,
    pub confirmed: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertCommitmentInput {
    pub workspace_id: String,
    pub capture_id: Option<String>,
    pub project_id: Option<String>,
    pub person_id: Option<String>,
    pub direction: Option<String>,
    pub text: String,
    pub owner_name: Option<String>,
    pub evidence_quote: Option<String>,
    pub source_ms: Option<i64>,
    pub deadline_at: Option<String>,
    pub due_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertProjectInput {
    pub workspace_id: String,
    pub name: String,
    pub description: Option<String>,
    pub status: Option<String>,
    pub rolling_brief: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertPersonInput {
    pub workspace_id: String,
    pub name: String,
    pub email: Option<String>,
    pub role_or_org: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreCallBrief {
    pub calendar_event_id: String,
    pub event_title: String,
    pub starts_at: String,
    pub time_label: String,
    pub attendees: Vec<String>,
    pub last_meeting_capture_id: Option<String>,
    pub last_meeting_title: Option<String>,
    pub last_meeting_summary: Option<String>,
    pub i_owe_items: Vec<CommitmentItem>,
    pub they_owe_items: Vec<CommitmentItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyScrubRecapItem {
    pub capture_id: String,
    pub title: String,
    pub recorded_at: String,
    pub duration_ms: i64,
    pub open_commitment_count: usize,
    pub summary_excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyScrubSnapshot {
    pub workspace_id: String,
    pub generated_at: String,
    pub due_today_or_overdue: Vec<CommitmentItem>,
    pub recently_deferred: Vec<CommitmentItem>,
    pub yesterday_recaps: Vec<DailyScrubRecapItem>,
    pub pre_call_briefs: Vec<PreCallBrief>,
    pub total_meeting_ms_last_7d: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateNoteRecord {
    pub capture_id: String,
    pub content_md: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientRecapDraft {
    pub capture_id: String,
    pub subject: String,
    pub body_md: String,
    pub excluded_private_notes: bool,
    pub included_commitments_count: usize,
    #[serde(default)]
    pub applied_skill_id: Option<String>,
    #[serde(default)]
    pub applied_skill_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedCaptureExcerpt {
    pub id: String,
    pub title: String,
    pub recorded_at: String,
    pub duration_ms: i64,
    pub summary_excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHubSnapshot {
    pub workspace_id: String,
    pub projects: Vec<ProjectHubSummary>,
    pub persons: Vec<PersonHubSummary>,
    pub commitments: Vec<CommitmentItem>,
    pub daily_scrub: DailyScrubSnapshot,
}

// ============================================================================
// Deterministic DE/EN Relative Deadline Resolver (Zero LLM Date Arithmetic!)
// ============================================================================

fn parse_weekday_token(lower: &str) -> Option<Weekday> {
    if lower.contains("montag") || lower.contains("monday") {
        Some(Weekday::Mon)
    } else if lower.contains("dienstag") || lower.contains("tuesday") {
        Some(Weekday::Tue)
    } else if lower.contains("mittwoch") || lower.contains("wednesday") {
        Some(Weekday::Wed)
    } else if lower.contains("donnerstag") || lower.contains("thursday") {
        Some(Weekday::Thu)
    } else if lower.contains("freitag") || lower.contains("friday") {
        Some(Weekday::Fri)
    } else if lower.contains("samstag") || lower.contains("saturday") {
        Some(Weekday::Sat)
    } else if lower.contains("sonntag") || lower.contains("sunday") {
        Some(Weekday::Sun)
    } else {
        None
    }
}

/// Resolves natural German or English deadline hints (`"bis Donnerstag"`, `"morgen"`,
/// `"in 3 Tagen"`, `"next Friday"`, `"2026-12-30"`) deterministically against `reference`.
pub fn resolve_due_hint_to_iso(raw_hint: &str, reference: DateTime<Utc>) -> Option<String> {
    let trimmed = raw_hint.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. Direct RFC3339 or YYYY-MM-DD
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Secs, true));
    }
    if let Ok(nd) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let dt = nd.and_hms_opt(17, 0, 0)?.and_utc();
        return Some(dt.to_rfc3339_opts(SecondsFormat::Secs, true));
    }
    // German DD.MM.YYYY
    if let Ok(nd) = NaiveDate::parse_from_str(trimmed, "%d.%m.%Y") {
        let dt = nd.and_hms_opt(17, 0, 0)?.and_utc();
        return Some(dt.to_rfc3339_opts(SecondsFormat::Secs, true));
    }

    let lower = trimmed.to_lowercase();
    let ref_date = reference.date_naive();

    let target_date: Option<NaiveDate> = if lower.contains("übermorgen")
        || lower.contains("uebermorgen")
        || lower.contains("day after tomorrow")
    {
        Some(ref_date + Duration::days(2))
    } else if lower.contains("morgen") || lower.contains("tomorrow") {
        Some(ref_date + Duration::days(1))
    } else if lower.contains("heute") || lower.contains("today") || lower.contains("eod") {
        Some(ref_date)
    } else if lower.contains("ende der woche")
        || lower.contains("end of week")
        || lower.contains("eow")
    {
        let cur = ref_date.weekday().num_days_from_monday() as i64;
        let fri = Weekday::Fri.num_days_from_monday() as i64;
        let delta = if fri >= cur { fri - cur } else { 7 - (cur - fri) };
        Some(ref_date + Duration::days(delta))
    } else if lower.contains("nächste woche")
        || lower.contains("naechste woche")
        || lower.contains("next week")
    {
        Some(ref_date + Duration::days(7))
    } else if let Some(days) = extract_in_n_days(&lower) {
        Some(ref_date + Duration::days(days))
    } else if let Some(wd) = parse_weekday_token(&lower) {
        let cur = ref_date.weekday().num_days_from_monday() as i64;
        let tgt = wd.num_days_from_monday() as i64;
        let mut delta = (tgt - cur + 7) % 7;
        if delta == 0 || lower.contains("nächste") || lower.contains("naechste") || lower.contains("next ") {
            if delta == 0 {
                delta = 7;
            }
        }
        Some(ref_date + Duration::days(delta))
    } else {
        None
    };

    target_date.and_then(|d| {
        d.and_hms_opt(17, 0, 0)
            .map(|ndt| ndt.and_utc().to_rfc3339_opts(SecondsFormat::Secs, true))
    })
}

fn extract_in_n_days(lower: &str) -> Option<i64> {
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    for i in 0..tokens.len() {
        if tokens[i] == "in" && i + 2 < tokens.len() {
            if let Ok(n) = tokens[i + 1].parse::<i64>() {
                let unit = tokens[i + 2].trim_end_matches(|c: char| !c.is_alphabetic());
                if unit.starts_with("tag") || unit.starts_with("day") {
                    return Some(n.clamp(1, 365));
                }
                if unit.starts_with("woch") || unit.starts_with("week") {
                    return Some((n * 7).clamp(1, 365));
                }
            }
        }
    }
    None
}

fn is_anonymous_speaker_name(name: &str) -> bool {
    let trimmed = name.trim().to_lowercase();
    trimmed.is_empty()
        || trimmed == "you"
        || trimmed == "me"
        || trimmed == "self"
        || trimmed == "remote speaker"
        || trimmed.starts_with("speaker ")
}

fn normalize_person_match_key(raw: &str) -> String {
    // Strips `<email@domain>` suffix for clean name matching
    raw.split('<')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_lowercase()
}

fn extract_email_from_attendee(raw: &str) -> Option<String> {
    if let (Some(a), Some(b)) = (raw.find('<'), raw.find('>')) {
        if b > a + 1 {
            let mail = raw[a + 1..b].trim();
            if mail.contains('@') {
                return Some(mail.to_lowercase());
            }
        }
    }
    let trimmed = raw.trim();
    if trimmed.contains('@') && !trimmed.contains(' ') {
        Some(trimmed.to_lowercase())
    } else {
        None
    }
}

fn clean_attendee_display_name(raw: &str) -> String {
    let base = raw.split('<').next().unwrap_or(raw).trim();
    if !base.is_empty() {
        base.to_string()
    } else {
        raw.trim().to_string()
    }
}

fn validate_direction(raw: Option<&str>) -> VhResult<String> {
    let val = raw.unwrap_or("i_owe").trim().to_lowercase();
    match val.as_str() {
        "i_owe" | "they_owe" | "mutual" => Ok(val),
        other => Err(VhError::Validation(format!(
            "Invalid commitment direction '{other}'; expected 'i_owe', 'they_owe', or 'mutual'"
        ))),
    }
}

fn validate_commitment_status(raw: &str) -> VhResult<String> {
    let val = raw.trim().to_lowercase();
    match val.as_str() {
        "open" | "done" | "deferred" | "cancelled" | "resolved_in_call" => Ok(val),
        other => Err(VhError::Validation(format!(
            "Invalid commitment status '{other}'"
        ))),
    }
}

// ============================================================================
// Auto-Hydration (Links Existing Speakers, Folders & Tasks into Unified DB)
// ============================================================================

fn hydrate_workspace_hub_in_conn(
    conn: &Connection,
    workspace_id: &str,
    now_iso: &str,
) -> VhResult<()> {
    // 1. Hydrate Persons from non-self named speakers across workspace captures
    let mut existing_persons: HashMap<String, (String, String)> = HashMap::new();
    {
        let mut p_stmt = conn.prepare(
            "SELECT id, name, last_seen_at FROM persons WHERE workspace_id = ?1",
        )?;
        let rows = p_stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (id, name, last_seen_at) = row?;
            existing_persons.insert(name.to_lowercase(), (id, last_seen_at));
        }
    }
    let mut existing_cap_persons: HashSet<(String, String)> = HashSet::new();
    {
        let mut cp_stmt = conn.prepare(
            "SELECT cp.capture_id, cp.person_id
             FROM capture_persons cp
             JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = cp_stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            existing_cap_persons.insert(row?);
        }
    }

    let mut spk_stmt = conn.prepare(
        "SELECT s.name, c.id, c.recorded_at
         FROM speakers s
         JOIN captures c ON c.id = s.capture_id
         WHERE c.workspace_id = ?1 AND s.is_self = 0",
    )?;
    let spk_rows: Vec<(String, String, String)> = spk_stmt
        .query_map(params![workspace_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;

    for (name, cap_id, rec_at) in spk_rows {
        if is_anonymous_speaker_name(&name) {
            continue;
        }
        let clean = name.trim();
        let key = clean.to_lowercase();
        let person_id = if let Some((id, last_seen)) = existing_persons.get_mut(&key) {
            if rec_at > *last_seen {
                conn.execute(
                    "UPDATE persons SET last_seen_at = ?1 WHERE id = ?2",
                    params![rec_at, id.as_str()],
                )?;
                *last_seen = rec_at;
            }
            id.clone()
        } else {
            let id = format!("per-{}", Uuid::new_v4());
            conn.execute(
                "INSERT OR IGNORE INTO persons (id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at, created_at)
                 VALUES (?1, ?2, ?3, NULL, '', '', ?4, ?4, ?5)",
                params![id, workspace_id, clean, rec_at, now_iso],
            )?;
            let actual_id: String = conn.query_row(
                "SELECT id FROM persons WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                params![workspace_id, clean],
                |r| r.get(0),
            )?;
            existing_persons.insert(key, (actual_id.clone(), rec_at));
            actual_id
        };
        if existing_cap_persons.insert((cap_id.clone(), person_id.clone())) {
            conn.execute(
                "INSERT OR IGNORE INTO capture_persons (capture_id, person_id) VALUES (?1, ?2)",
                params![cap_id, person_id],
            )?;
        }
    }

    // 2. Hydrate Projects (Topic Clusters) from capture folders and project_tracks
    let mut existing_projects: HashMap<String, String> = HashMap::new();
    {
        let mut pr_stmt =
            conn.prepare("SELECT id, name FROM projects WHERE workspace_id = ?1")?;
        let rows = pr_stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, name) = row?;
            existing_projects.insert(name.to_lowercase(), id);
        }
    }
    let mut existing_cap_projects: HashSet<(String, String)> = HashSet::new();
    {
        let mut cpr_stmt = conn.prepare(
            "SELECT cp.capture_id, cp.project_id
             FROM capture_projects cp
             JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = cpr_stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            existing_cap_projects.insert(row?);
        }
    }

    let mut fld_stmt = conn.prepare(
        "SELECT id, folder, recorded_at FROM captures
         WHERE workspace_id = ?1 AND folder IS NOT NULL AND TRIM(folder) != ''",
    )?;
    let fld_rows: Vec<(String, String, String)> = fld_stmt
        .query_map(params![workspace_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;

    for (cap_id, folder, rec_at) in fld_rows {
        let proj_name = folder.trim();
        let key = proj_name.to_lowercase();
        let proj_id = if let Some(id) = existing_projects.get(&key) {
            id.clone()
        } else {
            let id = format!("prj-{}", Uuid::new_v4());
            conn.execute(
                "INSERT OR IGNORE INTO projects (id, workspace_id, name, description, status, rolling_brief, created_at, updated_at)
                 VALUES (?1, ?2, ?3, '', 'active', '', ?4, ?4)",
                params![id, workspace_id, proj_name, rec_at],
            )?;
            let actual_id: String = conn.query_row(
                "SELECT id FROM projects WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                params![workspace_id, proj_name],
                |r| r.get(0),
            )?;
            existing_projects.insert(key, actual_id.clone());
            actual_id
        };
        if existing_cap_projects.insert((cap_id.clone(), proj_id.clone())) {
            conn.execute(
                "INSERT OR IGNORE INTO capture_projects (capture_id, project_id) VALUES (?1, ?2)",
                params![cap_id, proj_id],
            )?;
        }
    }

    // 3. Seed commitments from existing tasks table if commitments is empty for that task
    let existing_comm_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM commitments WHERE workspace_id = ?1",
        params![workspace_id],
        |r| r.get(0),
    )?;
    if existing_comm_count == 0 {
        let mut t_stmt = conn.prepare(
            "SELECT t.id, t.capture_id, t.source_ms, t.text, t.owner, t.done, t.created_at, c.recorded_at
             FROM tasks t
             JOIN captures c ON c.id = t.capture_id
             WHERE t.workspace_id = ?1",
        )?;
        let task_rows: Vec<(String, String, i64, String, Option<String>, bool, String, String)> =
            t_stmt
                .query_map(params![workspace_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get::<_, i64>(5)? != 0,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                })?
                .collect::<Result<_, _>>()?;

        for (tid, cap_id, source_ms, text, owner_opt, done, created_at, rec_at) in task_rows {
            let owner = owner_opt.unwrap_or_default().trim().to_string();
            let direction = if owner.is_empty()
                || owner.eq_ignore_ascii_case("you")
                || owner.eq_ignore_ascii_case("me")
            {
                "i_owe"
            } else {
                "they_owe"
            };
            let ref_dt = DateTime::parse_from_rfc3339(&rec_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let deadline_at = resolve_due_hint_to_iso(&text, ref_dt);
            let proj_id: Option<String> = conn
                .query_row(
                    "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                    params![cap_id],
                    |r| r.get(0),
                )
                .optional()?;
            let person_id: Option<String> = if !owner.is_empty() && direction == "they_owe" {
                conn.query_row(
                    "SELECT id FROM persons WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                    params![workspace_id, owner],
                    |r| r.get(0),
                )
                .optional()?
            } else {
                conn.query_row(
                    "SELECT person_id FROM capture_persons WHERE capture_id = ?1 LIMIT 1",
                    params![cap_id],
                    |r| r.get(0),
                )
                .optional()?
            };
            let status = if done { "done" } else { "open" };
            let cid = format!("cmt-{tid}");
            conn.execute(
                "INSERT OR IGNORE INTO commitments
                 (id, workspace_id, capture_id, project_id, person_id, direction, text, owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred, confirmed, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', ?9, ?10, ?11, 0, 1, ?12, ?12)",
                params![
                    cid,
                    workspace_id,
                    cap_id,
                    proj_id,
                    person_id,
                    direction,
                    text,
                    owner,
                    source_ms,
                    deadline_at,
                    status,
                    created_at
                ],
            )?;
        }
    }

    Ok(())
}

// ============================================================================
// VhService Hub Operations
// ============================================================================

impl VhService {
    pub fn upsert_person(
        &self,
        input: UpsertPersonInput,
        now: DateTime<Utc>,
    ) -> VhResult<PersonHubSummary> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(VhError::Validation("Person name cannot be empty".into()));
        }
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let person_id = {
            let conn = self.lock_conn()?;
            let existing: Option<String> = conn
                .query_row(
                    "SELECT id FROM persons WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                    params![input.workspace_id, name],
                    |r| r.get(0),
                )
                .optional()?;
            match existing {
                Some(id) => {
                    conn.execute(
                        "UPDATE persons
                         SET email = COALESCE(?1, email),
                             role_or_org = COALESCE(?2, role_or_org),
                             notes = COALESCE(?3, notes)
                         WHERE id = ?4",
                        params![
                            input.email.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                            input.role_or_org.as_deref().map(str::trim),
                            input.notes.as_deref(),
                            id
                        ],
                    )?;
                    id
                }
                None => {
                    let id = format!("per-{}", Uuid::new_v4());
                    conn.execute(
                        "INSERT INTO persons (id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?7)",
                        params![
                            id,
                            input.workspace_id,
                            name,
                            input.email.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                            input.role_or_org.as_deref().unwrap_or("").trim(),
                            input.notes.as_deref().unwrap_or(""),
                            now_iso
                        ],
                    )?;
                    id
                }
            }
        };
        let hub = self.get_workspace_hub(&input.workspace_id, now)?;
        hub.persons
            .into_iter()
            .find(|p| p.id == person_id)
            .ok_or_else(|| VhError::NotFound(format!("Person '{person_id}' not found")))
    }

    pub fn upsert_project(
        &self,
        input: UpsertProjectInput,
        now: DateTime<Utc>,
    ) -> VhResult<ProjectHubSummary> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(VhError::Validation("Project name cannot be empty".into()));
        }
        let status = input
            .status
            .as_deref()
            .unwrap_or("active")
            .trim()
            .to_lowercase();
        if !matches!(status.as_str(), "active" | "on_hold" | "completed") {
            return Err(VhError::Validation(format!(
                "Invalid project status '{status}'"
            )));
        }
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let proj_id = {
            let conn = self.lock_conn()?;
            let existing: Option<String> = conn
                .query_row(
                    "SELECT id FROM projects WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                    params![input.workspace_id, name],
                    |r| r.get(0),
                )
                .optional()?;
            match existing {
                Some(id) => {
                    conn.execute(
                        "UPDATE projects
                         SET description = COALESCE(?1, description),
                             status = ?2,
                             rolling_brief = COALESCE(?3, rolling_brief),
                             updated_at = ?4
                         WHERE id = ?5",
                        params![
                            input.description.as_deref().map(str::trim),
                            status,
                            input.rolling_brief.as_deref(),
                            now_iso,
                            id
                        ],
                    )?;
                    id
                }
                None => {
                    let id = format!("prj-{}", Uuid::new_v4());
                    conn.execute(
                        "INSERT INTO projects (id, workspace_id, name, description, status, rolling_brief, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                        params![
                            id,
                            input.workspace_id,
                            name,
                            input.description.as_deref().unwrap_or("").trim(),
                            status,
                            input.rolling_brief.as_deref().unwrap_or(""),
                            now_iso
                        ],
                    )?;
                    id
                }
            }
        };
        let hub = self.get_workspace_hub(&input.workspace_id, now)?;
        hub.projects
            .into_iter()
            .find(|p| p.id == proj_id)
            .ok_or_else(|| VhError::NotFound(format!("Project '{proj_id}' not found")))
    }

    pub fn link_capture_to_project(&self, capture_id: &str, project_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR IGNORE INTO capture_projects (capture_id, project_id) VALUES (?1, ?2)",
            params![capture_id, project_id],
        )?;
        Ok(())
    }

    /// Loads compact capture metadata + polish summary or top transcript excerpt
    /// for up to `limit` captures in the given order.
    /// HARD SECURITY INVARIANT: Never reads `capture_private_notes`.
    pub(crate) fn load_linked_capture_excerpts(
        &self,
        capture_ids: &[String],
        limit: usize,
    ) -> VhResult<Vec<LinkedCaptureExcerpt>> {
        let conn = self.lock_conn()?;
        load_linked_capture_excerpts_in_conn(&conn, capture_ids, limit)
    }

    /// Synthesizes and persists a deterministic Markdown Rolling Brief for a project
    /// from its latest 8 linked captures, open commitments, recurring topics, and meeting totals.
    /// HARD SECURITY INVARIANT: Never reads `capture_private_notes`.
    pub fn refresh_project_rolling_brief(
        &self,
        project_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<ProjectHubSummary> {
        let project_id = project_id.trim();
        let workspace_id: String = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT workspace_id FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Project '{project_id}' not found")))?
        };

        let hub = self.get_workspace_hub(&workspace_id, now)?;
        let mut project = hub
            .projects
            .into_iter()
            .find(|p| p.id == project_id)
            .ok_or_else(|| VhError::NotFound(format!("Project '{project_id}' not found")))?;

        let cap_set: HashSet<&str> = project.capture_ids.iter().map(String::as_str).collect();
        let open_commitments: Vec<&CommitmentItem> = hub
            .commitments
            .iter()
            .filter(|cm| {
                cm.status == "open"
                    && (cm.project_id.as_deref() == Some(project.id.as_str())
                        || cm
                            .capture_id
                            .as_deref()
                            .map(|cid| cap_set.contains(cid))
                            .unwrap_or(false))
            })
            .collect();

        let excerpts = self.load_linked_capture_excerpts(&project.capture_ids, 8)?;

        let total_mins = (project.total_meeting_ms / 60_000).max(0);
        let meeting_word = if project.meeting_count == 1 {
            "meeting"
        } else {
            "meetings"
        };

        let mut lines = Vec::new();
        lines.push(format!(
            "Status: {} · {} {meeting_word} ({total_mins}m)",
            project.status, project.meeting_count
        ));

        if !excerpts.is_empty() {
            lines.push(String::new());
            lines.push("Recent updates:".to_string());
            for ex in &excerpts {
                let date_short = ex.recorded_at.get(0..10).unwrap_or(ex.recorded_at.as_str());
                if ex.summary_excerpt.is_empty() {
                    lines.push(format!("- {date_short} · {}", ex.title));
                } else {
                    lines.push(format!(
                        "- {date_short} · {}: {}",
                        ex.title, ex.summary_excerpt
                    ));
                }
            }
        }

        if !open_commitments.is_empty() {
            lines.push(String::new());
            lines.push("Open commitments:".to_string());
            for c in open_commitments.iter().take(12) {
                let dir_label = match c.direction.as_str() {
                    "i_owe" => "I owe",
                    "they_owe" => "They owe",
                    _ => "Mutual",
                };
                let owner_part = if !c.owner_name.trim().is_empty() && c.direction != "i_owe" {
                    format!(" ({})", c.owner_name.trim())
                } else {
                    String::new()
                };
                let due_part = c
                    .deadline_at
                    .as_deref()
                    .and_then(|d| d.get(0..10))
                    .map(|d| format!(" · due {d}"))
                    .unwrap_or_default();
                lines.push(format!("- [{dir_label}{owner_part}] {}{due_part}", c.text));
            }
        }

        if !project.recurring_topics.is_empty() {
            lines.push(String::new());
            lines.push(format!(
                "Recurring topics: {}",
                project.recurring_topics.join(", ")
            ));
        }

        let rolling_brief = lines.join("\n");
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        {
            let conn = self.lock_conn()?;
            conn.execute(
                "UPDATE projects SET rolling_brief = ?1, updated_at = ?2 WHERE id = ?3",
                params![&rolling_brief, &now_iso, project_id],
            )?;
        }

        project.rolling_brief = rolling_brief;
        project.updated_at = now_iso;
        Ok(project)
    }

    pub fn upsert_commitment(
        &self,
        input: UpsertCommitmentInput,
        now: DateTime<Utc>,
    ) -> VhResult<CommitmentItem> {
        let text = input.text.trim();
        if text.is_empty() {
            return Err(VhError::Validation("Commitment text cannot be empty".into()));
        }
        let direction = validate_direction(input.direction.as_deref())?;
        let deadline_at = input
            .deadline_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| {
                input
                    .due_hint
                    .as_deref()
                    .and_then(|h| resolve_due_hint_to_iso(h, now))
            })
            .or_else(|| resolve_due_hint_to_iso(text, now));

        let id = format!("cmt-{}", Uuid::new_v4());
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        {
            let conn = self.lock_conn()?;
            conn.execute(
                "INSERT INTO commitments
                 (id, workspace_id, capture_id, project_id, person_id, direction, text, owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred, confirmed, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'open', 0, 1, ?12, ?12)",
                params![
                    id,
                    input.workspace_id,
                    input.capture_id,
                    input.project_id,
                    input.person_id,
                    direction,
                    text,
                    input.owner_name.as_deref().unwrap_or("").trim(),
                    input.evidence_quote.as_deref().unwrap_or("").trim(),
                    input.source_ms.unwrap_or(0),
                    deadline_at,
                    now_iso
                ],
            )?;
        }
        self.list_commitments(&input.workspace_id, now)?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| VhError::NotFound(format!("Commitment '{id}' not found")))
    }

    pub fn update_commitment_status(
        &self,
        commitment_id: &str,
        status: &str,
        new_deadline_at: Option<String>,
        now: DateTime<Utc>,
    ) -> VhResult<CommitmentItem> {
        let valid_status = validate_commitment_status(status)?;
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let ws_id: String = {
            let conn = self.lock_conn()?;
            let (ws_id, cur_deferred, cur_deadline): (String, i64, Option<String>) = conn
                .query_row(
                    "SELECT workspace_id, times_deferred, deadline_at FROM commitments WHERE id = ?1",
                    params![commitment_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
                .ok_or_else(|| {
                    VhError::NotFound(format!("Commitment '{commitment_id}' not found"))
                })?;

            let next_deferred = if valid_status == "deferred" {
                cur_deferred + 1
            } else {
                cur_deferred
            };
            let effective_status = if valid_status == "deferred" {
                // Keep deferred items open & tracked so they still surface on the next call!
                "open"
            } else {
                valid_status.as_str()
            };
            let next_deadline = new_deadline_at
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or(cur_deadline);

            conn.execute(
                "UPDATE commitments
                 SET status = ?1, times_deferred = ?2, deadline_at = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![effective_status, next_deferred, next_deadline, now_iso, commitment_id],
            )?;
            ws_id
        };

        self.list_commitments(&ws_id, now)?
            .into_iter()
            .find(|c| c.id == commitment_id)
            .ok_or_else(|| VhError::NotFound(format!("Commitment '{commitment_id}' not found")))
    }

    pub fn list_commitments(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<CommitmentItem>> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let conn = self.lock_conn()?;
        hydrate_workspace_hub_in_conn(&conn, workspace_id, &now_iso)?;
        load_commitments_in_conn(&conn, workspace_id)
    }

    /// Runs the local anti-Gemini-bug commitment extraction on a capture's transcript blocks
    /// (filtering out items resolved later in the same call and deterministically parsing DE/EN deadlines).
    pub fn extract_commitments_locally_for_capture(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<CommitmentItem>> {
        let detail = self.get_capture_detail(capture_id, now)?;
        let ref_dt = DateTime::parse_from_rfc3339(&detail.recorded_at)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now);

        let speaker_map: HashMap<&str, (&str, bool)> = detail
            .speakers
            .iter()
            .map(|s| (s.id.as_str(), (s.name.as_str(), s.is_self)))
            .collect();

        let full_transcript = detail
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        let mut candidates = Vec::new();
        for blk in &detail.blocks {
            let trimmed = blk.text.trim();
            if trimmed.len() < 12 {
                continue;
            }
            let lower = trimmed.to_lowercase();
            let (spk_name, is_self) = blk
                .speaker_id
                .as_deref()
                .and_then(|id| speaker_map.get(id).copied())
                .unwrap_or(("You", true));

            let has_resolved_signal = [
                "schon erledigt",
                "hab ich gerade",
                "habe ich schon",
                "already done",
                "just merged",
                "erledigt sich",
                "brauchen wir doch nicht",
                "never mind",
            ]
            .iter()
            .any(|p| lower.contains(p));

            let has_commitment_signal = [
                "ich schicke",
                "ich sende",
                "ich kümmere mich",
                "ich mache",
                "wir müssen noch",
                "ich werde",
                "schick mir",
                "kannst du bis",
                "i will send",
                "i'll send",
                "i will share",
                "i'll share",
                "i'll follow up",
                "action item",
                "next step",
                "by thursday",
                "by friday",
                "bis donnerstag",
                "bis freitag",
                "bis morgen",
            ]
            .iter()
            .any(|p| lower.contains(p));

            if has_resolved_signal {
                candidates.push(crate::local_llm::ExtractedCommitmentCandidate {
                    rationale: "Resolved during the meeting".into(),
                    speech_act: crate::local_llm::ExtractedSpeechActKind::CompletedUpdate,
                    direction: if is_self { "i_owe".into() } else { "they_owe".into() },
                    text: trimmed.to_string(),
                    owner_hint: Some(spk_name.to_string()),
                    due_hint: None,
                    evidence: trimmed.to_string(),
                    source_ms: blk.start_ms,
                });
            } else if has_commitment_signal {
                candidates.push(crate::local_llm::ExtractedCommitmentCandidate {
                    rationale: "Explicit commitment signal in transcript".into(),
                    speech_act: crate::local_llm::ExtractedSpeechActKind::CommitmentOpen,
                    direction: if is_self { "i_owe".into() } else { "they_owe".into() },
                    text: trimmed.to_string(),
                    owner_hint: Some(spk_name.to_string()),
                    due_hint: Some(trimmed.to_string()),
                    evidence: trimmed.to_string(),
                    source_ms: blk.start_ms,
                });
            }
        }

        let reconciled =
            crate::local_llm::reconcile_commitment_candidates(candidates, &full_transcript);

        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let conn = self.lock_conn()?;
        hydrate_workspace_hub_in_conn(&conn, &detail.workspace_id, &now_iso)?;
        let proj_id: Option<String> = conn
            .query_row(
                "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                params![detail.id],
                |r| r.get(0),
            )
            .optional()?;

        let mut inserted = Vec::new();
        for item in reconciled {
            // Avoid duplicating identical commitment text on same capture
            let dup: i64 = conn.query_row(
                "SELECT COUNT(*) FROM commitments WHERE capture_id = ?1 AND LOWER(text) = LOWER(?2)",
                params![detail.id, item.text],
                |r| r.get(0),
            )?;
            if dup > 0 {
                continue;
            }
            let due_hint_str = item.due_hint.as_deref().unwrap_or("");
            let owner_hint_str = item.owner_hint.as_deref().unwrap_or("");
            let deadline_at = resolve_due_hint_to_iso(due_hint_str, ref_dt)
                .or_else(|| resolve_due_hint_to_iso(&item.text, ref_dt));
            let person_id: Option<String> = if !owner_hint_str.is_empty()
                && !is_anonymous_speaker_name(owner_hint_str)
            {
                conn.query_row(
                    "SELECT id FROM persons WHERE workspace_id = ?1 AND LOWER(name) = LOWER(?2) LIMIT 1",
                    params![detail.workspace_id, owner_hint_str],
                    |r| r.get(0),
                )
                .optional()?
            } else {
                conn.query_row(
                    "SELECT person_id FROM capture_persons WHERE capture_id = ?1 LIMIT 1",
                    params![detail.id],
                    |r| r.get(0),
                )
                .optional()?
            };
            let id = format!("cmt-{}", Uuid::new_v4());
            conn.execute(
                "INSERT INTO commitments
                 (id, workspace_id, capture_id, project_id, person_id, direction, text, owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred, confirmed, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'open', 0, 1, ?12, ?12)",
                params![
                    id,
                    detail.workspace_id,
                    detail.id,
                    proj_id,
                    person_id,
                    item.direction,
                    item.text,
                    owner_hint_str,
                    item.evidence,
                    item.source_ms,
                    deadline_at,
                    now_iso
                ],
            )?;
            inserted.push(id);
        }

        let all = load_commitments_in_conn(&conn, &detail.workspace_id)?;
        Ok(all
            .into_iter()
            .filter(|c| c.capture_id.as_deref() == Some(capture_id))
            .collect())
    }

    pub fn get_workspace_hub(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<WorkspaceHubSnapshot> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let cal_snap = self.get_cached_upcoming_calendar(workspace_id, now)?;
        let conn = self.lock_conn()?;
        hydrate_workspace_hub_in_conn(&conn, workspace_id, &now_iso)?;

        let commitments = load_commitments_in_conn(&conn, workspace_id)?;
        let persons = load_persons_hub_in_conn(&conn, workspace_id, &commitments)?;
        let projects = load_projects_hub_in_conn(&conn, workspace_id, &commitments, now)?;
        let daily_scrub = build_daily_scrub_in_conn(
            &conn,
            workspace_id,
            &commitments,
            &persons,
            &cal_snap.events,
            now,
        )?;

        Ok(WorkspaceHubSnapshot {
            workspace_id: workspace_id.to_string(),
            projects,
            persons,
            commitments,
            daily_scrub,
        })
    }

    // ========================================================================
    // Private Notes (Strictly Firewalled From Client Recaps) & Client Recap
    // ========================================================================

    pub fn get_private_note(&self, capture_id: &str) -> VhResult<PrivateNoteRecord> {
        let conn = self.lock_conn()?;
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT content_md, updated_at FROM capture_private_notes WHERE capture_id = ?1",
                params![capture_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match row {
            Some((content_md, updated_at)) => Ok(PrivateNoteRecord {
                capture_id: capture_id.to_string(),
                content_md,
                updated_at: Some(updated_at),
            }),
            None => Ok(PrivateNoteRecord {
                capture_id: capture_id.to_string(),
                content_md: String::new(),
                updated_at: None,
            }),
        }
    }

    pub fn upsert_private_note(
        &self,
        capture_id: &str,
        content_md: &str,
        now: DateTime<Utc>,
    ) -> VhResult<PrivateNoteRecord> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO capture_private_notes (capture_id, content_md, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(capture_id) DO UPDATE SET
                content_md = excluded.content_md,
                updated_at = excluded.updated_at",
            params![capture_id, content_md, now_iso],
        )?;
        Ok(PrivateNoteRecord {
            capture_id: capture_id.to_string(),
            content_md: content_md.to_string(),
            updated_at: Some(now_iso),
        })
    }

    /// Generates an audience-safe, client-facing recap draft.
    /// HARD SECURITY INVARIANT: Never reads `capture_private_notes` and never dumps the raw transcript.
    pub fn generate_client_recap(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<ClientRecapDraft> {
        let detail = self.get_capture_detail(capture_id, now)?;
        let commitments: Vec<CommitmentItem> = self
            .list_commitments(&detail.workspace_id, now)?
            .into_iter()
            .filter(|c| c.capture_id.as_deref() == Some(capture_id) && c.status == "open")
            .collect();

        let attendees: Vec<String> = detail
            .speakers
            .iter()
            .map(|s| s.name.trim().to_string())
            .filter(|n| !n.is_empty() && !n.to_lowercase().starts_with("speaker "))
            .collect();

        let matched_recap_skill = {
            let conn = self.lock_conn()?;
            let project_id: Option<String> = conn
                .query_row(
                    "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                    params![capture_id],
                    |r| r.get(0),
                )
                .optional()?;
            crate::skills::match_client_recap_skill_in_conn(
                &conn,
                &detail.workspace_id,
                capture_id,
                &detail.title,
                &attendees,
                project_id.as_deref(),
                now,
            )?
        };
        let tpl = matched_recap_skill
            .as_ref()
            .map(|s| &s.recap_template);
        let is_de = tpl
            .map(|t| t.locale.trim().eq_ignore_ascii_case("de"))
            .unwrap_or(false);

        let date_short = detail
            .recorded_at
            .get(0..10)
            .unwrap_or(detail.recorded_at.as_str());
        let subject_prefix = tpl
            .map(|t| t.subject_prefix.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(if is_de { "Zusammenfassung" } else { "Recap" });
        let subject = format!("{subject_prefix}: {} ({date_short})", detail.title);

        let normalize_heading = |raw: &str| -> String {
            let t = raw.trim();
            if t.starts_with('#') {
                t.to_string()
            } else {
                format!("## {t}")
            }
        };
        let summary_heading = tpl
            .map(|t| t.summary_heading.trim())
            .filter(|s| !s.is_empty())
            .map(normalize_heading)
            .unwrap_or_else(|| {
                if is_de {
                    "## Zusammenfassung".to_string()
                } else {
                    "## Summary".to_string()
                }
            });
        let decisions_heading = tpl
            .map(|t| t.decisions_heading.trim())
            .filter(|s| !s.is_empty())
            .map(normalize_heading);
        let actions_heading = tpl
            .map(|t| t.actions_heading.trim())
            .filter(|s| !s.is_empty())
            .map(normalize_heading)
            .unwrap_or_else(|| {
                if is_de {
                    "## Nächste Schritte".to_string()
                } else {
                    "## Agreed Next Steps".to_string()
                }
            });

        let mut lines = Vec::new();
        lines.push(format!("# {}", detail.title));
        lines.push(format!(
            "{}: {date_short}",
            if is_de { "Datum" } else { "Date" }
        ));
        if !attendees.is_empty() {
            lines.push(format!(
                "{}: {}",
                if is_de { "Teilnehmende" } else { "Participants" },
                attendees.join(", ")
            ));
        }
        lines.push(String::new());

        if let Some(greeting) = tpl.map(|t| t.greeting.trim()).filter(|s| !s.is_empty()) {
            lines.push(greeting.to_string());
            lines.push(String::new());
        }

        lines.push(summary_heading);
        if let Some(polish) = detail.polish_outputs.first() {
            let body = if !polish.summary.trim().is_empty() {
                polish.summary.trim()
            } else {
                polish.content_md.trim()
            };
            lines.push(body.to_string());
        } else {
            let snippet: String = detail
                .blocks
                .iter()
                .take(3)
                .map(|b| b.text.trim())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if snippet.is_empty() {
                lines.push(if is_de {
                    "Vielen Dank für das Gespräch heute.".to_string()
                } else {
                    "Thank you for the conversation today.".to_string()
                });
            } else {
                lines.push(snippet);
            }
        }
        lines.push(String::new());

        if let Some(dec_heading) = decisions_heading {
            if let Some(polish) = detail.polish_outputs.first() {
                let mut in_decisions = false;
                let mut decision_lines = Vec::new();
                for line in polish.content_md.lines() {
                    let lt = line.trim();
                    if lt.starts_with("## ") {
                        let low = lt.to_lowercase();
                        in_decisions = low.contains("decision") || low.contains("entscheidung");
                        continue;
                    }
                    if in_decisions && !lt.is_empty() {
                        decision_lines.push(lt.to_string());
                    }
                }
                if !decision_lines.is_empty() {
                    lines.push(dec_heading);
                    lines.extend(decision_lines);
                    lines.push(String::new());
                }
            }
        }

        lines.push(actions_heading);
        if commitments.is_empty() && detail.tasks.is_empty() {
            lines.push(if is_de {
                "- Keine offenen Punkte vermerkt.".to_string()
            } else {
                "- No open follow-up items recorded.".to_string()
            });
        } else if !commitments.is_empty() {
            for c in &commitments {
                let owner = if !c.owner_name.is_empty() {
                    c.owner_name.clone()
                } else if c.direction == "i_owe" {
                    if is_de { "Wir".to_string() } else { "Us".to_string() }
                } else {
                    "Team".to_string()
                };
                let due = c
                    .deadline_at
                    .as_deref()
                    .and_then(|d| d.get(0..10))
                    .map(|d| {
                        if is_de {
                            format!(" (bis {d})")
                        } else {
                            format!(" (by {d})")
                        }
                    })
                    .unwrap_or_default();
                lines.push(format!("- [{owner}] {}{due}", c.text));
            }
        } else {
            for t in detail.tasks.iter().filter(|t| !t.done) {
                let owner = t.owner.as_deref().unwrap_or("Owner");
                lines.push(format!("- [{owner}] {}", t.text));
            }
        }

        if let Some(signoff) = tpl.map(|t| t.signoff.trim()).filter(|s| !s.is_empty()) {
            lines.push(String::new());
            lines.push(signoff.to_string());
        }

        let included_count = if !commitments.is_empty() {
            commitments.len()
        } else {
            detail.tasks.iter().filter(|t| !t.done).count()
        };

        Ok(ClientRecapDraft {
            capture_id: detail.id,
            subject,
            body_md: lines.join("\n"),
            excluded_private_notes: true,
            included_commitments_count: included_count,
            applied_skill_id: matched_recap_skill.as_ref().map(|s| s.id.clone()),
            applied_skill_name: matched_recap_skill.as_ref().map(|s| s.name.clone()),
        })
    }
}

// ============================================================================
// Internal SQLite Queries & Analytics Builders
// ============================================================================

fn truncate_single_line(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let truncated: String = collapsed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", truncated.trim_end())
}

/// Loads compact capture metadata + polish summary or top transcript excerpt.
/// HARD SECURITY INVARIANT: Never queries `capture_private_notes`.
fn load_linked_capture_excerpts_in_conn(
    conn: &Connection,
    capture_ids: &[String],
    limit: usize,
) -> VhResult<Vec<LinkedCaptureExcerpt>> {
    let mut out = Vec::new();
    for cid in capture_ids.iter().take(limit) {
        let row: Option<(String, String, String, i64, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT c.id, c.title, c.recorded_at, c.duration_ms,
                        (SELECT summary FROM polish_outputs po WHERE po.capture_id = c.id ORDER BY version_num DESC LIMIT 1),
                        (SELECT content_md FROM polish_outputs po WHERE po.capture_id = c.id ORDER BY version_num DESC LIMIT 1)
                 FROM captures c
                 WHERE c.id = ?1",
                params![cid],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, title, recorded_at, duration_ms, summary_opt, content_md_opt)) = row else {
            continue;
        };

        let polish_excerpt = summary_opt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_single_line(s, 220))
            .or_else(|| {
                content_md_opt.as_deref().and_then(|md| {
                    md.lines()
                        .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']).trim())
                        .find(|l| !l.is_empty())
                        .map(|l| truncate_single_line(l, 220))
                })
            });

        let summary_excerpt = match polish_excerpt {
            Some(ex) => ex,
            None => {
                let mut blk_stmt = conn.prepare(
                    "SELECT text FROM transcript_blocks WHERE capture_id = ?1 ORDER BY seq ASC LIMIT 3",
                )?;
                let blk_texts: Vec<String> = blk_stmt
                    .query_map(params![&id], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                let joined = blk_texts
                    .iter()
                    .map(|t| t.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                truncate_single_line(&joined, 220)
            }
        };

        out.push(LinkedCaptureExcerpt {
            id,
            title,
            recorded_at,
            duration_ms,
            summary_excerpt,
        });
    }
    Ok(out)
}

fn load_commitments_in_conn(conn: &Connection, workspace_id: &str) -> VhResult<Vec<CommitmentItem>> {
    let mut stmt = conn.prepare(
        "SELECT cm.id, cm.workspace_id, cm.capture_id, c.title,
                cm.project_id, p.name, cm.person_id, per.name,
                cm.direction, cm.text, cm.owner_name, cm.evidence_quote,
                cm.source_ms, cm.deadline_at, cm.status, cm.times_deferred,
                cm.confirmed, cm.created_at, cm.updated_at
         FROM commitments cm
         LEFT JOIN captures c ON c.id = cm.capture_id
         LEFT JOIN projects p ON p.id = cm.project_id
         LEFT JOIN persons per ON per.id = cm.person_id
         WHERE cm.workspace_id = ?1
         ORDER BY
           CASE cm.status WHEN 'open' THEN 0 ELSE 1 END ASC,
           CASE WHEN cm.deadline_at IS NULL THEN 1 ELSE 0 END ASC,
           cm.deadline_at ASC,
           cm.created_at DESC",
    )?;
    let rows = stmt
        .query_map(params![workspace_id], |r| {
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
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn load_persons_hub_in_conn(
    conn: &Connection,
    workspace_id: &str,
    commitments: &[CommitmentItem],
) -> VhResult<Vec<PersonHubSummary>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at
         FROM persons
         WHERE workspace_id = ?1
         ORDER BY last_seen_at DESC, name ASC",
    )?;
    let raw: Vec<(String, String, String, Option<String>, String, String, String, String)> = stmt
        .query_map(params![workspace_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })?
        .collect::<Result<_, _>>()?;

    let mut caps_by_person: HashMap<String, (Vec<String>, i64)> = HashMap::new();
    {
        let mut cap_stmt = conn.prepare_cached(
            "SELECT cp.person_id, c.id, c.duration_ms
             FROM capture_persons cp
             JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1
             ORDER BY c.recorded_at DESC",
        )?;
        let rows = cap_stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (pid, cid, dur) = row?;
            let entry = caps_by_person.entry(pid).or_insert_with(|| (Vec::new(), 0));
            entry.0.push(cid);
            entry.1 += dur;
        }
    }

    let mut comms_by_person: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut comms_by_capture: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, cm) in commitments.iter().enumerate() {
        if let Some(pid) = cm.person_id.as_deref() {
            comms_by_person.entry(pid).or_default().push(idx);
        }
        if let Some(cid) = cm.capture_id.as_deref() {
            comms_by_capture.entry(cid).or_default().push(idx);
        }
    }

    let mut out = Vec::with_capacity(raw.len());
    let mut seen_idx: HashSet<usize> = HashSet::new();
    for (id, ws_id, name, email, role_or_org, notes, first_seen_at, last_seen_at) in raw {
        let (capture_ids, total_meeting_ms) = caps_by_person.remove(&id).unwrap_or_default();
        seen_idx.clear();
        let mut open_i_owe_count = 0usize;
        let mut open_they_owe_count = 0usize;
        let mut deferred_count = 0usize;

        let mut accumulate = |idx: usize| {
            if seen_idx.insert(idx) {
                let c = &commitments[idx];
                if c.status == "open" {
                    if c.direction == "i_owe" {
                        open_i_owe_count += 1;
                    } else if c.direction == "they_owe" {
                        open_they_owe_count += 1;
                    }
                }
                if c.times_deferred > 0 {
                    deferred_count += 1;
                }
            }
        };
        if let Some(list) = comms_by_person.get(id.as_str()) {
            for &idx in list {
                accumulate(idx);
            }
        }
        for cid in &capture_ids {
            if let Some(list) = comms_by_capture.get(cid.as_str()) {
                for &idx in list {
                    accumulate(idx);
                }
            }
        }

        out.push(PersonHubSummary {
            id,
            workspace_id: ws_id,
            name,
            email,
            role_or_org,
            notes,
            first_seen_at,
            last_seen_at,
            meeting_count: capture_ids.len(),
            total_meeting_ms,
            open_i_owe_count,
            open_they_owe_count,
            deferred_count,
            capture_ids,
        });
    }
    Ok(out)
}

fn load_projects_hub_in_conn(
    conn: &Connection,
    workspace_id: &str,
    commitments: &[CommitmentItem],
    now: DateTime<Utc>,
) -> VhResult<Vec<ProjectHubSummary>> {
    let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut stmt = conn.prepare_cached(
        "SELECT id, workspace_id, name, description, status, rolling_brief, updated_at
         FROM projects
         WHERE workspace_id = ?1
         ORDER BY updated_at DESC, name ASC",
    )?;
    let raw: Vec<(String, String, String, String, String, String, String)> = stmt
        .query_map(params![workspace_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<_, _>>()?;

    let mut caps_by_project: HashMap<String, (Vec<String>, i64)> = HashMap::new();
    {
        let mut cap_stmt = conn.prepare_cached(
            "SELECT cp.project_id, c.id, c.duration_ms
             FROM capture_projects cp
             JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1
             ORDER BY c.recorded_at DESC",
        )?;
        let rows = cap_stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (pid, cid, dur) = row?;
            let entry = caps_by_project.entry(pid).or_insert_with(|| (Vec::new(), 0));
            entry.0.push(cid);
            entry.1 += dur;
        }
    }

    let mut tags_by_capture: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut t_stmt = conn.prepare_cached(
            "SELECT ct.capture_id, t.name
             FROM capture_tags ct
             JOIN tags t ON t.id = ct.tag_id
             JOIN captures c ON c.id = ct.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = t_stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (cid, tag) = row?;
            tags_by_capture.entry(cid).or_default().push(tag);
        }
    }

    let mut speakers_by_capture: HashMap<String, Vec<(String, bool, i64)>> = HashMap::new();
    {
        let mut s_stmt = conn.prepare_cached(
            "SELECT s.capture_id, s.name, s.is_self, s.talk_ms
             FROM speakers s
             JOIN captures c ON c.id = s.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = s_stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)? != 0,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for row in rows {
            let (cid, name, is_self, talk_ms) = row?;
            speakers_by_capture
                .entry(cid)
                .or_default()
                .push((name, is_self, talk_ms));
        }
    }

    let mut comms_by_project: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut comms_by_capture: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, cm) in commitments.iter().enumerate() {
        if let Some(pid) = cm.project_id.as_deref() {
            comms_by_project.entry(pid).or_default().push(idx);
        }
        if let Some(cid) = cm.capture_id.as_deref() {
            comms_by_capture.entry(cid).or_default().push(idx);
        }
    }

    let mut out = Vec::with_capacity(raw.len());
    let mut seen_idx: HashSet<usize> = HashSet::new();
    for (id, ws_id, name, description, status, rolling_brief, updated_at) in raw {
        let (capture_ids, total_meeting_ms) = caps_by_project.remove(&id).unwrap_or_default();

        // Recurring topics across >=2 captures in this project
        let mut tag_counts: HashMap<&str, usize> = HashMap::new();
        let mut person_set: HashSet<&str> = HashSet::new();
        let mut one_way_no_decision_streak = 0usize;

        for cid in &capture_ids {
            if let Some(tags) = tags_by_capture.get(cid.as_str()) {
                for tg in tags {
                    *tag_counts.entry(tg.as_str()).or_insert(0) += 1;
                }
            }
            if let Some(spks) = speakers_by_capture.get(cid.as_str()) {
                let mut total_talk = 0i64;
                let mut max_talk = 0i64;
                for (sname, is_self, ms) in spks {
                    total_talk += *ms;
                    if *ms > max_talk {
                        max_talk = *ms;
                    }
                    if !*is_self && !is_anonymous_speaker_name(sname) {
                        person_set.insert(sname.as_str());
                    }
                }
                let cap_decisions = comms_by_capture
                    .get(cid.as_str())
                    .map(Vec::len)
                    .unwrap_or(0);
                if total_talk > 0
                    && (max_talk as f64 / total_talk as f64) >= 0.80
                    && cap_decisions == 0
                {
                    one_way_no_decision_streak += 1;
                }
            }
        }

        let mut recurring_topics: Vec<(&str, usize)> = tag_counts
            .into_iter()
            .filter(|(_, cnt)| *cnt >= 2)
            .collect();
        recurring_topics.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let recurring_topics: Vec<String> = recurring_topics
            .into_iter()
            .take(5)
            .map(|(t, _)| t.to_string())
            .collect();

        seen_idx.clear();
        let mut open_i_owe_count = 0usize;
        let mut open_they_owe_count = 0usize;
        let mut overdue_count = 0usize;
        let mut deferred_total = 0i64;
        let mut accumulate = |idx: usize| {
            if seen_idx.insert(idx) {
                let c = &commitments[idx];
                if c.status == "open" {
                    if c.direction == "i_owe" {
                        open_i_owe_count += 1;
                    } else if c.direction == "they_owe" {
                        open_they_owe_count += 1;
                    }
                    if c.deadline_at
                        .as_deref()
                        .map(|d| d < now_iso.as_str())
                        .unwrap_or(false)
                    {
                        overdue_count += 1;
                    }
                }
                deferred_total += c.times_deferred;
            }
        };
        if let Some(list) = comms_by_project.get(id.as_str()) {
            for &idx in list {
                accumulate(idx);
            }
        }
        for cid in &capture_ids {
            if let Some(list) = comms_by_capture.get(cid.as_str()) {
                for &idx in list {
                    accumulate(idx);
                }
            }
        }

        let async_candidate_notice = if one_way_no_decision_streak >= 2 {
            Some(format!(
                "{one_way_no_decision_streak} calls had 0 decisions and 1 speaker >80% talk share — candidate for async update"
            ))
        } else {
            None
        };

        let mut person_names: Vec<String> =
            person_set.into_iter().map(str::to_string).collect();
        person_names.sort();

        out.push(ProjectHubSummary {
            id,
            workspace_id: ws_id,
            name,
            description,
            status,
            rolling_brief,
            updated_at,
            meeting_count: capture_ids.len(),
            total_meeting_ms,
            open_i_owe_count,
            open_they_owe_count,
            overdue_count,
            deferred_total,
            recurring_topics,
            async_candidate_notice,
            capture_ids,
            person_names,
        });
    }
    Ok(out)
}

fn build_daily_scrub_in_conn(
    conn: &Connection,
    workspace_id: &str,
    commitments: &[CommitmentItem],
    persons: &[PersonHubSummary],
    calendar_events: &[crate::calendar::UpcomingCalendarEvent],
    now: DateTime<Utc>,
) -> VhResult<DailyScrubSnapshot> {
    let end_of_today_iso = now
        .date_naive()
        .and_hms_opt(23, 59, 59)
        .map(|ndt| ndt.and_utc().to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| now.to_rfc3339_opts(SecondsFormat::Secs, true));

    let due_today_or_overdue: Vec<CommitmentItem> = commitments
        .iter()
        .filter(|c| {
            c.status == "open"
                && c.deadline_at
                    .as_deref()
                    .map(|d| d <= end_of_today_iso.as_str())
                    .unwrap_or(false)
        })
        .cloned()
        .collect();

    let recently_deferred: Vec<CommitmentItem> = commitments
        .iter()
        .filter(|c| c.status == "open" && c.times_deferred > 0)
        .cloned()
        .collect();

    let since_48h = (now - Duration::hours(48)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let since_7d = (now - Duration::days(7)).to_rfc3339_opts(SecondsFormat::Secs, true);

    let total_meeting_ms_last_7d: i64 = conn.query_row(
        "SELECT COALESCE(SUM(duration_ms), 0) FROM captures
         WHERE workspace_id = ?1 AND capture_kind = 'Capture-Meeting' AND recorded_at >= ?2",
        params![workspace_id, since_7d],
        |r| r.get(0),
    )?;

    let mut y_stmt = conn.prepare(
        "SELECT c.id, c.title, c.recorded_at, c.duration_ms,
                (SELECT summary FROM polish_outputs po WHERE po.capture_id = c.id ORDER BY version_num DESC LIMIT 1)
         FROM captures c
         WHERE c.workspace_id = ?1 AND c.recorded_at >= ?2
         ORDER BY c.recorded_at DESC
         LIMIT 6",
    )?;
    let y_rows: Vec<(String, String, String, i64, Option<String>)> = y_stmt
        .query_map(params![workspace_id, since_48h], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;

    let yesterday_recaps: Vec<DailyScrubRecapItem> = y_rows
        .into_iter()
        .map(|(cid, title, recorded_at, duration_ms, summary)| {
            let open_cnt = commitments
                .iter()
                .filter(|cm| cm.capture_id.as_deref() == Some(cid.as_str()) && cm.status == "open")
                .count();
            DailyScrubRecapItem {
                capture_id: cid,
                title,
                recorded_at,
                duration_ms,
                open_commitment_count: open_cnt,
                summary_excerpt: summary.unwrap_or_default(),
            }
        })
        .collect();

    // Pre-Call Briefs (Granola rule: suppress if there is zero real history — no filler!)
    let mut pre_call_briefs = Vec::new();
    for ev in calendar_events.iter().take(6) {
        let matched_persons: Vec<&PersonHubSummary> = persons
            .iter()
            .filter(|p| {
                let pname = p.name.to_lowercase();
                let pemail = p.email.as_deref().map(|e| e.to_lowercase());
                ev.attendees.iter().any(|att| {
                    let aname = normalize_person_match_key(att);
                    let aemail = extract_email_from_attendee(att);
                    (!aname.is_empty() && (aname == pname || pname.contains(&aname) || aname.contains(&pname)))
                        || (aemail.is_some() && aemail == pemail)
                })
            })
            .collect();

        if matched_persons.is_empty() {
            continue;
        }

        let matched_person_ids: HashSet<&str> =
            matched_persons.iter().map(|p| p.id.as_str()).collect();
        let matched_cap_ids: Vec<&str> = matched_persons
            .iter()
            .flat_map(|p| p.capture_ids.iter().map(String::as_str))
            .collect();

        let i_owe_items: Vec<CommitmentItem> = commitments
            .iter()
            .filter(|c| {
                c.status == "open"
                    && c.direction == "i_owe"
                    && (c
                        .person_id
                        .as_deref()
                        .map(|pid| matched_person_ids.contains(pid))
                        .unwrap_or(false)
                        || c.capture_id
                            .as_deref()
                            .map(|cid| matched_cap_ids.contains(&cid))
                            .unwrap_or(false))
            })
            .take(4)
            .cloned()
            .collect();

        let they_owe_items: Vec<CommitmentItem> = commitments
            .iter()
            .filter(|c| {
                c.status == "open"
                    && c.direction == "they_owe"
                    && (c
                        .person_id
                        .as_deref()
                        .map(|pid| matched_person_ids.contains(pid))
                        .unwrap_or(false)
                        || c.capture_id
                            .as_deref()
                            .map(|cid| matched_cap_ids.contains(&cid))
                            .unwrap_or(false))
            })
            .take(4)
            .cloned()
            .collect();

        let last_cap_row: Option<(String, String, Option<String>)> =
            if let Some(first_cid) = matched_cap_ids.first() {
                conn.query_row(
                    "SELECT c.id, c.title,
                            (SELECT summary FROM polish_outputs po WHERE po.capture_id = c.id ORDER BY version_num DESC LIMIT 1)
                     FROM captures c WHERE c.id = ?1",
                    params![first_cid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
            } else {
                None
            };

        if last_cap_row.is_none() && i_owe_items.is_empty() && they_owe_items.is_empty() {
            continue;
        }

        let (last_id, last_title, last_summary) = match last_cap_row {
            Some((id, t, s)) => (Some(id), Some(t), s),
            None => (None, None, None),
        };

        pre_call_briefs.push(PreCallBrief {
            calendar_event_id: ev.id.clone(),
            event_title: ev.title.clone(),
            starts_at: ev.starts_at.clone(),
            time_label: ev.time_label.clone(),
            attendees: ev
                .attendees
                .iter()
                .map(|a| clean_attendee_display_name(a))
                .collect(),
            last_meeting_capture_id: last_id,
            last_meeting_title: last_title,
            last_meeting_summary: last_summary,
            i_owe_items,
            they_owe_items,
        });
    }

    Ok(DailyScrubSnapshot {
        workspace_id: workspace_id.to_string(),
        generated_at: now.to_rfc3339_opts(SecondsFormat::Secs, true),
        due_today_or_overdue,
        recently_deferred,
        yesterday_recaps,
        pre_call_briefs,
        total_meeting_ms_last_7d,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use tempfile::TempDir;
    use crate::models::{Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput, NewSpeakerInput};

    #[test]
    fn resolves_german_and_english_relative_deadlines_deterministically() {
        // 2026-12-28 is a Monday
        let mon = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();
        assert_eq!(
            resolve_due_hint_to_iso("bis Donnerstag", mon).as_deref(),
            Some("2026-12-31T17:00:00Z")
        );
        assert_eq!(
            resolve_due_hint_to_iso("morgen", mon).as_deref(),
            Some("2026-12-29T17:00:00Z")
        );
        assert_eq!(
            resolve_due_hint_to_iso("in 3 Tagen", mon).as_deref(),
            Some("2026-12-31T17:00:00Z")
        );
        assert_eq!(
            resolve_due_hint_to_iso("by Friday", mon).as_deref(),
            Some("2027-01-01T17:00:00Z")
        );
        assert_eq!(
            resolve_due_hint_to_iso("2027-01-15", mon).as_deref(),
            Some("2027-01-15T17:00:00Z")
        );
    }

    #[test]
    fn client_recap_strictly_excludes_private_notes_and_tracks_deferrals() {
        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Consulting", now).unwrap();

        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Client Alpha Kickoff".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: Some("Work".into()),
                    folder: Some("Client Alpha".into()),
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "PipeWire".into(),
                    asr_model: "parakeet-ultra-Q8_0".into(),
                    duration_ms: 1_800_000,
                    waveform_peaks_20hz: vec![],
                    tags: vec!["roadmap".into()],
                    speakers: vec![
                        NewSpeakerInput {
                            slot_id: "spk-you".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-you".into(),
                            talk_ms: Some(900_000),
                        },
                        NewSpeakerInput {
                            slot_id: "spk-1".into(),
                            name: "Lea Weber".into(),
                            is_self: false,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(900_000),
                        },
                    ],
                    blocks: vec![NewBlockInput {
                        start_ms: 0,
                        end_ms: 5000,
                        speaker_slot_id: Some("spk-you".into()),
                        text: "Ich schicke dir das Angebot bis Donnerstag.".into(),
                    }],
                    suggested_destination: None,
                    recorded_at: Some(now.to_rfc3339()),
                },
                now,
            )
            .unwrap();

        // Save sensitive private note
        svc.upsert_private_note(
            &cap.id,
            "CONFIDENTIAL: Client budget looks tight, do not drop price below 120 EUR/h.",
            now,
        )
        .unwrap();

        // Extract commitment locally -> deadline resolved to 2026-12-31
        let extracted = svc
            .extract_commitments_locally_for_capture(&cap.id, now)
            .unwrap();
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].direction, "i_owe");
        assert_eq!(
            extracted[0].deadline_at.as_deref(),
            Some("2026-12-31T17:00:00Z")
        );

        // Defer it once -> times_deferred becomes 1 and stays open
        let deferred = svc
            .update_commitment_status(&extracted[0].id, "deferred", None, now)
            .unwrap();
        assert_eq!(deferred.times_deferred, 1);
        assert_eq!(deferred.status, "open");

        // Client recap MUST exclude private notes
        let recap = svc.generate_client_recap(&cap.id, now).unwrap();
        assert!(recap.excluded_private_notes);
        assert!(!recap.body_md.contains("CONFIDENTIAL"));
        assert!(!recap.body_md.contains("120 EUR/h"));
        assert!(recap.body_md.contains("2026-12-31"));

        // Workspace Hub hydrates Lea Weber and Client Alpha automatically
        let hub = svc.get_workspace_hub(&ws.id, now).unwrap();
        assert!(hub.persons.iter().any(|p| p.name == "Lea Weber" && p.total_meeting_ms == 1_800_000));
        assert!(hub.projects.iter().any(|p| p.name == "Client Alpha" && p.deferred_total == 1));
    }

    #[test]
    fn refresh_project_rolling_brief_aggregates_summaries_commitments_and_excludes_private_notes() {
        let dir = TempDir::new().unwrap();
        let day1 = Utc.with_ymd_and_hms(2026, 12, 26, 10, 0, 0).unwrap();
        let day2 = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Consulting", day1).unwrap();

        let cap1 = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Phoenix Architecture Sync".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: Some("Work".into()),
                    folder: Some("Project Phoenix".into()),
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "PipeWire".into(),
                    asr_model: "parakeet-ultra-Q8_0".into(),
                    duration_ms: 1_800_000,
                    waveform_peaks_20hz: vec![],
                    tags: vec!["migration".into()],
                    speakers: vec![NewSpeakerInput {
                        slot_id: "spk-1".into(),
                        name: "Jonas Lind".into(),
                        is_self: false,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(900_000),
                    }],
                    blocks: vec![NewBlockInput {
                        start_ms: 0,
                        end_ms: 5000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Migrated event queue to SQLite WAL mode.".into(),
                    }],
                    suggested_destination: None,
                    recorded_at: Some(day1.to_rfc3339()),
                },
                day1,
            )
            .unwrap();

        let cap2 = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Phoenix Cutover Review".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: Some("Work".into()),
                    folder: Some("Project Phoenix".into()),
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "PipeWire".into(),
                    asr_model: "parakeet-ultra-Q8_0".into(),
                    duration_ms: 900_000,
                    waveform_peaks_20hz: vec![],
                    tags: vec!["migration".into()],
                    speakers: vec![NewSpeakerInput {
                        slot_id: "spk-1".into(),
                        name: "Jonas Lind".into(),
                        is_self: false,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(450_000),
                    }],
                    blocks: vec![NewBlockInput {
                        start_ms: 0,
                        end_ms: 5000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Raw transcript fallback text.".into(),
                    }],
                    suggested_destination: None,
                    recorded_at: Some(day2.to_rfc3339()),
                },
                day2,
            )
            .unwrap();

        // Persist a polish summary on cap2 so brief picks polish summary over transcript
        svc.ensure_builtin_profiles(day2).unwrap();
        svc.persist_polish_result(
            &ws.id,
            &cap2.id,
            &cap2.title,
            cap2.duration_ms,
            "prof-meeting-distill",
            "Meeting Distill",
            "local",
            "test-model",
            120,
            crate::polish::ParsedPolishPayload {
                summary: "Cutover window locked for Friday 18:00 UTC with rollback runbook.".into(),
                content_md: "- Cutover locked".into(),
                tasks: vec![],
                memory_cards: vec![],
            },
            day2,
        )
        .unwrap();

        // Plant private notes on both captures that must NEVER leak into rolling_brief
        svc.upsert_private_note(&cap1.id, "PRIVATE_SENTINEL_ALPHA: internal margin risk", day2)
            .unwrap();
        svc.upsert_private_note(&cap2.id, "PRIVATE_SENTINEL_BETA: vendor escalation", day2)
            .unwrap();

        let hub = svc.get_workspace_hub(&ws.id, day2).unwrap();
        let proj = hub
            .projects
            .iter()
            .find(|p| p.name == "Project Phoenix")
            .unwrap()
            .clone();

        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: Some(cap2.id.clone()),
                project_id: Some(proj.id.clone()),
                person_id: None,
                direction: Some("i_owe".into()),
                text: "Send cutover runbook".into(),
                owner_name: Some("You".into()),
                evidence_quote: None,
                source_ms: Some(0),
                deadline_at: Some("2026-12-30T17:00:00Z".into()),
                due_hint: None,
            },
            day2,
        )
        .unwrap();
        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: Some(cap2.id.clone()),
                project_id: Some(proj.id.clone()),
                person_id: None,
                direction: Some("they_owe".into()),
                text: "Confirm DNS TTL lowered".into(),
                owner_name: Some("Jonas Lind".into()),
                evidence_quote: None,
                source_ms: Some(0),
                deadline_at: None,
                due_hint: None,
            },
            day2,
        )
        .unwrap();
        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: Some(cap2.id.clone()),
                project_id: Some(proj.id.clone()),
                person_id: None,
                direction: Some("mutual".into()),
                text: "Run joint smoke test".into(),
                owner_name: None,
                evidence_quote: None,
                source_ms: Some(0),
                deadline_at: None,
                due_hint: None,
            },
            day2,
        )
        .unwrap();

        let refreshed = svc.refresh_project_rolling_brief(&proj.id, day2).unwrap();
        assert!(refreshed.rolling_brief.contains("Status: active · 2 meetings (45m)"));
        assert!(refreshed.rolling_brief.contains("Recent updates:"));
        assert!(refreshed
            .rolling_brief
            .contains("Cutover window locked for Friday 18:00 UTC with rollback runbook."));
        assert!(refreshed
            .rolling_brief
            .contains("Migrated event queue to SQLite WAL mode."));
        assert!(refreshed.rolling_brief.contains("Open commitments:"));
        assert!(refreshed
            .rolling_brief
            .contains("[I owe] Send cutover runbook · due 2026-12-30"));
        assert!(refreshed
            .rolling_brief
            .contains("[They owe (Jonas Lind)] Confirm DNS TTL lowered"));
        assert!(refreshed
            .rolling_brief
            .contains("[Mutual] Run joint smoke test"));
        assert!(refreshed
            .rolling_brief
            .contains("Recurring topics: migration"));
        assert!(!refreshed.rolling_brief.contains("PRIVATE_SENTINEL_ALPHA"));
        assert!(!refreshed.rolling_brief.contains("PRIVATE_SENTINEL_BETA"));

        // Persisted in SQLite across fresh hub read
        let reloaded = svc.get_workspace_hub(&ws.id, day2).unwrap();
        let stored = reloaded
            .projects
            .iter()
            .find(|p| p.id == proj.id)
            .unwrap();
        assert_eq!(stored.rolling_brief, refreshed.rolling_brief);

        // Missing project returns VhError::NotFound
        let err = svc
            .refresh_project_rolling_brief("prj-does-not-exist", day2)
            .unwrap_err();
        assert!(matches!(err, VhError::NotFound(_)));
    }
}
