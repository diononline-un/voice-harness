//! Model Context Protocol (MCP) JSON-RPC 2.0 Stdio Server &
//! Claude Desktop Connector Status / Installer (R2 / Spec §4.2).

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::hub::{
    CommitmentItem, DailyScrubSnapshot, LinkedCaptureExcerpt, PersonHubSummary, ProjectHubSummary,
};
use crate::models::{CaptureFilter, CaptureSortRule};
use crate::polish::{ExtractedPolishTask, ParsedPolishPayload, RunPolishRequest};
use crate::service::VhService;

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MCP_SERVER_NAME: &str = "voice-harness";
pub const MCP_SERVER_VERSION: &str = "0.1.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDescriptor {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectorStatus {
    pub server_name: String,
    pub binary_path: String,
    pub launch_args: Vec<String>,
    pub claude_config_path: String,
    pub claude_config_exists: bool,
    pub is_installed: bool,
    pub config_snippet_json: String,
    pub tools: Vec<McpToolDescriptor>,
    pub resources: Vec<String>,
}

pub fn mcp_tool_descriptors() -> Vec<McpToolDescriptor> {
    vec![
        McpToolDescriptor {
            name: "list_workspaces".into(),
            description: "List all Voice Harness workspaces and capture counts.".into(),
        },
        McpToolDescriptor {
            name: "list_captures".into(),
            description: "List captures in a workspace with optional bucket, search query, and Notion-like multi-rule sorting.".into(),
        },
        McpToolDescriptor {
            name: "get_capture_transcript".into(),
            description: "Read full capture metadata, speakers, transcript blocks, editor notes, polish outputs, and tasks.".into(),
        },
        McpToolDescriptor {
            name: "search_archive".into(),
            description: "Full-text search (FTS5) across captures, transcript blocks, editor notes, tags, speakers, and polish outputs with jumpMs.".into(),
        },
        McpToolDescriptor {
            name: "generate_summary_and_action_items".into(),
            description: "Persist MCP-synthesized summary & action items or run a configured provider Polish Profile without mutating the spoken Transcript.".into(),
        },
        McpToolDescriptor {
            name: "list_upcoming_calendar".into(),
            description: "List upcoming calendar events across ICS and Maton calendar sources over a 1..31 day horizon.".into(),
        },
        McpToolDescriptor {
            name: "get_project_tracking".into(),
            description: "Read optional outcome, meeting progress, and project track tracking snapshot for a workspace or capture.".into(),
        },
        McpToolDescriptor {
            name: "get_project_brief".into(),
            description: "Read a project's rolling brief, open commitments, and linked capture summaries (strictly excluding private notes).".into(),
        },
        McpToolDescriptor {
            name: "get_person_context".into(),
            description: "Read a person's CRM summary, open commitments, and linked capture summaries (strictly excluding private notes).".into(),
        },
        McpToolDescriptor {
            name: "daily_digest".into(),
            description: "Read the workspace daily scrub digest: due/overdue commitments, deferrals, recent recaps, pre-call briefs, and hub counts (strictly excluding private notes).".into(),
        },
    ]
}

pub fn mcp_resource_patterns() -> Vec<String> {
    vec![
        "voice-harness://workspaces/{id}/captures".into(),
        "voice-harness://captures/{id}/transcript".into(),
    ]
}

pub fn default_claude_desktop_config_path() -> PathBuf {
    let config_root = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            home.join(".config")
        });
    config_root.join("Claude").join("claude_desktop_config.json")
}

pub fn resolve_voice_harness_binary_path() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "voice-harness".to_string())
}

pub fn get_mcp_connector_status() -> VhResult<McpConnectorStatus> {
    get_mcp_connector_status_at(&default_claude_desktop_config_path())
}

pub fn get_mcp_connector_status_at(claude_cfg_path: &Path) -> VhResult<McpConnectorStatus> {
    let binary_path = resolve_voice_harness_binary_path();
    let launch_args = vec!["--mcp".to_string()];

    let snippet = json!({
        "mcpServers": {
            MCP_SERVER_NAME: {
                "command": binary_path,
                "args": launch_args
            }
        }
    });
    let config_snippet_json = serde_json::to_string_pretty(&snippet)?;

    let claude_config_exists = claude_cfg_path.exists();
    let is_installed = if claude_config_exists {
        fs::read_to_string(claude_cfg_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|root| {
                let srv = root.get("mcpServers")?.get(MCP_SERVER_NAME)?;
                let cmd = srv.get("command")?.as_str()?;
                let has_mcp_arg = srv
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().any(|a| a.as_str() == Some("--mcp")))
                    .unwrap_or(false);
                Some(!cmd.trim().is_empty() && has_mcp_arg)
            })
            .unwrap_or(false)
    } else {
        false
    };

    Ok(McpConnectorStatus {
        server_name: MCP_SERVER_NAME.to_string(),
        binary_path,
        launch_args,
        claude_config_path: claude_cfg_path.to_string_lossy().into_owned(),
        claude_config_exists,
        is_installed,
        config_snippet_json,
        tools: mcp_tool_descriptors(),
        resources: mcp_resource_patterns(),
    })
}

