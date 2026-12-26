//! Notion REST API export connector (`https://api.notion.com/v1/pages`).
//!
//! Stores the Notion Integration Token exclusively in `SecretStore` (`NOTION_API_KEY`)
//! and target parent configuration (`page` or `database` ID) in `kv_settings`.
//! Exports a formatted capture page (summary, open action items as `to_do` blocks,
//! speaker breakdown, and timestamped transcript) and returns the created Notion URL.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{VhError, VhResult};
use crate::service::VhService;
use crate::transcription::catalog::build_loopback_aware_http_client;

pub const NOTION_API_KEY_SECRET: &str = "NOTION_API_KEY";
pub const NOTION_API_VERSION: &str = "2022-06-28";
pub const DEFAULT_NOTION_API_BASE: &str = "https://api.notion.com/v1";
const EXTRA_JSON_NOTION_KEY: &str = "notion_connector_v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotionParentKind {
    Page,
    Database,
}

impl Default for NotionParentKind {
    fn default() -> Self {
        Self::Page
    }
}

fn default_title_property() -> String {
    "Name".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionConnectorConfig {
    pub parent_kind: NotionParentKind,
    pub parent_id: String,
    pub api_base_url: Option<String>,
    pub has_api_key: bool,
    #[serde(default = "default_title_property")]
    pub title_property: String,
    #[serde(default = "default_true")]
    pub include_transcript: bool,
}

impl Default for NotionConnectorConfig {
    fn default() -> Self {
        Self {
            parent_kind: NotionParentKind::Page,
            parent_id: String::new(),
            api_base_url: None,
            has_api_key: false,
            title_property: default_title_property(),
            include_transcript: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNotionConfigInput {
    pub parent_kind: Option<NotionParentKind>,
    pub parent_id: Option<String>,
    pub api_base_url: Option<String>,
    pub title_property: Option<String>,
    pub include_transcript: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionConnectionTestResult {
    pub ok: bool,
    pub bot_name: Option<String>,
    pub target_title: Option<String>,
    pub target_kind: NotionParentKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionExportResult {
    pub capture_id: String,
    pub page_id: String,
    pub url: String,
    pub title: String,
    pub blocks_sent: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredNotionConfig {
    #[serde(default)]
    parent_kind: NotionParentKind,
    #[serde(default)]
    parent_id: String,
    #[serde(default)]
    api_base_url: Option<String>,
    #[serde(default = "default_title_property")]
    title_property: String,
    #[serde(default = "default_true")]
    include_transcript: bool,
}

impl Default for StoredNotionConfig {
    fn default() -> Self {
        Self {
            parent_kind: NotionParentKind::Page,
            parent_id: String::new(),
            api_base_url: None,
            title_property: default_title_property(),
            include_transcript: true,
        }
    }
}

fn format_mm_ss(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    format!("{:02}:{:02}", total_secs / 60, total_secs % 60)
}

fn rich_text_chunks(text: &str) -> Vec<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return vec![json!({ "type": "text", "text": { "content": " " } })];
    }
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for ch in trimmed.chars() {
        cur.push(ch);
        if cur.len() >= 1800 {
            chunks.push(json!({ "type": "text", "text": { "content": cur.clone() } }));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        chunks.push(json!({ "type": "text", "text": { "content": cur } }));
    }
    chunks
}

fn normalize_notion_id(raw: &str) -> String {
    let trimmed = raw.trim();
    // Accept full Notion URLs like `https://www.notion.so/My-Page-0123456789abcdef0123456789abcdef`
    let candidate = trimmed
        .split('?')
        .next()
        .unwrap_or(trimmed)
        .rsplit('/')
        .next()
        .unwrap_or(trimmed);
    let hex: String = candidate
        .chars()
        .rev()
        .filter(|c| c.is_ascii_hexdigit())
        .take(32)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if hex.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    } else {
        trimmed.to_string()
    }
}

impl VhService {
    pub fn get_notion_config(&self) -> VhResult<NotionConnectorConfig> {
        let stored: StoredNotionConfig = {
            let conn = self.lock_conn()?;
            let raw: Option<String> = conn
                .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .optional()?;
            raw.as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .and_then(|v| v.get(EXTRA_JSON_NOTION_KEY).cloned())
                .and_then(|sub| serde_json::from_value::<StoredNotionConfig>(sub).ok())
                .unwrap_or_default()
        };
        let has_api_key = self
            .secret_store()
            .get_secret(NOTION_API_KEY_SECRET)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        Ok(NotionConnectorConfig {
            parent_kind: stored.parent_kind,
            parent_id: stored.parent_id,
            api_base_url: stored.api_base_url,
            has_api_key,
            title_property: if stored.title_property.trim().is_empty() {
                default_title_property()
            } else {
                stored.title_property
            },
            include_transcript: stored.include_transcript,
        })
    }

    pub fn update_notion_config(
        &self,
        input: UpdateNotionConfigInput,
    ) -> VhResult<NotionConnectorConfig> {
        let mut current = self.get_notion_config()?;
        if let Some(kind) = input.parent_kind {
            current.parent_kind = kind;
        }
        if let Some(pid) = input.parent_id {
            current.parent_id = normalize_notion_id(&pid);
        }
        if let Some(base) = input.api_base_url {
            let trimmed = base.trim().to_string();
            current.api_base_url = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }
        if let Some(tp) = input.title_property {
            let trimmed = tp.trim().to_string();
            current.title_property = if trimmed.is_empty() {
                default_title_property()
            } else {
                trimmed
            };
        }
        if let Some(inc) = input.include_transcript {
            current.include_transcript = inc;
        }

        let stored = StoredNotionConfig {
            parent_kind: current.parent_kind,
            parent_id: current.parent_id.clone(),
            api_base_url: current.api_base_url.clone(),
            title_property: current.title_property.clone(),
            include_transcript: current.include_transcript,
        };
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()?;
        let mut root_map = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(s).ok())
            .unwrap_or_default();
        root_map.insert(EXTRA_JSON_NOTION_KEY.into(), serde_json::to_value(&stored)?);
        let updated_json = serde_json::to_string(&Value::Object(root_map))?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![updated_json],
        )?;
        Ok(current)
    }

    pub fn set_notion_api_key(&self, api_key: &str) -> VhResult<NotionConnectorConfig> {
        self.secret_store()
            .set_secret(NOTION_API_KEY_SECRET, api_key)?;
        self.get_notion_config()
    }

    pub fn clear_notion_api_key(&self) -> VhResult<NotionConnectorConfig> {
        self.secret_store().delete_secret(NOTION_API_KEY_SECRET)?;
        self.get_notion_config()
    }

    pub async fn test_notion_connection(&self) -> VhResult<NotionConnectionTestResult> {
        let cfg = self.get_notion_config()?;
        let api_key = self
            .secret_store()
            .get_secret(NOTION_API_KEY_SECRET)?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                VhError::Validation(
                    "Notion API token is not configured. Add an internal integration token first."
                        .into(),
                )
            })?;

        let base = cfg
            .api_base_url
            .as_deref()
            .unwrap_or(DEFAULT_NOTION_API_BASE)
            .trim_end_matches('/');
        let me_url = format!("{base}/users/me");
        let client = build_loopback_aware_http_client(&me_url)?;
        let me_resp = client
            .get(&me_url)
            .header("Authorization", format!("Bearer {}", api_key.trim()))
            .header("Notion-Version", NOTION_API_VERSION)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Notion connection check failed: {e}")))?;

        if !me_resp.status().is_success() {
            let status = me_resp.status();
            let body = me_resp.text().await.unwrap_or_default();
            return Ok(NotionConnectionTestResult {
                ok: false,
                bot_name: None,
                target_title: None,
                target_kind: cfg.parent_kind,
                message: format!("Token rejected by Notion (HTTP {status}): {body}"),
            });
        }

        let me_val: Value = me_resp.json().await.unwrap_or(Value::Null);
        let bot_name = me_val
            .get("name")
            .and_then(Value::as_str)
            .map(String::from);

        if cfg.parent_id.trim().is_empty() {
            return Ok(NotionConnectionTestResult {
                ok: true,
                bot_name: bot_name.clone(),
                target_title: None,
                target_kind: cfg.parent_kind,
                message: format!(
                    "Token valid ({}), but no target Page/Database ID is set yet.",
                    bot_name.as_deref().unwrap_or("Notion Integration")
                ),
            });
        }

        let target_url = match cfg.parent_kind {
            NotionParentKind::Page => format!("{base}/pages/{}", cfg.parent_id),
            NotionParentKind::Database => format!("{base}/databases/{}", cfg.parent_id),
        };
        let target_resp = client
            .get(&target_url)
            .header("Authorization", format!("Bearer {}", api_key.trim()))
            .header("Notion-Version", NOTION_API_VERSION)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Notion target check failed: {e}")))?;

        if !target_resp.status().is_success() {
            let status = target_resp.status();
            return Ok(NotionConnectionTestResult {
                ok: false,
                bot_name,
                target_title: None,
                target_kind: cfg.parent_kind,
                message: format!(
                    "Token works, but Notion target returned HTTP {status}. Share the page/database with your integration."
                ),
            });
        }

        let target_val: Value = target_resp.json().await.unwrap_or(Value::Null);
        let target_title = extract_notion_object_title(&target_val);
        Ok(NotionConnectionTestResult {
            ok: true,
            bot_name: bot_name.clone(),
            target_title: target_title.clone(),
            target_kind: cfg.parent_kind,
            message: format!(
                "Connected to {}{}.",
                target_title.as_deref().unwrap_or("Notion target"),
                bot_name
                    .as_deref()
                    .map(|b| format!(" via {b}"))
                    .unwrap_or_default()
            ),
        })
    }

    pub async fn export_capture_to_notion(
        &self,
        capture_id: &str,
        now: DateTime<Utc>,
    ) -> VhResult<NotionExportResult> {
        let cfg = self.get_notion_config()?;
        let api_key = self
            .secret_store()
            .get_secret(NOTION_API_KEY_SECRET)?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                VhError::Validation(
                    "Notion API token is not configured. Add an internal integration token in Settings → Connectors.".into(),
                )
            })?;
        if cfg.parent_id.trim().is_empty() {
            return Err(VhError::Validation(
                "Notion target Page or Database ID is not configured.".into(),
            ));
        }

        let detail = self.get_capture_detail(capture_id, now)?;
        let mut children: Vec<Value> = Vec::new();

        // Metadata callout
        let speaker_names: Vec<String> = detail.speakers.iter().map(|s| s.name.clone()).collect();
        let meta_line = format!(
            "Captured {} · Area: {} · Speakers: {}",
            detail.recorded_at,
            detail.area.as_str(),
            if speaker_names.is_empty() {
                "Self".to_string()
            } else {
                speaker_names.join(", ")
            }
        );
        children.push(json!({
            "object": "block",
            "type": "callout",
            "callout": {
                "rich_text": rich_text_chunks(&meta_line)
            }
        }));

        // Latest summary/polish output if present
        if let Some(latest) = detail.polish_outputs.first() {
            children.push(json!({
                "object": "block",
                "type": "heading_2",
                "heading_2": { "rich_text": rich_text_chunks(&format!("Summary ({})", latest.profile_name)) }
            }));
            for para in latest.content_md.split("\n\n").filter(|p| !p.trim().is_empty()) {
                children.push(json!({
                    "object": "block",
                    "type": "paragraph",
                    "paragraph": { "rich_text": rich_text_chunks(para) }
                }));
            }
        }

        // Action items
        if !detail.tasks.is_empty() {
            children.push(json!({
                "object": "block",
                "type": "heading_2",
                "heading_2": { "rich_text": rich_text_chunks("Action Items") }
            }));
            for task in &detail.tasks {
                children.push(json!({
                    "object": "block",
                    "type": "to_do",
                    "to_do": {
                        "checked": task.done,
                        "rich_text": rich_text_chunks(&task.text)
                    }
                }));
            }
        }

        // Transcript blocks (Notion caps initial children at 100 blocks)
        if cfg.include_transcript {
            children.push(json!({
                "object": "block",
                "type": "heading_2",
                "heading_2": { "rich_text": rich_text_chunks("Transcript") }
            }));
            let speaker_name_by_id: std::collections::HashMap<&str, &str> = detail
                .speakers
                .iter()
                .map(|s| (s.id.as_str(), s.name.as_str()))
                .collect();
            for blk in &detail.blocks {
                if children.len() >= 98 {
                    break;
                }
                if blk.text.trim().is_empty() {
                    continue;
                }
                let spk_name = blk
                    .speaker_id
                    .as_deref()
                    .and_then(|id| speaker_name_by_id.get(id).copied());
                let prefix = match spk_name {
                    Some(name) if !name.trim().is_empty() => {
                        format!("[{}] {}: ", format_mm_ss(blk.start_ms), name.trim())
                    }
                    _ => format!("[{}] ", format_mm_ss(blk.start_ms)),
                };
                children.push(json!({
                    "object": "block",
                    "type": "paragraph",
                    "paragraph": { "rich_text": rich_text_chunks(&format!("{prefix}{}", blk.text.trim())) }
                }));
            }
        }

        let parent = match cfg.parent_kind {
            NotionParentKind::Page => json!({ "page_id": cfg.parent_id }),
            NotionParentKind::Database => json!({ "database_id": cfg.parent_id }),
        };
        let title_prop_name = if cfg.title_property.trim().is_empty() {
            "Name"
        } else {
            cfg.title_property.trim()
        };
        let properties = match cfg.parent_kind {
            NotionParentKind::Page => json!({
                "title": { "title": rich_text_chunks(&detail.title) }
            }),
            NotionParentKind::Database => {
                let mut map = serde_json::Map::new();
                map.insert(
                    title_prop_name.to_string(),
                    json!({ "title": rich_text_chunks(&detail.title) }),
                );
                Value::Object(map)
            }
        };

        let blocks_sent = children.len();
        let body = json!({
            "parent": parent,
            "properties": properties,
            "children": children
        });

        let base = cfg
            .api_base_url
            .as_deref()
            .unwrap_or(DEFAULT_NOTION_API_BASE)
            .trim_end_matches('/');
        let url = format!("{base}/pages");
        let client = build_loopback_aware_http_client(&url)?;
        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key.trim()))
            .header("Notion-Version", NOTION_API_VERSION)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Notion API request failed: {e}")))?;

        let status = resp.status();
        let resp_text = resp
            .text()
            .await
            .map_err(|e| VhError::Provider(format!("Failed reading Notion API response: {e}")))?;
        if !status.is_success() {
            return Err(VhError::Provider(format!(
                "Notion API returned HTTP {status}: {resp_text}"
            )));
        }

        let parsed: Value = serde_json::from_str(&resp_text).map_err(|e| {
            VhError::Provider(format!("Invalid JSON returned by Notion API: {e}"))
        })?;
        let page_id = parsed
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let page_url = parsed
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("https://www.notion.so")
            .to_string();

        Ok(NotionExportResult {
            capture_id: detail.id,
            page_id,
            url: page_url,
            title: detail.title,
            blocks_sent,
        })
    }
}

fn extract_notion_object_title(val: &Value) -> Option<String> {
    if let Some(arr) = val.get("title").and_then(Value::as_array) {
        let joined: String = arr
            .iter()
            .filter_map(|item| item.get("plain_text").and_then(Value::as_str))
            .collect();
        if !joined.trim().is_empty() {
            return Some(joined.trim().to_string());
        }
    }
    if let Some(props) = val.get("properties").and_then(Value::as_object) {
        for prop in props.values() {
            if let Some(arr) = prop.get("title").and_then(Value::as_array) {
                let joined: String = arr
                    .iter()
                    .filter_map(|item| item.get("plain_text").and_then(Value::as_str))
                    .collect();
                if !joined.trim().is_empty() {
                    return Some(joined.trim().to_string());
                }
            }
        }
    }
    None
}
