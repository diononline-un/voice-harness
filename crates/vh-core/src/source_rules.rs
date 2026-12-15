//! Toggleable **Source Rules** (`GLOSSARY.md`) mapping detected audio input/output applications
//! (`portal.app_id` -> `application.id` -> `binary`) to a default **Area**, optional sub-area,
//! and **Capture Kind** — strictly pre-selecting recording defaults without ever auto-starting capture.

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::models::{Area, CaptureKind};
use crate::service::{normalize_optional_str, VhService};
use crate::traits::DetectedAudioStream;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRule {
    pub id: String,
    pub workspace_id: String,
    pub match_pattern: String,
    /// `"portal.app_id"`, `"application.id"`, `"binary"`, or `"any"`.
    pub match_field: String,
    pub target_area: Area,
    pub target_sub_area: Option<String>,
    pub capture_kind: CaptureKind,
    pub enabled: bool,
    pub priority: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertSourceRuleInput {
    pub id: Option<String>,
    pub workspace_id: String,
    pub match_pattern: String,
    pub match_field: Option<String>,
    pub target_area: Area,
    pub target_sub_area: Option<String>,
    pub capture_kind: Option<CaptureKind>,
    pub enabled: Option<bool>,
    pub priority: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRuleMatchResult {
    pub rule: SourceRule,
    pub matched_stream: DetectedAudioStream,
    pub matched_on_field: String,
    pub rule_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSetupProposal {
    pub detected_streams: Vec<DetectedAudioStream>,
    pub source_rules: Vec<SourceRule>,
    pub matched_rule: Option<SourceRuleMatchResult>,
    pub preselected_stream_node_ids: Vec<String>,
    pub suggested_capture_kind: CaptureKind,
    pub suggested_area: Area,
    pub suggested_sub_area: Option<String>,
    /// Hard privacy invariant: Source Rules NEVER auto-start recording in the background.
    pub auto_started: bool,
}

pub fn normalize_binary_basename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let basename = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    let without_ext = basename
        .strip_suffix(".exe")
        .or_else(|| basename.strip_suffix(".EXE"))
        .unwrap_or(basename)
        .trim()
        .to_ascii_lowercase();
    if without_ext.is_empty() {
        None
    } else {
        Some(without_ext)
    }
}

pub fn validate_match_field(raw: Option<&str>) -> VhResult<String> {
    let field = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("any");
    match field {
        "portal.app_id" | "application.id" | "binary" | "any" => Ok(field.to_string()),
        other => Err(VhError::Validation(format!(
            "Invalid Source Rule match_field '{other}'; expected 'portal.app_id', 'application.id', 'binary', or 'any'"
        ))),
    }
}

fn stream_activity_rank(stream: &DetectedAudioStream) -> u8 {
    match (stream.has_active_output, stream.has_active_mic) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }
}

/// Ranks detected application streams so active duplex calls (`output + mic`) appear strictly
/// above output-only playback apps (such as background music players).
pub fn prioritize_detected_streams(mut streams: Vec<DetectedAudioStream>) -> Vec<DetectedAudioStream> {
    streams.sort_by(|a, b| {
        stream_activity_rank(a)
            .cmp(&stream_activity_rank(b))
            .then_with(|| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
            })
            .then_with(|| a.node_id.cmp(&b.node_id))
    });
    streams
}

pub fn format_rule_destination_label(
    source_name: &str,
    area: Area,
    sub_area: Option<&str>,
) -> String {
    match sub_area.filter(|s| !s.trim().is_empty()) {
        Some(sub) => format!("{source_name} -> {} / {sub}", area.as_str()),
        None => format!("{source_name} -> {}", area.as_str()),
    }
}

fn pattern_matches_exact_or_glob(pattern: &str, candidate: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    let cand = candidate.trim().to_ascii_lowercase();
    if pat.is_empty() || cand.is_empty() {
        return false;
    }
    if let Some(prefix) = pat.strip_suffix('*') {
        cand.starts_with(prefix)
    } else {
        pat == cand
    }
}

fn canonical_stream_group_key(stream: &DetectedAudioStream) -> String {
    if let Some(ref portal) = stream.portal_app_id {
        if !portal.trim().is_empty() {
            return format!("portal:{}", portal.trim().to_ascii_lowercase());
        }
    }
    if let Some(ref app_id) = stream.application_id {
        if !app_id.trim().is_empty() {
            return format!("app:{}", app_id.trim().to_ascii_lowercase());
        }
    }
    if let Some(ref bin) = stream.binary_name {
        if let Some(norm) = normalize_binary_basename(bin) {
            return format!("bin:{norm}");
        }
    }
    format!("node:{}", stream.node_id)
}

