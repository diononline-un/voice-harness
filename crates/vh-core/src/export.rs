use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::error::{VhError, VhResult};
use crate::models::{CaptureDetail, CaptureFilter, CaptureKind, MediaStorageKind};
use crate::service::VhService;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedCaptureFiles {
    pub capture_id: String,
    pub title: String,
    pub slug: String,
    pub markdown_path: String,
    pub meta_json_path: String,
    pub audio_path: Option<String>,
    pub markdown_preview: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceExportReport {
    pub workspace_id: String,
    pub workspace_name: String,
    pub dest_dir: String,
    pub workspace_index_path: String,
    pub captures: Vec<ExportedCaptureFiles>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionReadyExport {
    pub capture_id: String,
    pub title: String,
    pub filename: String,
    pub markdown: String,
    pub notion_new_page_url: String,
    pub excluded_private_notes: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptureExportMetadata {
    #[serde(flatten)]
    capture: CaptureDetail,
    exported_at: String,
    bundled_audio_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceExportIndexEntry {
    capture_id: String,
    title: String,
    slug: String,
    capture_kind: String,
    area: String,
    sub_area: Option<String>,
    folder: Option<String>,
    pinned: bool,
    recorded_at: String,
    duration_ms: i64,
    tags: Vec<String>,
    markdown_file: String,
    meta_json_file: String,
    audio_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceExportIndex {
    workspace_id: String,
    workspace_name: String,
    exported_at: String,
    include_audio: bool,
    capture_count: usize,
    captures: Vec<WorkspaceExportIndexEntry>,
}

pub fn slugify_title(title: &str, fallback_id: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 56 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        fallback_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(32)
            .collect()
    } else {
        trimmed
    }
}

fn format_mm_ss(ms: i64) -> String {
    let total_sec = (ms.max(0)) / 1000;
    let mins = total_sec / 60;
    let secs = total_sec % 60;
    format!("{mins:02}:{secs:02}")
}

fn format_notion_date(recorded_at: &str) -> String {
    if let Ok(dt) = DateTime::parse_from_rfc3339(recorded_at) {
        dt.with_timezone(&Utc).format("%Y-%m-%d %H:%M").to_string()
    } else {
        recorded_at.trim().to_string()
    }
}

fn escape_yaml_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn render_capture_markdown(
    detail: &CaptureDetail,
    bundled_audio_filename: Option<&str>,
) -> String {
    let mut md = String::new();

    // YAML Frontmatter
    md.push_str("---\n");
    md.push_str(&format!("id: \"{}\"\n", escape_yaml_str(&detail.id)));
    md.push_str(&format!("title: \"{}\"\n", escape_yaml_str(&detail.title)));
    md.push_str(&format!(
        "workspace_id: \"{}\"\n",
        escape_yaml_str(&detail.workspace_id)
    ));
    md.push_str(&format!("capture_kind: \"{}\"\n", detail.capture_kind));
    md.push_str(&format!("area: \"{}\"\n", detail.area));
    if let Some(ref sub) = detail.sub_area {
        md.push_str(&format!("sub_area: \"{}\"\n", escape_yaml_str(sub)));
    }
    if let Some(ref folder) = detail.folder {
        md.push_str(&format!("folder: \"{}\"\n", escape_yaml_str(folder)));
    }
    md.push_str(&format!("pinned: {}\n", detail.pinned));
    md.push_str(&format!(
        "recorded_at: \"{}\"\n",
        escape_yaml_str(&detail.recorded_at)
    ));
    md.push_str(&format!("duration_ms: {}\n", detail.duration_ms));
    md.push_str(&format!(
        "duration: \"{}\"\n",
        format_mm_ss(detail.duration_ms)
    ));
    md.push_str(&format!(
        "asr_model: \"{}\"\n",
        escape_yaml_str(&detail.asr_model)
    ));
    md.push_str(&format!(
        "source_label: \"{}\"\n",
        escape_yaml_str(&detail.source_label)
    ));
    md.push_str(&format!(
        "media_storage_kind: \"{}\"\n",
        detail.media_storage_kind.as_str()
    ));
    if let Some(audio_file) = bundled_audio_filename {
        md.push_str(&format!(
            "bundled_audio: \"{}\"\n",
            escape_yaml_str(audio_file)
        ));
    }
    if detail.tags.is_empty() {
        md.push_str("tags: []\n");
    } else {
        md.push_str("tags:\n");
        for tag in &detail.tags {
            md.push_str(&format!("  - \"#{}\"\n", escape_yaml_str(tag)));
        }
    }
    md.push_str("---\n\n");

    // Heading & summary line
    md.push_str(&format!("# {}\n\n", detail.title));
    let area_display = match &detail.sub_area {
        Some(sub) => format!("{} / {}", detail.area, sub),
        None => detail.area.to_string(),
    };
    md.push_str(&format!(
        "- **Capture Kind:** {}\n- **Area:** {}\n- **Recorded:** {}\n- **Duration:** {}\n",
        detail.capture_kind,
        area_display,
        detail.recorded_at,
        format_mm_ss(detail.duration_ms)
    ));
    if let Some(ref folder) = detail.folder {
        md.push_str(&format!("- **Folder:** {folder}\n"));
    }
    if !detail.tags.is_empty() {
        let hash_tags = detail
            .tags
            .iter()
            .map(|t| format!("#{t}"))
            .collect::<Vec<_>>()
            .join(" ");
        md.push_str(&format!("- **Tags:** {hash_tags}\n"));
    }
    if let Some(audio_file) = bundled_audio_filename {
        md.push_str(&format!("- **Audio File:** `{audio_file}`\n"));
    }
    md.push('\n');

    // Speakers & talk-time share (Capture-Meeting)
    if detail.capture_kind == CaptureKind::CaptureMeeting && !detail.speakers.is_empty() {
        md.push_str("## Speakers\n\n");
        for spk in &detail.speakers {
            md.push_str(&format!(
                "- **{}** — {}% ({})\n",
                spk.name,
                spk.share_pct,
                format_mm_ss(spk.talk_ms)
            ));
        }
        md.push('\n');
    }

    // Timestamped Transcript + distinct Editor Notes
    md.push_str("## Transcript\n\n");
    if detail.blocks.is_empty() {
        md.push_str("_No Transcript blocks recorded._\n\n");
    } else {
        for blk in &detail.blocks {
            let range_label = format!(
                "[{} – {}]",
                format_mm_ss(blk.start_ms),
                format_mm_ss(blk.end_ms)
            );
            if detail.capture_kind == CaptureKind::CaptureMeeting {
                let spk_name = blk
                    .speaker_id
                    .as_ref()
                    .and_then(|sid| detail.speakers.iter().find(|s| &s.id == sid))
                    .map(|s| s.name.as_str())
                    .unwrap_or("Speaker");
                md.push_str(&format!("### {range_label} {spk_name}\n\n{}\n\n", blk.text));
            } else {
                md.push_str(&format!("**{range_label}** {}\n\n", blk.text));
            }

            if let Some(ref note) = blk.editor_note {
                let mut lines = note.lines();
                if let Some(first_line) = lines.next() {
                    md.push_str(&format!("> **Editor Note:** {first_line}\n"));
                    for extra in lines {
                        md.push_str(&format!("> {extra}\n"));
                    }
                    md.push('\n');
                }
            }
        }
    }

    // Persisted Polish Outputs
    if !detail.polish_outputs.is_empty() {
        md.push_str("## Polish Outputs\n\n");
        for po in &detail.polish_outputs {
            md.push_str(&format!(
                "### {} (v{} · {} · {} tok)\n\n",
                po.profile_name, po.version_num, po.model, po.tokens_used
            ));
            if !po.summary.trim().is_empty() {
                md.push_str(&format!("{}\n\n", po.summary.trim()));
            }
            if !po.content_md.trim().is_empty() {
                md.push_str(&format!("{}\n\n", po.content_md.trim()));
            }
        }
    }

    // Extracted Tasks
    if !detail.tasks.is_empty() {
        md.push_str("## Tasks\n\n");
        for task in &detail.tasks {
            let check = if task.done { "x" } else { " " };
            let owner_suffix = match &task.owner {
                Some(owner) if !owner.trim().is_empty() => format!(" ({})", owner.trim()),
                _ => String::new(),
            };
            md.push_str(&format!(
                "- [{}] [{}] {}{}\n",
                check,
                format_mm_ss(task.source_ms),
                task.text,
                owner_suffix
            ));
        }
        md.push('\n');
    }

    md
}

fn write_capture_bundle(
    detail: &CaptureDetail,
    slug: &str,
    dest_dir: &Path,
    include_audio: bool,
    exported_at: &str,
) -> VhResult<(ExportedCaptureFiles, Option<String>)> {
    fs::create_dir_all(dest_dir)?;

    let mut bundled_audio_filename: Option<String> = None;
    let mut bundled_audio_full_path: Option<String> = None;

    if include_audio && detail.media_storage_kind != MediaStorageKind::Removed {
        if let Some(ref media_path_str) = detail.media_path {
            let src_path = Path::new(media_path_str);
            if src_path.is_file() {
                let ext = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .filter(|e| !e.trim().is_empty())
                    .unwrap_or("opus");
                let filename = format!("{slug}.{ext}");
                let dest_audio = dest_dir.join(&filename);
                fs::copy(src_path, &dest_audio)?;
                bundled_audio_filename = Some(filename);
                bundled_audio_full_path = Some(dest_audio.to_string_lossy().into_owned());
            }
        }
    }

    let markdown = render_capture_markdown(detail, bundled_audio_filename.as_deref());
    let md_path = dest_dir.join(format!("{slug}.md"));
    fs::write(&md_path, &markdown)?;

    let meta = CaptureExportMetadata {
        capture: detail.clone(),
        exported_at: exported_at.to_string(),
        bundled_audio_file: bundled_audio_filename.clone(),
    };
    let meta_json = serde_json::to_string_pretty(&meta)?;
    let meta_path = dest_dir.join(format!("{slug}.meta.json"));
    fs::write(&meta_path, meta_json)?;

    let files = ExportedCaptureFiles {
        capture_id: detail.id.clone(),
        title: detail.title.clone(),
        slug: slug.to_string(),
        markdown_path: md_path.to_string_lossy().into_owned(),
        meta_json_path: meta_path.to_string_lossy().into_owned(),
        audio_path: bundled_audio_full_path,
        markdown_preview: markdown,
    };

    Ok((files, bundled_audio_filename))
}

impl VhService {
    /// Exports a single `Capture` to `dest_dir` as `<slug>.md` + `<slug>.meta.json`
    /// and optionally copies the underlying `.opus`/media file when `include_audio == true`.
    pub fn export_capture(
        &self,
        capture_id: &str,
        dest_dir: impl AsRef<Path>,
        include_audio: bool,
    ) -> VhResult<ExportedCaptureFiles> {
        let now = Utc::now();
        let detail = self.get_capture_detail(capture_id, now)?;
        let slug = slugify_title(&detail.title, &detail.id);
        let exported_at = now.to_rfc3339();
        let (files, _) =
            write_capture_bundle(&detail, &slug, dest_dir.as_ref(), include_audio, &exported_at)?;
        Ok(files)
    }

    /// Exports an entire `Workspace` to `dest_dir`, writing `<slug>.md` + `<slug>.meta.json`
    /// (plus optional audio copy) for every `Capture` alongside a `workspace.json` index.
    pub fn export_workspace(
        &self,
        workspace_id: &str,
        dest_dir: impl AsRef<Path>,
        include_audio: bool,
    ) -> VhResult<WorkspaceExportReport> {
        let now = Utc::now();
        let workspace_name: String = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT name FROM workspaces WHERE id = ?1",
                params![workspace_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Workspace '{workspace_id}' not found")))?
        };

        let dest = dest_dir.as_ref();
        fs::create_dir_all(dest)?;

        let summaries = self.list_captures(
            &CaptureFilter {
                workspace_id: workspace_id.to_string(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        )?;

        let exported_at = now.to_rfc3339();
        let mut used_slugs: HashSet<String> = HashSet::new();
        let mut exported_captures = Vec::with_capacity(summaries.len());
        let mut index_entries = Vec::with_capacity(summaries.len());

        for summary in &summaries {
            let detail = self.get_capture_detail(&summary.id, now)?;
            let base_slug = slugify_title(&detail.title, &detail.id);
            let mut slug = base_slug.clone();
            let mut suffix = 2_usize;
            while !used_slugs.insert(slug.clone()) {
                slug = format!("{base_slug}-{suffix}");
                suffix += 1;
            }

            let (files, audio_filename) =
                write_capture_bundle(&detail, &slug, dest, include_audio, &exported_at)?;

            index_entries.push(WorkspaceExportIndexEntry {
                capture_id: detail.id.clone(),
                title: detail.title.clone(),
                slug: slug.clone(),
                capture_kind: detail.capture_kind.as_str().to_string(),
                area: detail.area.as_str().to_string(),
                sub_area: detail.sub_area.clone(),
                folder: detail.folder.clone(),
                pinned: detail.pinned,
                recorded_at: detail.recorded_at.clone(),
                duration_ms: detail.duration_ms,
                tags: detail.tags.clone(),
                markdown_file: format!("{slug}.md"),
                meta_json_file: format!("{slug}.meta.json"),
                audio_file: audio_filename,
            });
            exported_captures.push(files);
        }

        let ws_index = WorkspaceExportIndex {
            workspace_id: workspace_id.to_string(),
            workspace_name: workspace_name.clone(),
            exported_at,
            include_audio,
            capture_count: exported_captures.len(),
            captures: index_entries,
        };
        let ws_index_json = serde_json::to_string_pretty(&ws_index)?;
        let ws_index_path = dest.join("workspace.json");
        fs::write(&ws_index_path, ws_index_json)?;

        Ok(WorkspaceExportReport {
            workspace_id: workspace_id.to_string(),
            workspace_name,
            dest_dir: dest.to_string_lossy().into_owned(),
            workspace_index_path: ws_index_path.to_string_lossy().into_owned(),
            captures: exported_captures,
        })
    }

    /// Builds a 1-click Notion-optimized Markdown export for a capture.
    /// HARD PRIVACY INVARIANT: Never reads `capture_private_notes`.
    pub fn build_notion_ready_markdown(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<NotionReadyExport> {
        let detail = self.get_capture_detail(capture_id, now)?;
        let open_commitments: Vec<_> = self
            .list_commitments(&detail.workspace_id, now)?
            .into_iter()
            .filter(|c| c.capture_id.as_deref() == Some(capture_id) && c.status == "open")
            .collect();

        let mut md = String::new();
        md.push_str(&format!("# {}\n\n", detail.title));

        // Callout metadata line
        let area_display = match &detail.sub_area {
            Some(sub) if !sub.trim().is_empty() => format!("{} / {}", detail.area, sub.trim()),
            _ => detail.area.to_string(),
        };
        let speakers_display = if detail.speakers.is_empty() {
            "Self".to_string()
        } else {
            detail
                .speakers
                .iter()
                .map(|s| s.name.trim())
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut meta_parts = vec![
            format!("**Date:** {}", format_notion_date(&detail.recorded_at)),
            format!("**Duration:** {}", format_mm_ss(detail.duration_ms)),
            format!("**Area:** {area_display}"),
            format!("**Speakers:** {speakers_display}"),
        ];
        if !detail.tags.is_empty() {
            let hash_tags = detail
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ");
            meta_parts.push(format!("**Tags:** {hash_tags}"));
        }
        md.push_str(&format!("> {}\n\n", meta_parts.join(" · ")));

        // Summary & Key Points
        md.push_str("## Summary & Key Points\n\n");
        let mut wrote_summary = false;
        if let Some(latest_polish) = detail.polish_outputs.first() {
            let summary_trim = latest_polish.summary.trim();
            let content_trim = latest_polish.content_md.trim();
            if !summary_trim.is_empty() {
                md.push_str(summary_trim);
                md.push_str("\n\n");
                wrote_summary = true;
            }
            if !content_trim.is_empty() && content_trim != summary_trim {
                md.push_str(content_trim);
                md.push_str("\n\n");
                wrote_summary = true;
            }
        }
        let notes_trim = detail.meeting_notes_md.trim();
        if !notes_trim.is_empty() {
            if wrote_summary {
                md.push_str("### Meeting Notes\n\n");
            }
            md.push_str(notes_trim);
            md.push_str("\n\n");
            wrote_summary = true;
        }
        if !wrote_summary {
            md.push_str("_No summary or notes captured yet._\n\n");
        }

        // Action Items & Commitments (Notion interactive To-Do checkboxes)
        md.push_str("## Action Items & Commitments\n\n");
        let mut seen_action_texts: HashSet<String> = HashSet::new();
        let mut wrote_actions = false;

        for c in &open_commitments {
            let text = c.text.trim();
            if text.is_empty() {
                continue;
            }
            seen_action_texts.insert(text.to_lowercase());
            let owner_trim = c.owner_name.trim();
            let badge = match c.direction.as_str() {
                "i_owe" => "I owe".to_string(),
                "they_owe" => {
                    if !owner_trim.is_empty() {
                        format!("They owe · {owner_trim}")
                    } else {
                        "They owe".to_string()
                    }
                }
                _ => {
                    if !owner_trim.is_empty() {
                        owner_trim.to_string()
                    } else {
                        "Owner".to_string()
                    }
                }
            };
            let ts = format!("@{}", format_mm_ss(c.source_ms));
            let suffix = match c.deadline_at.as_deref().and_then(|d| d.get(0..10)) {
                Some(due) => format!(" (Due {due} · {ts})"),
                None => format!(" ({ts})"),
            };
            md.push_str(&format!("- [ ] **[{badge}]** {text}{suffix}\n"));
            wrote_actions = true;
        }

        for task in detail.tasks.iter().filter(|t| !t.done) {
            let text = task.text.trim();
            if text.is_empty() || !seen_action_texts.insert(text.to_lowercase()) {
                continue;
            }
            let badge = task
                .owner
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Owner");
            let ts = format!("@{}", format_mm_ss(task.source_ms));
            md.push_str(&format!("- [ ] **[{badge}]** {text} ({ts})\n"));
            wrote_actions = true;
        }

        if !wrote_actions {
            md.push_str("_No open action items or commitments._\n");
        }
        md.push('\n');

        // Transcript
        md.push_str("## Transcript\n\n");
        let speaker_by_id: HashMap<&str, &str> = detail
            .speakers
            .iter()
            .map(|s| (s.id.as_str(), s.name.as_str()))
            .collect();
        let mut wrote_blocks = false;
        for blk in &detail.blocks {
            let text = blk.text.trim();
            if text.is_empty() {
                continue;
            }
            let spk = blk
                .speaker_id
                .as_deref()
                .and_then(|sid| speaker_by_id.get(sid).copied())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Speaker");
            md.push_str(&format!(
                "**[{}] {}:** {}\n\n",
                format_mm_ss(blk.start_ms),
                spk,
                text
            ));
            wrote_blocks = true;
        }
        if !wrote_blocks {
            md.push_str("_No transcript blocks recorded._\n");
        }

        let filename = format!("{}-notion.md", slugify_title(&detail.title, &detail.id));

        Ok(NotionReadyExport {
            capture_id: detail.id,
            title: detail.title,
            filename,
            markdown: md,
            notion_new_page_url: "https://www.notion.so/new".to_string(),
            excluded_private_notes: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::UpsertCommitmentInput;
    use crate::models::{Area, MediaType, NewBlockInput, NewCaptureInput, NewSpeakerInput};
    use chrono::TimeZone;
    use tempfile::TempDir;

    #[test]
    fn build_notion_ready_markdown_formats_structure_and_excludes_private_notes() {
        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Consulting", now).unwrap();

        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Q4 Architecture & Pricing Sync".into(),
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
                    tags: vec!["architecture".into(), "pricing".into()],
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
                    blocks: vec![
                        NewBlockInput {
                            start_ms: 12_000,
                            end_ms: 25_000,
                            speaker_slot_id: Some("spk-you".into()),
                            text: "I will send the updated pricing proposal by Thursday.".into(),
                        },
                        NewBlockInput {
                            start_ms: 45_000,
                            end_ms: 60_000,
                            speaker_slot_id: Some("spk-1".into()),
                            text: "Great, we will confirm the rollout schedule on our side.".into(),
                        },
                    ],
                    suggested_destination: None,
                    recorded_at: Some(now.to_rfc3339()),
                },
                now,
            )
            .unwrap();

        svc.update_capture_meeting_notes(&cap.id, "- Confirm SLA tier for enterprise rollout")
            .unwrap();

        svc.ensure_builtin_profiles(now).unwrap();
        svc.persist_polish_result(
            &ws.id,
            &cap.id,
            &cap.title,
            cap.duration_ms,
            "prof-meeting-distill",
            "Meeting Distill",
            "local",
            "test-model",
            100,
            crate::polish::ParsedPolishPayload {
                summary: "Aligned on Q4 architecture milestones and pricing structure.".into(),
                content_md: "- Keep SQLite WAL backend\n- Target Q4 launch".into(),
                tasks: vec![],
                memory_cards: vec![],
            },
            now,
        )
        .unwrap();

        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: Some(cap.id.clone()),
                project_id: None,
                person_id: None,
                direction: Some("i_owe".into()),
                text: "Send updated pricing proposal".into(),
                owner_name: Some("You".into()),
                evidence_quote: None,
                source_ms: Some(12_000),
                deadline_at: Some("2026-12-31T17:00:00Z".into()),
                due_hint: None,
            },
            now,
        )
        .unwrap();

        let done_commitment = svc
            .upsert_commitment(
                UpsertCommitmentInput {
                    workspace_id: ws.id.clone(),
                    capture_id: Some(cap.id.clone()),
                    project_id: None,
                    person_id: None,
                    direction: Some("they_owe".into()),
                    text: "Already finished item".into(),
                    owner_name: Some("Lea Weber".into()),
                    evidence_quote: None,
                    source_ms: Some(20_000),
                    deadline_at: None,
                    due_hint: None,
                },
                now,
            )
            .unwrap();
        svc.update_commitment_status(&done_commitment.id, "done", None, now)
            .unwrap();

        // Plant confidential private note that MUST NEVER appear in Notion export
        svc.upsert_private_note(
            &cap.id,
            "PRIVATE_FIREWALL_SENTINEL: floor rate is 115 EUR/h, never reveal to client",
            now,
        )
        .unwrap();

        let export = svc.build_notion_ready_markdown(&cap.id, now).unwrap();
        assert_eq!(export.capture_id, cap.id);
        assert_eq!(export.title, "Q4 Architecture & Pricing Sync");
        assert_eq!(export.filename, "q4-architecture-pricing-sync-notion.md");
        assert_eq!(export.notion_new_page_url, "https://www.notion.so/new");
        assert!(export.excluded_private_notes);

        // Verify Notion-ready Markdown sections & structure
        assert!(export.markdown.contains("# Q4 Architecture & Pricing Sync"));
        assert!(export.markdown.contains(
            "> **Date:** 2026-12-28 10:00 · **Duration:** 30:00 · **Area:** Meetings / Work · **Speakers:** You, Lea Weber · **Tags:** #architecture #pricing"
        ));
        assert!(export.markdown.contains("## Summary & Key Points"));
        assert!(export
            .markdown
            .contains("Aligned on Q4 architecture milestones and pricing structure."));
        assert!(export
            .markdown
            .contains("Confirm SLA tier for enterprise rollout"));
        assert!(export.markdown.contains("## Action Items & Commitments"));
        assert!(export
            .markdown
            .contains("- [ ] **[I owe]** Send updated pricing proposal (Due 2026-12-31 · @00:12)"));
        assert!(!export.markdown.contains("Already finished item"));
        assert!(export.markdown.contains("## Transcript"));
        assert!(export
            .markdown
            .contains("**[00:12] You:** I will send the updated pricing proposal by Thursday."));
        assert!(export
            .markdown
            .contains("**[00:45] Lea Weber:** Great, we will confirm the rollout schedule on our side."));

        // Hard privacy firewall check
        assert!(!export.markdown.contains("PRIVATE_FIREWALL_SENTINEL"));
        assert!(!export.markdown.contains("115 EUR/h"));
    }
}
