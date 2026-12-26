//! Optional Outcome, Meeting Progress, and Project Track Tracking via
//! Opt-In Transcript Analysis (R3 / Spec §4.4).

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::llm::{canonical_provider_id, find_provider_preset, strip_reasoning_think_tags};
use crate::models::CaptureDetail;
use crate::service::VhService;
use crate::traits::{LlmCompletionRequest, LlmProvider};

pub const VALID_TRACK_STATUSES: [&str; 5] =
    ["active", "at_risk", "blocked", "completed", "paused"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackingSettings {
    pub workspace_id: String,
    pub enabled: bool,
    pub auto_analyze_on_transcribe: bool,
    pub track_outcomes: bool,
    pub track_meeting_progress: bool,
    pub track_project_tracks: bool,
}

impl TrackingSettings {
    pub fn default_for_workspace(workspace_id: impl Into<String>) -> Self {
        Self {
            workspace_id: workspace_id.into(),
            enabled: false,
            auto_analyze_on_transcribe: false,
            track_outcomes: true,
            track_meeting_progress: true,
            track_project_tracks: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTrackingSettingsInput {
    pub workspace_id: String,
    pub enabled: Option<bool>,
    pub auto_analyze_on_transcribe: Option<bool>,
    pub track_outcomes: Option<bool>,
    pub track_meeting_progress: Option<bool>,
    pub track_project_tracks: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureOutcomeItem {
    pub id: String,
    pub kind: String, // "outcome" | "decision" | "blocker"
    pub summary: String,
    pub source_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingProgressSummary {
    pub status: String, // "not_started" | "on_track" | "in_progress" | "blocked" | "completed"
    pub progress_percent: u8,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTrackSummary {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub status: String, // "active" | "at_risk" | "blocked" | "completed" | "paused"
    pub progress_percent: u8,
    pub latest_outcome: String,
    pub last_capture_id: Option<String>,
    pub last_capture_title: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureAnalysisInsight {
    pub capture_id: String,
    pub workspace_id: String,
    pub outcomes: Vec<CaptureOutcomeItem>,
    pub progress: MeetingProgressSummary,
    pub linked_track_names: Vec<String>,
    pub analyzed_with: String,
    pub analyzed_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTrackingSnapshot {
    pub settings: TrackingSettings,
    pub active_capture_insight: Option<CaptureAnalysisInsight>,
    pub project_tracks: Vec<ProjectTrackSummary>,
}

impl VhService {
    pub fn get_tracking_settings(&self, workspace_id: &str) -> VhResult<TrackingSettings> {
        let conn = self.lock_conn()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![workspace_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(VhError::NotFound(format!(
                "Workspace '{workspace_id}' not found"
            )));
        }

        let row = conn
            .query_row(
                "SELECT workspace_id, enabled, auto_analyze_on_transcribe, track_outcomes, track_meeting_progress, track_project_tracks
                 FROM tracking_settings
                 WHERE workspace_id = ?1",
                params![workspace_id],
                |r| {
                    Ok(TrackingSettings {
                        workspace_id: r.get(0)?,
                        enabled: r.get::<_, i64>(1)? != 0,
                        auto_analyze_on_transcribe: r.get::<_, i64>(2)? != 0,
                        track_outcomes: r.get::<_, i64>(3)? != 0,
                        track_meeting_progress: r.get::<_, i64>(4)? != 0,
                        track_project_tracks: r.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()?;

        Ok(row.unwrap_or_else(|| TrackingSettings::default_for_workspace(workspace_id)))
    }

    pub fn update_tracking_settings(
        &self,
        input: UpdateTrackingSettingsInput,
        now: DateTime<Utc>,
    ) -> VhResult<TrackingSettings> {
        let mut current = self.get_tracking_settings(&input.workspace_id)?;
        if let Some(v) = input.enabled {
            current.enabled = v;
        }
        if let Some(v) = input.auto_analyze_on_transcribe {
            current.auto_analyze_on_transcribe = v;
        }
        if let Some(v) = input.track_outcomes {
            current.track_outcomes = v;
        }
        if let Some(v) = input.track_meeting_progress {
            current.track_meeting_progress = v;
        }
        if let Some(v) = input.track_project_tracks {
            current.track_project_tracks = v;
        }

        let updated_at = now.to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO tracking_settings (
                workspace_id, enabled, auto_analyze_on_transcribe,
                track_outcomes, track_meeting_progress, track_project_tracks, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(workspace_id) DO UPDATE SET
                enabled = excluded.enabled,
                auto_analyze_on_transcribe = excluded.auto_analyze_on_transcribe,
                track_outcomes = excluded.track_outcomes,
                track_meeting_progress = excluded.track_meeting_progress,
                track_project_tracks = excluded.track_project_tracks,
                updated_at = excluded.updated_at",
            params![
                current.workspace_id,
                i32::from(current.enabled),
                i32::from(current.auto_analyze_on_transcribe),
                i32::from(current.track_outcomes),
                i32::from(current.track_meeting_progress),
                i32::from(current.track_project_tracks),
                updated_at,
            ],
        )?;

        Ok(current)
    }

    pub fn get_tracking_snapshot(
        &self,
        workspace_id: &str,
        capture_id: Option<&str>,
    ) -> VhResult<WorkspaceTrackingSnapshot> {
        let settings = self.get_tracking_settings(workspace_id)?;
        let conn = self.lock_conn()?;

        let active_capture_insight = match capture_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(cid) => conn
                .query_row(
                    "SELECT capture_id, workspace_id, outcomes_json, progress_status, progress_summary, progress_percent, project_tracks_json, analyzed_with, analyzed_at
                     FROM capture_insights
                     WHERE capture_id = ?1 AND workspace_id = ?2",
                    params![cid, workspace_id],
                    |r| {
                        let outcomes_json: String = r.get(2)?;
                        let progress_status: String = r.get(3)?;
                        let progress_summary: String = r.get(4)?;
                        let progress_percent: i64 = r.get(5)?;
                        let tracks_json: String = r.get(6)?;
                        Ok(CaptureAnalysisInsight {
                            capture_id: r.get(0)?,
                            workspace_id: r.get(1)?,
                            outcomes: serde_json::from_str(&outcomes_json).unwrap_or_default(),
                            progress: MeetingProgressSummary {
                                status: progress_status,
                                progress_percent: progress_percent.clamp(0, 100) as u8,
                                summary: progress_summary,
                            },
                            linked_track_names: serde_json::from_str(&tracks_json)
                                .unwrap_or_default(),
                            analyzed_with: r.get(7)?,
                            analyzed_at: r.get(8)?,
                        })
                    },
                )
                .optional()?,
            None => None,
        };

        let mut stmt = conn.prepare(
            "SELECT pt.id, pt.workspace_id, pt.name, pt.status, pt.progress_percent,
                    pt.latest_outcome, pt.last_capture_id, c.title, pt.updated_at
             FROM project_tracks pt
             LEFT JOIN captures c ON c.id = pt.last_capture_id
             WHERE pt.workspace_id = ?1
             ORDER BY pt.updated_at DESC, pt.name ASC",
        )?;
        let project_tracks = stmt
            .query_map(params![workspace_id], |r| {
                let pct: i64 = r.get(4)?;
                Ok(ProjectTrackSummary {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    name: r.get(2)?,
                    status: r.get(3)?,
                    progress_percent: pct.clamp(0, 100) as u8,
                    latest_outcome: r.get(5)?,
                    last_capture_id: r.get(6)?,
                    last_capture_title: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(WorkspaceTrackingSnapshot {
            settings,
            active_capture_insight,
            project_tracks,
        })
    }

    pub fn upsert_project_track(
        &self,
        workspace_id: &str,
        name: &str,
        status: &str,
        progress_percent: u8,
        latest_outcome: &str,
        now: DateTime<Utc>,
    ) -> VhResult<ProjectTrackSummary> {
        self.upsert_project_track_with_capture(
            workspace_id,
            name,
            status,
            progress_percent,
            latest_outcome,
            None,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_project_track_with_capture(
        &self,
        workspace_id: &str,
        name: &str,
        status: &str,
        progress_percent: u8,
        latest_outcome: &str,
        last_capture_id: Option<&str>,
        now: DateTime<Utc>,
    ) -> VhResult<ProjectTrackSummary> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(VhError::Validation(
                "Project track name cannot be empty".into(),
            ));
        }
        let normalized_status = status.trim().to_ascii_lowercase();
        if !VALID_TRACK_STATUSES.contains(&normalized_status.as_str()) {
            return Err(VhError::Validation(format!(
                "Invalid project track status '{status}'; expected one of: {}",
                VALID_TRACK_STATUSES.join(", ")
            )));
        }

        let clamped_pct = progress_percent.min(100);
        let outcome = latest_outcome.trim().to_string();
        let updated_at = now.to_rfc3339();
        let new_id = format!("trk-{}", Uuid::new_v4());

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

        conn.execute(
            "INSERT INTO project_tracks (
                id, workspace_id, name, status, progress_percent,
                latest_outcome, last_capture_id, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(workspace_id, name) DO UPDATE SET
                status = excluded.status,
                progress_percent = excluded.progress_percent,
                latest_outcome = CASE
                    WHEN TRIM(excluded.latest_outcome) != '' THEN excluded.latest_outcome
                    ELSE project_tracks.latest_outcome
                END,
                last_capture_id = COALESCE(excluded.last_capture_id, project_tracks.last_capture_id),
                updated_at = excluded.updated_at",
            params![
                new_id,
                workspace_id,
                trimmed_name,
                normalized_status,
                i64::from(clamped_pct),
                outcome,
                last_capture_id,
                updated_at,
            ],
        )?;

        let summary = conn.query_row(
            "SELECT pt.id, pt.workspace_id, pt.name, pt.status, pt.progress_percent,
                    pt.latest_outcome, pt.last_capture_id, c.title, pt.updated_at
             FROM project_tracks pt
             LEFT JOIN captures c ON c.id = pt.last_capture_id
             WHERE pt.workspace_id = ?1 AND pt.name = ?2",
            params![workspace_id, trimmed_name],
            |r| {
                let pct: i64 = r.get(4)?;
                Ok(ProjectTrackSummary {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    name: r.get(2)?,
                    status: r.get(3)?,
                    progress_percent: pct.clamp(0, 100) as u8,
                    latest_outcome: r.get(5)?,
                    last_capture_id: r.get(6)?,
                    last_capture_title: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            },
        )?;

        Ok(summary)
    }

    pub fn delete_project_track(&self, track_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM project_tracks WHERE id = ?1", params![track_id])?;
        if deleted == 0 {
            return Err(VhError::NotFound(format!(
                "Project track '{track_id}' not found"
            )));
        }
        Ok(())
    }

    pub async fn analyze_capture_transcript(
        &self,
        capture_id: &str,
        use_llm_if_configured: bool,
        now: DateTime<Utc>,
    ) -> VhResult<WorkspaceTrackingSnapshot> {
        let detail = self.get_capture_detail(capture_id, now)?;
        let settings = self.get_tracking_settings(&detail.workspace_id)?;
        if !settings.enabled {
            return Err(VhError::Validation(
                "Optional transcript analysis is disabled for this Workspace. Enable it in Tracking settings first."
                    .into(),
            ));
        }

        let snapshot_before = self.get_tracking_snapshot(&detail.workspace_id, Some(capture_id))?;
        let existing_tracks = snapshot_before.project_tracks;

        let has_content = detail.blocks.iter().any(|b| {
            !b.text.trim().is_empty()
                || b.editor_note
                    .as_deref()
                    .map(|n| !n.trim().is_empty())
                    .unwrap_or(false)
        });

        let (mut outcomes, mut progress, mut track_names, analyzed_with) = if !has_content {
            (
                Vec::new(),
                MeetingProgressSummary {
                    status: "not_started".into(),
                    progress_percent: 0,
                    summary: String::new(),
                },
                Vec::new(),
                "local_heuristic".to_string(),
            )
        } else if use_llm_if_configured {
            if let Some((provider_id, model)) = self.resolve_active_llm_for_tracking()? {
                match self
                    .run_llm_tracking_analysis(&detail, &existing_tracks, &provider_id, &model)
                    .await
                {
                    Ok(res) => res,
                    Err(_) => analyze_transcript_locally(&detail, &existing_tracks),
                }
            } else {
                analyze_transcript_locally(&detail, &existing_tracks)
            }
        } else {
            analyze_transcript_locally(&detail, &existing_tracks)
        };

        // Strictly respect sub-toggles
        if !settings.track_outcomes {
            outcomes.clear();
        }
        if !settings.track_meeting_progress {
            progress = MeetingProgressSummary {
                status: if has_content {
                    "in_progress".into()
                } else {
                    "not_started".into()
                },
                progress_percent: 0,
                summary: String::new(),
            };
        }
        if !settings.track_project_tracks {
            track_names.clear();
        }

        let analyzed_at = now.to_rfc3339();
        let outcomes_json = serde_json::to_string(&outcomes)?;
        let tracks_json = serde_json::to_string(&track_names)?;

        {
            let conn = self.lock_conn()?;
            conn.execute(
                "INSERT INTO capture_insights (
                    capture_id, workspace_id, outcomes_json, progress_status,
                    progress_summary, progress_percent, project_tracks_json,
                    analyzed_with, analyzed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(capture_id) DO UPDATE SET
                    outcomes_json = excluded.outcomes_json,
                    progress_status = excluded.progress_status,
                    progress_summary = excluded.progress_summary,
                    progress_percent = excluded.progress_percent,
                    project_tracks_json = excluded.project_tracks_json,
                    analyzed_with = excluded.analyzed_with,
                    analyzed_at = excluded.analyzed_at",
                params![
                    detail.id,
                    detail.workspace_id,
                    outcomes_json,
                    progress.status,
                    progress.summary,
                    i64::from(progress.progress_percent),
                    tracks_json,
                    analyzed_with,
                    analyzed_at,
                ],
            )?;
        }

        if settings.track_project_tracks {
            let track_status = match progress.status.as_str() {
                "blocked" => "blocked",
                "completed" => "completed",
                _ => "active",
            };
            let latest_outcome = outcomes
                .first()
                .map(|o| o.summary.clone())
                .unwrap_or_else(|| progress.summary.clone());
            for track_name in &track_names {
                let _ = self.upsert_project_track_with_capture(
                    &detail.workspace_id,
                    track_name,
                    track_status,
                    progress.progress_percent,
                    &latest_outcome,
                    Some(&detail.id),
                    now,
                )?;
            }
        }

        self.get_tracking_snapshot(&detail.workspace_id, Some(capture_id))
    }

    fn resolve_active_llm_for_tracking(&self) -> VhResult<Option<(String, String)>> {
        let cfg = self.load_llm_app_config()?;
        let Some(active_pid) = cfg
            .active_provider_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(canonical_provider_id)
        else {
            return Ok(None);
        };
        if active_pid == "offline_local" {
            return Ok(None);
        }
        let Some(preset) = find_provider_preset(&active_pid) else {
            return Ok(None);
        };
        let has_key = self.has_llm_provider_api_key(&active_pid)?;
        if preset.requires_api_key && !has_key {
            return Ok(None);
        }
        let model = cfg
            .active_model
            .clone()
            .or_else(|| {
                cfg.providers
                    .get(&active_pid)
                    .and_then(|p| p.selected_model.clone())
            })
            .unwrap_or(preset.default_model);
        Ok(Some((active_pid, model)))
    }

    async fn run_llm_tracking_analysis(
        &self,
        detail: &CaptureDetail,
        existing_tracks: &[ProjectTrackSummary],
        provider_id: &str,
        model: &str,
    ) -> VhResult<(
        Vec<CaptureOutcomeItem>,
        MeetingProgressSummary,
        Vec<String>,
        String,
    )> {
        let track_names_hint: Vec<&str> = existing_tracks.iter().map(|t| t.name.as_str()).collect();
        let transcript_text = detail
            .blocks
            .iter()
            .map(|b| format!("[start_ms={}] {}", b.start_ms, b.text))
            .collect::<Vec<_>>()
            .join("\n");

        let req = LlmCompletionRequest {
            provider_id: provider_id.to_string(),
            model: model.to_string(),
            system_prompt: "You analyze spoken transcripts into structured outcomes, meeting progress, and project track names. Return ONLY valid JSON: {\"outcomes\":[{\"kind\":\"outcome|decision|blocker\",\"summary\":\"...\",\"source_ms\":0}],\"progress\":{\"status\":\"on_track|in_progress|blocked|completed\",\"progress_percent\":50,\"summary\":\"...\"},\"project_tracks\":[\"TrackName\"]}".to_string(),
            user_prompt: format!(
                "Title: {}\nFolder: {}\nTags: {}\nExisting tracks: {:?}\n\nTranscript:\n{}",
                detail.title,
                detail.folder.as_deref().unwrap_or("none"),
                detail.tags.join(", "),
                track_names_hint,
                transcript_text
            ),
            max_tokens: 1024,
            temperature: 0.1,
        };

        let router = self.build_llm_router()?;
        let resp = router.complete(req).await?;
        let cleaned = strip_reasoning_think_tags(&resp.content);
        let json_slice = cleaned
            .find('{')
            .and_then(|s| cleaned.rfind('}').map(|e| &cleaned[s..=e]))
            .ok_or_else(|| VhError::Provider("Tracking LLM did not return JSON".into()))?;
        let val: Value = serde_json::from_str(json_slice)?;

        let mut outcomes = Vec::new();
        if let Some(arr) = val.get("outcomes").and_then(Value::as_array) {
            for (idx, item) in arr.iter().enumerate() {
                let summary = item
                    .get("summary")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if summary.is_empty() {
                    continue;
                }
                let raw_kind = item
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("outcome");
                let kind = match raw_kind {
                    "decision" | "blocker" | "outcome" => raw_kind.to_string(),
                    _ => "outcome".to_string(),
                };
                let source_ms = item
                    .get("source_ms")
                    .or_else(|| item.get("sourceMs"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .max(0);
                outcomes.push(CaptureOutcomeItem {
                    id: format!("out-{idx}-{}", Uuid::new_v4()),
                    kind,
                    summary: summary.to_string(),
                    source_ms,
                });
            }
        }

        let prog_obj = val.get("progress").and_then(Value::as_object);
        let raw_status = prog_obj
            .and_then(|p| p.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("in_progress");
        let status = match raw_status {
            "not_started" | "on_track" | "in_progress" | "blocked" | "completed" => {
                raw_status.to_string()
            }
            _ => "in_progress".to_string(),
        };
        let progress_percent = prog_obj
            .and_then(|p| {
                p.get("progress_percent")
                    .or_else(|| p.get("progressPercent"))
            })
            .and_then(Value::as_u64)
            .unwrap_or(50)
            .min(100) as u8;
        let prog_summary = prog_obj
            .and_then(|p| p.get("summary"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();

        let track_names = val
            .get("project_tracks")
            .or_else(|| val.get("projectTracks"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        Ok((
            outcomes,
            MeetingProgressSummary {
                status,
                progress_percent,
                summary: prog_summary,
            },
            track_names,
            format!("{}:{}", resp.provider_id, resp.model),
        ))
    }
}

fn analyze_transcript_locally(
    detail: &CaptureDetail,
    existing_tracks: &[ProjectTrackSummary],
) -> (
    Vec<CaptureOutcomeItem>,
    MeetingProgressSummary,
    Vec<String>,
    String,
) {
    let mut outcomes: Vec<CaptureOutcomeItem> = Vec::new();
    let mut decision_count = 0usize;
    let mut blocker_count = 0usize;
    let mut completion_count = 0usize;

    for blk in &detail.blocks {
        let mut candidates: Vec<&str> = Vec::new();
        if !blk.text.trim().is_empty() {
            candidates.push(blk.text.trim());
        }
        if let Some(ref note) = blk.editor_note {
            if !note.trim().is_empty() {
                candidates.push(note.trim());
            }
        }

        for raw in candidates {
            let lower = raw.to_ascii_lowercase();
            let is_blocker = [
                "blocker",
                "blocked",
                "stuck",
                "waiting on",
                "cannot",
                "can't",
                "failing",
                "broken",
            ]
            .iter()
            .any(|kw| lower.contains(kw));
            let is_decision = [
                "decided",
                "decision",
                "agreed",
                "approved",
                "confirmed",
                "we will",
                "we'll",
                "chosen",
                "freeze",
                "ship ",
            ]
            .iter()
            .any(|kw| lower.contains(kw));
            let is_completion = [
                "completed",
                "finished",
                "landed",
                "merged",
                "resolved",
                "done",
                "shipped",
                "ready",
            ]
            .iter()
            .any(|kw| lower.contains(kw));
            let is_outcome = is_completion
                || [
                    "outcome",
                    "action:",
                    "todo:",
                    "next step",
                    "deliverable",
                    "milestone",
                ]
                .iter()
                .any(|kw| lower.contains(kw));

            if is_completion {
                completion_count += 1;
            }
            if is_blocker {
                blocker_count += 1;
                if outcomes.len() < 8 {
                    outcomes.push(CaptureOutcomeItem {
                        id: format!("out-{}", Uuid::new_v4()),
                        kind: "blocker".into(),
                        summary: truncate_summary(raw, 180),
                        source_ms: blk.start_ms.max(0),
                    });
                }
            } else if is_decision {
                decision_count += 1;
                if outcomes.len() < 8 {
                    outcomes.push(CaptureOutcomeItem {
                        id: format!("out-{}", Uuid::new_v4()),
                        kind: "decision".into(),
                        summary: truncate_summary(raw, 180),
                        source_ms: blk.start_ms.max(0),
                    });
                }
            } else if is_outcome && outcomes.len() < 8 {
                outcomes.push(CaptureOutcomeItem {
                    id: format!("out-{}", Uuid::new_v4()),
                    kind: "outcome".into(),
                    summary: truncate_summary(raw, 180),
                    source_ms: blk.start_ms.max(0),
                });
            }
        }
    }

    if outcomes.is_empty() {
        if let Some(first_non_empty) = detail.blocks.iter().find(|b| !b.text.trim().is_empty()) {
            outcomes.push(CaptureOutcomeItem {
                id: format!("out-{}", Uuid::new_v4()),
                kind: "outcome".into(),
                summary: truncate_summary(first_non_empty.text.trim(), 180),
                source_ms: first_non_empty.start_ms.max(0),
            });
        }
    }

    let total_tasks = detail.tasks.len();
    let done_tasks = detail.tasks.iter().filter(|t| t.done).count();

    let (status, progress_percent) = if blocker_count > 0 && blocker_count >= decision_count {
        ("blocked".to_string(), 35_u8)
    } else if (completion_count > 0 && blocker_count == 0)
        || (total_tasks > 0 && done_tasks == total_tasks)
    {
        ("completed".to_string(), 100_u8)
    } else if decision_count > 0 || done_tasks > 0 {
        let base = if total_tasks > 0 {
            ((done_tasks * 100) / total_tasks).clamp(45, 90) as u8
        } else {
            70
        };
        ("on_track".to_string(), base)
    } else {
        ("in_progress".to_string(), 45_u8)
    };

    let progress_summary = format!(
        "{}: {} outcome/decision items, {} blockers across {} transcript blocks.",
        detail.title,
        outcomes.iter().filter(|o| o.kind != "blocker").count(),
        blocker_count,
        detail.blocks.len()
    );

    let mut combined_lower = detail.title.to_ascii_lowercase();
    for tag in &detail.tags {
        combined_lower.push(' ');
        combined_lower.push_str(&tag.to_ascii_lowercase());
    }
    for blk in &detail.blocks {
        combined_lower.push(' ');
        combined_lower.push_str(&blk.text.to_ascii_lowercase());
        if let Some(ref note) = blk.editor_note {
            combined_lower.push(' ');
            combined_lower.push_str(&note.to_ascii_lowercase());
        }
    }

    let mut track_names: Vec<String> = Vec::new();
    for existing in existing_tracks {
        if combined_lower.contains(&existing.name.to_ascii_lowercase())
            && !track_names
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&existing.name))
        {
            track_names.push(existing.name.clone());
        }
    }
    if let Some(ref folder) = detail.folder {
        let trimmed = folder.trim();
        if !trimmed.is_empty()
            && !track_names.iter().any(|t| t.eq_ignore_ascii_case(trimmed))
        {
            track_names.push(trimmed.to_string());
        }
    }
    for blk in &detail.blocks {
        for raw_line in blk.text.lines() {
            let trimmed = raw_line.trim();
            for prefix in ["Track:", "Project:", "track:", "project:"] {
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    let candidate = rest
                        .split(&['.', ',', ';', '\n'][..])
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !candidate.is_empty()
                        && !track_names.iter().any(|t| t.eq_ignore_ascii_case(candidate))
                    {
                        track_names.push(candidate.to_string());
                    }
                }
            }
        }
    }

    (
        outcomes,
        MeetingProgressSummary {
            status,
            progress_percent,
            summary: progress_summary,
        },
        track_names,
        "local_heuristic".to_string(),
    )
}

fn truncate_summary(raw: &str, max_chars: usize) -> String {
    let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = cleaned.chars().count();
    if count <= max_chars {
        cleaned
    } else {
        let prefix: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}
