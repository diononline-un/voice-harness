//! In-process loopback `127.0.0.1:0` HTTP `206 Partial Content` media streaming server.
//!
//! Bypasses Tauri `protocol-asset` on Linux WebKitGTK (which buffers entire files in RAM on
//! initial range-less `GET` and clamps seeks to 1 MB causing premature `GST_FLOW_EOS`).

use rusqlite::{params, OptionalExtension};
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::error::{VhError, VhResult};
use crate::media::mime_type_for_path;
use crate::models::MediaStorageKind;
use crate::service::VhService;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;

pub fn generate_256bit_hex_token() -> VhResult<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| VhError::Provider(format!("CSPRNG token generation failed: {e}")))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

/// Constant-time byte comparison preventing timing side-channels on the per-launch capability token.
pub fn constant_time_token_eq(expected: &str, provided: &str) -> bool {
    let exp = expected.as_bytes();
    let prv = provided.as_bytes();
    let len_diff = exp.len() ^ prv.len();
    let max_len = exp.len().max(prv.len());
    let mut diff: u8 = 0;
    for i in 0..max_len {
        let a = exp.get(i).copied().unwrap_or(0);
        let b = prv.get(i).copied().unwrap_or(0xff);
        diff |= std::hint::black_box(a ^ b);
    }
    std::hint::black_box(len_diff == 0) && std::hint::black_box(diff == 0) && !exp.is_empty()
}

pub struct MediaRangeServer {
    local_addr: SocketAddr,
    session_token: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl MediaRangeServer {
    pub async fn start(service: VhService) -> VhResult<Self> {
        let token = generate_256bit_hex_token()?;
        Self::start_with_token(service, token).await
    }

    pub async fn start_with_token(service: VhService, session_token: String) -> VhResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let local_addr = listener.local_addr()?;
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
        let shared_token = Arc::new(session_token.clone());

        let join_handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        break;
                    }
                    accept_res = listener.accept() => {
                        let Ok((socket, _peer)) = accept_res else {
                            continue;
                        };
                        let svc = service.clone();
                        let tok = Arc::clone(&shared_token);
                        tokio::spawn(async move {
                            let _ = handle_connection(socket, svc, &tok).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            session_token,
            shutdown_tx: Some(shutdown_tx),
            join_handle: Some(join_handle),
        })
    }

    /// Starts the loopback HTTP range server safely whether called inside or outside an active Tokio runtime.
    pub fn start_background(service: VhService) -> VhResult<(SocketAddr, String, std::thread::JoinHandle<()>, oneshot::Sender<()>)> {
        let token = generate_256bit_hex_token()?;
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        std_listener.set_nonblocking(true)?;
        let local_addr = std_listener.local_addr()?;
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
        let token_for_thread = token.clone();

        let thread_handle = std::thread::Builder::new()
            .name("vh-http-range".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let Ok(listener) = TcpListener::from_std(std_listener) else {
                        return;
                    };
                    let shared_token = Arc::new(token_for_thread);
                    loop {
                        tokio::select! {
                            _ = &mut shutdown_rx => break,
                            accept_res = listener.accept() => {
                                let Ok((socket, _)) = accept_res else { continue; };
                                let svc = service.clone();
                                let tok = Arc::clone(&shared_token);
                                tokio::spawn(async move {
                                    let _ = handle_connection(socket, svc, &tok).await;
                                });
                            }
                        }
                    }
                });
            })?;

        Ok((local_addr, token, thread_handle, shutdown_tx))
    }

    pub fn port(&self) -> u16 {
        self.local_addr.port()
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn session_token(&self) -> &str {
        &self.session_token
    }

    pub fn stream_url_for_capture(&self, capture_id: &str) -> String {
        format_media_stream_url(self.local_addr.port(), &self.session_token, capture_id)
    }
}

pub struct BackgroundMediaServer {
    local_addr: SocketAddr,
    session_token: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    _thread_handle: Option<std::thread::JoinHandle<()>>,
}

