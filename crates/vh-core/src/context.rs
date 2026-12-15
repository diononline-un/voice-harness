//! Linked Project / Git Context & Durable User Notes (`<= 4,000`-Token Cap, Issue #15).
//!
//! Indexes linked `git_repo` and `directory` roots (`GLOSSARY.md`, `README.md`, current Git branch,
//! and recent 10 commit titles) alongside durable `note` entries, enforcing a strict `<= 4,000`
//! estimated token cap (`<= 16,000` characters) with clean line-boundary truncation.

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::service::VhService;

pub const MAX_WORKSPACE_CONTEXT_TOKENS: usize = 4_000;
pub const MAX_WORKSPACE_CONTEXT_CHARS: usize = 16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextSourceKind {
    GitRepo,
    Directory,
    Note,
}

impl ContextSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GitRepo => "git_repo",
            Self::Directory => "directory",
            Self::Note => "note",
        }
    }

    pub fn default_token_budget(&self) -> i64 {
        match self {
            Self::GitRepo | Self::Directory => 1_500,
            Self::Note => 800,
        }
    }
}

impl fmt::Display for ContextSourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ContextSourceKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s.trim() {
            "git_repo" => Ok(Self::GitRepo),
            "directory" => Ok(Self::Directory),
            "note" => Ok(Self::Note),
            other => Err(VhError::Validation(format!(
                "Invalid context source_kind '{other}'; expected 'git_repo', 'directory', or 'note'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceContextSource {
    pub id: String,
    pub workspace_id: String,
    pub source_kind: ContextSourceKind,
    pub label: String,
    pub path_or_content: String,
    pub token_budget: i64,
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddWorkspaceContextSourceInput {
    pub workspace_id: String,
    pub source_kind: ContextSourceKind,
    pub label: Option<String>,
    pub path_or_content: String,
    pub token_budget: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSourcePreview {
    pub source: WorkspaceContextSource,
    pub reachable: bool,
    pub status_note: Option<String>,
    pub git_branch: Option<String>,
    pub recent_commits: Vec<String>,
    pub indexed_files: Vec<String>,
    pub estimated_tokens: usize,
    pub was_truncated: bool,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssembledWorkspaceContext {
    pub workspace_id: String,
    pub max_token_budget: usize,
    pub total_estimated_tokens: usize,
    pub was_truncated: bool,
    pub assembled_text: String,
    pub sources: Vec<ContextSourcePreview>,
}

/// Conservative token estimator bounding both `chars / 4` and whitespace-delimited token chunks,
/// guaranteeing `estimate_tokens(s) <= 4_000` implies `s.chars().count() <= 16_000` AND `words <= 4_000`.
pub fn estimate_tokens(text: &str) -> usize {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let char_est = text.chars().count().div_ceil(4);
    let word_est = text
        .split_whitespace()
        .map(|w| w.chars().count().div_ceil(4).max(1))
        .sum::<usize>();
    char_est.max(word_est)
}

/// Truncates `text` cleanly on line boundaries (falling back to word/character boundaries for
/// single oversized lines) so `estimate_tokens(out) <= max_tokens` and `out.chars().count() <= max_tokens * 4`.
pub fn truncate_to_token_budget(text: &str, max_tokens: usize) -> (String, bool) {
    let trimmed = text.trim();
    if max_tokens == 0 || trimmed.is_empty() {
        return (String::new(), !trimmed.is_empty());
    }
    let max_chars = max_tokens.saturating_mul(4);
    if estimate_tokens(trimmed) <= max_tokens && trimmed.chars().count() <= max_chars {
        return (trimmed.to_string(), false);
    }

    let mut acc = String::new();
    for (idx, line) in trimmed.lines().enumerate() {
        let candidate = if idx == 0 && acc.is_empty() {
            line.to_string()
        } else {
            format!("{acc}\n{line}")
        };
        if estimate_tokens(&candidate) <= max_tokens && candidate.chars().count() <= max_chars {
            acc = candidate;
        } else {
            // If `acc` is still empty (first line alone exceeded budget), truncate by words/chars
            if acc.is_empty() {
                for word in line.split_whitespace() {
                    let next = if acc.is_empty() {
                        word.to_string()
                    } else {
                        format!("{acc} {word}")
                    };
                    if estimate_tokens(&next) <= max_tokens && next.chars().count() <= max_chars {
                        acc = next;
                    } else {
                        break;
                    }
                }
                if acc.is_empty() {
                    acc = line.chars().take(max_chars).collect();
                }
            }
            return (acc, true);
        }
    }

    (acc, true)
}

pub(crate) fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(rest);
            }
        }
    } else if trimmed == "~" {
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home);
            }
        }
    }
    PathBuf::from(trimmed)
}

