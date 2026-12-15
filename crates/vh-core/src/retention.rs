//! Per-Area media Retention Policies and granular manual cleanup routines (Spec #8).
//!
//! CRITICAL DATA-SAFETY INVARIANT:
//! Automatic Retention Policy sweeps and manual cleanup routines MUST NEVER delete user-owned
//! external files (`media_storage_kind = 'linked'`) or any file outside `VhService::media_dir()`.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use crate::error::{VhError, VhResult};
use crate::models::{Area, CaptureDetail, MediaStorageKind};
use crate::service::{rebuild_capture_fts, VhService};

pub const RETENTION_AREAS: [Area; 4] = [
    Area::Meetings,
    Area::Conversations,
    Area::Recordings,
    Area::Journal,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaRetentionPolicy {
    pub workspace_id: String,
    pub area: Area,
    /// `None` means keep media forever (default for `Journal`).
    pub retain_days: Option<i64>,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionSweepReport {
    pub workspace_id: String,
    pub cleaned_capture_ids: Vec<String>,
    pub bytes_reclaimed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualCleanupMode {
    KeepTranscriptAndPolishOnly,
    KeepMediaOnly,
    RemoveCompletely,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualCleanupOutcome {
    pub capture_id: String,
    pub mode: ManualCleanupMode,
    pub capture: Option<CaptureDetail>,
    pub deleted_managed_media_file: bool,
}

pub fn default_retain_days_for_area(area: Area) -> Option<i64> {
    match area {
        Area::Meetings => Some(90),
        Area::Conversations => Some(60),
        Area::Recordings => Some(30),
        Area::Journal | Area::Unsorted => None,
    }
}

fn ensure_default_policies_in_conn(
    conn: &Connection,
    workspace_id: &str,
    now_rfc3339: &str,
) -> VhResult<()> {
    for area in RETENTION_AREAS {
        conn.execute(
            "INSERT OR IGNORE INTO area_retention_policies (workspace_id, area, retain_days, enabled, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4)",
            params![
                workspace_id,
                area.as_str(),
                default_retain_days_for_area(area),
                now_rfc3339
            ],
        )?;
    }
    Ok(())
}

/// Structural filesystem guard: returns `Ok(bytes_deleted)` ONLY if `storage_kind == Managed`
/// AND `candidate_path` resolves strictly inside `managed_media_dir`.
fn safely_delete_managed_media_file(
    managed_media_dir: &Path,
    storage_kind: MediaStorageKind,
    media_path: Option<&str>,
) -> VhResult<(bool, u64)> {
    // Hard invariant #1: NEVER touch linked or already-removed rows
    if storage_kind != MediaStorageKind::Managed {
        return Ok((false, 0));
    }
    let Some(raw_path) = media_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((false, 0));
    };

    let target = Path::new(raw_path);
    if !target.exists() {
        return Ok((false, 0));
    }

    // Hard invariant #2: Canonicalized path MUST reside strictly inside managed_media_dir
    let canonical_dir = managed_media_dir
        .canonicalize()
        .map_err(VhError::Io)?;
    let canonical_target = target.canonicalize().map_err(VhError::Io)?;

    if !canonical_target.starts_with(&canonical_dir) || canonical_target == canonical_dir {
        return Err(VhError::Validation(format!(
            "Refusing to delete media file '{}' outside managed archive directory '{}'",
            canonical_target.display(),
            canonical_dir.display()
        )));
    }

    let len = fs::metadata(&canonical_target).map(|m| m.len()).unwrap_or(0);
    fs::remove_file(&canonical_target)?;
    Ok((true, len))
}

impl VhService {
    pub fn list_retention_policies(
        &self,
        workspace_id: &str,
    ) -> VhResult<Vec<AreaRetentionPolicy>> {
        let conn = self.lock_conn()?;
        let now_str = Utc::now().to_rfc3339();
        ensure_default_policies_in_conn(&conn, workspace_id, &now_str)?;

        let mut stmt = conn.prepare(
            "SELECT workspace_id, area, retain_days, enabled, updated_at
             FROM area_retention_policies
             WHERE workspace_id = ?1",
        )?;
        let mut by_area: HashMap<String, AreaRetentionPolicy> = HashMap::new();
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, i64>(3)? != 0,
                r.get::<_, String>(4)?,
            ))
        })?;
        for row in rows {
            let (ws_id, area_str, retain_days, enabled, updated_at) = row?;
            let area = Area::from_str(&area_str)?;
            by_area.insert(
                area_str,
                AreaRetentionPolicy {
                    workspace_id: ws_id,
                    area,
                    retain_days,
                    enabled,
                    updated_at,
                },
            );
        }

        let ordered = RETENTION_AREAS
            .iter()
            .filter_map(|a| by_area.remove(a.as_str()))
            .collect();
        Ok(ordered)
    }

    pub fn update_retention_policy(
        &self,
        workspace_id: &str,
        area: Area,
        retain_days: Option<i64>,
        enabled: bool,
        now: DateTime<Utc>,
    ) -> VhResult<AreaRetentionPolicy> {
        if area == Area::Unsorted {
            return Err(VhError::Validation(
                "Unsorted inbox does not carry an automatic Area Retention Policy".into(),
            ));
        }
        if let Some(days) = retain_days {
            if days < 1 {
                return Err(VhError::Validation(
                    "Retention days must be at least 1 day, or None to keep forever".into(),
                ));
            }
        }

        let updated_at = now.to_rfc3339();
        let conn = self.lock_conn()?;
        ensure_default_policies_in_conn(&conn, workspace_id, &updated_at)?;

        conn.execute(
            "INSERT INTO area_retention_policies (workspace_id, area, retain_days, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(workspace_id, area) DO UPDATE SET
                retain_days = excluded.retain_days,
                enabled = excluded.enabled,
                updated_at = excluded.updated_at",
            params![
                workspace_id,
                area.as_str(),
                retain_days,
                i32::from(enabled),
                updated_at
            ],
        )?;

        Ok(AreaRetentionPolicy {
            workspace_id: workspace_id.to_string(),
            area,
            retain_days,
            enabled,
            updated_at,
        })
    }

    /// Executes an automatic per-Area Retention Policy sweep for `workspace_id`.
    ///
    /// Queries `WHERE media_storage_kind = 'managed' AND pinned = 0` EXCLUSIVELY so `Pinned`
    /// items and user-owned `Link in-place` (`linked`) external files are structurally immune.
    pub fn run_retention_sweep(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<RetentionSweepReport> {
        let policies = self.list_retention_policies(workspace_id)?;
        let active_policy_days: HashMap<&'static str, i64> = policies
            .into_iter()
            .filter_map(|p| {
                if p.enabled {
                    p.retain_days.map(|days| (p.area.as_str(), days))
                } else {
                    None
                }
            })
            .collect();

        let candidates: Vec<(String, Area, MediaStorageKind, bool, Option<String>, String)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare(
                "SELECT id, area, media_storage_kind, pinned, media_path, recorded_at
                 FROM captures
                 WHERE workspace_id = ?1
                   AND media_storage_kind = 'managed'
                   AND pinned = 0
                   AND area IN ('Meetings', 'Conversations', 'Recordings', 'Journal')",
            )?;
            let rows = stmt.query_map(params![workspace_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            let mut list = Vec::new();
            for r in rows {
                let (id, area_s, storage_s, pinned, media_path, recorded_at) = r?;
                list.push((
                    id,
                    Area::from_str(&area_s)?,
                    MediaStorageKind::from_str(&storage_s)?,
                    pinned,
                    media_path,
                    recorded_at,
                ));
            }
            list
        };

        let mut cleaned_capture_ids = Vec::new();
        let mut bytes_reclaimed: u64 = 0;

        for (capture_id, area, storage_kind, pinned, media_path, recorded_at) in candidates {
            // Double structural guard in Rust
            if pinned || storage_kind != MediaStorageKind::Managed {
                continue;
            }
            let Some(&retain_days) = active_policy_days.get(area.as_str()) else {
                continue;
            };
            let Ok(parsed_rec) = DateTime::parse_from_rfc3339(&recorded_at) else {
                continue;
            };
            let age = now.signed_duration_since(parsed_rec.with_timezone(&Utc));
            if age < Duration::days(retain_days) {
                continue;
            }

            let (_, reclaimed) = safely_delete_managed_media_file(
                self.media_dir(),
                storage_kind,
                media_path.as_deref(),
            )?;

            let conn = self.lock_conn()?;
            let updated = conn.execute(
                "UPDATE captures
                 SET media_storage_kind = 'removed',
                     media_path = NULL
                 WHERE id = ?1
                   AND media_storage_kind = 'managed'
                   AND pinned = 0",
                params![capture_id],
            )?;
            if updated > 0 {
                bytes_reclaimed += reclaimed;
                cleaned_capture_ids.push(capture_id);
            }
        }

        Ok(RetentionSweepReport {
            workspace_id: workspace_id.to_string(),
            cleaned_capture_ids,
            bytes_reclaimed,
        })
    }

    /// Performs explicit manual cleanup on a Capture:
    /// - `KeepTranscriptAndPolishOnly`: deletes managed media copy (or unlinks external file WITHOUT deleting it),
    ///   preserving 20 Hz waveform peaks, Transcript, Editor Notes, tasks, and Polish Outputs.
    /// - `KeepMediaOnly`: deletes Transcript blocks, Editor Notes, Polish Outputs, tasks, and speakers (rebuilding FTS)
    ///   while preserving the media file and 20 Hz waveform peaks.
    /// - `RemoveCompletely`: deletes the Capture row (and managed media copy ONLY if `managed`, never external `linked` files).
    pub fn manual_cleanup_capture(
        &self,
        capture_id: &str,
        mode: ManualCleanupMode,
        now: DateTime<Utc>,
    ) -> VhResult<ManualCleanupOutcome> {
        let (storage_kind, media_path): (MediaStorageKind, Option<String>) = {
            let conn = self.lock_conn()?;
            let row: (String, Option<String>) = conn
                .query_row(
                    "SELECT media_storage_kind, media_path FROM captures WHERE id = ?1",
                    params![capture_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;
            (MediaStorageKind::from_str(&row.0)?, row.1)
        };

        match mode {
            ManualCleanupMode::KeepTranscriptAndPolishOnly => {
                let (deleted_file, _) = safely_delete_managed_media_file(
                    self.media_dir(),
                    storage_kind,
                    media_path.as_deref(),
                )?;
                let conn = self.lock_conn()?;
                conn.execute(
                    "UPDATE captures SET media_storage_kind = 'removed', media_path = NULL WHERE id = ?1",
                    params![capture_id],
                )?;
                let detail = self.load_capture_detail_in_conn(&conn, capture_id, now)?;
                Ok(ManualCleanupOutcome {
                    capture_id: capture_id.to_string(),
                    mode,
                    capture: Some(detail),
                    deleted_managed_media_file: deleted_file,
                })
            }
            ManualCleanupMode::KeepMediaOnly => {
                let mut conn = self.lock_conn()?;
                let tx = conn.transaction()?;
                tx.execute(
                    "DELETE FROM editor_notes WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                tx.execute(
                    "DELETE FROM transcript_blocks WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                tx.execute(
                    "DELETE FROM polish_outputs WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                tx.execute(
                    "DELETE FROM tasks WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                tx.execute(
                    "DELETE FROM speakers WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                rebuild_capture_fts(&tx, capture_id)?;
                tx.commit()?;

                let detail = self.load_capture_detail_in_conn(&conn, capture_id, now)?;
                Ok(ManualCleanupOutcome {
                    capture_id: capture_id.to_string(),
                    mode,
                    capture: Some(detail),
                    deleted_managed_media_file: false,
                })
            }
            ManualCleanupMode::RemoveCompletely => {
                let (deleted_file, _) = safely_delete_managed_media_file(
                    self.media_dir(),
                    storage_kind,
                    media_path.as_deref(),
                )?;

                // Remove internal 16 kHz scratch WAVs if present
                for suffix in ["_mic_16k.wav", "_app_16k.wav"] {
                    let scratch = self.scratch_dir().join(format!("{capture_id}{suffix}"));
                    if scratch.exists() {
                        let _ = fs::remove_file(scratch);
                    }
                }

                let mut conn = self.lock_conn()?;
                let tx = conn.transaction()?;
                tx.execute(
                    "DELETE FROM archive_fts WHERE capture_id = ?1",
                    params![capture_id],
                )?;
                tx.execute("DELETE FROM captures WHERE id = ?1", params![capture_id])?;
                tx.commit()?;

                Ok(ManualCleanupOutcome {
                    capture_id: capture_id.to_string(),
                    mode,
                    capture: None,
                    deleted_managed_media_file: deleted_file,
                })
            }
        }
    }
}
