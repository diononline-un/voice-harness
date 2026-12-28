use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::str::FromStr;

use crate::error::{VhError, VhResult};
use crate::models::{Area, CaptureDetail};
use crate::service::{load_capture_tags, VhService};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEntityKind {
    Capture,
    Block,
    EditorNote,
    PolishOutput,
    Tag,
    Speaker,
}

impl SearchEntityKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Block => "block",
            Self::EditorNote => "editor_note",
            Self::PolishOutput => "polish_output",
            Self::Tag => "tag",
            Self::Speaker => "speaker",
        }
    }
}

impl FromStr for SearchEntityKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "capture" => Ok(Self::Capture),
            "block" => Ok(Self::Block),
            "editor_note" => Ok(Self::EditorNote),
            "polish_output" => Ok(Self::PolishOutput),
            "tag" => Ok(Self::Tag),
            "speaker" => Ok(Self::Speaker),
            other => Err(VhError::Validation(format!(
                "Invalid SearchEntityKind '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub entity_kind: SearchEntityKind,
    pub entity_id: String,
    pub capture_id: String,
    pub capture_title: String,
    pub area: Area,
    pub sub_area: Option<String>,
    pub snippet: String,
    pub start_ms: i64,
    pub jump_ms: i64,
    pub rank: f64,
}

pub(crate) fn ensure_fts_triggers(conn: &Connection) -> VhResult<()> {
    conn.execute_batch(
        "CREATE TRIGGER IF NOT EXISTS trg_captures_after_delete_fts
         AFTER DELETE ON captures
         BEGIN
             DELETE FROM archive_fts WHERE capture_id = OLD.id;
         END;",
    )?;
    Ok(())
}

/// Synchronizes all 6 FTS5 facets (`capture`, `tag`, `speaker`, `block`, `editor_note`, `polish_output`)
/// for a single `Capture` inside `archive_fts`.
pub(crate) fn rebuild_capture_fts(conn: &Connection, capture_id: &str) -> VhResult<()> {
    conn.execute(
        "DELETE FROM archive_fts WHERE capture_id = ?1",
        params![capture_id],
    )?;

    let Some((workspace_id, title, meeting_notes_md)): Option<(String, String, String)> = conn
        .query_row(
            "SELECT workspace_id, title, COALESCE(meeting_notes_md, '') FROM captures WHERE id = ?1",
            params![capture_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
    else {
        return Ok(());
    };

    // 1. Capture title + Hybrid Meeting Notes facet
    conn.execute(
        "INSERT INTO archive_fts
            (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
         VALUES ('capture', ?1, ?1, ?2, 0, ?3, ?4, '', '')",
        params![capture_id, workspace_id, title, meeting_notes_md],
    )?;

    // 2. #tag facet
    let tags = load_capture_tags(conn, capture_id)?;
    for tag in &tags {
        let tag_entity_id = format!("{capture_id}:tag:{tag}");
        let hash_tag = format!("#{tag}");
        conn.execute(
            "INSERT INTO archive_fts
                (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
             VALUES ('tag', ?1, ?2, ?3, 0, '', ?4, ?5, '')",
            params![tag_entity_id, capture_id, workspace_id, hash_tag, tag],
        )?;
    }

    // 3. Speaker facet (with start_ms = first spoken block start_ms for direct jump)
    let mut spk_stmt = conn.prepare(
        "SELECT s.id,
                s.name,
                COALESCE(
                    (SELECT MIN(b.start_ms) FROM transcript_blocks b
                     WHERE b.capture_id = s.capture_id AND b.speaker_id = s.id),
                    0
                )
         FROM speakers s
         WHERE s.capture_id = ?1",
    )?;
    let spk_rows: Vec<(String, String, i64)> = spk_stmt
        .query_map(params![capture_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (spk_id, spk_name, first_ms) in spk_rows {
        conn.execute(
            "INSERT INTO archive_fts
                (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
             VALUES ('speaker', ?1, ?2, ?3, ?4, '', '', '', ?5)",
            params![spk_id, capture_id, workspace_id, first_ms, spk_name],
        )?;
    }

    // 4. Transcript block facet
    let mut blk_stmt = conn.prepare(
        "SELECT id, start_ms, text
         FROM transcript_blocks
         WHERE capture_id = ?1
         ORDER BY seq ASC",
    )?;
    let blk_rows: Vec<(String, i64, String)> = blk_stmt
        .query_map(params![capture_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (bid, start_ms, text) in blk_rows {
        conn.execute(
            "INSERT INTO archive_fts
                (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
             VALUES ('block', ?1, ?2, ?3, ?4, '', ?5, '', '')",
            params![bid, capture_id, workspace_id, start_ms, text],
        )?;
    }

    // 5. Editor Note facet
    let mut note_stmt = conn.prepare(
        "SELECT n.block_id, COALESCE(b.start_ms, 0), n.text
         FROM editor_notes n
         LEFT JOIN transcript_blocks b ON b.id = n.block_id
         WHERE n.capture_id = ?1",
    )?;
    let note_rows: Vec<(String, i64, String)> = note_stmt
        .query_map(params![capture_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (nid, start_ms, text) in note_rows {
        conn.execute(
            "INSERT INTO archive_fts
                (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
             VALUES ('editor_note', ?1, ?2, ?3, ?4, '', ?5, '', '')",
            params![nid, capture_id, workspace_id, start_ms, text],
        )?;
    }

    // 6. Polish Output facet
    let mut po_stmt = conn.prepare(
        "SELECT id, profile_name, summary, content_md
         FROM polish_outputs
         WHERE capture_id = ?1",
    )?;
    let po_rows: Vec<(String, String, String, String)> = po_stmt
        .query_map(params![capture_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (pid, prof_name, summary, content_md) in po_rows {
        let combined = format!("{summary}\n{content_md}");
        conn.execute(
            "INSERT INTO archive_fts
                (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
             VALUES ('polish_output', ?1, ?2, ?3, 0, ?4, ?5, '', '')",
            params![pid, capture_id, workspace_id, prof_name, combined],
        )?;
    }

    Ok(())
}

fn tokenize_fts_terms(raw_query: &str) -> Vec<String> {
    raw_query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| tok.to_string())
        .collect()
}

pub(crate) fn search_capture_ids_fts_and_like(
    conn: &Connection,
    workspace_id: &str,
    raw_query: &str,
) -> VhResult<HashSet<String>> {
    let tokens = tokenize_fts_terms(raw_query);
    let mut matched: Option<HashSet<String>> = None;

    if !tokens.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT capture_id
             FROM archive_fts
             WHERE workspace_id = ?1 AND archive_fts MATCH ?2",
        )?;
        for tok in &tokens {
            let expr = format!("\"{}\"*", tok.replace('"', ""));
            let mut token_ids = HashSet::new();
            if let Ok(rows) = stmt.query_map(params![workspace_id, expr], |r| r.get::<_, String>(0))
            {
                for id in rows.flatten() {
                    token_ids.insert(id);
                }
            }
            matched = Some(match matched {
                None => token_ids,
                Some(prev) => prev.intersection(&token_ids).cloned().collect(),
            });
        }
    }

    let mut out = matched.unwrap_or_default();

    let like_pat = format!("%{}%", raw_query.trim_start_matches('#').to_lowercase());
    let mut fallback_stmt = conn.prepare(
        "SELECT DISTINCT capture_id
         FROM archive_fts
         WHERE workspace_id = ?1
           AND (LOWER(title) LIKE ?2 OR LOWER(body) LIKE ?2 OR LOWER(tags) LIKE ?2 OR LOWER(speaker_name) LIKE ?2)",
    )?;
    for id in fallback_stmt
        .query_map(params![workspace_id, like_pat], |r| r.get::<_, String>(0))?
        .flatten()
    {
        out.insert(id);
    }

    Ok(out)
}

fn build_excerpt(text: &str, terms: &[String], max_chars: usize) -> String {
    let normalized_ws = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = normalized_ws.chars().collect();
    if chars.len() <= max_chars {
        return normalized_ws;
    }

    let lower = normalized_ws.to_lowercase();
    let first_byte_pos = terms
        .iter()
        .filter_map(|t| lower.find(&t.to_lowercase()))
        .min()
        .unwrap_or(0);

    let match_char_pos = lower[..first_byte_pos].chars().count().min(chars.len());
    let half = max_chars / 2;
    let start_char = match_char_pos.saturating_sub(half);
    let end_char = (start_char + max_chars).min(chars.len());
    let adjusted_start = end_char.saturating_sub(max_chars);

    let slice: String = chars[adjusted_start..end_char].iter().collect();
    let prefix = if adjusted_start > 0 { "…" } else { "" };
    let suffix = if end_char < chars.len() { "…" } else { "" };
    format!("{prefix}{slice}{suffix}")
}

fn format_hit_snippet(
    kind: SearchEntityKind,
    capture_title: &str,
    fts_title: &str,
    body: &str,
    tags: &str,
    speaker_name: &str,
    terms: &[String],
) -> String {
    match kind {
        SearchEntityKind::Capture => {
            if !body.trim().is_empty()
                && terms
                    .iter()
                    .any(|t| body.to_lowercase().contains(&t.to_lowercase()))
                && !terms
                    .iter()
                    .any(|t| capture_title.to_lowercase().contains(&t.to_lowercase()))
            {
                build_excerpt(body, terms, 140)
            } else {
                capture_title.to_string()
            }
        }
        SearchEntityKind::Tag => format!("#{}", tags.trim()),
        SearchEntityKind::Speaker => speaker_name.trim().to_string(),
        SearchEntityKind::Block | SearchEntityKind::EditorNote => build_excerpt(body, terms, 140),
        SearchEntityKind::PolishOutput => {
            let combined = if fts_title.trim().is_empty() {
                body.to_string()
            } else {
                format!("{} — {}", fts_title.trim(), body)
            };
            build_excerpt(&combined, terms, 140)
        }
    }
}

impl VhService {
    /// Searches `archive_fts` across Capture titles, `#tags`, speaker names, `Transcript` blocks,
    /// `Editor Notes`, and `Polish Outputs`, returning ranked hits with exact `jump_ms`.
    pub fn search_workspace(
        &self,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> VhResult<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let conn = self.lock_conn()?;
        let terms = tokenize_fts_terms(trimmed);
        let prefer_tag = trimmed.starts_with('#');
        let mut hits: Vec<SearchHit> = Vec::new();
        let mut seen: HashSet<(SearchEntityKind, String)> = HashSet::new();

        if !terms.is_empty() {
            let fts_expr = terms
                .iter()
                .map(|t| format!("\"{}\"*", t.replace('"', "")))
                .collect::<Vec<_>>()
                .join(" AND ");

            let mut stmt = conn.prepare_cached(
                "SELECT f.entity_kind,
                        f.entity_id,
                        f.capture_id,
                        c.title,
                        c.area,
                        c.sub_area,
                        f.start_ms,
                        f.title,
                        f.body,
                        f.tags,
                        f.speaker_name,
                        f.score
                 FROM (
                     SELECT entity_kind,
                            entity_id,
                            capture_id,
                            start_ms,
                            title,
                            body,
                            tags,
                            speaker_name,
                            bm25(archive_fts) AS score
                     FROM archive_fts
                     WHERE workspace_id = ?1
                       AND archive_fts MATCH ?2
                     ORDER BY rank
                     LIMIT ?3
                 ) f
                 INNER JOIN captures c ON c.id = f.capture_id
                 ORDER BY f.score ASC, f.start_ms ASC",
            )?;

            let rows = stmt.query_map(params![workspace_id, fts_expr, (limit * 2) as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, f64>(11)?,
                ))
            })?;

            for row_res in rows {
                let r = row_res?;
                let kind = SearchEntityKind::from_str(&r.0)?;
                if prefer_tag && kind != SearchEntityKind::Tag {
                    continue;
                }
                let area = Area::from_str(&r.4)?;
                let start_ms = r.6.max(0);
                let jump_ms = match kind {
                    SearchEntityKind::Block
                    | SearchEntityKind::EditorNote
                    | SearchEntityKind::Speaker => start_ms,
                    SearchEntityKind::Capture
                    | SearchEntityKind::PolishOutput
                    | SearchEntityKind::Tag => 0,
                };
                let snippet = format_hit_snippet(kind, &r.3, &r.7, &r.8, &r.9, &r.10, &terms);
                if seen.insert((kind, r.1.clone())) {
                    hits.push(SearchHit {
                        entity_kind: kind,
                        entity_id: r.1,
                        capture_id: r.2,
                        capture_title: r.3,
                        area,
                        sub_area: r.5,
                        snippet,
                        start_ms: jump_ms,
                        jump_ms,
                        rank: r.11,
                    });
                }
            }
        }

        // Substring fallback if FTS5 yielded no hits (e.g. punctuation-heavy query)
        if hits.is_empty() {
            let like_pat = format!("%{}%", trimmed.trim_start_matches('#').to_lowercase());
            let mut stmt = conn.prepare(
                "SELECT archive_fts.entity_kind,
                        archive_fts.entity_id,
                        archive_fts.capture_id,
                        c.title,
                        c.area,
                        c.sub_area,
                        archive_fts.start_ms,
                        archive_fts.title,
                        archive_fts.body,
                        archive_fts.tags,
                        archive_fts.speaker_name
                 FROM archive_fts
                 INNER JOIN captures c ON c.id = archive_fts.capture_id
                 WHERE archive_fts.workspace_id = ?1
                   AND (LOWER(archive_fts.title) LIKE ?2
                        OR LOWER(archive_fts.body) LIKE ?2
                        OR LOWER(archive_fts.tags) LIKE ?2
                        OR LOWER(archive_fts.speaker_name) LIKE ?2)
                 ORDER BY archive_fts.start_ms ASC
                 LIMIT ?3",
            )?;

            let rows = stmt.query_map(params![workspace_id, like_pat, limit as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                ))
            })?;

            for row_res in rows {
                let r = row_res?;
                let kind = SearchEntityKind::from_str(&r.0)?;
                if prefer_tag && kind != SearchEntityKind::Tag {
                    continue;
                }
                let area = Area::from_str(&r.4)?;
                let start_ms = r.6.max(0);
                let jump_ms = match kind {
                    SearchEntityKind::Block
                    | SearchEntityKind::EditorNote
                    | SearchEntityKind::Speaker => start_ms,
                    SearchEntityKind::Capture
                    | SearchEntityKind::PolishOutput
                    | SearchEntityKind::Tag => 0,
                };
                let snippet = format_hit_snippet(kind, &r.3, &r.7, &r.8, &r.9, &r.10, &terms);
                if seen.insert((kind, r.1.clone())) {
                    hits.push(SearchHit {
                        entity_kind: kind,
                        entity_id: r.1,
                        capture_id: r.2,
                        capture_title: r.3,
                        area,
                        sub_area: r.5,
                        snippet,
                        start_ms: jump_ms,
                        jump_ms,
                        rank: 0.0,
                    });
                }
            }
        }

        hits.truncate(limit);
        Ok(hits)
    }

    pub fn update_capture_title(
        &self,
        capture_id: &str,
        new_title: &str,
    ) -> VhResult<CaptureDetail> {
        let trimmed = new_title.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation("Capture title cannot be empty".into()));
        }
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE captures SET title = ?1 WHERE id = ?2",
            params![trimmed, capture_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Capture '{capture_id}' not found"
            )));
        }
        rebuild_capture_fts(&conn, capture_id)?;
        self.load_capture_detail_in_conn(&conn, capture_id, Utc::now())
    }

    pub fn delete_capture(&self, capture_id: &str) -> VhResult<()> {
        let managed_media_path: Option<String> = {
            let conn = self.lock_conn()?;
            let media_row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT media_storage_kind, media_path FROM captures WHERE id = ?1",
                    params![capture_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let deleted = conn.execute("DELETE FROM captures WHERE id = ?1", params![capture_id])?;
            if deleted == 0 {
                return Err(VhError::NotFound(format!(
                    "Capture '{capture_id}' not found"
                )));
            }
            conn.execute(
                "DELETE FROM archive_fts WHERE capture_id = ?1",
                params![capture_id],
            )?;
            media_row.and_then(|(kind, path)| if kind == "managed" { path } else { None })
        };

        // Reclaim managed audio + scratch WAVs cleanly on disk (never touch linked user files).
        if let Some(path_str) = managed_media_path {
            let p = std::path::PathBuf::from(&path_str);
            if p.starts_with(self.media_dir()) {
                let _ = std::fs::remove_file(&p);
            }
        }
        let _ = std::fs::remove_file(self.scratch_dir().join(format!("{capture_id}_mic_16k.wav")));
        let _ = std::fs::remove_file(self.scratch_dir().join(format!("{capture_id}_app_16k.wav")));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CaptureKind, MediaStorageKind, MediaType, NewCaptureInput};
    use tempfile::TempDir;

    #[test]
    fn build_excerpt_handles_unicode_case_length_changes_without_panicking() {
        // German capital ẞ (3 bytes) lowercases to ß (2 bytes); Turkish İ (2 bytes) lowercases to i\u{307} (3 bytes).
        let german_text = format!(
            "{} GROẞE ARCHITEKTURENTSCHEIDUNG {} Zielbegriff am Ende des Dokuments.",
            "Einleitung ".repeat(14),
            "Weitere Details ".repeat(10),
        );
        let german_excerpt = build_excerpt(&german_text, &["Zielbegriff".to_string()], 80);
        assert!(german_excerpt.contains("Zielbegriff"));

        let turkish_text = format!(
            "{} İSTANBUL İŞLEM İNCELEME {} aranan_terim sonunda yer alır.",
            "Başlangıç ".repeat(14),
            "Açıklama ".repeat(10),
        );
        let turkish_excerpt = build_excerpt(&turkish_text, &["aranan_terim".to_string()], 80);
        assert!(turkish_excerpt.contains("aranan_terim"));
    }

    #[test]
    fn search_workspace_indexes_and_finds_meeting_notes_md() {
        let dir = TempDir::new().unwrap();
        let now = Utc::now();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
        let ws = svc.create_workspace("Notes FTS WS", now).unwrap();

        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Weekly Sync".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: Some("Work".into()),
                    folder: None,
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "Test".into(),
                    asr_model: "test".into(),
                    duration_ms: 0,
                    waveform_peaks_20hz: Vec::new(),
                    tags: Vec::new(),
                    speakers: Vec::new(),
                    blocks: Vec::new(),
                    suggested_destination: None,
                    recorded_at: Some(now.to_rfc3339()),
                },
                now,
            )
            .unwrap();

        svc.update_capture_meeting_notes(
            &cap.id,
            "- Follow up on **quasar-telemetry** migration with infra team",
        )
        .unwrap();

        let hits = svc.search_workspace(&ws.id, "quasar-telemetry", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].capture_id, cap.id);
        assert_eq!(hits[0].entity_kind, SearchEntityKind::Capture);
        assert!(hits[0].snippet.contains("quasar-telemetry"));
    }
}
