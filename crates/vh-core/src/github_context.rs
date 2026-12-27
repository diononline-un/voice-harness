//! GitHub Repo Connector & Local Live Context Matching Engine (0ms LLM latency).
//!
//! Connects workspace-scoped GitHub repositories (`linked_github_repos`), caches open
//! issues and pull requests with requested reviewers (`github_items_cache`), and performs
//! sub-5ms deterministic local matching across cached GitHub items, open commitments,
//! and past captures while recording or reviewing calls. Also stores Voicey desktop
//! companion preferences in `app_settings.extra_json["voicey_companion_v1"]`.

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::service::VhService;
use crate::transcription::catalog::build_loopback_aware_http_client;

pub const GITHUB_TOKEN_SECRET: &str = "GITHUB_CONTEXT_TOKEN";
pub const EXTRA_JSON_VOICEY_KEY: &str = "voicey_companion_v1";
pub const DEFAULT_GITHUB_API_BASE: &str = "https://api.github.com";

// ============================================================================
// Domain Models
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedGitHubRepo {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub owner_repo: String,
    pub default_branch: String,
    pub enabled: bool,
    pub last_synced_at: Option<String>,
    pub cached_item_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubCachedItem {
    pub id: String,
    pub workspace_id: String,
    pub repo_id: String,
    pub owner_repo: String,
    pub item_kind: String, // "issue" | "pr"
    pub number: i64,
    pub title: String,
    pub state: String,
    pub author_login: String,
    pub assignees: Vec<String>,
    pub reviewers: Vec<String>,
    pub labels: Vec<String>,
    pub html_url: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubContextSnapshot {
    pub workspace_id: String,
    pub has_token: bool,
    pub gh_cli_available: bool,
    pub repos: Vec<LinkedGitHubRepo>,
    pub items: Vec<GitHubCachedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveContextCard {
    pub card_key: String,
    pub kind: String, // "github_pr" | "github_issue" | "commitment" | "past_note"
    pub title: String,
    pub subtitle: String,
    pub reason: String,
    pub url: Option<String>,
    pub capture_id: Option<String>,
    pub confidence: u8,
}

fn default_true() -> bool {
    true
}

fn default_companion_name() -> String {
    "Voicey".to_string()
}

fn default_niri_window_rule_snippet() -> String {
    "window-rule {\n    match app-id=r#\"voice-harness\"# title=r#\"Voicey\"#\n    open-floating true\n}".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceyCompanionPrefs {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub live_context_popups: bool,
    #[serde(default = "default_true")]
    pub react_to_cursor: bool,
    #[serde(default = "default_companion_name")]
    pub companion_name: String,
    #[serde(default = "default_niri_window_rule_snippet")]
    pub niri_window_rule_snippet: String,
}

impl Default for VoiceyCompanionPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            live_context_popups: true,
            react_to_cursor: true,
            companion_name: default_companion_name(),
            niri_window_rule_snippet: default_niri_window_rule_snippet(),
        }
    }
}

// ============================================================================
// Pure Helpers
// ============================================================================

/// Normalizes `"owner/repo"`, `"https://github.com/owner/repo"`,
/// `"https://github.com/owner/repo.git"`, or `"git@github.com:owner/repo.git"`
/// into a validated `"owner/repo"` slug.
pub fn normalize_owner_repo(raw: &str) -> VhResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(VhError::Validation(
            "GitHub repository cannot be empty".into(),
        ));
    }

    let lower = trimmed.to_ascii_lowercase();
    let stripped = if lower.starts_with("https://github.com/") {
        &trimmed["https://github.com/".len()..]
    } else if lower.starts_with("http://github.com/") {
        &trimmed["http://github.com/".len()..]
    } else if lower.starts_with("https://www.github.com/") {
        &trimmed["https://www.github.com/".len()..]
    } else if lower.starts_with("http://www.github.com/") {
        &trimmed["http://www.github.com/".len()..]
    } else if lower.starts_with("github.com/") {
        &trimmed["github.com/".len()..]
    } else if lower.starts_with("www.github.com/") {
        &trimmed["www.github.com/".len()..]
    } else if lower.starts_with("git@github.com:") {
        &trimmed["git@github.com:".len()..]
    } else {
        trimmed
    };

    let without_trailing_slash = stripped.trim_end_matches('/');
    let without_git = if without_trailing_slash
        .to_ascii_lowercase()
        .ends_with(".git")
    {
        &without_trailing_slash[..without_trailing_slash.len() - 4]
    } else {
        without_trailing_slash
    };
    let clean = without_git.trim_end_matches('/');

    let mut parts = clean.split('/');
    let owner = parts.next().unwrap_or("").trim();
    let repo = parts.next().unwrap_or("").trim();
    if parts.next().is_some() {
        return Err(VhError::Validation(format!(
            "Invalid GitHub repository '{raw}'; expected 'owner/repo' or a github.com repo URL"
        )));
    }

    let valid_owner = !owner.is_empty()
        && owner.len() <= 64
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let valid_repo = !repo.is_empty()
        && repo.len() <= 100
        && repo != "."
        && repo != ".."
        && repo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));

    if !valid_owner || !valid_repo {
        return Err(VhError::Validation(format!(
            "Invalid GitHub repository '{raw}'; owner and repo must be non-empty valid slugs"
        )));
    }

    Ok(format!("{owner}/{repo}"))
}

fn push_unique_i64(out: &mut Vec<i64>, num: i64) {
    if num > 0 && !out.contains(&num) {
        out.push(num);
    }
}

fn parse_bounded_positive_number(s: &str, start: usize) -> Option<(i64, usize)> {
    let bytes = s.as_bytes();
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == start || end - start > 9 {
        return None;
    }
    // Reject tokens like `#123abc` where digits are immediately glued to letters.
    if let Some(next_ch) = s[end..].chars().next() {
        if next_ch.is_alphanumeric() {
            return None;
        }
    }
    let val = s[start..end].parse::<i64>().ok()?;
    if val > 0 {
        Some((val, end))
    } else {
        None
    }
}

/// Pure-Rust scanner that extracts issue, PR, and ticket numbers from free-form text:
/// `#555`, `issue 555`, `issue #555`, `pr 42`, `pr #42`, `pull request #42`, `ticket 108`.
pub fn extract_issue_numbers(text: &str) -> Vec<i64> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    const KEYWORDS: &[&str] = &[
        "pull request",
        "tickets",
        "ticket",
        "issues",
        "issue",
        "pull",
        "pr",
    ];

    while i < len {
        if bytes[i] == b'#' {
            if let Some((num, end)) = parse_bounded_positive_number(&lower, i + 1) {
                push_unique_i64(&mut out, num);
                i = end;
                continue;
            }
            i += 1;
            continue;
        }

        // Only attempt keyword match at a UTF-8 char boundary preceded by a non-alphanumeric char.
        if bytes[i].is_ascii_alphabetic() {
            let prev_is_boundary = lower[..i]
                .chars()
                .next_back()
                .map_or(true, |c| !c.is_alphanumeric());
            if prev_is_boundary {
                let rest = &lower[i..];
                let mut matched_kw: Option<usize> = None;
                for kw in KEYWORDS {
                    if let Some(after_kw) = rest.strip_prefix(kw) {
                        let next_ok = after_kw
                            .chars()
                            .next()
                            .map_or(true, |c| !c.is_alphanumeric());
                        if next_ok {
                            matched_kw = Some(kw.len());
                            break;
                        }
                    }
                }
                if let Some(kw_len) = matched_kw {
                    let mut j = i + kw_len;
                    // Allow separators such as spaces, `:`, `-`, or `#` between keyword and digits.
                    let mut saw_sep = false;
                    while j < len
                        && matches!(bytes[j], b' ' | b'\t' | b'\n' | b'\r' | b':' | b'-' | b'#')
                    {
                        saw_sep = true;
                        j += 1;
                    }
                    if saw_sep {
                        if let Some((num, end)) = parse_bounded_positive_number(&lower, j) {
                            push_unique_i64(&mut out, num);
                            i = end;
                            continue;
                        }
                    }
                    i += kw_len;
                    continue;
                }
            }
        }

        i += 1;
    }

    out
}

