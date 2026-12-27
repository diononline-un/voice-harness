use chrono::{Duration, TimeZone, Utc};
use std::fs;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vh_core::calendar::{
    parse_ics_events_in_window, CalendarProviderKind, EnvOrMemorySecretStore,
    UpsertCalendarSourceInput,
};
use vh_core::capture::{
    CaptureWorkbenchPrefs, FixtureAudioCaptureSource, RecordingLifecycleState,
    StartRecordingRequest,
};
use vh_core::llm::ConfigureLlmProviderInput;
use vh_core::mcp::{
    get_mcp_connector_status_at, handle_mcp_json_line, install_claude_desktop_mcp_at,
};
use vh_core::models::{
    Area, CaptureFilter, CaptureKind, CaptureSortField, CaptureSortRule, MediaStorageKind,
    MediaType, NewBlockInput, NewCaptureInput, NewSpeakerInput, SortDirection,
};
use vh_core::secrets::llm_provider_secret_key;
use vh_core::tracking::UpdateTrackingSettingsInput;
use vh_core::traits::{DetectedAudioStream, SecretStore};
use vh_core::transcription::JobProcessOutcome;
use vh_core::{VhError, VhService};

fn fixed_now() -> chrono::DateTime<Utc> {
    // Tuesday 2026-12-15 16:00:00 UTC
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

async fn read_http_request_with_body(sock: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 2048];
    loop {
        match sock.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let hdr_str = String::from_utf8_lossy(&buf[..hdr_end]);
                    let content_len = hdr_str
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    if buf.len() >= hdr_end + 4 + content_len {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn seed_sample_captures_for_sort(
    svc: &VhService,
    ws_id: &str,
    now: chrono::DateTime<Utc>,
) -> Vec<String> {
    let specs = [
        (
            "beta standup",
            CaptureKind::CaptureMeeting,
            Area::Meetings,
            Some("Work".to_string()),
            Some("Sprint".to_string()),
            false,
            120_000,
            now - Duration::hours(2),
        ),
        (
            "Alpha Memo",
            CaptureKind::CaptureSingle,
            Area::Journal,
            None,
            Some("Sprint".to_string()),
            true,
            300_000,
            now - Duration::hours(4),
        ),
        (
            "Gamma Voice Note",
            CaptureKind::CaptureSingle,
            Area::Recordings,
            None,
            None,
            true,
            60_000,
            now - Duration::hours(1),
        ),
        (
            "delta Sync",
            CaptureKind::CaptureMeeting,
            Area::Meetings,
            Some("Work".to_string()),
            None,
            false,
            240_000,
            now - Duration::hours(3),
        ),
    ];

    specs
        .into_iter()
        .map(
            |(title, kind, area, sub_area, folder, pinned, dur, rec_at)| {
                svc.create_capture(
                    NewCaptureInput {
                        workspace_id: ws_id.to_string(),
                        title: title.to_string(),
                        capture_kind: kind,
                        area: Some(area),
                        sub_area,
                        folder,
                        pinned,
                        media_type: MediaType::Audio,
                        media_storage_kind: MediaStorageKind::Managed,
                        media_path: None,
                        source_label: "Test".into(),
                        asr_model: "parakeet-ultra-Q8_0".into(),
                        duration_ms: dur,
                        waveform_peaks_20hz: vec![10, 20],
                        tags: vec![],
                        speakers: vec![],
                        blocks: vec![NewBlockInput {
                            start_ms: 0,
                            end_ms: 4_000,
                            speaker_slot_id: None,
                            text: format!("Transcript body for {title}."),
                        }],
                        suggested_destination: None,
                        recorded_at: Some(rec_at.to_rfc3339()),
                    },
                    now,
                )
                .unwrap()
                .id
            },
        )
        .collect()
}

#[test]
fn notion_like_multi_rule_sorting_and_grouped_archive_ordering() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Sorting", now).unwrap();
    seed_sample_captures_for_sort(&svc, &ws.id, now);

    // 1. Default empty sort_rules -> RecordedAt Desc
    let default_list = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    let default_titles: Vec<&str> = default_list.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(
        default_titles,
        vec![
            "Gamma Voice Note",
            "beta standup",
            "delta Sync",
            "Alpha Memo"
        ]
    );

    // 2. Case-insensitive Title Asc
    let title_asc = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                sort_rules: vec![CaptureSortRule {
                    field: CaptureSortField::Title,
                    direction: SortDirection::Asc,
                }],
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(
        title_asc
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Alpha Memo",
            "beta standup",
            "delta Sync",
            "Gamma Voice Note"
        ]
    );

    // 3. Multi-rule: Pinned Desc, then DurationMs Asc
    let multi = svc
        .list_grouped_archive(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                sort_rules: vec![
                    CaptureSortRule {
                        field: CaptureSortField::Pinned,
                        direction: SortDirection::Desc,
                    },
                    CaptureSortRule {
                        field: CaptureSortField::DurationMs,
                        direction: SortDirection::Asc,
                    },
                ],
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(
        multi
            .sorted_captures
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Gamma Voice Note", // pinned, 60s
            "Alpha Memo",       // pinned, 300s
            "beta standup",     // unpinned, 120s
            "delta Sync",       // unpinned, 240s
        ]
    );
    assert_eq!(
        multi
            .pinned
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Gamma Voice Note", "Alpha Memo"]
    );
    let sprint_folder = multi
        .folders
        .iter()
        .find(|f| f.name == "Sprint")
        .expect("Sprint folder");
    assert_eq!(
        sprint_folder
            .captures
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Alpha Memo", "beta standup"]
    );

    // 4. Area Asc, then CaptureKind Desc, then DurationMs Desc
    let area_sort = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                sort_rules: vec![
                    CaptureSortRule {
                        field: CaptureSortField::Area,
                        direction: SortDirection::Asc,
                    },
                    CaptureSortRule {
                        field: CaptureSortField::CaptureKind,
                        direction: SortDirection::Desc,
                    },
                    CaptureSortRule {
                        field: CaptureSortField::DurationMs,
                        direction: SortDirection::Desc,
                    },
                ],
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(
        area_sort
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Alpha Memo",       // Journal
            "delta Sync",       // Meetings, 240s
            "beta standup",     // Meetings, 120s
            "Gamma Voice Note", // Recordings
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_protocol_direct_and_provider_synthesis_errors_and_claude_desktop_installer() {
    let dir = TempDir::new().unwrap();
    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_secret_store(secrets.clone());
    let now = fixed_now();
    let ws = svc.create_workspace("MCP Lab", now).unwrap();
    svc.set_active_workspace(&ws.id).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Architecture Alignment".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("MCP".into()),
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 90_000,
                waveform_peaks_20hz: vec![20, 40],
                tags: vec!["mcp".into()],
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(45_000),
                }],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 15_000,
                        speaker_slot_id: Some("spk-you".into()),
                        text: "We decided to freeze the JSON-RPC schema today.".into(),
                    },
                    NewBlockInput {
                        start_ms: 15_000,
                        end_ms: 30_000,
                        speaker_slot_id: Some("spk-you".into()),
                        text: "Action: publish the MCP connector installer.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // 1. Handshake, ping, notification suppression, tools/list
    let init_resp = handle_mcp_json_line(
        &svc,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    )
    .unwrap();
    assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "voice-harness");

    assert!(handle_mcp_json_line(
        &svc,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#
    )
    .is_none());

    let ping_resp =
        handle_mcp_json_line(&svc, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).unwrap();
    assert_eq!(ping_resp["result"], serde_json::json!({}));

    let tools_resp =
        handle_mcp_json_line(&svc, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#).unwrap();
    let tools = tools_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);

    // 2. Error codes: -32700 parse error, -32601 unknown method, -32602 invalid params
    let parse_err = handle_mcp_json_line(&svc, "{not valid json").unwrap();
    assert_eq!(parse_err["error"]["code"], -32700);

    let method_err =
        handle_mcp_json_line(&svc, r#"{"jsonrpc":"2.0","id":4,"method":"unknown/foo"}"#).unwrap();
    assert_eq!(method_err["error"]["code"], -32601);

    let param_err = handle_mcp_json_line(
        &svc,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_capture_transcript","arguments":{}}}"#,
    )
    .unwrap();
    assert_eq!(param_err["error"]["code"], -32602);

    // 3. Direct MCP synthesis via generate_summary_and_action_items (no profile_id -> defaults prof-meeting-distill)
    let direct_call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "generate_summary_and_action_items",
            "arguments": {
                "capture_id": cap.id,
                "summary": "Claude Desktop synthesized schema freeze summary.",
                "content_md": "- Froze JSON-RPC 2.0 MCP schema\n- Prepared installer",
                "tasks": [
                    { "text": "Publish MCP connector installer", "owner": "You", "source_ms": 15000 }
                ]
            }
        }
    });
    let direct_resp = handle_mcp_json_line(&svc, &direct_call.to_string()).unwrap();
    assert_eq!(direct_resp["result"]["isError"], false);

    let after_direct = svc.get_capture_detail(&cap.id, now).unwrap();
    assert_eq!(after_direct.polish_outputs.len(), 1);
    assert_eq!(
        after_direct.polish_outputs[0].provider,
        "claude_desktop_mcp"
    );
    assert_eq!(after_direct.polish_outputs[0].model, "claude-desktop");
    assert_eq!(
        after_direct.polish_outputs[0].profile_id.as_deref(),
        Some("prof-meeting-distill")
    );
    assert_eq!(after_direct.tasks.len(), 1);
    assert_eq!(after_direct.tasks[0].source_ms, 15_000);
    // Spoken Transcript blocks remain completely untouched
    assert_eq!(
        after_direct.blocks[0].text,
        "We decided to freeze the JSON-RPC schema today."
    );
    assert_eq!(
        after_direct.blocks[1].text,
        "Action: publish the MCP connector installer."
    );

    // 4. Provider API path via generate_summary_and_action_items (local loopback OpenAI-compatible mock)
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_task = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let _req = read_http_request_with_body(&mut sock).await;
            let llm_json = serde_json::json!({
                "summary": "Provider API v2 summary.",
                "content_md": "- Verified provider worker path",
                "tasks": [
                    { "text": "Publish MCP connector installer", "owner": "You", "source_ms": 15000 },
                    { "text": "Verify provider output persistence", "owner": "Lea", "source_ms": 0 }
                ]
            })
            .to_string();
            let body = serde_json::json!({
                "id": "chatcmpl-test",
                "model": "deepseek-chat",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": llm_json }
                }],
                "usage": { "total_tokens": 312 }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    secrets
        .set_secret(&llm_provider_secret_key("deepseek"), "sk-mcp-test")
        .unwrap();
    svc.configure_llm_provider(ConfigureLlmProviderInput {
        provider_id: "deepseek".into(),
        base_url: Some(format!("http://{addr}/v1")),
        selected_model: Some("deepseek-chat".into()),
        set_as_active: Some(true),
    })
    .unwrap();

    let provider_call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "generate_summary_and_action_items",
            "arguments": {
                "capture_id": cap.id,
                "provider_id": "deepseek"
            }
        }
    });
    let provider_resp = handle_mcp_json_line(&svc, &provider_call.to_string()).unwrap();
    server_task.await.unwrap();
    assert_eq!(provider_resp["result"]["isError"], false);

    let after_provider = svc.get_capture_detail(&cap.id, now).unwrap();
    assert_eq!(after_provider.polish_outputs.len(), 2);
    assert_eq!(after_provider.polish_outputs[0].version_num, 2);
    assert_eq!(after_provider.polish_outputs[0].provider, "deepseek");
    // Deduplicated task #1 ("Publish MCP connector installer"), added task #2
    assert_eq!(after_provider.tasks.len(), 2);
    // Transcript still untouched
    assert_eq!(
        after_provider.blocks[0].text,
        "We decided to freeze the JSON-RPC schema today."
    );

    // 5. resources/list & resources/read
    let res_list =
        handle_mcp_json_line(&svc, r#"{"jsonrpc":"2.0","id":8,"method":"resources/list"}"#)
            .unwrap();
    let res_arr = res_list["result"]["resources"].as_array().unwrap();
    assert!(res_arr
        .iter()
        .any(|r| r["uri"] == format!("voice-harness://captures/{}/transcript", cap.id)));

    let res_read = handle_mcp_json_line(
        &svc,
        &serde_json::json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "resources/read",
            "params": { "uri": format!("voice-harness://captures/{}/transcript", cap.id) }
        })
        .to_string(),
    )
    .unwrap();
    assert!(res_read["result"]["contents"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Architecture Alignment"));

    // 6. install_claude_desktop_mcp_at preserves unrelated keys and other mcpServers
    let claude_cfg = dir.path().join("Claude").join("claude_desktop_config.json");
    fs::create_dir_all(claude_cfg.parent().unwrap()).unwrap();
    fs::write(
        &claude_cfg,
        serde_json::to_string_pretty(&serde_json::json!({
            "globalShortcut": "Ctrl+Space",
            "mcpServers": {
                "other-tool": { "command": "/usr/bin/other", "args": ["--stdio"] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let before_status = get_mcp_connector_status_at(&claude_cfg).unwrap();
    assert!(before_status.claude_config_exists);
    assert!(!before_status.is_installed);

    let after_status = install_claude_desktop_mcp_at(&claude_cfg).unwrap();
    assert!(after_status.is_installed);

    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&claude_cfg).unwrap()).unwrap();
    assert_eq!(written["globalShortcut"], "Ctrl+Space");
    assert_eq!(written["mcpServers"]["other-tool"]["command"], "/usr/bin/other");
    assert_eq!(
        written["mcpServers"]["voice-harness"]["args"],
        serde_json::json!(["--mcp"])
    );
}

#[tokio::test]
async fn agnostic_ics_webcal_dedup_rrule_import_and_multiday_calendar_view() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now(); // Tuesday 2026-12-15T16:00:00Z
    let ws = svc.create_workspace("Calendar", now).unwrap();

    // 1. webcal:// normalization before SQL dedup
    let s1 = svc
        .upsert_calendar_source(
            UpsertCalendarSourceInput {
                workspace_id: ws.id.clone(),
                provider: CalendarProviderKind::IcsUrl,
                label: Some("Team Cal".into()),
                endpoint_or_path: Some("webcal://example.com/team.ics".into()),
                enabled: Some(true),
            },
            now,
        )
        .unwrap();
    assert_eq!(s1.endpoint_or_path, "https://example.com/team.ics");

    let s2 = svc
        .upsert_calendar_source(
            UpsertCalendarSourceInput {
                workspace_id: ws.id.clone(),
                provider: CalendarProviderKind::IcsUrl,
                label: Some("Team Cal Updated".into()),
                endpoint_or_path: Some("https://example.com/team.ics".into()),
                enabled: Some(true),
            },
            now,
        )
        .unwrap();
    assert_eq!(s1.id, s2.id);
    assert_eq!(svc.list_calendar_sources(&ws.id).unwrap().len(), 1);

    // 2. Reject invalid ICS missing BEGIN:VCALENDAR
    let bad_err = svc
        .import_ics_content(&ws.id, Some("Garbage".into()), "hello world", now)
        .unwrap_err();
    assert!(matches!(bad_err, VhError::Validation(_)));

    // 3. RRULE expansion: DTSTART < from, EXDATE, INTERVAL >= 1 guard, bounded cap
    let recurring_ics = concat!(
        "BEGIN:VCALENDAR\r\n",
        "VERSION:2.0\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:rrule-standup\r\n",
        "DTSTART:20261201T170000Z\r\n",
        "DTEND:20261201T173000Z\r\n",
        "RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=TU,TH;UNTIL=20261231T235959Z\r\n",
        "EXDATE:20261217T170000Z\r\n",
        "SUMMARY:Engineering Standup\r\n",
        "END:VEVENT\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:rrule-interval0\r\n",
        "DTSTART:20261218T120000Z\r\n",
        "DTEND:20261218T123000Z\r\n",
        "RRULE:FREQ=DAILY;INTERVAL=0;COUNT=2\r\n",
        "SUMMARY:Daily Triage\r\n",
        "END:VEVENT\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:future-roadmap\r\n",
        "DTSTART:20261221T140000Z\r\n",
        "DTEND:20261221T150000Z\r\n",
        "SUMMARY:Q1 Roadmap Review\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n"
    );

    let expanded =
        parse_ics_events_in_window(recurring_ics, now, now + Duration::days(10), 50).unwrap();
    // Standup occurs Tue Dec 15 (today 17:00), [Thu Dec 17 excluded by EXDATE], Tue Dec 22, Thu Dec 24
    let standup_dates: Vec<&str> = expanded
        .iter()
        .filter(|e| e.title == "Engineering Standup")
        .map(|e| e.starts_at.as_str())
        .collect();
    assert_eq!(
        standup_dates,
        vec![
            "2026-12-15T17:00:00Z",
            "2026-12-22T17:00:00Z",
            "2026-12-24T17:00:00Z",
        ]
    );
    // INTERVAL=0 clamped to 1 -> Dec 18 & Dec 19
    let triage_dates: Vec<&str> = expanded
        .iter()
        .filter(|e| e.title == "Daily Triage")
        .map(|e| e.starts_at.as_str())
        .collect();
    assert_eq!(
        triage_dates,
        vec!["2026-12-18T12:00:00Z", "2026-12-19T12:00:00Z"]
    );

    // 4. import_ics_content + list_calendar_view 7..=31 day horizon vs 2-day list_upcoming_calendar
    // Remove the unreachable webcal source first so offline notice isn't triggered
    svc.remove_calendar_source(&s1.id).unwrap();
    let imported = svc
        .import_ics_content(&ws.id, Some("Studio Feed".into()), recurring_ics, now)
        .unwrap();
    assert_eq!(imported.provider, CalendarProviderKind::IcsFile);
    assert!(imported.last_synced_at.is_some());

    let view_14 = svc
        .list_calendar_view(&ws.id, 14, false, now)
        .await
        .unwrap();
    assert!(view_14
        .events
        .iter()
        .any(|e| e.title == "Q1 Roadmap Review" && e.day_group == "Mon, Dec 21"));
    assert!(view_14
        .events
        .iter()
        .any(|e| e.title == "Engineering Standup" && e.day_group == "Today"));

    let upcoming_only = svc.list_upcoming_calendar(&ws.id, false, now).await.unwrap();
    assert!(upcoming_only
        .events
        .iter()
        .all(|e| e.day_group == "Today" || e.day_group == "Tomorrow"));
    assert!(!upcoming_only
        .events
        .iter()
        .any(|e| e.title == "Q1 Roadmap Review"));
}

#[tokio::test]
async fn optional_tracking_defaults_off_subtoggles_zero_blocks_auto_hook_and_preserves_data() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Tracking", now).unwrap();

    // 1. Default enabled == false
    let initial = svc.get_tracking_snapshot(&ws.id, None).unwrap();
    assert!(!initial.settings.enabled);
    assert!(!initial.settings.auto_analyze_on_transcribe);

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Q4 Release Planning".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("VoiceHarness".into()),
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 60_000,
                waveform_peaks_20hz: vec![20],
                tags: vec![],
                speakers: vec![],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 5_000,
                        speaker_slot_id: None,
                        text: "We decided to ship the Rust MCP server first.".into(),
                    },
                    NewBlockInput {
                        start_ms: 5_000,
                        end_ms: 10_000,
                        speaker_slot_id: None,
                        text: "Track: Telemetry Bar is completed and ready.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // 2. Calling analyze_capture_transcript while disabled returns Validation error
    let disabled_err = svc
        .analyze_capture_transcript(&cap.id, false, now)
        .await
        .unwrap_err();
    assert!(matches!(disabled_err, VhError::Validation(_)));

    // 3. 0-block capture handled gracefully when enabled
    let empty_cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Empty Recording".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Unsorted),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet".into(),
                duration_ms: 0,
                waveform_peaks_20hz: vec![],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    svc.update_tracking_settings(
        UpdateTrackingSettingsInput {
            workspace_id: ws.id.clone(),
            enabled: Some(true),
            auto_analyze_on_transcribe: Some(false),
            track_outcomes: Some(true),
            track_meeting_progress: Some(true),
            track_project_tracks: Some(true),
        },
        now,
    )
    .unwrap();

    let empty_snap = svc
        .analyze_capture_transcript(&empty_cap.id, false, now)
        .await
        .unwrap();
    let empty_insight = empty_snap.active_capture_insight.unwrap();
    assert!(empty_insight.outcomes.is_empty());
    assert_eq!(empty_insight.progress.status, "not_started");
    assert_eq!(empty_insight.progress.progress_percent, 0);

    // 4. Full analysis updates outcomes, progress, and project_tracks
    let full_snap = svc
        .analyze_capture_transcript(&cap.id, false, now)
        .await
        .unwrap();
    let insight = full_snap.active_capture_insight.unwrap();
    assert!(!insight.outcomes.is_empty());
    assert!(insight
        .linked_track_names
        .iter()
        .any(|t| t == "VoiceHarness"));
    assert!(full_snap
        .project_tracks
        .iter()
        .any(|t| t.name == "VoiceHarness"));

    // 5. Sub-toggles respected (disable track_outcomes and track_project_tracks)
    let sub_cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Subtoggle Check".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: Some("HiddenTrack".into()),
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet".into(),
                duration_ms: 10_000,
                waveform_peaks_20hz: vec![10],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 5_000,
                    speaker_slot_id: None,
                    text: "We agreed to defer this.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    svc.update_tracking_settings(
        UpdateTrackingSettingsInput {
            workspace_id: ws.id.clone(),
            enabled: Some(true),
            auto_analyze_on_transcribe: Some(true),
            track_outcomes: Some(false),
            track_meeting_progress: Some(true),
            track_project_tracks: Some(false),
        },
        now,
    )
    .unwrap();
    let sub_snap = svc
        .analyze_capture_transcript(&sub_cap.id, false, now)
        .await
        .unwrap();
    let sub_insight = sub_snap.active_capture_insight.unwrap();
    assert!(sub_insight.outcomes.is_empty());
    assert!(sub_insight.linked_track_names.is_empty());
    assert!(!sub_snap
        .project_tracks
        .iter()
        .any(|t| t.name == "HiddenTrack"));

    // 6. auto_analyze_on_transcribe non-fatal hook when transcribing
    svc.update_tracking_settings(
        UpdateTrackingSettingsInput {
            workspace_id: ws.id.clone(),
            enabled: Some(true),
            auto_analyze_on_transcribe: Some(true),
            track_outcomes: Some(true),
            track_meeting_progress: Some(true),
            track_project_tracks: Some(true),
        },
        now,
    )
    .unwrap();
    let fixture = Arc::new(FixtureAudioCaptureSource::new());
    let svc_auto = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture);
    svc_auto
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Auto Hook Dictation".into()),
                capture_kind: Some(CaptureKind::CaptureSingle),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: Some(Area::Journal),
                target_sub_area: None,
                lock_rule_destination: Some(false),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();
    let stopped = svc_auto.stop_recording_session(now).await.unwrap();
    let JobProcessOutcome::Processed {
        capture: auto_cap, ..
    } = svc_auto.process_next_transcription_job(now).await.unwrap()
    else {
        panic!("expected Processed outcome");
    };
    assert_eq!(auto_cap.id, stopped.capture.id);
    let after_auto = svc_auto
        .get_tracking_snapshot(&ws.id, Some(&auto_cap.id))
        .unwrap();
    assert!(after_auto.active_capture_insight.is_some());

    // 7. Disabling tracking preserves previously stored insights and tracks
    svc_auto
        .update_tracking_settings(
            UpdateTrackingSettingsInput {
                workspace_id: ws.id.clone(),
                enabled: Some(false),
                auto_analyze_on_transcribe: None,
                track_outcomes: None,
                track_meeting_progress: None,
                track_project_tracks: None,
            },
            now,
        )
        .unwrap();
    let preserved = svc_auto
        .get_tracking_snapshot(&ws.id, Some(&cap.id))
        .unwrap();
    assert!(!preserved.settings.enabled);
    assert!(preserved.active_capture_insight.is_some());
    assert!(!preserved.project_tracks.is_empty());

    // 8. Manual upsert & delete project track
    let manual = svc_auto
        .upsert_project_track(&ws.id, "Manual Track", "at_risk", 42, "Waiting on QA", now)
        .unwrap();
    assert_eq!(manual.progress_percent, 42);
    svc_auto.delete_project_track(&manual.id).unwrap();
}

#[test]
fn capture_workbench_prefs_persist_across_reopen() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let cfg_dir = dir.path().join("config");

    {
        let svc = VhService::open(&db_path, &cfg_dir).unwrap();
        let defaults = svc.get_capture_workbench_prefs().unwrap();
        assert!(!defaults.auto_meeting_monitor);
        assert!(!defaults.auto_start_on_rule_match);
        assert!(!defaults.copy_dictation_to_clipboard);

        let updated = svc
            .update_capture_workbench_prefs(CaptureWorkbenchPrefs {
                auto_meeting_monitor: true,
                auto_start_on_rule_match: false,
                copy_dictation_to_clipboard: true,
                preferred_mic_device_id: Some("alsa_input.usb-Shure_MV7-00.mono-fallback".into()),
                ..Default::default()
            })
            .unwrap();
        assert!(updated.auto_meeting_monitor);
        assert!(updated.copy_dictation_to_clipboard);
        assert_eq!(
            updated.preferred_mic_device_id.as_deref(),
            Some("alsa_input.usb-Shure_MV7-00.mono-fallback")
        );
    }

    let reopened = VhService::open(&db_path, &cfg_dir).unwrap();
    let loaded = reopened.get_capture_workbench_prefs().unwrap();
    assert!(loaded.auto_meeting_monitor);
    assert!(!loaded.auto_start_on_rule_match);
    assert!(loaded.copy_dictation_to_clipboard);
    assert_eq!(
        loaded.preferred_mic_device_id.as_deref(),
        Some("alsa_input.usb-Shure_MV7-00.mono-fallback")
    );
}