impl BackgroundMediaServer {
    pub fn start(service: VhService) -> VhResult<Self> {
        let (local_addr, session_token, thread_handle, shutdown_tx) =
            MediaRangeServer::start_background(service)?;
        Ok(Self {
            local_addr,
            session_token,
            shutdown_tx: Some(shutdown_tx),
            _thread_handle: Some(thread_handle),
        })
    }

    pub fn port(&self) -> u16 {
        self.local_addr.port()
    }

    pub fn session_token(&self) -> &str {
        &self.session_token
    }

    pub fn stream_url_for_capture(&self, capture_id: &str) -> String {
        format_media_stream_url(self.local_addr.port(), &self.session_token, capture_id)
    }
}

impl Drop for BackgroundMediaServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub fn format_media_stream_url(port: u16, session_token: &str, capture_id: &str) -> String {
    format!("http://127.0.0.1:{port}/media/{session_token}/{capture_id}")
}

impl Drop for MediaRangeServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.join_handle.take() {
            handle.abort();
        }
    }
}

impl VhService {
    pub fn resolve_capture_media_path(&self, capture_id: &str) -> VhResult<Option<PathBuf>> {
        let conn = self.lock_conn()?;
        let row: Option<(String, Option<String>)> = conn
            .query_row(
                "SELECT media_storage_kind, media_path FROM captures WHERE id = ?1",
                params![capture_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let Some((storage_str, path_opt)) = row else {
            return Ok(None);
        };
        let storage_kind = MediaStorageKind::from_str(&storage_str)?;
        if storage_kind == MediaStorageKind::Removed {
            return Ok(None);
        }
        Ok(path_opt
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParsedRange {
    Valid { start: u64, end: u64 },
    Unsatisfiable,
}

fn parse_byte_range_header(raw_value: &str, file_len: u64) -> Option<ParsedRange> {
    let trimmed = raw_value.trim();
    let spec = trimmed.strip_prefix("bytes=")?;
    let first_range = spec.split(',').next()?.trim();
    let (start_part, end_part) = first_range.split_once('-')?;

    if file_len == 0 {
        return Some(ParsedRange::Unsatisfiable);
    }

    if start_part.is_empty() {
        // Suffix byte-range: bytes=-<suffix_len>
        let Ok(suffix_len) = end_part.trim().parse::<u64>() else {
            return Some(ParsedRange::Unsatisfiable);
        };
        if suffix_len == 0 {
            return Some(ParsedRange::Unsatisfiable);
        }
        let start = file_len.saturating_sub(suffix_len);
        return Some(ParsedRange::Valid {
            start,
            end: file_len - 1,
        });
    }

    let Ok(start) = start_part.trim().parse::<u64>() else {
        return Some(ParsedRange::Unsatisfiable);
    };
    if start >= file_len {
        return Some(ParsedRange::Unsatisfiable);
    }

    let requested_end = if end_part.trim().is_empty() {
        None
    } else {
        match end_part.trim().parse::<u64>() {
            Ok(e) => Some(e),
            Err(_) => return Some(ParsedRange::Unsatisfiable),
        }
    };

    if let Some(e) = requested_end {
        if e < start {
            return Some(ParsedRange::Unsatisfiable);
        }
    }

    // CRITICAL: Do NOT truncate open-ended ranges to 1 MB (WebKitWebSourceGStreamer requirement)
    let end = requested_end.unwrap_or(file_len - 1).min(file_len - 1);
    Some(ParsedRange::Valid { start, end })
}

async fn write_simple_response(
    socket: &mut TcpStream,
    status_line: &str,
    extra_headers: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status_line}\r\n{extra_headers}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    socket.write_all(header.as_bytes()).await?;
    if !body.is_empty() {
        socket.write_all(body).await?;
    }
    let _ = socket.shutdown().await;
    Ok(())
}

async fn handle_connection(
    mut socket: TcpStream,
    service: VhService,
    expected_token: &str,
) -> std::io::Result<()> {
    let mut header_buf = Vec::with_capacity(1024);
    let mut temp = [0_u8; 2048];
    let header_end_pos = loop {
        let n = socket.read(&mut temp).await?;
        if n == 0 {
            return Ok(());
        }
        header_buf.extend_from_slice(&temp[..n]);
        if let Some(pos) = header_buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if header_buf.len() > MAX_HTTP_HEADER_BYTES {
            return write_simple_response(&mut socket, "400 Bad Request", "", b"Header too large")
                .await;
        }
    };

    let header_text = String::from_utf8_lossy(&header_buf[..header_end_pos]);
    let mut lines = header_text.split("\r\n");
    let Some(request_line) = lines.next() else {
        return Ok(());
    };
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts.next().unwrap_or("");
    let raw_target = req_parts.next().unwrap_or("");

    if method != "GET" && method != "HEAD" {
        return write_simple_response(
            &mut socket,
            "405 Method Not Allowed",
            "Allow: GET, HEAD\r\n",
            b"",
        )
        .await;
    }

    let path_only = raw_target.split('?').next().unwrap_or("");
    let Some(rest) = path_only.strip_prefix("/media/") else {
        return write_simple_response(&mut socket, "404 Not Found", "", b"Not Found").await;
    };

    let Some((provided_token, capture_id)) = rest.split_once('/') else {
        return write_simple_response(&mut socket, "403 Forbidden", "", b"Forbidden").await;
    };

    if !constant_time_token_eq(expected_token, provided_token) {
        return write_simple_response(&mut socket, "403 Forbidden", "", b"Forbidden").await;
    }

    if capture_id.is_empty() || capture_id.contains('/') {
        return write_simple_response(&mut socket, "404 Not Found", "", b"Not Found").await;
    }

    let mut range_header: Option<String> = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(value.trim().to_string());
            }
        }
    }

    let resolved_path = match service.resolve_capture_media_path(capture_id) {
        Ok(Some(p)) => p,
        Ok(None) | Err(_) => {
            return write_simple_response(&mut socket, "404 Not Found", "", b"Media Not Found")
                .await;
        }
    };

    let mut file = match File::open(&resolved_path).await {
        Ok(f) => f,
        Err(_) => {
            return write_simple_response(&mut socket, "404 Not Found", "", b"Media File Missing")
                .await;
        }
    };
    let file_len = file.metadata().await?.len();
    let mime = mime_type_for_path(Path::new(&resolved_path));

    if let Some(ref raw_range) = range_header {
        match parse_byte_range_header(raw_range, file_len) {
            Some(ParsedRange::Unsatisfiable) => {
                let extra = format!(
                    "Content-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes */{file_len}\r\n"
                );
                return write_simple_response(
                    &mut socket,
                    "416 Range Not Satisfiable",
                    &extra,
                    b"",
                )
                .await;
            }
            Some(ParsedRange::Valid { start, end }) => {
                let slice_len = end - start + 1;
                let resp_header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{file_len}\r\nContent-Length: {slice_len}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                );
                socket.write_all(resp_header.as_bytes()).await?;
                if method == "GET" {
                    file.seek(SeekFrom::Start(start)).await?;
                    stream_file_bytes(&mut file, &mut socket, slice_len).await?;
                }
                let _ = socket.shutdown().await;
                return Ok(());
            }
            None => {
                // Malformed non-bytes Range unit: RFC 9110 says ignore and serve 200 OK
            }
        }
    }

    let resp_header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {file_len}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    socket.write_all(resp_header.as_bytes()).await?;
    if method == "GET" && file_len > 0 {
        stream_file_bytes(&mut file, &mut socket, file_len).await?;
    }
    let _ = socket.shutdown().await;
    Ok(())
}

async fn stream_file_bytes(
    file: &mut File,
    socket: &mut TcpStream,
    mut remaining: u64,
) -> std::io::Result<()> {
    let mut buf = vec![0_u8; STREAM_CHUNK_BYTES];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file.read(&mut buf[..to_read]).await?;
        if n == 0 {
            break;
        }
        if socket.write_all(&buf[..n]).await.is_err() {
            // Client closed stream early (e.g. GStreamer HIGH_QUEUE_THRESHOLD backpressure)
            break;
        }
        remaining -= n as u64;
    }
    Ok(())
}
