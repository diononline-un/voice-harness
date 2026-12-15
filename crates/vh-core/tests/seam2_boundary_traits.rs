use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use vh_core::error::{VhError, VhResult};
use vh_core::models::{Area, CaptureKind, NewBlockInput, NewSpeakerInput};
use vh_core::traits::{
    AudioCaptureSource, CalendarSource, CaptureSessionArtifacts, CaptureSessionConfig,
    DetectedAudioStream, ExternalCalendarEvent, LlmCompletionRequest, LlmCompletionResponse,
    LlmProvider, SecretStore, TranscriptionBackend, TranscriptionOutput, TranscriptionRequest,
};

struct FakeCaptureSource {
    paused: Mutex<bool>,
}

#[async_trait]
impl AudioCaptureSource for FakeCaptureSource {
    async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>> {
        Ok(vec![DetectedAudioStream {
            node_id: "pw-node-42".into(),
            portal_app_id: Some("com.discordapp.Discord".into()),
            application_id: Some("discord".into()),
            binary_name: Some("Discord".into()),
            display_name: "Discord".into(),
            has_active_output: true,
            has_active_mic: true,
        }])
    }

    async fn start_session(&self, _config: CaptureSessionConfig) -> VhResult<()> {
        *self.paused.lock().unwrap() = false;
        Ok(())
    }

    async fn pause_session(&self, _session_id: &str) -> VhResult<()> {
        *self.paused.lock().unwrap() = true;
        Ok(())
    }

    async fn resume_session(&self, _session_id: &str) -> VhResult<()> {
        *self.paused.lock().unwrap() = false;
        Ok(())
    }

    async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts> {
        Ok(CaptureSessionArtifacts {
            session_id: session_id.into(),
            primary_media_path: PathBuf::from("/tmp/mic.opus"),
            app_track_path: Some(PathBuf::from("/tmp/app.opus")),
            duration_ms: 15_000,
            waveform_peaks_20hz: vec![20, 45, 72, 61],
        })
    }
}

struct FakeTranscriptionWorker;

#[async_trait]
impl TranscriptionBackend for FakeTranscriptionWorker {
    fn backend_id(&self) -> &str {
        "fake-gguf-cpu"
    }

    async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput> {
        let speakers = if request.capture_kind == CaptureKind::CaptureMeeting {
            vec![NewSpeakerInput {
                slot_id: "you".into(),
                name: "You (Mic)".into(),
                is_self: true,
                color_var: "--spk-1".into(),
                talk_ms: Some(15_000),
            }]
        } else {
            vec![]
        };
        Ok(TranscriptionOutput {
            model_label: request.model_id,
            rtf_x: 38.0,
            peak_rss_mib: 612,
            speakers,
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 15_000,
                speaker_slot_id: if request.capture_kind == CaptureKind::CaptureMeeting {
                    Some("you".into())
                } else {
                    None
                },
                text: "Deterministic CPU-first fixture transcription.".into(),
            }],
        })
    }
}

struct LoopbackHttpLlm {
    addr: String,
}

#[async_trait]
impl LlmProvider for LoopbackHttpLlm {
    fn provider_id(&self) -> &str {
        "loopback-openai-compat"
    }

    async fn complete(&self, request: LlmCompletionRequest) -> VhResult<LlmCompletionResponse> {
        let mut stream = TcpStream::connect(&self.addr)
            .await
            .map_err(|e| VhError::Provider(e.to_string()))?;
        let req_line = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.addr,
            request.user_prompt.len(),
            request.user_prompt
        );
        stream.write_all(req_line.as_bytes()).await?;
        let mut buf = String::new();
        stream.read_to_string(&mut buf).await?;
        let body = buf.split("\r\n\r\n").nth(1).unwrap_or("");
        let parsed: serde_json::Value = serde_json::from_str(body)?;
        Ok(LlmCompletionResponse {
            provider_id: self.provider_id().into(),
            model: request.model,
            content: parsed["content"].as_str().unwrap_or_default().into(),
            tokens_used: parsed["tokens"].as_i64().unwrap_or(0),
        })
    }
}

struct FakeCalendar;

#[async_trait]
impl CalendarSource for FakeCalendar {
    fn source_kind(&self) -> &str {
        "maton_google"
    }

