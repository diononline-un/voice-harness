//! Multi-Provider BYOK `LlmProvider` Router (Issue #14).
//!
//! Supports 3 wire protocols and 10 first-class provider presets:
//! - Big 3: `anthropic` (Anthropic Messages API), `openai` (OpenAI Chat Completions),
//!   `gemini` (Google Gemini `generateContent`)
//! - Aggregator: `openrouter` (OpenRouter Chat Completions with `X-Title: Voice Harness`)
//! - Chinese LLM Presets (OpenAI-compatible with `<think>...</think>` tolerance):
//!   `deepseek` (DeepSeek V3 / R1), `qwen` (Alibaba DashScope), `kimi` (Moonshot),
//!   `glm` (Zhipu BigModel v4), `minimax` (MiniMax)
//! - Local OpenAI-Compatible (keyless when unset):
//!   `local_openai` (`Ollama`, `llama-server`, `vLLM`, or arbitrary LAN URL & model)

use async_trait::async_trait;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::error::{VhError, VhResult};
use crate::secrets::{has_dbus_session_bus_guard, llm_provider_secret_key, LibsecretKeyringStore};
use crate::service::VhService;
use crate::traits::{LlmCompletionRequest, LlmCompletionResponse, LlmProvider, SecretStore};

pub const ANTHROPIC_API_VERSION: &str = "2023-06-01";
pub const OPENROUTER_TITLE_HEADER: &str = "Voice Harness";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmWireProtocol {
    AnthropicMessages,
    OpenAiCompatible,
    GoogleGemini,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEndpointQuickPreset {
    pub id: String,
    pub label: String,
    pub base_url: String,
    pub default_model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProviderPreset {
    pub id: String,
    pub label: String,
    pub group: String,
    pub protocol: LlmWireProtocol,
    pub default_base_url: String,
    pub default_model: String,
    pub recommended_models: Vec<String>,
    pub requires_api_key: bool,
    pub local_quick_presets: Vec<LocalEndpointQuickPreset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProviderStatus {
    pub id: String,
    pub label: String,
    pub group: String,
    pub protocol: LlmWireProtocol,
    pub base_url: String,
    pub default_base_url: String,
    pub selected_model: String,
    pub default_model: String,
    pub recommended_models: Vec<String>,
    pub requires_api_key: bool,
    pub has_api_key: bool,
    pub local_quick_presets: Vec<LocalEndpointQuickPreset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureLlmProviderInput {
    pub provider_id: String,
    pub base_url: Option<String>,
    pub selected_model: Option<String>,
    pub set_as_active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmSettingsSnapshot {
    pub providers: Vec<LlmProviderStatus>,
    pub active_provider_id: Option<String>,
    pub active_model: Option<String>,
    pub keyring_backend: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PersistedProviderEndpointConfig {
    pub base_url: Option<String>,
    pub selected_model: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PersistedLlmAppConfig {
    pub providers: HashMap<String, PersistedProviderEndpointConfig>,
    pub active_provider_id: Option<String>,
    pub active_model: Option<String>,
    pub session_polish_tokens_by_workspace: HashMap<String, i64>,
}

pub fn canonical_provider_id(raw: &str) -> String {
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "claude" | "anthropic" => "anthropic".to_string(),
        "openai" => "openai".to_string(),
        "google" | "google_gemini" | "gemini" => "gemini".to_string(),
        "openrouter" => "openrouter".to_string(),
        "deepseek" | "openai_compat" => "deepseek".to_string(),
        "qwen" | "dashscope" => "qwen".to_string(),
        "kimi" | "moonshot" => "kimi".to_string(),
        "glm" | "zhipu" | "bigmodel" => "glm".to_string(),
        "minimax" => "minimax".to_string(),
        "local" | "ollama" | "llama_server" | "llama-server" | "vllm" | "local_openai" => {
            "local_openai".to_string()
        }
        "offline" | "offline_local" => "offline_local".to_string(),
        other => other.to_string(),
    }
}

pub fn builtin_provider_presets() -> Vec<LlmProviderPreset> {
    vec![
        LlmProviderPreset {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            group: "Big 3".into(),
            protocol: LlmWireProtocol::AnthropicMessages,
            default_base_url: "https://api.anthropic.com".into(),
            default_model: "claude-sonnet-4-5".into(),
            recommended_models: vec!["claude-sonnet-4-5".into(), "claude-haiku-4-5".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "openai".into(),
            label: "OpenAI".into(),
            group: "Big 3".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://api.openai.com/v1".into(),
            default_model: "gpt-4.1-mini".into(),
            recommended_models: vec!["gpt-4.1-mini".into(), "gpt-4.1".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "gemini".into(),
            label: "Google Gemini".into(),
            group: "Big 3".into(),
            protocol: LlmWireProtocol::GoogleGemini,
            default_base_url: "https://generativelanguage.googleapis.com".into(),
            default_model: "gemini-2.5-flash".into(),
            recommended_models: vec!["gemini-2.5-flash".into(), "gemini-2.5-pro".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "openrouter".into(),
            label: "OpenRouter".into(),
            group: "Aggregator".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://openrouter.ai/api/v1".into(),
            default_model: "deepseek/deepseek-chat-v3-0324".into(),
            recommended_models: vec![
                "deepseek/deepseek-chat-v3-0324".into(),
                "anthropic/claude-sonnet-4.5".into(),
                "google/gemini-2.5-flash".into(),
            ],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "deepseek".into(),
            label: "DeepSeek".into(),
            group: "Chinese Models".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://api.deepseek.com/v1".into(),
            default_model: "deepseek-chat".into(),
            recommended_models: vec!["deepseek-chat".into(), "deepseek-reasoner".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "qwen".into(),
            label: "Qwen / DashScope".into(),
            group: "Chinese Models".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1".into(),
            default_model: "qwen-plus".into(),
            recommended_models: vec!["qwen-plus".into(), "qwen3-8b".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "kimi".into(),
            label: "Moonshot / Kimi".into(),
            group: "Chinese Models".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://api.moonshot.ai/v1".into(),
            default_model: "kimi-k2".into(),
            recommended_models: vec!["kimi-k2".into(), "moonshot-v1-32k".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "glm".into(),
            label: "Zhipu / GLM".into(),
            group: "Chinese Models".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://open.bigmodel.cn/api/paas/v4".into(),
            default_model: "glm-4.5".into(),
            recommended_models: vec!["glm-4.5".into(), "glm-4-flash".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "minimax".into(),
            label: "MiniMax".into(),
            group: "Chinese Models".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "https://api.minimax.io/v1".into(),
            default_model: "MiniMax-Text-01".into(),
            recommended_models: vec!["MiniMax-Text-01".into()],
            requires_api_key: true,
            local_quick_presets: Vec::new(),
        },
        LlmProviderPreset {
            id: "local_openai".into(),
            label: "Local OpenAI-compatible".into(),
            group: "Local".into(),
            protocol: LlmWireProtocol::OpenAiCompatible,
            default_base_url: "http://127.0.0.1:11434/v1".into(),
            default_model: "qwen3:8b".into(),
            recommended_models: vec![
                "qwen3:8b".into(),
                "llama3.1:8b".into(),
                "local-gguf".into(),
                "Qwen/Qwen3-8B".into(),
            ],
            requires_api_key: false,
            local_quick_presets: vec![
                LocalEndpointQuickPreset {
                    id: "ollama".into(),
                    label: "Ollama".into(),
                    base_url: "http://127.0.0.1:11434/v1".into(),
                    default_model: "qwen3:8b".into(),
                },
                LocalEndpointQuickPreset {
                    id: "llama_server".into(),
                    label: "llama-server".into(),
                    base_url: "http://127.0.0.1:8080/v1".into(),
                    default_model: "local-gguf".into(),
                },
                LocalEndpointQuickPreset {
                    id: "vllm".into(),
                    label: "vLLM".into(),
                    base_url: "http://127.0.0.1:8000/v1".into(),
                    default_model: "Qwen/Qwen3-8B".into(),
                },
            ],
        },
    ]
}

pub fn find_provider_preset(provider_id: &str) -> Option<LlmProviderPreset> {
    let canonical = canonical_provider_id(provider_id);
    builtin_provider_presets()
        .into_iter()
        .find(|p| p.id == canonical)
}

/// Strips `<think>...</think>` reasoning blocks emitted by DeepSeek R1 (`deepseek-reasoner`),
/// Qwen3 thinking models, and local GGUF reasoning models so structured extraction succeeds cleanly.
pub fn strip_reasoning_think_tags(raw: &str) -> String {
    let mut current = raw.to_string();
    loop {
        let lower = current.to_ascii_lowercase();
        let Some(start) = lower.find("<think>") else {
            break;
        };
        if let Some(rel_end) = lower[start + 7..].find("</think>") {
            let end = start + 7 + rel_end + 8;
            current.replace_range(start..end, "");
        } else {
            break;
        }
    }
    current.trim().to_string()
}

fn llm_request_timeout_for_url(url: &str) -> Duration {
    let lower = url.to_ascii_lowercase();
    let is_loopback = lower.contains("://127.0.0.1")
        || lower.contains("://localhost")
        || lower.contains("://[::1]");
    if is_loopback {
        Duration::from_secs(180)
    } else {
        Duration::from_secs(45)
    }
}

fn build_llm_http_client(url: &str) -> VhResult<reqwest::Client> {
    let timeout = llm_request_timeout_for_url(url);
    let is_loopback = timeout == Duration::from_secs(180);

    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .timeout(timeout)
        .user_agent("voice-harness/0.1");

    if is_loopback {
        builder = builder.no_proxy();
    }

    builder
        .build()
        .map_err(|e| VhError::Provider(format!("Failed to initialize LLM HTTP client: {e}")))
}

fn resolve_anthropic_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/v1/messages") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/v1/messages")
    }
}

fn resolve_openai_compat_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/chat/completions")
    }
}

fn resolve_gemini_url(base_url: &str, model: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let clean_model = model.trim().trim_start_matches("models/");
    if trimmed.ends_with(":generateContent") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1beta") {
        format!("{trimmed}/models/{clean_model}:generateContent")
    } else {
        format!("{trimmed}/v1beta/models/{clean_model}:generateContent")
    }
}

fn estimate_tokens(system_prompt: &str, user_prompt: &str, completion: &str) -> i64 {
    let total_chars = system_prompt.len() + user_prompt.len() + completion.len();
    ((total_chars / 4) as i64).max(1)
}

#[derive(Clone)]
pub struct ConfiguredProviderEndpoint {
    pub preset: LlmProviderPreset,
    pub base_url: String,
    pub selected_model: String,
}

/// Concrete multi-provider BYOK HTTP router implementing `LlmProvider` (Spec #8 Seam 2).
pub struct ByokLlmRouter {
    secret_store: Arc<dyn SecretStore>,
    endpoints: HashMap<String, ConfiguredProviderEndpoint>,
}

impl ByokLlmRouter {
    pub fn new(secret_store: Arc<dyn SecretStore>) -> Self {
        let mut endpoints = HashMap::new();
        for preset in builtin_provider_presets() {
            let base_url = preset.default_base_url.clone();
            let selected_model = preset.default_model.clone();
            endpoints.insert(
                preset.id.clone(),
                ConfiguredProviderEndpoint {
                    preset,
                    base_url,
                    selected_model,
                },
            );
        }
        Self {
            secret_store,
            endpoints,
        }
    }

    pub fn with_base_url(mut self, provider_id: &str, base_url: impl Into<String>) -> VhResult<Self> {
        let canonical = canonical_provider_id(provider_id);
        let entry = self.endpoints.get_mut(&canonical).ok_or_else(|| {
            VhError::Validation(format!("Unknown LLM provider '{provider_id}'"))
        })?;
        let trimmed = base_url.into().trim().to_string();
        if trimmed.is_empty() {
            return Err(VhError::Validation("Provider base URL cannot be empty".into()));
        }
        entry.base_url = trimmed;
        Ok(self)
    }

    pub fn with_selected_model(
        mut self,
        provider_id: &str,
        model: impl Into<String>,
    ) -> VhResult<Self> {
        let canonical = canonical_provider_id(provider_id);
        let entry = self.endpoints.get_mut(&canonical).ok_or_else(|| {
            VhError::Validation(format!("Unknown LLM provider '{provider_id}'"))
        })?;
        let trimmed = model.into().trim().to_string();
        if !trimmed.is_empty() {
            entry.selected_model = trimmed;
        }
        Ok(self)
    }

    pub fn endpoint_for(&self, provider_id: &str) -> VhResult<&ConfiguredProviderEndpoint> {
        let canonical = canonical_provider_id(provider_id);
        self.endpoints
            .get(&canonical)
            .ok_or_else(|| VhError::Validation(format!("Unsupported LLM provider '{provider_id}'")))
    }

    async fn complete_anthropic(
        &self,
        ep: &ConfiguredProviderEndpoint,
        api_key: &str,
        req: &LlmCompletionRequest,
        model: &str,
    ) -> VhResult<LlmCompletionResponse> {
        let url = resolve_anthropic_url(&ep.base_url);
        let client = build_llm_http_client(&url)?;

        let mut payload = json!({
            "model": model,
            "max_tokens": req.max_tokens.max(256),
            "temperature": req.temperature,
            "messages": [
                {
                    "role": "user",
                    "content": req.user_prompt
                }
            ]
        });
        if !req.system_prompt.trim().is_empty() {
            payload["system"] = Value::String(req.system_prompt.clone());
        }

        let resp = client
            .post(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", ANTHROPIC_API_VERSION)
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Anthropic request failed: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(VhError::Provider(format!(
                "Anthropic returned HTTP {status}: {}",
                err_body.chars().take(240).collect::<String>()
            )));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Anthropic JSON response: {e}")))?;

        let mut text_parts: Vec<String> = Vec::new();
        if let Some(arr) = body.get("content").and_then(Value::as_array) {
            for block in arr {
                let btype = block.get("type").and_then(Value::as_str).unwrap_or("text");
                if btype == "text" {
                    if let Some(t) = block.get("text").and_then(Value::as_str) {
                        text_parts.push(t.to_string());
                    }
                }
            }
        } else if let Some(s) = body.get("content").and_then(Value::as_str) {
            text_parts.push(s.to_string());
        }

        let raw_content = text_parts.join("\n");
        let content = strip_reasoning_think_tags(&raw_content);

        let input_toks = body
            .pointer("/usage/input_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let output_toks = body
            .pointer("/usage/output_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let tokens_used = if input_toks + output_toks > 0 {
            input_toks + output_toks
        } else {
            estimate_tokens(&req.system_prompt, &req.user_prompt, &content)
        };

        Ok(LlmCompletionResponse {
            provider_id: ep.preset.id.clone(),
            model: body
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or(model)
                .to_string(),
            content,
            tokens_used,
        })
    }

    async fn complete_gemini(
        &self,
        ep: &ConfiguredProviderEndpoint,
        api_key: &str,
        req: &LlmCompletionRequest,
        model: &str,
    ) -> VhResult<LlmCompletionResponse> {
        let url = resolve_gemini_url(&ep.base_url, model);
        let client = build_llm_http_client(&url)?;

        let mut payload = json!({
            "contents": [
                {
                    "role": "user",
                    "parts": [{ "text": req.user_prompt }]
                }
            ],
            "generationConfig": {
                "temperature": req.temperature,
                "maxOutputTokens": req.max_tokens.max(256)
            }
        });
        if !req.system_prompt.trim().is_empty() {
            payload["systemInstruction"] = json!({
                "parts": [{ "text": req.system_prompt }]
            });
        }

        let resp = client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("Google Gemini request failed: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(VhError::Provider(format!(
                "Google Gemini returned HTTP {status}: {}",
                err_body.chars().take(240).collect::<String>()
            )));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid Google Gemini JSON response: {e}")))?;

        let mut text_parts: Vec<String> = Vec::new();
        if let Some(parts) = body
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        {
            for part in parts {
                let is_thought = part.get("thought").and_then(Value::as_bool).unwrap_or(false);
                if !is_thought {
                    if let Some(t) = part.get("text").and_then(Value::as_str) {
                        text_parts.push(t.to_string());
                    }
                }
            }
        }

        let raw_content = text_parts.join("\n");
        let content = strip_reasoning_think_tags(&raw_content);

        let total_toks = body
            .pointer("/usageMetadata/totalTokenCount")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| {
                let p = body
                    .pointer("/usageMetadata/promptTokenCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let c = body
                    .pointer("/usageMetadata/candidatesTokenCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                p + c
            });
        let tokens_used = if total_toks > 0 {
            total_toks
        } else {
            estimate_tokens(&req.system_prompt, &req.user_prompt, &content)
        };

        Ok(LlmCompletionResponse {
            provider_id: ep.preset.id.clone(),
            model: model.to_string(),
            content,
            tokens_used,
        })
    }

    async fn complete_openai_compatible(
        &self,
        ep: &ConfiguredProviderEndpoint,
        api_key: Option<&str>,
        req: &LlmCompletionRequest,
        model: &str,
    ) -> VhResult<LlmCompletionResponse> {
        let url = resolve_openai_compat_url(&ep.base_url);
        let client = build_llm_http_client(&url)?;

        let mut messages = Vec::new();
        if !req.system_prompt.trim().is_empty() {
            messages.push(json!({
                "role": "system",
                "content": req.system_prompt
            }));
        }
        messages.push(json!({
            "role": "user",
            "content": req.user_prompt
        }));

        let payload = json!({
            "model": model,
            "messages": messages,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens.max(256)
        });

        let mut req_builder = client
            .post(&url)
            .header("content-type", "application/json");

        if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
            req_builder = req_builder.header("Authorization", format!("Bearer {key}"));
        }

        if ep.preset.id == "openrouter" {
            req_builder = req_builder.header("X-Title", OPENROUTER_TITLE_HEADER);
        }

        let resp = req_builder
            .json(&payload)
            .send()
            .await
            .map_err(|e| VhError::Provider(format!("{} request failed: {e}", ep.preset.label)))?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(VhError::Provider(format!(
                "{} returned HTTP {status}: {}",
                ep.preset.label,
                err_body.chars().take(240).collect::<String>()
            )));
        }

        let body: Value = resp.json().await.map_err(|e| {
            VhError::Provider(format!("Invalid {} JSON response: {e}", ep.preset.label))
        })?;

        let raw_content = match body.pointer("/choices/0/message/content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(|item| item.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };

        let content = strip_reasoning_think_tags(&raw_content);

        let total_toks = body
            .pointer("/usage/total_tokens")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| {
                let p = body
                    .pointer("/usage/prompt_tokens")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let c = body
                    .pointer("/usage/completion_tokens")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                p + c
            });
        let tokens_used = if total_toks > 0 {
            total_toks
        } else {
            estimate_tokens(&req.system_prompt, &req.user_prompt, &content)
        };

        Ok(LlmCompletionResponse {
            provider_id: ep.preset.id.clone(),
            model: body
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or(model)
                .to_string(),
            content,
            tokens_used,
        })
    }
}

#[async_trait]
impl LlmProvider for ByokLlmRouter {
    fn provider_id(&self) -> &str {
        "byok_router"
    }

    async fn complete(&self, request: LlmCompletionRequest) -> VhResult<LlmCompletionResponse> {
        let ep = self.endpoint_for(&request.provider_id)?;
        let model = if request.model.trim().is_empty() {
            ep.selected_model.as_str()
        } else {
            request.model.trim()
        };

        let secret_name = llm_provider_secret_key(&ep.preset.id);
        let stored_key = self
            .secret_store
            .get_secret(&secret_name)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if ep.preset.requires_api_key && stored_key.is_none() {
            return Err(VhError::Provider(format!(
                "No API key connected for {}. Open Providers & keys to connect your key in the system keyring",
                ep.preset.label
            )));
        }

        match ep.preset.protocol {
            LlmWireProtocol::AnthropicMessages => {
                self.complete_anthropic(ep, stored_key.as_deref().unwrap_or(""), &request, model)
                    .await
            }
            LlmWireProtocol::GoogleGemini => {
                self.complete_gemini(ep, stored_key.as_deref().unwrap_or(""), &request, model)
                    .await
            }
            LlmWireProtocol::OpenAiCompatible => {
                self.complete_openai_compatible(ep, stored_key.as_deref(), &request, model)
                    .await
            }
        }
    }
}

impl VhService {
    pub(crate) fn load_llm_app_config(&self) -> VhResult<PersistedLlmAppConfig> {
        let conn = self.lock_conn()?;
        Self::load_llm_app_config_in_conn(&conn)
    }

    pub(crate) fn load_llm_app_config_in_conn(
        conn: &rusqlite::Connection,
    ) -> VhResult<PersistedLlmAppConfig> {
        let raw_extra: String = conn.query_row(
            "SELECT extra_json FROM app_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let root: Value = serde_json::from_str(&raw_extra).unwrap_or_else(|_| json!({}));
        let llm_val = root.get("llm").cloned().unwrap_or_else(|| json!({}));
        Ok(serde_json::from_value(llm_val).unwrap_or_default())
    }

    pub(crate) fn save_llm_app_config_in_conn(
        conn: &rusqlite::Connection,
        cfg: &PersistedLlmAppConfig,
    ) -> VhResult<()> {
        let raw_extra: String = conn.query_row(
            "SELECT extra_json FROM app_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let mut root: Value = serde_json::from_str(&raw_extra).unwrap_or_else(|_| json!({}));
        if !root.is_object() {
            root = json!({});
        }
        root["llm"] = serde_json::to_value(cfg)?;
        let serialized = serde_json::to_string(&root)?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![serialized],
        )?;
        Ok(())
    }

    pub fn list_llm_providers(&self) -> VhResult<LlmSettingsSnapshot> {
        let cfg = self.load_llm_app_config()?;
        let mut providers = Vec::new();

        for preset in builtin_provider_presets() {
            let override_cfg = cfg.providers.get(&preset.id);
            let base_url = override_cfg
                .and_then(|c| c.base_url.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&preset.default_base_url)
                .to_string();
            let selected_model = override_cfg
                .and_then(|c| c.selected_model.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&preset.default_model)
                .to_string();
            let has_api_key = self.has_llm_provider_api_key(&preset.id)?;

            providers.push(LlmProviderStatus {
                id: preset.id,
                label: preset.label,
                group: preset.group,
                protocol: preset.protocol,
                base_url,
                default_base_url: preset.default_base_url,
                selected_model,
                default_model: preset.default_model,
                recommended_models: preset.recommended_models,
                requires_api_key: preset.requires_api_key,
                has_api_key,
                local_quick_presets: preset.local_quick_presets,
            });
        }

        let keyring_backend = if has_dbus_session_bus_guard()
            && LibsecretKeyringStore::new().is_available()
        {
            "libsecret".to_string()
        } else {
            "session_memory".to_string()
        };

        Ok(LlmSettingsSnapshot {
            providers,
            active_provider_id: cfg.active_provider_id,
            active_model: cfg.active_model,
            keyring_backend,
        })
    }

    pub fn configure_llm_provider(
        &self,
        input: ConfigureLlmProviderInput,
    ) -> VhResult<LlmProviderStatus> {
        let canonical = canonical_provider_id(&input.provider_id);
        let preset = find_provider_preset(&canonical).ok_or_else(|| {
            VhError::Validation(format!("Unsupported LLM provider '{}'", input.provider_id))
        })?;

        {
            let conn = self.lock_conn()?;
            let mut cfg = Self::load_llm_app_config_in_conn(&conn)?;
            let entry = cfg.providers.entry(canonical.clone()).or_default();

            if let Some(raw_url) = input.base_url {
                let trimmed = raw_url.trim();
                if trimmed.is_empty() || trimmed == preset.default_base_url {
                    entry.base_url = None;
                } else {
                    entry.base_url = Some(trimmed.to_string());
                }
            }

            if let Some(raw_model) = input.selected_model {
                let trimmed = raw_model.trim();
                if trimmed.is_empty() {
                    entry.selected_model = None;
                } else {
                    entry.selected_model = Some(trimmed.to_string());
                }
            }

            if let Some(active) = input.set_as_active {
                if active {
                    let chosen_model = entry
                        .selected_model
                        .clone()
                        .unwrap_or_else(|| preset.default_model.clone());
                    cfg.active_provider_id = Some(canonical.clone());
                    cfg.active_model = Some(chosen_model);
                } else if cfg.active_provider_id.as_deref() == Some(canonical.as_str()) {
                    cfg.active_provider_id = None;
                    cfg.active_model = None;
                }
            } else if cfg.active_provider_id.as_deref() == Some(canonical.as_str()) {
                if let Some(ref m) = entry.selected_model {
                    cfg.active_model = Some(m.clone());
                }
            }

            Self::save_llm_app_config_in_conn(&conn, &cfg)?;
        }

        let snap = self.list_llm_providers()?;
        snap.providers
            .into_iter()
            .find(|p| p.id == canonical)
            .ok_or_else(|| VhError::NotFound(format!("Provider '{canonical}' not found")))
    }

    pub fn build_llm_router(&self) -> VhResult<ByokLlmRouter> {
        let cfg = self.load_llm_app_config()?;
        let mut router = ByokLlmRouter::new(self.secret_store().clone());
        for (pid, pcfg) in cfg.providers {
            if let Some(ref url) = pcfg.base_url {
                if !url.trim().is_empty() {
                    router = router.with_base_url(&pid, url.clone())?;
                }
            }
            if let Some(ref model) = pcfg.selected_model {
                if !model.trim().is_empty() {
                    router = router.with_selected_model(&pid, model.clone())?;
                }
            }
        }
        Ok(router)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_llm_urls_get_extended_timeout_and_remote_urls_stay_45s() {
        assert_eq!(
            llm_request_timeout_for_url("http://127.0.0.1:18080/v1/chat/completions"),
            Duration::from_secs(180)
        );
        assert_eq!(
            llm_request_timeout_for_url("http://localhost:11434/v1/chat/completions"),
            Duration::from_secs(180)
        );
        assert_eq!(
            llm_request_timeout_for_url("http://[::1]:8080/v1/chat/completions"),
            Duration::from_secs(180)
        );
        assert_eq!(
            llm_request_timeout_for_url("https://api.openai.com/v1/chat/completions"),
            Duration::from_secs(45)
        );
        assert_eq!(
            llm_request_timeout_for_url("https://api.anthropic.com/v1/messages"),
            Duration::from_secs(45)
        );
    }
}
