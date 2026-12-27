use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::capture::RecordingOrchestrator;
use crate::error::{VhError, VhResult};
use crate::models::{
    AccentKey, AppearanceState, AppliedSkillSummary, Area, CaptureDetail, CaptureFilter,
    CaptureKind, CaptureSortField, CaptureSortRule, CaptureSummary, DateGroup, FolderGroup,
    GroupedArchiveView, HistoryDateGroup, HorizonEvent, MediaStorageKind, MediaType,
    NewCaptureInput, PolishOutputSummary, PolishProfileSummary, SortDirection, SpeakerSummary,
    SuggestedDestination, TaskItem, TelemetrySnapshot, ThemeKey, TimelineSegment, TranscriptBlock,
    UpdateAppearanceInput, WorkbenchBootstrap, WorkspaceSummary,
};
use crate::pipewire_linux::default_platform_capture_source;
pub(crate) use crate::search::{ensure_fts_triggers, rebuild_capture_fts, search_capture_ids_fts_and_like};
use crate::seed;
use crate::source_rules::seed_default_source_rules_in_conn;
use crate::theme::{
    ensure_theme_css_file, read_theme_css, theme_css_path, watch_theme_css, write_theme_css,
    ThemeWatcherHandle,
};
use crate::traits::{AudioCaptureSource, SecretStore};
use crate::transcript::{interpolate_word_anchors, parse_or_interpolate_words};
use crate::transcription::TranscriptionRuntimeState;

#[derive(Debug, Clone)]
pub(crate) struct BlockEditBurstState {
    pub baseline_text: String,
    pub baseline_words_json: Option<String>,
    pub last_edit_at: std::time::Instant,
    pub burst_card_ids: Vec<String>,
}

#[derive(Clone)]
pub struct VhService {
    conn: Arc<Mutex<Connection>>,
    config_dir: PathBuf,
    media_dir: PathBuf,
    scratch_dir: PathBuf,
    secret_store: Arc<dyn SecretStore>,
    pub(crate) transcription_runtime: Arc<TranscriptionRuntimeState>,
    capture_source: Arc<dyn AudioCaptureSource>,
    recording_orchestrator: Arc<RecordingOrchestrator>,
    pub(crate) block_edit_bursts: Arc<Mutex<HashMap<String, BlockEditBurstState>>>,
}

impl VhService {
    pub fn open(db_path: impl AsRef<Path>, config_dir: impl AsRef<Path>) -> VhResult<Self> {
        let db_path = db_path.as_ref();
        let data_root = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| config_dir.as_ref().to_path_buf());
        std::fs::create_dir_all(&data_root)?;

        let media_dir = data_root.join("media");
        let scratch_dir = data_root.join("scratch");
        std::fs::create_dir_all(&media_dir)?;
        std::fs::create_dir_all(&scratch_dir)?;

        let config_dir = config_dir.as_ref().to_path_buf();
        ensure_theme_css_file(&config_dir)?;

        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(include_str!("schema.sql"))?;
        migrate_calendar_sources_table(&conn)?;
        migrate_captures_hybrid_notes_columns(&conn)?;
        ensure_fts_triggers(&conn)?;
        recover_orphaned_running_jobs(&conn)?;

