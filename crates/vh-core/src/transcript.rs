use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::models::{CaptureDetail, CaptureKind, TranscriptBlock, WordAnchor};
use crate::search::rebuild_capture_fts;
use crate::service::VhService;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitTranscriptBlocks {
    pub first: TranscriptBlock,
    pub second: TranscriptBlock,
}

/// Proportionally interpolates word anchors across `[start_ms, end_ms]`
/// weighted by each word's character count, guaranteeing monotonic `[startMs, endMs]`.
pub fn interpolate_word_anchors(text: &str, start_ms: i64, end_ms: i64) -> Vec<WordAnchor> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }

    let safe_end = end_ms.max(start_ms);
    let span_ms = (safe_end - start_ms) as u128;
    let weights: Vec<u128> = tokens
        .iter()
        .map(|w| w.chars().count().max(1) as u128)
        .collect();
    let total_weight: u128 = weights.iter().sum::<u128>().max(1);

    let mut out = Vec::with_capacity(tokens.len());
    let mut cum_weight: u128 = 0;
    let mut prev_end = start_ms;

    for (idx, tok) in tokens.iter().enumerate() {
        let w_start = prev_end;
        cum_weight += weights[idx];
        let raw_end = if idx + 1 == tokens.len() {
            safe_end
        } else {
            start_ms + ((span_ms * cum_weight + total_weight / 2) / total_weight) as i64
        };
        let w_end = raw_end.clamp(w_start, safe_end);
        prev_end = w_end;
        out.push(WordAnchor {
            text: (*tok).to_string(),
            start_ms: w_start,
            end_ms: w_end,
        });
    }

    out
}

pub(crate) fn parse_or_interpolate_words(
    words_json: Option<&str>,
    text: &str,
    start_ms: i64,
    end_ms: i64,
) -> Vec<WordAnchor> {
    if let Some(raw) = words_json {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if let Ok(parsed) = serde_json::from_str::<Vec<WordAnchor>>(trimmed) {
                let has_text_words = text.split_whitespace().next().is_some();
                if parsed.is_empty() && has_text_words {
                    return interpolate_word_anchors(text, start_ms, end_ms);
                }
                return parsed;
            }
        }
    }
    interpolate_word_anchors(text, start_ms, end_ms)
}

