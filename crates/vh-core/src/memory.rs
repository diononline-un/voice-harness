//! Self-Learning `Harness Memory`, Companion `Memory Cards`, 1-Click Workspace Self-Healing,
//! and `healed_history_json` Inspection & Revert (Issue #15 / Spec #8).

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

use crate::context::{
    assemble_workspace_context_in_conn, extract_linked_context_terms_in_conn,
    AssembledWorkspaceContext,
};
use crate::error::{VhError, VhResult};
use crate::models::{TelemetrySnapshot, TranscriptBlock, TranscriptHealRecord, WordAnchor};
use crate::polish::SuggestedPolishMemoryCard;
use crate::search::rebuild_capture_fts;
use crate::service::VhService;
use crate::transcript::{
    interpolate_word_anchors, load_transcript_block_in_conn, parse_or_interpolate_words,
};

const SNIPPET_PAD_MS: i64 = 1_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarnessVocabStatus {
    PendingCard,
    Active,
    Ignored,
}

impl HarnessVocabStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PendingCard => "pending_card",
            Self::Active => "active",
            Self::Ignored => "ignored",
        }
    }
}

impl fmt::Display for HarnessVocabStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for HarnessVocabStatus {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s.trim() {
            "pending_card" => Ok(Self::PendingCard),
            "active" => Ok(Self::Active),
            "ignored" => Ok(Self::Ignored),
            other => Err(VhError::Validation(format!(
                "Invalid HarnessVocabStatus '{other}'; expected 'pending_card', 'active', or 'ignored'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessVocabEntry {
    pub id: String,
    pub workspace_id: String,
    pub wrong_variant: String,
    pub canonical_term: String,
    pub confidence: f64,
    pub status: HarnessVocabStatus,
    pub capture_id: Option<String>,
    pub capture_title: Option<String>,
    pub block_id: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub context_sentence: Option<String>,
    pub candidates: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmMemoryCardInput {
    pub card_id: String,
    pub canonical_term: Option<String>,
    #[serde(default = "default_true")]
    pub self_heal: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfHealReport {
    pub workspace_id: String,
    pub vocab_id: Option<String>,
    pub wrong_variant: String,
    pub canonical_term: String,
    pub healed_capture_ids: Vec<String>,
    pub healed_block_ids: Vec<String>,
    pub total_replacements: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmMemoryCardResult {
    pub entry: HarnessVocabEntry,
    pub heal_report: Option<SelfHealReport>,
    pub telemetry: TelemetrySnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertHarnessVocabInput {
    pub id: Option<String>,
    pub workspace_id: String,
    pub wrong_variant: String,
    pub canonical_term: String,
    pub status: Option<HarnessVocabStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessMemorySnapshot {
    pub workspace_id: String,
    pub memory_cards: Vec<HarnessVocabEntry>,
    pub vocabulary: Vec<HarnessVocabEntry>,
    pub context: AssembledWorkspaceContext,
    pub telemetry: TelemetrySnapshot,
}

pub(crate) fn parse_healed_history(raw: Option<&str>) -> Vec<TranscriptHealRecord> {
    let Some(json_str) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<TranscriptHealRecord>>(json_str).unwrap_or_default()
}

fn parse_candidates_json(raw: Option<&str>, fallback_canonical: &str) -> Vec<String> {
    let mut out: Vec<String> = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        .unwrap_or_default();
    if !fallback_canonical.trim().is_empty()
        && !out
            .iter()
            .any(|c| c.trim() == fallback_canonical.trim())
    {
        out.insert(0, fallback_canonical.trim().to_string());
    }
    out
}

fn strip_outer_punct(tok: &str) -> &str {
    let trimmed = tok.trim_matches(|c: char| !c.is_alphanumeric());
    if let Some(without_possessive) = trimmed
        .strip_suffix("'s")
        .or_else(|| trimmed.strip_suffix("’s"))
    {
        if without_possessive.chars().count() >= 2 {
            return without_possessive;
        }
    }
    trimmed
}

fn is_common_english_prose_word(lower: &str) -> bool {
    const COMMON_WORDS: &[&str] = &[
        "a", "about", "above", "across", "action", "actions", "active", "added", "after",
        "again", "against", "agreed", "align", "aligned", "all", "allow", "almost", "along",
        "alongside", "already", "also", "always", "am", "among", "an", "and", "another", "any",
        "app", "apps", "archive", "architecture", "architectural", "are", "area", "areas",
        "around", "as", "ask", "asked", "at", "attach", "attached", "audio", "author",
        "authoritative", "auto", "automatic", "automatically", "available", "avoid", "back",
        "background", "badge", "bar", "bars", "base", "based", "be", "because", "been",
        "before", "behind", "being", "below", "benchmark", "between", "block", "blocks",
        "body", "both", "bottom", "bound", "bounds", "box", "branch", "browser", "budget",
        "build", "building", "built", "bullet", "bullets", "button", "by", "byte", "bytes",
        "cache", "cached", "calendar", "call", "calls", "calm", "can", "cannot", "capture",
        "captured", "captures", "card", "cards", "case", "center", "change", "changed",
        "changes", "channel", "channels", "check", "checked", "choices", "chrome", "chunk",
        "chunks", "clean", "clear", "click", "client", "clip", "clock", "close", "cloud",
        "code", "color", "column", "columns", "commit", "commits", "common", "companion",
        "compare", "compares", "complete", "completed", "completely", "compass", "compute",
        "config", "configure", "configured", "configuring", "confirm", "connect", "connected",
        "considered", "content", "context", "continue", "continuous", "contract", "control",
        "controls", "conversations", "copy", "core", "could", "count", "covering", "cpu",
        "create", "created", "current", "custom", "dark", "data", "date", "day", "days",
        "decision", "decisions", "default", "defaults", "delete", "deleted", "design",
        "desktop", "detail", "detailed", "detect", "detected", "deterministic", "device",
        "did", "different", "direct", "directly", "directory", "disable", "disabled", "disk",
        "display", "distill", "distilled", "do", "does", "done", "down", "download", "draft",
        "dual", "durable", "during", "each", "edit", "edited", "editor", "either", "empty",
        "enable", "enabled", "end", "engine", "engineering", "english", "enqueue", "ensure",
        "entry", "error", "errors", "evaluated", "even", "evening", "event", "events", "every",
        "everything", "exact", "example", "executive", "existing", "export", "exported",
        "extract", "extracted", "extraction", "fallback", "fast", "feature", "feed", "file",
        "files", "filter", "final", "find", "first", "fix", "fixed", "flag", "flags",
        "focus", "folder", "folders", "follow", "following", "for", "format", "found", "four",
        "free", "from", "full", "future", "gate", "generate", "generated", "get", "git",
        "glass", "global", "glossary", "good", "group", "groups", "had", "handle", "hardware",
        "harness", "has", "have", "he", "head", "header", "heading", "hello", "help", "here",
        "high", "highlight", "hints", "historical", "history", "home", "hour", "hours", "how",
        "http", "if", "ignore", "ignored", "immediately", "import", "imported", "in",
        "include", "included", "including", "incorporated", "index", "indexed", "indicator",
        "individual", "inference", "info", "init", "initial", "initialize", "inline", "input",
        "insert", "inside", "inspect", "instead", "intent", "interface", "into", "is",
        "isolate", "isolated", "issue", "it", "item", "items", "its", "job", "jobs", "journal",
        "json", "jump", "just", "keep", "keeping", "kept", "kernel", "key", "keybinds", "keys",
        "kind", "label", "labels", "language", "large", "last", "latency", "later", "layout",
        "lead", "left", "let", "level", "levels", "light", "like", "limit", "line", "lines",
        "link", "linked", "linux", "list", "listening", "live", "load", "local", "lock",
        "locked", "log", "logic", "long", "look", "loopback", "low", "made", "main", "make",
        "manage", "managed", "manual", "map", "mapping", "mark", "markdown", "match",
        "matched", "matches", "matching", "max", "may", "media", "meet", "meeting", "meetings",
        "memory", "mentions", "merge", "merged", "meta", "metadata", "meter", "mic",
        "microphone", "min", "missing", "mixed", "modal", "mode", "model", "models", "mono",
        "monologue", "more", "most", "move", "moved", "multi", "multiple", "must", "my",
        "name", "named", "nav", "navigation", "near", "needle", "never", "new", "next", "no",
        "node", "none", "non-destructive", "normal", "not", "note", "notes", "notice", "now",
        "null", "number", "object", "objective", "off", "offline", "ok", "okay", "old",
        "older", "on", "once", "one", "only", "open", "optional", "options", "or", "order",
        "original", "other", "our", "out", "output", "outputs", "over", "override", "owner",
        "page", "pane", "panel", "paper", "paragraph", "paragraphs", "part", "partial", "pass",
        "passive", "past", "path", "paths", "pause", "paused", "peak", "peaks", "pending",
        "per", "personal", "phrase", "picker", "pill", "pills", "pin", "pinned", "place",
        "plain", "play", "playback", "player", "plus", "point", "points", "policies", "policy",
        "polish", "polished", "popover", "port", "ports", "post", "prefer", "preserve",
        "preserved", "preset", "presets", "prev", "previous", "primary", "priority", "private",
        "probe", "process", "processed", "processing", "produce", "professional", "profile",
        "profiles", "project", "prompt", "proper", "prose", "protocol", "provider",
        "providers", "put", "query", "queue", "queued", "quick", "quiet", "ram", "range",
        "raw", "read", "readable", "reading", "readme", "ready", "real", "recent", "record",
        "recorded", "recording", "recordings", "reflection", "refresh", "region", "remove",
        " remove", "removed", "rename", "render", "rendered", "replace", "replaced", "repo", "report",
        "repos", "request", "required", "reset", "resolve", "resolved", "result", "results",
        "resume", "retain", "retention", "return", "revert", "review", "reviewing",
        "rewritten", "right", "role", "root", "route", "routing", "row", "rows", "rule",
        "rules", "run", "running", "rust", "safe", "same", "sample", "save", "saved", "say",
        "says", "scale", "scan", "schedule", "scheduler", "schema", "scope", "scratch",
        "screen", "scrubbing", "seal", "search", "searchable", "second", "seconds", "section",
        "sections", "secret", "see", "seed", "seek", "segment", "segments", "select",
        "selected", "self", "send", "sentence", "sentences", "serial", "server", "service",
        "session", "sessions", "set", "settings", "setup", "share", "shared", "sheet", "shell",
        "short", "should", "show", "showing", "shows", "sibling", "side", "signal", "silence",
        "simple", "since", "single", "sink", "size", "skip", "slice", "small", "smoke",
        "snippet", "so", "solid", "some", "sort", "source", "sources", "space", "speaker",
        "speakers", "spec", "specific", "specifically", "speech", "spells", "split", "spoken",
        "stage", "start", "started", "starter", "state", "static", "status", "stay", "stays",
        "step", "stereo", "still", "stop", "storage", "store", "stored", "stream", "streaming",
        "streams", "strict", "strictly", "string", "strip", "stroke", "struct", "structured",
        "studio", "style", "sub", "submit", "subsystem", "such", "suggest", "suggested",
        "summary", "support", "supported", "surface", "sweep", "switch", "sync", "synthesis",
        "synthesized", "system", "systems", "tab", "table", "tabs", "tag", "tags", "take",
        "talk", "target", "task", "tasks", "team", "technical", "tees", "telemetry", "temp",
        "term", "terms", "test", "tested", "testing", "text", "than", "thanks", "that", "the",
        "their", "them", "theme", "themes", "then", "there", "these", "they", "third", "this",
        "three", "threshold", "through", "tier", "tile", "time", "timeline", "timer",
        "timestamp", "timestamps", "title", "titles", "to", "today", "todo", "toggle", "token",
        "tokens", "tomorrow", "tone", "too", "tool", "tools", "top", "total", "totally",
        "touch", "touched", "track", "tracks", "transcript", "transcription", "transcripts",
        "transform", "treat", "tree", "trigger", "true", "truth", "tune", "tuned", "tuning",
        "turn", "turns", "two", "type", "types", "uh", "um", "under", "undo", "unified",
        "unit", "unsorted", "untouched", "up", "upcoming", "update", "updated", "url", "us",
        "usage", "use", "used", "user", "uses", "using", "valid", "validate", "validated",
        "validating", "value", "values", "variant", "variants", "verify", "version", "very",
        "via", "video", "view", "virtual", "visible", "vocab", "vocabulary", "voice", "wait",
        "was", "watch", "wav", "waveform", "way", "we", "week", "weight", "well", "were",
        "what", "when", "where", "which", "while", "white", "who", "whole", "why", "wide",
        "widget", "widgets", "will", "window", "windows", "wire", "with", "within", "without",
        "word", "words", "work", "worker", "working", "workbench", "workspace", "workspaces",
        "would", "write", "writes", "wrong", "year", "yes", "yesterday", "yet", "yield", "you",
        "your", "zero", "remove",
    ];
    COMMON_WORDS.iter().any(|w| w.trim() == lower)
}

pub(crate) fn phonetic_skeleton(word: &str) -> String {
    let lower: String = word
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if lower.is_empty() {
        return String::new();
    }

    // Normalize common phonetic equivalents (y <-> i, ph -> f, c/q -> k, z -> s, collapse repeats)
    let mut norm = String::with_capacity(lower.len());
    let chars: Vec<char> = lower.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        let mapped = match (ch, next) {
            ('p', Some('h')) => {
                i += 2;
                'f'
            }
            ('c', Some('h')) => {
                i += 2;
                'x'
            }
            ('s', Some('h')) => {
                i += 2;
                'x'
            }
            ('y', _) => {
                i += 1;
                'i'
            }
            ('q', _) | ('c', _) => {
                i += 1;
                'k'
            }
            ('z', _) => {
                i += 1;
                's'
            }
            (other, _) => {
                i += 1;
                other
            }
        };
        if norm.chars().last() != Some(mapped) {
            norm.push(mapped);
        }
    }
    norm
}

pub(crate) fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }

    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr: Vec<usize> = vec![0; n + 1];

    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            curr[j] = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn is_phonetic_or_edit_near_miss(wrong: &str, canonical: &str) -> bool {
    let w_low: String = wrong
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let c_low: String = canonical
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if w_low.is_empty() || c_low.is_empty() {
        return false;
    }
    if w_low == c_low {
        return true;
    }
    if c_low.starts_with(&w_low) && w_low.chars().count() >= 4 {
        return true;
    }
    if phonetic_skeleton(&w_low) == phonetic_skeleton(&c_low) && w_low.chars().count() >= 4 {
        return true;
    }

    let dist = levenshtein_distance(&w_low, &c_low);
    let max_len = w_low.chars().count().max(c_low.chars().count());
    let first_eq = w_low.chars().next() == c_low.chars().next();
    first_eq && ((max_len >= 4 && dist <= 1) || (max_len >= 6 && dist <= 2))
}

fn is_strict_proper_noun_near_miss(transcript_token: &str, canonical_proper_noun: &str) -> bool {
    let w_low: String = transcript_token
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let c_low: String = canonical_proper_noun
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if w_low.chars().count() < 4 || c_low.chars().count() < 4 {
        return false;
    }
    if w_low == c_low {
        return transcript_token != canonical_proper_noun;
    }
    if phonetic_skeleton(&w_low) == phonetic_skeleton(&c_low) {
        return true;
    }

    let first_eq = w_low.chars().next() == c_low.chars().next();
    let last_eq = w_low.chars().last() == c_low.chars().last();
    let prefix2_eq = w_low.chars().take(2).eq(c_low.chars().take(2));
    let dist = levenshtein_distance(&w_low, &c_low);
    let min_len = w_low.chars().count().min(c_low.chars().count());

    first_eq
        && (last_eq || prefix2_eq)
        && ((min_len >= 5 && dist == 1) || (min_len >= 8 && dist <= 2))
}

fn is_meaningful_manual_correction(
    wrong_variant: &str,
    canonical_term: &str,
    at_sentence_start: bool,
) -> bool {
    let w = wrong_variant.trim();
    let c = canonical_term.trim();
    if w.is_empty() || c.is_empty() || w == c {
        return false;
    }
    if w.chars().count() < 2 || c.chars().count() < 2 {
        return false;
    }
    if !w.chars().any(char::is_alphabetic) || !c.chars().any(char::is_alphabetic) {
        return false;
    }

    let w_lower = w.to_lowercase();
    let c_lower = c.to_lowercase();
    let has_internal_upper = c.chars().skip(1).any(char::is_uppercase);
    let has_any_upper = c.chars().any(char::is_uppercase);

    // Filter out trivial sentence-starter capitalization of common English words ("today" -> "Today")
    if !has_internal_upper
        && !w.contains(' ')
        && !c.contains(' ')
        && is_common_english_prose_word(&c_lower)
        && (at_sentence_start || w_lower == c_lower || is_common_english_prose_word(&w_lower))
    {
        return false;
    }

    // Filter out trivial filler words
    if matches!(w_lower.as_str(), "um" | "uh" | "ah" | "er" | "hmm") {
        return false;
    }

    if has_any_upper {
        // Capitalized proper noun, mixed-case technical identifier ("CachyOS", "Ryoku", "Maton AI")
        // Require either phonetic/prefix/near-miss relation OR coined/non-dictionary word so
        // replacing a random lowercase word with an unrelated capitalized sentence word isn't noisy.
        if is_phonetic_or_edit_near_miss(w, c) || !is_common_english_prose_word(&w_lower) {
            return true;
        }
    }

    // Lowercase technical identifier phonetic near-miss (only when neither is a common prose word)
    !is_common_english_prose_word(&w_lower)
        && !is_common_english_prose_word(&c_lower)
        && is_phonetic_or_edit_near_miss(w, c)
}

#[derive(Debug, Clone)]
struct DiffHunk {
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
}

fn compute_localized_word_replacement_hunks(
    old_clean: &[String],
    new_clean: &[String],
) -> Vec<DiffHunk> {
    if old_clean.is_empty() || new_clean.is_empty() || old_clean == new_clean {
        return Vec::new();
    }

    // Trim matching prefix and suffix first for fast O(N) common case
    let mut prefix = 0usize;
    while prefix < old_clean.len()
        && prefix < new_clean.len()
        && old_clean[prefix] == new_clean[prefix]
    {
        prefix += 1;
    }

    let mut old_end_bound = old_clean.len();
    let mut new_end_bound = new_clean.len();
    while old_end_bound > prefix
        && new_end_bound > prefix
        && old_clean[old_end_bound - 1] == new_clean[new_end_bound - 1]
    {
        old_end_bound -= 1;
        new_end_bound -= 1;
    }

    let mid_old = &old_clean[prefix..old_end_bound];
    let mid_new = &new_clean[prefix..new_end_bound];
    if mid_old.is_empty() || mid_new.is_empty() {
        // Pure insertion or pure deletion without replacement
        return Vec::new();
    }

    // Guard against huge whole-block rewrites before running DP
    if mid_old.len() > 80 || mid_new.len() > 80 {
        return Vec::new();
    }

    // Exact-token LCS DP on the middle slice
    let m = mid_old.len();
    let n = mid_new.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            if mid_old[i] == mid_new[j] {
                dp[i][j] = 1 + dp[i + 1][j + 1];
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let total_matched = prefix + (old_clean.len() - old_end_bound) + dp[0][0];
    let max_total_len = old_clean.len().max(new_clean.len());
    // Whole-sentence rewrite guard: if block has >= 5 words and < 50% of words survived unchanged, skip!
    if max_total_len >= 5 && total_matched * 2 < max_total_len {
        return Vec::new();
    }

    // Walk LCS alignment to extract contiguous mismatch hunks
    let mut matches: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < m && j < n {
        if mid_old[i] == mid_new[j] {
            matches.push((prefix + i, prefix + j));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matches.push((old_end_bound, new_end_bound));

    let mut hunks = Vec::new();
    let mut prev_o = prefix;
    let mut prev_n = prefix;
    for (mo, mn) in matches {
        if mo > prev_o && mn > prev_n {
            let o_len = mo - prev_o;
            let n_len = mn - prev_n;
            if (1..=2).contains(&o_len) && (1..=3).contains(&n_len) {
                hunks.push(DiffHunk {
                    old_start: prev_o,
                    old_end: mo,
                    new_start: prev_n,
                    new_end: mn,
                });
            }
        }
        prev_o = mo + 1;
        prev_n = mn + 1;
    }

    hunks
}

pub(crate) fn extract_context_sentence(full_text: &str, needle: &str) -> String {
    let needle_lower = needle.to_lowercase();
    for raw_sentence in full_text.split(['\n']) {
        // Split further on sentence-ending punctuation followed by whitespace
        let mut start = 0usize;
        let chars: Vec<(usize, char)> = raw_sentence.char_indices().collect();
        for idx in 0..chars.len() {
            let (byte_pos, ch) = chars[idx];
            let is_end = matches!(ch, '.' | '!' | '?')
                && chars
                    .get(idx + 1)
                    .map(|(_, nxt)| nxt.is_whitespace())
                    .unwrap_or(true);
            if is_end {
                let end_byte = byte_pos + ch.len_utf8();
                let seg = raw_sentence[start..end_byte].trim();
                if seg.to_lowercase().contains(&needle_lower) {
                    return seg.to_string();
                }
                start = end_byte;
            }
        }
        let tail = raw_sentence[start..].trim();
        if tail.to_lowercase().contains(&needle_lower) {
            return tail.to_string();
        }
    }
    full_text.trim().chars().take(220).collect()
}

fn resolve_padded_snippet_bounds(
    words: &[WordAnchor],
    word_start_idx: usize,
    word_end_idx: usize,
    block_start_ms: i64,
    block_end_ms: i64,
    capture_duration_ms: i64,
) -> (i64, i64) {
    let upper_limit = if capture_duration_ms > 0 {
        capture_duration_ms.max(block_end_ms)
    } else {
        block_end_ms.max(block_start_ms)
    };

    if !words.is_empty() && word_start_idx < words.len() {
        let last_idx = word_end_idx
            .saturating_sub(1)
            .min(words.len() - 1)
            .max(word_start_idx);
        let w_start = words[word_start_idx].start_ms;
        let w_end = words[last_idx].end_ms.max(w_start);
        let padded_start = (w_start - SNIPPET_PAD_MS).max(0);
        let padded_end = (w_end + SNIPPET_PAD_MS).min(upper_limit).max(padded_start);
        if padded_end > padded_start {
            return (padded_start, padded_end);
        }
    }

    (block_start_ms.max(0), block_end_ms.max(block_start_ms.max(0)))
}

fn build_candidate_spellings(
    primary_canonical: &str,
    wrong_variant: &str,
    extra_candidates: &[String],
    context_terms: &[String],
) -> Vec<String> {
    fn push_unique(out: &mut Vec<String>, wrong_variant: &str, cand: &str) {
        let t = cand.trim();
        if t.is_empty() || t == wrong_variant.trim() {
            return;
        }
        if !out.iter().any(|existing| existing == t) {
            out.push(t.to_string());
        }
    }

    let mut out = Vec::new();
    push_unique(&mut out, wrong_variant, primary_canonical);
    for extra in extra_candidates {
        push_unique(&mut out, wrong_variant, extra);
    }

    for term in context_terms {
        if out.len() >= 4 {
            break;
        }
        if is_phonetic_or_edit_near_miss(wrong_variant, term) {
            push_unique(&mut out, wrong_variant, term);
        }
    }

    // Add TitleCase fallback if primary has internal uppercase or differs
    if out.len() < 3 && !wrong_variant.contains(' ') {
        let mut chars = wrong_variant.chars();
        if let Some(first) = chars.next() {
            let title_cased: String = first
                .to_uppercase()
                .chain(chars.flat_map(char::to_lowercase))
                .collect();
            push_unique(&mut out, wrong_variant, &title_cased);
        }
    }

    out.truncate(4);
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn enqueue_pending_memory_card_in_conn(
    conn: &Connection,
    workspace_id: &str,
    wrong_variant: &str,
    canonical_term: &str,
    confidence: f64,
    capture_id: Option<&str>,
    block_id: Option<&str>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    context_sentence: Option<&str>,
    candidates: &[String],
    created_at: &str,
) -> VhResult<Option<String>> {
    let wrong_trimmed = wrong_variant.trim();
    let canon_trimmed = canonical_term.trim();
    if wrong_trimmed.is_empty() || canon_trimmed.is_empty() || wrong_trimmed == canon_trimmed {
        return Ok(None);
    }

    // Deduplicate against existing pending_card / active / ignored rows for this Workspace:
    // - If `ignored` exists for this `wrong_variant` (case-insensitive), never re-nag!
    // - If `pending_card` exists for this `wrong_variant` (case-insensitive), skip duplicate!
    // - If `active` exists for this `wrong_variant` (case-insensitive), skip duplicate!
    let existing_status: Option<String> = conn
        .query_row(
            "SELECT status FROM harness_vocab
             WHERE workspace_id = ?1
               AND LOWER(TRIM(wrong_variant)) = LOWER(?2)
             ORDER BY CASE status WHEN 'ignored' THEN 0 WHEN 'active' THEN 1 ELSE 2 END
             LIMIT 1",
            params![workspace_id, wrong_trimmed],
            |r| r.get(0),
        )
        .optional()?;

    if existing_status.is_some() {
        return Ok(None);
    }

    let id = format!("voc-{}", Uuid::new_v4());
    let candidates_json = serde_json::to_string(candidates)?;
    conn.execute(
        "INSERT INTO harness_vocab
            (id, workspace_id, wrong_variant, canonical_term, confidence, status,
             capture_id, block_id, start_ms, end_ms, context_sentence, candidates_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending_card', ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            id,
            workspace_id,
            wrong_trimmed,
            canon_trimmed,
            confidence.clamp(0.0, 1.0),
            capture_id,
            block_id,
            start_ms,
            end_ms,
            context_sentence,
            candidates_json,
            created_at,
        ],
    )?;

    Ok(Some(id))
}

pub(crate) fn is_whole_sentence_rewrite(prev_text: &str, new_text: &str) -> bool {
    let old_clean: Vec<String> = prev_text
        .split_whitespace()
        .map(|t| strip_outer_punct(t).to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let new_clean: Vec<String> = new_text
        .split_whitespace()
        .map(|t| strip_outer_punct(t).to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let max_total_len = old_clean.len().max(new_clean.len());
    if max_total_len < 5 {
        return false;
    }
    let old_set: HashSet<&str> = old_clean.iter().map(String::as_str).collect();
    let overlap = new_clean
        .iter()
        .filter(|w| old_set.contains(w.as_str()))
        .count();
    overlap * 2 < max_total_len
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn detect_and_enqueue_block_edit_corrections_in_conn(
    conn: &Connection,
    workspace_id: &str,
    capture_id: &str,
    capture_duration_ms: i64,
    block_id: &str,
    block_start_ms: i64,
    block_end_ms: i64,
    prev_text: &str,
    prev_words_json: Option<&str>,
    new_text: &str,
    now: DateTime<Utc>,
) -> VhResult<Vec<String>> {
    let prev_raw_tokens: Vec<&str> = prev_text.split_whitespace().collect();
    let new_raw_tokens: Vec<&str> = new_text.split_whitespace().collect();
    if prev_raw_tokens.is_empty() || new_raw_tokens.is_empty() {
        return Ok(Vec::new());
    }

    let prev_clean: Vec<String> = prev_raw_tokens
        .iter()
        .map(|t| strip_outer_punct(t).to_string())
        .collect();
    let new_clean: Vec<String> = new_raw_tokens
        .iter()
        .map(|t| strip_outer_punct(t).to_string())
        .collect();

    let hunks = compute_localized_word_replacement_hunks(&prev_clean, &new_clean);
    if hunks.is_empty() {
        return Ok(Vec::new());
    }

    let prev_words =
        parse_or_interpolate_words(prev_words_json, prev_text, block_start_ms, block_end_ms);
    let context_terms = extract_linked_context_terms_in_conn(conn, workspace_id);
    let created_at = now.to_rfc3339();
    let mut enqueued_ids = Vec::new();

    for hunk in hunks {
        let wrong_variant = prev_clean[hunk.old_start..hunk.old_end].join(" ");
        let canonical_term = new_clean[hunk.new_start..hunk.new_end].join(" ");
        let at_sentence_start = hunk.old_start == 0
            || prev_raw_tokens
                .get(hunk.old_start.wrapping_sub(1))
                .map(|prev_tok| prev_tok.ends_with(['.', '!', '?']))
                .unwrap_or(false);

        if !is_meaningful_manual_correction(&wrong_variant, &canonical_term, at_sentence_start) {
            continue;
        }

        let (snip_start, snip_end) = resolve_padded_snippet_bounds(
            &prev_words,
            hunk.old_start,
            hunk.old_end,
            block_start_ms,
            block_end_ms,
            capture_duration_ms,
        );
        let context_sentence = extract_context_sentence(prev_text, &wrong_variant);
        let candidates =
            build_candidate_spellings(&canonical_term, &wrong_variant, &[], &context_terms);

        if let Some(card_id) = enqueue_pending_memory_card_in_conn(
            conn,
            workspace_id,
            &wrong_variant,
            &canonical_term,
            0.90,
            Some(capture_id),
            Some(block_id),
            Some(snip_start),
            Some(snip_end),
            Some(&context_sentence),
            &candidates,
            &created_at,
        )? {
            enqueued_ids.push(card_id);
        }
    }

    Ok(enqueued_ids)
}

fn extract_proper_nouns_from_polish_text(summary: &str, content_md: &str) -> Vec<String> {
    let mut seen_lower = HashSet::new();
    let mut out = Vec::new();

    let combined = format!("{summary}\n{content_md}");
    for raw_tok in combined.split_whitespace() {
        let cleaned = strip_outer_punct(raw_tok);
        if cleaned.chars().count() < 4 || cleaned.chars().count() > 36 {
            continue;
        }
        if !cleaned.chars().any(char::is_alphabetic) {
            continue;
        }
        let has_internal_upper = cleaned.chars().skip(1).any(char::is_uppercase);
        let starts_upper = cleaned
            .chars()
            .next()
            .map(char::is_uppercase)
            .unwrap_or(false);

        if !has_internal_upper && !starts_upper {
            continue;
        }

        let lower = cleaned.to_lowercase();
        if !has_internal_upper && is_common_english_prose_word(&lower) {
            continue;
        }

        if seen_lower.insert(lower) {
            out.push(cleaned.to_string());
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn detect_and_enqueue_post_polish_discrepancies_in_conn(
    conn: &Connection,
    workspace_id: &str,
    capture_id: &str,
    capture_duration_ms: i64,
    polish_summary: &str,
    polish_content_md: &str,
    explicit_llm_cards: &[SuggestedPolishMemoryCard],
    now: DateTime<Utc>,
) -> VhResult<usize> {
    let mut blk_stmt = conn.prepare(
        "SELECT id, start_ms, end_ms, text, words_json
         FROM transcript_blocks
         WHERE capture_id = ?1
         ORDER BY seq ASC, start_ms ASC",
    )?;
    let blocks: Vec<(String, i64, i64, String, Option<String>)> = blk_stmt
        .query_map(params![capture_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if blocks.is_empty() {
        return Ok(0);
    }

    let context_terms = extract_linked_context_terms_in_conn(conn, workspace_id);
    let polish_terms = extract_proper_nouns_from_polish_text(polish_summary, polish_content_md);

    let mut canonical_pool: Vec<String> = Vec::new();
    let mut seen_canon_lower = HashSet::new();
    for term in context_terms.iter().chain(polish_terms.iter()) {
        let lower = term.to_lowercase();
        if seen_canon_lower.insert(lower) {
            canonical_pool.push(term.clone());
        }
    }

    let created_at = now.to_rfc3339();
    let mut enqueued = 0usize;

    // 1. Handle explicit `memory_cards` / `uncertain_terms` emitted by the LLM in structured JSON
    for suggested in explicit_llm_cards {
        let wrong = suggested.wrong_variant.trim();
        let canon = suggested.canonical_term.trim();
        if wrong.is_empty() || canon.is_empty() || wrong == canon {
            continue;
        }
        // Anchor to the first block in this Capture containing `wrong` (case-insensitive)
        for (blk_id, b_start, b_end, b_text, b_words_json) in &blocks {
            if let Some((_, count)) =
                replace_phrase_case_insensitive_with_boundaries(b_text, wrong, canon)
            {
                if count > 0 {
                    let words = parse_or_interpolate_words(
                        b_words_json.as_deref(),
                        b_text,
                        *b_start,
                        *b_end,
                    );
                    let word_idx = words
                        .iter()
                        .position(|w| strip_outer_punct(&w.text).eq_ignore_ascii_case(wrong))
                        .unwrap_or(0);
                    let (snip_s, snip_e) = resolve_padded_snippet_bounds(
                        &words,
                        word_idx,
                        word_idx + 1,
                        *b_start,
                        *b_end,
                        capture_duration_ms,
                    );
                    let ctx_sentence = extract_context_sentence(b_text, wrong);
                    let cands = build_candidate_spellings(
                        canon,
                        wrong,
                        &suggested.candidates,
                        &context_terms,
                    );
                    if enqueue_pending_memory_card_in_conn(
                        conn,
                        workspace_id,
                        wrong,
                        canon,
                        suggested.confidence.clamp(0.3, 0.99),
                        Some(capture_id),
                        Some(blk_id),
                        Some(snip_s),
                        Some(snip_e),
                        Some(&ctx_sentence),
                        &cands,
                        &created_at,
                    )?
                    .is_some()
                    {
                        enqueued += 1;
                    }
                    break;
                }
            }
        }
    }

    // 2. Deterministic post-polish proper-noun discrepancy pass across Capture's Transcript blocks
    if canonical_pool.is_empty() {
        return Ok(enqueued);
    }

    for (blk_id, b_start, b_end, b_text, b_words_json) in &blocks {
        let raw_tokens: Vec<&str> = b_text.split_whitespace().collect();
        let clean_tokens: Vec<&str> = raw_tokens.iter().map(|t| strip_outer_punct(t)).collect();
        if clean_tokens.is_empty() {
            continue;
        }
        let words = parse_or_interpolate_words(b_words_json.as_deref(), b_text, *b_start, *b_end);

        // 2a. Check 1-token near-misses & capitalization discrepancies ("cachyos" -> "CachyOS", "rashin" -> "Rashin", "rioku" -> "Ryoku")
        for (idx, &tok) in clean_tokens.iter().enumerate() {
            if tok.chars().count() < 4 {
                continue;
            }
            let tok_lower = tok.to_lowercase();
            if is_common_english_prose_word(&tok_lower) {
                continue;
            }

            for canon in &canonical_pool {
                if canon.contains(' ') || tok == canon {
                    continue;
                }
                if is_strict_proper_noun_near_miss(tok, canon) {
                    let (snip_s, snip_e) = resolve_padded_snippet_bounds(
                        &words,
                        idx,
                        idx + 1,
                        *b_start,
                        *b_end,
                        capture_duration_ms,
                    );
                    let ctx_sentence = extract_context_sentence(b_text, tok);
                    let cands = build_candidate_spellings(canon, tok, &[], &context_terms);
                    let conf = if tok.eq_ignore_ascii_case(canon) {
                        0.88
                    } else {
                        0.78
                    };
                    if enqueue_pending_memory_card_in_conn(
                        conn,
                        workspace_id,
                        tok,
                        canon,
                        conf,
                        Some(capture_id),
                        Some(blk_id),
                        Some(snip_s),
                        Some(snip_e),
                        Some(&ctx_sentence),
                        &cands,
                        &created_at,
                    )?
                    .is_some()
                    {
                        enqueued += 1;
                    }
                    break;
                }
            }
        }

        // 2b. Check 2-token split compounds ("cachy os" -> "CachyOS", "pipe wire" -> "PipeWire")
        for idx in 0..clean_tokens.len().saturating_sub(1) {
            let t1 = clean_tokens[idx];
            let t2 = clean_tokens[idx + 1];
            if t1.chars().count() < 2 || t2.chars().count() < 2 {
                continue;
            }
            // Do not join across sentence-ending punctuation on the first token
            if raw_tokens[idx].ends_with(['.', '!', '?', ',', ';', ':']) {
                continue;
            }
            let joined = format!("{t1}{t2}");
            if joined.chars().count() < 5 {
                continue;
            }
            for canon in &canonical_pool {
                if !canon.contains(' ') && joined.eq_ignore_ascii_case(canon) {
                    let wrong_phrase = format!("{t1} {t2}");
                    let (snip_s, snip_e) = resolve_padded_snippet_bounds(
                        &words,
                        idx,
                        idx + 2,
                        *b_start,
                        *b_end,
                        capture_duration_ms,
                    );
                    let ctx_sentence = extract_context_sentence(b_text, &wrong_phrase);
                    let cands =
                        build_candidate_spellings(canon, &wrong_phrase, &[], &context_terms);
                    if enqueue_pending_memory_card_in_conn(
                        conn,
                        workspace_id,
                        &wrong_phrase,
                        canon,
                        0.86,
                        Some(capture_id),
                        Some(blk_id),
                        Some(snip_s),
                        Some(snip_e),
                        Some(&ctx_sentence),
                        &cands,
                        &created_at,
                    )?
                    .is_some()
                    {
                        enqueued += 1;
                    }
                    break;
                }
            }
        }
    }

    Ok(enqueued)
}

#[derive(Debug, Clone, Copy)]
struct TokenSpan {
    run_start: usize,
    run_end: usize,
    core_start: usize,
    core_end: usize,
}

fn scan_whitespace_token_spans(text: &str) -> Vec<TokenSpan> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut in_run: Option<usize> = None;

    for (idx, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(s) = in_run.take() {
                runs.push((s, idx));
            }
        } else if in_run.is_none() {
            in_run = Some(idx);
        }
    }
    if let Some(s) = in_run {
        runs.push((s, text.len()));
    }

    let mut spans = Vec::with_capacity(runs.len());
    for (run_start, run_end) in runs {
        let slice = &text[run_start..run_end];
        let mut lead_bytes = 0usize;
        for ch in slice.chars() {
            if !ch.is_alphanumeric() {
                lead_bytes += ch.len_utf8();
            } else {
                break;
            }
        }
        let mut trail_bytes = 0usize;
        for ch in slice[lead_bytes..].chars().rev() {
            if !ch.is_alphanumeric() {
                trail_bytes += ch.len_utf8();
            } else {
                break;
            }
        }

        let core_start = run_start + lead_bytes;
        let mut core_end = run_end.saturating_sub(trail_bytes).max(core_start);

        // Detach trailing English possessive `'s` / `’s` from the core span so `"rioku's"` heals to `"Ryoku's"`
        let core_slice = &text[core_start..core_end];
        if let Some(stem) = core_slice.strip_suffix("'s") {
            if stem.chars().count() >= 2 {
                core_end -= 2;
            }
        } else if let Some(stem) = core_slice.strip_suffix("’s") {
            if stem.chars().count() >= 2 {
                core_end -= "’s".len();
            }
        }

        spans.push(TokenSpan {
            run_start,
            run_end,
            core_start,
            core_end,
        });
    }

    spans
}

/// Replaces case-insensitive token/phrase-boundary occurrences of `wrong_variant` with `canonical_term`
/// while skipping occurrences that already match `canonical_term` with exact casing.
pub fn replace_phrase_case_insensitive_with_boundaries(
    text: &str,
    wrong_variant: &str,
    canonical_term: &str,
) -> Option<(String, usize)> {
    let pat_tokens: Vec<&str> = wrong_variant
        .split_whitespace()
        .map(strip_outer_punct)
        .filter(|t| !t.is_empty())
        .collect();
    let canon_trimmed = canonical_term.trim();
    if pat_tokens.is_empty() || canon_trimmed.is_empty() {
        return None;
    }

    let spans = scan_whitespace_token_spans(text);
    if spans.len() < pat_tokens.len() {
        return None;
    }

    let k = pat_tokens.len();
    let mut replacements: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;

    while idx + k <= spans.len() {
        let mut matched = true;
        for offset in 0..k {
            let sp = spans[idx + offset];
            if sp.core_start >= sp.core_end {
                matched = false;
                break;
            }
            let core_str = &text[sp.core_start..sp.core_end];
            if !core_str.eq_ignore_ascii_case(pat_tokens[offset]) {
                matched = false;
                break;
            }
            // Multi-word phrase tokens must not be separated by internal punctuation like commas/periods
            if offset + 1 < k && sp.core_end != sp.run_end {
                matched = false;
                break;
            }
            if offset > 0 && sp.core_start != sp.run_start {
                matched = false;
                break;
            }
        }

        if matched {
            let rep_start = spans[idx].core_start;
            let rep_end = spans[idx + k - 1].core_end;
            let existing_surface = &text[rep_start..rep_end];
            if existing_surface != canon_trimmed {
                replacements.push((rep_start, rep_end));
            }
            idx += k;
        } else {
            idx += 1;
        }
    }

    if replacements.is_empty() {
        return None;
    }

    let mut rebuilt = String::with_capacity(text.len() + replacements.len() * 8);
    let mut last_byte = 0usize;
    for &(s, e) in &replacements {
        rebuilt.push_str(&text[last_byte..s]);
        rebuilt.push_str(canon_trimmed);
        last_byte = e;
    }
    rebuilt.push_str(&text[last_byte..]);

    Some((rebuilt, replacements.len()))
}

fn load_vocab_entry_in_conn(conn: &Connection, id: &str) -> VhResult<HarnessVocabEntry> {
    let row = conn
        .query_row(
            "SELECT v.id,
                    v.workspace_id,
                    v.wrong_variant,
                    v.canonical_term,
                    v.confidence,
                    v.status,
                    v.capture_id,
                    c.title,
                    v.block_id,
                    v.start_ms,
                    v.end_ms,
                    v.context_sentence,
                    v.candidates_json,
                    v.created_at
             FROM harness_vocab v
             LEFT JOIN captures c ON c.id = v.capture_id
             WHERE v.id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<i64>>(9)?,
                    r.get::<_, Option<i64>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, Option<String>>(12)?,
                    r.get::<_, String>(13)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| VhError::NotFound(format!("Harness Memory entry '{id}' not found")))?;

    let status = HarnessVocabStatus::from_str(&row.5)?;
    let candidates = parse_candidates_json(row.12.as_deref(), &row.3);

    Ok(HarnessVocabEntry {
        id: row.0,
        workspace_id: row.1,
        wrong_variant: row.2,
        canonical_term: row.3,
        confidence: row.4,
        status,
        capture_id: row.6,
        capture_title: row.7,
        block_id: row.8,
        start_ms: row.9,
        end_ms: row.10,
        context_sentence: row.11,
        candidates,
        created_at: row.13,
    })
}

fn list_vocab_entries_in_conn(
    conn: &Connection,
    workspace_id: &str,
    status_filter: Option<HarnessVocabStatus>,
) -> VhResult<Vec<HarnessVocabEntry>> {
    let status_str = status_filter.map(|s| s.as_str().to_string());
    let mut stmt = conn.prepare(
        "SELECT v.id,
                v.workspace_id,
                v.wrong_variant,
                v.canonical_term,
                v.confidence,
                v.status,
                v.capture_id,
                c.title,
                v.block_id,
                v.start_ms,
                v.end_ms,
                v.context_sentence,
                v.candidates_json,
                v.created_at
         FROM harness_vocab v
         LEFT JOIN captures c ON c.id = v.capture_id
         WHERE v.workspace_id = ?1
           AND (?2 IS NULL OR v.status = ?2)
         ORDER BY v.created_at DESC, v.rowid DESC",
    )?;

    let rows = stmt.query_map(params![workspace_id, status_str], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, f64>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<String>>(7)?,
            r.get::<_, Option<String>>(8)?,
            r.get::<_, Option<i64>>(9)?,
            r.get::<_, Option<i64>>(10)?,
            r.get::<_, Option<String>>(11)?,
            r.get::<_, Option<String>>(12)?,
            r.get::<_, String>(13)?,
        ))
    })?;

    let mut out = Vec::new();
    for row_res in rows {
        let r = row_res?;
        let status = HarnessVocabStatus::from_str(&r.5)?;
        let candidates = parse_candidates_json(r.12.as_deref(), &r.3);
        out.push(HarnessVocabEntry {
            id: r.0,
            workspace_id: r.1,
            wrong_variant: r.2,
            canonical_term: r.3,
            confidence: r.4,
            status,
            capture_id: r.6,
            capture_title: r.7,
            block_id: r.8,
            start_ms: r.9,
            end_ms: r.10,
            context_sentence: r.11,
            candidates,
            created_at: r.13,
        });
    }
    Ok(out)
}

pub(crate) fn self_heal_workspace_in_conn(
    conn: &Connection,
    workspace_id: &str,
    vocab_id: Option<&str>,
    wrong_variant: &str,
    canonical_term: &str,
    now: DateTime<Utc>,
) -> VhResult<SelfHealReport> {
    let mut stmt = conn.prepare(
        "SELECT b.id, b.capture_id, b.start_ms, b.end_ms, b.text, b.words_json, b.healed_history_json
         FROM transcript_blocks b
         INNER JOIN captures c ON c.id = b.capture_id
         WHERE c.workspace_id = ?1
         ORDER BY c.recorded_at DESC, b.seq ASC",
    )?;
    let blocks: Vec<(
        String,
        String,
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
    )> = stmt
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
        .collect::<Result<Vec<_>, _>>()?;

    let healed_at = now.to_rfc3339();
    let mut healed_capture_set = HashSet::new();
    let mut healed_capture_ids = Vec::new();
    let mut healed_block_ids = Vec::new();
    let mut total_replacements = 0usize;

    for (blk_id, cap_id, start_ms, end_ms, prev_text, prev_words_json, prev_history_json) in blocks
    {
        let Some((next_text, count)) = replace_phrase_case_insensitive_with_boundaries(
            &prev_text,
            wrong_variant,
            canonical_term,
        ) else {
            continue;
        };

        // Preserve existing per-word timestamps if token count is 1:1; otherwise interpolate monotonically
        let prev_words =
            parse_or_interpolate_words(prev_words_json.as_deref(), &prev_text, start_ms, end_ms);
        let next_tokens: Vec<&str> = next_text.split_whitespace().collect();
        let next_words: Vec<WordAnchor> = if prev_words.len() == next_tokens.len() {
            prev_words
                .iter()
                .zip(next_tokens.iter())
                .map(|(pw, &nt)| WordAnchor {
                    text: nt.to_string(),
                    start_ms: pw.start_ms,
                    end_ms: pw.end_ms,
                })
                .collect()
        } else {
            interpolate_word_anchors(&next_text, start_ms, end_ms)
        };
        let next_words_json = serde_json::to_string(&next_words)?;

        let mut history = parse_healed_history(prev_history_json.as_deref());
        history.push(TranscriptHealRecord {
            heal_id: format!("heal-{}", Uuid::new_v4()),
            vocab_id: vocab_id.map(str::to_string),
            wrong_variant: wrong_variant.to_string(),
            canonical_term: canonical_term.to_string(),
            previous_text: prev_text,
            previous_words_json: prev_words_json,
            healed_at: healed_at.clone(),
            occurrences: count,
        });
        let next_history_json = serde_json::to_string(&history)?;

        conn.execute(
            "UPDATE transcript_blocks
             SET text = ?1, words_json = ?2, healed_history_json = ?3
             WHERE id = ?4",
            params![next_text, next_words_json, next_history_json, blk_id],
        )?;

        if healed_capture_set.insert(cap_id.clone()) {
            healed_capture_ids.push(cap_id);
        }
        healed_block_ids.push(blk_id);
        total_replacements += count;
    }

    for cap_id in &healed_capture_ids {
        rebuild_capture_fts(conn, cap_id)?;
    }

    Ok(SelfHealReport {
        workspace_id: workspace_id.to_string(),
        vocab_id: vocab_id.map(str::to_string),
        wrong_variant: wrong_variant.to_string(),
        canonical_term: canonical_term.to_string(),
        healed_capture_ids,
        healed_block_ids,
        total_replacements,
    })
}

pub(crate) fn active_workspace_vocab_terms_in_conn(
    conn: &Connection,
    workspace_id: &str,
) -> VhResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT canonical_term
         FROM harness_vocab
         WHERE workspace_id = ?1 AND status = 'active'
         ORDER BY confidence DESC, canonical_term ASC
         LIMIT 64",
    )?;
    let terms = stmt
        .query_map(params![workspace_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(terms)
}

impl VhService {
    pub fn list_memory_cards(&self, workspace_id: &str) -> VhResult<Vec<HarnessVocabEntry>> {
        let conn = self.lock_conn()?;
        list_vocab_entries_in_conn(&conn, workspace_id, Some(HarnessVocabStatus::PendingCard))
    }

    pub fn list_harness_vocab(&self, workspace_id: &str) -> VhResult<Vec<HarnessVocabEntry>> {
        let conn = self.lock_conn()?;
        let all = list_vocab_entries_in_conn(&conn, workspace_id, None)?;
        Ok(all
            .into_iter()
            .filter(|e| e.status != HarnessVocabStatus::PendingCard)
            .collect())
    }

    pub fn get_harness_memory_snapshot(
        &self,
        workspace_id: &str,
    ) -> VhResult<HarnessMemorySnapshot> {
        let (memory_cards, vocabulary, context) = {
            let conn = self.lock_conn()?;
            let cards = list_vocab_entries_in_conn(
                &conn,
                workspace_id,
                Some(HarnessVocabStatus::PendingCard),
            )?;
            let vocab: Vec<HarnessVocabEntry> = list_vocab_entries_in_conn(&conn, workspace_id, None)?
                .into_iter()
                .filter(|e| e.status != HarnessVocabStatus::PendingCard)
                .collect();
            let ctx = assemble_workspace_context_in_conn(&conn, workspace_id)?;
            (cards, vocab, ctx)
        };
        let telemetry = self.get_telemetry(workspace_id, None)?;

        Ok(HarnessMemorySnapshot {
            workspace_id: workspace_id.to_string(),
            memory_cards,
            vocabulary,
            context,
            telemetry,
        })
    }

    pub fn confirm_memory_card(
        &self,
        input: ConfirmMemoryCardInput,
        now: DateTime<Utc>,
    ) -> VhResult<ConfirmMemoryCardResult> {
        let (entry, heal_report, workspace_id) = {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction()?;

            let existing = load_vocab_entry_in_conn(&tx, &input.card_id)?;
            let final_canonical = input
                .canonical_term
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&existing.canonical_term)
                .to_string();

            tx.execute(
                "UPDATE harness_vocab
                 SET canonical_term = ?1, status = 'active', confidence = MAX(confidence, 0.96)
                 WHERE id = ?2",
                params![final_canonical, existing.id],
            )?;

            // Remove any duplicate pending_card rows for the same wrong_variant in this Workspace
            tx.execute(
                "DELETE FROM harness_vocab
                 WHERE workspace_id = ?1
                   AND id != ?2
                   AND status = 'pending_card'
                   AND LOWER(TRIM(wrong_variant)) = LOWER(TRIM(?3))",
                params![existing.workspace_id, existing.id, existing.wrong_variant],
            )?;

            let heal = if input.self_heal {
                Some(self_heal_workspace_in_conn(
                    &tx,
                    &existing.workspace_id,
                    Some(&existing.id),
                    &existing.wrong_variant,
                    &final_canonical,
                    now,
                )?)
            } else {
                None
            };

            let updated_entry = load_vocab_entry_in_conn(&tx, &existing.id)?;
            let ws_id = existing.workspace_id;
            tx.commit()?;
            (updated_entry, heal, ws_id)
        };

        let telemetry = self.get_telemetry(&workspace_id, None)?;
        Ok(ConfirmMemoryCardResult {
            entry,
            heal_report,
            telemetry,
        })
    }

    pub fn ignore_memory_card(&self, card_id: &str) -> VhResult<HarnessVocabEntry> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE harness_vocab SET status = 'ignored' WHERE id = ?1",
            params![card_id],
        )?;
        if updated == 0 {
            return Err(VhError::NotFound(format!(
                "Memory Card '{card_id}' not found"
            )));
        }
        load_vocab_entry_in_conn(&conn, card_id)
    }

    pub fn upsert_harness_vocab(
        &self,
        input: UpsertHarnessVocabInput,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessVocabEntry> {
        let wrong = input.wrong_variant.trim();
        let canonical = input.canonical_term.trim();
        if wrong.is_empty() || canonical.is_empty() {
            return Err(VhError::Validation(
                "Both spoken variant and canonical spelling are required".into(),
            ));
        }
        let status = input.status.unwrap_or(HarnessVocabStatus::Active);

        let conn = self.lock_conn()?;
        if let Some(ref existing_id) = input.id {
            let trimmed_id = existing_id.trim();
            if !trimmed_id.is_empty() {
                let updated = conn.execute(
                    "UPDATE harness_vocab
                     SET wrong_variant = ?1, canonical_term = ?2, status = ?3
                     WHERE id = ?4",
                    params![wrong, canonical, status.as_str(), trimmed_id],
                )?;
                if updated > 0 {
                    return load_vocab_entry_in_conn(&conn, trimmed_id);
                }
            }
        }

        // Check if an entry for the same wrong_variant already exists in this Workspace
        let existing_for_wrong: Option<String> = conn
            .query_row(
                "SELECT id FROM harness_vocab
                 WHERE workspace_id = ?1 AND LOWER(TRIM(wrong_variant)) = LOWER(?2)
                 LIMIT 1",
                params![input.workspace_id, wrong],
                |r| r.get(0),
            )
            .optional()?;

        if let Some(existing_id) = existing_for_wrong {
            conn.execute(
                "UPDATE harness_vocab
                 SET wrong_variant = ?1, canonical_term = ?2, status = ?3, confidence = 0.98
                 WHERE id = ?4",
                params![wrong, canonical, status.as_str(), existing_id],
            )?;
            return load_vocab_entry_in_conn(&conn, &existing_id);
        }

        let id = format!("voc-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();
        let cands_json = serde_json::to_string(&vec![canonical.to_string()])?;
        conn.execute(
            "INSERT INTO harness_vocab
                (id, workspace_id, wrong_variant, canonical_term, confidence, status, candidates_json, created_at)
             VALUES (?1, ?2, ?3, ?4, 0.98, ?5, ?6, ?7)",
            params![
                id,
                input.workspace_id,
                wrong,
                canonical,
                status.as_str(),
                cands_json,
                created_at
            ],
        )?;

        load_vocab_entry_in_conn(&conn, &id)
    }

    pub fn delete_harness_vocab(&self, vocab_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM harness_vocab WHERE id = ?1", params![vocab_id])?;
        if deleted == 0 {
            return Err(VhError::NotFound(format!(
                "Harness Memory entry '{vocab_id}' not found"
            )));
        }
        Ok(())
    }

    pub fn self_heal_workspace_vocab(
        &self,
        vocab_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<SelfHealReport> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let entry = load_vocab_entry_in_conn(&tx, vocab_id)?;
        let report = self_heal_workspace_in_conn(
            &tx,
            &entry.workspace_id,
            Some(&entry.id),
            &entry.wrong_variant,
            &entry.canonical_term,
            now,
        )?;
        tx.commit()?;
        Ok(report)
    }

    pub fn revert_transcript_block_heal(
        &self,
        block_id: &str,
        heal_id: Option<&str>,
    ) -> VhResult<TranscriptBlock> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let (capture_id, start_ms, end_ms, history_raw): (String, i64, i64, Option<String>) = tx
            .query_row(
                "SELECT capture_id, start_ms, end_ms, healed_history_json
                 FROM transcript_blocks WHERE id = ?1",
                params![block_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Block '{block_id}' not found")))?;

        let mut history = parse_healed_history(history_raw.as_deref());
        if history.is_empty() {
            return Err(VhError::Validation(
                "Transcript block has no self-heal history to revert".into(),
            ));
        }

        let revert_idx = match heal_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(wanted_id) => history
                .iter()
                .position(|h| h.heal_id == wanted_id)
                .ok_or_else(|| {
                    VhError::NotFound(format!(
                        "Heal record '{wanted_id}' not found on block '{block_id}'"
                    ))
                })?,
            None => history.len() - 1,
        };

        let target_record = history[revert_idx].clone();
        history.truncate(revert_idx);

        let restored_text = target_record.previous_text;
        let restored_words_json = match target_record.previous_words_json {
            Some(raw) if !raw.trim().is_empty() => raw,
            _ => {
                let words = interpolate_word_anchors(&restored_text, start_ms, end_ms);
                serde_json::to_string(&words)?
            }
        };

        let next_history_json = if history.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&history)?)
        };

        tx.execute(
            "UPDATE transcript_blocks
             SET text = ?1, words_json = ?2, healed_history_json = ?3
             WHERE id = ?4",
            params![restored_text, restored_words_json, next_history_json, block_id],
        )?;

        rebuild_capture_fts(&tx, &capture_id)?;
        let updated_blk = load_transcript_block_in_conn(&tx, block_id)?;
        tx.commit()?;
        self.clear_block_edit_burst(block_id);

        Ok(updated_blk)
    }
}
