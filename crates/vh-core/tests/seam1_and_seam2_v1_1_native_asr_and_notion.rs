use chrono::Utc;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vh_core::calendar::EnvOrMemorySecretStore;
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput, NewSpeakerInput,
};
use vh_core::notion::{NotionParentKind, UpdateNotionConfigInput};
use vh_core::transcription::{
    curated_speech_model_catalog, discover_native_runtime_dir, EnqueueTranscriptionInput,
    JobProcessOutcome, LocalComputeTarget, ModelSearchDirs, SpeechModelRole,
    TranscriptionBackendMode, TranscriptionTargetSelection,
};
use vh_core::VhService;

#[tokio::test]
async fn strict_real_asr_refuses_dummy_fallback_when_model_missing() {
    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let boot = svc.get_workbench_bootstrap(Utc::now()).unwrap();
    let ws_id = boot.active_workspace_id.clone();

    // Point model discovery to an empty temp directory and require real local ASR.
    svc.set_model_search_dirs_override(Some(ModelSearchDirs {
        handy_models_dir: None,
        hf_cache_dir: None,
        app_models_dir: Some(tmp.path().join("empty_models")),
    }))
    .unwrap();
    svc.enable_native_local_asr(true).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_id.clone(),
                title: "Strict ASR Check".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Unsorted),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "pending".into(),
                duration_ms: 2000,
                waveform_peaks_20hz: vec![64_u8; 20],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: None,
            },
            Utc::now(),
        )
        .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            ..Default::default()
        },
        Utc::now(),
    )
    .unwrap();

    let err = svc
        .process_next_transcription_job(Utc::now())
        .await
        .expect_err("strict real ASR must fail instead of emitting dummy Monologue text");
    let msg = err.to_string();
    assert!(
        msg.contains("not installed") || msg.contains("No local ASR speech model"),
        "unexpected error message: {msg}"
    );
}

#[tokio::test]
async fn real_native_libtranscribe_transcribes_real_speech_wav_when_available() {
    let Some(_runtime_dir) = discover_native_runtime_dir(None) else {
        eprintln!("Skipping live libtranscribe test: native runtime not installed on host");
        return;
    };
    let sample_wav = PathBuf::from(
        std::env::var("HOME").unwrap_or_default(),
    )
    .join(".local/share/voice-harness/scratch/cap-8f95b8b6-0aa3-4789-ac57-1ac952768711_mic_16k.wav");
    let handy_model = PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".local/share/com.pais.handy/models/parakeet-ultra-Q8_0.gguf");
    if !sample_wav.is_file() || !handy_model.is_file() {
        eprintln!("Skipping live libtranscribe test: sample WAV or parakeet-ultra GGUF not present");
        return;
    }

    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let boot = svc.get_workbench_bootstrap(Utc::now()).unwrap();
    let ws_id = boot.active_workspace_id.clone();
    svc.enable_native_local_asr(true).unwrap();

    svc.set_workspace_transcription_selection(
        &ws_id,
        TranscriptionTargetSelection {
            backend_mode: TranscriptionBackendMode::LocalGguf,
            local_model_id: "parakeet-ultra-Q8_0".into(),
            compute_target: LocalComputeTarget::Vulkan,
            ..Default::default()
        },
    )
    .unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_id.clone(),
                title: "Live Parakeet Proof".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Unsorted),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "pending".into(),
                duration_ms: 6000,
                waveform_peaks_20hz: vec![80_u8; 40],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: None,
            },
            Utc::now(),
        )
        .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            mic_scratch_wav_path: Some(sample_wav),
            ..Default::default()
        },
        Utc::now(),
    )
    .unwrap();

    let outcome = svc.process_next_transcription_job(Utc::now()).await.unwrap();
    let JobProcessOutcome::Processed { capture, .. } = outcome else {
        panic!("expected Processed outcome");
    };
    let full_text: String = capture
        .blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        full_text.to_lowercase().contains("testaufnahme"),
        "expected real German transcription containing 'Testaufnahme', got: {full_text}"
    );
    assert!(
        !full_text.to_lowercase().contains("monologue speech segment"),
        "dummy placeholder text must never appear: {full_text}"
    );
    assert!(
        capture.blocks.iter().any(|b| !b.words.is_empty()),
        "expected word-level timestamps"
    );
}

#[tokio::test]
async fn notion_connector_exports_summary_tasks_and_transcript_blocks() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = vec![0_u8; 32768];
        let n = socket.read(&mut buf).await.unwrap();
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let resp_body =
            r#"{"id":"notion-page-123","url":"https://www.notion.so/Voice-Harness-123"}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        req
    });

    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg"))
        .unwrap()
        .with_secret_store(Arc::new(EnvOrMemorySecretStore::in_memory_only()));
    let boot = svc.get_workbench_bootstrap(Utc::now()).unwrap();
    let ws_id = boot.active_workspace_id.clone();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_id.clone(),
                title: "Product Sync with Annemarie".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("Q3 Roadmap".into()),
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Dual-track".into(),
                asr_model: "parakeet-ultra-Q8_0 (Vulkan)".into(),
                duration_ms: 45_000,
                waveform_peaks_20hz: vec![96_u8; 20],
                tags: vec!["roadmap".into()],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "spk-you".into(),
                        name: "You".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(15_000),
                    },
                    NewSpeakerInput {
                        slot_id: "spk-2".into(),
                        name: "Annemarie".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: Some(30_000),
                    },
                ],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 4_000,
                    speaker_slot_id: Some("spk-2".into()),
                    text: "We should ship the minimal glassy UI this week.".into(),
                }],
                suggested_destination: None,
                recorded_at: None,
            },
            Utc::now(),
        )
        .unwrap();

    svc.set_notion_api_key("secret_test_token_123").unwrap();
    let cfg = svc
        .update_notion_config(UpdateNotionConfigInput {
            parent_kind: Some(NotionParentKind::Page),
            parent_id: Some(
                "https://www.notion.so/Inbox-0123456789abcdef0123456789abcdef?pvs=4".into(),
            ),
            api_base_url: Some(format!("http://{addr}/v1")),
            title_property: None,
            include_transcript: None,
        })
        .unwrap();
    assert!(cfg.has_api_key);
    assert_eq!(cfg.parent_id, "01234567-89ab-cdef-0123-456789abcdef");

    let exported = svc
        .export_capture_to_notion(&cap.id, Utc::now())
        .await
        .unwrap();
    assert_eq!(exported.page_id, "notion-page-123");
    assert_eq!(exported.url, "https://www.notion.so/Voice-Harness-123");
    assert!(exported.blocks_sent >= 3);

    let raw_req = server.await.unwrap();
    assert!(raw_req.contains("POST /v1/pages HTTP/1.1"));
    assert!(raw_req.contains("authorization: Bearer secret_test_token_123") || raw_req.contains("Authorization: Bearer secret_test_token_123"));
    assert!(raw_req.contains("01234567-89ab-cdef-0123-456789abcdef"));
    assert!(raw_req.contains("Annemarie"));
}

#[test]
fn catalog_includes_sortformer_diarizer_and_german_primeline() {
    let cat = curated_speech_model_catalog();
    assert!(cat
        .iter()
        .any(|m| m.id == "diar_streaming_sortformer_4spk-v2.1" && m.role == SpeechModelRole::Diarize));
    assert!(cat
        .iter()
        .any(|m| m.id == "parakeet-primeline" && m.role == SpeechModelRole::Asr));
}
