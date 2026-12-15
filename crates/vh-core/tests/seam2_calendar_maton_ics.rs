use chrono::{Duration, TimeZone, Utc};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vh_core::calendar::{
    CalendarProviderKind, CalendarSyncState, EnvOrMemorySecretStore, IcsCalendarSource,
    MatonGoogleCalendarSource, UpsertCalendarSourceInput, MATON_API_KEY_SECRET,
};
use vh_core::models::{Area, CaptureFilter, CaptureKind};
use vh_core::traits::{CalendarSource, SecretStore};
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    // Tuesday 2026-12-15 16:00:00 UTC -> Today = 2026-12-15, Tomorrow = 2026-12-16
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

async fn read_full_http_request(sock: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 1024];
    loop {
        match sock.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
async fn maton_google_calendar_bridge_sends_exact_query_auth_and_never_persists_secret_to_sqlite() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");
    let now = fixed_now();

    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    secrets
        .set_secret(MATON_API_KEY_SECRET, "test-maton-secret")
        .unwrap();

    let svc = VhService::open(&db_path, &config_dir)
        .unwrap()
        .with_secret_store(secrets.clone());
    let ws = svc.create_workspace("Engineering", now).unwrap();

    // Spin up 127.0.0.1 loopback HTTP mock server emulating gateway.maton.ai
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let captured_requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = captured_requests.clone();

    let server_task = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let req = read_full_http_request(&mut sock).await;
            captured_clone.lock().unwrap().push(req);

            let payload = serde_json::json!({
                "kind": "calendar#events",
                "items": [
                    {
                        "id": "gcal-tomorrow-1",
                        "status": "confirmed",
                        "summary": "Rust Worker IPC & Model Tiering",
                        "start": { "dateTime": "2026-12-16T10:00:00Z" },
                        "end": { "dateTime": "2026-12-16T10:45:00Z" },
                        "attendees": [
                            { "email": "lea@example.com", "displayName": "Lea Weber" },
                            { "email": "marc@example.com" }
                        ],
                        "location": "Studio Bridge"
                    },
                    {
                        "id": "gcal-cancelled-99",
                        "status": "cancelled",
                        "summary": "Cancelled Legacy Bot Review",
                        "start": { "dateTime": "2026-12-15T18:00:00Z" },
                        "end": { "dateTime": "2026-12-15T18:30:00Z" }
                    },
                    {
                        "id": "gcal-today-1",
                        "status": "confirmed",
                        "summary": "Wayland Shell & Retention Review",
                        "start": { "dateTime": "2026-12-15T17:30:00Z" },
                        "end": { "dateTime": "2026-12-15T18:00:00Z" },
                        "hangoutLink": "https://meet.google.com/abc-defg-hij"
                    }
                ]
            })
            .to_string();

            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let endpoint = format!(
        "http://{}/google-calendar/calendar/v3/calendars/primary/events",
        addr
    );
    svc.upsert_calendar_source(
        UpsertCalendarSourceInput {
            workspace_id: ws.id.clone(),
            provider: CalendarProviderKind::MatonGoogle,
            label: Some("Maton AI".into()),
            endpoint_or_path: Some(endpoint.clone()),
            enabled: Some(true),
        },
        now,
    )
    .unwrap();

    let snapshot = svc
        .list_upcoming_calendar(&ws.id, false, now)
        .await
        .unwrap();
    server_task.await.unwrap();

    // 1. Assert exact request path, query parameters, and Authorization header
    let requests = captured_requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let raw_req = &requests[0];
    let first_line = raw_req.lines().next().unwrap_or("");
    assert!(
        first_line.starts_with("GET /google-calendar/calendar/v3/calendars/primary/events?"),
        "Unexpected request line: {first_line}"
    );
    assert!(first_line.contains("singleEvents=true"), "Missing singleEvents=true in {first_line}");
    assert!(first_line.contains("orderBy=startTime"), "Missing orderBy=startTime in {first_line}");
    assert!(first_line.contains("timeMin="), "Missing timeMin in {first_line}");
    assert!(first_line.contains("timeMax="), "Missing timeMax in {first_line}");
    assert!(first_line.contains("maxResults="), "Missing maxResults in {first_line}");

    let has_bearer = raw_req.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("authorization:") && line.contains("Bearer test-maton-secret")
    });
    assert!(
        has_bearer,
        "Expected Authorization: Bearer test-maton-secret header in request:\n{raw_req}"
    );

    // 2. Assert parsed events (cancelled excluded, sorted chronologically Today -> Tomorrow)
    assert_eq!(snapshot.sync_state, CalendarSyncState::Synced);
    assert!(snapshot.has_maton_api_key);
    assert_eq!(snapshot.events.len(), 2);
    assert_eq!(snapshot.events[0].title, "Wayland Shell & Retention Review");
    assert_eq!(snapshot.events[0].day_group, "Today");
    assert_eq!(
        snapshot.events[0].location_or_url.as_deref(),
        Some("https://meet.google.com/abc-defg-hij")
    );
    assert_eq!(snapshot.events[1].title, "Rust Worker IPC & Model Tiering");
    assert_eq!(snapshot.events[1].day_group, "Tomorrow");
    assert_eq!(snapshot.events[1].attendees.len(), 2);

    // Direct CalendarSource trait contract check too
    let direct_source = MatonGoogleCalendarSource::new(secrets.clone());
    assert_eq!(direct_source.source_kind(), "maton_google");

    // 3. Security invariant: MATON_API_KEY secret NEVER appears anywhere in SQLite DB, WAL, or config files
    for entry in fs::read_dir(dir.path()).unwrap() {
        let p = entry.unwrap().path();
        if p.is_file() {
            let bytes = fs::read(&p).unwrap();
            assert!(
                !bytes
                    .windows(b"test-maton-secret".len())
                    .any(|w| w == b"test-maton-secret"),
                "Secret leaked into SQLite/file {:?}",
                p
            );
        }
    }
    for entry in fs::read_dir(&config_dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_file() {
            let bytes = fs::read(&p).unwrap();
            assert!(
                !bytes
                    .windows(b"test-maton-secret".len())
                    .any(|w| w == b"test-maton-secret"),
                "Secret leaked into config file {:?}",
                p
            );
        }
    }
}

