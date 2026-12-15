use chrono::{TimeZone, Utc};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vh_core::calendar::MATON_API_KEY_SECRET;
use vh_core::llm::{
    builtin_provider_presets, strip_reasoning_think_tags, ConfigureLlmProviderInput,
    LlmWireProtocol, ANTHROPIC_API_VERSION, OPENROUTER_TITLE_HEADER,
};
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput,
};
use vh_core::polish::{
    normalize_task_dedup_key, CreatePolishProfileInput, RunPolishRequest,
    UpdatePolishProfileInput, BADGE_DEEP_REASONING, BADGE_SMALL_FRIENDLY_DEFAULT,
    BADGE_SMALL_FRIENDLY_JOURNAL, MODEL_FIT_DEEP_REASONING, MODEL_FIT_SMALL_FRIENDLY,
};
use vh_core::secrets::{llm_provider_secret_key, SystemSecretStore};
use vh_core::traits::{LlmCompletionRequest, LlmProvider, SecretStore};
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 30, 0).unwrap()
}

#[derive(Debug, Clone)]
struct CapturedHttpCall {
    request_line: String,
    headers_lower: Vec<(String, String)>,
    body: String,
}

impl CapturedHttpCall {
    fn header(&self, name_lower: &str) -> Option<&str> {
        self.headers_lower
            .iter()
            .find(|(k, _)| k == name_lower)
            .map(|(_, v)| v.as_str())
    }
}

async fn read_full_http_call(sock: &mut tokio::net::TcpStream) -> CapturedHttpCall {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 2048];
    let mut header_end_idx: Option<usize> = None;
    let mut expected_body_len: usize = 0;

    loop {
        match sock.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end_idx.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let end = pos + 4;
                        header_end_idx = Some(end);
                        let hdr_text = String::from_utf8_lossy(&buf[..pos]);
                        for line in hdr_text.lines().skip(1) {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    expected_body_len = v.trim().parse::<usize>().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(end) = header_end_idx {
                    if buf.len() >= end + expected_body_len {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    let split_at = header_end_idx.unwrap_or(buf.len());
    let hdr_str = String::from_utf8_lossy(&buf[..split_at.saturating_sub(4)]);
    let mut lines = hdr_str.lines();
    let request_line = lines.next().unwrap_or("").to_string();
    let mut headers_lower = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers_lower.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let body_slice = if split_at <= buf.len() {
        &buf[split_at..buf.len().min(split_at + expected_body_len)]
    } else {
        &[]
    };
    let body = String::from_utf8_lossy(body_slice).into_owned();

    CapturedHttpCall {
        request_line,
        headers_lower,
        body,
    }
}

fn assert_no_secret_in_dir_tree(root: &Path, secrets: &[&str]) {
    if !root.exists() {
        return;
    }
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_no_secret_in_dir_tree(&path, secrets);
        } else if path.is_file() {
            let bytes = fs::read(&path).unwrap();
            for secret in secrets {
                let needle = secret.as_bytes();
                assert!(
                    !bytes.windows(needle.len()).any(|w| w == needle),
                    "Plaintext secret '{}' leaked into disk file {:?}",
                    secret,
                    path
                );
            }
        }
    }
}

#[test]
fn secret_store_persists_provider_and_maton_keys_headlessly_with_zero_disk_leakage() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");
    let now = fixed_now();

    let store = Arc::new(SystemSecretStore::headless_isolated());
    let svc = VhService::open(&db_path, &config_dir)
        .unwrap()
        .with_secret_store(store.clone());

    let _ws = svc.create_workspace("Security Audit", now).unwrap();

    let secret_values = [
        ("anthropic", "sk-ant-super-secret-alpha-9911"),
        ("openai", "sk-proj-super-secret-beta-8822"),
        ("gemini", "AIzaSySuperSecretGamma7733"),
        ("openrouter", "sk-or-v1-super-secret-delta-6644"),
        ("deepseek", "sk-ds-super-secret-epsilon-5555"),
        ("qwen", "sk-qwen-super-secret-zeta-4466"),
        ("kimi", "sk-kimi-super-secret-eta-3377"),
        ("glm", "glm-super-secret-theta-2288"),
        ("minimax", "eyJSuperSecretMiniMax1199"),
    ];

    for (provider_id, api_key) in secret_values {
        assert!(!svc.has_llm_provider_api_key(provider_id).unwrap());
        assert!(svc.set_llm_provider_api_key(provider_id, api_key).unwrap());
        assert!(svc.has_llm_provider_api_key(provider_id).unwrap());
        assert_eq!(
            store
                .get_secret(&llm_provider_secret_key(provider_id))
                .unwrap()
                .as_deref(),
            Some(api_key)
        );

        // Configure custom endpoints/models to force writes into app_settings.extra_json
        svc.configure_llm_provider(ConfigureLlmProviderInput {
            provider_id: provider_id.into(),
            base_url: Some("http://127.0.0.1:19999/v1".into()),
            selected_model: Some("custom-audit-model".into()),
            set_as_active: Some(true),
        })
        .unwrap();
    }

    // Verify MATON_API_KEY compatibility with calendar.rs
    let maton_secret = "maton_live_secret_token_xyz_98765";
    svc.set_maton_api_key(maton_secret).unwrap();
    assert!(svc.has_maton_api_key().unwrap());
    assert_eq!(
        store.get_secret(MATON_API_KEY_SECRET).unwrap().as_deref(),
        Some(maton_secret)
    );

    // Ensure list_llm_providers never exposes raw secrets in serialized JSON
    let snapshot_json = serde_json::to_string(&svc.list_llm_providers().unwrap()).unwrap();
    for (_, secret) in secret_values {
        assert!(!snapshot_json.contains(secret));
    }

    // Byte-scan SQLite DB, WAL, SHM, and config_dir confirming ZERO plaintext secret leakage
    let mut all_secrets: Vec<&str> = secret_values.iter().map(|(_, s)| *s).collect();
    all_secrets.push(maton_secret);
    assert_no_secret_in_dir_tree(dir.path(), &all_secrets);

    // Clear keys and verify removal
    assert!(!svc.clear_llm_provider_api_key("anthropic").unwrap());
    assert!(!svc.has_llm_provider_api_key("anthropic").unwrap());
    svc.clear_maton_api_key().unwrap();
    assert!(!svc.has_maton_api_key().unwrap());
}