pub fn install_claude_desktop_mcp() -> VhResult<McpConnectorStatus> {
    install_claude_desktop_mcp_at(&default_claude_desktop_config_path())
}

pub fn install_claude_desktop_mcp_at(claude_cfg_path: &Path) -> VhResult<McpConnectorStatus> {
    if let Some(parent) = claude_cfg_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut root_obj = if claude_cfg_path.exists() {
        let raw = fs::read_to_string(claude_cfg_path)?;
        if raw.trim().is_empty() {
            serde_json::Map::new()
        } else {
            let parsed: Value = serde_json::from_str(&raw).map_err(|e| {
                VhError::Validation(format!(
                    "Existing Claude Desktop config '{}' is invalid JSON: {e}",
                    claude_cfg_path.display()
                ))
            })?;
            parsed.as_object().cloned().ok_or_else(|| {
                VhError::Validation(format!(
                    "Existing Claude Desktop config '{}' must be a JSON object",
                    claude_cfg_path.display()
                ))
            })?
        }
    } else {
        serde_json::Map::new()
    };

    let binary_path = resolve_voice_harness_binary_path();
    let mut mcp_servers = root_obj
        .get("mcpServers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    mcp_servers.insert(
        MCP_SERVER_NAME.to_string(),
        json!({
            "command": binary_path,
            "args": ["--mcp"]
        }),
    );
    root_obj.insert("mcpServers".to_string(), Value::Object(mcp_servers));

    let serialized = serde_json::to_string_pretty(&Value::Object(root_obj))?;
    let parent = claude_cfg_path
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let tmp_path = parent.join(format!(".claude_desktop_config.tmp.{}", Uuid::new_v4()));
    fs::write(&tmp_path, format!("{serialized}\n"))?;
    if let Err(err) = fs::rename(&tmp_path, claude_cfg_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    get_mcp_connector_status_at(claude_cfg_path)
}

// ============================================================================
// JSON-RPC 2.0 MCP Server
// ============================================================================

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}

pub fn handle_mcp_json_line(service: &VhService, line: &str) -> Option<Value> {
    if tokio::runtime::Handle::try_current().is_ok() {
        let service_cloned = service.clone();
        let line_owned = line.to_string();
        std::thread::scope(|s| {
            s.spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok()?;
                rt.block_on(handle_mcp_json_line_async(&service_cloned, &line_owned))
            })
            .join()
            .ok()
            .flatten()
        })
    } else {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return Some(jsonrpc_error(
                Value::Null,
                -32603,
                "Failed to create tokio runtime",
            ));
        };
        rt.block_on(handle_mcp_json_line_async(service, line))
    }
}

pub async fn handle_mcp_json_line_async(service: &VhService, line: &str) -> Option<Value> {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(jsonrpc_error(Value::Null, -32700, format!("Parse error: {e}")));
        }
    };

    let Some(req) = parsed.as_object() else {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON object",
        ));
    };

    let id_opt = req.get("id").cloned();
    let Some(method) = req.get("method").and_then(Value::as_str) else {
        return Some(jsonrpc_error(
            id_opt.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: missing string 'method'",
        ));
    };

    // JSON-RPC notifications have no "id" and must receive no response
    if id_opt.is_none() || method.starts_with("notifications/") && id_opt.is_none() {
        return None;
    }
    let id = id_opt.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => Some(jsonrpc_result(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {},
                    "resources": {}
                },
                "serverInfo": {
                    "name": MCP_SERVER_NAME,
                    "version": MCP_SERVER_VERSION
                }
            }),
        )),
        "ping" => Some(jsonrpc_result(id, json!({}))),
        "tools/list" => Some(jsonrpc_result(id, json!({ "tools": mcp_tools_schema() }))),
        "tools/call" => Some(handle_tools_call(service, id, params).await),
        "resources/list" => Some(handle_resources_list(service, id)),
        "resources/read" => Some(handle_resources_read(service, id, params)),
        _ => Some(jsonrpc_error(
            id,
            -32601,
            format!("Method not found: {method}"),
        )),
    }
}