fn find_case_insensitive_root_file(dir: &Path, target_lower: &str) -> Option<(String, PathBuf)> {
    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase() == target_lower {
                Some((name, path))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by(|a, b| a.0.cmp(&b.0));
    matches.into_iter().next()
}

fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let s = String::from_utf8_lossy(&bytes).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn run_git_capture(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn probe_git_repo_info(dir: &Path, kind: ContextSourceKind) -> Option<(String, Vec<String>)> {
    let has_dot_git = dir.join(".git").exists();
    let is_git = if has_dot_git {
        true
    } else if kind == ContextSourceKind::GitRepo {
        run_git_capture(dir, &["rev-parse", "--is-inside-work-tree"])
            .map(|s| s == "true")
            .unwrap_or(false)
    } else {
        false
    };

    if !is_git {
        return None;
    }

    let branch = run_git_capture(dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .or_else(|| run_git_capture(dir, &["symbolic-ref", "--short", "HEAD"]))
        .unwrap_or_else(|| "HEAD".to_string());

    let commits = run_git_capture(dir, &["log", "-n", "10", "--oneline", "--no-decorate"])
        .map(|raw| {
            raw.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Some((branch, commits))
}

struct RawInspectedSource {
    source: WorkspaceContextSource,
    reachable: bool,
    status_note: Option<String>,
    git_branch: Option<String>,
    recent_commits: Vec<String>,
    indexed_files: Vec<String>,
    glossary_doc: Option<(String, String)>,
    readme_doc: Option<(String, String)>,
    full_untruncated_estimate: usize,
}

fn inspect_context_source(source: WorkspaceContextSource) -> RawInspectedSource {
    if source.source_kind == ContextSourceKind::Note {
        let header = format!("### Durable Note: {}", source.label);
        let full = format!("{header}\n{}", source.path_or_content.trim());
        let est = estimate_tokens(&full).max(1);
        return RawInspectedSource {
            source,
            reachable: true,
            status_note: None,
            git_branch: None,
            recent_commits: Vec::new(),
            indexed_files: Vec::new(),
            glossary_doc: None,
            readme_doc: None,
            full_untruncated_estimate: est,
        };
    }

    let resolved_dir = expand_tilde_path(&source.path_or_content);
    if !resolved_dir.exists() || !resolved_dir.is_dir() {
        return RawInspectedSource {
            source,
            reachable: false,
            status_note: Some("Path not found on disk".to_string()),
            git_branch: None,
            recent_commits: Vec::new(),
            indexed_files: Vec::new(),
            glossary_doc: None,
            readme_doc: None,
            full_untruncated_estimate: 0,
        };
    }

    let git_info = probe_git_repo_info(&resolved_dir, source.source_kind);
    let (git_branch, recent_commits) = match git_info {
        Some((b, c)) => (Some(b), c),
        None => (None, Vec::new()),
    };

    let mut indexed_files = Vec::new();
    let glossary_doc = find_case_insensitive_root_file(&resolved_dir, "glossary.md")
        .and_then(|(name, p)| read_text_lossy(&p).map(|txt| (name, txt)));
    if let Some((ref name, _)) = glossary_doc {
        indexed_files.push(name.clone());
    }

    let readme_doc = find_case_insensitive_root_file(&resolved_dir, "readme.md")
        .and_then(|(name, p)| read_text_lossy(&p).map(|txt| (name, txt)));
    if let Some((ref name, _)) = readme_doc {
        indexed_files.push(name.clone());
    }

    let mut raw_parts = vec![format!(
        "### Project: {} ({})",
        source.label,
        source.source_kind.as_str()
    )];
    if let Some(ref b) = git_branch {
        raw_parts.push(format!("Branch: {b}"));
    }
    if !recent_commits.is_empty() {
        let lines = recent_commits
            .iter()
            .map(|c| format!("- {c}"))
            .collect::<Vec<_>>()
            .join("\n");
        raw_parts.push(format!("Recent commits:\n{lines}"));
    }
    if let Some((ref name, ref txt)) = glossary_doc {
        raw_parts.push(format!("{name}:\n{txt}"));
    }
    if let Some((ref name, ref txt)) = readme_doc {
        raw_parts.push(format!("{name}:\n{txt}"));
    }

    let full_joined = raw_parts.join("\n");
    let est = estimate_tokens(&full_joined).max(1);

    RawInspectedSource {
        source,
        reachable: true,
        status_note: None,
        git_branch,
        recent_commits,
        indexed_files,
        glossary_doc,
        readme_doc,
        full_untruncated_estimate: est,
    }
}

fn render_inspected_source_with_budget(
    inspected: &RawInspectedSource,
    allowed_tokens: usize,
) -> (String, bool) {
    if !inspected.reachable || allowed_tokens == 0 {
        return (String::new(), inspected.reachable && allowed_tokens == 0);
    }

    if inspected.source.source_kind == ContextSourceKind::Note {
        let full = format!(
            "### Durable Note: {}\n{}",
            inspected.source.label,
            inspected.source.path_or_content.trim()
        );
        return truncate_to_token_budget(&full, allowed_tokens);
    }

    let mut meta_lines = vec![format!(
        "### Project: {} ({})",
        inspected.source.label,
        inspected.source.source_kind.as_str()
    )];
    if let Some(ref branch) = inspected.git_branch {
        meta_lines.push(format!("Branch: {branch}"));
    }
    if !inspected.recent_commits.is_empty() {
        let commits_block = inspected
            .recent_commits
            .iter()
            .map(|c| format!("- {c}"))
            .collect::<Vec<_>>()
            .join("\n");
        meta_lines.push(format!("Recent commits:\n{commits_block}"));
    }
    let meta_header = meta_lines.join("\n");
    let (bounded_meta, meta_trunc) = truncate_to_token_budget(&meta_header, allowed_tokens);
    let used_meta = estimate_tokens(&bounded_meta);
    if meta_trunc || used_meta >= allowed_tokens {
        return (bounded_meta, meta_trunc || inspected.glossary_doc.is_some() || inspected.readme_doc.is_some());
    }

    let rem_for_docs = allowed_tokens.saturating_sub(used_meta + 2);
    if rem_for_docs == 0 {
        let had_docs = inspected.glossary_doc.is_some() || inspected.readme_doc.is_some();
        return (bounded_meta, had_docs);
    }

    let mut sections = vec![bounded_meta];
    let mut any_truncated = false;

    match (&inspected.glossary_doc, &inspected.readme_doc) {
        (Some((g_name, g_txt)), Some((r_name, r_txt))) => {
            let g_full = format!("{g_name}:\n{g_txt}");
            let r_full = format!("{r_name}:\n{r_txt}");
            let g_est = estimate_tokens(&g_full);
            let r_est = estimate_tokens(&r_full);
            let half = rem_for_docs / 2;

            let (g_budget, r_budget) = if g_est <= half {
                (g_est, rem_for_docs.saturating_sub(g_est))
            } else if r_est <= half {
                (rem_for_docs.saturating_sub(r_est), r_est)
            } else {
                (half, rem_for_docs.saturating_sub(half))
            };

            let (g_part, g_tr) = truncate_to_token_budget(&g_full, g_budget);
            if !g_part.is_empty() {
                sections.push(g_part);
            }
            let used_so_far = estimate_tokens(&sections.join("\n"));
            let r_final_budget = allowed_tokens.saturating_sub(used_so_far + 2).min(r_budget.max(16));
            let (r_part, r_tr) = truncate_to_token_budget(&r_full, r_final_budget);
            if !r_part.is_empty() {
                sections.push(r_part);
            }
            any_truncated = g_tr || r_tr;
        }
        (Some((g_name, g_txt)), None) => {
            let g_full = format!("{g_name}:\n{g_txt}");
            let (g_part, g_tr) = truncate_to_token_budget(&g_full, rem_for_docs);
            if !g_part.is_empty() {
                sections.push(g_part);
            }
            any_truncated = g_tr;
        }
        (None, Some((r_name, r_txt))) => {
            let r_full = format!("{r_name}:\n{r_txt}");
            let (r_part, r_tr) = truncate_to_token_budget(&r_full, rem_for_docs);
            if !r_part.is_empty() {
                sections.push(r_part);
            }
            any_truncated = r_tr;
        }
        (None, None) => {}
    }

    let joined = sections.join("\n");
    let (final_str, outer_tr) = truncate_to_token_budget(&joined, allowed_tokens);
    (final_str, any_truncated || outer_tr)
}

pub(crate) fn list_workspace_context_sources_in_conn(
    conn: &Connection,
    workspace_id: &str,
) -> VhResult<Vec<WorkspaceContextSource>> {
    let mut stmt = conn.prepare(
        "SELECT id, workspace_id, source_kind, label, path_or_content, token_budget, enabled, created_at
         FROM workspace_context_sources
         WHERE workspace_id = ?1
         ORDER BY created_at ASC, rowid ASC",
    )?;
    let rows = stmt.query_map(params![workspace_id], |r| {
        let kind_str: String = r.get(2)?;
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            kind_str,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)? != 0,
            r.get::<_, String>(7)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let r = row?;
        out.push(WorkspaceContextSource {
            id: r.0,
            workspace_id: r.1,
            source_kind: ContextSourceKind::from_str(&r.2)?,
            label: r.3,
            path_or_content: r.4,
            token_budget: r.5,
            enabled: r.6,
            created_at: r.7,
        });
    }
    Ok(out)
}

pub(crate) fn assemble_workspace_context_in_conn(
    conn: &Connection,
    workspace_id: &str,
) -> VhResult<AssembledWorkspaceContext> {
    let sources = list_workspace_context_sources_in_conn(conn, workspace_id)?;
    let inspected: Vec<RawInspectedSource> =
        sources.into_iter().map(inspect_context_source).collect();

    // Determine effective token budgets across enabled & reachable sources so total <= 4,000
    let active_indices: Vec<usize> = inspected
        .iter()
        .enumerate()
        .filter(|(_, item)| item.source.enabled && item.reachable)
        .map(|(i, _)| i)
        .collect();

    let mut desired: Vec<usize> = vec![0; inspected.len()];
    for &idx in &active_indices {
        let configured = (inspected[idx].source.token_budget.clamp(64, 4_000)) as usize;
        desired[idx] = inspected[idx]
            .full_untruncated_estimate
            .min(configured)
            .min(MAX_WORKSPACE_CONTEXT_TOKENS);
    }

    // Reserve capacity for separators ("\n\n") between rendered blocks
    let join_overhead = active_indices.len().saturating_sub(1) * 2;
    let effective_cap = MAX_WORKSPACE_CONTEXT_TOKENS.saturating_sub(join_overhead);

    let mut allocated: Vec<usize> = vec![0; inspected.len()];
    let total_desired: usize = active_indices.iter().map(|&i| desired[i]).sum();
    if total_desired <= effective_cap {
        for &idx in &active_indices {
            allocated[idx] = desired[idx];
        }
    } else if !active_indices.is_empty() {
        // Fair water-filling allocation so small notes are never starved by an oversized README!
        let mut remaining_pool = effective_cap;
        let mut unsettled = active_indices.clone();
        unsettled.sort_by_key(|&i| desired[i]);

        while !unsettled.is_empty() {
            let fair_share = remaining_pool / unsettled.len();
            if desired[unsettled[0]] <= fair_share {
                let idx = unsettled.remove(0);
                allocated[idx] = desired[idx];
                remaining_pool = remaining_pool.saturating_sub(desired[idx]);
            } else {
                let count = unsettled.len();
                for (pos, &idx) in unsettled.iter().enumerate() {
                    let share = if pos + 1 == count {
                        remaining_pool
                    } else {
                        fair_share
                    };
                    allocated[idx] = share;
                    remaining_pool = remaining_pool.saturating_sub(share);
                }
                break;
            }
        }
    }

    let mut previews = Vec::with_capacity(inspected.len());
    let mut assembled_blocks: Vec<String> = Vec::new();
    let mut any_truncated = false;
    let mut running_tokens = 0usize;

    for (idx, item) in inspected.into_iter().enumerate() {
        if !item.source.enabled {
            previews.push(ContextSourcePreview {
                source: item.source,
                reachable: item.reachable,
                status_note: Some("Disabled".to_string()),
                git_branch: item.git_branch,
                recent_commits: item.recent_commits,
                indexed_files: item.indexed_files,
                estimated_tokens: 0,
                was_truncated: false,
                excerpt: String::new(),
            });
            continue;
        }

        if !item.reachable {
            previews.push(ContextSourcePreview {
                source: item.source,
                reachable: false,
                status_note: item.status_note,
                git_branch: None,
                recent_commits: Vec::new(),
                indexed_files: Vec::new(),
                estimated_tokens: 0,
                was_truncated: false,
                excerpt: String::new(),
            });
            continue;
        }

        let remaining_hard = MAX_WORKSPACE_CONTEXT_TOKENS.saturating_sub(running_tokens + 2);
        let budget = allocated[idx].min(remaining_hard);
        let (rendered, was_trunc) = render_inspected_source_with_budget(&item, budget);
        let est = estimate_tokens(&rendered);
        let configured_trunc = item.full_untruncated_estimate > budget;
        let final_trunc = was_trunc || configured_trunc;
        if final_trunc {
            any_truncated = true;
        }
        if !rendered.is_empty() {
            running_tokens += est;
            assembled_blocks.push(rendered.clone());
        }

        let excerpt: String = rendered.chars().take(240).collect();
        previews.push(ContextSourcePreview {
            source: item.source,
            reachable: true,
            status_note: None,
            git_branch: item.git_branch,
            recent_commits: item.recent_commits,
            indexed_files: item.indexed_files,
            estimated_tokens: est,
            was_truncated: final_trunc,
            excerpt,
        });
    }

    let raw_joined = assembled_blocks.join("\n\n");
    let (assembled_text, outer_trunc) =
        truncate_to_token_budget(&raw_joined, MAX_WORKSPACE_CONTEXT_TOKENS);
    if outer_trunc {
        any_truncated = true;
    }
    let total_estimated_tokens = estimate_tokens(&assembled_text);

    Ok(AssembledWorkspaceContext {
        workspace_id: workspace_id.to_string(),
        max_token_budget: MAX_WORKSPACE_CONTEXT_TOKENS,
        total_estimated_tokens,
        was_truncated: any_truncated,
        assembled_text,
        sources: previews,
    })
}

/// Extracts explicit domain terms and proper nouns from enabled `workspace_context_sources`
/// (such as `**Term**` definitions in linked `GLOSSARY.md` files, backticked capitalized identifiers,
/// and mixed-case proper nouns) so `Harness Memory` candidate suggestions and post-polish discrepancy
/// detection are context-aware.
pub(crate) fn extract_linked_context_terms_in_conn(
    conn: &Connection,
    workspace_id: &str,
) -> Vec<String> {
    let Ok(sources) = list_workspace_context_sources_in_conn(conn, workspace_id) else {
        return Vec::new();
    };

    let mut seen_lower = HashSet::new();
    let mut terms = Vec::new();

    let mut push_term = |raw: &str| {
        let cleaned = raw
            .trim()
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
        if cleaned.chars().count() < 3 || cleaned.chars().count() > 36 {
            return;
        }
        if !cleaned.chars().any(|c| c.is_uppercase()) {
            return;
        }
        let lower = cleaned.to_lowercase();
        if seen_lower.insert(lower) {
            terms.push(cleaned.to_string());
        }
    };

    for src in sources.into_iter().filter(|s| s.enabled) {
        let mut docs_to_scan = Vec::new();
        if src.source_kind == ContextSourceKind::Note {
            docs_to_scan.push(src.path_or_content);
        } else {
            let dir = expand_tilde_path(&src.path_or_content);
            if dir.exists() && dir.is_dir() {
                if let Some((_, p)) = find_case_insensitive_root_file(&dir, "glossary.md") {
                    if let Some(txt) = read_text_lossy(&p) {
                        docs_to_scan.push(txt);
                    }
                }
                if let Some((_, p)) = find_case_insensitive_root_file(&dir, "readme.md") {
                    if let Some(txt) = read_text_lossy(&p) {
                        // Scan first 8 KB of README for key identifiers
                        docs_to_scan.push(txt.chars().take(8_192).collect());
                    }
                }
            }
        }

        for doc in docs_to_scan {
            // 1. Markdown bold terms `**Term**` (canonical GLOSSARY.md pattern!)
            let mut rest = doc.as_str();
            while let Some(open_idx) = rest.find("**") {
                let after_open = &rest[open_idx + 2..];
                if let Some(close_idx) = after_open.find("**") {
                    let inner = after_open[..close_idx].trim();
                    if inner.split_whitespace().count() <= 3 {
                        push_term(inner);
                    }
                    rest = &after_open[close_idx + 2..];
                } else {
                    break;
                }
            }

            // 2. Backticked or mixed-case identifiers (`CachyOS`, `PipeWire`, `Ryoku`)
            for token in doc.split_whitespace() {
                let stripped = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
                let has_internal_upper = stripped.chars().skip(1).any(|c| c.is_uppercase());
                if has_internal_upper {
                    push_term(stripped);
                }
            }
        }
    }

    terms
}

fn derive_default_label(kind: ContextSourceKind, path_or_content: &str) -> String {
    match kind {
        ContextSourceKind::Note => {
            let first_line = path_or_content.lines().next().unwrap_or("Durable note").trim();
            let clipped: String = first_line.chars().take(32).collect();
            if clipped.is_empty() {
                "Durable note".to_string()
            } else {
                clipped
            }
        }
        ContextSourceKind::GitRepo | ContextSourceKind::Directory => {
            let p = Path::new(path_or_content.trim().trim_end_matches(['/', '\\']));
            p.file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| path_or_content.trim().to_string())
        }
    }
}

impl VhService {
    pub fn list_workspace_context_sources(
        &self,
        workspace_id: &str,
    ) -> VhResult<Vec<WorkspaceContextSource>> {
        let conn = self.lock_conn()?;
        list_workspace_context_sources_in_conn(&conn, workspace_id)
    }

    pub fn add_workspace_context_source(
        &self,
        input: AddWorkspaceContextSourceInput,
        now: DateTime<Utc>,
    ) -> VhResult<WorkspaceContextSource> {
        let path_or_content = input.path_or_content.trim();
        if path_or_content.is_empty() {
            return Err(VhError::Validation(
                "Context path or note content cannot be empty".into(),
            ));
        }

        let label = input
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| derive_default_label(input.source_kind, path_or_content));

        let token_budget = input
            .token_budget
            .unwrap_or_else(|| input.source_kind.default_token_budget())
            .clamp(64, MAX_WORKSPACE_CONTEXT_TOKENS as i64);

        let id = format!("ctx-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();

        let conn = self.lock_conn()?;
        let ws_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![input.workspace_id],
            |r| r.get(0),
        )?;
        if ws_exists == 0 {
            return Err(VhError::NotFound(format!(
                "Workspace '{}' not found",
                input.workspace_id
            )));
        }

        conn.execute(
            "INSERT INTO workspace_context_sources
                (id, workspace_id, source_kind, label, path_or_content, token_budget, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
            params![
                id,
                input.workspace_id,
                input.source_kind.as_str(),
                label,
                path_or_content,
                token_budget,
                created_at,
            ],
        )?;

        Ok(WorkspaceContextSource {
            id,
            workspace_id: input.workspace_id,
            source_kind: input.source_kind,
            label,
            path_or_content: path_or_content.to_string(),
            token_budget,
            enabled: true,
            created_at,
        })
    }

    pub fn toggle_workspace_context_source(
        &self,
        source_id: &str,
        enabled: bool,
    ) -> VhResult<WorkspaceContextSource> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE workspace_context_sources SET enabled = ?1 WHERE id = ?2",
            params![i32::from(enabled), source_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Context source '{source_id}' not found"
            )));
        }

        let row = conn.query_row(
            "SELECT id, workspace_id, source_kind, label, path_or_content, token_budget, enabled, created_at
             FROM workspace_context_sources WHERE id = ?1",
            params![source_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)? != 0,
                    r.get::<_, String>(7)?,
                ))
            },
        )?;

        Ok(WorkspaceContextSource {
            id: row.0,
            workspace_id: row.1,
            source_kind: ContextSourceKind::from_str(&row.2)?,
            label: row.3,
            path_or_content: row.4,
            token_budget: row.5,
            enabled: row.6,
            created_at: row.7,
        })
    }

    pub fn remove_workspace_context_source(&self, source_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute(
            "DELETE FROM workspace_context_sources WHERE id = ?1",
            params![source_id],
        )?;
        if deleted == 0 {
            return Err(VhError::NotFound(format!(
                "Context source '{source_id}' not found"
            )));
        }
        Ok(())
    }

    pub fn assemble_workspace_context(
        &self,
        workspace_id: &str,
    ) -> VhResult<AssembledWorkspaceContext> {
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
        assemble_workspace_context_in_conn(&conn, workspace_id)
    }
}
