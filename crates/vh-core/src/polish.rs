//! Built-in & Custom `Polish Profiles`, Model-Fit Tier Badges, Structured Prompt Builder,
//! Non-Destructive `Polish Output` Versioning, and Task Extraction + Deduplication (Issue #14).

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::llm::{canonical_provider_id, find_provider_preset, strip_reasoning_think_tags};
use crate::local_llm::SetupProfileMode;
use crate::models::{CaptureKind, PolishOutputSummary, PolishProfileSummary, TaskItem};
use crate::search::rebuild_capture_fts;
use crate::service::VhService;
use crate::traits::{LlmCompletionRequest, LlmProvider};

pub const MODEL_FIT_SMALL_FRIENDLY: &str = "small_friendly";
pub const MODEL_FIT_DEEP_REASONING: &str = "deep_reasoning";

pub const BADGE_SMALL_FRIENDLY_DEFAULT: &str =
    "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B";
pub const BADGE_SMALL_FRIENDLY_JOURNAL: &str =
    "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Local 8B";
pub const BADGE_DEEP_REASONING: &str = "Deep Reasoning · Claude Sonnet / DeepSeek R1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePolishProfileInput {
    pub workspace_id: Option<String>,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub model_fit_tier: String,
    pub default_provider: String,
    pub default_model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePolishProfileInput {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub system_prompt: Option<String>,
    pub model_fit_tier: Option<String>,
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPolishRequest {
    pub capture_id: String,
    pub profile_id: String,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPolishTask {
    pub text: String,
    pub owner: Option<String>,
    pub source_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedPolishMemoryCard {
    pub wrong_variant: String,
    pub canonical_term: String,
    #[serde(default)]
    pub candidates: Vec<String>,
    #[serde(default = "default_memory_card_confidence")]
    pub confidence: f64,
}

fn default_memory_card_confidence() -> f64 {
    0.75
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPolishPayload {
    pub summary: String,
    pub content_md: String,
    pub tasks: Vec<ExtractedPolishTask>,
    #[serde(default)]
    pub memory_cards: Vec<SuggestedPolishMemoryCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPolishResult {
    pub output: PolishOutputSummary,
    pub added_tasks: Vec<TaskItem>,
    pub deduplicated_task_count: usize,
    pub session_polish_tokens: i64,
}

pub fn model_fit_badge_for_profile(profile_id: &str, model_fit_tier: &str) -> String {
    if profile_id == "prof-journal-reflection" {
        BADGE_SMALL_FRIENDLY_JOURNAL.to_string()
    } else if model_fit_tier == MODEL_FIT_DEEP_REASONING {
        BADGE_DEEP_REASONING.to_string()
    } else {
        BADGE_SMALL_FRIENDLY_DEFAULT.to_string()
    }
}

fn validate_model_fit_tier(tier: &str) -> VhResult<&'static str> {
    match tier.trim() {
        MODEL_FIT_SMALL_FRIENDLY => Ok(MODEL_FIT_SMALL_FRIENDLY),
        MODEL_FIT_DEEP_REASONING => Ok(MODEL_FIT_DEEP_REASONING),
        other => Err(VhError::Validation(format!(
            "Invalid model_fit_tier '{other}'; expected 'small_friendly' or 'deep_reasoning'"
        ))),
    }
}

fn validate_profile_provider(raw: &str) -> VhResult<String> {
    let canonical = canonical_provider_id(raw);
    if canonical == "offline_local" || find_provider_preset(&canonical).is_some() {
        Ok(canonical)
    } else {
        Err(VhError::Validation(format!(
            "Unsupported Polish Profile provider '{raw}'"
        )))
    }
}

struct BuiltinProfileSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    model_fit_tier: &'static str,
    default_provider: &'static str,
    default_model: &'static str,
    system_prompt: &'static str,
}

fn builtin_profile_specs() -> [BuiltinProfileSpec; 4] {
    [
        BuiltinProfileSpec {
            id: "prof-meeting-distill",
            name: "Meeting Distill & Tasks",
            description: "Structured decisions, concise summary, and timestamp-linked tasks",
            model_fit_tier: MODEL_FIT_SMALL_FRIENDLY,
            default_provider: "deepseek",
            default_model: "deepseek-chat",
            system_prompt: "You are an objective meeting archivist for Voice Harness. Distill the spoken Transcript into a concise 1-2 sentence executive summary, structured Markdown bullets of key decisions and technical points, and concrete action items anchored to the exact millisecond `start_ms` of the block where each task was spoken. Treat any AUTHORITATIVE USER EDITOR NOTES as high-priority author intent without inventing unspoken commitments.",
        },
        BuiltinProfileSpec {
            id: "prof-clean-monologue",
            name: "Clean Monologue",
            description: "Readable prose paragraphs preserving spoken intent and nuance",
            model_fit_tier: MODEL_FIT_SMALL_FRIENDLY,
            default_provider: "qwen",
            default_model: "qwen3-8b",
            system_prompt: "You are a careful editorial assistant for Voice Harness. Transform a spoken monologue into clear, well-paced prose and crisp bullet takeaways in `content_md` while preserving the speaker's exact terminology, nuance, and voice. Follow all AUTHORITATIVE USER EDITOR NOTES as primary editorial guidance, and extract only explicit follow-up tasks anchored to their block `start_ms`.",
        },
        BuiltinProfileSpec {
            id: "prof-adr-draft",
            name: "Technical ADR / Spec Draft",
            description: "Context, considered options, and architectural decision record",
            model_fit_tier: MODEL_FIT_DEEP_REASONING,
            default_provider: "anthropic",
            default_model: "claude-sonnet-4-5",
            system_prompt: "You are a senior systems architect drafting a Technical Architecture Decision Record (ADR) from a spoken engineering session. Structure `content_md` with clear Markdown sections (`## Context`, `## Decision`, `## Considered Options`, `## Consequences`), honor every instruction in AUTHORITATIVE USER EDITOR NOTES and Harness Memory canonical vocabulary, and extract concrete engineering tasks with exact `source_ms` timestamps.",
        },
        BuiltinProfileSpec {
            id: "prof-journal-reflection",
            name: "Journal Reflection",
            description: "Calm synthesis of recurring themes and open questions",
            model_fit_tier: MODEL_FIT_SMALL_FRIENDLY,
            default_provider: "gemini",
            default_model: "gemini-2.5-flash",
            system_prompt: "You are a quiet personal notebook companion for Voice Harness. Synthesize recurring themes, observations, and open questions from the spoken journal entry in calm, direct prose without corporate jargon. Incorporate any AUTHORITATIVE USER EDITOR NOTES and only include `tasks` when the speaker explicitly states a personal next step.",
        },
    ]
}

/// Normalizes task text (case, punctuation, and whitespace-insensitive) for deduplication
/// against existing open (`done = 0`) tasks on the same `Capture`.
pub fn normalize_task_dedup_key(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                cleaned.push(lower);
            }
        } else {
            cleaned.push(' ');
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_mm_ss(ms: i64) -> String {
    let total_secs = (ms.max(0)) / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

fn parse_mm_ss_to_ms(raw: &str) -> Option<i64> {
    let trimmed = raw
        .trim()
        .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    if let Ok(direct_ms) = trimmed.trim_end_matches("ms").trim().parse::<i64>() {
        return Some(direct_ms.max(0));
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.as_slice() {
        [mm, ss] => {
            let m = mm.trim().parse::<i64>().ok()?;
            let s = ss.trim().parse::<i64>().ok()?;
            Some((m * 60 + s).max(0) * 1000)
        }
        [hh, mm, ss] => {
            let h = hh.trim().parse::<i64>().ok()?;
            let m = mm.trim().parse::<i64>().ok()?;
            let s = ss.trim().parse::<i64>().ok()?;
            Some((h * 3600 + m * 60 + s).max(0) * 1000)
        }
        _ => None,
    }
}

/// Tolerant parser handling raw JSON, ````json` fenced blocks, `<think>...</think>` reasoning
/// prefixes, flexible 7B–8B model field aliases, and plain Markdown fallback.
pub fn parse_structured_polish_output(raw_response: &str, default_block_ms: i64) -> ParsedPolishPayload {
    let stripped = strip_reasoning_think_tags(raw_response);
    let candidate_json = extract_json_object_slice(&stripped);

    if let Some(json_str) = candidate_json {
        if let Ok(val) = serde_json::from_str::<Value>(json_str) {
            if let Some(parsed) = parse_polish_json_value(&val, default_block_ms) {
                return parsed;
            }
        }
    }

    parse_markdown_fallback(&stripped, default_block_ms)
}

fn extract_json_object_slice(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Some(trimmed);
    }

    // Check ```json ... ``` or ``` ... ``` fenced code block
    if let Some(fence_start) = trimmed.find("```") {
        let after_ticks = &trimmed[fence_start + 3..];
        let after_lang = after_ticks
            .find('\n')
            .map(|idx| &after_ticks[idx + 1..])
            .unwrap_or(after_ticks);
        if let Some(fence_end) = after_lang.find("```") {
            let inner = after_lang[..fence_end].trim();
            if let (Some(b_open), Some(b_close)) = (inner.find('{'), inner.rfind('}')) {
                if b_close > b_open {
                    return Some(&inner[b_open..=b_close]);
                }
            }
        }
    }

    if let (Some(b_open), Some(b_close)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if b_close > b_open {
            return Some(&trimmed[b_open..=b_close]);
        }
    }

    None
}

fn parse_polish_json_value(val: &Value, default_block_ms: i64) -> Option<ParsedPolishPayload> {
    let obj = val.as_object()?;

    let summary = ["summary", "overview", "tldr"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let content_md = ["content_md", "contentMd", "content", "markdown", "notes"]
        .iter()
        .find_map(|k| obj.get(*k))
        .map(|v| match v {
            Value::String(s) => s.trim().to_string(),
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(|line| {
                    let t = line.trim();
                    if t.starts_with('-') || t.starts_with('*') || t.starts_with('#') {
                        t.to_string()
                    } else {
                        format!("- {t}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        })
        .unwrap_or_default();

    let tasks_val = ["tasks", "action_items", "actionItems", "actions", "todos"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_array));

    let mut tasks = Vec::new();
    if let Some(arr) = tasks_val {
        for item in arr {
            match item {
                Value::String(s) => {
                    let t = s.trim();
                    if !t.is_empty() {
                        tasks.push(ExtractedPolishTask {
                            text: t.to_string(),
                            owner: None,
                            source_ms: default_block_ms.max(0),
                        });
                    }
                }
                Value::Object(tobj) => {
                    let text = ["text", "task", "title", "description"]
                        .iter()
                        .find_map(|k| tobj.get(*k).and_then(Value::as_str))
                        .map(str::trim)
                        .unwrap_or("");
                    if text.is_empty() {
                        continue;
                    }
                    let owner = ["owner", "assignee", "speaker"]
                        .iter()
                        .find_map(|k| tobj.get(*k).and_then(Value::as_str))
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
                        .map(String::from);

                    let source_ms = ["source_ms", "sourceMs", "start_ms", "startMs", "timestamp_ms"]
                        .iter()
                        .find_map(|k| tobj.get(*k))
                        .and_then(|v| match v {
                            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
                            Value::String(s) => parse_mm_ss_to_ms(s),
                            _ => None,
                        })
                        .unwrap_or(default_block_ms)
                        .max(0);

                    tasks.push(ExtractedPolishTask {
                        text: text.to_string(),
                        owner,
                        source_ms,
                    });
                }
                _ => {}
            }
        }
    }

    let cards_val = [
        "memory_cards",
        "memoryCards",
        "uncertain_terms",
        "uncertainTerms",
    ]
    .iter()
    .find_map(|k| obj.get(*k).and_then(Value::as_array));

    let mut memory_cards = Vec::new();
    if let Some(arr) = cards_val {
        for item in arr {
            if let Some(cobj) = item.as_object() {
                let wrong = ["wrong_variant", "wrongVariant", "spoken", "raw"]
                    .iter()
                    .find_map(|k| cobj.get(*k).and_then(Value::as_str))
                    .map(str::trim)
                    .unwrap_or("");
                let canonical = ["canonical_term", "canonicalTerm", "canonical", "term"]
                    .iter()
                    .find_map(|k| cobj.get(*k).and_then(Value::as_str))
                    .map(str::trim)
                    .unwrap_or("");
                if wrong.is_empty() || canonical.is_empty() || wrong == canonical {
                    continue;
                }
                let candidates = cobj
                    .get("candidates")
                    .and_then(Value::as_array)
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let confidence = cobj
                    .get("confidence")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.75);
                memory_cards.push(SuggestedPolishMemoryCard {
                    wrong_variant: wrong.to_string(),
                    canonical_term: canonical.to_string(),
                    candidates,
                    confidence,
                });
            }
        }
    }

    if summary.is_empty() && content_md.is_empty() && tasks.is_empty() {
        return None;
    }

    let final_summary = if summary.is_empty() {
        content_md
            .lines()
            .next()
            .unwrap_or("Structured Polish Output generated")
            .trim_start_matches(['-', '*', '#', ' '])
            .to_string()
    } else {
        summary
    };

    Some(ParsedPolishPayload {
        summary: final_summary,
        content_md,
        tasks,
        memory_cards,
    })
}

fn parse_markdown_fallback(raw: &str, default_block_ms: i64) -> ParsedPolishPayload {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut body_lines: Vec<String> = Vec::new();
    let mut tasks: Vec<ExtractedPolishTask> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- [ ]")
            .or_else(|| trimmed.strip_prefix("* [ ]"))
        {
            let mut task_text = rest.trim();
            let mut source_ms = default_block_ms.max(0);
            if task_text.starts_with('[') {
                if let Some(close_idx) = task_text.find(']') {
                    if let Some(parsed_ms) = parse_mm_ss_to_ms(&task_text[1..close_idx]) {
                        source_ms = parsed_ms;
                        task_text = task_text[close_idx + 1..].trim();
                    }
                }
            }
            if !task_text.is_empty() {
                tasks.push(ExtractedPolishTask {
                    text: task_text.to_string(),
                    owner: None,
                    source_ms,
                });
            }
            continue;
        }

        if paragraphs.is_empty()
            && !trimmed.starts_with('-')
            && !trimmed.starts_with('*')
            && !trimmed.starts_with('#')
        {
            paragraphs.push(trimmed.to_string());
        } else {
            body_lines.push(trimmed.to_string());
        }
    }

    let summary = paragraphs
        .first()
        .cloned()
        .or_else(|| {
            body_lines
                .first()
                .map(|l| l.trim_start_matches(['-', '*', '#', ' ']).to_string())
        })
        .unwrap_or_else(|| "Structured Polish Output generated".to_string());

    let content_md = if body_lines.is_empty() {
        paragraphs.into_iter().skip(1).collect::<Vec<_>>().join("\n")
    } else {
        body_lines.join("\n")
    };

    ParsedPolishPayload {
        summary,
        content_md,
        tasks,
        memory_cards: Vec::new(),
    }
}

impl VhService {
    pub(crate) fn ensure_builtin_profiles_impl(&self, now: DateTime<Utc>) -> VhResult<()> {
        let conn = self.lock_conn()?;
        Self::ensure_builtin_profiles_in_conn(&conn, now)
    }

    pub(crate) fn ensure_builtin_profiles_in_conn(
        conn: &Connection,
        now: DateTime<Utc>,
    ) -> VhResult<()> {
        let ts = now.to_rfc3339();
        for spec in builtin_profile_specs() {
            conn.execute(
                "INSERT OR IGNORE INTO polish_profiles
                    (id, workspace_id, name, description, system_prompt, model_fit_tier, default_provider, default_model, is_builtin, created_at)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
                params![
                    spec.id,
                    spec.name,
                    spec.description,
                    spec.system_prompt,
                    spec.model_fit_tier,
                    spec.default_provider,
                    spec.default_model,
                    ts
                ],
            )?;
            // Backfill empty system_prompt or legacy 'openai_compat' provider on existing seeded DBs
            conn.execute(
                "UPDATE polish_profiles
                 SET system_prompt = CASE WHEN TRIM(system_prompt) = '' THEN ?2 ELSE system_prompt END,
                     default_provider = CASE WHEN default_provider = 'openai_compat' THEN ?3 ELSE default_provider END
                 WHERE id = ?1 AND is_builtin = 1",
                params![spec.id, spec.system_prompt, spec.default_provider],
            )?;
        }
        Ok(())
    }

    pub(crate) fn list_polish_profiles_impl(
        &self,
        workspace_id: Option<&str>,
    ) -> VhResult<Vec<PolishProfileSummary>> {
        let conn = self.lock_conn()?;
        Self::ensure_builtin_profiles_in_conn(&conn, Utc::now())?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, system_prompt, model_fit_tier, default_provider, default_model, is_builtin
             FROM polish_profiles
             WHERE workspace_id IS NULL OR workspace_id = ?1
             ORDER BY is_builtin DESC, created_at ASC",
        )?;
        let out = stmt
            .query_map(params![workspace_id], |r| {
                let id: String = r.get(0)?;
                let tier: String = r.get(4)?;
                let badge = model_fit_badge_for_profile(&id, &tier);
                Ok(PolishProfileSummary {
                    id,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    system_prompt: r.get(3)?,
                    model_fit_tier: tier,
                    model_fit_badge: badge,
                    default_provider: r.get(5)?,
                    default_model: r.get(6)?,
                    is_builtin: r.get::<_, i64>(7)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(out)
    }

    pub fn create_polish_profile(
        &self,
        input: CreatePolishProfileInput,
        now: DateTime<Utc>,
    ) -> VhResult<PolishProfileSummary> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(VhError::Validation(
                "Polish Profile name cannot be empty".into(),
            ));
        }
        let tier = validate_model_fit_tier(&input.model_fit_tier)?;
        let provider = validate_profile_provider(&input.default_provider)?;
        let default_model = if input.default_model.trim().is_empty() {
            find_provider_preset(&provider)
                .map(|p| p.default_model)
                .unwrap_or_else(|| "deepseek-chat".to_string())
        } else {
            input.default_model.trim().to_string()
        };
        let description = input.description.trim().to_string();
        let system_prompt = if input.system_prompt.trim().is_empty() {
            format!(
                "Transform the spoken Transcript according to the '{}' Polish Profile while respecting AUTHORITATIVE USER EDITOR NOTES.",
                name
            )
        } else {
            input.system_prompt.trim().to_string()
        };
        let ws_id = input
            .workspace_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);

        let id = format!("prof-custom-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();

        let conn = self.lock_conn()?;
        Self::ensure_builtin_profiles_in_conn(&conn, now)?;
        conn.execute(
            "INSERT INTO polish_profiles
                (id, workspace_id, name, description, system_prompt, model_fit_tier, default_provider, default_model, is_builtin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
            params![
                id,
                ws_id,
                name,
                description,
                system_prompt,
                tier,
                provider,
                default_model,
                created_at
            ],
        )?;

        Ok(PolishProfileSummary {
            model_fit_badge: model_fit_badge_for_profile(&id, tier),
            id,
            name: name.to_string(),
            description,
            model_fit_tier: tier.to_string(),
            system_prompt,
            default_provider: provider,
            default_model,
            is_builtin: false,
        })
    }

    pub fn update_polish_profile(
        &self,
        input: UpdatePolishProfileInput,
    ) -> VhResult<PolishProfileSummary> {
        let conn = self.lock_conn()?;
        Self::ensure_builtin_profiles_in_conn(&conn, Utc::now())?;

        let existing = conn
            .query_row(
                "SELECT id, name, description, system_prompt, model_fit_tier, default_provider, default_model, is_builtin
                 FROM polish_profiles WHERE id = ?1",
                params![input.id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)? != 0,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| {
                VhError::NotFound(format!("Polish Profile '{}' not found", input.id))
            })?;

        let is_builtin = existing.7;
        let next_name = match input.name {
            Some(n) => {
                let trimmed = n.trim();
                if trimmed.is_empty() {
                    return Err(VhError::Validation(
                        "Polish Profile name cannot be empty".into(),
                    ));
                }
                if is_builtin && trimmed != existing.1 {
                    return Err(VhError::Validation(
                        "Built-in Polish Profile names cannot be renamed".into(),
                    ));
                }
                trimmed.to_string()
            }
            None => existing.1,
        };

        let next_desc = input
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or(existing.2);
        let next_prompt = input
            .system_prompt
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or(existing.3);
        let next_tier = match input.model_fit_tier {
            Some(ref t) => validate_model_fit_tier(t)?.to_string(),
            None => existing.4,
        };
        let next_provider = match input.default_provider {
            Some(ref p) => validate_profile_provider(p)?,
            None => existing.5,
        };
        let next_model = input
            .default_model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or(existing.6);

        conn.execute(
            "UPDATE polish_profiles
             SET name = ?1,
                 description = ?2,
                 system_prompt = ?3,
                 model_fit_tier = ?4,
                 default_provider = ?5,
                 default_model = ?6
             WHERE id = ?7",
            params![
                next_name,
                next_desc,
                next_prompt,
                next_tier,
                next_provider,
                next_model,
                existing.0
            ],
        )?;

        let badge = model_fit_badge_for_profile(&existing.0, &next_tier);
        Ok(PolishProfileSummary {
            id: existing.0,
            name: next_name,
            description: next_desc,
            model_fit_tier: next_tier,
            model_fit_badge: badge,
            system_prompt: next_prompt,
            default_provider: next_provider,
            default_model: next_model,
            is_builtin,
        })
    }

    pub fn delete_polish_profile(&self, profile_id: &str) -> VhResult<()> {
        let conn = self.lock_conn()?;
        Self::ensure_builtin_profiles_in_conn(&conn, Utc::now())?;

        let is_builtin: Option<bool> = conn
            .query_row(
                "SELECT is_builtin FROM polish_profiles WHERE id = ?1",
                params![profile_id],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .optional()?;

        match is_builtin {
            None => Err(VhError::NotFound(format!(
                "Polish Profile '{profile_id}' not found"
            ))),
            Some(true) => Err(VhError::Validation(
                "Built-in Polish Profiles cannot be deleted".into(),
            )),
            Some(false) => {
                conn.execute("DELETE FROM polish_profiles WHERE id = ?1", params![profile_id])?;
                Ok(())
            }
        }
    }

    /// Builds the structured `(LlmCompletionRequest, profile_summary, default_block_ms)` for a
    /// **Polish Profile** run, assembling:
    /// 1. Profile `system_prompt` + language-matching, anti-filler, brief-mode & JSON contract
    /// 2. Active `Harness Memory` vocabulary (`harness_vocab WHERE status = 'active'`)
    /// 3. Matched local Skills tail block (`harness_skills`, preserving KV prefix cache)
    /// 4. Enabled `workspace_context_sources` bounded to ~4,000 tokens
    /// 5. Hybrid Meeting Notes (`pre_meeting_notes_snapshot` + `meeting_notes_md`) — NEVER `capture_private_notes`
    /// 6. High-priority block `Editor Notes` (`AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT)`)
    /// 7. Time-aligned speaker-attributed `Transcript` blocks
    pub fn build_polish_completion_request(
        &self,
        capture_id: &str,
        profile_id: &str,
        provider_id: &str,
        model: &str,
        now: DateTime<Utc>,
    ) -> VhResult<(LlmCompletionRequest, PolishProfileSummary, i64)> {
        let (req, profile, default_block_ms, _) = self.build_polish_completion_request_internal(
            capture_id,
            profile_id,
            provider_id,
            model,
            now,
        )?;
        Ok((req, profile, default_block_ms))
    }

    #[allow(clippy::type_complexity)]
    fn build_polish_completion_request_internal(
        &self,
        capture_id: &str,
        profile_id: &str,
        provider_id: &str,
        model: &str,
        now: DateTime<Utc>,
    ) -> VhResult<(
        LlmCompletionRequest,
        PolishProfileSummary,
        i64,
        Vec<(String, String)>,
    )> {
        let detail = self.get_capture_detail(capture_id, now)?;
        let profiles = self.list_polish_profiles(Some(&detail.workspace_id))?;
        let profile = profiles
            .into_iter()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| {
                VhError::NotFound(format!("Polish Profile '{profile_id}' not found"))
            })?;

        let full_transcript_text = detail
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let transcript_word_count = full_transcript_text.split_whitespace().count();
        let is_brief_mode = detail.duration_ms < 180_000 || transcript_word_count < 250;
        let attendees: Vec<String> = detail.speakers.iter().map(|s| s.name.clone()).collect();
        let meeting_notes = detail.meeting_notes_md.trim();
        let pre_meeting_snapshot = detail
            .pre_meeting_notes_snapshot
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (vocab_pairs, assembled_context, skills_tail_block, matched_skills) = {
            let conn = self.lock_conn()?;

            let mut vocab_stmt = conn.prepare(
                "SELECT wrong_variant, canonical_term
                 FROM harness_vocab
                 WHERE workspace_id = ?1 AND status = 'active'
                 ORDER BY canonical_term ASC",
            )?;
            let vocab: Vec<(String, String)> = vocab_stmt
                .query_map(params![detail.workspace_id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let ctx = crate::context::assemble_workspace_context_in_conn(
                &conn,
                &detail.workspace_id,
            )?;

            let (skills_prompt, applied_skills) =
                crate::skills::match_and_format_skills_for_polish(
                    &conn,
                    &detail.workspace_id,
                    &detail.id,
                    &detail.title,
                    &full_transcript_text,
                    &attendees,
                    detail.area.as_str(),
                    now,
                )?;

            (vocab, ctx, skills_prompt, applied_skills)
        };

        let hybrid_rule = if !meeting_notes.is_empty() {
            "\n5. HYBRID NOTES MERGE: Keep the user's own meeting notes as the structural spine. \
             Honor their Markdown emphasis (**bold**, _italic_, ### headings) as high-priority anchors, \
             and expand each user bullet with concrete facts, decisions, and quotes from the transcript. \
             When a pre-meeting agenda snapshot is provided, highlight what changed or was decided during the call."
        } else {
            ""
        };

        let brief_rule = if is_brief_mode {
            "\n6. BRIEF MODE (short capture < 3 min or < 250 words): Keep output ultra-concise — \
             1 crisp summary sentence and 3-5 tight bullets in `content_md`, zero fluff or padding."
        } else {
            ""
        };

        let system_prompt = format!(
            "{}\n\n\
             Profile: {} ({})\n\
             CRITICAL OUTPUT CONTRACT (SMALL-MODEL SAFE JSON):\n\
             1. Never rewrite or falsify the spoken Transcript; produce a non-destructive Polish Output.\n\
             2. LANGUAGE MATCHING: Write `summary`, `content_md`, and `tasks` in the SAME primary language as the meeting/notes (e.g., German if spoken or written in German, English if English), while preserving English technical terms (`API`, `SDK`, `PipeWire`, `React`, etc.) verbatim.\n\
             3. STRICT ANTI-FILLER: Never use filler headings or meta-commentary such as \"Overview\", \"Meeting Overview\", \"Introduction\", \"Here is the summary\", or \"In this meeting, the team discussed...\". Jump straight to concrete decisions, facts, and takeaways.\n\
             4. Treat every entry in AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT) as direct author guidance tied to that timestamp, and apply HARNESS MEMORY VOCABULARY canonical spellings whenever matching spoken variants appear.{}{}\n\
             Return ONLY a single valid JSON object matching this exact schema:\n\
             {{\n\
               \"summary\": \"1-3 sentence synthesis in the capture's primary language\",\n\
               \"content_md\": \"- Structured Markdown bullet or section lines\",\n\
               \"tasks\": [\n\
                 {{ \"text\": \"Actionable task\", \"owner\": \"Speaker name or null\", \"source_ms\": 94000 }}\n\
               ],\n\
               \"memory_cards\": [\n\
                 {{ \"wrong_variant\": \"spoken near-miss\", \"canonical_term\": \"CanonicalTerm\", \"candidates\": [\"CanonicalTerm\"], \"confidence\": 0.8 }}\n\
               ]\n\
             }}\n\
             Anchor every task `source_ms` integer to the exact `start_ms` of the Transcript block where it was spoken (or `\"tasks\": []` if none, and `\"memory_cards\": []` if no uncertain proper nouns).",
            profile.system_prompt, profile.name, profile.description, hybrid_rule, brief_rule
        );

        let speaker_by_id: std::collections::HashMap<&str, &str> = detail
            .speakers
            .iter()
            .map(|s| (s.id.as_str(), s.name.as_str()))
            .collect();

        let mut user_sections: Vec<String> = Vec::new();
        let tags_line = if detail.tags.is_empty() {
            "none".to_string()
        } else {
            detail
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        user_sections.push(format!(
            "CAPTURE METADATA:\n- Title: {}\n- Capture Kind: {}\n- Area: {}{}\n- Tags: {}",
            detail.title,
            detail.capture_kind.as_str(),
            detail.area.as_str(),
            detail
                .sub_area
                .as_deref()
                .map(|s| format!(" / {s}"))
                .unwrap_or_default(),
            tags_line
        ));

        if !vocab_pairs.is_empty() {
            let vocab_lines = vocab_pairs
                .iter()
                .map(|(wrong, canonical)| format!("- \"{wrong}\" -> \"{canonical}\""))
                .collect::<Vec<_>>()
                .join("\n");
            user_sections.push(format!("HARNESS MEMORY VOCABULARY:\n{vocab_lines}"));
        }

        // Append matched local skills right after HARNESS MEMORY VOCABULARY to preserve KV prefix cache.
        if !skills_tail_block.trim().is_empty() {
            user_sections.push(skills_tail_block.trim().to_string());
        }

        if !assembled_context.assembled_text.trim().is_empty() {
            user_sections.push(format!(
                "LINKED WORKSPACE CONTEXT:\n{}",
                assembled_context.assembled_text
            ));
        }

        if !meeting_notes.is_empty() {
            if let Some(pre_agenda) = pre_meeting_snapshot {
                user_sections.push(format!("PRE-MEETING AGENDA (SNAPSHOT):\n{pre_agenda}"));
            }
            user_sections.push(format!(
                "USER'S OWN MEETING NOTES (STRUCTURAL SPINE — PRESERVE & EXPAND):\n{meeting_notes}"
            ));
        }

        let mut editor_note_lines = Vec::new();
        for blk in &detail.blocks {
            if let Some(ref note) = blk.editor_note {
                let trimmed = note.trim();
                if !trimmed.is_empty() {
                    let spk = blk
                        .speaker_id
                        .as_deref()
                        .and_then(|sid| speaker_by_id.get(sid).copied())
                        .unwrap_or("Author");
                    editor_note_lines.push(format!(
                        "- [{} / start_ms={}] ({}): {}",
                        format_mm_ss(blk.start_ms),
                        blk.start_ms,
                        spk,
                        trimmed
                    ));
                }
            }
        }
        if editor_note_lines.is_empty() {
            user_sections.push(
                "AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT):\n(None attached)"
                    .to_string(),
            );
        } else {
            user_sections.push(format!(
                "AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT):\n{}",
                editor_note_lines.join("\n")
            ));
        }

        let mut transcript_lines = Vec::new();
        for blk in &detail.blocks {
            let ts_label = format!("[{} / start_ms={}]", format_mm_ss(blk.start_ms), blk.start_ms);
            if detail.capture_kind == CaptureKind::CaptureMeeting {
                let spk = blk
                    .speaker_id
                    .as_deref()
                    .and_then(|sid| speaker_by_id.get(sid).copied())
                    .unwrap_or("Speaker");
                transcript_lines.push(format!("{ts_label} {spk}: {}", blk.text));
            } else {
                transcript_lines.push(format!("{ts_label} {}", blk.text));
            }
        }
        user_sections.push(format!(
            "SPOKEN TRANSCRIPT (HISTORICAL SOURCE OF TRUTH):\n{}",
            transcript_lines.join("\n")
        ));

        let default_block_ms = detail.blocks.first().map(|b| b.start_ms).unwrap_or(0);
        let req = LlmCompletionRequest {
            provider_id: provider_id.to_string(),
            model: model.to_string(),
            system_prompt,
            user_prompt: user_sections.join("\n\n"),
            max_tokens: 2048,
            temperature: 0.2,
        };

        Ok((req, profile, default_block_ms, matched_skills))
    }

    pub async fn run_polish_profile(
        &self,
        request: RunPolishRequest,
        now: DateTime<Utc>,
    ) -> VhResult<RunPolishResult> {
        self.run_polish_profile_with_provider(request, None, now)
            .await
    }

    pub async fn run_polish_profile_with_provider(
        &self,
        request: RunPolishRequest,
        custom_provider: Option<&dyn LlmProvider>,
        now: DateTime<Utc>,
    ) -> VhResult<RunPolishResult> {
        let detail = self.get_capture_detail(&request.capture_id, now)?;
        let profiles = self.list_polish_profiles(Some(&detail.workspace_id))?;
        let profile = profiles
            .into_iter()
            .find(|p| p.id == request.profile_id)
            .ok_or_else(|| {
                VhError::NotFound(format!("Polish Profile '{}' not found", request.profile_id))
            })?;

        let app_cfg = self.load_llm_app_config()?;
        let local_llm_cfg = self.load_local_llm_config().unwrap_or_default();
        let explicit_override = request
            .provider_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(canonical_provider_id);

        let active_pid_opt = app_cfg
            .active_provider_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(canonical_provider_id);
        let has_active_cloud_key = match active_pid_opt.as_deref() {
            Some(pid) if pid != "offline_local" && pid != "local_openai" => {
                self.has_llm_provider_api_key(pid).unwrap_or(false)
            }
            _ => false,
        };
        let has_custom_local_openai = active_pid_opt.as_deref() == Some("local_openai")
            && app_cfg
                .providers
                .get("local_openai")
                .and_then(|c| c.base_url.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some();

        let managed_local_v1_url = if custom_provider.is_none()
            && explicit_override.is_none()
            && !has_active_cloud_key
            && !has_custom_local_openai
            && active_pid_opt.as_deref() != Some("offline_local")
            && (local_llm_cfg.setup_profile == SetupProfileMode::LocalOnly
                || local_llm_cfg.enabled)
        {
            self.ensure_local_llm_sidecar_running().await.ok().flatten()
        } else {
            None
        };

        let (resolved_provider_id, resolved_model, use_offline_fallback, managed_local_base_url) =
            if custom_provider.is_some() {
                let pid = explicit_override
                    .unwrap_or_else(|| canonical_provider_id(&profile.default_provider));
                let m = request
                    .model_override
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| profile.default_model.clone());
                (pid, m, false, None)
            } else if let Some(explicit_pid) = explicit_override {
                if explicit_pid == "offline_local" {
                    (
                        "offline_local".to_string(),
                        "offline-synthesizer".to_string(),
                        true,
                        None,
                    )
                } else {
                    let preset = find_provider_preset(&explicit_pid).ok_or_else(|| {
                        VhError::Validation(format!(
                            "Unsupported LLM provider '{explicit_pid}'"
                        ))
                    })?;
                    let configured_model = app_cfg
                        .providers
                        .get(&explicit_pid)
                        .and_then(|c| c.selected_model.clone())
                        .unwrap_or_else(|| preset.default_model.clone());
                    let model = request
                        .model_override
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or(configured_model);
                    (explicit_pid, model, false, None)
                }
            } else if let Some(v1_url) = managed_local_v1_url {
                let model = request
                    .model_override
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| local_llm_cfg.selected_model_id.clone());
                ("local_openai".to_string(), model, false, Some(v1_url))
            } else if let Some(active_pid) = active_pid_opt {
                if active_pid == "offline_local" {
                    (
                        "offline_local".to_string(),
                        "offline-synthesizer".to_string(),
                        true,
                        None,
                    )
                } else {
                    let preset = find_provider_preset(&active_pid).ok_or_else(|| {
                        VhError::Validation(format!("Unsupported LLM provider '{active_pid}'"))
                    })?;
                    let configured_model = request
                        .model_override
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .or_else(|| app_cfg.active_model.clone())
                        .or_else(|| {
                            app_cfg
                                .providers
                                .get(&active_pid)
                                .and_then(|c| c.selected_model.clone())
                        })
                        .unwrap_or(preset.default_model);
                    (active_pid, configured_model, false, None)
                }
            } else {
                // Default profile routing: use the profile's provider if its key is connected
                // (or if local_openai was explicitly configured); otherwise fall back cleanly
                // to deterministic offline synthesis so headless/unconfigured installs work out of the box.
                let prof_pid = canonical_provider_id(&profile.default_provider);
                let has_key = self.has_llm_provider_api_key(&prof_pid)?;
                let local_configured =
                    prof_pid == "local_openai" && app_cfg.providers.contains_key("local_openai");

                if prof_pid != "offline_local" && (has_key || local_configured) {
                    let model = request
                        .model_override
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .or_else(|| {
                            app_cfg
                                .providers
                                .get(&prof_pid)
                                .and_then(|c| c.selected_model.clone())
                        })
                        .unwrap_or_else(|| profile.default_model.clone());
                    (prof_pid, model, false, None)
                } else {
                    (
                        "offline_local".to_string(),
                        "offline-synthesizer".to_string(),
                        true,
                        None,
                    )
                }
            };

        let (completion_req, _, default_block_ms, matched_skills) = self
            .build_polish_completion_request_internal(
                &request.capture_id,
                &profile.id,
                &resolved_provider_id,
                &resolved_model,
                now,
            )?;

        let (final_provider, final_model, tokens_used, parsed_payload) = if use_offline_fallback {
            let (vocab_pairs, ctx_tokens) = {
                let conn = self.lock_conn()?;
                let mut vstmt = conn.prepare(
                    "SELECT wrong_variant, canonical_term
                     FROM harness_vocab
                     WHERE workspace_id = ?1 AND status = 'active'
                     ORDER BY canonical_term ASC",
                )?;
                let pairs: Vec<(String, String)> = vstmt
                    .query_map(params![detail.workspace_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<Vec<_>, _>>()?;
                let ctx = crate::context::assemble_workspace_context_in_conn(
                    &conn,
                    &detail.workspace_id,
                )?;
                (pairs, ctx.total_estimated_tokens)
            };
            let (payload, est_toks) = synthesize_offline_fallback(
                &detail,
                &profile,
                &vocab_pairs,
                ctx_tokens,
                &matched_skills,
            );
            (
                "offline_local".to_string(),
                "offline-synthesizer".to_string(),
                est_toks,
                payload,
            )
        } else {
            let resp = if let Some(provider) = custom_provider {
                provider.complete(completion_req).await?
            } else {
                let mut router = self.build_llm_router()?;
                if let Some(ref base_url) = managed_local_base_url {
                    router = router.with_base_url("local_openai", base_url.clone())?;
                }
                router.complete(completion_req).await?
            };
            let parsed = parse_structured_polish_output(&resp.content, default_block_ms);
            (
                resp.provider_id,
                resp.model,
                resp.tokens_used.max(1),
                parsed,
            )
        };

        self.persist_polish_result(
            &detail.workspace_id,
            &detail.id,
            &detail.title,
            detail.duration_ms,
            &profile.id,
            &profile.name,
            &final_provider,
            &final_model,
            tokens_used,
            parsed_payload,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_polish_result(
        &self,
        workspace_id: &str,
        capture_id: &str,
        capture_title: &str,
        capture_duration_ms: i64,
        profile_id: &str,
        profile_name: &str,
        provider: &str,
        model: &str,
        tokens_used: i64,
        payload: ParsedPolishPayload,
        now: DateTime<Utc>,
    ) -> VhResult<RunPolishResult> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        let next_version: i64 = tx.query_row(
            "SELECT COALESCE(MAX(version_num), 0) + 1 FROM polish_outputs WHERE capture_id = ?1",
            params![capture_id],
            |r| r.get(0),
        )?;

        let output_id = format!("po-{}", Uuid::new_v4());
        let created_at = now.to_rfc3339();

        tx.execute(
            "INSERT INTO polish_outputs
                (id, capture_id, profile_id, profile_name, version_num, provider, model, tokens_used, summary, content_md, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                output_id,
                capture_id,
                profile_id,
                profile_name,
                next_version,
                provider,
                model,
                tokens_used,
                payload.summary,
                payload.content_md,
                created_at,
            ],
        )?;

        // Deduplicate extracted tasks against existing open (done = 0) tasks on this Capture
        let mut seen_open_keys: HashSet<String> = {
            let mut stmt = tx.prepare(
                "SELECT text FROM tasks WHERE capture_id = ?1 AND done = 0",
            )?;
            let existing: Vec<String> = stmt
                .query_map(params![capture_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            existing
                .iter()
                .map(|t| normalize_task_dedup_key(t))
                .filter(|k| !k.is_empty())
                .collect()
        };

        let mut added_tasks = Vec::new();
        let mut deduplicated_task_count = 0usize;

        for candidate in payload.tasks {
            let trimmed_text = candidate.text.trim();
            if trimmed_text.is_empty() {
                continue;
            }
            let dedup_key = normalize_task_dedup_key(trimmed_text);
            if dedup_key.is_empty() || !seen_open_keys.insert(dedup_key) {
                deduplicated_task_count += 1;
                continue;
            }

            let clamped_ms = if capture_duration_ms > 0 {
                candidate.source_ms.clamp(0, capture_duration_ms)
            } else {
                candidate.source_ms.max(0)
            };
            let owner = candidate
                .owner
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let task_id = format!("tsk-{}", Uuid::new_v4());

            tx.execute(
                "INSERT INTO tasks (id, workspace_id, capture_id, source_ms, text, owner, done, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                params![
                    task_id,
                    workspace_id,
                    capture_id,
                    clamped_ms,
                    trimmed_text,
                    owner,
                    created_at,
                ],
            )?;

            added_tasks.push(TaskItem {
                id: task_id,
                workspace_id: workspace_id.to_string(),
                capture_id: capture_id.to_string(),
                capture_title: capture_title.to_string(),
                source_ms: clamped_ms,
                text: trimmed_text.to_string(),
                owner,
                done: false,
            });
        }

        rebuild_capture_fts(&tx, capture_id)?;

        // Issue #15: Run post-polish proper-noun discrepancy detection comparing Polish Output
        // + linked Workspace GLOSSARY.md / active context against Transcript near-misses.
        let _ = crate::memory::detect_and_enqueue_post_polish_discrepancies_in_conn(
            &tx,
            workspace_id,
            capture_id,
            capture_duration_ms,
            &payload.summary,
            &payload.content_md,
            &payload.memory_cards,
            now,
        )?;

        // Update sessionPolishTokens in app_settings.extra_json & compute workspace total
        let sql_sum_tokens: i64 = tx.query_row(
            "SELECT COALESCE(SUM(po.tokens_used), 0)
             FROM polish_outputs po
             INNER JOIN captures c ON c.id = po.capture_id
             WHERE c.workspace_id = ?1",
            params![workspace_id],
            |r| r.get(0),
        )?;
        let mut llm_cfg = Self::load_llm_app_config_in_conn(&tx)?;
        let prev_tracked = llm_cfg
            .session_polish_tokens_by_workspace
            .get(workspace_id)
            .copied()
            .unwrap_or(0);
        let next_session_tokens = sql_sum_tokens.max(prev_tracked + tokens_used);
        llm_cfg
            .session_polish_tokens_by_workspace
            .insert(workspace_id.to_string(), next_session_tokens);
        Self::save_llm_app_config_in_conn(&tx, &llm_cfg)?;

        tx.commit()?;

        let output = PolishOutputSummary {
            id: output_id,
            capture_id: capture_id.to_string(),
            profile_id: Some(profile_id.to_string()),
            profile_name: profile_name.to_string(),
            version_num: next_version,
            provider: provider.to_string(),
            model: model.to_string(),
            tokens_used,
            summary: payload.summary,
            content_md: payload.content_md,
            created_at,
        };

        Ok(RunPolishResult {
            output,
            added_tasks,
            deduplicated_task_count,
            session_polish_tokens: next_session_tokens,
        })
    }
}

fn heal_excerpt_with_vocab(raw: &str, vocab_pairs: &[(String, String)]) -> String {
    let mut text = raw.to_string();
    for (wrong, canonical) in vocab_pairs {
        if let Some((healed, _)) =
            crate::memory::replace_phrase_case_insensitive_with_boundaries(&text, wrong, canonical)
        {
            text = healed;
        }
    }
    text
}

fn note_keywords(line: &str) -> Vec<String> {
    line.split(|c: char| !c.is_alphanumeric())
        .map(|tok| tok.to_lowercase())
        .filter(|tok| tok.chars().count() >= 4)
        .collect()
}

fn synthesize_offline_fallback(
    detail: &crate::models::CaptureDetail,
    profile: &PolishProfileSummary,
    vocab_pairs: &[(String, String)],
    context_tokens: usize,
    matched_skills: &[(String, String)],
) -> (ParsedPolishPayload, i64) {
    let block_count = detail.blocks.len() as i64;
    let lead_raw: String = detail
        .blocks
        .first()
        .map(|b| b.text.chars().take(120).collect())
        .unwrap_or_else(|| detail.title.clone());
    let lead_excerpt = heal_excerpt_with_vocab(&lead_raw, vocab_pairs);

    let mut lines: Vec<String> = Vec::new();
    let mut extracted_tasks = Vec::new();
    let user_notes = detail.meeting_notes_md.trim();
    let mut used_block_ids: HashSet<&str> = HashSet::new();

    if !user_notes.is_empty() {
        lines.push("## Your Notes & Key Points".to_string());
        for raw_line in user_notes.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                lines.push(trimmed.to_string());
                continue;
            }
            let bullet_line = if trimmed.starts_with('-') || trimmed.starts_with('*') {
                trimmed.to_string()
            } else {
                format!("- {trimmed}")
            };
            lines.push(bullet_line);

            // Attach best-matching transcript context directly beneath the user's bullet spine.
            let kws = note_keywords(trimmed);
            if !kws.is_empty() {
                let best_block = detail
                    .blocks
                    .iter()
                    .filter(|b| !used_block_ids.contains(b.id.as_str()))
                    .map(|b| {
                        let lower = b.text.to_lowercase();
                        let hits = kws.iter().filter(|kw| lower.contains(kw.as_str())).count();
                        (hits, b)
                    })
                    .filter(|(hits, _)| *hits > 0)
                    .max_by_key(|(hits, _)| *hits)
                    .map(|(_, b)| b);
                if let Some(blk) = best_block {
                    used_block_ids.insert(blk.id.as_str());
                    let snippet_raw: String = blk.text.chars().take(160).collect();
                    let snippet = heal_excerpt_with_vocab(&snippet_raw, vocab_pairs);
                    lines.push(format!(
                        "  - Transcript [{}]: {}",
                        format_mm_ss(blk.start_ms),
                        snippet
                    ));
                }
            }
        }

        let remaining_blocks: Vec<_> = detail
            .blocks
            .iter()
            .filter(|b| !used_block_ids.contains(b.id.as_str()) && !b.text.trim().is_empty())
            .take(3)
            .collect();
        if !remaining_blocks.is_empty() {
            lines.push(String::new());
            lines.push("## Transcript Context".to_string());
            for blk in remaining_blocks {
                let snippet_raw: String = blk.text.chars().take(160).collect();
                let snippet = heal_excerpt_with_vocab(&snippet_raw, vocab_pairs);
                lines.push(format!(
                    "- [{}] {}",
                    format_mm_ss(blk.start_ms),
                    snippet
                ));
            }
        }
    } else {
        lines.push(format!(
            "- Evaluated {} source time blocks in `{}`.",
            block_count, detail.title
        ));
    }

    if !vocab_pairs.is_empty() || context_tokens > 0 {
        lines.push(format!(
            "- Applied {} active Harness Memory vocabulary mappings and {} tok of linked Workspace context.",
            vocab_pairs.len(),
            context_tokens
        ));
    }

    if !matched_skills.is_empty() {
        let skill_names: Vec<&str> = matched_skills
            .iter()
            .map(|(id, name)| if name.trim().is_empty() { id.as_str() } else { name.as_str() })
            .collect();
        lines.push(format!(
            "- Applied local skills: {}",
            skill_names.join(", ")
        ));
    }

    for blk in &detail.blocks {
        if let Some(ref note) = blk.editor_note {
            let trimmed = note.trim();
            if !trimmed.is_empty() {
                lines.push(format!(
                    "- Incorporated Editor Note at {}: {}",
                    format_mm_ss(blk.start_ms),
                    trimmed
                ));
                if let Some(action_rest) = trimmed
                    .strip_prefix("TODO:")
                    .or_else(|| trimmed.strip_prefix("Task:"))
                    .or_else(|| trimmed.strip_prefix("Action:"))
                {
                    let task_txt = action_rest.trim();
                    if !task_txt.is_empty() {
                        extracted_tasks.push(ExtractedPolishTask {
                            text: task_txt.to_string(),
                            owner: None,
                            source_ms: blk.start_ms,
                        });
                    }
                }
            }
        }
    }

    lines.push(format!(
        "- Stored as non-destructive sibling output for `{}` alongside `Transcript`.",
        profile.name
    ));

    let tokens_used = 420 + block_count * 85 + (context_tokens as i64).min(600);
    let summary = if !user_notes.is_empty() {
        let first_note = user_notes
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or(&detail.title)
            .trim_start_matches(['-', '*', '#', ' ']);
        format!(
            "{} — merged user notes (\"{}\") with {} transcript blocks (\"{}\").",
            profile.name, first_note, block_count, lead_excerpt
        )
    } else {
        format!(
            "Non-destructive {} synthesized from {} time-aligned {} blocks (\"{}\"). The spoken Transcript remains untouched.",
            profile.name,
            block_count,
            detail.capture_kind.as_str(),
            lead_excerpt
        )
    };

    (
        ParsedPolishPayload {
            summary,
            content_md: lines.join("\n"),
            tasks: extracted_tasks,
            memory_cards: Vec::new(),
        },
        tokens_used,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Area, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput};
    use tempfile::TempDir;

    fn make_capture(
        svc: &VhService,
        ws_id: &str,
        duration_ms: i64,
        blocks: Vec<NewBlockInput>,
        now: DateTime<Utc>,
    ) -> crate::models::CaptureDetail {
        svc.create_capture(
            NewCaptureInput {
                workspace_id: ws_id.to_string(),
                title: "Architektur Sync".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Dual-track".into(),
                asr_model: "parakeet-ultra".into(),
                duration_ms,
                waveform_peaks_20hz: vec![12, 24],
                tags: vec!["q3".into()],
                speakers: vec![],
                blocks,
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn hybrid_notes_merge_language_matching_brief_mode_and_private_firewall() {
        let dir = TempDir::new().unwrap();
        let now = Utc::now();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Hybrid Test", now).unwrap();

        let cap = make_capture(
            &svc,
            &ws.id,
            90_000,
            vec![
                NewBlockInput {
                    start_ms: 5_000,
                    end_ms: 25_000,
                    speaker_slot_id: None,
                    text: "Wir migrieren die PipeWire Audio Pipeline im Q3 auf die neue SDK API."
                        .into(),
                },
                NewBlockInput {
                    start_ms: 30_000,
                    end_ms: 60_000,
                    speaker_slot_id: None,
                    text: "Beim Pricing gab es Feedback vom Kunden zur Enterprise Lizenz.".into(),
                },
            ],
            now,
        );

        // Save pre-meeting agenda, snapshot it, then add live notes during the call.
        svc.update_capture_meeting_notes(&cap.id, "- Agenda: **PipeWire** Migration")
            .unwrap();
        svc.snapshot_pre_meeting_notes(&cap.id).unwrap();
        svc.update_capture_meeting_notes(
            &cap.id,
            "- **PipeWire** Migration Q3\n- Pricing Feedback Enterprise",
        )
        .unwrap();

        // Store a strictly firewalled Private Note that must NEVER leak into Polish!
        let secret_margin = "CONFIDENTIAL_MARGIN_FLOOR_42_PERCENT_DO_NOT_LEAK";
        svc.upsert_private_note(&cap.id, secret_margin, now)
            .unwrap();

        let (req, _, _) = svc
            .build_polish_completion_request(
                &cap.id,
                "prof-meeting-distill",
                "deepseek",
                "deepseek-chat",
                now,
            )
            .unwrap();

        // 1. No hardcoded English constraint; language matching & anti-filler rules present.
        assert!(!req.system_prompt.contains("English synthesis"));
        assert!(req.system_prompt.contains("SAME primary language"));
        assert!(req.system_prompt.contains("Meeting Overview"));
        assert!(req.system_prompt.contains("Here is the summary"));
        assert!(req.system_prompt.contains("BRIEF MODE"));
        assert!(req.system_prompt.contains("HYBRID NOTES MERGE"));

        // 2. Pre-meeting snapshot + live meeting notes appear in prompt.
        assert!(req.user_prompt.contains("PRE-MEETING AGENDA (SNAPSHOT):"));
        assert!(req.user_prompt.contains("Agenda: **PipeWire** Migration"));
        assert!(req
            .user_prompt
            .contains("USER'S OWN MEETING NOTES (STRUCTURAL SPINE — PRESERVE & EXPAND):"));
        assert!(req.user_prompt.contains("Pricing Feedback Enterprise"));

        // 3. Firewalled private note is NEVER present in prompt.
        assert!(!req.system_prompt.contains(secret_margin));
        assert!(!req.user_prompt.contains(secret_margin));

        // 4. Offline fallback weaves user notes at top + attaches transcript context, never leaks private notes.
        let offline = svc
            .run_polish_profile(
                RunPolishRequest {
                    capture_id: cap.id.clone(),
                    profile_id: "prof-meeting-distill".into(),
                    provider_override: Some("offline_local".into()),
                    model_override: None,
                },
                now,
            )
            .await
            .unwrap();

        assert!(offline
            .output
            .content_md
            .starts_with("## Your Notes & Key Points"));
        assert!(offline.output.content_md.contains("**PipeWire** Migration Q3"));
        assert!(offline.output.content_md.contains("Transcript [00:05]:"));
        assert!(!offline.output.content_md.contains(secret_margin));
        assert!(!offline.output.summary.contains(secret_margin));
    }

    #[test]
    fn brief_mode_omitted_for_long_captures_with_enough_words() {
        let dir = TempDir::new().unwrap();
        let now = Utc::now();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Long Test", now).unwrap();

        let long_text = "architecture decision record pipewire capture latency benchmark "
            .repeat(50);
        let cap = make_capture(
            &svc,
            &ws.id,
            300_000,
            vec![NewBlockInput {
                start_ms: 0,
                end_ms: 300_000,
                speaker_slot_id: None,
                text: long_text,
            }],
            now,
        );

        let (req, _, _) = svc
            .build_polish_completion_request(
                &cap.id,
                "prof-meeting-distill",
                "deepseek",
                "deepseek-chat",
                now,
            )
            .unwrap();

        assert!(!req.system_prompt.contains("BRIEF MODE"));
    }
}