pub(crate) fn load_transcript_block_in_conn(
    conn: &Connection,
    block_id: &str,
) -> VhResult<TranscriptBlock> {
    let row = conn
        .query_row(
            "SELECT b.id,
                    b.capture_id,
                    b.seq,
                    b.start_ms,
                    b.end_ms,
                    b.speaker_id,
                    b.text,
                    b.words_json,
                    n.text,
                    c.capture_kind,
                    b.healed_history_json
             FROM transcript_blocks b
             INNER JOIN captures c ON c.id = b.capture_id
             LEFT JOIN editor_notes n ON n.block_id = b.id
             WHERE b.id = ?1",
            params![block_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<String>>(10)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| VhError::NotFound(format!("Block '{block_id}' not found")))?;

    let is_meeting = row.9 == CaptureKind::CaptureMeeting.as_str();
    let start_ms = row.3;
    let end_ms = row.4;
    let text = row.6;
    let words = parse_or_interpolate_words(row.7.as_deref(), &text, start_ms, end_ms);
    let healed_history = crate::memory::parse_healed_history(row.10.as_deref());

    Ok(TranscriptBlock {
        id: row.0,
        capture_id: row.1,
        seq: row.2,
        start_ms,
        end_ms,
        speaker_id: if is_meeting { row.5 } else { None },
        text,
        editor_note: row.8,
        words,
        healed_history,
    })
}

fn are_words_monotonic(words: &[WordAnchor]) -> bool {
    let mut prev_end = i64::MIN;
    for w in words {
        if w.start_ms > w.end_ms || w.start_ms < prev_end {
            return false;
        }
        prev_end = w.end_ms;
    }
    true
}

fn recompute_capture_speaker_talk_ms_from_blocks(
    conn: &Connection,
    capture_id: &str,
) -> VhResult<()> {
    let mut stmt = conn.prepare(
        "SELECT speaker_id, COALESCE(SUM(MAX(0, end_ms - start_ms)), 0)
         FROM transcript_blocks
         WHERE capture_id = ?1 AND speaker_id IS NOT NULL
         GROUP BY speaker_id",
    )?;
    let rows: Vec<(String, i64)> = stmt
        .query_map(params![capture_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let map: HashMap<String, i64> = rows.into_iter().collect();

    let mut spk_stmt = conn.prepare("SELECT id FROM speakers WHERE capture_id = ?1")?;
    let spk_ids: Vec<String> = spk_stmt
        .query_map(params![capture_id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    for spk_id in spk_ids {
        let talk_ms = map.get(&spk_id).copied().unwrap_or(0);
        conn.execute(
            "UPDATE speakers SET talk_ms = ?1 WHERE id = ?2 AND capture_id = ?3",
            params![talk_ms, spk_id, capture_id],
        )?;
    }
    Ok(())
}

impl VhService {
    /// Updates spoken `Transcript` text inside a single block while strictly preserving
    /// `start_ms` and `end_ms` and interpolating intra-block word anchors (`words_json`)
    /// proportionally by word character length.
    pub fn update_transcript_block_text(
        &self,
        block_id: &str,
        new_text: &str,
    ) -> VhResult<TranscriptBlock> {
        let conn = self.lock_conn()?;
        let (workspace_id, capture_id, capture_duration_ms, start_ms, end_ms, prev_text, prev_words_json): (
            String,
            String,
            i64,
            i64,
            i64,
            String,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT c.workspace_id,
                        b.capture_id,
                        c.duration_ms,
                        b.start_ms,
                        b.end_ms,
                        b.text,
                        b.words_json
                 FROM transcript_blocks b
                 INNER JOIN captures c ON c.id = b.capture_id
                 WHERE b.id = ?1",
                params![block_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{block_id}' not found")))?;

        let words = interpolate_word_anchors(new_text, start_ms, end_ms);
        let words_json = serde_json::to_string(&words)?;

        conn.execute(
            "UPDATE transcript_blocks SET text = ?1, words_json = ?2 WHERE id = ?3",
            params![new_text, words_json, block_id],
        )?;
        rebuild_capture_fts(&conn, &capture_id)?;

        // Issue #15 + M2: Coalesce per-keystroke typing bursts against the block's pre-burst baseline
        // so typing character-by-character ("rioku" -> "R" -> "Ry" -> "Ryo" -> "Ryoku") produces
        // the single final Memory Card ("rioku" -> "Ryoku") with zero intermediate half-word cards,
        // while a whole-sentence rewrite resets the baseline without deleting previously found cards.
        if crate::memory::is_whole_sentence_rewrite(&prev_text, new_text) {
            if let Ok(mut guard) = self.block_edit_bursts.lock() {
                guard.insert(
                    block_id.to_string(),
                    crate::service::BlockEditBurstState {
                        baseline_text: new_text.to_string(),
                        baseline_words_json: Some(words_json),
                        last_edit_at: std::time::Instant::now(),
                        burst_card_ids: Vec::new(),
                    },
                );
            }
            return load_transcript_block_in_conn(&conn, block_id);
        }

        let (baseline_text, baseline_words_json, stale_burst_ids) = {
            let guard = self
                .block_edit_bursts
                .lock()
                .map_err(|_| VhError::Concurrency("block_edit_bursts mutex poisoned".into()))?;
            let now_inst = std::time::Instant::now();
            if let Some(existing) = guard.get(block_id) {
                if now_inst.duration_since(existing.last_edit_at)
                    <= std::time::Duration::from_secs(10)
                {
                    (
                        existing.baseline_text.clone(),
                        existing.baseline_words_json.clone(),
                        existing.burst_card_ids.clone(),
                    )
                } else {
                    (prev_text.clone(), prev_words_json.clone(), Vec::new())
                }
            } else {
                (prev_text.clone(), prev_words_json.clone(), Vec::new())
            }
        };

        for stale_id in &stale_burst_ids {
            conn.execute(
                "DELETE FROM harness_vocab WHERE id = ?1 AND status = 'pending_card'",
                params![stale_id],
            )?;
        }

        let new_card_ids = crate::memory::detect_and_enqueue_block_edit_corrections_in_conn(
            &conn,
            &workspace_id,
            &capture_id,
            capture_duration_ms,
            block_id,
            start_ms,
            end_ms,
            &baseline_text,
            baseline_words_json.as_deref(),
            new_text,
            Utc::now(),
        )?;

        if let Ok(mut guard) = self.block_edit_bursts.lock() {
            guard.insert(
                block_id.to_string(),
                crate::service::BlockEditBurstState {
                    baseline_text,
                    baseline_words_json,
                    last_edit_at: std::time::Instant::now(),
                    burst_card_ids: new_card_ids,
                },
            );
        }

        load_transcript_block_in_conn(&conn, block_id)
    }

    /// Persists explicit word-level timestamps (`words_json`) on a block (e.g. from ASR).
    pub fn set_transcript_block_words(
        &self,
        block_id: &str,
        words: &[WordAnchor],
    ) -> VhResult<TranscriptBlock> {
        if !are_words_monotonic(words) {
            return Err(VhError::Validation(
                "Word anchors must have monotonic [startMs, endMs] intervals".into(),
            ));
        }
        let conn = self.lock_conn()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transcript_blocks WHERE id = ?1",
            params![block_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(VhError::NotFound(format!("Block '{block_id}' not found")));
        }
        let words_json = serde_json::to_string(words)?;
        conn.execute(
            "UPDATE transcript_blocks SET words_json = ?1 WHERE id = ?2",
            params![words_json, block_id],
        )?;
        self.clear_block_edit_burst(block_id);
        load_transcript_block_in_conn(&conn, block_id)
    }

    pub fn get_transcript_block_words(&self, block_id: &str) -> VhResult<Vec<WordAnchor>> {
        let conn = self.lock_conn()?;
        let blk = load_transcript_block_in_conn(&conn, block_id)?;
        Ok(blk.words)
    }

    /// Splits a `Transcript` block at `char_offset` into two consecutive `seq`-ordered blocks,
    /// preserving outer `[start_ms, end_ms]`, snapping `mid_ms` to an exact word boundary in
    /// `words_json` when available (or proportional character interpolation when splitting mid-word),
    /// preserving speaker attribution, and keeping any attached `Editor Note` intact.
    pub fn split_transcript_block(
        &self,
        block_id: &str,
        char_offset: usize,
    ) -> VhResult<SplitTranscriptBlocks> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let (capture_id, orig_seq, start_ms, end_ms, speaker_id, text, words_json): (
            String,
            i64,
            i64,
            i64,
            Option<String>,
            String,
            Option<String>,
        ) = tx
            .query_row(
                "SELECT capture_id, seq, start_ms, end_ms, speaker_id, text, words_json
                 FROM transcript_blocks
                 WHERE id = ?1",
                params![block_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{block_id}' not found")))?;

        let total_chars = text.chars().count();
        if char_offset == 0 || char_offset >= total_chars {
            return Err(VhError::Validation(
                "Split offset must be inside the Transcript block text".into(),
            ));
        }

        let byte_idx = text
            .char_indices()
            .nth(char_offset)
            .map(|(idx, _)| idx)
            .unwrap_or(text.len());

        let before_text = text[..byte_idx].trim().to_string();
        let after_text = text[byte_idx..].trim().to_string();
        if before_text.is_empty() || after_text.is_empty() {
            return Err(VhError::Validation(
                "Split offset must leave non-empty text in both blocks".into(),
            ));
        }

        let existing_words =
            parse_or_interpolate_words(words_json.as_deref(), &text, start_ms, end_ms);
        let orig_tokens: Vec<&str> = text.split_whitespace().collect();
        let before_tokens: Vec<&str> = before_text.split_whitespace().collect();
        let after_tokens: Vec<&str> = after_text.split_whitespace().collect();
        let k = before_tokens.len();

        let (mid_ms, first_words, second_words) = if k > 0
            && k + after_tokens.len() == orig_tokens.len()
            && existing_words.len() == orig_tokens.len()
            && before_tokens.as_slice() == &orig_tokens[..k]
            && after_tokens.as_slice() == &orig_tokens[k..]
        {
            let boundary_ms = existing_words[k].start_ms.clamp(start_ms, end_ms);
            let fw: Vec<WordAnchor> = existing_words[..k]
                .iter()
                .map(|w| {
                    let s = w.start_ms.clamp(start_ms, boundary_ms);
                    let e = w.end_ms.clamp(s, boundary_ms);
                    WordAnchor {
                        text: w.text.clone(),
                        start_ms: s,
                        end_ms: e,
                    }
                })
                .collect();
            let sw: Vec<WordAnchor> = existing_words[k..]
                .iter()
                .map(|w| {
                    let s = w.start_ms.clamp(boundary_ms, end_ms);
                    let e = w.end_ms.clamp(s, end_ms);
                    WordAnchor {
                        text: w.text.clone(),
                        start_ms: s,
                        end_ms: e,
                    }
                })
                .collect();
            (boundary_ms, fw, sw)
        } else {
            let b_weight = before_text
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
                .max(1) as u128;
            let a_weight = after_text
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
                .max(1) as u128;
            let tot = b_weight + a_weight;
            let span = (end_ms - start_ms).max(0) as u128;
            let prop_mid = start_ms + ((span * b_weight + tot / 2) / tot) as i64;
            let fw = interpolate_word_anchors(&before_text, start_ms, prop_mid);
            let sw = interpolate_word_anchors(&after_text, prop_mid, end_ms);
            (prop_mid, fw, sw)
        };

        let first_words_json = serde_json::to_string(&first_words)?;
        let second_words_json = serde_json::to_string(&second_words)?;

        tx.execute(
            "UPDATE transcript_blocks SET seq = seq + 1 WHERE capture_id = ?1 AND seq > ?2",
            params![capture_id, orig_seq],
        )?;

        tx.execute(
            "UPDATE transcript_blocks
             SET end_ms = ?1, text = ?2, words_json = ?3
             WHERE id = ?4",
            params![mid_ms, before_text, first_words_json, block_id],
        )?;

        let second_id = format!("blk-{}", Uuid::new_v4());
        tx.execute(
            "INSERT INTO transcript_blocks
                (id, capture_id, seq, start_ms, end_ms, speaker_id, text, words_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                second_id,
                capture_id,
                orig_seq + 1,
                mid_ms,
                end_ms,
                speaker_id,
                after_text,
                second_words_json,
            ],
        )?;

        rebuild_capture_fts(&tx, &capture_id)?;

        let first = load_transcript_block_in_conn(&tx, block_id)?;
        let second = load_transcript_block_in_conn(&tx, &second_id)?;
        tx.commit()?;
        self.clear_block_edit_burst(block_id);
        self.clear_block_edit_burst(&second_id);

        Ok(SplitTranscriptBlocks { first, second })
    }

    /// Merges two adjacent `Transcript` blocks in the same `Capture`, preserving outer
    /// `[first.start_ms, second.end_ms]`, concatenating `text`, `words_json`, and any
    /// attached `Editor Notes`, and resequencing remaining blocks cleanly.
    pub fn merge_transcript_blocks(
        &self,
        first_block_id: &str,
        second_block_id: &str,
    ) -> VhResult<TranscriptBlock> {
        if first_block_id == second_block_id {
            return Err(VhError::Validation(
                "Cannot merge a Transcript block with itself".into(),
            ));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let first_raw: (String, i64, i64, Option<String>, String, Option<String>) = tx
            .query_row(
                "SELECT capture_id, start_ms, end_ms, speaker_id, text, words_json
                 FROM transcript_blocks WHERE id = ?1",
                params![first_block_id],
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
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{first_block_id}' not found")))?;

        let second_raw: (String, i64, i64, Option<String>, String, Option<String>) = tx
            .query_row(
                "SELECT capture_id, start_ms, end_ms, speaker_id, text, words_json
                 FROM transcript_blocks WHERE id = ?1",
                params![second_block_id],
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
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{second_block_id}' not found")))?;

        let capture_id = first_raw.0;
        if capture_id != second_raw.0 {
            return Err(VhError::Validation(
                "Cannot merge Transcript blocks from different Captures".into(),
            ));
        }

        // Verify strict adjacency in sequence order
        let ordered_ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM transcript_blocks
                 WHERE capture_id = ?1
                 ORDER BY seq ASC, start_ms ASC",
            )?;
            let ids = stmt
                .query_map(params![capture_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            ids
        };
        let pos_first = ordered_ids.iter().position(|id| id == first_block_id);
        let pos_second = ordered_ids.iter().position(|id| id == second_block_id);
        if !matches!((pos_first, pos_second), (Some(i), Some(j)) if i + 1 == j) {
            return Err(VhError::Validation(
                "Only adjacent Transcript blocks can be merged".into(),
            ));
        }

        let merged_start_ms = first_raw.1.min(second_raw.1);
        let merged_end_ms = second_raw.2.max(first_raw.2);
        let merged_speaker_id = first_raw.3.clone().or_else(|| second_raw.3.clone());
        let speakers_differed = first_raw.3 != second_raw.3;

        let t1 = first_raw.4.trim_end();
        let t2 = second_raw.4.trim_start();
        let merged_text = match (t1.is_empty(), t2.is_empty()) {
            (true, true) => String::new(),
            (false, true) => t1.to_string(),
            (true, false) => t2.to_string(),
            (false, false) => format!("{t1} {t2}"),
        };

        let mut merged_words =
            parse_or_interpolate_words(first_raw.5.as_deref(), &first_raw.4, first_raw.1, first_raw.2);
        let second_words = parse_or_interpolate_words(
            second_raw.5.as_deref(),
            &second_raw.4,
            second_raw.1,
            second_raw.2,
        );
        merged_words.extend(second_words);
        if !are_words_monotonic(&merged_words) {
            merged_words = interpolate_word_anchors(&merged_text, merged_start_ms, merged_end_ms);
        }
        let merged_words_json = serde_json::to_string(&merged_words)?;

        // Merge any Editor Notes without data loss
        let note1: Option<String> = tx
            .query_row(
                "SELECT text FROM editor_notes WHERE block_id = ?1",
                params![first_block_id],
                |r| r.get(0),
            )
            .optional()?;
        let note2: Option<String> = tx
            .query_row(
                "SELECT text FROM editor_notes WHERE block_id = ?1",
                params![second_block_id],
                |r| r.get(0),
            )
            .optional()?;

        let merged_note = match (note1, note2) {
            (Some(n1), Some(n2)) => Some(format!("{}\n{}", n1.trim(), n2.trim())),
            (Some(n1), None) => Some(n1),
            (None, Some(n2)) => Some(n2),
            (None, None) => None,
        };

        tx.execute(
            "UPDATE transcript_blocks
             SET start_ms = ?1, end_ms = ?2, speaker_id = ?3, text = ?4, words_json = ?5
             WHERE id = ?6",
            params![
                merged_start_ms,
                merged_end_ms,
                merged_speaker_id,
                merged_text,
                merged_words_json,
                first_block_id,
            ],
        )?;

        if let Some(note_text) = merged_note {
            let now_str = Utc::now().to_rfc3339();
            tx.execute(
                "INSERT INTO editor_notes (block_id, capture_id, text, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(block_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
                params![first_block_id, capture_id, note_text, now_str],
            )?;
        }

        tx.execute(
            "DELETE FROM transcript_blocks WHERE id = ?1",
            params![second_block_id],
        )?;

        // Resequence remaining blocks 0..N
        let remaining_ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM transcript_blocks
                 WHERE capture_id = ?1
                 ORDER BY seq ASC, start_ms ASC",
            )?;
            let ids = stmt
                .query_map(params![capture_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            ids
        };
        for (idx, bid) in remaining_ids.iter().enumerate() {
            tx.execute(
                "UPDATE transcript_blocks SET seq = ?1 WHERE id = ?2",
                params![idx as i64, bid],
            )?;
        }

        if speakers_differed {
            recompute_capture_speaker_talk_ms_from_blocks(&tx, &capture_id)?;
        }

        rebuild_capture_fts(&tx, &capture_id)?;
        let merged_block = load_transcript_block_in_conn(&tx, first_block_id)?;
        tx.commit()?;
        self.clear_block_edit_burst(first_block_id);
        self.clear_block_edit_burst(second_block_id);

        Ok(merged_block)
    }

    /// Renames a speaker across an entire `Capture` and updates `archive_fts`.
    pub fn rename_speaker(
        &self,
        capture_id: &str,
        speaker_id: &str,
        new_name: &str,
    ) -> VhResult<CaptureDetail> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation("Speaker name cannot be empty".into()));
        }

        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE speakers SET name = ?1 WHERE id = ?2 AND capture_id = ?3",
            params![trimmed, speaker_id, capture_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Speaker '{speaker_id}' not found in Capture '{capture_id}'"
            )));
        }

        rebuild_capture_fts(&conn, capture_id)?;
        self.load_capture_detail_in_conn(&conn, capture_id, Utc::now())
    }

    /// Reassigns all `transcript_blocks` from `source_speaker_id` to `target_speaker_id`,
    /// removes `source_speaker_id`, and recomputes accurate `talk_ms` and talk-time shares.
    pub fn merge_speakers(
        &self,
        capture_id: &str,
        source_speaker_id: &str,
        target_speaker_id: &str,
    ) -> VhResult<CaptureDetail> {
        if source_speaker_id == target_speaker_id {
            return Err(VhError::Validation(
                "Source and target speakers must be distinct".into(),
            ));
        }

        let now = Utc::now();
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let (src_talk_ms, src_is_self): (i64, i64) = tx
            .query_row(
                "SELECT talk_ms, is_self FROM speakers WHERE id = ?1 AND capture_id = ?2",
                params![source_speaker_id, capture_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                VhError::NotFound(format!(
                    "Speaker '{source_speaker_id}' not found in Capture '{capture_id}'"
                ))
            })?;

        let (tgt_talk_ms, tgt_is_self): (i64, i64) = tx
            .query_row(
                "SELECT talk_ms, is_self FROM speakers WHERE id = ?1 AND capture_id = ?2",
                params![target_speaker_id, capture_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                VhError::NotFound(format!(
                    "Speaker '{target_speaker_id}' not found in Capture '{capture_id}'"
                ))
            })?;

        let stored_total: i64 = tx.query_row(
            "SELECT COALESCE(SUM(talk_ms), 0) FROM speakers WHERE capture_id = ?1",
            params![capture_id],
            |r| r.get(0),
        )?;
        let blocks_total: i64 = tx.query_row(
            "SELECT COALESCE(SUM(MAX(0, end_ms - start_ms)), 0)
             FROM transcript_blocks
             WHERE capture_id = ?1 AND speaker_id IS NOT NULL",
            params![capture_id],
            |r| r.get(0),
        )?;

        tx.execute(
            "UPDATE transcript_blocks
             SET speaker_id = ?1
             WHERE capture_id = ?2 AND speaker_id = ?3",
            params![target_speaker_id, capture_id, source_speaker_id],
        )?;

        let merged_self = if src_is_self != 0 || tgt_is_self != 0 {
            1
        } else {
            0
        };
        tx.execute(
            "UPDATE speakers SET is_self = ?1 WHERE id = ?2 AND capture_id = ?3",
            params![merged_self, target_speaker_id, capture_id],
        )?;

        tx.execute(
            "DELETE FROM speakers WHERE id = ?1 AND capture_id = ?2",
            params![source_speaker_id, capture_id],
        )?;

        if blocks_total > 0 && stored_total == blocks_total {
            recompute_capture_speaker_talk_ms_from_blocks(&tx, capture_id)?;
        } else {
            tx.execute(
                "UPDATE speakers SET talk_ms = ?1 WHERE id = ?2 AND capture_id = ?3",
                params![tgt_talk_ms + src_talk_ms, target_speaker_id, capture_id],
            )?;
        }

        rebuild_capture_fts(&tx, capture_id)?;
        let detail = self.load_capture_detail_in_conn(&tx, capture_id, now)?;
        tx.commit()?;

        Ok(detail)
    }

    /// Upserts a per-block `Editor Note` (kept structurally separate from spoken `Transcript` prose).
    /// Passing empty/whitespace text deletes any existing `Editor Note` for that block.
    pub fn upsert_editor_note(&self, block_id: &str, text: &str) -> VhResult<TranscriptBlock> {
        let conn = self.lock_conn()?;
        let capture_id: String = conn
            .query_row(
                "SELECT capture_id FROM transcript_blocks WHERE id = ?1",
                params![block_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{block_id}' not found")))?;

        let trimmed = text.trim();
        if trimmed.is_empty() {
            conn.execute(
                "DELETE FROM editor_notes WHERE block_id = ?1",
                params![block_id],
            )?;
        } else {
            let updated_at = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO editor_notes (block_id, capture_id, text, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(block_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
                params![block_id, capture_id, trimmed, updated_at],
            )?;
        }

        rebuild_capture_fts(&conn, &capture_id)?;
        load_transcript_block_in_conn(&conn, block_id)
    }

    pub fn delete_editor_note(&self, block_id: &str) -> VhResult<TranscriptBlock> {
        self.upsert_editor_note(block_id, "")
    }
}