pub fn run_mcp_stdio(service: VhService) -> VhResult<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| VhError::Concurrency(format!("Failed to initialize MCP runtime: {e}")))?;

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = rt.block_on(handle_mcp_json_line_async(&service, trimmed)) {
            let encoded = serde_json::to_string(&resp)?;
            writeln!(writer, "{encoded}")?;
            writer.flush()?;
        }
    }

    Ok(())
}

fn mcp_tools_schema() -> Vec<Value> {
    vec![
        json!({
            "name": "list_workspaces",
            "description": "List all Voice Harness workspaces and capture counts.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "list_captures",
            "description": "List captures in a workspace with optional bucket, search query, and Notion-like sort rules.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "bucket": { "type": "string" },
                    "search_query": { "type": "string" },
                    "sort_rules": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "field": { "type": "string" },
                                "direction": { "type": "string" }
                            },
                            "required": ["field", "direction"]
                        }
                    },
                    "limit": { "type": "integer", "minimum": 1 }
                }
            }
        }),
        json!({
            "name": "get_capture_transcript",
            "description": "Read full capture metadata, speakers, transcript blocks, editor notes, polish outputs, and tasks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "capture_id": { "type": "string" }
                },
                "required": ["capture_id"]
            }
        }),
        json!({
            "name": "search_archive",
            "description": "Full-text search (FTS5) across captures, transcript blocks, editor notes, tags, speakers, and polish outputs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1 }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "generate_summary_and_action_items",
            "description": "Persist a non-destructive PolishOutput + deduplicated Tasks (either synthesized directly by MCP client or via configured LLM provider).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "capture_id": { "type": "string" },
                    "profile_id": { "type": "string" },
                    "provider_id": { "type": "string" },
                    "model": { "type": "string" },
                    "summary": { "type": "string" },
                    "content_md": { "type": "string" },
                    "tasks": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": { "type": "string" },
                                "owner": { "type": ["string", "null"] },
                                "source_ms": { "type": "integer" },
                                "sourceMs": { "type": "integer" }
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["capture_id"]
            }
        }),
        json!({
            "name": "list_upcoming_calendar",
            "description": "List upcoming calendar events across ICS and Maton calendar sources over a 1..31 day horizon.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "horizon_days": { "type": "integer", "minimum": 1, "maximum": 31 }
                }
            }
        }),
        json!({
            "name": "get_project_tracking",
            "description": "Read optional outcome, meeting progress, and project track tracking snapshot for a workspace or capture.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "capture_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "get_project_brief",
            "description": "Read a project's rolling brief, open commitments, and linked capture summaries (strictly excluding private notes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspaceId": { "type": "string" },
                    "projectId": { "type": "string" },
                    "projectName": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "get_person_context",
            "description": "Read a person's CRM summary, open commitments, and linked capture summaries (strictly excluding private notes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspaceId": { "type": "string" },
                    "personId": { "type": "string" },
                    "personName": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "daily_digest",
            "description": "Read the workspace daily scrub digest: due/overdue commitments, deferrals, recent recaps, pre-call briefs, and hub counts (strictly excluding private notes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspaceId": { "type": "string" }
                }
            }
        }),
    ]
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectBriefToolResponse {
    project: ProjectHubSummary,
    open_commitments: Vec<CommitmentItem>,
    linked_captures: Vec<LinkedCaptureExcerpt>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonContextToolResponse {
    person: PersonHubSummary,
    open_commitments: Vec<CommitmentItem>,
    linked_captures: Vec<LinkedCaptureExcerpt>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DailyDigestToolResponse {
    #[serde(flatten)]
    daily_scrub: DailyScrubSnapshot,
    project_count: usize,
    person_count: usize,
}

fn arg_str<'a>(
    args: &'a serde_json::Map<String, Value>,
    camel: &str,
    snake: &str,
) -> Option<&'a str> {
    args.get(camel)
        .or_else(|| args.get(snake))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn resolve_workspace_id(service: &VhService, explicit: Option<&str>) -> VhResult<String> {
    if let Some(ws) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(ws.to_string());
    }
    if let Some(active) = service.get_active_workspace_id()? {
        return Ok(active);
    }
    service
        .list_workspaces()?
        .into_iter()
        .next()
        .map(|w| w.id)
        .ok_or_else(|| VhError::NotFound("No workspace available".into()))
}