#[tokio::test]
async fn sqlite_15_minute_cache_avoids_network_and_survives_offline_shutdown_calmly() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");
    let now = fixed_now();

    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    secrets
        .set_secret(MATON_API_KEY_SECRET, "cache-secret-token")
        .unwrap();

    let svc = VhService::open(&db_path, &config_dir)
        .unwrap()
        .with_secret_store(secrets.clone());
    let ws = svc.create_workspace("Offline First", now).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hit_count = Arc::new(AtomicUsize::new(0));
    let hit_count_server = hit_count.clone();

    // Server answers exactly 1 request and then shuts down completely
    let server_handle = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            hit_count_server.fetch_add(1, Ordering::SeqCst);
            let _ = read_full_http_request(&mut sock).await;
            let payload = serde_json::json!({
                "items": [
                    {
                        "id": "evt-cached-1",
                        "status": "confirmed",
                        "summary": "Cached PipeWire Graph Sync",
                        "start": { "dateTime": "2026-12-15T19:00:00Z" },
                        "end": { "dateTime": "2026-12-15T19:30:00Z" }
                    }
                ]
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    svc.upsert_calendar_source(
        UpsertCalendarSourceInput {
            workspace_id: ws.id.clone(),
            provider: CalendarProviderKind::MatonGoogle,
            label: Some("Maton AI".into()),
            endpoint_or_path: Some(format!(
                "http://{}/google-calendar/calendar/v3/calendars/primary/events",
                addr
            )),
            enabled: Some(true),
        },
        now,
    )
    .unwrap();

    // 1st fetch: hits loopback mock server and caches in SQLite
    let first = svc
        .list_upcoming_calendar(&ws.id, false, now)
        .await
        .unwrap();
    server_handle.await.unwrap();
    assert_eq!(hit_count.load(Ordering::SeqCst), 1);
    assert_eq!(first.sync_state, CalendarSyncState::Synced);
    assert_eq!(first.events.len(), 1);
    assert_eq!(first.events[0].title, "Cached PipeWire Graph Sync");

    // 2nd fetch 10 minutes later (< 15 minutes / 900 seconds):
    // Upstream server is ALREADY shut down, yet 0 HTTP requests are attempted and SQLite cache serves cleanly!
    let ten_min_later = now + Duration::minutes(10);
    let second = svc
        .list_upcoming_calendar(&ws.id, false, ten_min_later)
        .await
        .unwrap();
    assert_eq!(hit_count.load(Ordering::SeqCst), 1);
    assert_eq!(second.sync_state, CalendarSyncState::Cached);
    assert_eq!(second.events.len(), 1);
    assert_eq!(second.events[0].title, "Cached PipeWire Graph Sync");

    // 3rd fetch 20 minutes later (> 15 minutes) while upstream server is shut down (offline):
    // Must NOT return Err or block startup; returns cached events + calm OfflineCached state!
    let twenty_min_later = now + Duration::minutes(20);
    let offline_snap = svc
        .list_upcoming_calendar(&ws.id, false, twenty_min_later)
        .await
        .unwrap();
    assert_eq!(offline_snap.sync_state, CalendarSyncState::OfflineCached);
    assert_eq!(offline_snap.events.len(), 1);
    assert_eq!(offline_snap.events[0].title, "Cached PipeWire Graph Sync");
    assert!(offline_snap.status_notice.is_some());

    // 4th check: cold startup with MATON_API_KEY unset still returns cached events without error
    let empty_secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    let cold_svc = VhService::open(&db_path, &config_dir)
        .unwrap()
        .with_secret_store(empty_secrets);
    let cold_snap = cold_svc
        .list_upcoming_calendar(&ws.id, true, twenty_min_later)
        .await
        .unwrap();
    assert!(!cold_snap.has_maton_api_key);
    assert_eq!(cold_snap.sync_state, CalendarSyncState::OfflineCached);
    assert_eq!(cold_snap.events.len(), 1);
    assert_eq!(cold_snap.events[0].title, "Cached PipeWire Graph Sync");
}

#[tokio::test]
async fn ics_file_and_loopback_url_parse_folded_lines_timezones_cancelled_and_horizon_and_prepare_capture() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");
    let now = fixed_now(); // 2026-12-15T16:00:00Z

    let raw_ics = concat!(
        "BEGIN:VCALENDAR\r\n",
        "VERSION:2.0\r\n",
        "PRODID:-//Voice Harness//Test//EN\r\n",
        // 1. Yesterday event -> excluded by horizon
        "BEGIN:VEVENT\r\n",
        "UID:ics-past-1\r\n",
        "DTSTART:20261214T100000Z\r\n",
        "DTEND:20261214T110000Z\r\n",
        "SUMMARY:Yesterday Standup\r\n",
        "END:VEVENT\r\n",
        // 2. Today UTC 'Z' event with RFC 5545 CRLF + space & tab folded SUMMARY and escaped comma
        "BEGIN:VEVENT\r\n",
        "UID:ics-today-folded\r\n",
        "DTSTART:20261215T173000Z\r\n",
        "DTEND:20261215T181500Z\r\n",
        "SUMMARY:PipeWire Dual-Track\\, Bleed\r\n",
        "  Gate &\r\n",
        "\t VAD Review\r\n",
        "LOCATION:Hyprland Room\r\n",
        "ATTENDEE;CN=Lea Weber:mailto:lea@example.com\r\n",
        "END:VEVENT\r\n",
        // 3. Cancelled event today -> excluded
        "BEGIN:VEVENT\r\n",
        "UID:ics-cancelled\r\n",
        "STATUS:CANCELLED\r\n",
        "DTSTART:20261215T190000Z\r\n",
        "DTEND:20261215T193000Z\r\n",
        "SUMMARY:Cancelled Sync\r\n",
        "END:VEVENT\r\n",
        // 4. Tomorrow TZID event (Europe/Berlin in Dec is UTC+1 -> 11:00 CET = 10:00 UTC)
        "BEGIN:VEVENT\r\n",
        "UID:ics-tomorrow-tzid\r\n",
        "DTSTART;TZID=Europe/Berlin:20261216T110000\r\n",
        "DTEND;TZID=Europe/Berlin:20261216T114500\r\n",
        "SUMMARY:Maton Bridge & Local ICS Architecture\r\n",
        "URL:https://meet.example.org/ics-review\r\n",
        "END:VEVENT\r\n",
        // 5. Tomorrow All-day VALUE=DATE event
        "BEGIN:VEVENT\r\n",
        "UID:ics-tomorrow-allday\r\n",
        "DTSTART;VALUE=DATE:20261216\r\n",
        "SUMMARY:E1 Release Freeze Day\r\n",
        "END:VEVENT\r\n",
        // 6. Next week event -> excluded by today/tomorrow horizon
        "BEGIN:VEVENT\r\n",
        "UID:ics-next-week\r\n",
        "DTSTART:20261221T140000Z\r\n",
        "DTEND:20261221T150000Z\r\n",
        "SUMMARY:Future E2 Planning\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n"
    );

    let ics_path = dir.path().join("schedule.ics");
    fs::write(&ics_path, raw_ics).unwrap();

    // A. Direct IcsCalendarSource from local .ics file
    let file_source = IcsCalendarSource::from_file(&ics_path);
    assert_eq!(file_source.source_kind(), "ics_file");
    let parsed_from_file = file_source.fetch_upcoming(now, 20).await.unwrap();
    assert_eq!(parsed_from_file.len(), 3);
    assert_eq!(
        parsed_from_file[0].title,
        "PipeWire Dual-Track, Bleed Gate & VAD Review"
    );
    assert_eq!(parsed_from_file[0].starts_at, "2026-12-15T17:30:00Z");
    // All-day 2026-12-16 starts at 2026-12-16T00:00:00Z, before 10:00:00Z
    assert_eq!(parsed_from_file[1].title, "E1 Release Freeze Day");
    assert_eq!(parsed_from_file[1].starts_at, "2026-12-16T00:00:00Z");
    assert_eq!(
        parsed_from_file[2].title,
        "Maton Bridge & Local ICS Architecture"
    );
    assert_eq!(parsed_from_file[2].starts_at, "2026-12-16T10:00:00Z");
    assert_eq!(
        parsed_from_file[2].location_or_url.as_deref(),
        Some("https://meet.example.org/ics-review")
    );

    // B. Loopback HTTP .ics feed URL through VhService + 1-click Capture-Meeting preparation
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ics_body = raw_ics.to_string();
    let ics_server = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let _ = read_full_http_request(&mut sock).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/calendar; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                ics_body.len(),
                ics_body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let svc = VhService::open(&db_path, &config_dir)
        .unwrap()
        .with_secret_store(Arc::new(EnvOrMemorySecretStore::in_memory_only()));
    let ws = svc.create_workspace("Studio ICS", now).unwrap();

    svc.upsert_calendar_source(
        UpsertCalendarSourceInput {
            workspace_id: ws.id.clone(),
            provider: CalendarProviderKind::IcsUrl,
            label: Some("Team Feed".into()),
            endpoint_or_path: Some(format!("http://{}/team.ics", addr)),
            enabled: Some(true),
        },
        now,
    )
    .unwrap();

    let url_snap = svc
        .list_upcoming_calendar(&ws.id, false, now)
        .await
        .unwrap();
    ics_server.await.unwrap();

    assert_eq!(url_snap.sync_state, CalendarSyncState::Synced);
    assert_eq!(url_snap.events.len(), 3);
    assert_eq!(
        url_snap.events[0].title,
        "PipeWire Dual-Track, Bleed Gate & VAD Review"
    );

    // C. 1-click pre-titled Capture-Meeting creation from cached event ID
    let target_event = &url_snap.events[2];
    let prepared = svc
        .prepare_capture_from_event(&ws.id, &target_event.id, Some("Professional".into()), now)
        .unwrap();

    assert_eq!(prepared.title, "Maton Bridge & Local ICS Architecture");
    assert_eq!(prepared.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(prepared.area, Area::Meetings);
    assert_eq!(prepared.sub_area.as_deref(), Some("Professional"));

    let meetings = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("Meetings".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(meetings.len(), 1);
    assert_eq!(meetings[0].id, prepared.id);

    // D. Verify `~/` home-relative `.ics` paths expand cleanly (`m1`)
    if let Ok(real_home) = std::env::var("HOME") {
        let tmp_ics_name = format!(".vh-test-tilde-{}.ics", uuid::Uuid::new_v4());
        let home_ics_path = std::path::PathBuf::from(&real_home).join(&tmp_ics_name);
        std::fs::write(&home_ics_path, raw_ics).unwrap();
        let tilde_src = vh_core::calendar::IcsCalendarSource::from_file(format!("~/{tmp_ics_name}"));
        let fetched = vh_core::traits::CalendarSource::fetch_upcoming(&tilde_src, now, 10)
            .await
            .unwrap();
        let _ = std::fs::remove_file(&home_ics_path);
        assert_eq!(fetched.len(), 3);
    }
}