        let mut service = Self {
            conn: Arc::new(Mutex::new(conn)),
            config_dir,
            media_dir,
            scratch_dir,
            secret_store: Arc::new(crate::secrets::SystemSecretStore::new()),
            transcription_runtime: Arc::new(TranscriptionRuntimeState::default()),
            capture_source: default_platform_capture_source(),
            recording_orchestrator: Arc::new(RecordingOrchestrator::new()),
            block_edit_bursts: Arc::new(Mutex::new(HashMap::new())),
        };
        service.discover_worker_binary_from_env();
        Ok(service)
    }

    pub(crate) fn clear_block_edit_burst(&self, block_id: &str) {
        if let Ok(mut guard) = self.block_edit_bursts.lock() {
            guard.remove(block_id);
        }
    }

    pub fn with_secret_store(mut self, secret_store: Arc<dyn SecretStore>) -> Self {
        self.secret_store = secret_store;
        self
    }

    pub fn with_capture_source(mut self, capture_source: Arc<dyn AudioCaptureSource>) -> Self {
        self.capture_source = capture_source;
        self
    }

    pub fn secret_store(&self) -> &Arc<dyn SecretStore> {
        &self.secret_store
    }

    pub fn capture_source(&self) -> &Arc<dyn AudioCaptureSource> {
        &self.capture_source
    }

    pub(crate) fn recording_orchestrator(&self) -> &Arc<RecordingOrchestrator> {
        &self.recording_orchestrator
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn media_dir(&self) -> &Path {
        &self.media_dir
    }

    pub fn scratch_dir(&self) -> &Path {
        &self.scratch_dir
    }

    pub fn data_root(&self) -> PathBuf {
        self.media_dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.config_dir.clone())
    }

    /// Updates the user's non-firewalled Hybrid Meeting Notes (`meeting_notes_md`),
    /// editable before, during, and after recording and merged during Polish.
    pub fn update_capture_meeting_notes(
        &self,
        capture_id: &str,
        content_md: &str,
    ) -> VhResult<CaptureDetail> {
        let now = Utc::now();
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE captures SET meeting_notes_md = ?1 WHERE id = ?2",
            params![content_md, capture_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Capture '{capture_id}' not found"
            )));
        }
        rebuild_capture_fts(&conn, capture_id)?;
        self.load_capture_detail_in_conn(&conn, capture_id, now)
    }

    /// Snapshots existing pre-meeting agenda notes before live recording begins so Polish
    /// can diff pre-call agenda vs. live meeting jottings.
    pub fn snapshot_pre_meeting_notes(&self, capture_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE captures
             SET pre_meeting_notes_snapshot = CASE
                 WHEN pre_meeting_notes_snapshot IS NULL AND TRIM(meeting_notes_md) != ''
                 THEN meeting_notes_md
                 ELSE pre_meeting_notes_snapshot
             END
             WHERE id = ?1",
            params![capture_id],
        )?;
        Ok(())
    }
    pub(crate) fn lock_conn(&self) -> VhResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| VhError::Concurrency("SQLite connection mutex poisoned".into()))
    }

    pub fn ensure_seeded(&self, now: DateTime<Utc>) -> VhResult<bool> {
        seed::seed_starter_archive(self, now)
    }

    // ========================================================================
    // Workspaces
    // ========================================================================

    pub fn create_workspace(&self, name: &str, now: DateTime<Utc>) -> VhResult<WorkspaceSummary> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation("Workspace name cannot be empty".into()));
        }
        let id = format!("ws-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO workspaces (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![id, trimmed, created_at],
        )?;

        // Seed default Spec #8 per-Area Retention Policies for this Workspace
        for (area, retain_days) in [
            ("Meetings", Some(90_i64)),
            ("Conversations", Some(60_i64)),
            ("Recordings", Some(30_i64)),
            ("Journal", None),
        ] {
            conn.execute(
                "INSERT OR IGNORE INTO area_retention_policies (workspace_id, area, retain_days, enabled, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4)",
                params![id, area, retain_days, created_at],
            )?;
        }

        // Seed default toggleable PipeWire Source Rules for this Workspace
        seed_default_source_rules_in_conn(&conn, &id, &created_at)?;

        // If no active workspace is selected yet, set this workspace active
        let current_active: Option<String> = conn
            .query_row(
                "SELECT active_workspace_id FROM app_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if current_active.is_none() {
            conn.execute(
                "UPDATE app_settings SET active_workspace_id = ?1 WHERE id = 1",
                params![id],
            )?;
        }

        Ok(WorkspaceSummary {
            id,
            name: trimmed.to_string(),
            capture_count: 0,
            unsorted_count: 0,
            created_at,
        })
    }

    pub fn list_workspaces(&self) -> VhResult<Vec<WorkspaceSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT w.id,
                    w.name,
                    w.created_at,
                    (SELECT COUNT(*) FROM captures c WHERE c.workspace_id = w.id) AS total_cnt,
                    (SELECT COUNT(*) FROM captures c WHERE c.workspace_id = w.id AND c.area = 'Unsorted') AS unsorted_cnt
             FROM workspaces w
             ORDER BY w.created_at ASC, w.name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WorkspaceSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
                capture_count: row.get::<_, i64>(3)? as usize,
                unsorted_count: row.get::<_, i64>(4)? as usize,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_active_workspace(&self, workspace_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![workspace_id],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(VhError::NotFound(format!(
                "Workspace '{workspace_id}' not found"
            )));
        }
        conn.execute(
            "UPDATE app_settings SET active_workspace_id = ?1 WHERE id = 1",
            params![workspace_id],
        )?;
        Ok(())
    }

    pub fn get_active_workspace_id(&self) -> VhResult<Option<String>> {
        let conn = self.lock_conn()?;
        let active: Option<String> = conn
            .query_row(
                "SELECT active_workspace_id FROM app_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if active.is_some() {
            return Ok(active);
        }
        let first: Option<String> = conn
            .query_row(
                "SELECT id FROM workspaces ORDER BY created_at ASC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(first)
    }

    // ========================================================================
    // Captures, Areas, Single-Folder, Multi-#Tag, Pinned & History
    // ========================================================================

    pub fn create_capture(
        &self,
        input: NewCaptureInput,
        now: DateTime<Utc>,
    ) -> VhResult<CaptureDetail> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(VhError::Validation("Capture title cannot be empty".into()));
        }
        let area = input.area.unwrap_or(Area::Unsorted);
        let sub_area = normalize_optional_str(input.sub_area);
        area.validate_sub_area(sub_area.as_deref())?;
        let folder = normalize_optional_str(input.folder);

        let id = format!("cap-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();
        let recorded_at = input.recorded_at.unwrap_or_else(|| created_at.clone());

        let (sug_area, sug_sub, sug_rule) = match &input.suggested_destination {
            Some(dest) => (
                Some(dest.area.as_str().to_string()),
                dest.sub_area.clone(),
                Some(dest.rule.clone()),
            ),
            None => (None, None, None),
        };

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;

            tx.execute(
                "INSERT INTO captures (
                    id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                    media_type, media_storage_kind, media_path, source_label, asr_model,
                    duration_ms, waveform_peaks_20hz, waveform_channels,
                    suggested_area, suggested_sub_area, suggested_rule,
                    recorded_at, created_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, 1,
                    ?16, ?17, ?18,
                    ?19, ?20
                )",
                params![
                    id,
                    input.workspace_id,
                    title,
                    input.capture_kind.as_str(),
                    area.as_str(),
                    sub_area,
                    folder,
                    i32::from(input.pinned),
                    input.media_type.as_str(),
                    input.media_storage_kind.as_str(),
                    input.media_path,
                    input.source_label,
                    input.asr_model,
                    input.duration_ms,
                    input.waveform_peaks_20hz,
                    sug_area,
                    sug_sub,
                    sug_rule,
                    recorded_at,
                    created_at,
                ],
            )?;

            // Speakers (only persisted for Capture-Meeting)
            let mut slot_to_speaker_id: HashMap<String, String> = HashMap::new();
            if input.capture_kind == CaptureKind::CaptureMeeting {
                for spk in &input.speakers {
                    let spk_id = format!("spk-{}", Uuid::new_v4());
                    let computed_talk_ms = spk.talk_ms.unwrap_or_else(|| {
                        input
                            .blocks
                            .iter()
                            .filter(|b| b.speaker_slot_id.as_deref() == Some(spk.slot_id.as_str()))
                            .map(|b| (b.end_ms - b.start_ms).max(0))
                            .sum()
                    });
                    tx.execute(
                        "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            spk_id,
                            id,
                            spk.slot_id,
                            spk.name,
                            i32::from(spk.is_self),
                            spk.color_var,
                            computed_talk_ms,
                        ],
                    )?;
                    slot_to_speaker_id.insert(spk.slot_id.clone(), spk_id);
                }
            }

            // Transcript blocks
            for (idx, blk) in input.blocks.iter().enumerate() {
                let blk_id = format!("blk-{}", Uuid::new_v4());
                let speaker_id = if input.capture_kind == CaptureKind::CaptureMeeting {
                    blk.speaker_slot_id
                        .as_ref()
                        .and_then(|slot| slot_to_speaker_id.get(slot))
                        .cloned()
                } else {
                    None
                };
                let words = interpolate_word_anchors(&blk.text, blk.start_ms, blk.end_ms);
                let words_json = serde_json::to_string(&words)?;
                tx.execute(
                    "INSERT INTO transcript_blocks (id, capture_id, seq, start_ms, end_ms, speaker_id, text, words_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        blk_id,
                        id,
                        idx as i64,
                        blk.start_ms,
                        blk.end_ms,
                        speaker_id,
                        blk.text,
                        words_json,
                    ],
                )?;
            }

            // Tags
            for raw_tag in &input.tags {
                if let Some(tag_name) = normalize_tag(raw_tag) {
                    attach_tag_in_conn(&tx, &input.workspace_id, &id, &tag_name)?;
                }
            }

            rebuild_capture_fts(&tx, &id)?;
            tx.commit()?;
        }

        self.get_capture_detail(&id, now)
    }

    pub fn get_capture_detail(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<CaptureDetail> {
        let conn = self.lock_conn()?;
        self.load_capture_detail_in_conn(&conn, capture_id, now)
    }

    pub(crate) fn load_capture_detail_in_conn(
        &self,
        conn: &Connection,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<CaptureDetail> {
        let row = conn
            .query_row(
                "SELECT id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                        media_type, media_storage_kind, media_path, source_label, asr_model,
                        duration_ms, waveform_peaks_20hz, waveform_channels,
                        suggested_area, suggested_sub_area, suggested_rule, recorded_at,
                        meeting_notes_md, pre_meeting_notes_snapshot
                 FROM captures WHERE id = ?1",
                params![capture_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, i64>(7)? != 0,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, Option<String>>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, i64>(13)?,
                        r.get::<_, Vec<u8>>(14)?,
                        r.get::<_, i64>(15)?,
                        r.get::<_, Option<String>>(16)?,
                        r.get::<_, Option<String>>(17)?,
                        r.get::<_, Option<String>>(18)?,
                        r.get::<_, String>(19)?,
                        r.get::<_, Option<String>>(20)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(21)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        let capture_kind = CaptureKind::from_str(&row.3)?;
        let area = Area::from_str(&row.4)?;
        let media_type = MediaType::from_str(&row.8)?;
        let media_storage_kind = MediaStorageKind::from_str(&row.9)?;
        let duration_ms = row.13;
        let recorded_at = row.19;
        let date_group = classify_date_group(&recorded_at, now);

        let suggested_destination = match (row.16, row.18) {
            (Some(area_str), Some(rule)) => Some(SuggestedDestination {
                area: Area::from_str(&area_str)?,
                sub_area: row.17,
                rule,
            }),
            _ => None,
        };

        let tags = load_capture_tags(conn, capture_id)?;

        // Blocks + optional Editor Notes + word anchors + healed history
        let mut blk_stmt = conn.prepare(
            "SELECT b.id, b.capture_id, b.seq, b.start_ms, b.end_ms, b.speaker_id, b.text, n.text, b.words_json, b.healed_history_json
             FROM transcript_blocks b
             LEFT JOIN editor_notes n ON n.block_id = b.id
             WHERE b.capture_id = ?1
             ORDER BY b.seq ASC, b.start_ms ASC",
        )?;
        let blocks: Vec<TranscriptBlock> = blk_stmt
            .query_map(params![capture_id], |r| {
                let start_ms: i64 = r.get(3)?;
                let end_ms: i64 = r.get(4)?;
                let text: String = r.get(6)?;
                let words_json: Option<String> = r.get(8)?;
                let healed_history_json: Option<String> = r.get(9)?;
                let words =
                    parse_or_interpolate_words(words_json.as_deref(), &text, start_ms, end_ms);
                let healed_history =
                    crate::memory::parse_healed_history(healed_history_json.as_deref());
                Ok(TranscriptBlock {
                    id: r.get(0)?,
                    capture_id: r.get(1)?,
                    seq: r.get(2)?,
                    start_ms,
                    end_ms,
                    speaker_id: if capture_kind == CaptureKind::CaptureMeeting {
                        r.get(5)?
                    } else {
                        None
                    },
                    text,
                    editor_note: r.get(7)?,
                    words,
                    healed_history,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        // Speakers & timeline segments strictly for Capture-Meeting
        let (speakers, timeline_segments) = if capture_kind == CaptureKind::CaptureMeeting {
            compute_meeting_speakers_and_timeline(conn, capture_id, duration_ms, &blocks)?
        } else {
            (Vec::new(), Vec::new())
        };

        // Polish outputs
        let mut po_stmt = conn.prepare(
            "SELECT id, capture_id, profile_id, profile_name, version_num, provider, model,
                    tokens_used, summary, content_md, created_at
             FROM polish_outputs
             WHERE capture_id = ?1
             ORDER BY version_num DESC, created_at DESC",
        )?;
        let polish_outputs: Vec<PolishOutputSummary> = po_stmt
            .query_map(params![capture_id], |r| {
                Ok(PolishOutputSummary {
                    id: r.get(0)?,
                    capture_id: r.get(1)?,
                    profile_id: r.get(2)?,
                    profile_name: r.get(3)?,
                    version_num: r.get(4)?,
                    provider: r.get(5)?,
                    model: r.get(6)?,
                    tokens_used: r.get(7)?,
                    summary: r.get(8)?,
                    content_md: r.get(9)?,
                    created_at: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        // Tasks for this Capture
        let title_clone = row.2.clone();
        let mut task_stmt = conn.prepare(
            "SELECT id, workspace_id, capture_id, source_ms, text, owner, done
             FROM tasks
             WHERE capture_id = ?1
             ORDER BY done ASC, source_ms ASC",
        )?;
        let tasks: Vec<TaskItem> = task_stmt
            .query_map(params![capture_id], |r| {
                Ok(TaskItem {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    capture_id: r.get(2)?,
                    capture_title: title_clone.clone(),
                    source_ms: r.get(3)?,
                    text: r.get(4)?,
                    owner: r.get(5)?,
                    done: r.get::<_, i64>(6)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut applied_skills = Vec::new();
        if let Ok(mut sk_stmt) = conn.prepare(
            "SELECT sa.skill_id, hs.name, sa.stage, sa.feedback
             FROM skill_applications sa
             JOIN harness_skills hs ON hs.id = sa.skill_id
             WHERE sa.capture_id = ?1
             ORDER BY sa.applied_at DESC",
        ) {
            if let Ok(rows) = sk_stmt.query_map(params![capture_id], |r| {
                Ok(AppliedSkillSummary {
                    skill_id: r.get(0)?,
                    skill_name: r.get(1)?,
                    stage: r.get(2)?,
                    feedback: r.get(3)?,
                })
            }) {
                for r in rows.flatten() {
                    applied_skills.push(r);
                }
            }
        }

        let media_size_bytes = row
            .10
            .as_deref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len());

        Ok(CaptureDetail {
            id: row.0,
            workspace_id: row.1,
            title: row.2,
            capture_kind,
            area,
            sub_area: row.5,
            folder: row.6,
            pinned: row.7,
            media_type,
            media_storage_kind,
            media_path: row.10,
            media_size_bytes,
            source_label: row.11,
            asr_model: row.12,
            duration_ms,
            waveform_peaks_20hz: row.14,
            waveform_channels: row.15,
            suggested_destination,
            tags,
            recorded_at,
            date_group,
            speakers,
            timeline_segments,
            blocks,
            polish_outputs,
            tasks,
            meeting_notes_md: row.20,
            pre_meeting_notes_snapshot: row.21,
            applied_skills,
        })
    }

    pub fn list_captures(
        &self,
        filter: &CaptureFilter,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<CaptureSummary>> {
        let conn = self.lock_conn()?;
        self.list_captures_in_conn(&conn, filter, now)
    }

    fn list_captures_in_conn(
        &self,
        conn: &Connection,
        filter: &CaptureFilter,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<CaptureSummary>> {
        let fts_ids = if let Some(raw_q) = &filter.search_query {
            let q = raw_q.trim();
            if q.is_empty() {
                None
            } else {
                Some(search_capture_ids_fts_and_like(
                    conn,
                    &filter.workspace_id,
                    q,
                )?)
            }
        } else {
            None
        };

        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                    media_type, media_storage_kind, duration_ms, recorded_at
             FROM captures
             WHERE workspace_id = ?1
             ORDER BY recorded_at DESC, created_at DESC",
        )?;

        let raw_rows = stmt.query_map(params![filter.workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, i64>(7)? != 0,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, i64>(10)?,
                r.get::<_, String>(11)?,
            ))
        })?;

        let bucket = filter
            .bucket
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("All");
        let sub_area_filter = filter
            .sub_area
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "All");
        let folder_filter = filter
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let tag_filter = filter.tag.as_deref().and_then(normalize_tag);

        let mut summaries = Vec::new();
        for row_res in raw_rows {
            let r = row_res?;
            let id = r.0;
            if let Some(allowed) = &fts_ids {
                if !allowed.contains(&id) {
                    continue;
                }
            }
            let area = Area::from_str(&r.4)?;
            let sub_area = r.5;
            let folder = r.6;
            let pinned = r.7;

            if filter.pinned_only && !pinned {
                continue;
            }
            if let Some(expected_folder) = folder_filter {
                if folder.as_deref() != Some(expected_folder) {
                    continue;
                }
            }
            if bucket != "All" && area.as_str() != bucket {
                continue;
            }
            if let Some(expected_sub) = sub_area_filter {
                if sub_area.as_deref() != Some(expected_sub) {
                    continue;
                }
            }

            let tags = load_capture_tags(conn, &id)?;
            if let Some(ref wanted_tag) = tag_filter {
                if !tags.iter().any(|t| t == wanted_tag) {
                    continue;
                }
            }

            let recorded_at = r.11;
            let speaker_names = load_capture_speaker_names(conn, &id)?;
            summaries.push(CaptureSummary {
                id,
                workspace_id: r.1,
                title: r.2,
                capture_kind: CaptureKind::from_str(&r.3)?,
                area,
                sub_area,
                folder,
                pinned,
                media_type: MediaType::from_str(&r.8)?,
                media_storage_kind: MediaStorageKind::from_str(&r.9)?,
                duration_ms: r.10,
                tags,
                speaker_names,
                date_group: classify_date_group(&recorded_at, now),
                recorded_at,
            });
        }

        sort_capture_summaries(&mut summaries, &filter.sort_rules);

        Ok(summaries)
    }

    pub fn list_grouped_archive(
        &self,
        filter: &CaptureFilter,
        now: DateTime<Utc>,
    ) -> VhResult<GroupedArchiveView> {
        let conn = self.lock_conn()?;
        let filtered = self.list_captures_in_conn(&conn, filter, now)?;
        let sorted_captures = filtered.clone();

        let mut pinned = Vec::new();
        let mut by_date: BTreeMap<DateGroup, Vec<CaptureSummary>> = BTreeMap::new();

        for item in &filtered {
            if item.pinned {
                pinned.push(item.clone());
            } else {
                by_date.entry(item.date_group).or_default().push(item.clone());
            }
        }

        // Folders across the filtered view (or all folders in Workspace when browsing All without folder filter)
        let folder_source = if filter.bucket.as_deref().unwrap_or("All") == "All"
            && filter.folder.is_none()
            && filter
                .search_query
                .as_deref()
                .map_or(true, |s| s.trim().is_empty())
        {
            self.list_captures_in_conn(
                &conn,
                &CaptureFilter {
                    workspace_id: filter.workspace_id.clone(),
                    bucket: Some("All".into()),
                    tag: filter.tag.clone(),
                    sort_rules: filter.sort_rules.clone(),
                    ..Default::default()
                },
                now,
            )?
        } else {
            filtered
        };

        let mut folder_map: BTreeMap<String, Vec<CaptureSummary>> = BTreeMap::new();
        for item in folder_source {
            if let Some(ref f) = item.folder {
                folder_map.entry(f.clone()).or_default().push(item);
            }
        }
        let folders = folder_map
            .into_iter()
            .map(|(name, captures)| FolderGroup { name, captures })
            .collect();

        let history_groups = by_date
            .into_iter()
            .map(|(group, captures)| HistoryDateGroup { group, captures })
            .collect();

        Ok(GroupedArchiveView {
            pinned,
            folders,
            history_groups,
            sorted_captures,
        })
    }

    pub fn update_capture_organization(
        &self,
        capture_id: &str,
        area: Area,
        sub_area: Option<String>,
        folder: Option<String>,
    ) -> VhResult<CaptureDetail> {
        let normalized_sub = if area == Area::Unsorted {
            None
        } else {
            normalize_optional_str(sub_area)
        };
        area.validate_sub_area(normalized_sub.as_deref())?;
        let normalized_folder = normalize_optional_str(folder);

        let now = Utc::now();
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE captures
             SET area = ?1,
                 sub_area = ?2,
                 folder = ?3,
                 suggested_area = CASE WHEN ?1 != 'Unsorted' THEN NULL ELSE suggested_area END,
                 suggested_sub_area = CASE WHEN ?1 != 'Unsorted' THEN NULL ELSE suggested_sub_area END,
                 suggested_rule = CASE WHEN ?1 != 'Unsorted' THEN NULL ELSE suggested_rule END
             WHERE id = ?4",
            params![area.as_str(), normalized_sub, normalized_folder, capture_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Capture '{capture_id}' not found"
            )));
        }
        self.load_capture_detail_in_conn(&conn, capture_id, now)
    }

    pub fn set_capture_pinned(&self, capture_id: &str, pinned: bool) -> VhResult<bool> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE captures SET pinned = ?1 WHERE id = ?2",
            params![i32::from(pinned), capture_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Capture '{capture_id}' not found"
            )));
        }
        Ok(pinned)
    }

    pub fn attach_tag(&self, capture_id: &str, raw_tag: &str) -> VhResult<Vec<String>> {
        let tag_name = normalize_tag(raw_tag)
            .ok_or_else(|| VhError::Validation("Tag name cannot be empty".into()))?;
        let conn = self.lock_conn()?;
        let workspace_id: String = conn
            .query_row(
                "SELECT workspace_id FROM captures WHERE id = ?1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        attach_tag_in_conn(&conn, &workspace_id, capture_id, &tag_name)?;
        rebuild_capture_fts(&conn, capture_id)?;
        load_capture_tags(&conn, capture_id)
    }

    pub fn detach_tag(&self, capture_id: &str, raw_tag: &str) -> VhResult<Vec<String>> {
        let Some(tag_name) = normalize_tag(raw_tag) else {
            let conn = self.lock_conn()?;
            return load_capture_tags(&conn, capture_id);
        };
        let conn = self.lock_conn()?;
        let workspace_id: String = conn
            .query_row(
                "SELECT workspace_id FROM captures WHERE id = ?1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        conn.execute(
            "DELETE FROM capture_tags
             WHERE capture_id = ?1
               AND tag_id IN (SELECT id FROM tags WHERE workspace_id = ?2 AND name = ?3)",
            params![capture_id, workspace_id, tag_name],
        )?;
        rebuild_capture_fts(&conn, capture_id)?;
        load_capture_tags(&conn, capture_id)
    }

    pub fn list_workspace_tags(&self, workspace_id: &str) -> VhResult<Vec<String>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT t.name
             FROM tags t
             INNER JOIN capture_tags ct ON ct.tag_id = t.id
             WHERE t.workspace_id = ?1
             ORDER BY t.name ASC",
        )?;
        let tags = stmt
            .query_map(params![workspace_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(tags)
    }

    // ========================================================================
    // Polish Profiles, Tasks & Telemetry
    // (Transcript editing, speaker ops & Editor Notes live in transcript.rs)
    // ========================================================================

    pub fn ensure_builtin_profiles(&self, now: DateTime<Utc>) -> VhResult<()> {
        self.ensure_builtin_profiles_impl(now)
    }

    pub fn list_polish_profiles(
        &self,
        workspace_id: Option<&str>,
    ) -> VhResult<Vec<PolishProfileSummary>> {
        self.list_polish_profiles_impl(workspace_id)
    }

    pub fn run_starter_polish(
        &self,
        capture_id: &str,
        profile_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<PolishOutputSummary> {
        let conn = self.lock_conn()?;
        let (title, capture_kind): (String, String) = conn
            .query_row(
                "SELECT title, capture_kind FROM captures WHERE id = ?1",
                params![capture_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        let (profile_name, provider, model): (String, String, String) = conn
            .query_row(
                "SELECT name, default_provider, default_model FROM polish_profiles WHERE id = ?1",
                params![profile_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .unwrap_or_else(|| {
                (
                    "Meeting Distill & Tasks".into(),
                    "openai_compat".into(),
                    "deepseek-chat".into(),
                )
            });

        let next_version: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version_num), 0) + 1 FROM polish_outputs WHERE capture_id = ?1",
            params![capture_id],
            |r| r.get(0),
        )?;

        let block_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transcript_blocks WHERE capture_id = ?1",
            params![capture_id],
            |r| r.get(0),
        )?;
        let lead_snippet: String = conn
            .query_row(
                "SELECT text FROM transcript_blocks WHERE capture_id = ?1 ORDER BY seq ASC LIMIT 1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| title.clone());
        let excerpt: String = lead_snippet.chars().take(120).collect();

        let id = format!("po-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();
        let tokens_used = 420 + block_count * 85;
        let summary = format!(
            "Non-destructive {profile_name} (v{next_version}) synthesized from {block_count} time-aligned {capture_kind} blocks (\"{excerpt}\"). The spoken Transcript remains untouched."
        );
        let content_md = format!(
            "- Evaluated {block_count} source time blocks in `{title}`.\n- Stored as sibling tab `{profile_name} · v{next_version}` alongside `Transcript`."
        );

        conn.execute(
            "INSERT INTO polish_outputs
                (id, capture_id, profile_id, profile_name, version_num, provider, model, tokens_used, summary, content_md, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                capture_id,
                profile_id,
                profile_name,
                next_version,
                provider,
                model,
                tokens_used,
                summary,
                content_md,
                created_at,
            ],
        )?;
        rebuild_capture_fts(&conn, capture_id)?;

        Ok(PolishOutputSummary {
            id,
            capture_id: capture_id.to_string(),
            profile_id: Some(profile_id.to_string()),
            profile_name,
            version_num: next_version,
            provider,
            model,
            tokens_used,
            summary,
            content_md,
            created_at,
        })
    }

    pub fn toggle_task(&self, task_id: &str, done: bool) -> VhResult<TaskItem> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE tasks SET done = ?1 WHERE id = ?2",
            params![i32::from(done), task_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!("Task '{task_id}' not found")));
        }
        let item = conn.query_row(
            "SELECT t.id, t.workspace_id, t.capture_id, c.title, t.source_ms, t.text, t.owner, t.done
             FROM tasks t
             INNER JOIN captures c ON c.id = t.capture_id
             WHERE t.id = ?1",
            params![task_id],
            |r| {
                Ok(TaskItem {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    capture_id: r.get(2)?,
                    capture_title: r.get(3)?,
                    source_ms: r.get(4)?,
                    text: r.get(5)?,
                    owner: r.get(6)?,
                    done: r.get::<_, i64>(7)? != 0,
                })
            },
        )?;
        Ok(item)
    }

    pub fn list_workspace_open_tasks(&self, workspace_id: &str) -> VhResult<Vec<TaskItem>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT t.id, t.workspace_id, t.capture_id, c.title, t.source_ms, t.text, t.owner, t.done
             FROM tasks t
             INNER JOIN captures c ON c.id = t.capture_id
             WHERE t.workspace_id = ?1 AND t.done = 0
             ORDER BY t.created_at DESC, t.source_ms ASC",
        )?;
        let out = stmt
            .query_map(params![workspace_id], |r| {
                Ok(TaskItem {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    capture_id: r.get(2)?,
                    capture_title: r.get(3)?,
                    source_ms: r.get(4)?,
                    text: r.get(5)?,
                    owner: r.get(6)?,
                    done: r.get::<_, i64>(7)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(out)
    }

    // ========================================================================
    // Appearance & User CSS Canvas (~/.config/voice-harness/theme.css)
    // ========================================================================

    pub fn get_appearance(&self) -> VhResult<AppearanceState> {
        let conn = self.lock_conn()?;
        let (theme_s, accent_s, tile_opacity, glass_blur): (String, String, f64, i64) = conn
            .query_row(
                "SELECT theme, accent, tile_opacity, glass_blur FROM app_settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        drop(conn);

        let custom_css = read_theme_css(&self.config_dir)?;
        let path_str = theme_css_path(&self.config_dir)
            .to_string_lossy()
            .into_owned();

        Ok(AppearanceState {
            theme: ThemeKey::from_str(&theme_s)?,
            accent: AccentKey::from_str(&accent_s)?,
            tile_opacity,
            glass_blur,
            custom_css,
            theme_css_path: path_str,
        })
    }

    pub fn update_appearance(&self, input: UpdateAppearanceInput) -> VhResult<AppearanceState> {
        if let Some(opacity) = input.tile_opacity {
            if !(0.20..=1.0).contains(&opacity) {
                return Err(VhError::Validation(
                    "tile_opacity must be between 0.20 and 1.0".into(),
                ));
            }
        }
        if let Some(blur) = input.glass_blur {
            if !(0..=64).contains(&blur) {
                return Err(VhError::Validation(
                    "glass_blur must be between 0 and 64 px".into(),
                ));
            }
        }

        {
            let conn = self.lock_conn()?;
            if let Some(theme) = input.theme {
                conn.execute(
                    "UPDATE app_settings SET theme = ?1 WHERE id = 1",
                    params![theme.as_str()],
                )?;
            }
            if let Some(accent) = input.accent {
                conn.execute(
                    "UPDATE app_settings SET accent = ?1 WHERE id = 1",
                    params![accent.as_str()],
                )?;
            }
            if let Some(opacity) = input.tile_opacity {
                conn.execute(
                    "UPDATE app_settings SET tile_opacity = ?1 WHERE id = 1",
                    params![opacity],
                )?;
            }
            if let Some(blur) = input.glass_blur {
                conn.execute(
                    "UPDATE app_settings SET glass_blur = ?1 WHERE id = 1",
                    params![blur],
                )?;
            }
        }

        if let Some(ref css) = input.custom_css {
            write_theme_css(&self.config_dir, css)?;
        }

        self.get_appearance()
    }

    pub fn watch_theme_css<F>(&self, on_change: F) -> VhResult<ThemeWatcherHandle>
    where
        F: Fn(String) + Send + 'static,
    {
        watch_theme_css(&self.config_dir, on_change)
    }

    // ========================================================================
    // Workbench Bootstrap & Telemetry
    // ========================================================================

    pub fn get_telemetry(&self, workspace_id: &str, active_model: Option<&str>) -> VhResult<TelemetrySnapshot> {
        let conn = self.lock_conn()?;
        let sql_polish_tokens: i64 = conn.query_row(
            "SELECT COALESCE(SUM(po.tokens_used), 0)
             FROM polish_outputs po
             INNER JOIN captures c ON c.id = po.capture_id
             WHERE c.workspace_id = ?1",
            params![workspace_id],
            |r| r.get(0),
        )?;
        let tracked_polish_tokens = Self::load_llm_app_config_in_conn(&conn)
            .ok()
            .and_then(|c| c.session_polish_tokens_by_workspace.get(workspace_id).copied())
            .unwrap_or(0);
        let session_polish_tokens = sql_polish_tokens.max(tracked_polish_tokens);
        let vocab_term_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_vocab WHERE workspace_id = ?1 AND status = 'active'",
            params![workspace_id],
            |r| r.get(0),
        )?;
        let pending_memory_cards: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_vocab WHERE workspace_id = ?1 AND status = 'pending_card'",
            params![workspace_id],
            |r| r.get(0),
        )?;
        let context_source_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspace_context_sources WHERE workspace_id = ?1 AND enabled = 1",
            params![workspace_id],
            |r| r.get(0),
        )?;
        drop(conn);

        let last_tx = self.latest_transcription_telemetry();
        let resolved_model = active_model
            .map(str::to_string)
            .or_else(|| last_tx.as_ref().map(|t| t.active_model.clone()))
            .unwrap_or_else(|| "cohere-transcribe-2.0 · Q8_0 (CPU)".to_string());
        let resolved_rtf = last_tx
            .map(|t| t.cpu_rtf_label)
            .unwrap_or_else(|| "CPU 38x RTF · 612 MiB".to_string());

        Ok(TelemetrySnapshot {
            active_model: resolved_model,
            cpu_rtf_label: resolved_rtf,
            session_polish_tokens,
            vocab_term_count: vocab_term_count as usize,
            context_source_count: context_source_count as usize,
            pending_memory_cards: pending_memory_cards as usize,
        })
    }

    pub fn get_workbench_bootstrap(&self, now: DateTime<Utc>) -> VhResult<WorkbenchBootstrap> {
        self.ensure_seeded(now)?;
        let workspaces = self.list_workspaces()?;
        let active_workspace_id = self
            .get_active_workspace_id()?
            .or_else(|| workspaces.first().map(|w| w.id.clone()))
            .ok_or_else(|| VhError::NotFound("No workspace available".into()))?;

        let appearance = self.get_appearance()?;
        let filter = CaptureFilter {
            workspace_id: active_workspace_id.clone(),
            bucket: Some("All".into()),
            ..Default::default()
        };
        let archive = self.list_grouped_archive(&filter, now)?;
        let workspace_tags = self.list_workspace_tags(&active_workspace_id)?;

        let first_capture_id = archive
            .pinned
            .first()
            .map(|c| c.id.clone())
            .or_else(|| {
                archive
                    .history_groups
                    .first()
                    .and_then(|g| g.captures.first())
                    .map(|c| c.id.clone())
            });
        let active_capture = match first_capture_id {
            Some(ref cid) => Some(self.get_capture_detail(cid, now)?),
            None => None,
        };

        let polish_profiles = self.list_polish_profiles(Some(&active_workspace_id))?;
        let workspace_open_tasks = self.list_workspace_open_tasks(&active_workspace_id)?;
        let telemetry = self.get_telemetry(
            &active_workspace_id,
            active_capture.as_ref().map(|c| c.asr_model.as_str()),
        )?;

        let horizon_events = vec![
            HorizonEvent {
                id: "hz-live-discord".into(),
                title: "Discord · #e1-architecture".into(),
                time_label: "Live now".into(),
                source_hint: "PipeWire stream detected".into(),
                is_live: true,
                default_area: Area::Meetings,
                default_sub_area: Some("Work".into()),
            },
            HorizonEvent {
                id: "hz-ux-checkin".into(),
                title: "Wayland Shell & Retention Review".into(),
                time_label: "17:30".into(),
                source_hint: "Local schedule".into(),
                is_live: false,
                default_area: Area::Meetings,
                default_sub_area: Some("Work".into()),
            },
            HorizonEvent {
                id: "hz-worker-ipc".into(),
                title: "Rust Worker IPC & Model Tiering".into(),
                time_label: "Tomorrow, 10:00".into(),
                source_hint: "Local schedule".into(),
                is_live: false,
                default_area: Area::Meetings,
                default_sub_area: Some("Professional".into()),
            },
        ];

        Ok(WorkbenchBootstrap {
            workspaces,
            active_workspace_id,
            appearance,
            archive,
            workspace_tags,
            active_capture,
            polish_profiles,
            workspace_open_tasks,
            horizon_events,
            telemetry,
        })
    }

    // ========================================================================
    // Internal Seed Helpers
    // ========================================================================

    pub(crate) fn seed_workspace_context_defaults(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let ts = now.to_rfc3339();
        for (wrong, canonical) in [
            ("pipe wire", "PipeWire"),
            ("ryoko", "Ryoku"),
            ("hyperland", "Hyprland"),
            ("nemotron", "Nemotron"),
            ("cachy os", "CachyOS"),
        ] {
            conn.execute(
                "INSERT INTO harness_vocab
                    (id, workspace_id, wrong_variant, canonical_term, confidence, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, 0.96, 'active', ?5)",
                params![format!("voc-{}", Uuid::new_v4()), workspace_id, wrong, canonical, ts],
            )?;
        }

        for (label, path) in [
            ("voice-harness", "~/src/voice-harness"),
            ("ryoku-dotfiles", "~/src/ryoku"),
        ] {
            conn.execute(
                "INSERT INTO workspace_context_sources
                    (id, workspace_id, source_kind, label, path_or_content, token_budget, enabled, created_at)
                 VALUES (?1, ?2, 'git_repo', ?3, ?4, 1500, 1, ?5)",
                params![format!("ctx-{}", Uuid::new_v4()), workspace_id, label, path, ts],
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_seed_polish_and_tasks(
        &self,
        workspace_id: &str,
        capture_id: &str,
        profile_id: &str,
        profile_name: &str,
        model: &str,
        tokens_used: i64,
        summary: &str,
        content_md: &str,
        tasks: &[(i64, &str, Option<&str>, bool)],
        now: DateTime<Utc>,
    ) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let ts = now.to_rfc3339();
        conn.execute(
            "INSERT INTO polish_outputs
                (id, capture_id, profile_id, profile_name, version_num, provider, model, tokens_used, summary, content_md, created_at)
             VALUES (?1, ?2, ?3, ?4, 1, 'byok', ?5, ?6, ?7, ?8, ?9)",
            params![
                format!("po-{}", Uuid::new_v4()),
                capture_id,
                profile_id,
                profile_name,
                model,
                tokens_used,
                summary,
                content_md,
                ts,
            ],
        )?;
        for (source_ms, text, owner, done) in tasks {
            conn.execute(
                "INSERT INTO tasks (id, workspace_id, capture_id, source_ms, text, owner, done, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    format!("tsk-{}", Uuid::new_v4()),
                    workspace_id,
                    capture_id,
                    source_ms,
                    text,
                    owner,
                    i32::from(*done),
                    ts,
                ],
            )?;
        }
        rebuild_capture_fts(&conn, capture_id)?;
        Ok(())
    }

    pub(crate) fn insert_seed_tasks_only(
        &self,
        workspace_id: &str,
        capture_id: &str,
        tasks: &[(i64, &str, Option<&str>, bool)],
        now: DateTime<Utc>,
    ) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let ts = now.to_rfc3339();
        for (source_ms, text, owner, done) in tasks {
            conn.execute(
                "INSERT INTO tasks (id, workspace_id, capture_id, source_ms, text, owner, done, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    format!("tsk-{}", Uuid::new_v4()),
                    workspace_id,
                    capture_id,
                    source_ms,
                    text,
                    owner,
                    i32::from(*done),
                    ts,
                ],
            )?;
        }
        Ok(())
    }
}

pub(crate) fn normalize_optional_str(input: Option<String>) -> Option<String> {
    input.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn normalize_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#').trim().to_lowercase();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub(crate) fn attach_tag_in_conn(
    conn: &Connection,
    workspace_id: &str,
    capture_id: &str,
    tag_name: &str,
) -> VhResult<()> {
    let existing_tag_id: Option<String> = conn
        .query_row(
            "SELECT id FROM tags WHERE workspace_id = ?1 AND name = ?2",
            params![workspace_id, tag_name],
            |r| r.get(0),
        )
        .optional()?;

    let tag_id = match existing_tag_id {
        Some(id) => id,
        None => {
            let new_id = format!("tag-{}", Uuid::new_v4());
            conn.execute(
                "INSERT INTO tags (id, workspace_id, name) VALUES (?1, ?2, ?3)",
                params![new_id, workspace_id, tag_name],
            )?;
            new_id
        }
    };

    conn.execute(
        "INSERT OR IGNORE INTO capture_tags (capture_id, tag_id) VALUES (?1, ?2)",
        params![capture_id, tag_id],
    )?;
    Ok(())
}

pub(crate) fn load_capture_tags(conn: &Connection, capture_id: &str) -> VhResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT t.name
         FROM tags t
         INNER JOIN capture_tags ct ON ct.tag_id = t.id
         WHERE ct.capture_id = ?1
         ORDER BY t.name ASC",
    )?;
    let tags = stmt
        .query_map(params![capture_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(tags)
}

pub(crate) fn load_capture_speaker_names(
    conn: &Connection,
    capture_id: &str,
) -> VhResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT name FROM speakers WHERE capture_id = ?1 AND is_self = 0 ORDER BY rowid ASC",
    )?;
    let names = stmt
        .query_map(params![capture_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(names)
}

fn classify_date_group(recorded_at: &str, now: DateTime<Utc>) -> DateGroup {
    let Ok(parsed) = DateTime::parse_from_rfc3339(recorded_at) else {
        return DateGroup::ThisWeek;
    };
    let rec_date = parsed.with_timezone(&Utc).date_naive();
    let now_date = now.date_naive();
    let delta_days = (now_date - rec_date).num_days();
    if delta_days <= 0 {
        DateGroup::Today
    } else if delta_days == 1 {
        DateGroup::Yesterday
    } else if delta_days <= 7 {
        DateGroup::ThisWeek
    } else {
        DateGroup::Older
    }
}

fn compute_meeting_speakers_and_timeline(
    conn: &Connection,
    capture_id: &str,
    duration_ms: i64,
    blocks: &[TranscriptBlock],
) -> VhResult<(Vec<SpeakerSummary>, Vec<TimelineSegment>)> {
    let mut stmt = conn.prepare(
        "SELECT id, slot_id, name, is_self, color_var, talk_ms
         FROM speakers
         WHERE capture_id = ?1
         ORDER BY is_self DESC, rowid ASC",
    )?;
    let raw_speakers: Vec<(String, String, String, bool, String, i64)> = stmt
        .query_map(params![capture_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, i64>(3)? != 0,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if raw_speakers.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let mut talk_by_id: HashMap<String, i64> = HashMap::new();
    for b in blocks {
        if let Some(ref sid) = b.speaker_id {
            *talk_by_id.entry(sid.clone()).or_insert(0) += (b.end_ms - b.start_ms).max(0);
        }
    }

    let resolved_talks: Vec<i64> = raw_speakers
        .iter()
        .map(|s| {
            let from_blocks = talk_by_id.get(&s.0).copied().unwrap_or(0);
            if s.5 > 0 {
                s.5
            } else {
                from_blocks
            }
        })
        .collect();
    let total_talk: i64 = resolved_talks.iter().sum();

    let mut shares: Vec<u8> = resolved_talks
        .iter()
        .map(|&ms| {
            if total_talk > 0 {
                ((ms as f64 / total_talk as f64) * 100.0).round() as u8
            } else {
                0
            }
        })
        .collect();

    if total_talk > 0 && !shares.is_empty() {
        let sum_pct: i32 = shares.iter().map(|&p| i32::from(p)).sum();
        let diff = 100 - sum_pct;
        if diff != 0 {
            if let Some((max_idx, _)) = resolved_talks
                .iter()
                .enumerate()
                .max_by_key(|(_, &val)| val)
            {
                shares[max_idx] = (i32::from(shares[max_idx]) + diff).clamp(0, 100) as u8;
            }
        }
    }

    let speakers: Vec<SpeakerSummary> = raw_speakers
        .into_iter()
        .enumerate()
        .map(|(i, s)| SpeakerSummary {
            id: s.0,
            slot_id: s.1,
            name: s.2,
            is_self: s.3,
            color_var: s.4,
            talk_ms: resolved_talks[i],
            share_pct: shares[i],
        })
        .collect();

    // Build synchronized horizontal timeline segments from blocks
    let max_end_ms = blocks
        .iter()
        .map(|b| b.end_ms)
        .max()
        .unwrap_or(duration_ms)
        .max(duration_ms)
        .max(1);

    let mut merged: Vec<(String, i64, i64)> = Vec::new();
    for b in blocks {
        let Some(ref sid) = b.speaker_id else {
            continue;
        };
        if let Some(last) = merged.last_mut() {
            if last.0 == *sid {
                last.2 = last.2.max(b.end_ms);
                continue;
            }
        }
        merged.push((sid.clone(), b.start_ms.max(0), b.end_ms.max(b.start_ms)));
    }

    let total_span_ms: i64 = merged.iter().map(|(_, s, e)| (e - s).max(1)).sum::<i64>().max(1);
    let mut timeline_segments = Vec::new();
    for (sid, s_ms, e_ms) in merged {
        let start_pct = (s_ms as f64 / max_end_ms as f64) * 100.0;
        let width_pct = (((e_ms - s_ms).max(1) as f64) / total_span_ms as f64) * 100.0;
        timeline_segments.push(TimelineSegment {
            speaker_id: sid,
            start_ms: s_ms,
            end_ms: e_ms,
            start_pct,
            width_pct,
        });
    }

    Ok((speakers, timeline_segments))
}

fn compare_recorded_at(a: &str, b: &str) -> std::cmp::Ordering {
    match (
        DateTime::parse_from_rfc3339(a),
        DateTime::parse_from_rfc3339(b),
    ) {
        (Ok(ta), Ok(tb)) => ta.with_timezone(&Utc).cmp(&tb.with_timezone(&Utc)),
        _ => a.cmp(b),
    }
}

pub(crate) fn sort_capture_summaries(
    summaries: &mut [CaptureSummary],
    rules: &[CaptureSortRule],
) {
    let default_rules = [CaptureSortRule {
        field: CaptureSortField::RecordedAt,
        direction: SortDirection::Desc,
    }];
    let effective_rules = if rules.is_empty() {
        &default_rules[..]
    } else {
        rules
    };

    summaries.sort_by(|a, b| {
        for rule in effective_rules {
            let ord = match rule.field {
                CaptureSortField::RecordedAt => compare_recorded_at(&a.recorded_at, &b.recorded_at),
                CaptureSortField::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                CaptureSortField::DurationMs => a.duration_ms.cmp(&b.duration_ms),
                CaptureSortField::Area => a.area.as_str().cmp(b.area.as_str()),
                CaptureSortField::CaptureKind => {
                    a.capture_kind.as_str().cmp(b.capture_kind.as_str())
                }
                CaptureSortField::Pinned => a.pinned.cmp(&b.pinned),
            };
            let directed = match rule.direction {
                SortDirection::Asc => ord,
                SortDirection::Desc => ord.reverse(),
            };
            if directed != std::cmp::Ordering::Equal {
                return directed;
            }
        }
        // Deterministic tie-breakers: recorded_at DESC, then id ASC
        compare_recorded_at(&b.recorded_at, &a.recorded_at).then_with(|| a.id.cmp(&b.id))
    });
}

fn migrate_calendar_sources_table(conn: &Connection) -> VhResult<()> {
    let table_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'calendar_sources'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(sql) = table_sql else {
        return Ok(());
    };
    if sql.contains("'google_calendar'") && sql.contains("'outlook_calendar'") {
        return Ok(());
    }

    conn.execute_batch(
        "PRAGMA foreign_keys = OFF;
         BEGIN TRANSACTION;
         CREATE TABLE calendar_sources_v13 (
             id TEXT PRIMARY KEY,
             workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
             provider TEXT NOT NULL CHECK (provider IN ('maton_google', 'google_calendar', 'outlook_calendar', 'ics_file', 'ics_url')),
             label TEXT NOT NULL,
             endpoint_or_path TEXT NOT NULL,
             enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
             last_synced_at TEXT,
             created_at TEXT NOT NULL
         );
         INSERT INTO calendar_sources_v13 (id, workspace_id, provider, label, endpoint_or_path, enabled, last_synced_at, created_at)
         SELECT id, workspace_id, provider, label, endpoint_or_path, enabled, last_synced_at, created_at FROM calendar_sources;
         DROP TABLE calendar_sources;
         ALTER TABLE calendar_sources_v13 RENAME TO calendar_sources;
         COMMIT;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

fn migrate_captures_hybrid_notes_columns(conn: &Connection) -> VhResult<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(captures)")?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    if !cols.iter().any(|c| c == "meeting_notes_md") {
        conn.execute(
            "ALTER TABLE captures ADD COLUMN meeting_notes_md TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "pre_meeting_notes_snapshot") {
        conn.execute(
            "ALTER TABLE captures ADD COLUMN pre_meeting_notes_snapshot TEXT",
            [],
        )?;
    }
    Ok(())
}

/// Resets jobs left stuck in `status = 'running'` by a prior crash/SIGKILL back to `'queued'`
/// (when `attempts < 3`) or `'failed'` (when `attempts >= 3`).
fn recover_orphaned_running_jobs(conn: &Connection) -> VhResult<()> {
    let now_ts = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE jobs
         SET status = CASE WHEN attempts < 3 THEN 'queued' ELSE 'failed' END,
             error_message = CASE
                 WHEN attempts >= 3 THEN 'Recovered after unexpected shutdown'
                 ELSE error_message
             END,
             updated_at = ?1
         WHERE status = 'running'",
        params![now_ts],
    )?;
    Ok(())
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn open_recovers_orphaned_running_jobs_on_startup() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("archive.db");
        let cfg_dir = dir.path().join("config");
        let now = Utc::now();
        let ts = now.to_rfc3339();

        {
            let svc = VhService::open(&db_path, &cfg_dir).unwrap();
            let ws = svc.create_workspace("Recovery WS", now).unwrap();
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "INSERT INTO jobs (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-retry', ?1, NULL, 'transcribe_capture', 'running', 10, '{}', 1, ?2, ?2)",
                params![ws.id, ts],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO jobs (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-exhausted', ?1, NULL, 'transcribe_capture', 'running', 10, '{}', 3, ?2, ?2)",
                params![ws.id, ts],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO jobs (id, workspace_id, capture_id, job_kind, status, priority, payload_json, attempts, created_at, updated_at)
                 VALUES ('job-done', ?1, NULL, 'transcribe_capture', 'succeeded', 10, '{}', 1, ?2, ?2)",
                params![ws.id, ts],
            )
            .unwrap();
        }

        // Reopen service to simulate restart after unexpected shutdown
        let reopened = VhService::open(&db_path, &cfg_dir).unwrap();
        let conn = reopened.lock_conn().unwrap();

        let (retry_status, retry_err): (String, Option<String>) = conn
            .query_row(
                "SELECT status, error_message FROM jobs WHERE id = 'job-retry'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(retry_status, "queued");
        assert_eq!(retry_err, None);

        let (exhausted_status, exhausted_err): (String, Option<String>) = conn
            .query_row(
                "SELECT status, error_message FROM jobs WHERE id = 'job-exhausted'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(exhausted_status, "failed");
        assert_eq!(
            exhausted_err.as_deref(),
            Some("Recovered after unexpected shutdown")
        );

        let done_status: String = conn
            .query_row(
                "SELECT status FROM jobs WHERE id = 'job-done'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(done_status, "succeeded");
    }
}