    async fn fetch_upcoming(
        &self,
        _from: chrono::DateTime<Utc>,
        _limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>> {
        Ok(vec![ExternalCalendarEvent {
            external_id: "evt-1".into(),
            title: "Rust Worker IPC Review".into(),
            starts_at: "2026-12-15T17:30:00Z".into(),
            ends_at: "2026-12-15T18:00:00Z".into(),
            attendees: vec!["lea@example.com".into()],
            location_or_url: None,
            suggested_area: Area::Meetings,
            suggested_sub_area: Some("Work".into()),
        }])
    }
}

#[derive(Default)]
struct InMemorySecretStore {
    map: Mutex<HashMap<String, String>>,
}

impl SecretStore for InMemorySecretStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        Ok(self.map.lock().unwrap().get(key).cloned())
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        self.map.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        self.map.lock().unwrap().remove(key);
        Ok(())
    }
}

#[tokio::test]
async fn all_five_spec8_boundary_traits_operate_headlessly_and_over_loopback() {
    // 1. SecretStore
    let secrets: Box<dyn SecretStore> = Box::new(InMemorySecretStore::default());
    secrets.set_secret("MATON_API_KEY", "test-maton-token").unwrap();
    assert_eq!(
        secrets.get_secret("MATON_API_KEY").unwrap().as_deref(),
        Some("test-maton-token")
    );
    secrets.delete_secret("MATON_API_KEY").unwrap();
    assert_eq!(secrets.get_secret("MATON_API_KEY").unwrap(), None);

    // 2. AudioCaptureSource
    let capture: Box<dyn AudioCaptureSource> = Box::new(FakeCaptureSource {
        paused: Mutex::new(false),
    });
    let streams = capture.list_streams().await.unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(
        streams[0].portal_app_id.as_deref(),
        Some("com.discordapp.Discord")
    );
    capture
        .start_session(CaptureSessionConfig {
            session_id: "sess-1".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            mic_device_id: None,
            selected_stream_node_ids: vec!["pw-node-42".into()],
            output_dir: PathBuf::from("/tmp"),
            sample_rate_hz: 48_000,
        })
        .await
        .unwrap();
    capture.pause_session("sess-1").await.unwrap();
    capture.resume_session("sess-1").await.unwrap();
    let artifacts = capture.stop_session("sess-1").await.unwrap();
    assert_eq!(artifacts.duration_ms, 15_000);

    // 3. TranscriptionBackend
    let stt: Box<dyn TranscriptionBackend> = Box::new(FakeTranscriptionWorker);
    let tx_out = stt
        .transcribe(TranscriptionRequest {
            capture_id: "cap-1".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            mic_scratch_wav_path: PathBuf::from("/tmp/mic.wav"),
            app_scratch_wav_path: Some(PathBuf::from("/tmp/app.wav")),
            model_id: "parakeet-ultra-Q8_0".into(),
            language_hint: Some("en".into()),
            prefer_cpu_only: true,
            vocabulary_hints: vec![],
        })
        .await
        .unwrap();
    assert_eq!(tx_out.speakers.len(), 1);
    assert_eq!(tx_out.blocks.len(), 1);

    // 4. LlmProvider against 127.0.0.1 loopback mock HTTP server
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req_buf = [0u8; 1024];
            let _ = sock.read(&mut req_buf).await;
            let body = serde_json::json!({
                "content": "## Meeting Distill\n- Action verified",
                "tokens": 318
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

    let llm: Box<dyn LlmProvider> = Box::new(LoopbackHttpLlm { addr });
    let completion = llm
        .complete(LlmCompletionRequest {
            provider_id: "openai_compat".into(),
            model: "deepseek-chat".into(),
            system_prompt: "Distill transcript".into(),
            user_prompt: "Transcript text".into(),
            max_tokens: 512,
            temperature: 0.2,
        })
        .await
        .unwrap();
    assert_eq!(completion.tokens_used, 318);
    assert!(completion.content.contains("Meeting Distill"));

    // 5. CalendarSource
    let cal: Box<dyn CalendarSource> = Box::new(FakeCalendar);
    let now = Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap();
    let events = cal.fetch_upcoming(now, 5).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].suggested_area, Area::Meetings);
}
