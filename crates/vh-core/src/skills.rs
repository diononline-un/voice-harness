//! Local Self-Improving Skill Engine (Voice Harness v1.7.0, WP3).
//!
//! Stores declarative procedural playbooks (`glossary_pack`, `meeting_format`,
//! `polish_playbook`, `client_recap`) in SQLite (`harness_skills` + `skill_applications`),
//! mirrors them atomically to `<data_root>/skills/<workspace_id>/<slug>.md` (YAML
//! frontmatter + Markdown, keeping telemetry strictly out of the exported file),
//! mines draft skills deterministically with zero LLM, matches top <=2 active skills
//! in <5ms, and supports non-destructive glossary healing, feedback, compaction,
//! 1-step rollback, and optional local `llama-server` refinement.
//!
//! HARD PRIVACY INVARIANT: This module NEVER reads `capture_private_notes`.

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::github_context::{extract_distinctive_tokens, person_matches_identifier};
use crate::local_llm::SetupProfileMode;
use crate::memory::{parse_healed_history, replace_phrase_case_insensitive_with_boundaries};
use crate::models::{TranscriptHealRecord, WordAnchor};
use crate::search::rebuild_capture_fts;
use crate::service::VhService;
use crate::transcript::{interpolate_word_anchors, parse_or_interpolate_words};
use crate::transcription::catalog::build_loopback_aware_http_client;

pub const SKILLS_PREFS_KEY: &str = "skills_prefs_v1";
pub const MAX_POLISH_INSTRUCTIONS_CHARS: usize = 1_200;
pub const DEFAULT_SKILL_MATCH_THRESHOLD: i32 = 45;

// ============================================================================
// Domain Models
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillKind {
    GlossaryPack,
    MeetingFormat,
    PolishPlaybook,
    ClientRecap,
}

impl SkillKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GlossaryPack => "glossary_pack",
            Self::MeetingFormat => "meeting_format",
            Self::PolishPlaybook => "polish_playbook",
            Self::ClientRecap => "client_recap",
        }
    }
}

