use chrono::{Duration, SecondsFormat, Utc};
use std::sync::Arc;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vh_core::calendar::{
    CalendarProviderKind, EnvOrMemorySecretStore, UpsertCalendarSourceInput,
};
use vh_core::capture::{CaptureWorkbenchPrefs, FixtureAudioCaptureSource};
use vh_core::models::{Area, CaptureKind, NewBlockInput, NewCaptureInput};
use vh_core::notion::{NotionParentKind, UpdateNotionConfigInput};
use vh_core::VhService;

async fn spawn_http_json_server(
    responses: Vec<(&'static str, String)>,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let mut received = Vec::new();
        for (status_line, body) in responses {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            received.push(String::from_utf8_lossy(&buf[..n]).to_string());
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
        received
    });
    (addr, handle)
}

#[tokio::test]
async fn lists_audio_input_devices_and_persists_preferred_mic() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg"))
        .unwrap()
        .with_capture_source(Arc::new(FixtureAudioCaptureSource::new()));

    let devices = svc.list_audio_input_devices().await.unwrap();
    assert!(devices.len() >= 2);
    assert!(devices.iter().any(|d| d.id == "default" && d.is_default));
    assert!(devices.iter().any(|d| d.name.contains("Shure MV7")));

    let saved = svc
        .update_capture_workbench_prefs(CaptureWorkbenchPrefs {
            auto_meeting_monitor: false,
            auto_start_on_rule_match: false,
            copy_dictation_to_clipboard: true,
            preferred_mic_device_id: Some("alsa_input.usb-Shure_MV7-00.mono-fallback".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        saved.preferred_mic_device_id.as_deref(),
        Some("alsa_input.usb-Shure_MV7-00.mono-fallback")
    );
}

#[tokio::test]
async fn syncs_direct_google_calendar_and_outlook_graph_calendar_events() {
    let dir = TempDir::new().unwrap();
    let now = Utc::now();
    let start_iso = (now + Duration::hours(2)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let end_iso = (now + Duration::hours(3)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let outlook_start = (now + Duration::hours(4))
        .format("%Y-%m-%dT%H:%M:%S.0000000")
        .to_string();
    let outlook_end = (now + Duration::hours(5))
        .format("%Y-%m-%dT%H:%M:%S.0000000")
        .to_string();

    let google_body = format!(
        r#"{{"items":[{{"id":"g1","status":"confirmed","summary":"Google Meet Architecture","start":{{"dateTime":"{start_iso}"}},"end":{{"dateTime":"{end_iso}"}},"hangoutLink":"https://meet.google.com/xyz-123","attendees":[{{"displayName":"Lea Weber","email":"lea@example.com"}}]}}]}}"#
    );
    let outlook_body = format!(
        r#"{{"value":[{{"id":"o1","subject":"Teams Customer Sync","isCancelled":false,"start":{{"dateTime":"{outlook_start}"}},"end":{{"dateTime":"{outlook_end}"}},"onlineMeeting":{{"joinUrl":"https://teams.microsoft.com/l/meetup-join/demo"}},"attendees":[{{"emailAddress":{{"name":"Hannah Berg","address":"hannah@client.de"}}}}]}}]}}"#
    );

    let (addr, server) = spawn_http_json_server(vec![
        ("200 OK", google_body),
        ("200 OK", outlook_body),
    ])
    .await;

    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg"))
        .unwrap()
        .with_secret_store(secrets);
    let ws = svc.create_workspace("Work", now).unwrap();

    svc.set_google_calendar_token("ya29_test_google").unwrap();
    svc.set_outlook_calendar_token("msgraph_test_outlook")
        .unwrap();

    svc.upsert_calendar_source(
        UpsertCalendarSourceInput {
            workspace_id: ws.id.clone(),
            provider: CalendarProviderKind::GoogleCalendar,
            label: Some("Google Work".into()),
            endpoint_or_path: Some(format!("http://{addr}/google/events")),
            enabled: Some(true),
        },
        now,
    )
    .unwrap();
    svc.upsert_calendar_source(
        UpsertCalendarSourceInput {
            workspace_id: ws.id.clone(),
            provider: CalendarProviderKind::OutlookCalendar,
            label: Some("Outlook M365".into()),
            endpoint_or_path: Some(format!("http://{addr}/outlook/calendarview")),
            enabled: Some(true),
        },
        now,
    )
    .unwrap();

    let snap = svc.list_calendar_view(&ws.id, 7, true, now).await.unwrap();
    assert!(snap.has_google_calendar_token);
    assert!(snap.has_outlook_calendar_token);
    assert_eq!(snap.events.len(), 2);

    let g_ev = snap
        .events
        .iter()
        .find(|e| e.title == "Google Meet Architecture")
        .expect("Google event synced");
    assert_eq!(
        g_ev.location_or_url.as_deref(),
        Some("https://meet.google.com/xyz-123")
    );
    assert!(g_ev.attendees.iter().any(|a| a.contains("Lea Weber")));

    let o_ev = snap
        .events
        .iter()
        .find(|e| e.title == "Teams Customer Sync")
        .expect("Outlook event synced");
    assert_eq!(
        o_ev.location_or_url.as_deref(),
        Some("https://teams.microsoft.com/l/meetup-join/demo")
    );
    assert!(o_ev.attendees.iter().any(|a| a.contains("Hannah Berg")));

    let reqs = server.await.unwrap();
    assert!(reqs[0].contains("Bearer ya29_test_google"));
    assert!(reqs[1].contains("Bearer msgraph_test_outlook"));
}

#[tokio::test]
async fn tests_notion_connection_and_custom_database_title_property() {
    let dir = TempDir::new().unwrap();
    let now = Utc::now();

    let me_body = r#"{"object":"user","name":"Voice Harness Bot"}"#.to_string();
    let db_body =
        r#"{"object":"database","title":[{"plain_text":"Client Meetings DB"}]}"#.to_string();
    let page_body =
        r#"{"id":"notion-db-row-1","url":"https://www.notion.so/Client-Meeting-1"}"#.to_string();

    let (addr, server) = spawn_http_json_server(vec![
        ("200 OK", me_body),
        ("200 OK", db_body),
        ("200 OK", page_body),
    ])
    .await;

    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg"))
        .unwrap()
        .with_secret_store(secrets);
    let ws = svc.create_workspace("Clients", now).unwrap();

    svc.set_notion_api_key("ntn_verify_token").unwrap();
    let cfg = svc
        .update_notion_config(UpdateNotionConfigInput {
            parent_kind: Some(NotionParentKind::Database),
            parent_id: Some("0123456789abcdef0123456789abcdef".into()),
            api_base_url: Some(format!("http://{addr}/v1")),
            title_property: Some("Meeting".into()),
            include_transcript: Some(false),
        })
        .unwrap();
    assert_eq!(cfg.title_property, "Meeting");
    assert!(!cfg.include_transcript);

    let test_res = svc.test_notion_connection().await.unwrap();
    assert!(test_res.ok);
    assert_eq!(test_res.bot_name.as_deref(), Some("Voice Harness Bot"));
    assert_eq!(test_res.target_title.as_deref(), Some("Client Meetings DB"));

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id,
                title: "Q1 Roadmap Review".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: vh_core::models::MediaType::Audio,
                media_storage_kind: vh_core::models::MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 120_000,
                waveform_peaks_20hz: vec![],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 4000,
                    speaker_slot_id: None,
                    text: "This raw transcript line should be skipped when include_transcript=false.".into(),
                }],
                suggested_destination: None,
                recorded_at: None,
            },
            now,
        )
        .unwrap();

    let exported = svc.export_capture_to_notion(&cap.id, now).await.unwrap();
    assert_eq!(exported.page_id, "notion-db-row-1");
    assert_eq!(exported.blocks_sent, 1);

    let reqs = server.await.unwrap();
    assert!(reqs[0].contains("GET /v1/users/me"));
    assert!(reqs[1].contains("GET /v1/databases/01234567-89ab-cdef-0123-456789abcdef"));
    assert!(reqs[2].contains("\"Meeting\""));
    assert!(!reqs[2].contains("raw transcript line"));
}
