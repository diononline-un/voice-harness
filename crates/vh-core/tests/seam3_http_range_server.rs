use chrono::{TimeZone, Utc};
use std::collections::HashMap;
use std::fs;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use vh_core::http_range::MediaRangeServer;
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewCaptureInput,
};
use vh_core::retention::ManualCleanupMode;
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

struct RawHttpResponse {
    status_code: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn send_raw_http(port: u16, request: &str) -> RawHttpResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to loopback range server");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid HTTP header separator");
    let header_str = String::from_utf8_lossy(&raw[..sep]);
    let body = raw[sep + 4..].to_vec();

    let mut lines = header_str.split("\r\n");
    let status_line = lines.next().expect("status line");
    let parts: Vec<&str> = status_line.split_whitespace().collect();
    let status_code: u16 = parts[1].parse().expect("HTTP status code");

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    RawHttpResponse {
        status_code,
        headers,
        body,
    }
}

#[tokio::test]
async fn serves_untruncated_206_ranges_full_get_head_and_rejects_bad_tokens_with_403() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Scrubbing Lab", now).unwrap();

    // Create a 1.7 MB deterministic fixture (> 1.5 MB to prove zero 1 MB truncation on open-ended Range)
    let fixture_len: usize = 1_700_000;
    let fixture_bytes: Vec<u8> = (0..fixture_len)
        .map(|i| ((i.wrapping_mul(37).wrapping_add(19)) % 251) as u8)
        .collect();
    let mp4_path = dir.path().join("wayland_scrub_1700kb.mp4");
    fs::write(&mp4_path, &fixture_bytes).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "1.7 MB Wayland Scrub Fixture".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Video,
                media_storage_kind: MediaStorageKind::Linked,
                media_path: Some(mp4_path.to_string_lossy().into_owned()),
                source_label: "OBS".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 45_000,
                waveform_peaks_20hz: vec![64, 128, 192],
                tags: Vec::new(),
                speakers: Vec::new(),
                blocks: Vec::new(),
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let server = MediaRangeServer::start(svc.clone()).await.unwrap();
    let port = server.port();
    let token = server.session_token().to_string();
    assert_eq!(token.len(), 64, "256-bit hex capability token must be 64 hex chars");

    let stream_url = server.stream_url_for_capture(&cap.id);
    assert_eq!(
        stream_url,
        format!("http://127.0.0.1:{port}/media/{token}/{}", cap.id)
    );

    // 1. Bounded Range: bytes=0-1023
    let r_bounded = send_raw_http(
        port,
        &format!(
            "GET /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-1023\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_bounded.status_code, 206);
    assert_eq!(
        r_bounded.headers.get("accept-ranges").map(String::as_str),
        Some("bytes")
    );
    assert_eq!(
        r_bounded.headers.get("content-type").map(String::as_str),
        Some("video/mp4")
    );
    assert_eq!(
        r_bounded.headers.get("content-range").map(String::as_str),
        Some("bytes 0-1023/1700000")
    );
    assert_eq!(
        r_bounded.headers.get("content-length").map(String::as_str),
        Some("1024")
    );
    assert!(!r_bounded.headers.contains_key("content-encoding"));
    assert_eq!(r_bounded.body, &fixture_bytes[0..=1023]);

    // 2. Open-ended Range: bytes=500- (MUST stream all 1,699,500 bytes with NO 1 MB clamp!)
    let r_open = send_raw_http(
        port,
        &format!(
            "GET /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=500-\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_open.status_code, 206);
    assert_eq!(
        r_open.headers.get("content-range").map(String::as_str),
        Some("bytes 500-1699999/1700000")
    );
    assert_eq!(
        r_open.headers.get("content-length").map(String::as_str),
        Some("1699500")
    );
    assert_eq!(r_open.body.len(), 1_699_500);
    assert_eq!(r_open.body.as_slice(), &fixture_bytes[500..]);

    // 3. Full GET without Range header (WebKitGTK initial R1 request)
    let r_full = send_raw_http(
        port,
        &format!(
            "GET /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_full.status_code, 200);
    assert_eq!(
        r_full.headers.get("accept-ranges").map(String::as_str),
        Some("bytes")
    );
    assert_eq!(
        r_full.headers.get("content-length").map(String::as_str),
        Some("1700000")
    );
    assert_eq!(r_full.body.as_slice(), fixture_bytes.as_slice());

    // 4. HEAD request returns headers + 0-byte body
    let r_head = send_raw_http(
        port,
        &format!(
            "HEAD /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_head.status_code, 200);
    assert_eq!(
        r_head.headers.get("content-length").map(String::as_str),
        Some("1700000")
    );
    assert!(r_head.body.is_empty());

    // 5. Out-of-bounds Range returns 416 Range Not Satisfiable
    let r_416 = send_raw_http(
        port,
        &format!(
            "GET /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=1700000-\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_416.status_code, 416);

    // 6. Invalid or missing session capability token MUST return 403 Forbidden
    let bad_token = "0".repeat(64);
    let r_bad_tok = send_raw_http(
        port,
        &format!(
            "GET /media/{bad_token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_bad_tok.status_code, 403);

    let r_empty_tok = send_raw_http(
        port,
        &format!(
            "GET /media//{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_empty_tok.status_code, 403);

    // 7. Once media is unlinked/removed, server returns 404 Not Found
    svc.manual_cleanup_capture(
        &cap.id,
        ManualCleanupMode::KeepTranscriptAndPolishOnly,
        now,
    )
    .unwrap();
    let r_removed = send_raw_http(
        port,
        &format!(
            "GET /media/{token}/{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
            cap.id
        ),
    )
    .await;
    assert_eq!(r_removed.status_code, 404);
}