fn is_live_context_stopword(tok: &str) -> bool {
    const STOPWORDS: &[&str] = &[
        // English common prose & generic workflow words
        "about",
        "after",
        "again",
        "also",
        "another",
        "around",
        "back",
        "because",
        "been",
        "before",
        "being",
        "between",
        "both",
        "call",
        "cant",
        "check",
        "come",
        "could",
        "does",
        "doing",
        "done",
        "dont",
        "down",
        "each",
        "even",
        "every",
        "from",
        "good",
        "going",
        "have",
        "here",
        "into",
        "issue",
        "issues",
        "just",
        "keep",
        "know",
        "last",
        "like",
        "look",
        "make",
        "many",
        "maybe",
        "meeting",
        "more",
        "most",
        "much",
        "need",
        "next",
        "note",
        "notes",
        "okay",
        "only",
        "open",
        "other",
        "over",
        "pull",
        "really",
        "request",
        "right",
        "said",
        "same",
        "should",
        "some",
        "still",
        "such",
        "sure",
        "take",
        "talk",
        "tell",
        "than",
        "that",
        "their",
        "them",
        "then",
        "there",
        "these",
        "they",
        "thing",
        "things",
        "think",
        "this",
        "those",
        "through",
        "ticket",
        "tickets",
        "time",
        "today",
        "tomorrow",
        "under",
        "update",
        "very",
        "want",
        "week",
        "well",
        "were",
        "what",
        "when",
        "where",
        "which",
        "while",
        "will",
        "with",
        "wont",
        "work",
        "would",
        "yeah",
        "yesterday",
        "your",
        // German common prose words
        "aber",
        "alle",
        "alles",
        "also",
        "auch",
        "beim",
        "dann",
        "dass",
        "dein",
        "deine",
        "denn",
        "diese",
        "dieser",
        "dieses",
        "doch",
        "dort",
        "durch",
        "eine",
        "einem",
        "einen",
        "einer",
        "eines",
        "etwas",
        "euch",
        "euer",
        "ganz",
        "gibt",
        "haben",
        "hatte",
        "heute",
        "hier",
        "ihre",
        "ihren",
        "immer",
        "jetzt",
        "kann",
        "kein",
        "keine",
        "kommen",
        "machen",
        "mehr",
        "mein",
        "meine",
        "mich",
        "morgen",
        "muss",
        "nach",
        "nicht",
        "noch",
        "oder",
        "ohne",
        "schon",
        "sehr",
        "sein",
        "seine",
        "sich",
        "sind",
        "soll",
        "sowie",
        "ueber",
        "über",
        "unter",
        "viel",
        "viele",
        "waren",
        "wäre",
        "weil",
        "wenn",
        "werden",
        "wird",
        "wirklich",
        "wollen",
        "wurde",
        "würde",
    ];
    STOPWORDS.contains(&tok)
}

pub(crate) fn extract_distinctive_tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(|tok| tok.to_lowercase())
        .filter(|tok| {
            tok.chars().count() >= 4
                && !tok.chars().all(|c| c.is_ascii_digit())
                && !is_live_context_stopword(tok)
        })
        .collect()
}

pub(crate) fn person_matches_identifier(person: &str, candidate: &str) -> bool {
    let a = person.trim().trim_start_matches('@').to_lowercase();
    let b = candidate.trim().trim_start_matches('@').to_lowercase();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let a_first = a.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
    let b_first = b.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
    if a_first.chars().count() >= 3 && (a_first == b || b_first == a || a_first == b_first) {
        return true;
    }
    false
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Scores a single cached GitHub issue/PR against live transcript text, extracted
/// issue/PR numbers, active call attendees, and the current user's GitHub login.
pub fn score_github_item_match(
    item: &GitHubCachedItem,
    text: &str,
    mentioned_numbers: &[i64],
    active_attendees: &[String],
    current_user_login: Option<&str>,
) -> Option<LiveContextCard> {
    let text_lower = text.to_lowercase();
    let text_tokens = extract_distinctive_tokens(&text_lower);

    let number_matched = mentioned_numbers.contains(&item.number);

    let repo_short = item
        .owner_repo
        .split('/')
        .nth(1)
        .unwrap_or(&item.owner_repo);
    let repo_short_lower = repo_short.to_lowercase();
    let repo_spaced = repo_short_lower.replace(['-', '_', '.'], " ");
    let repo_tokens = extract_distinctive_tokens(&item.owner_repo);

    let repo_matched = (!item.owner_repo.is_empty()
        && text_lower.contains(&item.owner_repo.to_lowercase()))
        || (repo_short_lower.chars().count() >= 4 && text_lower.contains(&repo_short_lower))
        || (repo_spaced.chars().count() >= 4 && text_lower.contains(&repo_spaced))
        || (repo_tokens.len() >= 2 && repo_tokens.iter().all(|t| text_tokens.contains(t)));

    let mut title_and_label_tokens = extract_distinctive_tokens(&item.title);
    for lbl in &item.labels {
        title_and_label_tokens.extend(extract_distinctive_tokens(lbl));
    }
    let title_overlap = title_and_label_tokens
        .iter()
        .filter(|t| text_tokens.contains(*t))
        .count();

    if !number_matched && !repo_matched && title_overlap < 2 {
        return None;
    }

    let user_is_reviewer = current_user_login
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|login| {
            item.reviewers
                .iter()
                .any(|r| person_matches_identifier(login, r))
        })
        .unwrap_or(false);

    let user_is_assignee = current_user_login
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|login| {
            item.assignees
                .iter()
                .any(|a| person_matches_identifier(login, a))
        })
        .unwrap_or(false);

    let mut matched_attendee: Option<(&str, &'static str)> = None;
    for attendee in active_attendees {
        let att_trimmed = attendee.trim();
        if att_trimmed.is_empty() {
            continue;
        }
        if person_matches_identifier(att_trimmed, &item.author_login) {
            matched_attendee = Some((att_trimmed, "author"));
            break;
        }
        if item
            .assignees
            .iter()
            .any(|a| person_matches_identifier(att_trimmed, a))
        {
            matched_attendee = Some((att_trimmed, "assignee"));
            break;
        }
        if item
            .reviewers
            .iter()
            .any(|r| person_matches_identifier(att_trimmed, r))
        {
            matched_attendee = Some((att_trimmed, "reviewer"));
            break;
        }
    }

    let confidence: u8 = if number_matched {
        let mut score: u8 = 95;
        if repo_matched || title_overlap >= 1 {
            score = score.saturating_add(2);
        }
        if user_is_reviewer {
            score = score.saturating_add(2);
        }
        if matched_attendee.is_some() {
            score = score.saturating_add(1);
        }
        score.min(100)
    } else {
        let mut score: u8 = if repo_matched && title_overlap >= 2 {
            84
        } else if repo_matched && title_overlap == 1 {
            82
        } else if title_overlap >= 3 {
            84
        } else if title_overlap >= 2 {
            80
        } else {
            78
        };
        if user_is_reviewer {
            score = score.saturating_add(4);
        }
        if matched_attendee.is_some() {
            score = score.saturating_add(4);
        }
        score.min(90)
    };

    let mut reasons = Vec::new();
    if number_matched {
        reasons.push(format!("Mentioned #{}", item.number));
    } else if repo_matched && title_overlap > 0 {
        reasons.push(format!("Matched {} & topic", repo_short));
    } else if repo_matched {
        reasons.push(format!("Mentioned repo {}", repo_short));
    } else {
        reasons.push(format!("Matched {} topic terms", title_overlap));
    }

    if user_is_reviewer {
        reasons.push("You are requested reviewer".to_string());
    } else if user_is_assignee {
        reasons.push("Assigned to you".to_string());
    }

    if let Some((att, role)) = matched_attendee {
        reasons.push(format!("{att} is {role}"));
    }

    let kind = if item.item_kind.eq_ignore_ascii_case("pr") {
        "github_pr".to_string()
    } else {
        "github_issue".to_string()
    };

    let subtitle = if item.author_login.trim().is_empty() {
        format!("{} · {}", item.owner_repo, item.state)
    } else {
        format!(
            "{} · {} · by @{}",
            item.owner_repo,
            item.state,
            item.author_login.trim()
        )
    };

    Some(LiveContextCard {
        card_key: format!("gh:{}#{}", item.owner_repo, item.number),
        kind,
        title: format!("#{} · {}", item.number, truncate_chars(&item.title, 96)),
        subtitle,
        reason: reasons.join(" · "),
        url: if item.html_url.trim().is_empty() {
            None
        } else {
            Some(item.html_url.clone())
        },
        capture_id: None,
        confidence,
    })
}