#[tokio::test]
async fn e2e_local_dictation_and_auto_meeting_transcription_pipelines() {
    let dir = TempDir::new().unwrap();
    let now = fixed_now();

    let discord_stream = DetectedAudioStream {
        node_id: "pw-node-discord-42".into(),
        portal_app_id: Some("com.discordapp.Discord".into()),
        application_id: None,
        binary_name: Some("discord".into()),
        display_name: "Discord".into(),
        has_active_output: true,
        has_active_mic: true,
    };

    let fixture = Arc::new(FixtureAudioCaptureSource::with_streams(vec![
        discord_stream.clone(),
    ]));
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture);
    let ws = svc.create_workspace("Daily Driver", now).unwrap();

    // 1. Local Dictation (Capture-Single): start -> stop -> transcribe -> persisted Transcript + telemetry
    let dict_status = svc
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Quick Local Dictation".into()),
                capture_kind: Some(CaptureKind::CaptureSingle),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: Some(Area::Journal),
                target_sub_area: None,
                lock_rule_destination: Some(false),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(dict_status.state, RecordingLifecycleState::Recording);
    assert_eq!(dict_status.capture_kind, CaptureKind::CaptureSingle);

    let dict_stopped = svc.stop_recording_session(now).await.unwrap();
    assert!(dict_stopped.primary_media_path.exists());
    assert!(dict_stopped.mic_scratch_wav_path.exists());
    assert!(dict_stopped.app_scratch_wav_path.is_none());

    let dict_outcome = svc.process_next_transcription_job(now).await.unwrap();
    let JobProcessOutcome::Processed {
        capture: dict_cap,
        telemetry: dict_telem,
        ..
    } = dict_outcome
    else {
        panic!("Expected Processed outcome for dictation");
    };
    assert_eq!(dict_cap.capture_kind, CaptureKind::CaptureSingle);
    assert!(!dict_cap.blocks.is_empty());
    assert!(!dict_telem.active_model.trim().is_empty());
    assert!(dict_telem.cpu_rtf_label.contains("RTF"));

    // 2. Automatic Meeting Transcription: inspect_recording_setup Source Rule match -> Capture-Meeting -> stop -> speaker-attributed Transcript
    let proposal = svc.inspect_recording_setup(&ws.id).await.unwrap();
    assert_eq!(proposal.suggested_capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(proposal.suggested_area, Area::Conversations);
    assert!(proposal.matched_rule.is_some());
    assert_eq!(
        proposal.preselected_stream_node_ids,
        vec!["pw-node-discord-42".to_string()]
    );

    let mtg_status = svc
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: None,
                capture_kind: None,
                selected_stream_node_ids: None,
                mic_device_id: None,
                target_area: None,
                target_sub_area: None,
                lock_rule_destination: Some(true),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(mtg_status.state, RecordingLifecycleState::Recording);
    assert_eq!(mtg_status.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(mtg_status.target_area, Area::Conversations);

    let mtg_stopped = svc.stop_recording_session(now).await.unwrap();
    assert!(mtg_stopped.primary_media_path.exists());
    assert!(mtg_stopped.mic_scratch_wav_path.exists());
    assert!(mtg_stopped.app_scratch_wav_path.is_some());

    let mtg_outcome = svc.process_next_transcription_job(now).await.unwrap();
    let JobProcessOutcome::Processed {
        capture: mtg_cap, ..
    } = mtg_outcome
    else {
        panic!("Expected Processed outcome for meeting");
    };
    assert_eq!(mtg_cap.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(mtg_cap.area, Area::Conversations);
    assert!(mtg_cap.speakers.len() >= 2);
    assert!(mtg_cap.speakers.iter().any(|s| s.is_self));
    assert!(!mtg_cap.blocks.is_empty());
    assert!(mtg_cap.blocks.iter().all(|b| b.speaker_id.is_some()));
}

#[test]
fn malformed_rrule_large_interval_and_duration_do_not_panic() {
    let now = fixed_now();

    let huge_daily_interval = concat!(
        "BEGIN:VCALENDAR\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:huge-daily\r\n",
        "DTSTART:20261215T170000Z\r\n",
        "RRULE:FREQ=DAILY;INTERVAL=200000000\r\n",
        "SUMMARY:Huge Daily Interval\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n"
    );
    let daily_evs =
        parse_ics_events_in_window(huge_daily_interval, now, now + Duration::days(7), 50).unwrap();
    assert_eq!(daily_evs.len(), 1);

    let huge_weekly_interval = concat!(
        "BEGIN:VCALENDAR\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:huge-weekly\r\n",
        "DTSTART:20261215T170000Z\r\n",
        "RRULE:FREQ=WEEKLY;BYDAY=TU;INTERVAL=2000000000000000000\r\n",
        "SUMMARY:Huge Weekly Interval\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n"
    );
    let weekly_evs =
        parse_ics_events_in_window(huge_weekly_interval, now, now + Duration::days(7), 50).unwrap();
    assert_eq!(weekly_evs.len(), 1);

    let huge_duration = concat!(
        "BEGIN:VCALENDAR\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:huge-duration\r\n",
        "DTSTART:20261215T170000Z\r\n",
        "DURATION:P999999999999999W\r\n",
        "SUMMARY:Huge Duration\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n"
    );
    let dur_evs =
        parse_ics_events_in_window(huge_duration, now, now + Duration::days(7), 50).unwrap();
    assert_eq!(dur_evs.len(), 1);
}