#[tokio::test]
async fn byok_llm_router_supports_all_3_wire_protocols_chinese_r1_think_tags_and_keyless_local() {
    let presets = builtin_provider_presets();
    assert_eq!(presets.len(), 10);

    let dir = TempDir::new().unwrap();
    let store = Arc::new(SystemSecretStore::headless_isolated());
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_secret_store(store.clone());

    // 1. Anthropic Messages API (/v1/messages, x-api-key, anthropic-version: 2023-06-01)
    {
        svc.set_llm_provider_api_key("anthropic", "ant-test-key-123")
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(None));
        let cap_clone = captured.clone();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let call = read_full_http_call(&mut sock).await;
            *cap_clone.lock().unwrap() = Some(call);

            let resp_body = json!({
                "id": "msg_01",
                "type": "message",
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "text", "text": "{\"summary\":\"Anthropic ADR distilled\",\"content_md\":\"- Decision locked\",\"tasks\":[]}" }
                ],
                "usage": { "input_tokens": 310, "output_tokens": 140 }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        svc.configure_llm_provider(ConfigureLlmProviderInput {
            provider_id: "anthropic".into(),
            base_url: Some(format!("http://{addr}")),
            selected_model: Some("claude-sonnet-4-5".into()),
            set_as_active: None,
        })
        .unwrap();

        let router = svc.build_llm_router().unwrap();
        let out = router
            .complete(LlmCompletionRequest {
                provider_id: "anthropic".into(),
                model: "claude-sonnet-4-5".into(),
                system_prompt: "System contract".into(),
                user_prompt: "Transcript payload".into(),
                max_tokens: 1024,
                temperature: 0.2,
            })
            .await
            .unwrap();
        server.await.unwrap();

        let call = captured.lock().unwrap().clone().unwrap();
        assert!(call.request_line.starts_with("POST /v1/messages "));
        assert_eq!(call.header("x-api-key"), Some("ant-test-key-123"));
        assert_eq!(
            call.header("anthropic-version"),
            Some(ANTHROPIC_API_VERSION)
        );
        let req_json: Value = serde_json::from_str(&call.body).unwrap();
        assert_eq!(req_json["system"], "System contract");
        assert_eq!(req_json["messages"][0]["role"], "user");
        assert_eq!(req_json["messages"][0]["content"], "Transcript payload");
        assert_eq!(out.tokens_used, 450);
        assert!(out.content.contains("Anthropic ADR distilled"));
    }

    // 2. Google Gemini GenerateContent API (/v1beta/models/{model}:generateContent, x-goog-api-key)
    {
        svc.set_llm_provider_api_key("gemini", "gemini-test-key-456")
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(None));
        let cap_clone = captured.clone();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let call = read_full_http_call(&mut sock).await;
            *cap_clone.lock().unwrap() = Some(call);

            let resp_body = json!({
                "candidates": [
                    {
                        "content": {
                            "parts": [
                                { "thought": true, "text": "Internal Gemini 2.5 thinking trace" },
                                { "text": "{\"summary\":\"Gemini Flash reflection\",\"content_md\":\"- Calm journal theme\",\"tasks\":[]}" }
                            ]
                        }
                    }
                ],
                "usageMetadata": {
                    "promptTokenCount": 200,
                    "candidatesTokenCount": 95,
                    "totalTokenCount": 295
                }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        svc.configure_llm_provider(ConfigureLlmProviderInput {
            provider_id: "gemini".into(),
            base_url: Some(format!("http://{addr}")),
            selected_model: Some("gemini-2.5-flash".into()),
            set_as_active: None,
        })
        .unwrap();

        let router = svc.build_llm_router().unwrap();
        let out = router
            .complete(LlmCompletionRequest {
                provider_id: "gemini".into(),
                model: "gemini-2.5-flash".into(),
                system_prompt: "Gemini system instruction".into(),
                user_prompt: "Journal entry blocks".into(),
                max_tokens: 1024,
                temperature: 0.2,
            })
            .await
            .unwrap();
        server.await.unwrap();

        let call = captured.lock().unwrap().clone().unwrap();
        assert!(
            call.request_line
                .starts_with("POST /v1beta/models/gemini-2.5-flash:generateContent "),
            "Unexpected Gemini path: {}",
            call.request_line
        );
        assert_eq!(call.header("x-goog-api-key"), Some("gemini-test-key-456"));
        let req_json: Value = serde_json::from_str(&call.body).unwrap();
        assert_eq!(
            req_json["systemInstruction"]["parts"][0]["text"],
            "Gemini system instruction"
        );
        assert_eq!(
            req_json["contents"][0]["parts"][0]["text"],
            "Journal entry blocks"
        );
        assert_eq!(req_json["generationConfig"]["maxOutputTokens"], 1024);
        assert_eq!(out.tokens_used, 295);
        assert!(!out.content.contains("Internal Gemini 2.5 thinking trace"));
        assert!(out.content.contains("Gemini Flash reflection"));
    }

    // 3. OpenAI-compatible presets: OpenAI, OpenRouter, DeepSeek (R1 <think> stripping),
    //    Qwen, Kimi, GLM, MiniMax, and keyless Local (Ollama / llama-server)
    let openai_compat_cases = [
        ("openai", "/v1", "gpt-4.1-mini", Some("sk-openai-111"), false),
        (
            "openrouter",
            "/api/v1",
            "deepseek/deepseek-chat-v3-0324",
            Some("sk-or-222"),
            false,
        ),
        (
            "deepseek",
            "/v1",
            "deepseek-reasoner",
            Some("sk-ds-333"),
            true,
        ),
        (
            "qwen",
            "/compatible-mode/v1",
            "qwen3-8b",
            Some("sk-qwen-444"),
            true,
        ),
        ("kimi", "/v1", "kimi-k2", Some("sk-kimi-555"), false),
        ("glm", "/api/paas/v4", "glm-4.5", Some("sk-glm-666"), false),
        (
            "minimax",
            "/v1",
            "MiniMax-Text-01",
            Some("sk-mm-777"),
            false,
        ),
        ("local_openai", "/v1", "qwen3:8b", None, true),
    ];

    for (provider_id, path_prefix, model_id, maybe_key, emit_think_tags) in openai_compat_cases {
        let preset = builtin_provider_presets()
            .into_iter()
            .find(|p| p.id == provider_id)
            .unwrap();
        assert_eq!(preset.protocol, LlmWireProtocol::OpenAiCompatible);

        if let Some(key) = maybe_key {
            svc.set_llm_provider_api_key(provider_id, key).unwrap();
        } else {
            svc.clear_llm_provider_api_key(provider_id).unwrap();
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(None));
        let cap_clone = captured.clone();
        let model_owned = model_id.to_string();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let call = read_full_http_call(&mut sock).await;
            *cap_clone.lock().unwrap() = Some(call);

            let content_text = if emit_think_tags {
                "<think>\nStep 1: inspect Editor Notes.\nStep 2: anchor task source_ms.\n</think>\n```json\n{\"summary\":\"Clean R1 output\",\"content_md\":\"- Stripped reasoning tags\",\"tasks\":[]}\n```"
            } else {
                "{\"summary\":\"Clean compat output\",\"content_md\":\"- Bullet point\",\"tasks\":[]}"
            };

            let resp_body = json!({
                "id": "chatcmpl-test",
                "model": model_owned,
                "choices": [
                    {
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": content_text
                        }
                    }
                ],
                "usage": { "prompt_tokens": 150, "completion_tokens": 60, "total_tokens": 210 }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        svc.configure_llm_provider(ConfigureLlmProviderInput {
            provider_id: provider_id.into(),
            base_url: Some(format!("http://{addr}{path_prefix}")),
            selected_model: Some(model_id.into()),
            set_as_active: None,
        })
        .unwrap();

        let router = svc.build_llm_router().unwrap();
        let out = router
            .complete(LlmCompletionRequest {
                provider_id: provider_id.into(),
                model: model_id.into(),
                system_prompt: "System rules".into(),
                user_prompt: "User transcript".into(),
                max_tokens: 1024,
                temperature: 0.2,
            })
            .await
            .unwrap();
        server.await.unwrap();

        let call = captured.lock().unwrap().clone().unwrap();
        let expected_start = format!("POST {path_prefix}/chat/completions ");
        assert!(
            call.request_line.starts_with(&expected_start),
            "Provider {provider_id} expected '{expected_start}', got '{}'",
            call.request_line
        );

        match maybe_key {
            Some(expected_key) => {
                assert_eq!(
                    call.header("authorization"),
                    Some(format!("Bearer {expected_key}").as_str()),
                    "Provider {provider_id} missing Bearer header"
                );
            }
            None => {
                assert!(
                    call.header("authorization").is_none(),
                    "Keyless local_openai should omit Authorization header when unset"
                );
            }
        }

        if provider_id == "openrouter" {
            assert_eq!(call.header("x-title"), Some(OPENROUTER_TITLE_HEADER));
        }

        assert_eq!(out.tokens_used, 210);
        assert!(
            !out.content.contains("<think>"),
            "Provider {provider_id} failed to strip <think> reasoning block: {}",
            out.content
        );
    }

    // Direct unit check on multi-block <think> stripping
    assert_eq!(
        strip_reasoning_think_tags("<THINK>hidden 1</THINK>Visible<think>hidden 2</think> text"),
        "Visible text"
    );
}

#[test]
fn four_builtin_polish_profiles_carry_model_fit_badges_and_support_custom_profile_crud() {
    let dir = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let ws = svc.create_workspace("Engineering", now).unwrap();

    let profiles = svc.list_polish_profiles(Some(&ws.id)).unwrap();
    assert_eq!(profiles.len(), 4);

    assert_eq!(profiles[0].name, "Meeting Distill & Tasks");
    assert_eq!(profiles[0].model_fit_tier, MODEL_FIT_SMALL_FRIENDLY);
    assert_eq!(profiles[0].model_fit_badge, BADGE_SMALL_FRIENDLY_DEFAULT);
    assert!(profiles[0].is_builtin);
    assert!(!profiles[0].system_prompt.is_empty());

    assert_eq!(profiles[1].name, "Clean Monologue");
    assert_eq!(profiles[1].model_fit_tier, MODEL_FIT_SMALL_FRIENDLY);
    assert_eq!(profiles[1].model_fit_badge, BADGE_SMALL_FRIENDLY_DEFAULT);

    assert_eq!(profiles[2].name, "Technical ADR / Spec Draft");
    assert_eq!(profiles[2].model_fit_tier, MODEL_FIT_DEEP_REASONING);
    assert_eq!(profiles[2].model_fit_badge, BADGE_DEEP_REASONING);

    assert_eq!(profiles[3].name, "Journal Reflection");
    assert_eq!(profiles[3].model_fit_tier, MODEL_FIT_SMALL_FRIENDLY);
    assert_eq!(profiles[3].model_fit_badge, BADGE_SMALL_FRIENDLY_JOURNAL);

    // Built-in profiles cannot be deleted
    let del_builtin_err = svc.delete_polish_profile(&profiles[0].id).unwrap_err();
    assert!(del_builtin_err
        .to_string()
        .contains("Built-in Polish Profiles cannot be deleted"));

    // Custom Polish Profile CRUD: Create -> List -> Update -> Delete
    let created = svc
        .create_polish_profile(
            CreatePolishProfileInput {
                workspace_id: Some(ws.id.clone()),
                name: "Incident Postmortem".into(),
                description: "Root cause timeline, blast radius, and follow-up tasks".into(),
                system_prompt: "Draft a blameless Linux systems postmortem.".into(),
                model_fit_tier: MODEL_FIT_DEEP_REASONING.into(),
                default_provider: "deepseek".into(),
                default_model: "deepseek-reasoner".into(),
            },
            now,
        )
        .unwrap();
    assert!(!created.is_builtin);
    assert_eq!(created.model_fit_badge, BADGE_DEEP_REASONING);
    assert_eq!(
        svc.list_polish_profiles(Some(&ws.id)).unwrap().len(),
        5
    );

    let updated = svc
        .update_polish_profile(UpdatePolishProfileInput {
            id: created.id.clone(),
            name: Some("Kernel Incident Postmortem".into()),
            description: None,
            system_prompt: Some("Draft a concise kernel audio postmortem.".into()),
            model_fit_tier: Some(MODEL_FIT_SMALL_FRIENDLY.into()),
            default_provider: Some("local_openai".into()),
            default_model: Some("qwen3:8b".into()),
        })
        .unwrap();
    assert_eq!(updated.name, "Kernel Incident Postmortem");
    assert_eq!(updated.model_fit_badge, BADGE_SMALL_FRIENDLY_DEFAULT);
    assert_eq!(updated.default_provider, "local_openai");
    assert_eq!(updated.default_model, "qwen3:8b");

    svc.delete_polish_profile(&created.id).unwrap();
    assert_eq!(
        svc.list_polish_profiles(Some(&ws.id)).unwrap().len(),
        4
    );
}

#[tokio::test]
async fn polish_v1_and_v2_include_editor_notes_keep_transcript_untouched_increment_tokens_and_deduplicate_workspace_tasks() {
    let dir = TempDir::new().unwrap();
    let now = fixed_now();
    let store = Arc::new(SystemSecretStore::headless_isolated());
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_secret_store(store);

    let ws = svc.create_workspace("Engineering", now).unwrap();

    // Capture A: Meeting session
    let cap_a = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "PipeWire Passive Link-Factory Review".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("Audio Core".into()),
                pinned: true,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Discord + Shure MV7".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 300_000,
                waveform_peaks_20hz: vec![20, 55, 80, 60],
                tags: vec!["pipewire".into()],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "spk-you".into(),
                        name: "You (Mic)".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(150_000),
                    },
                    NewSpeakerInput {
                        slot_id: "spk-lea".into(),
                        name: "Lea Weber".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: Some(150_000),
                    },
                ],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 15_000,
                        end_ms: 110_000,
                        speaker_slot_id: Some("spk-you".into()),
                        text: "We should isolate the PipeWire passive link-factory logic behind AudioCaptureSource.".into(),
                    },
                    NewBlockInput {
                        start_ms: 110_000,
                        end_ms: 240_000,
                        speaker_slot_id: Some("spk-lea".into()),
                        text: "Agreed, and let us benchmark 20 Hz peak extraction on a two-hour Opus capture.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Capture B: Second Capture in the same Workspace to verify cross-workspace task aggregation
    let cap_b = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Wayland HTTP 206 Scrubbing Check".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 120_000,
                waveform_peaks_20hz: vec![32, 48, 64],
                tags: vec!["wayland".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 42_000,
                    end_ms: 98_000,
                    speaker_slot_id: None,
                    text: "Verify random session token 403 rejection on the loopback range server.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let original_blocks = cap_a.blocks.clone();

    // Explicit cloud provider WITHOUT API key must return a calm English guidance error
    let missing_key_err = svc
        .run_polish_profile(
            RunPolishRequest {
                capture_id: cap_a.id.clone(),
                profile_id: "prof-meeting-distill".into(),
                provider_override: Some("anthropic".into()),
                model_override: None,
            },
            now,
        )
        .await
        .unwrap_err();
    assert!(
        missing_key_err
            .to_string()
            .contains("No API key connected for Anthropic"),
        "Unexpected missing key error: {missing_key_err}"
    );

    // Connect DeepSeek API key and spin up a 3-request loopback mock server (v1 on cap_a, v2 on cap_a, v1 on cap_b)
    svc.set_llm_provider_api_key("deepseek", "sk-ds-polish-pipeline")
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let outbound_calls: Arc<Mutex<Vec<CapturedHttpCall>>> = Arc::new(Mutex::new(Vec::new()));
    let calls_clone = outbound_calls.clone();

    let server = tokio::spawn(async move {
        let responses = [
            // Run 1 (v1 on Capture A): returns 2 tasks (plus an intra-batch duplicate!)
            (
                640,
                json!({
                    "summary": "v1 synthesis: isolate PipeWire link-factory and benchmark 20 Hz peaks.",
                    "content_md": "- Isolate `AudioCaptureSource` passive tees.\n- Benchmark 2-hour Opus peaks.",
                    "tasks": [
                        {
                            "text": "Isolate PipeWire passive link-factory behind AudioCaptureSource",
                            "owner": "Dion",
                            "source_ms": 15_000
                        },
                        {
                            "text": "isolate pipewire passive link factory behind audiocapturesource!",
                            "owner": "Dion",
                            "source_ms": 15_000
                        },
                        {
                            "text": "Benchmark 20 Hz peak extraction on two-hour Opus capture",
                            "owner": "Lea",
                            "source_ms": 110_000
                        }
                    ]
                })
                .to_string(),
            ),
            // Run 2 (v2 on Capture A after Editor Note added): repeats Task 1 with different punctuation/case + adds 1 new task from Editor Note
            (
                780,
                format!(
                    "<think>Incorporating high-priority Editor Note at 01:50 (110000ms).</think>\n```json\n{}\n```",
                    json!({
                        "summary": "v2 synthesis: added CachyOS PipeWire 1.2 validation per Editor Note.",
                        "content_md": "- Isolate `AudioCaptureSource` passive tees.\n- Validate against PipeWire 1.2 on CachyOS.",
                        "tasks": [
                            {
                                "text": "  ISOLATE PipeWire passive link-factory behind AudioCaptureSource. ",
                                "owner": "Dion",
                                "source_ms": 15_000
                            },
                            {
                                "text": "Validate passive tees on CachyOS PipeWire 1.2",
                                "owner": "Lea",
                                "source_ms": 110_000
                            }
                        ]
                    })
                ),
            ),
            // Run 3 (v1 on Capture B): adds a task on Capture B for cross-workspace open tasks verification
            (
                390,
                json!({
                    "summary": "Loopback range security check.",
                    "content_md": "- Confirm 403 Forbidden on invalid token.",
                    "tasks": [
                        {
                            "text": "Assert 403 Forbidden on invalid media stream token",
                            "owner": "Marc",
                            "source_ms": 42_000
                        }
                    ]
                })
                .to_string(),
            ),
        ];

        for (toks, content_str) in responses {
            let (mut sock, _) = listener.accept().await.unwrap();
            let call = read_full_http_call(&mut sock).await;
            calls_clone.lock().unwrap().push(call);

            let body = json!({
                "id": "chatcmpl-polish",
                "model": "deepseek-chat",
                "choices": [
                    { "index": 0, "message": { "role": "assistant", "content": content_str } }
                ],
                "usage": { "total_tokens": toks }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    svc.configure_llm_provider(ConfigureLlmProviderInput {
        provider_id: "deepseek".into(),
        base_url: Some(format!("http://{addr}/v1")),
        selected_model: Some("deepseek-chat".into()),
        set_as_active: Some(true),
    })
    .unwrap();

    // --- Run v1 on Capture A ---
    let res_v1 = svc
        .run_polish_profile(
            RunPolishRequest {
                capture_id: cap_a.id.clone(),
                profile_id: "prof-meeting-distill".into(),
                provider_override: None,
                model_override: None,
            },
            now,
        )
        .await
        .unwrap();

    assert_eq!(res_v1.output.version_num, 1);
    assert_eq!(res_v1.output.tokens_used, 640);
    assert_eq!(res_v1.added_tasks.len(), 2);
    assert_eq!(res_v1.deduplicated_task_count, 1);
    assert_eq!(res_v1.session_polish_tokens, 640);
    assert_eq!(
        svc.get_telemetry(&ws.id, None)
            .unwrap()
            .session_polish_tokens,
        640
    );

    // Attach a high-priority Editor Note to Block 2 (start_ms = 110_000) before running v2
    let second_block_id = cap_a.blocks[1].id.clone();
    svc.upsert_editor_note(
        &second_block_id,
        "Emphasize validating passive tees specifically on CachyOS PipeWire 1.2",
    )
    .unwrap();

    // --- Run v2 on Capture A ---
    let res_v2 = svc
        .run_polish_profile(
            RunPolishRequest {
                capture_id: cap_a.id.clone(),
                profile_id: "prof-meeting-distill".into(),
                provider_override: None,
                model_override: None,
            },
            now,
        )
        .await
        .unwrap();

    assert_eq!(res_v2.output.version_num, 2);
    assert_eq!(res_v2.output.tokens_used, 780);
    // Task 1 was deduplicated against existing open task on Capture A; only the new CachyOS task was added!
    assert_eq!(res_v2.deduplicated_task_count, 1);
    assert_eq!(res_v2.added_tasks.len(), 1);
    assert_eq!(
        res_v2.added_tasks[0].text,
        "Validate passive tees on CachyOS PipeWire 1.2"
    );
    assert_eq!(res_v2.added_tasks[0].source_ms, 110_000);
    assert_eq!(res_v2.session_polish_tokens, 640 + 780);

    // --- Run v1 on Capture B ---
    let res_cap_b = svc
        .run_polish_profile(
            RunPolishRequest {
                capture_id: cap_b.id.clone(),
                profile_id: "prof-meeting-distill".into(),
                provider_override: None,
                model_override: None,
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(res_cap_b.output.version_num, 1);
    assert_eq!(res_cap_b.session_polish_tokens, 640 + 780 + 390);

    server.await.unwrap();

    // 1. Inspect outbound LLM payload for v2: must include spoken Transcript AND high-priority Editor Note!
    let calls = outbound_calls.lock().unwrap();
    assert_eq!(calls.len(), 3);
    let v2_json: Value = serde_json::from_str(&calls[1].body).unwrap();
    let v2_user_prompt = v2_json["messages"][1]["content"].as_str().unwrap();
    assert!(
        v2_user_prompt.contains("SPOKEN TRANSCRIPT (HISTORICAL SOURCE OF TRUTH):"),
        "Missing Transcript section in user prompt:\n{v2_user_prompt}"
    );
    assert!(
        v2_user_prompt.contains(
            "We should isolate the PipeWire passive link-factory logic behind AudioCaptureSource."
        ),
        "Missing Block 1 text in user prompt"
    );
    assert!(
        v2_user_prompt.contains("AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT):"),
        "Missing Editor Notes header in user prompt"
    );
    assert!(
        v2_user_prompt
            .contains("Emphasize validating passive tees specifically on CachyOS PipeWire 1.2"),
        "Missing block Editor Note in outbound LLM payload:\n{v2_user_prompt}"
    );
    assert!(
        v2_user_prompt.contains("start_ms=110000"),
        "Editor Note was not anchored to block timestamp 110000"
    );

    // 2. Assert v1 and v2 are both persisted while Transcript spoken text & timestamps remain 100% untouched!
    let reloaded_a = svc.get_capture_detail(&cap_a.id, now).unwrap();
    assert_eq!(reloaded_a.polish_outputs.len(), 2);
    assert_eq!(reloaded_a.polish_outputs[0].version_num, 2);
    assert_eq!(reloaded_a.polish_outputs[1].version_num, 1);

    assert_eq!(reloaded_a.blocks.len(), original_blocks.len());
    for (after, before) in reloaded_a.blocks.iter().zip(original_blocks.iter()) {
        assert_eq!(after.id, before.id);
        assert_eq!(after.text, before.text);
        assert_eq!(after.start_ms, before.start_ms);
        assert_eq!(after.end_ms, before.end_ms);
        assert_eq!(after.speaker_id, before.speaker_id);
        assert_eq!(after.words, before.words);
    }

    // 3. Assert FTS5 indexes the newly generated Polish Outputs
    let fts_hits = svc.search_workspace(&ws.id, "CachyOS", 10).unwrap();
    assert!(!fts_hits.is_empty());

    // 4. Assert TelemetrySnapshot reflects total accumulated session_polish_tokens
    let telemetry = svc.get_telemetry(&ws.id, None).unwrap();
    assert_eq!(telemetry.session_polish_tokens, 640 + 780 + 390);

    // 5. Assert Capture A has exactly 3 deduplicated tasks and Workspace open tasks spans Capture A & Capture B
    assert_eq!(reloaded_a.tasks.len(), 3);
    let ws_open_tasks = svc.list_workspace_open_tasks(&ws.id).unwrap();
    assert_eq!(ws_open_tasks.len(), 4);
    assert!(ws_open_tasks.iter().any(|t| {
        t.capture_id == cap_a.id
            && t.capture_title == "PipeWire Passive Link-Factory Review"
            && t.source_ms == 110_000
            && t.text == "Validate passive tees on CachyOS PipeWire 1.2"
    }));
    assert!(ws_open_tasks.iter().any(|t| {
        t.capture_id == cap_b.id
            && t.capture_title == "Wayland HTTP 206 Scrubbing Check"
            && t.source_ms == 42_000
            && t.text == "Assert 403 Forbidden on invalid media stream token"
    }));

    // Normalization sanity check
    assert_eq!(
        normalize_task_dedup_key("  Isolate: PipeWire-passive link_factory! "),
        normalize_task_dedup_key("isolate pipewire passive link factory")
    );
}