fn tool_success(id: Value, payload: &impl Serialize) -> Value {
    let text = serde_json::to_string_pretty(payload).unwrap_or_else(|_| "{}".into());
    jsonrpc_result(
        id,
        json!({
            "content": [{
                "type": "text",
                "text": text
            }],
            "isError": false
        }),
    )
}

fn tool_error(id: Value, msg: impl Into<String>) -> Value {
    jsonrpc_result(
        id,
        json!({
            "content": [{
                "type": "text",
                "text": msg.into()
            }],
            "isError": true
        }),
    )
}

async fn handle_tools_call(service: &VhService, id: Value, params: Value) -> Value {
    let Some(obj) = params.as_object() else {
        return jsonrpc_error(id, -32602, "Invalid params: expected object");
    };
    let Some(name) = obj.get("name").and_then(Value::as_str) else {
        return jsonrpc_error(id, -32602, "Invalid params: missing tool 'name'");
    };
    let args_val = obj
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(args) = args_val.as_object() else {
        return jsonrpc_error(id, -32602, "Invalid params: 'arguments' must be an object");
    };

    let now = Utc::now();

    match name {
        "list_workspaces" => match service.list_workspaces() {
            Ok(workspaces) => tool_success(id, &workspaces),
            Err(e) => tool_error(id, e.to_string()),
        },
        "list_captures" => {
            let ws_arg = args.get("workspace_id").and_then(Value::as_str);
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let bucket = args
                .get("bucket")
                .and_then(Value::as_str)
                .map(String::from);
            let search_query = args
                .get("search_query")
                .and_then(Value::as_str)
                .map(String::from);
            let sort_rules: Vec<CaptureSortRule> = match args.get("sort_rules") {
                Some(v) if !v.is_null() => match serde_json::from_value(v.clone()) {
                    Ok(rules) => rules,
                    Err(e) => {
                        return jsonrpc_error(id, -32602, format!("Invalid sort_rules: {e}"))
                    }
                },
                _ => Vec::new(),
            };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| (n as usize).max(1))
                .unwrap_or(50);

            let filter = CaptureFilter {
                workspace_id,
                bucket,
                search_query,
                sort_rules,
                ..Default::default()
            };
            match service.list_captures(&filter, now) {
                Ok(mut items) => {
                    items.truncate(limit);
                    tool_success(id, &items)
                }
                Err(e) => tool_error(id, e.to_string()),
            }
        }
        "get_capture_transcript" => {
            let Some(capture_id) = args
                .get("capture_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return jsonrpc_error(id, -32602, "Invalid params: missing 'capture_id'");
            };
            match service.get_capture_detail(capture_id, now) {
                Ok(detail) => tool_success(id, &detail),
                Err(e) => tool_error(id, e.to_string()),
            }
        }
        "search_archive" => {
            let Some(query) = args
                .get("query")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return jsonrpc_error(id, -32602, "Invalid params: missing 'query'");
            };
            let ws_arg = args.get("workspace_id").and_then(Value::as_str);
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| (n as usize).max(1))
                .unwrap_or(24);
            match service.search_workspace(&workspace_id, query, limit) {
                Ok(hits) => tool_success(id, &hits),
                Err(e) => tool_error(id, e.to_string()),
            }
        }
        "generate_summary_and_action_items" => {
            let Some(capture_id) = args
                .get("capture_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
            else {
                return jsonrpc_error(id, -32602, "Invalid params: missing 'capture_id'");
            };

            let profile_id = args
                .get("profile_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("prof-meeting-distill")
                .to_string();

            let provider_override = args
                .get("provider_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let model_override = args
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);

            let direct_summary = args
                .get("summary")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let direct_content_md = args
                .get("content_md")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let direct_tasks_val = args.get("tasks").filter(|v| !v.is_null());

            if direct_summary.is_some()
                || direct_content_md.is_some()
                || direct_tasks_val.is_some()
            {
                let mut tasks: Vec<ExtractedPolishTask> = Vec::new();
                if let Some(t_val) = direct_tasks_val {
                    let Some(arr) = t_val.as_array() else {
                        return jsonrpc_error(id, -32602, "Invalid params: 'tasks' must be an array");
                    };
                    for item in arr {
                        let Some(tobj) = item.as_object() else {
                            return jsonrpc_error(
                                id,
                                -32602,
                                "Invalid params: each task must be an object",
                            );
                        };
                        let text = tobj
                            .get("text")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or("");
                        if text.is_empty() {
                            continue;
                        }
                        let owner = tobj
                            .get("owner")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from);
                        let source_ms = tobj
                            .get("source_ms")
                            .or_else(|| tobj.get("sourceMs"))
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            .max(0);
                        tasks.push(ExtractedPolishTask {
                            text: text.to_string(),
                            owner,
                            source_ms,
                        });
                    }
                }

                let detail = match service.get_capture_detail(&capture_id, now) {
                    Ok(d) => d,
                    Err(e) => return tool_error(id, e.to_string()),
                };
                if let Err(e) = service.ensure_builtin_profiles(now) {
                    return tool_error(id, e.to_string());
                }
                let profiles = match service.list_polish_profiles(Some(&detail.workspace_id)) {
                    Ok(p) => p,
                    Err(e) => return tool_error(id, e.to_string()),
                };
                let Some(profile) = profiles.into_iter().find(|p| p.id == profile_id) else {
                    return tool_error(id, format!("Polish Profile '{profile_id}' not found"));
                };

                let summary = direct_summary.unwrap_or_else(|| {
                    direct_content_md
                        .as_deref()
                        .and_then(|md| md.lines().next())
                        .map(|l| l.trim_start_matches(['-', '*', '#', ' ']).to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Summary synthesized via Claude Desktop MCP".into())
                });
                let content_md = direct_content_md.unwrap_or_else(|| format!("- {summary}"));
                let tokens_used = ((summary.len() + content_md.len()) / 4).max(1) as i64;
                let provider = provider_override.as_deref().unwrap_or("claude_desktop_mcp");
                let model = model_override.as_deref().unwrap_or("claude-desktop");

                let payload = ParsedPolishPayload {
                    summary,
                    content_md,
                    tasks,
                    memory_cards: Vec::new(),
                };
                match service.persist_polish_result(
                    &detail.workspace_id,
                    &detail.id,
                    &detail.title,
                    detail.duration_ms,
                    &profile.id,
                    &profile.name,
                    provider,
                    model,
                    tokens_used,
                    payload,
                    now,
                ) {
                    Ok(res) => tool_success(id, &res),
                    Err(e) => tool_error(id, e.to_string()),
                }
            } else {
                let req = RunPolishRequest {
                    capture_id,
                    profile_id,
                    provider_override,
                    model_override,
                };
                match service.run_polish_profile(req, now).await {
                    Ok(res) => tool_success(id, &res),
                    Err(e) => tool_error(id, e.to_string()),
                }
            }
        }
        "list_upcoming_calendar" => {
            let ws_arg = args.get("workspace_id").and_then(Value::as_str);
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let horizon_days = args
                .get("horizon_days")
                .and_then(Value::as_u64)
                .map(|d| (d as u32).clamp(1, 31))
                .unwrap_or(7);
            match service
                .list_calendar_view(&workspace_id, horizon_days, false, now)
                .await
            {
                Ok(snap) => tool_success(id, &snap),
                Err(e) => tool_error(id, e.to_string()),
            }
        }
        "get_project_tracking" => {
            let capture_id = args
                .get("capture_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let ws_arg = args.get("workspace_id").and_then(Value::as_str);
            let workspace_id = if let Some(ws) = ws_arg.map(str::trim).filter(|s| !s.is_empty()) {
                ws.to_string()
            } else if let Some(ref cid) = capture_id {
                match service.get_capture_detail(cid, now) {
                    Ok(d) => d.workspace_id,
                    Err(e) => return tool_error(id, e.to_string()),
                }
            } else {
                match resolve_workspace_id(service, None) {
                    Ok(w) => w,
                    Err(e) => return tool_error(id, e.to_string()),
                }
            };
            match service.get_tracking_snapshot(&workspace_id, capture_id.as_deref()) {
                Ok(snap) => tool_success(id, &snap),
                Err(e) => tool_error(id, e.to_string()),
            }
        }
        "get_project_brief" => {
            let ws_arg = arg_str(args, "workspaceId", "workspace_id");
            let project_id = arg_str(args, "projectId", "project_id");
            let project_name = arg_str(args, "projectName", "project_name");
            if project_id.is_none() && project_name.is_none() {
                return jsonrpc_error(
                    id,
                    -32602,
                    "Invalid params: provide 'projectId' or 'projectName'",
                );
            }
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let hub = match service.get_workspace_hub(&workspace_id, now) {
                Ok(h) => h,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let matched = if let Some(pid) = project_id {
                hub.projects.into_iter().find(|p| p.id == pid)
            } else {
                let needle = project_name.unwrap_or_default().to_lowercase();
                hub.projects
                    .iter()
                    .find(|p| p.name.to_lowercase() == needle)
                    .or_else(|| {
                        hub.projects
                            .iter()
                            .find(|p| p.name.to_lowercase().contains(&needle))
                    })
                    .cloned()
            };
            let Some(project) = matched else {
                return tool_error(
                    id,
                    format!(
                        "Project not found for selector '{}'",
                        project_id.or(project_name).unwrap_or_default()
                    ),
                );
            };
            let cap_set: HashSet<&str> = project.capture_ids.iter().map(String::as_str).collect();
            let open_commitments: Vec<CommitmentItem> = hub
                .commitments
                .into_iter()
                .filter(|c| {
                    c.status == "open"
                        && (c.project_id.as_deref() == Some(project.id.as_str())
                            || c.capture_id
                                .as_deref()
                                .map(|cid| cap_set.contains(cid))
                                .unwrap_or(false))
                })
                .collect();
            let linked_captures =
                match service.load_linked_capture_excerpts(&project.capture_ids, 20) {
                    Ok(caps) => caps,
                    Err(e) => return tool_error(id, e.to_string()),
                };
            tool_success(
                id,
                &ProjectBriefToolResponse {
                    project,
                    open_commitments,
                    linked_captures,
                },
            )
        }
        "get_person_context" => {
            let ws_arg = arg_str(args, "workspaceId", "workspace_id");
            let person_id = arg_str(args, "personId", "person_id");
            let person_name = arg_str(args, "personName", "person_name");
            if person_id.is_none() && person_name.is_none() {
                return jsonrpc_error(
                    id,
                    -32602,
                    "Invalid params: provide 'personId' or 'personName'",
                );
            }
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let hub = match service.get_workspace_hub(&workspace_id, now) {
                Ok(h) => h,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let matched = if let Some(pid) = person_id {
                hub.persons.into_iter().find(|p| p.id == pid)
            } else {
                let needle = person_name.unwrap_or_default().to_lowercase();
                hub.persons
                    .iter()
                    .find(|p| p.name.to_lowercase() == needle)
                    .or_else(|| {
                        hub.persons
                            .iter()
                            .find(|p| p.name.to_lowercase().contains(&needle))
                    })
                    .cloned()
            };
            let Some(person) = matched else {
                return tool_error(
                    id,
                    format!(
                        "Person not found for selector '{}'",
                        person_id.or(person_name).unwrap_or_default()
                    ),
                );
            };
            let cap_set: HashSet<&str> = person.capture_ids.iter().map(String::as_str).collect();
            let open_commitments: Vec<CommitmentItem> = hub
                .commitments
                .into_iter()
                .filter(|c| {
                    c.status == "open"
                        && (c.person_id.as_deref() == Some(person.id.as_str())
                            || c.capture_id
                                .as_deref()
                                .map(|cid| cap_set.contains(cid))
                                .unwrap_or(false))
                })
                .collect();
            let linked_captures =
                match service.load_linked_capture_excerpts(&person.capture_ids, 20) {
                    Ok(caps) => caps,
                    Err(e) => return tool_error(id, e.to_string()),
                };
            tool_success(
                id,
                &PersonContextToolResponse {
                    person,
                    open_commitments,
                    linked_captures,
                },
            )
        }
        "daily_digest" => {
            let ws_arg = arg_str(args, "workspaceId", "workspace_id");
            let workspace_id = match resolve_workspace_id(service, ws_arg) {
                Ok(w) => w,
                Err(e) => return tool_error(id, e.to_string()),
            };
            let hub = match service.get_workspace_hub(&workspace_id, now) {
                Ok(h) => h,
                Err(e) => return tool_error(id, e.to_string()),
            };
            tool_success(
                id,
                &DailyDigestToolResponse {
                    daily_scrub: hub.daily_scrub,
                    project_count: hub.projects.len(),
                    person_count: hub.persons.len(),
                },
            )
        }
        other => jsonrpc_error(id, -32601, format!("Unknown tool: {other}")),
    }
}

fn handle_resources_list(service: &VhService, id: Value) -> Value {
    let workspaces = match service.list_workspaces() {
        Ok(ws) => ws,
        Err(e) => return jsonrpc_error(id, -32603, e.to_string()),
    };

    let now = Utc::now();
    let mut resources = Vec::new();
    for ws in &workspaces {
        resources.push(json!({
            "uri": format!("voice-harness://workspaces/{}/captures", ws.id),
            "name": format!("{} — Captures", ws.name),
            "description": format!("Capture summaries in workspace {}", ws.name),
            "mimeType": "application/json"
        }));

        if let Ok(captures) = service.list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        ) {
            for cap in captures.into_iter().take(15) {
                resources.push(json!({
                    "uri": format!("voice-harness://captures/{}/transcript", cap.id),
                    "name": format!("{} — Transcript", cap.title),
                    "description": format!("{} ({})", cap.capture_kind.as_str(), cap.area.as_str()),
                    "mimeType": "application/json"
                }));
            }
        }
    }

    jsonrpc_result(id, json!({ "resources": resources }))
}

fn handle_resources_read(service: &VhService, id: Value, params: Value) -> Value {
    let Some(uri) = params.get("uri").and_then(Value::as_str).map(str::trim) else {
        return jsonrpc_error(id, -32602, "Invalid params: missing 'uri'");
    };

    let now = Utc::now();
    if let Some(rest) = uri.strip_prefix("voice-harness://workspaces/") {
        if let Some(ws_id) = rest.strip_suffix("/captures") {
            if !ws_id.is_empty() {
                match service.list_captures(
                    &CaptureFilter {
                        workspace_id: ws_id.to_string(),
                        bucket: Some("All".into()),
                        ..Default::default()
                    },
                    now,
                ) {
                    Ok(captures) => {
                        let text =
                            serde_json::to_string_pretty(&captures).unwrap_or_else(|_| "[]".into());
                        return jsonrpc_result(
                            id,
                            json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": text
                                }]
                            }),
                        );
                    }
                    Err(e) => return jsonrpc_error(id, -32602, e.to_string()),
                }
            }
        }
    }

    if let Some(rest) = uri.strip_prefix("voice-harness://captures/") {
        if let Some(cap_id) = rest.strip_suffix("/transcript") {
            if !cap_id.is_empty() {
                match service.get_capture_detail(cap_id, now) {
                    Ok(detail) => {
                        let text =
                            serde_json::to_string_pretty(&detail).unwrap_or_else(|_| "{}".into());
                        return jsonrpc_result(
                            id,
                            json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": text
                                }]
                            }),
                        );
                    }
                    Err(e) => return jsonrpc_error(id, -32602, e.to_string()),
                }
            }
        }
    }

    jsonrpc_error(id, -32602, format!("Unknown resource URI: {uri}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::UpsertCommitmentInput;
    use crate::models::{
        Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
        NewSpeakerInput,
    };
    use tempfile::TempDir;

    fn call_tool(svc: &VhService, id: i64, name: &str, arguments: Value) -> (Value, String) {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": arguments
            }
        });
        let resp = handle_mcp_json_line(svc, &req.to_string()).expect("expected JSON-RPC response");
        assert_eq!(resp["result"]["isError"], false, "tool {name} errored: {resp}");
        let raw_text = resp["result"]["content"][0]["text"]
            .as_str()
            .expect("expected text content")
            .to_string();
        let parsed: Value = serde_json::from_str(&raw_text).expect("expected valid JSON payload");
        (parsed, raw_text)
    }

    #[test]
    fn recall_tools_return_hub_context_and_strictly_exclude_private_notes() {
        let dir = TempDir::new().unwrap();
        let now = Utc::now();
        let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
        let ws = svc.create_workspace("Advisory", now).unwrap();

        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: "Atlas Pricing Sync".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: Some("Work".into()),
                    folder: Some("Project Atlas".into()),
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Managed,
                    media_path: None,
                    source_label: "PipeWire".into(),
                    asr_model: "parakeet-ultra-Q8_0".into(),
                    duration_ms: 1_200_000,
                    waveform_peaks_20hz: vec![],
                    tags: vec!["pricing".into()],
                    speakers: vec![
                        NewSpeakerInput {
                            slot_id: "spk-you".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-you".into(),
                            talk_ms: Some(600_000),
                        },
                        NewSpeakerInput {
                            slot_id: "spk-1".into(),
                            name: "Clara Novak".into(),
                            is_self: false,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(600_000),
                        },
                    ],
                    blocks: vec![NewBlockInput {
                        start_ms: 0,
                        end_ms: 4000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Agreed on annual tier structure for Q1 rollout.".into(),
                    }],
                    suggested_destination: None,
                    recorded_at: Some(now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
                },
                now,
            )
            .unwrap();

        // Plant private note that MUST NEVER appear in any MCP recall tool output
        svc.upsert_private_note(
            &cap.id,
            "TOP_SECRET_PRIVATE_NOTE_991: floor price is 85 EUR",
            now,
        )
        .unwrap();

        let hub = svc.get_workspace_hub(&ws.id, now).unwrap();
        let proj = hub
            .projects
            .iter()
            .find(|p| p.name == "Project Atlas")
            .unwrap()
            .clone();
        let person = hub
            .persons
            .iter()
            .find(|p| p.name == "Clara Novak")
            .unwrap()
            .clone();

        svc.upsert_commitment(
            UpsertCommitmentInput {
                workspace_id: ws.id.clone(),
                capture_id: Some(cap.id.clone()),
                project_id: Some(proj.id.clone()),
                person_id: Some(person.id.clone()),
                direction: Some("i_owe".into()),
                text: "Send revised annual quote".into(),
                owner_name: Some("You".into()),
                evidence_quote: None,
                source_ms: Some(0),
                deadline_at: Some(
                    (now - chrono::Duration::hours(1))
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                ),
                due_hint: None,
            },
            now,
        )
        .unwrap();
        svc.refresh_project_rolling_brief(&proj.id, now).unwrap();

        // tools/list advertises all 3 new recall tools
        let list_resp =
            handle_mcp_json_line(&svc, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
                .unwrap();
        let tool_names: Vec<&str> = list_resp["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(tool_names.contains(&"get_project_brief"));
        assert!(tool_names.contains(&"get_person_context"));
        assert!(tool_names.contains(&"daily_digest"));
        assert_eq!(mcp_tool_descriptors().len(), tool_names.len());

        // 1. get_project_brief (by case-insensitive projectName substring, default active workspace)
        let (proj_payload, proj_raw) = call_tool(
            &svc,
            2,
            "get_project_brief",
            json!({ "projectName": "atlas" }),
        );
        assert_eq!(proj_payload["project"]["id"], proj.id);
        assert!(proj_payload["project"]["rollingBrief"]
            .as_str()
            .unwrap()
            .contains("Send revised annual quote"));
        assert_eq!(proj_payload["openCommitments"].as_array().unwrap().len(), 1);
        let proj_caps = proj_payload["linkedCaptures"].as_array().unwrap();
        assert_eq!(proj_caps.len(), 1);
        assert_eq!(proj_caps[0]["id"], cap.id);
        assert_eq!(proj_caps[0]["title"], "Atlas Pricing Sync");
        assert!(proj_caps[0]["summaryExcerpt"]
            .as_str()
            .unwrap()
            .contains("annual tier structure"));
        assert!(!proj_raw.contains("TOP_SECRET_PRIVATE_NOTE_991"));
        assert!(!proj_raw.contains("85 EUR"));

        // 2. get_person_context (by case-insensitive personName substring)
        let (person_payload, person_raw) = call_tool(
            &svc,
            3,
            "get_person_context",
            json!({ "personName": "novak" }),
        );
        assert_eq!(person_payload["person"]["id"], person.id);
        assert_eq!(person_payload["person"]["name"], "Clara Novak");
        assert_eq!(
            person_payload["openCommitments"].as_array().unwrap().len(),
            1
        );
        assert_eq!(
            person_payload["linkedCaptures"].as_array().unwrap().len(),
            1
        );
        assert!(!person_raw.contains("TOP_SECRET_PRIVATE_NOTE_991"));
        assert!(!person_raw.contains("85 EUR"));

        // 3. daily_digest (default active workspace)
        let (digest_payload, digest_raw) = call_tool(&svc, 4, "daily_digest", json!({}));
        assert_eq!(digest_payload["workspaceId"], ws.id);
        assert_eq!(digest_payload["projectCount"], 1);
        assert_eq!(digest_payload["personCount"], 1);
        assert_eq!(
            digest_payload["dueTodayOrOverdue"].as_array().unwrap().len(),
            1
        );
        assert_eq!(
            digest_payload["yesterdayRecaps"].as_array().unwrap().len(),
            1
        );
        assert_eq!(digest_payload["totalMeetingMsLast7d"], 1_200_000);
        assert!(!digest_raw.contains("TOP_SECRET_PRIVATE_NOTE_991"));
        assert!(!digest_raw.contains("85 EUR"));
    }
}