/// Evaluates prioritized streams against enabled **Source Rules** following strict
/// `portal.app_id` -> `application.id` -> `binary` identity precedence.
pub fn match_streams_with_source_rules(
    streams: &[DetectedAudioStream],
    rules: &[SourceRule],
) -> Option<SourceRuleMatchResult> {
    let prioritized = prioritize_detected_streams(streams.to_vec());
    let mut enabled_rules: Vec<&SourceRule> = rules.iter().filter(|r| r.enabled).collect();
    if enabled_rules.is_empty() || prioritized.is_empty() {
        return None;
    }
    enabled_rules.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.created_at.cmp(&b.created_at))
    });

    for stream in &prioritized {
        if !stream.has_active_output && !stream.has_active_mic {
            continue;
        }

        // Tier 1: portal.app_id
        if let Some(ref portal_id) = stream.portal_app_id {
            for rule in &enabled_rules {
                if (rule.match_field == "portal.app_id" || rule.match_field == "any")
                    && pattern_matches_exact_or_glob(&rule.match_pattern, portal_id)
                {
                    let label = format_rule_destination_label(
                        &stream.display_name,
                        rule.target_area,
                        rule.target_sub_area.as_deref(),
                    );
                    return Some(SourceRuleMatchResult {
                        rule: (*rule).clone(),
                        matched_stream: stream.clone(),
                        matched_on_field: "portal.app_id".into(),
                        rule_label: label,
                    });
                }
            }
        }

        // Tier 2: application.id
        if let Some(ref app_id) = stream.application_id {
            for rule in &enabled_rules {
                if (rule.match_field == "application.id" || rule.match_field == "any")
                    && pattern_matches_exact_or_glob(&rule.match_pattern, app_id)
                {
                    let label = format_rule_destination_label(
                        &stream.display_name,
                        rule.target_area,
                        rule.target_sub_area.as_deref(),
                    );
                    return Some(SourceRuleMatchResult {
                        rule: (*rule).clone(),
                        matched_stream: stream.clone(),
                        matched_on_field: "application.id".into(),
                        rule_label: label,
                    });
                }
            }
        }

        // Tier 3: normalized binary basename
        if let Some(ref raw_bin) = stream.binary_name {
            if let Some(norm_bin) = normalize_binary_basename(raw_bin) {
                for rule in &enabled_rules {
                    if rule.match_field == "binary" || rule.match_field == "any" {
                        let norm_pat = normalize_binary_basename(&rule.match_pattern)
                            .unwrap_or_else(|| rule.match_pattern.trim().to_ascii_lowercase());
                        if pattern_matches_exact_or_glob(&norm_pat, &norm_bin) {
                            let label = format_rule_destination_label(
                                &stream.display_name,
                                rule.target_area,
                                rule.target_sub_area.as_deref(),
                            );
                            return Some(SourceRuleMatchResult {
                                rule: (*rule).clone(),
                                matched_stream: stream.clone(),
                                matched_on_field: "binary".into(),
                                rule_label: label,
                            });
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn build_recording_setup_proposal(
    raw_streams: Vec<DetectedAudioStream>,
    source_rules: Vec<SourceRule>,
) -> RecordingSetupProposal {
    let detected_streams = prioritize_detected_streams(raw_streams);
    let matched_rule = match_streams_with_source_rules(&detected_streams, &source_rules);

    if let Some(ref matched) = matched_rule {
        let target_group = canonical_stream_group_key(&matched.matched_stream);
        let preselected: Vec<String> = if matched.rule.capture_kind == CaptureKind::CaptureMeeting {
            detected_streams
                .iter()
                .filter(|s| s.has_active_output && canonical_stream_group_key(s) == target_group)
                .map(|s| s.node_id.clone())
                .collect()
        } else {
            Vec::new()
        };
        let preselected_stream_node_ids = if preselected.is_empty()
            && matched.rule.capture_kind == CaptureKind::CaptureMeeting
        {
            vec![matched.matched_stream.node_id.clone()]
        } else {
            preselected
        };

        return RecordingSetupProposal {
            detected_streams,
            source_rules,
            suggested_capture_kind: matched.rule.capture_kind,
            suggested_area: matched.rule.target_area,
            suggested_sub_area: matched.rule.target_sub_area.clone(),
            preselected_stream_node_ids,
            matched_rule,
            auto_started: false,
        };
    }

    // No enabled Source Rule matched: if an active output+mic call app is detected, suggest it
    // under Unsorted without auto-starting; otherwise default to single-mic Capture-Single.
    if let Some(active_call) = detected_streams
        .iter()
        .find(|s| s.has_active_output && s.has_active_mic)
    {
        let group = canonical_stream_group_key(active_call);
        let ids: Vec<String> = detected_streams
            .iter()
            .filter(|s| s.has_active_output && canonical_stream_group_key(s) == group)
            .map(|s| s.node_id.clone())
            .collect();
        RecordingSetupProposal {
            detected_streams,
            source_rules,
            matched_rule: None,
            preselected_stream_node_ids: ids,
            suggested_capture_kind: CaptureKind::CaptureMeeting,
            suggested_area: Area::Unsorted,
            suggested_sub_area: None,
            auto_started: false,
        }
    } else {
        RecordingSetupProposal {
            detected_streams,
            source_rules,
            matched_rule: None,
            preselected_stream_node_ids: Vec::new(),
            suggested_capture_kind: CaptureKind::CaptureSingle,
            suggested_area: Area::Unsorted,
            suggested_sub_area: None,
            auto_started: false,
        }
    }
}

pub(crate) fn seed_default_source_rules_in_conn(
    conn: &Connection,
    workspace_id: &str,
    created_at: &str,
) -> VhResult<()> {
    let existing_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM source_rules WHERE workspace_id = ?1",
        params![workspace_id],
        |r| r.get(0),
    )?;
    if existing_count > 0 {
        return Ok(());
    }

    let defaults: &[(&str, &str, &str, Option<&str>, &str, i64)] = &[
        (
            "com.discordapp.Discord",
            "portal.app_id",
            "Conversations",
            None,
            "Capture-Meeting",
            100,
        ),
        (
            "discord",
            "binary",
            "Conversations",
            None,
            "Capture-Meeting",
            95,
        ),
        (
            "com.slack.Slack",
            "portal.app_id",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            85,
        ),
        (
            "slack",
            "binary",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            80,
        ),
        (
            "us.zoom.Zoom",
            "portal.app_id",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            75,
        ),
        (
            "zoom",
            "binary",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            70,
        ),
        (
            "com.brave.Browser",
            "portal.app_id",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            65,
        ),
        (
            "brave",
            "binary",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            60,
        ),
        (
            "com.google.Chrome",
            "portal.app_id",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            55,
        ),
        (
            "chrome",
            "binary",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            50,
        ),
        (
            "firefox",
            "binary",
            "Meetings",
            Some("Work"),
            "Capture-Meeting",
            45,
        ),
    ];

    for (pattern, field, area, sub_area, kind, priority) in defaults {
        conn.execute(
            "INSERT INTO source_rules (
                id, workspace_id, match_pattern, match_field,
                target_area, target_sub_area, capture_kind,
                enabled, priority, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9)",
            params![
                format!("sr-{}", Uuid::new_v4()),
                workspace_id,
                pattern,
                field,
                area,
                sub_area,
                kind,
                priority,
                created_at,
            ],
        )?;
    }

    Ok(())
}

fn load_source_rule_by_id(conn: &Connection, rule_id: &str) -> VhResult<SourceRule> {
    let raw = conn
        .query_row(
            "SELECT id, workspace_id, match_pattern, match_field, target_area,
                    target_sub_area, capture_kind, enabled, priority, created_at
             FROM source_rules
             WHERE id = ?1",
            params![rule_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)? != 0,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| VhError::NotFound(format!("Source Rule '{rule_id}' not found")))?;

    Ok(SourceRule {
        id: raw.0,
        workspace_id: raw.1,
        match_pattern: raw.2,
        match_field: raw.3,
        target_area: Area::from_str(&raw.4)?,
        target_sub_area: raw.5,
        capture_kind: CaptureKind::from_str(&raw.6)?,
        enabled: raw.7,
        priority: raw.8,
        created_at: raw.9,
    })
}

impl VhService {
    pub fn list_source_rules(&self, workspace_id: &str) -> VhResult<Vec<SourceRule>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, match_pattern, match_field, target_area,
                    target_sub_area, capture_kind, enabled, priority, created_at
             FROM source_rules
             WHERE workspace_id = ?1
             ORDER BY priority DESC, created_at ASC, match_pattern ASC",
        )?;
        let raw_rows = stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)? != 0,
                r.get::<_, i64>(8)?,
                r.get::<_, String>(9)?,
            ))
        })?;

        let mut rules = Vec::new();
        for row_res in raw_rows {
            let raw = row_res?;
            rules.push(SourceRule {
                id: raw.0,
                workspace_id: raw.1,
                match_pattern: raw.2,
                match_field: raw.3,
                target_area: Area::from_str(&raw.4)?,
                target_sub_area: raw.5,
                capture_kind: CaptureKind::from_str(&raw.6)?,
                enabled: raw.7,
                priority: raw.8,
                created_at: raw.9,
            });
        }
        Ok(rules)
    }

    pub fn upsert_source_rule(
        &self,
        input: UpsertSourceRuleInput,
        now: DateTime<Utc>,
    ) -> VhResult<SourceRule> {
        let pattern = input.match_pattern.trim().to_string();
        if pattern.is_empty() {
            return Err(VhError::Validation(
                "Source Rule match pattern cannot be empty".into(),
            ));
        }
        let match_field = validate_match_field(input.match_field.as_deref())?;
        let normalized_sub = if input.target_area == Area::Unsorted {
            None
        } else {
            normalize_optional_str(input.target_sub_area)
        };
        input
            .target_area
            .validate_sub_area(normalized_sub.as_deref())?;

        let capture_kind = input
            .capture_kind
            .unwrap_or_else(|| input.target_area.default_capture_kind());
        let enabled = input.enabled.unwrap_or(true);
        let priority = input.priority.unwrap_or(100);
        let created_at = now.to_rfc3339();

        let conn = self.lock_conn()?;
        let rule_id = match normalize_optional_str(input.id) {
            Some(existing_id) => {
                let updated = conn.execute(
                    "UPDATE source_rules
                     SET match_pattern = ?1,
                         match_field = ?2,
                         target_area = ?3,
                         target_sub_area = ?4,
                         capture_kind = ?5,
                         enabled = ?6,
                         priority = ?7
                     WHERE id = ?8 AND workspace_id = ?9",
                    params![
                        pattern,
                        match_field,
                        input.target_area.as_str(),
                        normalized_sub,
                        capture_kind.as_str(),
                        i32::from(enabled),
                        priority,
                        existing_id,
                        input.workspace_id,
                    ],
                )?;
                if updated == 0 {
                    conn.execute(
                        "INSERT INTO source_rules (
                            id, workspace_id, match_pattern, match_field,
                            target_area, target_sub_area, capture_kind,
                            enabled, priority, created_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        params![
                            existing_id,
                            input.workspace_id,
                            pattern,
                            match_field,
                            input.target_area.as_str(),
                            normalized_sub,
                            capture_kind.as_str(),
                            i32::from(enabled),
                            priority,
                            created_at,
                        ],
                    )?;
                }
                existing_id
            }
            None => {
                let new_id = format!("sr-{}", Uuid::new_v4());
                conn.execute(
                    "INSERT INTO source_rules (
                        id, workspace_id, match_pattern, match_field,
                        target_area, target_sub_area, capture_kind,
                        enabled, priority, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        new_id,
                        input.workspace_id,
                        pattern,
                        match_field,
                        input.target_area.as_str(),
                        normalized_sub,
                        capture_kind.as_str(),
                        i32::from(enabled),
                        priority,
                        created_at,
                    ],
                )?;
                new_id
            }
        };

        load_source_rule_by_id(&conn, &rule_id)
    }

    pub fn toggle_source_rule(&self, rule_id: &str, enabled: bool) -> VhResult<SourceRule> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE source_rules SET enabled = ?1 WHERE id = ?2",
            params![i32::from(enabled), rule_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Source Rule '{rule_id}' not found"
            )));
        }
        load_source_rule_by_id(&conn, rule_id)
    }

    pub fn delete_source_rule(&self, rule_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM source_rules WHERE id = ?1", params![rule_id])?;
        if deleted == 0 {
            return Err(VhError::NotFound(format!(
                "Source Rule '{rule_id}' not found"
            )));
        }
        Ok(())
    }
}