fn is_gh_cli_on_path() -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        if dir.join("gh").is_file() {
            return true;
        }
    }
    false
}

fn parse_string_vec_json(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn extract_login_list(arr: Option<&Vec<Value>>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(entries) = arr else {
        return out;
    };
    for entry in entries {
        if let Some(login) = entry.get("login").and_then(Value::as_str) {
            let trimmed = login.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

fn extract_label_list(arr: Option<&Vec<Value>>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(entries) = arr else {
        return out;
    };
    for entry in entries {
        if let Some(name) = entry.get("name").and_then(Value::as_str) {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

fn map_github_http_error(
    status: reqwest::StatusCode,
    owner_repo: &str,
    has_token: bool,
    body: &str,
) -> VhError {
    match status.as_u16() {
        401 => VhError::Provider(
            "GitHub authentication failed (HTTP 401). Check or refresh your GitHub token.".into(),
        ),
        403 => {
            if has_token {
                VhError::Provider(format!(
                    "GitHub API access denied or rate limited (HTTP 403) for '{owner_repo}'. Verify token scopes."
                ))
            } else {
                VhError::Provider(format!(
                    "GitHub API rate limit or private repo access denied (HTTP 403) for '{owner_repo}'. Add a GitHub token first."
                ))
            }
        }
        404 => {
            if has_token {
                VhError::Provider(format!(
                    "GitHub repository '{owner_repo}' not found (HTTP 404). Verify the owner/repo slug and token access."
                ))
            } else {
                VhError::Provider(format!(
                    "GitHub repository '{owner_repo}' not found (HTTP 404). If it is private, add a GitHub token first."
                ))
            }
        }
        _ => VhError::Provider(format!(
            "GitHub API returned HTTP {status} for '{owner_repo}': {}",
            truncate_chars(body, 240)
        )),
    }
}

fn kind_priority(kind: &str) -> u8 {
    match kind {
        "github_pr" => 0,
        "github_issue" => 1,
        "commitment" => 2,
        "skill_match" => 3,
        "past_note" => 4,
        _ => 5,
    }
}

// ============================================================================
// VhService Implementation
// ============================================================================

impl VhService {
    pub fn set_github_context_token(&self, token: &str) -> VhResult<()> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation("GitHub token cannot be empty".into()));
        }
        self.secret_store().set_secret(GITHUB_TOKEN_SECRET, trimmed)
    }

    pub fn clear_github_context_token(&self) -> VhResult<()> {
        self.secret_store().delete_secret(GITHUB_TOKEN_SECRET)
    }

    pub fn get_github_context_snapshot(
        &self,
        workspace_id: &str,
    ) -> VhResult<GitHubContextSnapshot> {
        let has_token = self
            .secret_store()
            .get_secret(GITHUB_TOKEN_SECRET)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let gh_cli_available = is_gh_cli_on_path();

        let conn = self.lock_conn()?;
        let mut repo_stmt = conn.prepare(
            "SELECT r.id,
                    r.workspace_id,
                    r.project_id,
                    r.owner_repo,
                    r.default_branch,
                    r.enabled,
                    r.last_synced_at,
                    (SELECT COUNT(*) FROM github_items_cache i WHERE i.repo_id = r.id) AS item_cnt
             FROM linked_github_repos r
             WHERE r.workspace_id = ?1
             ORDER BY r.created_at ASC, r.owner_repo ASC",
        )?;
        let repo_rows = repo_stmt.query_map(params![workspace_id], |row| {
            Ok(LinkedGitHubRepo {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                owner_repo: row.get(3)?,
                default_branch: row.get(4)?,
                enabled: row.get::<_, i64>(5)? != 0,
                last_synced_at: row.get(6)?,
                cached_item_count: row.get::<_, i64>(7)?.max(0) as usize,
            })
        })?;
        let mut repos = Vec::new();
        for r in repo_rows {
            repos.push(r?);
        }

        let mut item_stmt = conn.prepare(
            "SELECT id,
                    workspace_id,
                    repo_id,
                    owner_repo,
                    item_kind,
                    number,
                    title,
                    state,
                    author_login,
                    assignees_json,
                    reviewers_json,
                    labels_json,
                    html_url,
                    updated_at
             FROM github_items_cache
             WHERE workspace_id = ?1
             ORDER BY updated_at DESC, number DESC",
        )?;
        let item_rows = item_stmt.query_map(params![workspace_id], |row| {
            let assignees_raw: String = row.get(9)?;
            let reviewers_raw: String = row.get(10)?;
            let labels_raw: String = row.get(11)?;
            Ok(GitHubCachedItem {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                repo_id: row.get(2)?,
                owner_repo: row.get(3)?,
                item_kind: row.get(4)?,
                number: row.get(5)?,
                title: row.get(6)?,
                state: row.get(7)?,
                author_login: row.get(8)?,
                assignees: parse_string_vec_json(&assignees_raw),
                reviewers: parse_string_vec_json(&reviewers_raw),
                labels: parse_string_vec_json(&labels_raw),
                html_url: row.get(12)?,
                updated_at: row.get(13)?,
            })
        })?;
        let mut items = Vec::new();
        for item in item_rows {
            items.push(item?);
        }

        Ok(GitHubContextSnapshot {
            workspace_id: workspace_id.to_string(),
            has_token,
            gh_cli_available,
            repos,
            items,
        })
    }

    pub fn link_github_repo(
        &self,
        workspace_id: &str,
        owner_repo: &str,
        project_id: Option<String>,
        now: DateTime<Utc>,
    ) -> VhResult<LinkedGitHubRepo> {
        let canonical = normalize_owner_repo(owner_repo)?;
        let clean_project_id = project_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);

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

        let existing: Option<(String, Option<String>, String, Option<String>)> = conn
            .query_row(
                "SELECT id, project_id, default_branch, last_synced_at
                 FROM linked_github_repos
                 WHERE workspace_id = ?1 AND LOWER(owner_repo) = LOWER(?2)",
                params![workspace_id, canonical],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;

        if let Some((id, existing_project_id, default_branch, last_synced_at)) = existing {
            let final_project_id = clean_project_id.or(existing_project_id);
            conn.execute(
                "UPDATE linked_github_repos
                 SET project_id = ?1, enabled = 1, owner_repo = ?2
                 WHERE id = ?3",
                params![final_project_id, canonical, id],
            )?;
            let cached_item_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM github_items_cache WHERE repo_id = ?1",
                params![id],
                |r| r.get(0),
            )?;
            return Ok(LinkedGitHubRepo {
                id,
                workspace_id: workspace_id.to_string(),
                project_id: final_project_id,
                owner_repo: canonical,
                default_branch,
                enabled: true,
                last_synced_at,
                cached_item_count: cached_item_count.max(0) as usize,
            });
        }

        let id = format!("ghrepo-{}", Uuid::new_v4());
        conn.execute(
            "INSERT INTO linked_github_repos
             (id, workspace_id, project_id, owner_repo, default_branch, enabled, last_synced_at, created_at)
             VALUES (?1, ?2, ?3, ?4, 'main', 1, NULL, ?5)",
            params![id, workspace_id, clean_project_id, canonical, now_iso],
        )?;

        Ok(LinkedGitHubRepo {
            id,
            workspace_id: workspace_id.to_string(),
            project_id: clean_project_id,
            owner_repo: canonical,
            default_branch: "main".to_string(),
            enabled: true,
            last_synced_at: None,
            cached_item_count: 0,
        })
    }

    pub fn unlink_github_repo(&self, repo_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let affected = conn.execute(
            "DELETE FROM linked_github_repos WHERE id = ?1",
            params![repo_id],
        )?;
        if affected == 0 {
            return Err(VhError::NotFound(format!(
                "Linked GitHub repository '{repo_id}' not found"
            )));
        }
        Ok(())
    }

    pub fn upsert_github_cached_items(
        &self,
        workspace_id: &str,
        repo_id: &str,
        items: &[GitHubCachedItem],
        now: DateTime<Utc>,
    ) -> VhResult<usize> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let conn = self.lock_conn()?;
        let repo_owner_repo: String = conn
            .query_row(
                "SELECT owner_repo FROM linked_github_repos WHERE id = ?1 AND workspace_id = ?2",
                params![repo_id, workspace_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                VhError::NotFound(format!(
                    "Linked GitHub repository '{repo_id}' not found in workspace '{workspace_id}'"
                ))
            })?;

        let mut upserted = 0usize;
        for item in items {
            let item_kind = if item.item_kind.eq_ignore_ascii_case("pr") {
                "pr"
            } else {
                "issue"
            };
            let owner_repo = if item.owner_repo.trim().is_empty() {
                repo_owner_repo.as_str()
            } else {
                item.owner_repo.trim()
            };
            let id = if item.id.trim().is_empty() {
                format!("gh:{owner_repo}:{item_kind}:{}", item.number)
            } else {
                item.id.trim().to_string()
            };
            let state = if item.state.trim().is_empty() {
                "open"
            } else {
                item.state.trim()
            };
            let updated_at = if item.updated_at.trim().is_empty() {
                now_iso.as_str()
            } else {
                item.updated_at.trim()
            };
            let assignees_json = serde_json::to_string(&item.assignees)?;
            let reviewers_json = serde_json::to_string(&item.reviewers)?;
            let labels_json = serde_json::to_string(&item.labels)?;

            conn.execute(
                "INSERT INTO github_items_cache
                 (id, workspace_id, repo_id, owner_repo, item_kind, number, title, state,
                  author_login, assignees_json, reviewers_json, labels_json, html_url, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(workspace_id, owner_repo, item_kind, number) DO UPDATE SET
                    repo_id = excluded.repo_id,
                    title = excluded.title,
                    state = excluded.state,
                    author_login = excluded.author_login,
                    assignees_json = excluded.assignees_json,
                    reviewers_json = excluded.reviewers_json,
                    labels_json = excluded.labels_json,
                    html_url = excluded.html_url,
                    updated_at = excluded.updated_at",
                params![
                    id,
                    workspace_id,
                    repo_id,
                    owner_repo,
                    item_kind,
                    item.number,
                    item.title.trim(),
                    state,
                    item.author_login.trim(),
                    assignees_json,
                    reviewers_json,
                    labels_json,
                    item.html_url.trim(),
                    updated_at,
                ],
            )?;
            upserted += 1;
        }

        conn.execute(
            "UPDATE linked_github_repos SET last_synced_at = ?1 WHERE id = ?2",
            params![now_iso, repo_id],
        )?;

        Ok(upserted)
    }

    pub async fn sync_github_repo(
        &self,
        workspace_id: &str,
        repo_id: &str,
        api_base_override: Option<&str>,
        now: DateTime<Utc>,
    ) -> VhResult<Vec<GitHubCachedItem>> {
        let owner_repo: String = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT owner_repo FROM linked_github_repos WHERE id = ?1 AND workspace_id = ?2",
                params![repo_id, workspace_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                VhError::NotFound(format!(
                    "Linked GitHub repository '{repo_id}' not found in workspace '{workspace_id}'"
                ))
            })?
        };

        let token = self
            .secret_store()
            .get_secret(GITHUB_TOKEN_SECRET)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let base = api_base_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_GITHUB_API_BASE)
            .trim_end_matches('/');

        let issues_url = format!("{base}/repos/{owner_repo}/issues?state=open&per_page=50");
        let pulls_url = format!("{base}/repos/{owner_repo}/pulls?state=open&per_page=30");
        let client = build_loopback_aware_http_client(&issues_url)?;
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);

        let mut issues_req = client
            .get(&issues_url)
            .header("User-Agent", "voice-harness-desktop")
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(ref tok) = token {
            issues_req = issues_req.header("Authorization", format!("Bearer {tok}"));
        }
        let issues_resp = issues_req
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("GitHub issues sync failed: {e}")))?;
        let issues_status = issues_resp.status();
        let issues_body = issues_resp.text().await.map_err(|e| {
            VhError::Provider(format!("Failed reading GitHub issues response: {e}"))
        })?;
        if !issues_status.is_success() {
            return Err(map_github_http_error(
                issues_status,
                &owner_repo,
                token.is_some(),
                &issues_body,
            ));
        }
        let issues_json: Value = serde_json::from_str(&issues_body).map_err(|e| {
            VhError::Provider(format!("Invalid JSON returned by GitHub issues API: {e}"))
        })?;

        let mut pulls_req = client
            .get(&pulls_url)
            .header("User-Agent", "voice-harness-desktop")
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(ref tok) = token {
            pulls_req = pulls_req.header("Authorization", format!("Bearer {tok}"));
        }
        let pulls_resp = pulls_req
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("GitHub pulls sync failed: {e}")))?;
        let pulls_status = pulls_resp.status();
        let pulls_body = pulls_resp
            .text()
            .await
            .map_err(|e| VhError::Provider(format!("Failed reading GitHub pulls response: {e}")))?;
        if !pulls_status.is_success() {
            return Err(map_github_http_error(
                pulls_status,
                &owner_repo,
                token.is_some(),
                &pulls_body,
            ));
        }
        let pulls_json: Value = serde_json::from_str(&pulls_body).map_err(|e| {
            VhError::Provider(format!("Invalid JSON returned by GitHub pulls API: {e}"))
        })?;

        // Merge issues and pulls keyed by GitHub number (PRs enrich reviewer data).
        let mut by_number: BTreeMap<i64, GitHubCachedItem> = BTreeMap::new();

        if let Some(arr) = issues_json.as_array() {
            for entry in arr {
                let Some(number) = entry.get("number").and_then(Value::as_i64) else {
                    continue;
                };
                let is_pr = entry.get("pull_request").is_some();
                let item_kind = if is_pr { "pr" } else { "issue" }.to_string();
                let mut assignees =
                    extract_login_list(entry.get("assignees").and_then(Value::as_array));
                if assignees.is_empty() {
                    if let Some(single) = entry.pointer("/assignee/login").and_then(Value::as_str) {
                        if !single.trim().is_empty() {
                            assignees.push(single.trim().to_string());
                        }
                    }
                }
                let item = GitHubCachedItem {
                    id: format!("gh:{owner_repo}:{item_kind}:{number}"),
                    workspace_id: workspace_id.to_string(),
                    repo_id: repo_id.to_string(),
                    owner_repo: owner_repo.clone(),
                    item_kind,
                    number,
                    title: entry
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    state: entry
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("open")
                        .to_string(),
                    author_login: entry
                        .pointer("/user/login")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    assignees,
                    reviewers: Vec::new(),
                    labels: extract_label_list(entry.get("labels").and_then(Value::as_array)),
                    html_url: entry
                        .get("html_url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    updated_at: entry
                        .get("updated_at")
                        .and_then(Value::as_str)
                        .unwrap_or(&now_iso)
                        .to_string(),
                };
                by_number.insert(number, item);
            }
        }

        if let Some(arr) = pulls_json.as_array() {
            for entry in arr {
                let Some(number) = entry.get("number").and_then(Value::as_i64) else {
                    continue;
                };
                let mut reviewers =
                    extract_login_list(entry.get("requested_reviewers").and_then(Value::as_array));
                if let Some(teams) = entry.get("requested_teams").and_then(Value::as_array) {
                    for team in teams {
                        if let Some(slug) = team
                            .get("slug")
                            .or_else(|| team.get("name"))
                            .and_then(Value::as_str)
                        {
                            let trimmed = slug.trim();
                            if !trimmed.is_empty() && !reviewers.iter().any(|r| r == trimmed) {
                                reviewers.push(trimmed.to_string());
                            }
                        }
                    }
                }
                let mut assignees =
                    extract_login_list(entry.get("assignees").and_then(Value::as_array));
                if assignees.is_empty() {
                    if let Some(single) = entry.pointer("/assignee/login").and_then(Value::as_str) {
                        if !single.trim().is_empty() {
                            assignees.push(single.trim().to_string());
                        }
                    }
                }
                let labels = extract_label_list(entry.get("labels").and_then(Value::as_array));

                if let Some(existing) = by_number.get_mut(&number) {
                    existing.item_kind = "pr".to_string();
                    existing.id = format!("gh:{owner_repo}:pr:{number}");
                    existing.reviewers = reviewers;
                    if existing.assignees.is_empty() {
                        existing.assignees = assignees;
                    }
                    if existing.labels.is_empty() {
                        existing.labels = labels;
                    }
                    if let Some(url) = entry.get("html_url").and_then(Value::as_str) {
                        if !url.trim().is_empty() {
                            existing.html_url = url.to_string();
                        }
                    }
                    if let Some(updated) = entry.get("updated_at").and_then(Value::as_str) {
                        if !updated.trim().is_empty() {
                            existing.updated_at = updated.to_string();
                        }
                    }
                } else {
                    by_number.insert(
                        number,
                        GitHubCachedItem {
                            id: format!("gh:{owner_repo}:pr:{number}"),
                            workspace_id: workspace_id.to_string(),
                            repo_id: repo_id.to_string(),
                            owner_repo: owner_repo.clone(),
                            item_kind: "pr".to_string(),
                            number,
                            title: entry
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            state: entry
                                .get("state")
                                .and_then(Value::as_str)
                                .unwrap_or("open")
                                .to_string(),
                            author_login: entry
                                .pointer("/user/login")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            assignees,
                            reviewers,
                            labels,
                            html_url: entry
                                .get("html_url")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            updated_at: entry
                                .get("updated_at")
                                .and_then(Value::as_str)
                                .unwrap_or(&now_iso)
                                .to_string(),
                        },
                    );
                }
            }
        }

        let mut synced_items: Vec<GitHubCachedItem> = by_number.into_values().collect();
        synced_items.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.number.cmp(&a.number))
        });

        // Clear stale cached entries for this repo before writing the fresh open snapshot.
        {
            let conn = self.lock_conn()?;
            conn.execute(
                "DELETE FROM github_items_cache WHERE repo_id = ?1 AND workspace_id = ?2",
                params![repo_id, workspace_id],
            )?;
        }
        self.upsert_github_cached_items(workspace_id, repo_id, &synced_items, now)?;

        Ok(synced_items)
    }

    /// Sub-5ms purely local scan across cached GitHub issues/PRs, open commitments,
    /// and past captures. Returns up to 6 highest-signal deduplicated `LiveContextCard`s.
    pub fn match_live_context_for_text(
        &self,
        workspace_id: &str,
        text: &str,
        active_attendees: &[String],
        current_user_login: Option<&str>,
        exclude_capture_id: Option<&str>,
    ) -> VhResult<Vec<LiveContextCard>> {
        let trimmed_text = text.trim();
        let has_attendees = active_attendees.iter().any(|a| !a.trim().is_empty());
        if trimmed_text.is_empty() && !has_attendees {
            return Ok(Vec::new());
        }

        let mentioned_numbers = extract_issue_numbers(trimmed_text);
        let text_tokens = extract_distinctive_tokens(trimmed_text);

        let mut candidates: Vec<LiveContextCard> = Vec::new();
        let conn = self.lock_conn()?;

        // 1. Scan cached GitHub issues & PRs for enabled repos in this workspace
        {
            let mut stmt = conn.prepare(
                "SELECT i.id,
                        i.workspace_id,
                        i.repo_id,
                        i.owner_repo,
                        i.item_kind,
                        i.number,
                        i.title,
                        i.state,
                        i.author_login,
                        i.assignees_json,
                        i.reviewers_json,
                        i.labels_json,
                        i.html_url,
                        i.updated_at
                 FROM github_items_cache i
                 INNER JOIN linked_github_repos r ON r.id = i.repo_id
                 WHERE i.workspace_id = ?1 AND r.enabled = 1
                 ORDER BY i.updated_at DESC, i.number DESC",
            )?;
            let rows = stmt.query_map(params![workspace_id], |row| {
                let assignees_raw: String = row.get(9)?;
                let reviewers_raw: String = row.get(10)?;
                let labels_raw: String = row.get(11)?;
                Ok(GitHubCachedItem {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    repo_id: row.get(2)?,
                    owner_repo: row.get(3)?,
                    item_kind: row.get(4)?,
                    number: row.get(5)?,
                    title: row.get(6)?,
                    state: row.get(7)?,
                    author_login: row.get(8)?,
                    assignees: parse_string_vec_json(&assignees_raw),
                    reviewers: parse_string_vec_json(&reviewers_raw),
                    labels: parse_string_vec_json(&labels_raw),
                    html_url: row.get(12)?,
                    updated_at: row.get(13)?,
                })
            })?;
            for row in rows {
                let item = row?;
                if let Some(card) = score_github_item_match(
                    &item,
                    trimmed_text,
                    &mentioned_numbers,
                    active_attendees,
                    current_user_login,
                ) {
                    candidates.push(card);
                }
            }
        }

        // 2. Scan open commitments matching attendee names or >= 2 topic tokens
        {
            let mut stmt = conn.prepare(
                "SELECT c.id,
                        c.capture_id,
                        c.direction,
                        c.text,
                        c.owner_name,
                        c.evidence_quote,
                        c.deadline_at,
                        p.name AS person_name
                 FROM commitments c
                 LEFT JOIN persons p ON p.id = c.person_id
                 WHERE c.workspace_id = ?1
                   AND c.status IN ('open', 'deferred')
                 ORDER BY c.deadline_at ASC, c.updated_at DESC
                 LIMIT 100",
            )?;
            let rows = stmt.query_map(params![workspace_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                ))
            })?;

            for row in rows {
                let (
                    cmt_id,
                    capture_id,
                    direction,
                    cmt_text,
                    owner_name,
                    evidence_quote,
                    deadline_at,
                    person_name,
                ) = row?;

                let matched_attendee = active_attendees.iter().find(|att| {
                    let att_clean = att.trim();
                    if att_clean.is_empty() {
                        return false;
                    }
                    person_matches_identifier(att_clean, &owner_name)
                        || person_name
                            .as_deref()
                            .map(|pn| person_matches_identifier(att_clean, pn))
                            .unwrap_or(false)
                });

                let mut cmt_tokens = extract_distinctive_tokens(&cmt_text);
                cmt_tokens.extend(extract_distinctive_tokens(&evidence_quote));
                let topic_overlap = cmt_tokens
                    .iter()
                    .filter(|t| text_tokens.contains(*t))
                    .count();

                if matched_attendee.is_none() && topic_overlap < 2 {
                    continue;
                }

                let confidence: u8 = match (matched_attendee.is_some(), topic_overlap) {
                    (true, 2..) => 92,
                    (true, 1) => 89,
                    (true, 0) => 86,
                    (false, 3..) => 82,
                    (false, _) => 76,
                };

                let dir_label = match direction.as_str() {
                    "they_owe" => "They owe",
                    "mutual" => "Mutual",
                    _ => "You owe",
                };
                let display_owner = person_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let o = owner_name.trim();
                        if o.is_empty() {
                            None
                        } else {
                            Some(o)
                        }
                    });

                let mut subtitle_parts = vec![dir_label.to_string()];
                if let Some(owner) = display_owner {
                    subtitle_parts.push(owner.to_string());
                }
                if let Some(dl) = deadline_at
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let short_dl: String = dl.chars().take(10).collect();
                    subtitle_parts.push(format!("Due {short_dl}"));
                }

                let reason = match (matched_attendee, topic_overlap) {
                    (Some(att), n) if n >= 1 => {
                        format!("Open commitment with {} · Topic match", att.trim())
                    }
                    (Some(att), _) => {
                        format!("Open commitment with {} ({dir_label})", att.trim())
                    }
                    (None, n) => format!("Open commitment · Matched {n} topic terms"),
                };

                candidates.push(LiveContextCard {
                    card_key: format!("cmt:{cmt_id}"),
                    kind: "commitment".to_string(),
                    title: truncate_chars(&cmt_text, 110),
                    subtitle: subtitle_parts.join(" · "),
                    reason,
                    url: None,
                    capture_id,
                    confidence,
                });
            }
        }

        // 3. Scan past captures (excluding active capture) matching >= 2 distinctive topic tokens (cap at top 2)
        if text_tokens.len() >= 2 {
            let mut stmt = conn.prepare(
                "SELECT c.id,
                        c.title,
                        c.area,
                        c.recorded_at,
                        COALESCE(
                            (SELECT p.summary FROM polish_outputs p
                             WHERE p.capture_id = c.id
                             ORDER BY p.version_num DESC LIMIT 1),
                            ''
                        ) AS summary,
                        COALESCE(
                            (SELECT GROUP_CONCAT(b.text, ' ')
                             FROM transcript_blocks b
                             WHERE b.capture_id = c.id AND b.seq <= 15),
                            ''
                        ) AS transcript_head
                 FROM captures c
                 WHERE c.workspace_id = ?1
                   AND (?2 IS NULL OR c.id != ?2)
                 ORDER BY c.recorded_at DESC
                 LIMIT 80",
            )?;
            let rows = stmt.query_map(params![workspace_id, exclude_capture_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })?;

            let mut note_cards: Vec<(LiveContextCard, String)> = Vec::new();
            for row in rows {
                let (cap_id, title, area, recorded_at, summary, transcript_head) = row?;
                let title_tokens = extract_distinctive_tokens(&title);
                let mut combined_tokens = title_tokens.clone();
                combined_tokens.extend(extract_distinctive_tokens(&summary));
                combined_tokens.extend(extract_distinctive_tokens(&transcript_head));

                let mut matched_terms: Vec<String> = combined_tokens
                    .iter()
                    .filter(|t| text_tokens.contains(*t))
                    .cloned()
                    .collect();
                if matched_terms.len() < 2 {
                    continue;
                }
                matched_terms.sort();

                let title_hit = title_tokens.iter().any(|t| text_tokens.contains(t));
                let overlap = matched_terms.len();
                let mut confidence: u8 = 68 + (overlap.min(4) as u8 * 3);
                if title_hit {
                    confidence = confidence.saturating_add(4);
                }
                confidence = confidence.min(84);

                let short_date: String = recorded_at.chars().take(10).collect();
                let preview_terms = matched_terms
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");

                note_cards.push((
                    LiveContextCard {
                        card_key: format!("note:{cap_id}"),
                        kind: "past_note".to_string(),
                        title: truncate_chars(&title, 100),
                        subtitle: format!("{area} · {short_date}"),
                        reason: format!("Related past note · Matched {preview_terms}"),
                        url: None,
                        capture_id: Some(cap_id),
                        confidence,
                    },
                    recorded_at,
                ));
            }

            note_cards.sort_by(|a, b| {
                b.0.confidence
                    .cmp(&a.0.confidence)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.0.card_key.cmp(&b.0.card_key))
            });
            for (card, _) in note_cards.into_iter().take(2) {
                candidates.push(card);
            }
        }

        // 4. Scan active local skills matching live transcript text / attendees (cap at top 2)
        if let Ok(matched_skills) = crate::skills::match_live_skills_for_text_in_conn(
            &conn,
            workspace_id,
            trimmed_text,
            active_attendees,
        ) {
            for m in matched_skills.into_iter().take(2) {
                let confidence = m.score.clamp(55, 94) as u8;
                let reason = if m.match_reasons.is_empty() {
                    format!("Active {} skill", m.skill.skill_kind.as_str())
                } else {
                    format!("Active skill · {}", m.match_reasons.join(" · "))
                };
                let subtitle = if m.skill.description.trim().is_empty() {
                    format!("Local {} playbook", m.skill.skill_kind.as_str())
                } else {
                    truncate_chars(&m.skill.description, 110)
                };
                candidates.push(LiveContextCard {
                    card_key: format!("skill:{}", m.skill.id),
                    kind: "skill_match".to_string(),
                    title: truncate_chars(&m.skill.name, 96),
                    subtitle,
                    reason,
                    url: None,
                    capture_id: None,
                    confidence,
                });
            }
        }

        // Sort descending by confidence, deduplicate by card_key, cap at 6 highest-signal cards
        candidates.sort_by(|a, b| {
            b.confidence
                .cmp(&a.confidence)
                .then_with(|| kind_priority(&a.kind).cmp(&kind_priority(&b.kind)))
                .then_with(|| a.card_key.cmp(&b.card_key))
        });

        let mut seen_keys = HashSet::new();
        let mut out = Vec::new();
        for card in candidates {
            if seen_keys.insert(card.card_key.clone()) {
                out.push(card);
                if out.len() >= 6 {
                    break;
                }
            }
        }

        Ok(out)
    }

    pub fn get_voicey_prefs(&self) -> VhResult<VoiceyCompanionPrefs> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT extra_json FROM app_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let mut prefs = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get(EXTRA_JSON_VOICEY_KEY).cloned())
            .and_then(|sub| serde_json::from_value::<VoiceyCompanionPrefs>(sub).ok())
            .unwrap_or_default();

        if prefs.companion_name.trim().is_empty() {
            prefs.companion_name = default_companion_name();
        }
        if prefs.niri_window_rule_snippet.trim().is_empty() {
            prefs.niri_window_rule_snippet = default_niri_window_rule_snippet();
        }
        Ok(prefs)
    }

    pub fn update_voicey_prefs(
        &self,
        mut prefs: VoiceyCompanionPrefs,
    ) -> VhResult<VoiceyCompanionPrefs> {
        prefs.companion_name = if prefs.companion_name.trim().is_empty() {
            default_companion_name()
        } else {
            prefs.companion_name.trim().to_string()
        };
        if prefs.niri_window_rule_snippet.trim().is_empty() {
            prefs.niri_window_rule_snippet = default_niri_window_rule_snippet();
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
        root_map.insert(EXTRA_JSON_VOICEY_KEY.into(), serde_json::to_value(&prefs)?);
        let updated_json = serde_json::to_string(&Value::Object(root_map))?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![updated_json],
        )?;

        Ok(prefs)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::EnvOrMemorySecretStore;
    use crate::hub::UpsertCommitmentInput;
    use crate::models::{
        Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    };
    use std::sync::Arc;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn normalize_owner_repo_accepts_short_urls_and_rejects_invalid() {
        assert_eq!(
            normalize_owner_repo("diononline-un/voice-harness").unwrap(),
            "diononline-un/voice-harness"
        );
        assert_eq!(
            normalize_owner_repo("https://github.com/acme/heroflow-skills").unwrap(),
            "acme/heroflow-skills"
        );
        assert_eq!(
            normalize_owner_repo("https://github.com/acme/heroflow-skills.git").unwrap(),
            "acme/heroflow-skills"
        );
        assert_eq!(
            normalize_owner_repo("https://github.com/acme/heroflow-skills/").unwrap(),
            "acme/heroflow-skills"
        );
        assert_eq!(
            normalize_owner_repo("git@github.com:acme/heroflow-skills.git").unwrap(),
            "acme/heroflow-skills"
        );

        assert!(normalize_owner_repo("").is_err());
        assert!(normalize_owner_repo("only-owner").is_err());
        assert!(normalize_owner_repo("owner/").is_err());
        assert!(normalize_owner_repo("/repo").is_err());
        assert!(normalize_owner_repo("owner/repo/extra").is_err());
        assert!(normalize_owner_repo("owner/bad repo").is_err());
        assert!(normalize_owner_repo("https://gitlab.com/owner/repo").is_err());
    }

    #[test]
    fn extract_issue_numbers_scans_hashes_issues_prs_and_tickets() {
        assert_eq!(
            extract_issue_numbers("Let's review Heroflow Skills Issue 555"),
            vec![555]
        );
        assert_eq!(
            extract_issue_numbers("Check #42 and PR #108 plus ticket 99"),
            vec![42, 108, 99]
        );
        assert_eq!(
            extract_issue_numbers("issue #555, PR 42, pr #42, Pull Request 77"),
            vec![555, 42, 77]
        );
        assert_eq!(
            extract_issue_numbers("Year 2026 and hex #123abc should not match"),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn live_context_matches_heroflow_issue_555_with_reviewer_and_bob_commitment() {
        let dir = TempDir::new().unwrap();
        let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg"))
            .unwrap()
            .with_secret_store(secrets);
        let now = Utc::now();
        let ws = svc.create_workspace("Engineering", now).unwrap();

        let repo = svc
            .link_github_repo(&ws.id, "acme/heroflow-skills", None, now)
            .unwrap();

        svc.upsert_github_cached_items(
            &ws.id,
            &repo.id,
            &[GitHubCachedItem {
                id: String::new(),
                workspace_id: ws.id.clone(),
                repo_id: repo.id.clone(),
                owner_repo: "acme/heroflow-skills".into(),
                item_kind: "pr".into(),
                number: 555,
                title: "Heroflow Skills runtime adapter".into(),
                state: "open".into(),
                author_login: "bob".into(),
                assignees: vec!["bob".into()],
                reviewers: vec!["dion".into()],
                labels: vec!["skills".into()],
                html_url: "https://github.com/acme/heroflow-skills/pull/555".into(),
                updated_at: now.to_rfc3339_opts(SecondsFormat::Secs, true),
            }],
            now,
        )
        .unwrap();

        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: None,
                project_id: None,
                person_id: None,
                direction: Some("they_owe".into()),
                text: "Send updated Heroflow benchmark numbers".into(),
                owner_name: Some("Bob".into()),
                evidence_quote: Some("Bob will send Heroflow benchmark numbers".into()),
                source_ms: Some(0),
                deadline_at: None,
                due_hint: Some("tomorrow".into()),
            },
            now,
        )
        .unwrap();

        // Also seed a related past capture and verify exclude_capture_id works
        let past = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Heroflow Skills Architecture Sync".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: None,
                    folder: None,
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "Zoom".into(),
                    asr_model: "whisper".into(),
                    duration_ms: 60_000,
                    waveform_peaks_20hz: vec![],
                    tags: vec![],
                    speakers: vec![],
                    blocks: vec![NewBlockInput {
                        start_ms: 0,
                        end_ms: 5000,
                        speaker_slot_id: None,
                        text: "Discussed Heroflow Skills runtime adapter rollout.".into(),
                    }],
                    suggested_destination: None,
                    recorded_at: None,
                },
                now,
            )
            .unwrap();

        let cards = svc
            .match_live_context_for_text(
                &ws.id,
                "Heroflow Skills Issue 555",
                &["Bob".to_string()],
                Some("dion"),
                None,
            )
            .unwrap();

        let gh_card = cards
            .iter()
            .find(|c| c.card_key == "gh:acme/heroflow-skills#555")
            .expect("expected GitHub PR #555 live context card");
        assert_eq!(gh_card.kind, "github_pr");
        assert!(
            gh_card.confidence >= 90,
            "expected confidence >= 90, got {}",
            gh_card.confidence
        );
        assert!(
            gh_card.reason.contains("requested reviewer"),
            "expected reviewer reason, got: {}",
            gh_card.reason
        );

        let cmt_card = cards
            .iter()
            .find(|c| c.kind == "commitment")
            .expect("expected open commitment card for Bob");
        assert!(cmt_card.title.contains("Heroflow benchmark"));
        assert!(cmt_card.reason.contains("Bob"));

        let note_card = cards
            .iter()
            .find(|c| c.card_key == format!("note:{}", past.id))
            .expect("expected related past capture card");
        assert_eq!(note_card.kind, "past_note");

        // Excluding the past capture removes it from results
        let filtered = svc
            .match_live_context_for_text(
                &ws.id,
                "Heroflow Skills Issue 555",
                &["Bob".to_string()],
                Some("dion"),
                Some(&past.id),
            )
            .unwrap();
        assert!(filtered
            .iter()
            .all(|c| c.card_key != format!("note:{}", past.id)));
    }

    #[tokio::test]
    async fn sync_github_repo_fetches_issues_and_prs_with_reviewers_from_loopback_mock() {
        let issues_json = r#"[
            {
                "number": 555,
                "title": "Heroflow Skills adapter",
                "state": "open",
                "user": { "login": "bob" },
                "assignees": [{ "login": "bob" }],
                "labels": [{ "name": "skills" }],
                "html_url": "https://github.com/acme/heroflow-skills/pull/555",
                "updated_at": "2026-12-26T10:00:00Z",
                "pull_request": { "url": "https://api.github.com/repos/acme/heroflow-skills/pulls/555" }
            },
            {
                "number": 556,
                "title": "Fix PipeWire gain staging",
                "state": "open",
                "user": { "login": "alice" },
                "assignees": [],
                "labels": [{ "name": "audio" }],
                "html_url": "https://github.com/acme/heroflow-skills/issues/556",
                "updated_at": "2026-12-26T09:00:00Z"
            }
        ]"#;

        let pulls_json = r#"[
            {
                "number": 555,
                "title": "Heroflow Skills adapter",
                "state": "open",
                "user": { "login": "bob" },
                "assignees": [{ "login": "bob" }],
                "requested_reviewers": [{ "login": "dion" }],
                "labels": [{ "name": "skills" }],
                "html_url": "https://github.com/acme/heroflow-skills/pull/555",
                "updated_at": "2026-12-26T10:00:00Z"
            }
        ]"#;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for body in [issues_json, pulls_json] {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                requests.push(String::from_utf8_lossy(&buf[..n]).to_string());
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
            requests
        });

        let dir = TempDir::new().unwrap();
        let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg"))
            .unwrap()
            .with_secret_store(secrets);
        let now = Utc::now();
        let ws = svc.create_workspace("Work", now).unwrap();
        svc.set_github_context_token("ghp_test_token_123").unwrap();

        let repo = svc
            .link_github_repo(
                &ws.id,
                "https://github.com/acme/heroflow-skills.git",
                None,
                now,
            )
            .unwrap();
        assert_eq!(repo.owner_repo, "acme/heroflow-skills");

        let base_url = format!("http://{addr}");
        let synced = svc
            .sync_github_repo(&ws.id, &repo.id, Some(&base_url), now)
            .await
            .unwrap();
        assert_eq!(synced.len(), 2);

        let pr = synced.iter().find(|i| i.number == 555).unwrap();
        assert_eq!(pr.item_kind, "pr");
        assert_eq!(pr.reviewers, vec!["dion".to_string()]);
        assert_eq!(pr.author_login, "bob");

        let issue = synced.iter().find(|i| i.number == 556).unwrap();
        assert_eq!(issue.item_kind, "issue");
        assert!(issue.reviewers.is_empty());

        let snapshot = svc.get_github_context_snapshot(&ws.id).unwrap();
        assert!(snapshot.has_token);
        assert_eq!(snapshot.repos.len(), 1);
        assert_eq!(snapshot.repos[0].cached_item_count, 2);
        assert!(snapshot.repos[0].last_synced_at.is_some());
        assert_eq!(snapshot.items.len(), 2);

        let received = server.await.unwrap();
        assert_eq!(received.len(), 2);
        assert!(received[0].contains("/repos/acme/heroflow-skills/issues?state=open&per_page=50"));
        assert!(received[1].contains("/repos/acme/heroflow-skills/pulls?state=open&per_page=30"));
        assert!(received[0]
            .to_ascii_lowercase()
            .contains("authorization: bearer ghp_test_token_123"));

        svc.unlink_github_repo(&repo.id).unwrap();
        let after_unlink = svc.get_github_context_snapshot(&ws.id).unwrap();
        assert!(after_unlink.repos.is_empty());
        assert!(after_unlink.items.is_empty());
    }

    #[test]
    fn voicey_prefs_roundtrip_preserves_sibling_extra_json_keys() {
        let dir = TempDir::new().unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();

        // Seed a sibling key inside app_settings.extra_json
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
                params![r#"{"sibling_feature_v1":{"enabled":true,"note":"keep-me"}}"#],
            )
            .unwrap();
        }

        // Defaults load cleanly before first update
        let defaults = svc.get_voicey_prefs().unwrap();
        assert!(defaults.enabled);
        assert!(defaults.live_context_popups);
        assert!(defaults.react_to_cursor);
        assert_eq!(defaults.companion_name, "Voicey");
        assert!(defaults.niri_window_rule_snippet.contains("window-rule"));

        let updated = svc
            .update_voicey_prefs(VoiceyCompanionPrefs {
                enabled: true,
                live_context_popups: false,
                react_to_cursor: false,
                companion_name: "Clippy-Free Voicey".into(),
                niri_window_rule_snippet: defaults.niri_window_rule_snippet.clone(),
            })
            .unwrap();
        assert!(!updated.live_context_popups);
        assert!(!updated.react_to_cursor);
        assert_eq!(updated.companion_name, "Clippy-Free Voicey");

        let reloaded = svc.get_voicey_prefs().unwrap();
        assert_eq!(reloaded, updated);

        // Verify sibling extra_json key survived untouched
        let raw_extra: String = {
            let conn = svc.lock_conn().unwrap();
            conn.query_row(
                "SELECT extra_json FROM app_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        let parsed: Value = serde_json::from_str(&raw_extra).unwrap();
        assert_eq!(
            parsed
                .pointer("/sibling_feature_v1/note")
                .and_then(Value::as_str),
            Some("keep-me")
        );
        assert_eq!(
            parsed
                .pointer(&format!("/{EXTRA_JSON_VOICEY_KEY}/companionName"))
                .and_then(Value::as_str),
            Some("Clippy-Free Voicey")
        );
    }
}