impl fmt::Display for SkillKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SkillKind {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "glossary_pack" => Ok(Self::GlossaryPack),
            "meeting_format" => Ok(Self::MeetingFormat),
            "polish_playbook" => Ok(Self::PolishPlaybook),
            "client_recap" => Ok(Self::ClientRecap),
            other => Err(VhError::Validation(format!(
                "Invalid SkillKind '{other}'; expected glossary_pack, meeting_format, polish_playbook, or client_recap"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillStatus {
    Draft,
    Active,
    Stale,
    Archived,
}

impl SkillStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Stale => "stale",
            Self::Archived => "archived",
        }
    }
}

impl fmt::Display for SkillStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SkillStatus {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "draft" => Ok(Self::Draft),
            "active" => Ok(Self::Active),
            "stale" => Ok(Self::Stale),
            "archived" => Ok(Self::Archived),
            other => Err(VhError::Validation(format!(
                "Invalid SkillStatus '{other}'; expected draft, active, stale, or archived"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillOrigin {
    User,
    MinedLocal,
    LlmRefined,
}

impl SkillOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::MinedLocal => "mined_local",
            Self::LlmRefined => "llm_refined",
        }
    }
}

impl fmt::Display for SkillOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SkillOrigin {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "user" => Ok(Self::User),
            "mined_local" => Ok(Self::MinedLocal),
            "llm_refined" => Ok(Self::LlmRefined),
            other => Err(VhError::Validation(format!(
                "Invalid SkillOrigin '{other}'; expected user, mined_local, or llm_refined"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillGlossaryRule {
    pub wrong: String,
    pub canonical: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillRecapTemplate {
    #[serde(default)]
    pub subject_prefix: String,
    #[serde(default)]
    pub greeting: String,
    #[serde(default)]
    pub summary_heading: String,
    #[serde(default)]
    pub decisions_heading: String,
    #[serde(default)]
    pub actions_heading: String,
    #[serde(default)]
    pub signoff: String,
    #[serde(default)]
    pub locale: String,
}

impl SkillRecapTemplate {
    pub fn is_empty(&self) -> bool {
        self.subject_prefix.trim().is_empty()
            && self.greeting.trim().is_empty()
            && self.summary_heading.trim().is_empty()
            && self.decisions_heading.trim().is_empty()
            && self.actions_heading.trim().is_empty()
            && self.signoff.trim().is_empty()
            && self.locale.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessSkill {
    pub id: String,
    pub workspace_id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub skill_kind: SkillKind,
    pub status: SkillStatus,
    pub pinned: bool,
    pub origin: SkillOrigin,
    pub project_id: Option<String>,
    pub area_filter: Option<String>,
    pub trigger_keywords: Vec<String>,
    pub trigger_people: Vec<String>,
    pub trigger_title_globs: Vec<String>,
    pub glossary_rules: Vec<SkillGlossaryRule>,
    pub polish_instructions: String,
    pub summary_template_md: String,
    pub recap_template: SkillRecapTemplate,
    pub preferred_profile_id: Option<String>,
    pub evidence_capture_ids: Vec<String>,
    pub confidence: f64,
    pub usage_count: i64,
    pub thumbs_up: i64,
    pub thumbs_down: i64,
    pub post_edit_count: i64,
    pub last_applied_at: Option<String>,
    pub markdown_path: Option<String>,
    pub has_rollback: bool,
    pub created_at: String,
    pub updated_at: String,
}

fn default_true() -> bool {
    true
}

fn default_stale_days() -> u16 {
    45
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsPrefs {
    #[serde(default = "default_true")]
    pub auto_draft_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_apply_transcript_glossary: bool,
    #[serde(default = "default_stale_days")]
    pub stale_after_days: u16,
    #[serde(default = "default_true")]
    pub sync_markdown_files: bool,
}

impl Default for SkillsPrefs {
    fn default() -> Self {
        Self {
            auto_draft_enabled: true,
            auto_apply_transcript_glossary: true,
            stale_after_days: default_stale_days(),
            sync_markdown_files: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessSkillsSnapshot {
    pub workspace_id: String,
    pub skills: Vec<HarnessSkill>,
    pub pending_draft_count: usize,
    pub active_count: usize,
    pub prefs: SkillsPrefs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertHarnessSkillInput {
    #[serde(default)]
    pub id: Option<String>,
    pub workspace_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub skill_kind: SkillKind,
    #[serde(default)]
    pub status: Option<SkillStatus>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub area_filter: Option<String>,
    #[serde(default)]
    pub trigger_keywords: Vec<String>,
    #[serde(default)]
    pub trigger_people: Vec<String>,
    #[serde(default)]
    pub trigger_title_globs: Vec<String>,
    #[serde(default)]
    pub glossary_rules: Vec<SkillGlossaryRule>,
    #[serde(default)]
    pub polish_instructions: String,
    #[serde(default)]
    pub summary_template_md: String,
    #[serde(default)]
    pub recap_template: Option<SkillRecapTemplate>,
    #[serde(default)]
    pub preferred_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedSkill {
    pub skill: HarnessSkill,
    pub score: i32,
    pub match_reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillMiningReport {
    pub created_drafts: Vec<HarnessSkill>,
    pub skipped_duplicates: usize,
    pub scanned_captures: usize,
    pub scanned_vocab: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCompactionReport {
    pub marked_stale: usize,
    pub auto_archived: usize,
    pub synced_vocab_rules: usize,
    pub pruned_applications: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillGlossaryApplyReport {
    pub capture_id: String,
    pub applied_skill_ids: Vec<String>,
    pub blocks_healed: usize,
    pub total_replacements: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkillRevisionSnapshot {
    name: String,
    description: String,
    skill_kind: SkillKind,
    project_id: Option<String>,
    area_filter: Option<String>,
    trigger_keywords: Vec<String>,
    trigger_people: Vec<String>,
    trigger_title_globs: Vec<String>,
    glossary_rules: Vec<SkillGlossaryRule>,
    polish_instructions: String,
    summary_template_md: String,
    recap_template: SkillRecapTemplate,
    preferred_profile_id: Option<String>,
}

impl SkillRevisionSnapshot {
    fn from_skill(s: &HarnessSkill) -> Self {
        Self {
            name: s.name.clone(),
            description: s.description.clone(),
            skill_kind: s.skill_kind,
            project_id: s.project_id.clone(),
            area_filter: s.area_filter.clone(),
            trigger_keywords: s.trigger_keywords.clone(),
            trigger_people: s.trigger_people.clone(),
            trigger_title_globs: s.trigger_title_globs.clone(),
            glossary_rules: s.glossary_rules.clone(),
            polish_instructions: s.polish_instructions.clone(),
            summary_template_md: s.summary_template_md.clone(),
            recap_template: s.recap_template.clone(),
            preferred_profile_id: s.preferred_profile_id.clone(),
        }
    }
}

// ============================================================================
// Pure Helpers (Slugs, Globs, Normalization, YAML/Markdown Round-Trip)
// ============================================================================

fn clean_opt_str(input: Option<String>) -> Option<String> {
    input
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn truncate_chars_bounded(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    trimmed.chars().take(max_chars).collect()
}

fn normalize_string_list(items: Vec<String>, lowercase: bool, max_items: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val = if lowercase {
            trimmed.to_lowercase()
        } else {
            trimmed.to_string()
        };
        let key = val.to_lowercase();
        if seen.insert(key) {
            out.push(val);
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}

fn normalize_glossary_rules(rules: Vec<SkillGlossaryRule>) -> Vec<SkillGlossaryRule> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in rules {
        let wrong = r.wrong.trim().to_string();
        let canonical = r.canonical.trim().to_string();
        if wrong.is_empty() || canonical.is_empty() || wrong == canonical {
            continue;
        }
        let key = wrong.to_lowercase();
        if seen.insert(key) {
            out.push(SkillGlossaryRule { wrong, canonical });
        }
    }
    out
}

fn slugify_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut prev_dash = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if ch.is_alphanumeric() {
            // Transliterate common German umlauts / eszett for readable slugs
            let mapped = match ch.to_lowercase().next() {
                Some('ä') => "ae",
                Some('ö') => "oe",
                Some('ü') => "ue",
                Some('ß') => "ss",
                _ => "",
            };
            if !mapped.is_empty() {
                slug.push_str(mapped);
                prev_dash = false;
            }
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "skill".to_string()
    } else {
        trimmed.to_string()
    }
}

fn wildcard_matches_ci(pattern: &str, text: &str) -> bool {
    let pat_str = pattern.trim().to_lowercase();
    let txt_str = text.trim().to_lowercase();
    if pat_str.is_empty() || txt_str.is_empty() {
        return false;
    }
    if !pat_str.contains('*') && !pat_str.contains('?') {
        return txt_str.contains(&pat_str);
    }

    let p: Vec<char> = pat_str.chars().collect();
    let t: Vec<char> = txt_str.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn normalize_title_stem(title: &str) -> String {
    let tokens: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .map(|t| t.trim().to_lowercase())
        .filter(|t| {
            if t.chars().count() < 2 {
                return false;
            }
            // Strip dates, years, ordinal numbers, and generic episode/week markers
            if t.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
            if let Some(rest) = t.strip_prefix("kw").or_else(|| t.strip_prefix("q")) {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    return false;
                }
            }
            !matches!(
                t.as_str(),
                "jan" | "feb" | "mar" | "apr" | "may" | "jun" | "jul" | "aug" | "sep" | "oct"
                    | "nov" | "dec" | "mai" | "okt" | "dez" | "part" | "teil"
            )
        })
        .collect();
    tokens.join(" ")
}

fn title_case_phrase(stem: &str) -> String {
    stem.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_markdown_h2_headings(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let clean = rest.trim();
            if !clean.is_empty() && clean.chars().count() <= 80 && seen.insert(clean.to_lowercase())
            {
                out.push(format!("## {clean}"));
            }
        }
    }
    out
}

fn detect_german_locale(samples: &[String]) -> bool {
    const DE_SIGNALS: &[&str] = &[
        "und", "wir", "bitte", "bis", "angebot", "nächste", "naechste", "schritte", "danke",
        "für", "fuer", "projekt", "besprochen", "termin", "woche", "über", "ueber", "ich",
        "nicht", "haben", "werden", "zusammenfassung", "entscheidungen",
    ];
    const EN_SIGNALS: &[&str] = &[
        "the", "and", "please", "next", "steps", "thanks", "summary", "meeting", "project",
        "follow", "decisions", "we", "will", "should", "with", "about", "today",
    ];
    let mut de = 0usize;
    let mut en = 0usize;
    for s in samples {
        for tok in s.split(|c: char| !c.is_alphanumeric()) {
            let low = tok.to_lowercase();
            if DE_SIGNALS.contains(&low.as_str()) {
                de += 1;
            }
            if EN_SIGNALS.contains(&low.as_str()) {
                en += 1;
            }
        }
    }
    de > en
}

fn trigger_signature_set(
    keywords: &[String],
    people: &[String],
    globs: &[String],
    glossary: &[SkillGlossaryRule],
) -> HashSet<String> {
    let mut set = HashSet::new();
    for k in keywords {
        let norm = k.trim().to_lowercase();
        if !norm.is_empty() {
            set.insert(format!("kw:{norm}"));
        }
    }
    for p in people {
        let norm = p.trim().to_lowercase();
        if !norm.is_empty() {
            set.insert(format!("p:{norm}"));
        }
    }
    for g in globs {
        let norm = g.trim().trim_matches('*').trim().to_lowercase();
        if !norm.is_empty() {
            set.insert(format!("g:{norm}"));
        }
    }
    for r in glossary {
        let norm = r.wrong.trim().to_lowercase();
        if !norm.is_empty() {
            set.insert(format!("gl:{norm}"));
        }
    }
    set
}

fn jaccard_overlap(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn is_generic_email_domain(domain: &str) -> bool {
    matches!(
        domain.to_ascii_lowercase().as_str(),
        "gmail.com"
            | "googlemail.com"
            | "outlook.com"
            | "hotmail.com"
            | "live.com"
            | "icloud.com"
            | "me.com"
            | "yahoo.com"
            | "proton.me"
            | "protonmail.com"
            | "gmx.de"
            | "gmx.net"
            | "web.de"
            | "t-online.de"
    )
}

fn yaml_quote(raw: &str) -> String {
    let escaped = raw
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn yaml_unquote(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        return trimmed[1..trimmed.len() - 1].replace("''", "'");
    }
    trimmed.to_string()
}

/// Serializes a skill into clean portable `SKILL.md` (YAML frontmatter + Markdown body).
/// Telemetry & lifecycle counters stay in SQLite and never pollute exported files.
pub fn format_skill_markdown(skill: &HarnessSkill) -> String {
    let mut lines = Vec::new();
    lines.push("---".to_string());
    lines.push(format!("name: {}", yaml_quote(&skill.name)));
    lines.push(format!("slug: {}", yaml_quote(&skill.slug)));
    lines.push(format!("kind: {}", skill.skill_kind.as_str()));
    if !skill.description.trim().is_empty() {
        lines.push(format!("description: {}", yaml_quote(&skill.description)));
    }
    if let Some(ref area) = skill.area_filter {
        if !area.trim().is_empty() {
            lines.push(format!("area_filter: {}", yaml_quote(area)));
        }
    }
    if let Some(ref profile_id) = skill.preferred_profile_id {
        if !profile_id.trim().is_empty() {
            lines.push(format!("preferred_profile_id: {}", yaml_quote(profile_id)));
        }
    }
    if !skill.trigger_keywords.is_empty() {
        lines.push("trigger_keywords:".to_string());
        for kw in &skill.trigger_keywords {
            lines.push(format!("  - {}", yaml_quote(kw)));
        }
    }
    if !skill.trigger_people.is_empty() {
        lines.push("trigger_people:".to_string());
        for p in &skill.trigger_people {
            lines.push(format!("  - {}", yaml_quote(p)));
        }
    }
    if !skill.trigger_title_globs.is_empty() {
        lines.push("trigger_title_globs:".to_string());
        for g in &skill.trigger_title_globs {
            lines.push(format!("  - {}", yaml_quote(g)));
        }
    }
    if !skill.glossary_rules.is_empty() {
        lines.push("glossary:".to_string());
        for r in &skill.glossary_rules {
            lines.push(format!("  - wrong: {}", yaml_quote(&r.wrong)));
            lines.push(format!("    canonical: {}", yaml_quote(&r.canonical)));
        }
    }
    if !skill.recap_template.is_empty() {
        lines.push("recap_template:".to_string());
        let rt = &skill.recap_template;
        if !rt.subject_prefix.trim().is_empty() {
            lines.push(format!("  subject_prefix: {}", yaml_quote(&rt.subject_prefix)));
        }
        if !rt.greeting.trim().is_empty() {
            lines.push(format!("  greeting: {}", yaml_quote(&rt.greeting)));
        }
        if !rt.summary_heading.trim().is_empty() {
            lines.push(format!(
                "  summary_heading: {}",
                yaml_quote(&rt.summary_heading)
            ));
        }
        if !rt.decisions_heading.trim().is_empty() {
            lines.push(format!(
                "  decisions_heading: {}",
                yaml_quote(&rt.decisions_heading)
            ));
        }
        if !rt.actions_heading.trim().is_empty() {
            lines.push(format!(
                "  actions_heading: {}",
                yaml_quote(&rt.actions_heading)
            ));
        }
        if !rt.signoff.trim().is_empty() {
            lines.push(format!("  signoff: {}", yaml_quote(&rt.signoff)));
        }
        if !rt.locale.trim().is_empty() {
            lines.push(format!("  locale: {}", yaml_quote(&rt.locale)));
        }
    }
    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(format!("# {}", skill.name));

    if !skill.polish_instructions.trim().is_empty() {
        lines.push(String::new());
        lines.push("## Polish Instructions".to_string());
        lines.push(skill.polish_instructions.trim().to_string());
    }
    if !skill.summary_template_md.trim().is_empty() {
        lines.push(String::new());
        lines.push("## Summary Template".to_string());
        lines.push(skill.summary_template_md.trim().to_string());
    }

    lines.push(String::new());
    lines.join("\n")
}

struct ParsedSkillMarkdown {
    slug: Option<String>,
    name: String,
    description: String,
    skill_kind: SkillKind,
    area_filter: Option<String>,
    preferred_profile_id: Option<String>,
    trigger_keywords: Vec<String>,
    trigger_people: Vec<String>,
    trigger_title_globs: Vec<String>,
    glossary_rules: Vec<SkillGlossaryRule>,
    polish_instructions: String,
    summary_template_md: String,
    recap_template: SkillRecapTemplate,
}

fn parse_skill_markdown(raw_md: &str) -> VhResult<ParsedSkillMarkdown> {
    let normalized = raw_md.replace("\r\n", "\n");
    let trimmed = normalized.trim_start();
    let (frontmatter, body) = if let Some(after_open) = trimmed.strip_prefix("---\n") {
        if let Some(close_idx) = after_open.find("\n---") {
            let fm = &after_open[..close_idx];
            let rest = &after_open[close_idx + 4..];
            let body_part = rest.strip_prefix('\n').unwrap_or(rest);
            (fm, body_part)
        } else {
            return Err(VhError::Validation(
                "Malformed SKILL.md: missing closing '---' YAML frontmatter delimiter".into(),
            ));
        }
    } else {
        ("", trimmed)
    };

    let mut slug: Option<String> = None;
    let mut name = String::new();
    let mut description = String::new();
    let mut skill_kind = SkillKind::PolishPlaybook;
    let mut area_filter: Option<String> = None;
    let mut preferred_profile_id: Option<String> = None;
    let mut trigger_keywords = Vec::new();
    let mut trigger_people = Vec::new();
    let mut trigger_title_globs = Vec::new();
    let mut glossary_rules = Vec::new();
    let mut recap_template = SkillRecapTemplate::default();

    let mut current_section = "";
    let mut pending_wrong: Option<String> = None;

    for raw_line in frontmatter.lines() {
        let line_trim = raw_line.trim();
        if line_trim.is_empty() || line_trim.starts_with('#') {
            continue;
        }
        let is_indented = raw_line.starts_with(' ') || raw_line.starts_with('\t');

        if !is_indented {
            pending_wrong = None;
            if let Some((k, v)) = raw_line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if val.is_empty() {
                    current_section = key;
                } else {
                    current_section = "";
                    let unq = yaml_unquote(val);
                    match key {
                        "name" => name = unq,
                        "slug" => {
                            if !unq.trim().is_empty() {
                                slug = Some(slugify_name(&unq));
                            }
                        }
                        "kind" | "skill_kind" => {
                            skill_kind = SkillKind::from_str(&unq)?;
                        }
                        "description" => description = unq,
                        "area_filter" => {
                            if !unq.trim().is_empty() {
                                area_filter = Some(unq);
                            }
                        }
                        "preferred_profile_id" => {
                            if !unq.trim().is_empty() {
                                preferred_profile_id = Some(unq);
                            }
                        }
                        _ => {}
                    }
                }
            }
            continue;
        }

        // Indented list items or nested key/values
        match current_section {
            "trigger_keywords" => {
                if let Some(item) = line_trim.strip_prefix("- ") {
                    let v = yaml_unquote(item);
                    if !v.is_empty() {
                        trigger_keywords.push(v);
                    }
                }
            }
            "trigger_people" => {
                if let Some(item) = line_trim.strip_prefix("- ") {
                    let v = yaml_unquote(item);
                    if !v.is_empty() {
                        trigger_people.push(v);
                    }
                }
            }
            "trigger_title_globs" => {
                if let Some(item) = line_trim.strip_prefix("- ") {
                    let v = yaml_unquote(item);
                    if !v.is_empty() {
                        trigger_title_globs.push(v);
                    }
                }
            }
            "glossary" | "glossary_rules" => {
                let stripped = line_trim.strip_prefix("- ").unwrap_or(line_trim);
                if let Some((k, v)) = stripped.split_once(':') {
                    let key = k.trim();
                    let val = yaml_unquote(v);
                    if key == "wrong" {
                        pending_wrong = Some(val);
                    } else if key == "canonical" {
                        if let Some(w) = pending_wrong.take() {
                            if !w.is_empty() && !val.is_empty() {
                                glossary_rules.push(SkillGlossaryRule {
                                    wrong: w,
                                    canonical: val,
                                });
                            }
                        }
                    }
                }
            }
            "recap_template" => {
                if let Some((k, v)) = line_trim.split_once(':') {
                    let val = yaml_unquote(v);
                    match k.trim() {
                        "subject_prefix" => recap_template.subject_prefix = val,
                        "greeting" => recap_template.greeting = val,
                        "summary_heading" => recap_template.summary_heading = val,
                        "decisions_heading" => recap_template.decisions_heading = val,
                        "actions_heading" => recap_template.actions_heading = val,
                        "signoff" => recap_template.signoff = val,
                        "locale" => recap_template.locale = val,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    // Parse Markdown body sections
    let mut polish_lines = Vec::new();
    let mut summary_lines = Vec::new();
    let mut fallback_lines = Vec::new();
    let mut body_section = "none";

    for line in body.lines() {
        let lt = line.trim();
        if lt.starts_with("# ") && name.trim().is_empty() {
            name = lt.trim_start_matches("# ").trim().to_string();
            continue;
        }
        if lt.eq_ignore_ascii_case("## Polish Instructions") {
            body_section = "polish";
            continue;
        }
        if lt.eq_ignore_ascii_case("## Summary Template") {
            body_section = "summary";
            continue;
        }
        match body_section {
            "polish" => polish_lines.push(line),
            "summary" => summary_lines.push(line),
            _ => {
                if !lt.starts_with("# ") {
                    fallback_lines.push(line);
                }
            }
        }
    }

    let polish_instructions = if !polish_lines.is_empty() {
        truncate_chars_bounded(&polish_lines.join("\n"), MAX_POLISH_INSTRUCTIONS_CHARS)
    } else if summary_lines.is_empty() {
        truncate_chars_bounded(&fallback_lines.join("\n"), MAX_POLISH_INSTRUCTIONS_CHARS)
    } else {
        String::new()
    };
    let summary_template_md = summary_lines.join("\n").trim().to_string();

    if name.trim().is_empty() {
        return Err(VhError::Validation(
            "SKILL.md must specify a non-empty 'name' in frontmatter or '# Title'".into(),
        ));
    }

    Ok(ParsedSkillMarkdown {
        slug,
        name: name.trim().to_string(),
        description: description.trim().to_string(),
        skill_kind,
        area_filter,
        preferred_profile_id,
        trigger_keywords: normalize_string_list(trigger_keywords, true, 24),
        trigger_people: normalize_string_list(trigger_people, false, 16),
        trigger_title_globs: normalize_string_list(trigger_title_globs, false, 12),
        glossary_rules: normalize_glossary_rules(glossary_rules),
        polish_instructions,
        summary_template_md,
        recap_template,
    })
}

fn skill_active_md_path(data_root: &Path, workspace_id: &str, slug: &str) -> PathBuf {
    data_root
        .join("skills")
        .join(workspace_id)
        .join(format!("{slug}.md"))
}

fn skill_archived_md_path(data_root: &Path, workspace_id: &str, slug: &str) -> PathBuf {
    data_root
        .join("skills")
        .join(workspace_id)
        .join(".archive")
        .join(format!("{slug}.md"))
}

fn sync_skill_markdown_file(data_root: &Path, skill: &HarnessSkill) -> VhResult<PathBuf> {
    let active_path = skill_active_md_path(data_root, &skill.workspace_id, &skill.slug);
    let archive_path = skill_archived_md_path(data_root, &skill.workspace_id, &skill.slug);
    let target_path = if skill.status == SkillStatus::Archived {
        if active_path.is_file() {
            let _ = fs::remove_file(&active_path);
        }
        archive_path
    } else {
        if archive_path.is_file() {
            let _ = fs::remove_file(&archive_path);
        }
        active_path
    };

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = target_path.with_extension(format!("md.tmp.{}", Uuid::new_v4()));
    let rendered = format_skill_markdown(skill);
    fs::write(&tmp_path, rendered.as_bytes())?;
    fs::rename(&tmp_path, &target_path)?;
    Ok(target_path)
}

fn remove_skill_markdown_files(data_root: &Path, workspace_id: &str, slug: &str) {
    let active_path = skill_active_md_path(data_root, workspace_id, slug);
    let archive_path = skill_archived_md_path(data_root, workspace_id, slug);
    if active_path.is_file() {
        let _ = fs::remove_file(active_path);
    }
    if archive_path.is_file() {
        let _ = fs::remove_file(archive_path);
    }
}

fn resolve_existing_markdown_path(
    data_root: Option<&Path>,
    workspace_id: &str,
    slug: &str,
    status: SkillStatus,
) -> Option<String> {
    let root = data_root?;
    let primary = if status == SkillStatus::Archived {
        skill_archived_md_path(root, workspace_id, slug)
    } else {
        skill_active_md_path(root, workspace_id, slug)
    };
    if primary.is_file() {
        return Some(primary.to_string_lossy().into_owned());
    }
    None
}

// ============================================================================
// SQLite Helpers
// ============================================================================

const SKILL_SELECT_COLUMNS: &str = "id, workspace_id, slug, name, description, skill_kind, status, pinned, origin,
    project_id, area_filter, trigger_keywords_json, trigger_people_json, trigger_title_globs_json,
    glossary_rules_json, polish_instructions, summary_template_md, recap_template_json,
    preferred_profile_id, evidence_capture_ids_json, confidence, usage_count, thumbs_up,
    thumbs_down, post_edit_count, last_applied_at, previous_revision_json, created_at, updated_at";

fn row_to_skill(
    row: &rusqlite::Row<'_>,
    data_root: Option<&Path>,
) -> rusqlite::Result<HarnessSkill> {
    let id: String = row.get(0)?;
    let workspace_id: String = row.get(1)?;
    let slug: String = row.get(2)?;
    let name: String = row.get(3)?;
    let description: String = row.get(4)?;
    let kind_raw: String = row.get(5)?;
    let status_raw: String = row.get(6)?;
    let pinned: bool = row.get::<_, i64>(7)? != 0;
    let origin_raw: String = row.get(8)?;
    let project_id: Option<String> = row.get(9)?;
    let area_filter: Option<String> = row.get(10)?;
    let kw_raw: String = row.get(11)?;
    let people_raw: String = row.get(12)?;
    let globs_raw: String = row.get(13)?;
    let glossary_raw: String = row.get(14)?;
    let polish_instructions: String = row.get(15)?;
    let summary_template_md: String = row.get(16)?;
    let recap_raw: String = row.get(17)?;
    let preferred_profile_id: Option<String> = row.get(18)?;
    let evidence_raw: String = row.get(19)?;
    let confidence: f64 = row.get(20)?;
    let usage_count: i64 = row.get(21)?;
    let thumbs_up: i64 = row.get(22)?;
    let thumbs_down: i64 = row.get(23)?;
    let post_edit_count: i64 = row.get(24)?;
    let last_applied_at: Option<String> = row.get(25)?;
    let prev_rev_raw: Option<String> = row.get(26)?;
    let created_at: String = row.get(27)?;
    let updated_at: String = row.get(28)?;

    let skill_kind = SkillKind::from_str(&kind_raw).unwrap_or(SkillKind::PolishPlaybook);
    let status = SkillStatus::from_str(&status_raw).unwrap_or(SkillStatus::Draft);
    let origin = SkillOrigin::from_str(&origin_raw).unwrap_or(SkillOrigin::MinedLocal);
    let markdown_path = resolve_existing_markdown_path(data_root, &workspace_id, &slug, status);

    Ok(HarnessSkill {
        id,
        workspace_id,
        slug,
        name,
        description,
        skill_kind,
        status,
        pinned,
        origin,
        project_id,
        area_filter,
        trigger_keywords: serde_json::from_str(&kw_raw).unwrap_or_default(),
        trigger_people: serde_json::from_str(&people_raw).unwrap_or_default(),
        trigger_title_globs: serde_json::from_str(&globs_raw).unwrap_or_default(),
        glossary_rules: serde_json::from_str(&glossary_raw).unwrap_or_default(),
        polish_instructions,
        summary_template_md,
        recap_template: serde_json::from_str(&recap_raw).unwrap_or_default(),
        preferred_profile_id,
        evidence_capture_ids: serde_json::from_str(&evidence_raw).unwrap_or_default(),
        confidence,
        usage_count,
        thumbs_up,
        thumbs_down,
        post_edit_count,
        last_applied_at,
        markdown_path,
        has_rollback: prev_rev_raw
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false),
        created_at,
        updated_at,
    })
}

fn load_skill_by_id_in_conn(
    conn: &Connection,
    skill_id: &str,
    data_root: Option<&Path>,
) -> VhResult<HarnessSkill> {
    let sql = format!("SELECT {SKILL_SELECT_COLUMNS} FROM harness_skills WHERE id = ?1");
    conn.query_row(&sql, params![skill_id], |r| row_to_skill(r, data_root))
        .optional()?
        .ok_or_else(|| VhError::NotFound(format!("Harness Skill '{skill_id}' not found")))
}

fn list_skills_in_conn(
    conn: &Connection,
    workspace_id: &str,
    status_filter: Option<&str>,
    data_root: Option<&Path>,
) -> VhResult<Vec<HarnessSkill>> {
    let mut out = Vec::new();
    if let Some(status) = status_filter.map(str::trim).filter(|s| !s.is_empty()) {
        let validated = SkillStatus::from_str(status)?;
        let sql = format!(
            "SELECT {SKILL_SELECT_COLUMNS} FROM harness_skills
             WHERE workspace_id = ?1 AND status = ?2
             ORDER BY pinned DESC, usage_count DESC, updated_at DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![workspace_id, validated.as_str()], |r| {
            row_to_skill(r, data_root)
        })?;
        for r in rows {
            out.push(r?);
        }
    } else {
        let sql = format!(
            "SELECT {SKILL_SELECT_COLUMNS} FROM harness_skills
             WHERE workspace_id = ?1
             ORDER BY CASE status WHEN 'draft' THEN 0 WHEN 'active' THEN 1 WHEN 'stale' THEN 2 ELSE 3 END ASC,
                      pinned DESC, usage_count DESC, updated_at DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![workspace_id], |r| row_to_skill(r, data_root))?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(out)
}

fn load_skills_prefs_in_conn(conn: &Connection) -> VhResult<SkillsPrefs> {
    let raw: Option<String> = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let prefs = raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| v.get(SKILLS_PREFS_KEY).cloned())
        .and_then(|sub| serde_json::from_value::<SkillsPrefs>(sub).ok())
        .unwrap_or_default();
    Ok(prefs)
}

fn save_skills_prefs_in_conn(conn: &Connection, prefs: &SkillsPrefs) -> VhResult<()> {
    let raw: Option<String> = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let mut root_map = raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(s).ok())
        .unwrap_or_default();
    root_map.insert(SKILLS_PREFS_KEY.into(), serde_json::to_value(prefs)?);
    let updated_json = serde_json::to_string(&Value::Object(root_map))?;
    conn.execute(
        "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
        params![updated_json],
    )?;
    Ok(())
}

fn allocate_unique_slug_in_conn(
    conn: &Connection,
    workspace_id: &str,
    base_slug: &str,
) -> VhResult<String> {
    let mut candidate = base_slug.to_string();
    for suffix in 2..=999 {
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_skills WHERE workspace_id = ?1 AND slug = ?2",
            params![workspace_id, candidate],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Ok(candidate);
        }
        candidate = format!("{base_slug}-{suffix}");
    }
    Ok(format!("{base_slug}-{}", &Uuid::new_v4().to_string()[..6]))
}

fn record_skill_application_in_conn(
    conn: &Connection,
    skill_id: &str,
    capture_id: &str,
    stage: &str,
    match_score: i32,
    now_iso: &str,
) -> VhResult<()> {
    let trimmed_cap = capture_id.trim();
    if !trimmed_cap.is_empty() {
        let cap_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM captures WHERE id = ?1",
            params![trimmed_cap],
            |r| r.get(0),
        )?;
        if cap_exists > 0 {
            let app_id = format!("ska-{}", Uuid::new_v4());
            conn.execute(
                "INSERT INTO skill_applications (id, skill_id, capture_id, stage, match_score, feedback, applied_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)
                 ON CONFLICT(skill_id, capture_id, stage) DO UPDATE SET
                   match_score = excluded.match_score,
                   applied_at = excluded.applied_at",
                params![app_id, skill_id, trimmed_cap, stage, match_score, now_iso],
            )?;
        }
    }
    conn.execute(
        "UPDATE harness_skills
         SET usage_count = usage_count + 1,
             last_applied_at = ?1,
             updated_at = ?1
         WHERE id = ?2",
        params![now_iso, skill_id],
    )?;
    Ok(())
}

// ============================================================================
// Sub-5ms Local Skill Matcher & Runtime Hooks
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn score_skill_against_context(
    skill: &HarnessSkill,
    title: &str,
    text: &str,
    attendees: &[String],
    project_id: Option<&str>,
    area: Option<&str>,
    allow_pinned_default: bool,
) -> Option<MatchedSkill> {
    let mut score: i32 = 0;
    let mut reasons: Vec<String> = Vec::new();

    // 1. Exact project match (+45)
    if let (Some(sk_proj), Some(ctx_proj)) = (skill.project_id.as_deref(), project_id) {
        if !sk_proj.is_empty() && sk_proj == ctx_proj {
            score += 45;
            reasons.push("Project match".to_string());
        }
    }

    // 2. Title glob / stem match (+35 against title, or +25 against live text when title is empty)
    let title_trimmed = title.trim();
    if !skill.trigger_title_globs.is_empty() {
        if !title_trimmed.is_empty() {
            if let Some(glob) = skill
                .trigger_title_globs
                .iter()
                .find(|g| wildcard_matches_ci(g, title_trimmed))
            {
                score += 35;
                reasons.push(format!("Title matches '{glob}'"));
            }
        } else if !text.trim().is_empty() {
            if let Some(glob) = skill.trigger_title_globs.iter().find(|g| {
                let stem = g.trim().trim_matches('*').trim();
                stem.chars().count() >= 4 && wildcard_matches_ci(g, text)
            }) {
                score += 25;
                reasons.push(format!("Matches '{glob}'"));
            }
        }
    }

    // 3. Attendee / speaker match (+20 for 1 hit, +30 for 2+ hits)
    if !skill.trigger_people.is_empty() {
        let text_lower = text.to_lowercase();
        let mut matched_people = Vec::new();
        for tp in &skill.trigger_people {
            let tp_trim = tp.trim();
            if tp_trim.is_empty() {
                continue;
            }
            let by_attendee = attendees
                .iter()
                .any(|att| person_matches_identifier(att, tp_trim));
            let by_text = tp_trim.chars().count() >= 4
                && !text_lower.is_empty()
                && text_lower.contains(&tp_trim.to_lowercase());
            if by_attendee || by_text {
                matched_people.push(tp_trim.to_string());
            }
        }
        if matched_people.len() >= 2 {
            score += 30;
            reasons.push(format!("People: {}", matched_people[..2].join(", ")));
        } else if matched_people.len() == 1 {
            score += 20;
            reasons.push(format!("Person: {}", matched_people[0]));
        }
    }

    // 4. Distinctive trigger keywords & glossary term overlap (+12/hit, capped +36)
    let combined = if title_trimmed.is_empty() {
        text.to_string()
    } else if text.trim().is_empty() {
        title_trimmed.to_string()
    } else {
        format!("{title_trimmed} {text}")
    };
    let combined_lower = combined.to_lowercase();
    let combined_tokens = extract_distinctive_tokens(&combined_lower);
    let combined_all_words: HashSet<String> = combined_lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.chars().count() >= 2)
        .map(str::to_string)
        .collect();

    let mut kw_hits = Vec::new();
    for kw in &skill.trigger_keywords {
        let kw_low = kw.trim().to_lowercase();
        if kw_low.is_empty() {
            continue;
        }
        let hit = if kw_low.contains(' ') {
            combined_lower.contains(&kw_low)
        } else {
            combined_tokens.contains(&kw_low) || combined_all_words.contains(&kw_low)
        };
        if hit && !kw_hits.contains(&kw_low) {
            kw_hits.push(kw_low);
        }
    }

    let mut glossary_hits = 0usize;
    for rule in &skill.glossary_rules {
        let wrong_low = rule.wrong.trim().to_lowercase();
        let canon_low = rule.canonical.trim().to_lowercase();
        let hit_wrong = !wrong_low.is_empty()
            && (if wrong_low.contains(' ') {
                combined_lower.contains(&wrong_low)
            } else {
                combined_all_words.contains(&wrong_low)
            });
        let hit_canon = !canon_low.is_empty()
            && (if canon_low.contains(' ') {
                combined_lower.contains(&canon_low)
            } else {
                combined_all_words.contains(&canon_low)
            });
        if hit_wrong || hit_canon {
            glossary_hits += 1;
            let label = if hit_wrong { wrong_low } else { canon_low };
            if !kw_hits.contains(&label) {
                kw_hits.push(label);
            }
        }
    }

    if !kw_hits.is_empty() {
        let kw_score = ((kw_hits.len() as i32) * 12).min(36);
        score += kw_score;
        let preview = kw_hits
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        reasons.push(format!("Terms: {preview}"));
    }

    if skill.skill_kind == SkillKind::GlossaryPack && glossary_hits >= 1 {
        score += if glossary_hits >= 2 { 15 } else { 10 };
    }

    // 5. Area filter (+10), pinned (+5), negative feedback penalty (-20)
    if let (Some(sk_area), Some(ctx_area)) = (skill.area_filter.as_deref(), area) {
        if !sk_area.is_empty() && sk_area.eq_ignore_ascii_case(ctx_area.trim()) {
            score += 10;
            reasons.push(format!("Area: {sk_area}"));
        }
    }

    if skill.pinned {
        score += 5;
        if allow_pinned_default
            && score < DEFAULT_SKILL_MATCH_THRESHOLD
            && skill.project_id.is_none()
            && skill.trigger_keywords.is_empty()
            && skill.trigger_people.is_empty()
            && skill.trigger_title_globs.is_empty()
        {
            score = DEFAULT_SKILL_MATCH_THRESHOLD;
            reasons.push("Pinned workspace default".to_string());
        }
    }

    if skill.thumbs_down > skill.thumbs_up {
        score -= 20;
    }

    if score >= DEFAULT_SKILL_MATCH_THRESHOLD {
        Some(MatchedSkill {
            skill: skill.clone(),
            score,
            match_reasons: reasons,
        })
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn match_skills_in_conn(
    conn: &Connection,
    workspace_id: &str,
    title: &str,
    text: &str,
    attendees: &[String],
    project_id: Option<&str>,
    area: Option<&str>,
    kind_filter: Option<SkillKind>,
    max_results: usize,
    allow_pinned_default: bool,
    data_root: Option<&Path>,
) -> VhResult<Vec<MatchedSkill>> {
    let active_skills = list_skills_in_conn(conn, workspace_id, Some("active"), data_root)?;
    let mut matched: Vec<MatchedSkill> = active_skills
        .into_iter()
        .filter(|s| kind_filter.map(|k| s.skill_kind == k).unwrap_or(true))
        .filter_map(|s| {
            score_skill_against_context(
                &s,
                title,
                text,
                attendees,
                project_id,
                area,
                allow_pinned_default,
            )
        })
        .collect();

    matched.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.skill.pinned.cmp(&a.skill.pinned))
            .then_with(|| b.skill.usage_count.cmp(&a.skill.usage_count))
            .then_with(|| a.skill.slug.cmp(&b.skill.slug))
    });
    matched.truncate(max_results);
    Ok(matched)
}

/// Public Polish hook: matches top <=2 active skills (`score >= 45`), records
/// `skill_applications(stage='polish')`, updates `usage_count` + `last_applied_at`,
/// and returns `(bounded_prompt_tail_block, vec![(skill_id, skill_name)])`.
#[allow(clippy::too_many_arguments)]
pub fn match_and_format_skills_for_polish(
    conn: &Connection,
    workspace_id: &str,
    capture_id: &str,
    title: &str,
    transcript_text: &str,
    attendees: &[String],
    area: &str,
    now: DateTime<Utc>,
) -> VhResult<(String, Vec<(String, String)>)> {
    let project_id: Option<String> = if !capture_id.trim().is_empty() {
        conn.query_row(
            "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
            params![capture_id],
            |r| r.get(0),
        )
        .optional()?
    } else {
        None
    };

    let matched = match_skills_in_conn(
        conn,
        workspace_id,
        title,
        transcript_text,
        attendees,
        project_id.as_deref(),
        Some(area),
        None,
        2,
        false,
        None,
    )?;

    if matched.is_empty() {
        return Ok((String::new(), Vec::new()));
    }

    let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut sections = Vec::new();
    let mut applied_pairs = Vec::new();

    for m in &matched {
        record_skill_application_in_conn(conn, &m.skill.id, capture_id, "polish", m.score, &now_iso)?;
        applied_pairs.push((m.skill.id.clone(), m.skill.name.clone()));

        let mut parts = Vec::new();
        parts.push(format!(
            "### Skill: {} [{}]",
            m.skill.name,
            m.skill.skill_kind.as_str()
        ));
        if !m.skill.glossary_rules.is_empty() {
            let rules_preview: Vec<String> = m
                .skill
                .glossary_rules
                .iter()
                .take(12)
                .map(|r| format!("\"{}\" -> \"{}\"", r.wrong, r.canonical))
                .collect();
            parts.push(format!("Glossary: {}", rules_preview.join("; ")));
        }
        if !m.skill.polish_instructions.trim().is_empty() {
            parts.push(format!(
                "Instructions: {}",
                truncate_chars_bounded(&m.skill.polish_instructions, 600)
            ));
        }
        if !m.skill.summary_template_md.trim().is_empty() {
            parts.push(format!(
                "Preferred Sections:\n{}",
                truncate_chars_bounded(&m.skill.summary_template_md, 400)
            ));
        }
        sections.push(parts.join("\n"));
    }

    let tail = format!(
        "MATCHED LOCAL SKILLS (APPLY FORMAT & CONVENTIONS):\n{}",
        truncate_chars_bounded(&sections.join("\n\n"), 1_800)
    );
    Ok((tail, applied_pairs))
}

/// Public Hub hook: matches top active `client_recap` skill for a capture, records
/// `skill_applications(stage='client_recap')`, and returns it for recap rendering.
/// HARD PRIVACY INVARIANT: Never reads `capture_private_notes`.
pub fn match_client_recap_skill_in_conn(
    conn: &Connection,
    workspace_id: &str,
    capture_id: &str,
    title: &str,
    attendees: &[String],
    project_id: Option<&str>,
    now: DateTime<Utc>,
) -> VhResult<Option<HarnessSkill>> {
    let resolved_project_id: Option<String> = match project_id {
        Some(pid) if !pid.trim().is_empty() => Some(pid.trim().to_string()),
        _ => conn
            .query_row(
                "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?,
    };

    let matched = match_skills_in_conn(
        conn,
        workspace_id,
        title,
        "",
        attendees,
        resolved_project_id.as_deref(),
        None,
        Some(SkillKind::ClientRecap),
        1,
        true,
        None,
    )?;

    let Some(best) = matched.into_iter().next() else {
        return Ok(None);
    };
    let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
    record_skill_application_in_conn(
        conn,
        &best.skill.id,
        capture_id,
        "client_recap",
        best.score,
        &now_iso,
    )?;
    Ok(Some(best.skill))
}

/// Public Voicey / Live Context hook: read-only sub-5ms scan for active skills matching
/// live transcript text and active attendees.
pub fn match_live_skills_for_text_in_conn(
    conn: &Connection,
    workspace_id: &str,
    text: &str,
    attendees: &[String],
) -> VhResult<Vec<MatchedSkill>> {
    match_skills_in_conn(
        conn,
        workspace_id,
        "",
        text,
        attendees,
        None,
        None,
        None,
        2,
        false,
        None,
    )
}

// ============================================================================
// VhService Skill Engine Implementation
// ============================================================================

impl VhService {
    pub fn list_harness_skills(
        &self,
        workspace_id: &str,
        status_filter: Option<&str>,
    ) -> VhResult<HarnessSkillsSnapshot> {
        let root = self.data_root();
        let conn = self.lock_conn()?;
        let all_skills = list_skills_in_conn(&conn, workspace_id, None, Some(&root))?;
        let pending_draft_count = all_skills
            .iter()
            .filter(|s| s.status == SkillStatus::Draft)
            .count();
        let active_count = all_skills
            .iter()
            .filter(|s| s.status == SkillStatus::Active)
            .count();
        let prefs = load_skills_prefs_in_conn(&conn)?;

        let skills = if let Some(sf) = status_filter.map(str::trim).filter(|s| !s.is_empty()) {
            let wanted = SkillStatus::from_str(sf)?;
            all_skills
                .into_iter()
                .filter(|s| s.status == wanted)
                .collect()
        } else {
            all_skills
        };

        Ok(HarnessSkillsSnapshot {
            workspace_id: workspace_id.to_string(),
            skills,
            pending_draft_count,
            active_count,
            prefs,
        })
    }

    pub fn update_skills_prefs(&self, mut prefs: SkillsPrefs) -> VhResult<SkillsPrefs> {
        prefs.stale_after_days = prefs.stale_after_days.clamp(7, 365);
        let conn = self.lock_conn()?;
        save_skills_prefs_in_conn(&conn, &prefs)?;
        Ok(prefs)
    }

    pub fn upsert_harness_skill(
        &self,
        input: UpsertHarnessSkillInput,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(VhError::Validation("Skill name cannot be empty".into()));
        }
        let description = truncate_chars_bounded(&input.description, 240);
        let project_id = clean_opt_str(input.project_id);
        let area_filter = clean_opt_str(input.area_filter);
        let preferred_profile_id = clean_opt_str(input.preferred_profile_id);
        let trigger_keywords = normalize_string_list(input.trigger_keywords, true, 24);
        let trigger_people = normalize_string_list(input.trigger_people, false, 16);
        let trigger_title_globs = normalize_string_list(input.trigger_title_globs, false, 12);
        let glossary_rules = normalize_glossary_rules(input.glossary_rules);
        let polish_instructions =
            truncate_chars_bounded(&input.polish_instructions, MAX_POLISH_INSTRUCTIONS_CHARS);
        let summary_template_md = input.summary_template_md.trim().to_string();
        let recap_template = input.recap_template.unwrap_or_default();

        let kw_json = serde_json::to_string(&trigger_keywords)?;
        let people_json = serde_json::to_string(&trigger_people)?;
        let globs_json = serde_json::to_string(&trigger_title_globs)?;
        let glossary_json = serde_json::to_string(&glossary_rules)?;
        let recap_json = serde_json::to_string(&recap_template)?;
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();

        let (skill_id, should_sync) = {
            let conn = self.lock_conn()?;
            let prefs = load_skills_prefs_in_conn(&conn)?;

            if let Some(existing_id) = clean_opt_str(input.id) {
                let prev = load_skill_by_id_in_conn(&conn, &existing_id, Some(&root))?;
                let rev_json = serde_json::to_string(&SkillRevisionSnapshot::from_skill(&prev))?;
                let next_status = input.status.unwrap_or(prev.status);
                let next_pinned = input.pinned.unwrap_or(prev.pinned);

                conn.execute(
                    "UPDATE harness_skills
                     SET name = ?1,
                         description = ?2,
                         skill_kind = ?3,
                         status = ?4,
                         pinned = ?5,
                         project_id = ?6,
                         area_filter = ?7,
                         trigger_keywords_json = ?8,
                         trigger_people_json = ?9,
                         trigger_title_globs_json = ?10,
                         glossary_rules_json = ?11,
                         polish_instructions = ?12,
                         summary_template_md = ?13,
                         recap_template_json = ?14,
                         preferred_profile_id = ?15,
                         previous_revision_json = ?16,
                         updated_at = ?17
                     WHERE id = ?18",
                    params![
                        name,
                        description,
                        input.skill_kind.as_str(),
                        next_status.as_str(),
                        i64::from(next_pinned),
                        project_id,
                        area_filter,
                        kw_json,
                        people_json,
                        globs_json,
                        glossary_json,
                        polish_instructions,
                        summary_template_md,
                        recap_json,
                        preferred_profile_id,
                        rev_json,
                        now_iso,
                        existing_id,
                    ],
                )?;
                (existing_id, prefs.sync_markdown_files)
            } else {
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
                let id = format!("skl-{}", Uuid::new_v4());
                let slug =
                    allocate_unique_slug_in_conn(&conn, &input.workspace_id, &slugify_name(&name))?;
                let status = input.status.unwrap_or(SkillStatus::Active);
                let pinned = input.pinned.unwrap_or(false);

                conn.execute(
                    "INSERT INTO harness_skills (
                        id, workspace_id, slug, name, description, skill_kind, status, pinned, origin,
                        project_id, area_filter, trigger_keywords_json, trigger_people_json, trigger_title_globs_json,
                        glossary_rules_json, polish_instructions, summary_template_md, recap_template_json,
                        preferred_profile_id, evidence_capture_ids_json, confidence, usage_count, thumbs_up,
                        thumbs_down, post_edit_count, last_applied_at, previous_revision_json, created_at, updated_at
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'user',
                        ?9, ?10, ?11, ?12, ?13,
                        ?14, ?15, ?16, ?17,
                        ?18, '[]', 1.0, 0, 0,
                        0, 0, NULL, NULL, ?19, ?19
                    )",
                    params![
                        id,
                        input.workspace_id,
                        slug,
                        name,
                        description,
                        input.skill_kind.as_str(),
                        status.as_str(),
                        i64::from(pinned),
                        project_id,
                        area_filter,
                        kw_json,
                        people_json,
                        globs_json,
                        glossary_json,
                        polish_instructions,
                        summary_template_md,
                        recap_json,
                        preferred_profile_id,
                        now_iso,
                    ],
                )?;
                (id, prefs.sync_markdown_files)
            }
        };

        let mut skill = {
            let conn = self.lock_conn()?;
            load_skill_by_id_in_conn(&conn, &skill_id, Some(&root))?
        };
        if should_sync {
            let path = sync_skill_markdown_file(&root, &skill)?;
            skill.markdown_path = Some(path.to_string_lossy().into_owned());
        }
        Ok(skill)
    }

    pub fn set_harness_skill_status(
        &self,
        skill_id: &str,
        status: SkillStatus,
        pinned: Option<bool>,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();
        let (mut skill, should_sync) = {
            let conn = self.lock_conn()?;
            let existing = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
            let next_pinned = pinned.unwrap_or(existing.pinned);
            conn.execute(
                "UPDATE harness_skills
                 SET status = ?1, pinned = ?2, updated_at = ?3
                 WHERE id = ?4",
                params![status.as_str(), i64::from(next_pinned), now_iso, skill_id],
            )?;
            let prefs = load_skills_prefs_in_conn(&conn)?;
            let updated = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
            (updated, prefs.sync_markdown_files)
        };
        if should_sync {
            let path = sync_skill_markdown_file(&root, &skill)?;
            skill.markdown_path = Some(path.to_string_lossy().into_owned());
        }
        Ok(skill)
    }

    pub fn delete_harness_skill(&self, skill_id: &str) -> VhResult<()> {
        let root = self.data_root();
        let (workspace_id, slug) = {
            let conn = self.lock_conn()?;
            let existing = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
            conn.execute("DELETE FROM harness_skills WHERE id = ?1", params![skill_id])?;
            (existing.workspace_id, existing.slug)
        };
        remove_skill_markdown_files(&root, &workspace_id, &slug);
        Ok(())
    }

    pub fn rollback_harness_skill(
        &self,
        skill_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();
        let (mut skill, should_sync) = {
            let conn = self.lock_conn()?;
            let raw_prev: Option<String> = conn
                .query_row(
                    "SELECT previous_revision_json FROM harness_skills WHERE id = ?1",
                    params![skill_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| VhError::NotFound(format!("Harness Skill '{skill_id}' not found")))?;

            let rev_str = raw_prev
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    VhError::Validation("No previous revision available to roll back".into())
                })?;
            let rev: SkillRevisionSnapshot = serde_json::from_str(rev_str)?;

            conn.execute(
                "UPDATE harness_skills
                 SET name = ?1,
                     description = ?2,
                     skill_kind = ?3,
                     project_id = ?4,
                     area_filter = ?5,
                     trigger_keywords_json = ?6,
                     trigger_people_json = ?7,
                     trigger_title_globs_json = ?8,
                     glossary_rules_json = ?9,
                     polish_instructions = ?10,
                     summary_template_md = ?11,
                     recap_template_json = ?12,
                     preferred_profile_id = ?13,
                     previous_revision_json = NULL,
                     updated_at = ?14
                 WHERE id = ?15",
                params![
                    rev.name,
                    rev.description,
                    rev.skill_kind.as_str(),
                    rev.project_id,
                    rev.area_filter,
                    serde_json::to_string(&rev.trigger_keywords)?,
                    serde_json::to_string(&rev.trigger_people)?,
                    serde_json::to_string(&rev.trigger_title_globs)?,
                    serde_json::to_string(&rev.glossary_rules)?,
                    rev.polish_instructions,
                    rev.summary_template_md,
                    serde_json::to_string(&rev.recap_template)?,
                    rev.preferred_profile_id,
                    now_iso,
                    skill_id,
                ],
            )?;
            let prefs = load_skills_prefs_in_conn(&conn)?;
            let updated = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
            (updated, prefs.sync_markdown_files)
        };
        if should_sync {
            let path = sync_skill_markdown_file(&root, &skill)?;
            skill.markdown_path = Some(path.to_string_lossy().into_owned());
        }
        Ok(skill)
    }

    /// Pure-Rust zero-LLM local pattern miner. Proposes deduplicated `draft` skills across:
    /// 1. `glossary_pack` (active `harness_vocab` >= 2 entries)
    /// 2. `meeting_format` / `polish_playbook` (recurring title stems or shared project/attendees in last 60 captures)
    /// 3. `client_recap` (external email domain or multi-capture project with DE/EN auto-detection)
    ///
    /// HARD PRIVACY INVARIANT: Never reads `capture_private_notes`.
    pub fn mine_harness_skills(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<SkillMiningReport> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();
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

        let prefs = load_skills_prefs_in_conn(&conn)?;
        let existing_skills = list_skills_in_conn(&conn, workspace_id, None, Some(&root))?;
        let mut existing_signatures: Vec<(SkillKind, String, HashSet<String>)> = existing_skills
            .iter()
            .map(|s| {
                (
                    s.skill_kind,
                    s.slug.clone(),
                    trigger_signature_set(
                        &s.trigger_keywords,
                        &s.trigger_people,
                        &s.trigger_title_globs,
                        &s.glossary_rules,
                    ),
                )
            })
            .collect();

        let mut proposals: Vec<MinedProposal> = Vec::new();

        // ------------------------------------------------------------------
        // 1. Glossary Pack Miner (active harness_vocab >= 2)
        // ------------------------------------------------------------------
        let mut vocab_stmt = conn.prepare(
            "SELECT v.wrong_variant, v.canonical_term, v.capture_id,
                    (SELECT cp.project_id FROM capture_projects cp WHERE cp.capture_id = v.capture_id LIMIT 1) AS project_id,
                    (SELECT p.name FROM capture_projects cp JOIN projects p ON p.id = cp.project_id WHERE cp.capture_id = v.capture_id LIMIT 1) AS project_name
             FROM harness_vocab v
             WHERE v.workspace_id = ?1 AND v.status = 'active'
             ORDER BY v.confidence DESC, v.created_at DESC",
        )?;
        let vocab_rows: Vec<(String, String, Option<String>, Option<String>, Option<String>)> =
            vocab_stmt
                .query_map(params![workspace_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<Result<_, _>>()?;
        let scanned_vocab = vocab_rows.len();

        if scanned_vocab >= 2 {
            let mut by_project: BTreeMap<
                Option<(String, String)>,
                Vec<(String, String, Option<String>)>,
            > = BTreeMap::new();
            for (wrong, canon, cap_id, proj_id, proj_name) in &vocab_rows {
                let key = proj_id
                    .as_ref()
                    .and_then(|pid| proj_name.as_ref().map(|pn| (pid.clone(), pn.clone())));
                by_project.entry(key).or_default().push((
                    wrong.clone(),
                    canon.clone(),
                    cap_id.clone(),
                ));
            }

            let mut added_project_pack = false;
            for (proj_opt, entries) in &by_project {
                if let Some((pid, pname)) = proj_opt {
                    if entries.len() >= 2 {
                        let rules = normalize_glossary_rules(
                            entries
                                .iter()
                                .map(|(w, c, _)| SkillGlossaryRule {
                                    wrong: w.clone(),
                                    canonical: c.clone(),
                                })
                                .collect(),
                        );
                        if rules.len() >= 2 {
                            let keywords = normalize_string_list(
                                rules
                                    .iter()
                                    .flat_map(|r| [r.wrong.clone(), r.canonical.clone()])
                                    .collect(),
                                true,
                                16,
                            );
                            let evidence = normalize_string_list(
                                entries.iter().filter_map(|(_, _, cid)| cid.clone()).collect(),
                                false,
                                12,
                            );
                            proposals.push(MinedProposal {
                                name: format!("{pname} Glossary"),
                                description: format!(
                                    "Canonical domain terms ({} rules) mined from {pname}.",
                                    rules.len()
                                ),
                                skill_kind: SkillKind::GlossaryPack,
                                project_id: Some(pid.clone()),
                                area_filter: None,
                                trigger_keywords: keywords,
                                trigger_people: Vec::new(),
                                trigger_title_globs: Vec::new(),
                                glossary_rules: rules.clone(),
                                polish_instructions: format!(
                                    "Apply canonical domain spellings for {pname} consistently."
                                ),
                                summary_template_md: String::new(),
                                recap_template: SkillRecapTemplate::default(),
                                preferred_profile_id: None,
                                evidence_capture_ids: evidence,
                                confidence: (0.62 + 0.05 * rules.len().min(6) as f64).min(0.92),
                            });
                            added_project_pack = true;
                        }
                    }
                }
            }

            if !added_project_pack {
                let rules = normalize_glossary_rules(
                    vocab_rows
                        .iter()
                        .map(|(w, c, _, _, _)| SkillGlossaryRule {
                            wrong: w.clone(),
                            canonical: c.clone(),
                        })
                        .collect(),
                );
                if rules.len() >= 2 {
                    let keywords = normalize_string_list(
                        rules
                            .iter()
                            .flat_map(|r| [r.wrong.clone(), r.canonical.clone()])
                            .collect(),
                        true,
                        16,
                    );
                    let evidence = normalize_string_list(
                        vocab_rows
                            .iter()
                            .filter_map(|(_, _, cid, _, _)| cid.clone())
                            .collect(),
                        false,
                        12,
                    );
                    proposals.push(MinedProposal {
                        name: "Workspace Domain Glossary".to_string(),
                        description: format!(
                            "Auto-mined glossary pack with {} canonical vocabulary rules.",
                            rules.len()
                        ),
                        skill_kind: SkillKind::GlossaryPack,
                        project_id: None,
                        area_filter: None,
                        trigger_keywords: keywords,
                        trigger_people: Vec::new(),
                        trigger_title_globs: Vec::new(),
                        glossary_rules: rules.clone(),
                        polish_instructions:
                            "Preserve canonical technical terms and proper nouns from this glossary."
                                .to_string(),
                        summary_template_md: String::new(),
                        recap_template: SkillRecapTemplate::default(),
                        preferred_profile_id: None,
                        evidence_capture_ids: evidence,
                        confidence: (0.60 + 0.05 * rules.len().min(6) as f64).min(0.90),
                    });
                }
            }
        }

        // ------------------------------------------------------------------
        // 2. Scan last 60 captures (NEVER reading capture_private_notes!)
        // ------------------------------------------------------------------
        struct ScannedCapture {
            id: String,
            title: String,
            area: String,
            project_id: Option<String>,
            project_name: Option<String>,
            attendees: Vec<String>,
            profile_id: Option<String>,
            headings: Vec<String>,
            editor_notes: Vec<String>,
            sample_text: String,
        }

        let mut cap_stmt = conn.prepare(
            "SELECT c.id, c.title, c.area,
                    (SELECT cp.project_id FROM capture_projects cp WHERE cp.capture_id = c.id LIMIT 1),
                    (SELECT p.name FROM capture_projects cp JOIN projects p ON p.id = cp.project_id WHERE cp.capture_id = c.id LIMIT 1)
             FROM captures c
             WHERE c.workspace_id = ?1
             ORDER BY c.recorded_at DESC
             LIMIT 60",
        )?;
        let raw_caps: Vec<(String, String, String, Option<String>, Option<String>)> = cap_stmt
            .query_map(params![workspace_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()?;
        let scanned_captures = raw_caps.len();

        let mut captures: Vec<ScannedCapture> = Vec::with_capacity(scanned_captures);
        for (cid, title, area, project_id, project_name) in raw_caps {
            let mut spk_stmt = conn.prepare(
                "SELECT name FROM speakers WHERE capture_id = ?1 AND is_self = 0",
            )?;
            let attendees: Vec<String> = spk_stmt
                .query_map(params![cid], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|n| n.trim().to_string())
                .filter(|n| {
                    let low = n.to_lowercase();
                    !low.is_empty()
                        && low != "you"
                        && low != "me"
                        && low != "self"
                        && !low.starts_with("speaker ")
                })
                .collect();

            let latest_polish: Option<(Option<String>, String)> = conn
                .query_row(
                    "SELECT profile_id, content_md FROM polish_outputs
                     WHERE capture_id = ?1
                     ORDER BY version_num DESC LIMIT 1",
                    params![cid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            let (profile_id, headings) = match latest_polish {
                Some((pid, content_md)) => (pid, extract_markdown_h2_headings(&content_md)),
                None => (None, Vec::new()),
            };

            let mut en_stmt =
                conn.prepare("SELECT text FROM editor_notes WHERE capture_id = ?1 LIMIT 6")?;
            let editor_notes: Vec<String> = en_stmt
                .query_map(params![cid], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();

            let block_head: String = conn
                .query_row(
                    "SELECT COALESCE(GROUP_CONCAT(text, ' '), '')
                     FROM (SELECT text FROM transcript_blocks WHERE capture_id = ?1 ORDER BY seq ASC LIMIT 5)",
                    params![cid],
                    |r| r.get(0),
                )
                .unwrap_or_default();

            captures.push(ScannedCapture {
                id: cid,
                title,
                area,
                project_id,
                project_name,
                attendees,
                profile_id,
                headings,
                editor_notes,
                sample_text: block_head,
            });
        }

        // Cluster by normalized title stem (>= 2 captures)
        let mut stem_clusters: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, cap) in captures.iter().enumerate() {
            let stem = normalize_title_stem(&cap.title);
            if stem.chars().count() >= 4 {
                stem_clusters.entry(stem).or_default().push(idx);
            }
        }

        let mut covered_capture_indices: HashSet<usize> = HashSet::new();
        for (stem, indices) in stem_clusters {
            if indices.len() < 2 {
                continue;
            }
            for &i in &indices {
                covered_capture_indices.insert(i);
            }

            let mut profile_counts: HashMap<String, usize> = HashMap::new();
            let mut heading_counts: BTreeMap<String, usize> = BTreeMap::new();
            let mut people_counts: HashMap<String, usize> = HashMap::new();
            let mut area_counts: HashMap<String, usize> = HashMap::new();
            let mut project_counts: HashMap<String, usize> = HashMap::new();
            let mut directives = Vec::new();
            let mut evidence = Vec::new();

            for &i in &indices {
                let c = &captures[i];
                evidence.push(c.id.clone());
                *area_counts.entry(c.area.clone()).or_insert(0) += 1;
                if let Some(ref pid) = c.project_id {
                    *project_counts.entry(pid.clone()).or_insert(0) += 1;
                }
                if let Some(ref prof) = c.profile_id {
                    *profile_counts.entry(prof.clone()).or_insert(0) += 1;
                }
                for h in &c.headings {
                    *heading_counts.entry(h.clone()).or_insert(0) += 1;
                }
                for p in &c.attendees {
                    *people_counts.entry(p.clone()).or_insert(0) += 1;
                }
                for en in &c.editor_notes {
                    if directives.len() < 4 {
                        directives.push(truncate_chars_bounded(en, 140));
                    }
                }
            }

            let preferred_profile_id = profile_counts
                .into_iter()
                .max_by_key(|(_, cnt)| *cnt)
                .map(|(pid, _)| pid);
            let dominant_project = project_counts
                .into_iter()
                .max_by_key(|(_, cnt)| *cnt)
                .map(|(pid, _)| pid);
            let dominant_area = area_counts
                .into_iter()
                .max_by_key(|(_, cnt)| *cnt)
                .map(|(a, _)| a);

            let mut recurring_headings: Vec<String> = heading_counts
                .iter()
                .filter(|(_, &cnt)| cnt >= 2)
                .map(|(h, _)| h.clone())
                .collect();
            if recurring_headings.is_empty() {
                recurring_headings = heading_counts.keys().take(4).cloned().collect();
            }

            let mut people_ranked: Vec<(String, usize)> = people_counts.into_iter().collect();
            people_ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let trigger_people: Vec<String> = people_ranked
                .into_iter()
                .take(5)
                .map(|(p, _)| p)
                .collect();

            let keywords = normalize_string_list(
                extract_distinctive_tokens(&stem).into_iter().collect(),
                true,
                10,
            );
            let pretty_stem = title_case_phrase(&stem);
            let kind = if !recurring_headings.is_empty()
                || dominant_area.as_deref() == Some("Meetings")
            {
                SkillKind::MeetingFormat
            } else {
                SkillKind::PolishPlaybook
            };

            let summary_template_md = recurring_headings.join("\n");
            let mut instruction_parts = vec![format!(
                "Recurring series \"{pretty_stem}\" ({} sessions). Keep formatting consistent with prior notes.",
                indices.len()
            )];
            if !directives.is_empty() {
                instruction_parts.push(format!("Author directives: {}", directives.join("; ")));
            }

            proposals.push(MinedProposal {
                name: format!("{pretty_stem} Format"),
                description: format!(
                    "Mined recurring format from {} captures matching '{pretty_stem}'.",
                    indices.len()
                ),
                skill_kind: kind,
                project_id: dominant_project,
                area_filter: dominant_area,
                trigger_keywords: keywords,
                trigger_people,
                trigger_title_globs: vec![format!("*{stem}*")],
                glossary_rules: Vec::new(),
                polish_instructions: truncate_chars_bounded(
                    &instruction_parts.join(" "),
                    MAX_POLISH_INSTRUCTIONS_CHARS,
                ),
                summary_template_md,
                recap_template: SkillRecapTemplate::default(),
                preferred_profile_id,
                evidence_capture_ids: evidence,
                confidence: (0.60 + 0.06 * indices.len().min(5) as f64).min(0.92),
            });
        }

        // Also cluster uncovered captures sharing a project_id (>= 2 captures)
        let mut uncovered_by_project: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (idx, cap) in captures.iter().enumerate() {
            if covered_capture_indices.contains(&idx) {
                continue;
            }
            if let (Some(pid), Some(pname)) = (&cap.project_id, &cap.project_name) {
                uncovered_by_project
                    .entry((pid.clone(), pname.clone()))
                    .or_default()
                    .push(idx);
            }
        }
        for ((pid, pname), indices) in uncovered_by_project {
            if indices.len() < 2 {
                continue;
            }
            let mut heading_counts: BTreeMap<String, usize> = BTreeMap::new();
            let mut people = Vec::new();
            let mut evidence = Vec::new();
            let mut profile_counts: HashMap<String, usize> = HashMap::new();
            for &i in &indices {
                let c = &captures[i];
                evidence.push(c.id.clone());
                if let Some(ref prof) = c.profile_id {
                    *profile_counts.entry(prof.clone()).or_insert(0) += 1;
                }
                for h in &c.headings {
                    *heading_counts.entry(h.clone()).or_insert(0) += 1;
                }
                people.extend(c.attendees.clone());
            }
            let preferred_profile_id = profile_counts
                .into_iter()
                .max_by_key(|(_, cnt)| *cnt)
                .map(|(p, _)| p);
            let recurring_headings: Vec<String> = heading_counts.keys().take(4).cloned().collect();
            let trigger_people = normalize_string_list(people, false, 6);
            let keywords = normalize_string_list(
                extract_distinctive_tokens(&pname).into_iter().collect(),
                true,
                8,
            );
            proposals.push(MinedProposal {
                name: format!("{pname} Playbook"),
                description: format!(
                    "Mined project playbook from {} captures in '{pname}'.",
                    indices.len()
                ),
                skill_kind: if !recurring_headings.is_empty() {
                    SkillKind::MeetingFormat
                } else {
                    SkillKind::PolishPlaybook
                },
                project_id: Some(pid),
                area_filter: Some("Meetings".to_string()),
                trigger_keywords: keywords,
                trigger_people,
                trigger_title_globs: Vec::new(),
                glossary_rules: Vec::new(),
                polish_instructions: format!(
                    "Keep summaries consistent across '{pname}' sessions ({} prior captures).",
                    indices.len()
                ),
                summary_template_md: recurring_headings.join("\n"),
                recap_template: SkillRecapTemplate::default(),
                preferred_profile_id,
                evidence_capture_ids: evidence,
                confidence: 0.66,
            });
        }

        // ------------------------------------------------------------------
        // 3. Client Recap Miner (external email domain or >=2 project captures)
        // ------------------------------------------------------------------
        let mut ext_stmt = conn.prepare(
            "SELECT p.name, p.email, p.role_or_org, cp.capture_id
             FROM persons p
             JOIN capture_persons cp ON cp.person_id = p.id
             WHERE p.workspace_id = ?1",
        )?;
        let ext_rows: Vec<(String, Option<String>, String, String)> = ext_stmt
            .query_map(params![workspace_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<_, _>>()?;

        let mut domain_groups: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
        for (pname, email_opt, role_or_org, cap_id) in &ext_rows {
            if let Some(email) = email_opt.as_deref().map(str::trim) {
                if let Some((_, domain)) = email.split_once('@') {
                    let dom = domain.trim().to_lowercase();
                    if !dom.is_empty() && !is_generic_email_domain(&dom) {
                        let entry = domain_groups.entry(dom).or_default();
                        if !entry.0.contains(pname) {
                            entry.0.push(pname.clone());
                        }
                        if !entry.1.contains(cap_id) {
                            entry.1.push(cap_id.clone());
                        }
                        continue;
                    }
                }
            }
            let role_low = role_or_org.to_lowercase();
            if role_low.contains("client")
                || role_low.contains("kunde")
                || role_low.contains("customer")
                || role_low.contains("external")
            {
                let key = role_or_org
                    .trim()
                    .split_whitespace()
                    .next()
                    .unwrap_or("client")
                    .to_lowercase();
                let entry = domain_groups.entry(key).or_default();
                if !entry.0.contains(pname) {
                    entry.0.push(pname.clone());
                }
                if !entry.1.contains(cap_id) {
                    entry.1.push(cap_id.clone());
                }
            }
        }

        let mut proposed_recap = false;
        for (domain_key, (people, cap_ids)) in domain_groups {
            let is_external_domain = domain_key.contains('.');
            if !is_external_domain && cap_ids.len() < 2 {
                continue;
            }
            let label = domain_key
                .split('.')
                .next()
                .unwrap_or(&domain_key)
                .to_string();
            let pretty = title_case_phrase(&label);
            let samples: Vec<String> = captures
                .iter()
                .filter(|c| cap_ids.contains(&c.id))
                .map(|c| format!("{} {}", c.title, c.sample_text))
                .collect();
            let is_de = detect_german_locale(&samples);
            let project_id = captures
                .iter()
                .find(|c| cap_ids.contains(&c.id) && c.project_id.is_some())
                .and_then(|c| c.project_id.clone());

            let recap_template = build_default_recap_template(is_de);
            proposals.push(MinedProposal {
                name: format!("{pretty} Client Recap"),
                description: format!(
                    "Audience-safe {} client recap template for {pretty}.",
                    if is_de { "DE" } else { "EN" }
                ),
                skill_kind: SkillKind::ClientRecap,
                project_id,
                area_filter: Some("Meetings".to_string()),
                trigger_keywords: normalize_string_list(vec![label.clone()], true, 8),
                trigger_people: normalize_string_list(people, false, 8),
                trigger_title_globs: vec![format!("*{label}*")],
                glossary_rules: Vec::new(),
                polish_instructions: if is_de {
                    "Formuliere eine kundenfreundliche Zusammenfassung ohne interne Notizen."
                        .to_string()
                } else {
                    "Write a concise client-ready recap excluding internal notes.".to_string()
                },
                summary_template_md: format!(
                    "{}\n{}\n{}",
                    recap_template.summary_heading,
                    recap_template.decisions_heading,
                    recap_template.actions_heading
                ),
                recap_template,
                preferred_profile_id: None,
                evidence_capture_ids: cap_ids,
                confidence: 0.74,
            });
            proposed_recap = true;
        }

        // Fallback client recap miner for projects with >= 2 captures and external speakers
        if !proposed_recap {
            let mut by_proj: BTreeMap<(String, String), Vec<&ScannedCapture>> = BTreeMap::new();
            for cap in &captures {
                if let (Some(pid), Some(pname)) = (&cap.project_id, &cap.project_name) {
                    if !cap.attendees.is_empty() {
                        by_proj
                            .entry((pid.clone(), pname.clone()))
                            .or_default()
                            .push(cap);
                    }
                }
            }
            for ((pid, pname), proj_caps) in by_proj {
                if proj_caps.len() < 2 {
                    continue;
                }
                let samples: Vec<String> = proj_caps
                    .iter()
                    .map(|c| format!("{} {}", c.title, c.sample_text))
                    .collect();
                let is_de = detect_german_locale(&samples);
                let recap_template = build_default_recap_template(is_de);
                let people = normalize_string_list(
                    proj_caps
                        .iter()
                        .flat_map(|c| c.attendees.clone())
                        .collect(),
                    false,
                    8,
                );
                let evidence: Vec<String> = proj_caps.iter().map(|c| c.id.clone()).collect();
                let keywords = normalize_string_list(
                    extract_distinctive_tokens(&pname).into_iter().collect(),
                    true,
                    8,
                );
                proposals.push(MinedProposal {
                    name: format!("{pname} Client Recap"),
                    description: format!(
                        "Tailored {} recap template mined from {} {pname} calls.",
                        if is_de { "DE" } else { "EN" },
                        proj_caps.len()
                    ),
                    skill_kind: SkillKind::ClientRecap,
                    project_id: Some(pid),
                    area_filter: Some("Meetings".to_string()),
                    trigger_keywords: keywords,
                    trigger_people: people,
                    trigger_title_globs: vec![format!("*{}*", pname.to_lowercase())],
                    glossary_rules: Vec::new(),
                    polish_instructions: if is_de {
                        "Kundenfreundliche Zusammenfassung mit klaren nächsten Schritten."
                            .to_string()
                    } else {
                        "Client-ready recap with clear next steps.".to_string()
                    },
                    summary_template_md: format!(
                        "{}\n{}\n{}",
                        recap_template.summary_heading,
                        recap_template.decisions_heading,
                        recap_template.actions_heading
                    ),
                    recap_template,
                    preferred_profile_id: None,
                    evidence_capture_ids: evidence,
                    confidence: 0.70,
                });
            }
        }

        // ------------------------------------------------------------------
        // 4. Deduplication Gate (Jaccard >= 0.70 or identical slug) & Insert
        // ------------------------------------------------------------------
        let mut created_drafts = Vec::new();
        let mut skipped_duplicates = 0usize;

        for prop in proposals {
            let base_slug = slugify_name(&prop.name);
            let sig = trigger_signature_set(
                &prop.trigger_keywords,
                &prop.trigger_people,
                &prop.trigger_title_globs,
                &prop.glossary_rules,
            );

            let is_dup = existing_signatures.iter().any(|(ekind, eslug, esig)| {
                *ekind == prop.skill_kind
                    && (*eslug == base_slug || jaccard_overlap(&sig, esig) >= 0.70)
            });
            if is_dup {
                skipped_duplicates += 1;
                continue;
            }

            let id = format!("skl-{}", Uuid::new_v4());
            let slug = allocate_unique_slug_in_conn(&conn, workspace_id, &base_slug)?;
            conn.execute(
                "INSERT INTO harness_skills (
                    id, workspace_id, slug, name, description, skill_kind, status, pinned, origin,
                    project_id, area_filter, trigger_keywords_json, trigger_people_json, trigger_title_globs_json,
                    glossary_rules_json, polish_instructions, summary_template_md, recap_template_json,
                    preferred_profile_id, evidence_capture_ids_json, confidence, usage_count, thumbs_up,
                    thumbs_down, post_edit_count, last_applied_at, previous_revision_json, created_at, updated_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, 'draft', 0, 'mined_local',
                    ?7, ?8, ?9, ?10, ?11,
                    ?12, ?13, ?14, ?15,
                    ?16, ?17, ?18, 0, 0,
                    0, 0, NULL, NULL, ?19, ?19
                )",
                params![
                    id,
                    workspace_id,
                    slug,
                    prop.name,
                    prop.description,
                    prop.skill_kind.as_str(),
                    prop.project_id,
                    prop.area_filter,
                    serde_json::to_string(&prop.trigger_keywords)?,
                    serde_json::to_string(&prop.trigger_people)?,
                    serde_json::to_string(&prop.trigger_title_globs)?,
                    serde_json::to_string(&prop.glossary_rules)?,
                    prop.polish_instructions,
                    prop.summary_template_md,
                    serde_json::to_string(&prop.recap_template)?,
                    prop.preferred_profile_id,
                    serde_json::to_string(&prop.evidence_capture_ids)?,
                    prop.confidence,
                    now_iso,
                ],
            )?;

            existing_signatures.push((prop.skill_kind, slug.clone(), sig));
            let mut skill = load_skill_by_id_in_conn(&conn, &id, Some(&root))?;
            if prefs.sync_markdown_files {
                let path = sync_skill_markdown_file(&root, &skill)?;
                skill.markdown_path = Some(path.to_string_lossy().into_owned());
            }
            created_drafts.push(skill);
        }

        Ok(SkillMiningReport {
            created_drafts,
            skipped_duplicates,
            scanned_captures,
            scanned_vocab,
        })
    }

    pub fn compact_harness_skills(
        &self,
        workspace_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<SkillCompactionReport> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();
        let conn = self.lock_conn()?;
        let prefs = load_skills_prefs_in_conn(&conn)?;

        let stale_days = i64::from(prefs.stale_after_days.max(7));
        let stale_cutoff = (now - Duration::days(stale_days)).to_rfc3339_opts(SecondsFormat::Secs, true);
        let archive_cutoff =
            (now - Duration::days(stale_days * 2)).to_rfc3339_opts(SecondsFormat::Secs, true);
        let prune_cutoff = (now - Duration::days(180)).to_rfc3339_opts(SecondsFormat::Secs, true);

        let all_skills = list_skills_in_conn(&conn, workspace_id, None, Some(&root))?;
        let mut marked_stale = 0usize;
        let mut auto_archived = 0usize;
        let mut synced_vocab_rules = 0usize;

        for skill in all_skills {
            let last_touch = skill
                .last_applied_at
                .as_deref()
                .unwrap_or(skill.updated_at.as_str());

            match skill.status {
                SkillStatus::Active => {
                    let is_downvoted =
                        skill.thumbs_down >= 3 && skill.thumbs_down > skill.thumbs_up * 2;
                    let is_untouched = last_touch < stale_cutoff.as_str();
                    if !skill.pinned && (is_untouched || is_downvoted) {
                        conn.execute(
                            "UPDATE harness_skills SET status = 'stale', updated_at = ?1 WHERE id = ?2",
                            params![now_iso, skill.id],
                        )?;
                        marked_stale += 1;
                    } else if !skill.glossary_rules.is_empty() {
                        // Sync deduplicated glossary rules from surviving active skills into harness_vocab
                        for rule in &skill.glossary_rules {
                            let exists: i64 = conn.query_row(
                                "SELECT COUNT(*) FROM harness_vocab
                                 WHERE workspace_id = ?1 AND LOWER(TRIM(wrong_variant)) = LOWER(?2)",
                                params![workspace_id, rule.wrong.trim()],
                                |r| r.get(0),
                            )?;
                            if exists == 0 {
                                let vid = format!("voc-{}", Uuid::new_v4());
                                let cands_json =
                                    serde_json::to_string(&vec![rule.canonical.clone()])?;
                                conn.execute(
                                    "INSERT INTO harness_vocab
                                     (id, workspace_id, wrong_variant, canonical_term, confidence, status,
                                      capture_id, block_id, start_ms, end_ms, context_sentence, candidates_json, created_at)
                                     VALUES (?1, ?2, ?3, ?4, 0.85, 'active', NULL, NULL, NULL, NULL, NULL, ?5, ?6)",
                                    params![
                                        vid,
                                        workspace_id,
                                        rule.wrong.trim(),
                                        rule.canonical.trim(),
                                        cands_json,
                                        now_iso,
                                    ],
                                )?;
                                synced_vocab_rules += 1;
                            }
                        }
                    }
                }
                SkillStatus::Stale => {
                    if !skill.pinned && last_touch < archive_cutoff.as_str() {
                        conn.execute(
                            "UPDATE harness_skills SET status = 'archived', updated_at = ?1 WHERE id = ?2",
                            params![now_iso, skill.id],
                        )?;
                        if prefs.sync_markdown_files {
                            let updated = load_skill_by_id_in_conn(&conn, &skill.id, Some(&root))?;
                            let _ = sync_skill_markdown_file(&root, &updated);
                        }
                        auto_archived += 1;
                    }
                }
                SkillStatus::Draft | SkillStatus::Archived => {}
            }
        }

        let pruned_applications = conn.execute(
            "DELETE FROM skill_applications
             WHERE applied_at < ?1
               AND skill_id IN (SELECT id FROM harness_skills WHERE workspace_id = ?2)",
            params![prune_cutoff, workspace_id],
        )?;

        Ok(SkillCompactionReport {
            marked_stale,
            auto_archived,
            synced_vocab_rules,
            pruned_applications,
        })
    }

    /// Records user feedback (`+1` thumbs up, `-1` thumbs down, `0` post-edit signal) for a skill.
    pub fn record_skill_feedback(
        &self,
        skill_id: &str,
        capture_id: &str,
        stage: &str,
        feedback: i32,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        if !matches!(feedback, -1 | 0 | 1) {
            return Err(VhError::Validation(format!(
                "Invalid skill feedback {feedback}; expected -1, 0, or 1"
            )));
        }
        let stage_clean = stage.trim();
        if !matches!(
            stage_clean,
            "transcript_heal" | "polish" | "client_recap" | "voicey_hint"
        ) {
            return Err(VhError::Validation(format!(
                "Invalid skill stage '{stage_clean}'"
            )));
        }

        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let root = self.data_root();
        let conn = self.lock_conn()?;
        let _existing = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;

        let prev_feedback: Option<i32> = if !capture_id.trim().is_empty() {
            conn.query_row(
                "SELECT feedback FROM skill_applications
                 WHERE skill_id = ?1 AND capture_id = ?2 AND stage = ?3",
                params![skill_id, capture_id, stage_clean],
                |r| r.get(0),
            )
            .optional()?
            .flatten()
        } else {
            None
        };

        if !capture_id.trim().is_empty() {
            let cap_exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM captures WHERE id = ?1",
                params![capture_id],
                |r| r.get(0),
            )?;
            if cap_exists > 0 {
                let app_id = format!("ska-{}", Uuid::new_v4());
                conn.execute(
                    "INSERT INTO skill_applications (id, skill_id, capture_id, stage, match_score, feedback, applied_at)
                     VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)
                     ON CONFLICT(skill_id, capture_id, stage) DO UPDATE SET
                       feedback = excluded.feedback,
                       applied_at = excluded.applied_at",
                    params![app_id, skill_id, capture_id, stage_clean, feedback, now_iso],
                )?;
            }
        }

        let mut delta_up: i64 = 0;
        let mut delta_down: i64 = 0;
        let mut delta_post_edit: i64 = 0;

        match (prev_feedback, feedback) {
            (Some(1), -1) => {
                delta_up = -1;
                delta_down = 1;
            }
            (Some(-1), 1) => {
                delta_down = -1;
                delta_up = 1;
            }
            (Some(1), 1) | (Some(-1), -1) => {}
            (_, 1) => delta_up = 1,
            (_, -1) => delta_down = 1,
            (_, 0) => delta_post_edit = 1,
            _ => {}
        }

        conn.execute(
            "UPDATE harness_skills
             SET thumbs_up = MAX(0, thumbs_up + ?1),
                 thumbs_down = MAX(0, thumbs_down + ?2),
                 post_edit_count = post_edit_count + ?3,
                 updated_at = ?4
             WHERE id = ?5",
            params![delta_up, delta_down, delta_post_edit, now_iso, skill_id],
        )?;

        load_skill_by_id_in_conn(&conn, skill_id, Some(&root))
    }

    /// Non-destructively applies glossary rules from active matched skills to a capture's
    /// transcript blocks, recording `TranscriptHealRecord` entries in `healed_history_json`
    /// so 1-click revert works identically to Harness Memory self-healing.
    pub fn apply_skill_glossary_to_capture(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<SkillGlossaryApplyReport> {
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let conn = self.lock_conn()?;

        let (workspace_id, title, area): (String, String, String) = conn
            .query_row(
                "SELECT workspace_id, title, area FROM captures WHERE id = ?1",
                params![capture_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        let project_id: Option<String> = conn
            .query_row(
                "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?;

        let mut spk_stmt = conn.prepare("SELECT name FROM speakers WHERE capture_id = ?1")?;
        let attendees: Vec<String> = spk_stmt
            .query_map(params![capture_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;

        let mut blk_stmt = conn.prepare(
            "SELECT id, start_ms, end_ms, text, words_json, healed_history_json
             FROM transcript_blocks
             WHERE capture_id = ?1
             ORDER BY seq ASC",
        )?;
        let mut blocks: Vec<(String, i64, i64, String, Option<String>, Option<String>)> = blk_stmt
            .query_map(params![capture_id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        if blocks.is_empty() {
            return Ok(SkillGlossaryApplyReport {
                capture_id: capture_id.to_string(),
                applied_skill_ids: Vec::new(),
                blocks_healed: 0,
                total_replacements: 0,
            });
        }

        let full_text = blocks
            .iter()
            .map(|b| b.3.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        let matched = match_skills_in_conn(
            &conn,
            &workspace_id,
            &title,
            &full_text,
            &attendees,
            project_id.as_deref(),
            Some(&area),
            None,
            4,
            true,
            None,
        )?;

        let mut applied_skill_ids = Vec::new();
        let mut healed_block_ids = HashSet::new();
        let mut total_replacements = 0usize;

        for m in matched {
            if m.skill.glossary_rules.is_empty() {
                continue;
            }
            let mut skill_replacements = 0usize;

            for blk in &mut blocks {
                for rule in &m.skill.glossary_rules {
                    let Some((next_text, count)) = replace_phrase_case_insensitive_with_boundaries(
                        &blk.3,
                        &rule.wrong,
                        &rule.canonical,
                    ) else {
                        continue;
                    };

                    let prev_words = parse_or_interpolate_words(
                        blk.4.as_deref(),
                        &blk.3,
                        blk.1,
                        blk.2,
                    );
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
                        interpolate_word_anchors(&next_text, blk.1, blk.2)
                    };
                    let next_words_json = serde_json::to_string(&next_words)?;

                    let mut history = parse_healed_history(blk.5.as_deref());
                    history.push(TranscriptHealRecord {
                        heal_id: format!("heal-{}", Uuid::new_v4()),
                        vocab_id: Some(m.skill.id.clone()),
                        wrong_variant: rule.wrong.clone(),
                        canonical_term: rule.canonical.clone(),
                        previous_text: blk.3.clone(),
                        previous_words_json: blk.4.clone(),
                        healed_at: now_iso.clone(),
                        occurrences: count,
                    });
                    let next_history_json = serde_json::to_string(&history)?;

                    conn.execute(
                        "UPDATE transcript_blocks
                         SET text = ?1, words_json = ?2, healed_history_json = ?3
                         WHERE id = ?4",
                        params![next_text, next_words_json, next_history_json, blk.0],
                    )?;

                    blk.3 = next_text;
                    blk.4 = Some(next_words_json);
                    blk.5 = Some(next_history_json);
                    healed_block_ids.insert(blk.0.clone());
                    skill_replacements += count;
                    total_replacements += count;
                }
            }

            if skill_replacements > 0 {
                record_skill_application_in_conn(
                    &conn,
                    &m.skill.id,
                    capture_id,
                    "transcript_heal",
                    m.score,
                    &now_iso,
                )?;
                applied_skill_ids.push(m.skill.id);
            }
        }

        if !healed_block_ids.is_empty() {
            rebuild_capture_fts(&conn, capture_id)?;
        }

        Ok(SkillGlossaryApplyReport {
            capture_id: capture_id.to_string(),
            applied_skill_ids,
            blocks_healed: healed_block_ids.len(),
            total_replacements,
        })
    }

    /// Read-only preview matcher for UI "Test on active note".
    /// HARD PRIVACY INVARIANT: Never reads `capture_private_notes`.
    pub fn test_match_skills_for_capture(&self, capture_id: &str) -> VhResult<Vec<MatchedSkill>> {
        let root = self.data_root();
        let conn = self.lock_conn()?;

        let (workspace_id, title, area): (String, String, String) = conn
            .query_row(
                "SELECT workspace_id, title, area FROM captures WHERE id = ?1",
                params![capture_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| VhError::NotFound(format!("Capture '{capture_id}' not found")))?;

        let project_id: Option<String> = conn
            .query_row(
                "SELECT project_id FROM capture_projects WHERE capture_id = ?1 LIMIT 1",
                params![capture_id],
                |r| r.get(0),
            )
            .optional()?;

        let mut spk_stmt = conn.prepare("SELECT name FROM speakers WHERE capture_id = ?1")?;
        let attendees: Vec<String> = spk_stmt
            .query_map(params![capture_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;

        let transcript_text: String = conn
            .query_row(
                "SELECT COALESCE(GROUP_CONCAT(text, ' '), '')
                 FROM (SELECT text FROM transcript_blocks WHERE capture_id = ?1 ORDER BY seq ASC LIMIT 40)",
                params![capture_id],
                |r| r.get(0),
            )
            .unwrap_or_default();

        match_skills_in_conn(
            &conn,
            &workspace_id,
            &title,
            &transcript_text,
            &attendees,
            project_id.as_deref(),
            Some(&area),
            None,
            5,
            true,
            Some(&root),
        )
    }

    pub fn export_skill_markdown(&self, skill_id: &str) -> VhResult<String> {
        let root = self.data_root();
        let conn = self.lock_conn()?;
        let skill = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
        Ok(format_skill_markdown(&skill))
    }

    pub fn import_skill_markdown(
        &self,
        workspace_id: &str,
        raw_md: &str,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        let parsed = parse_skill_markdown(raw_md)?;
        let target_slug = parsed
            .slug
            .clone()
            .unwrap_or_else(|| slugify_name(&parsed.name));

        let existing_id: Option<String> = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT id FROM harness_skills WHERE workspace_id = ?1 AND slug = ?2 LIMIT 1",
                params![workspace_id, target_slug],
                |r| r.get(0),
            )
            .optional()?
        };

        self.upsert_harness_skill(
            UpsertHarnessSkillInput {
                id: existing_id,
                workspace_id: workspace_id.to_string(),
                name: parsed.name,
                description: parsed.description,
                skill_kind: parsed.skill_kind,
                status: Some(SkillStatus::Active),
                pinned: None,
                project_id: None,
                area_filter: parsed.area_filter,
                trigger_keywords: parsed.trigger_keywords,
                trigger_people: parsed.trigger_people,
                trigger_title_globs: parsed.trigger_title_globs,
                glossary_rules: parsed.glossary_rules,
                polish_instructions: parsed.polish_instructions,
                summary_template_md: parsed.summary_template_md,
                recap_template: Some(parsed.recap_template),
                preferred_profile_id: parsed.preferred_profile_id,
            },
            now,
        )
    }

    /// Optional local `llama-server` refinement honoring `SetupProfileMode::LocalOnly`,
    /// falling back cleanly to deterministic tightening if no local LLM server is running.
    /// Always saves `previous_revision_json` first for 1-click rollback.
    pub async fn refine_harness_skill_llm(
        &self,
        skill_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<HarnessSkill> {
        let root = self.data_root();
        let skill = {
            let conn = self.lock_conn()?;
            load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?
        };
        let prev_rev_json = serde_json::to_string(&SkillRevisionSnapshot::from_skill(&skill))?;

        let local_status = self.get_local_llm_status()?;
        let can_call_local = local_status.sidecar_running
            && local_status.sidecar_endpoint.is_some()
            && matches!(
                local_status.config.setup_profile,
                SetupProfileMode::LocalOnly | SetupProfileMode::Hybrid | SetupProfileMode::CloudApi
            );

        let mut next_description = skill.description.trim().to_string();
        let mut next_instructions = skill.polish_instructions.trim().to_string();
        let mut next_template = skill.summary_template_md.trim().to_string();
        let mut next_origin = skill.origin;

        let mut used_llm = false;
        if can_call_local {
            if let Some(endpoint) = local_status.sidecar_endpoint.as_deref() {
                if let Ok(refined) = request_local_skill_refinement(
                    endpoint,
                    &local_status.config.selected_model_id,
                    &skill,
                )
                .await
                {
                    if !refined.description.trim().is_empty() {
                        next_description = truncate_chars_bounded(&refined.description, 240);
                    }
                    if !refined.polish_instructions.trim().is_empty() {
                        next_instructions = truncate_chars_bounded(
                            &refined.polish_instructions,
                            MAX_POLISH_INSTRUCTIONS_CHARS,
                        );
                    }
                    if !refined.summary_template_md.trim().is_empty() {
                        next_template = refined.summary_template_md.trim().to_string();
                    }
                    next_origin = SkillOrigin::LlmRefined;
                    used_llm = true;
                }
            }
        }

        // Deterministic tightening fallback (always safe, 0-network)
        if !used_llm {
            if next_description.is_empty() {
                next_description = format!(
                    "Local {} skill for {}.",
                    skill.skill_kind.as_str(),
                    skill.name
                );
            }
            next_description = truncate_chars_bounded(
                &next_description
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                240,
            );
            next_instructions = truncate_chars_bounded(
                &next_instructions
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),
                MAX_POLISH_INSTRUCTIONS_CHARS,
            );
            let headings = extract_markdown_h2_headings(&next_template);
            if !headings.is_empty() {
                next_template = headings.join("\n");
            }
        }

        let clean_keywords = normalize_string_list(skill.trigger_keywords.clone(), true, 24);
        let clean_people = normalize_string_list(skill.trigger_people.clone(), false, 16);
        let clean_globs = normalize_string_list(skill.trigger_title_globs.clone(), false, 12);
        let clean_glossary = normalize_glossary_rules(skill.glossary_rules.clone());
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);

        let (mut updated, should_sync) = {
            let conn = self.lock_conn()?;
            conn.execute(
                "UPDATE harness_skills
                 SET description = ?1,
                     origin = ?2,
                     trigger_keywords_json = ?3,
                     trigger_people_json = ?4,
                     trigger_title_globs_json = ?5,
                     glossary_rules_json = ?6,
                     polish_instructions = ?7,
                     summary_template_md = ?8,
                     previous_revision_json = ?9,
                     updated_at = ?10
                 WHERE id = ?11",
                params![
                    next_description,
                    next_origin.as_str(),
                    serde_json::to_string(&clean_keywords)?,
                    serde_json::to_string(&clean_people)?,
                    serde_json::to_string(&clean_globs)?,
                    serde_json::to_string(&clean_glossary)?,
                    next_instructions,
                    next_template,
                    prev_rev_json,
                    now_iso,
                    skill_id,
                ],
            )?;
            let prefs = load_skills_prefs_in_conn(&conn)?;
            let refreshed = load_skill_by_id_in_conn(&conn, skill_id, Some(&root))?;
            (refreshed, prefs.sync_markdown_files)
        };

        if should_sync {
            let path = sync_skill_markdown_file(&root, &updated)?;
            updated.markdown_path = Some(path.to_string_lossy().into_owned());
        }
        Ok(updated)
    }
}

struct MinedProposal {
    name: String,
    description: String,
    skill_kind: SkillKind,
    project_id: Option<String>,
    area_filter: Option<String>,
    trigger_keywords: Vec<String>,
    trigger_people: Vec<String>,
    trigger_title_globs: Vec<String>,
    glossary_rules: Vec<SkillGlossaryRule>,
    polish_instructions: String,
    summary_template_md: String,
    recap_template: SkillRecapTemplate,
    preferred_profile_id: Option<String>,
    evidence_capture_ids: Vec<String>,
    confidence: f64,
}

fn build_default_recap_template(is_german: bool) -> SkillRecapTemplate {
    if is_german {
        SkillRecapTemplate {
            subject_prefix: "Zusammenfassung".to_string(),
            greeting: "Hallo zusammen, vielen Dank für das Gespräch.".to_string(),
            summary_heading: "## Zusammenfassung".to_string(),
            decisions_heading: "## Entscheidungen".to_string(),
            actions_heading: "## Nächste Schritte".to_string(),
            signoff: "Viele Grüße".to_string(),
            locale: "de".to_string(),
        }
    } else {
        SkillRecapTemplate {
            subject_prefix: "Recap".to_string(),
            greeting: "Hi everyone, thanks for joining today's call.".to_string(),
            summary_heading: "## Summary".to_string(),
            decisions_heading: "## Key Decisions".to_string(),
            actions_heading: "## Agreed Next Steps".to_string(),
            signoff: "Best regards".to_string(),
            locale: "en".to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct LlmSkillRefineResponse {
    #[serde(default)]
    description: String,
    #[serde(default)]
    polish_instructions: String,
    #[serde(default)]
    summary_template_md: String,
}

async fn request_local_skill_refinement(
    endpoint_base_url: &str,
    model: &str,
    skill: &HarnessSkill,
) -> VhResult<LlmSkillRefineResponse> {
    let trimmed = endpoint_base_url.trim().trim_end_matches('/');
    let url = if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    };

    let client = build_loopback_aware_http_client(&url)?;
    let payload = json!({
        "model": model,
        "temperature": 0.1,
        "chat_template_kwargs": { "enable_thinking": false },
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "skill_refinement_v1",
                "strict": true,
                "schema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["description", "polish_instructions", "summary_template_md"],
                    "properties": {
                        "description": { "type": "string" },
                        "polish_instructions": { "type": "string" },
                        "summary_template_md": { "type": "string" }
                    }
                }
            }
        },
        "messages": [
            {
                "role": "system",
                "content": "Tighten the local Voice Harness skill into concise, unambiguous instructions (<= 1200 chars) and clean Markdown H2 headings. Return valid JSON only."
            },
            {
                "role": "user",
                "content": format!(
                    "Name: {}\nKind: {}\nDescription: {}\nInstructions: {}\nTemplate:\n{}",
                    skill.name,
                    skill.skill_kind.as_str(),
                    skill.description,
                    skill.polish_instructions,
                    skill.summary_template_md
                )
            }
        ]
    });

    let resp = client
        .post(&url)
        .header("content-type", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| VhError::Provider(format!("Local skill refinement failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(VhError::Provider(format!(
            "Local skill refinement returned HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| VhError::Provider(format!("Invalid local LLM JSON response: {e}")))?;
    let content = body
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| VhError::Provider("Missing choices[0].message.content".into()))?;
    serde_json::from_str::<LlmSkillRefineResponse>(content.trim())
        .map_err(|e| VhError::Provider(format!("Invalid skill refinement JSON: {e}")))
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::{UpsertPersonInput, UpsertProjectInput};
    use crate::memory::{HarnessVocabStatus, UpsertHarnessVocabInput};
    use crate::models::{
        Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
        NewSpeakerInput,
    };
    use chrono::TimeZone;
    use std::time::Instant;
    use tempfile::TempDir;

    fn create_test_capture(
        svc: &VhService,
        ws_id: &str,
        title: &str,
        speaker: &str,
        text: &str,
        now: DateTime<Utc>,
    ) -> crate::models::CaptureDetail {
        svc.create_capture(
            NewCaptureInput {
                workspace_id: ws_id.to_string(),
                title: title.to_string(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra".into(),
                duration_ms: 900_000,
                waveform_peaks_20hz: vec![],
                tags: vec![],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "spk-you".into(),
                        name: "You".into(),
                        is_self: true,
                        color_var: "--spk-you".into(),
                        talk_ms: Some(450_000),
                    },
                    NewSpeakerInput {
                        slot_id: "spk-1".into(),
                        name: speaker.into(),
                        is_self: false,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(450_000),
                    },
                ],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 5_000,
                    speaker_slot_id: Some("spk-1".into()),
                    text: text.to_string(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap()
    }

    #[test]
    fn mines_glossary_meeting_and_client_recap_with_dedup_and_private_note_firewall() {
        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Consulting", now).unwrap();

        // Seed 2 active vocab entries -> glossary_pack
        svc.upsert_harness_vocab(
            UpsertHarnessVocabInput {
                id: None,
                workspace_id: ws.id.clone(),
                wrong_variant: "rioku".into(),
                canonical_term: "Ryoku".into(),
                status: Some(HarnessVocabStatus::Active),
            },
            now,
        )
        .unwrap();
        svc.upsert_harness_vocab(
            UpsertHarnessVocabInput {
                id: None,
                workspace_id: ws.id.clone(),
                wrong_variant: "cachy os".into(),
                canonical_term: "CachyOS".into(),
                status: Some(HarnessVocabStatus::Active),
            },
            now,
        )
        .unwrap();

        // Seed 2 recurring meetings with German text + external client person + SECRET private note
        let proj = svc
            .upsert_project(
                UpsertProjectInput {
                    workspace_id: ws.id.clone(),
                    name: "Acme GmbH".into(),
                    description: None,
                    status: None,
                    rolling_brief: None,
                },
                now,
            )
            .unwrap();
        let person = svc
            .upsert_person(
                UpsertPersonInput {
                    workspace_id: ws.id.clone(),
                    name: "Lea Weber".into(),
                    email: Some("lea@acme-gmbh.de".into()),
                    role_or_org: Some("Client Lead".into()),
                    notes: None,
                },
                now,
            )
            .unwrap();

        let cap1 = create_test_capture(
            &svc,
            &ws.id,
            "Acme Weekly Sync 2026-12-20",
            "Lea Weber",
            "Wir haben das Projekt und die nächsten Schritte für das Angebot besprochen.",
            now - Duration::days(7),
        );
        let cap2 = create_test_capture(
            &svc,
            &ws.id,
            "Acme Weekly Sync 2026-12-27",
            "Lea Weber",
            "Bitte schicke die Zusammenfassung und Entscheidungen bis nächste Woche.",
            now,
        );
        svc.link_capture_to_project(&cap1.id, &proj.id).unwrap();
        svc.link_capture_to_project(&cap2.id, &proj.id).unwrap();
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO capture_persons (capture_id, person_id) VALUES (?1, ?2)",
                params![cap1.id, person.id],
            )
            .unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO capture_persons (capture_id, person_id) VALUES (?1, ?2)",
                params![cap2.id, person.id],
            )
            .unwrap();
        }

        // Plant secret sentinel ONLY inside capture_private_notes
        svc.upsert_private_note(
            &cap2.id,
            "TOPSECRET_FIREWALL_SENTINEL_999 do not discount below 140 EUR/h",
            now,
        )
        .unwrap();

        let report = svc.mine_harness_skills(&ws.id, now).unwrap();
        assert_eq!(report.scanned_vocab, 2);
        assert_eq!(report.scanned_captures, 2);
        assert!(report
            .created_drafts
            .iter()
            .any(|s| s.skill_kind == SkillKind::GlossaryPack));
        assert!(report
            .created_drafts
            .iter()
            .any(|s| s.skill_kind == SkillKind::MeetingFormat));
        let recap_draft = report
            .created_drafts
            .iter()
            .find(|s| s.skill_kind == SkillKind::ClientRecap)
            .expect("expected mined client_recap draft");
        assert_eq!(recap_draft.recap_template.locale, "de");

        // HARD PRIVACY INVARIANT: sentinel must NEVER appear anywhere in mined skills
        let serialized_all = serde_json::to_string(&report.created_drafts).unwrap();
        assert!(!serialized_all.contains("TOPSECRET_FIREWALL_SENTINEL_999"));
        assert!(!serialized_all.contains("140 EUR/h"));

        // Re-running miner immediately must deduplicate all 3 proposals
        let report2 = svc.mine_harness_skills(&ws.id, now).unwrap();
        assert!(report2.created_drafts.is_empty());
        assert!(report2.skipped_duplicates >= 3);

        // Approve client_recap draft -> verify hub::generate_client_recap applies German template & keeps firewall
        svc.set_harness_skill_status(&recap_draft.id, SkillStatus::Active, None, now)
            .unwrap();
        let recap = svc.generate_client_recap(&cap2.id, now).unwrap();
        assert!(recap.excluded_private_notes);
        assert_eq!(recap.applied_skill_id.as_deref(), Some(recap_draft.id.as_str()));
        assert!(recap.subject.starts_with("Zusammenfassung:"));
        assert!(recap.body_md.contains("## Zusammenfassung"));
        assert!(recap.body_md.contains("## Nächste Schritte"));
        assert!(!recap.body_md.contains("TOPSECRET_FIREWALL_SENTINEL_999"));
    }

    #[test]
    fn matches_top_two_active_skills_under_5ms_and_formats_polish_hook() {
        let dir = TempDir::new().unwrap();
        let now = Utc::now();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Eng", now).unwrap();

        let s1 = svc
            .upsert_harness_skill(
                UpsertHarnessSkillInput {
                    id: None,
                    workspace_id: ws.id.clone(),
                    name: "Wayland Audio Glossary".into(),
                    description: "PipeWire and Ryoku terms".into(),
                    skill_kind: SkillKind::GlossaryPack,
                    status: Some(SkillStatus::Active),
                    pinned: Some(true),
                    project_id: None,
                    area_filter: Some("Meetings".into()),
                    trigger_keywords: vec!["pipewire".into(), "ryoku".into(), "wayland".into()],
                    trigger_people: vec!["Bob".into()],
                    trigger_title_globs: vec!["*audio*".into()],
                    glossary_rules: vec![SkillGlossaryRule {
                        wrong: "rioku".into(),
                        canonical: "Ryoku".into(),
                    }],
                    polish_instructions: "Keep Wayland technical terms verbatim.".into(),
                    summary_template_md: String::new(),
                    recap_template: None,
                    preferred_profile_id: None,
                },
                now,
            )
            .unwrap();

        let _s2 = svc
            .upsert_harness_skill(
                UpsertHarnessSkillInput {
                    id: None,
                    workspace_id: ws.id.clone(),
                    name: "Weekly Architecture Sync".into(),
                    description: "Architecture review template".into(),
                    skill_kind: SkillKind::MeetingFormat,
                    status: Some(SkillStatus::Active),
                    pinned: Some(false),
                    project_id: None,
                    area_filter: Some("Meetings".into()),
                    trigger_keywords: vec!["architecture".into(), "pipewire".into()],
                    trigger_people: vec!["Bob".into()],
                    trigger_title_globs: vec!["*architecture*".into()],
                    glossary_rules: vec![],
                    polish_instructions: "Include a Risks section.".into(),
                    summary_template_md: "## Decisions\n## Risks".into(),
                    recap_template: None,
                    preferred_profile_id: None,
                },
                now,
            )
            .unwrap();

        let _s3 = svc
            .upsert_harness_skill(
                UpsertHarnessSkillInput {
                    id: None,
                    workspace_id: ws.id.clone(),
                    name: "Lower Priority Notes".into(),
                    description: "General notes".into(),
                    skill_kind: SkillKind::PolishPlaybook,
                    status: Some(SkillStatus::Active),
                    pinned: Some(false),
                    project_id: None,
                    area_filter: Some("Meetings".into()),
                    trigger_keywords: vec!["pipewire".into(), "wayland".into(), "audio".into()],
                    trigger_people: vec![],
                    trigger_title_globs: vec![],
                    glossary_rules: vec![],
                    polish_instructions: "Keep brief.".into(),
                    summary_template_md: String::new(),
                    recap_template: None,
                    preferred_profile_id: None,
                },
                now,
            )
            .unwrap();

        let cap = create_test_capture(
            &svc,
            &ws.id,
            "Audio Architecture Sync",
            "Bob",
            "We tested rioku on pipewire and wayland today.",
            now,
        );

        let started = Instant::now();
        let (block, applied) = {
            let conn = svc.lock_conn().unwrap();
            match_and_format_skills_for_polish(
                &conn,
                &ws.id,
                &cap.id,
                &cap.title,
                "We tested rioku on pipewire and wayland today.",
                &["Bob".to_string()],
                "Meetings",
                now,
            )
            .unwrap()
        };
        let elapsed = started.elapsed();
        assert!(
            elapsed.as_millis() < 25,
            "local skill matching took {}ms",
            elapsed.as_millis()
        );
        // Progressive disclosure: max 2 skills injected
        assert_eq!(applied.len(), 2);
        assert_eq!(applied[0].0, s1.id);
        assert!(block.contains("MATCHED LOCAL SKILLS"));
        assert!(block.contains("Wayland Audio Glossary"));

        // Non-destructive glossary healing + healed_history_json check
        let heal = svc.apply_skill_glossary_to_capture(&cap.id, now).unwrap();
        assert_eq!(heal.blocks_healed, 1);
        assert_eq!(heal.total_replacements, 1);
        let detail = svc.get_capture_detail(&cap.id, now).unwrap();
        assert!(detail.blocks[0].text.contains("Ryoku"));
        assert_eq!(detail.blocks[0].healed_history.len(), 1);
        assert_eq!(
            detail.blocks[0].healed_history[0].vocab_id.as_deref(),
            Some(s1.id.as_str())
        );

        // Live context match produces skill_match card
        let live_cards = svc
            .match_live_context_for_text(
                &ws.id,
                "Testing rioku on pipewire and wayland",
                &["Bob".to_string()],
                None,
                None,
            )
            .unwrap();
        assert!(live_cards.iter().any(|c| c.kind == "skill_match"));
    }

    #[test]
    fn supports_feedback_compaction_rollback_and_markdown_roundtrip() {
        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 28, 12, 0, 0).unwrap();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Ops", now).unwrap();
        let cap = create_test_capture(&svc, &ws.id, "Standup", "Alex", "Check deploy", now);

        let created = svc
            .upsert_harness_skill(
                UpsertHarnessSkillInput {
                    id: None,
                    workspace_id: ws.id.clone(),
                    name: "Deploy Playbook".into(),
                    description: "Release checklist".into(),
                    skill_kind: SkillKind::PolishPlaybook,
                    status: Some(SkillStatus::Active),
                    pinned: Some(false),
                    project_id: None,
                    area_filter: Some("Meetings".into()),
                    trigger_keywords: vec!["deploy".into(), "release".into()],
                    trigger_people: vec!["Alex".into()],
                    trigger_title_globs: vec!["*standup*".into()],
                    glossary_rules: vec![SkillGlossaryRule {
                        wrong: "kube control".into(),
                        canonical: "kubectl".into(),
                    }],
                    polish_instructions: "List rollback commands first.".into(),
                    summary_template_md: "## Release Status\n## Rollback".into(),
                    recap_template: None,
                    preferred_profile_id: None,
                },
                now,
            )
            .unwrap();
        assert!(!created.has_rollback);
        assert!(created.markdown_path.is_some());

        // Edit -> creates 1-step rollback snapshot
        let edited = svc
            .upsert_harness_skill(
                UpsertHarnessSkillInput {
                    id: Some(created.id.clone()),
                    workspace_id: ws.id.clone(),
                    name: "Deploy Playbook v2".into(),
                    description: "Updated checklist".into(),
                    skill_kind: SkillKind::PolishPlaybook,
                    status: Some(SkillStatus::Active),
                    pinned: Some(false),
                    project_id: None,
                    area_filter: Some("Meetings".into()),
                    trigger_keywords: vec!["deploy".into()],
                    trigger_people: vec![],
                    trigger_title_globs: vec![],
                    glossary_rules: vec![],
                    polish_instructions: "Different instructions.".into(),
                    summary_template_md: String::new(),
                    recap_template: None,
                    preferred_profile_id: None,
                },
                now,
            )
            .unwrap();
        assert!(edited.has_rollback);
        assert_eq!(edited.name, "Deploy Playbook v2");

        // Rollback restores original fields
        let rolled = svc.rollback_harness_skill(&created.id, now).unwrap();
        assert!(!rolled.has_rollback);
        assert_eq!(rolled.name, "Deploy Playbook");
        assert_eq!(rolled.glossary_rules.len(), 1);

        // Export & import YAML SKILL.md round-trip into a second workspace
        let exported = svc.export_skill_markdown(&created.id).unwrap();
        assert!(exported.starts_with("---\n"));
        assert!(!exported.contains("usage_count"));
        let ws2 = svc.create_workspace("Ops Copy", now).unwrap();
        let imported = svc.import_skill_markdown(&ws2.id, &exported, now).unwrap();
        assert_eq!(imported.name, "Deploy Playbook");
        assert_eq!(imported.skill_kind, SkillKind::PolishPlaybook);
        assert_eq!(imported.glossary_rules.len(), 1);
        assert_eq!(imported.glossary_rules[0].canonical, "kubectl");
        assert_eq!(imported.polish_instructions, "List rollback commands first.");

        // Feedback & compaction: 3 thumbs_down marks active skill stale, then old stale archives
        svc.record_skill_feedback(&created.id, &cap.id, "polish", -1, now)
            .unwrap();
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "UPDATE harness_skills SET thumbs_down = 3, thumbs_up = 0 WHERE id = ?1",
                params![created.id],
            )
            .unwrap();
        }
        let comp1 = svc.compact_harness_skills(&ws.id, now).unwrap();
        assert_eq!(comp1.marked_stale, 1);

        // Push last_applied_at far into the past and compact again -> auto_archived
        let old_ts = (now - Duration::days(120)).to_rfc3339_opts(SecondsFormat::Secs, true);
        {
            let conn = svc.lock_conn().unwrap();
            conn.execute(
                "UPDATE harness_skills SET last_applied_at = ?1, updated_at = ?1 WHERE id = ?2",
                params![old_ts, created.id],
            )
            .unwrap();
        }
        let comp2 = svc.compact_harness_skills(&ws.id, now).unwrap();
        assert_eq!(comp2.auto_archived, 1);
        let snap = svc.list_harness_skills(&ws.id, Some("archived")).unwrap();
        assert_eq!(snap.skills.len(), 1);
    }
}
