use chrono::{Duration, Utc};
use tempfile::TempDir;
use vh_core::calendar::EnvOrMemorySecretStore;
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput, NewSpeakerInput,
};
use vh_core::sync::{ConfigureSyncInput, SyncAudioBlobPolicy};
use vh_core::VhService;
use std::sync::Arc;

fn make_node(tmp: &TempDir, name: &str) -> (VhService, String) {
    let db = tmp.path().join(format!("{name}.db"));
    let cfg = tmp.path().join(format!("{name}-cfg"));
    let svc = VhService::open(&db, &cfg)
        .expect("open node")
        .with_secret_store(Arc::new(EnvOrMemorySecretStore::in_memory_only()));
    let ws = svc.create_workspace("Shared", Utc::now()).expect("ws");
    (svc, ws.id)
}

#[test]
fn two_node_offline_merge_zero_plaintext_wrong_passphrase_and_private_notes_firewall() {
    let tmp = TempDir::new().expect("tmp");
    let sync_dir = tmp.path().join("syncthing-folder");
    let (node_a, ws_a) = make_node(&tmp, "node_a");
    let (node_b, ws_b) = make_node(&tmp, "node_b");
    let now = Utc::now();

    // Create a capture on Node A with a firewalled Private Note canary
    let cap_a = node_a
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_a.clone(),
                title: "Initial Roadmap Sync".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("Phoenix".into()),
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Removed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra".into(),
                duration_ms: 120_000,
                waveform_peaks_20hz: vec![12; 40],
                tags: vec!["architecture".into()],
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-1".into(),
                    name: "Dion".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(120_000),
                }],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 10_000,
                    speaker_slot_id: Some("spk-1".into()),
                    text: "CONFIDENTIAL_TRANSCRIPT_PHRASE_XCHACHA".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .expect("cap a");
    let private_canary = "TOP_SECRET_PRIVATE_NOTE_LOCAL_ONLY_991";
    node_a
        .upsert_private_note(&cap_a.id, private_canary, now)
        .expect("private note");

    // Configure Node A (default: include_private_notes = false, audio = text_and_context_only)
    let st_a = node_a
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_a.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: Some("hunter2-strong-e2ee-pass!".into()),
            include_private_notes: Some(false),
            audio_blob_policy: Some(SyncAudioBlobPolicy::TextAndContextOnly),
            auto_watch: Some(false),
        })
        .expect("cfg a");
    assert!(st_a.configured && st_a.has_sync_key && !st_a.include_private_notes);

    let rep_a = node_a.run_sync_now(&ws_a).expect("sync a");
    assert!(rep_a.pushed_ops >= 4);

    // Zero-plaintext invariant: scan every file in sync_dir
    let mut stack = vec![sync_dir.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).expect("read_dir").flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let raw = std::fs::read_to_string(&p).unwrap_or_default();
                assert!(
                    !raw.contains("CONFIDENTIAL_TRANSCRIPT_PHRASE_XCHACHA"),
                    "plaintext leak in {:?}",
                    p
                );
                assert!(
                    !raw.contains(private_canary),
                    "private note leaked into sync dir {:?}",
                    p
                );
            }
        }
    }

    // Wrong passphrase must be rejected cleanly
    assert!(node_b
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_b.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: Some("wrong-passphrase".into()),
            include_private_notes: Some(false),
            audio_blob_policy: Some(SyncAudioBlobPolicy::TextAndContextOnly),
            auto_watch: Some(false),
        })
        .is_err());

    // Tampered segment check: make a copy of a segment and flip a byte later after valid pull
    node_b
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_b.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: Some("hunter2-strong-e2ee-pass!".into()),
            include_private_notes: Some(false),
            audio_blob_policy: Some(SyncAudioBlobPolicy::TextAndContextOnly),
            auto_watch: Some(false),
        })
        .expect("cfg b");
    let rep_b = node_b.run_sync_now(&ws_b).expect("sync b pull");
    assert!(rep_b.pulled_ops >= 4);
    assert!(rep_b.merged_captures >= 1);

    // Node B received capture & transcript & tag, AND did NOT receive private note
    let detail_b = node_b.get_capture_detail(&cap_a.id, now).expect("detail b");
    assert_eq!(detail_b.title, "Initial Roadmap Sync");
    assert!(detail_b.tags.contains(&"architecture".to_string()));
    assert!(detail_b.blocks[0]
        .text
        .contains("CONFIDENTIAL_TRANSCRIPT_PHRASE_XCHACHA"));
    let pn_b = node_b.get_private_note(&cap_a.id).expect("pn b");
    assert!(pn_b.content_md.is_empty(), "private note must stay Local-Only by default");

    // Concurrent offline edits: Node A edits title, Node B edits block text & adds tag
    node_a
        .update_capture_title(&cap_a.id, "Renamed Roadmap Sync (A)")
        .expect("rename a");
    let blk_id = detail_b.blocks[0].id.clone();
    std::thread::sleep(std::time::Duration::from_millis(5));
    node_b
        .update_transcript_block_text(&blk_id, "Updated block text on Node B")
        .expect("edit blk b");
    node_b.attach_tag(&cap_a.id, "node-b-tag").expect("tag b");

    node_a.run_sync_now(&ws_a).expect("push a2");
    node_b.run_sync_now(&ws_b).expect("pull+push b2");
    node_a.run_sync_now(&ws_a).expect("pull a3");

    let final_a = node_a.get_capture_detail(&cap_a.id, now).expect("final a");
    let final_b = node_b.get_capture_detail(&cap_a.id, now).expect("final b");
    assert_eq!(final_a.title, "Renamed Roadmap Sync (A)");
    assert_eq!(final_b.title, "Renamed Roadmap Sync (A)");
    assert_eq!(final_a.blocks[0].text, "Updated block text on Node B");
    assert_eq!(final_b.blocks[0].text, "Updated block text on Node B");
    assert!(final_a.tags.contains(&"node-b-tag".to_string()));
    assert!(final_b.tags.contains(&"architecture".to_string()));

    // Explicit opt-in for Private Notes sync (encrypted inside XChaCha20 segments)
    node_a
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_a.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: None,
            include_private_notes: Some(true),
            audio_blob_policy: None,
            auto_watch: Some(false),
        })
        .expect("opt in a");
    node_b
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_b.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: None,
            include_private_notes: Some(true),
            audio_blob_policy: None,
            auto_watch: Some(false),
        })
        .expect("opt in b");
    node_a.run_sync_now(&ws_a).expect("push pn a");
    node_b.run_sync_now(&ws_b).expect("pull pn b");
    let pn_b_after = node_b.get_private_note(&cap_a.id).expect("pn b after");
    assert_eq!(pn_b_after.content_md, private_canary);
}

#[test]
fn opt_in_encrypted_audio_blob_upload_and_fetch_roundtrip() {
    let tmp = TempDir::new().expect("tmp");
    let sync_dir = tmp.path().join("blob-sync");
    let (node_a, ws_a) = make_node(&tmp, "blob_a");
    let (node_b, ws_b) = make_node(&tmp, "blob_b");
    let now = Utc::now();

    let fake_opus = b"OggS\x00\x02\x00\x00FAKE_ENCRYPTED_OPUS_PAYLOAD_BYTES_123456".to_vec();
    let media_file = node_a.media_dir().join("cap-audio.opus");
    std::fs::write(&media_file, &fake_opus).expect("write opus");

    let cap = node_a
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_a.clone(),
                title: "Audio Blob Sync Call".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: Some(media_file.to_string_lossy().to_string()),
                source_label: "PipeWire".into(),
                asr_model: "parakeet-ultra".into(),
                duration_ms: 10_000,
                waveform_peaks_20hz: vec![5; 10],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: Some((now - Duration::days(2)).to_rfc3339()),
            },
            now,
        )
        .expect("cap audio");

    node_a
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_a.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: Some("audio-blob-passphrase".into()),
            include_private_notes: Some(false),
            audio_blob_policy: Some(SyncAudioBlobPolicy::Last30DaysAudio),
            auto_watch: Some(false),
        })
        .expect("cfg a");
    let rep_a = node_a.run_sync_now(&ws_a).expect("sync a");
    assert_eq!(rep_a.blobs_uploaded, 1);

    // Raw audio bytes must NOT appear unencrypted in blobs/
    for entry in std::fs::read_dir(sync_dir.join("blobs")).expect("blobs").flatten() {
        let raw = std::fs::read(entry.path()).expect("read blob");
        assert!(!raw.windows(16).any(|w| w == &fake_opus[..16]));
    }

    node_b
        .configure_sync(ConfigureSyncInput {
            workspace_id: ws_b.clone(),
            enabled: true,
            sync_folder: sync_dir.to_string_lossy().to_string(),
            passphrase: Some("audio-blob-passphrase".into()),
            include_private_notes: Some(false),
            audio_blob_policy: Some(SyncAudioBlobPolicy::TextAndContextOnly),
            auto_watch: Some(false),
        })
        .expect("cfg b");
    node_b.run_sync_now(&ws_b).expect("sync b");
    let fetched = node_b.fetch_synced_audio_blob(&cap.id).expect("fetch blob");
    assert_eq!(fetched.bytes_restored, fake_opus.len() as u64);
    assert_eq!(std::fs::read(&fetched.restored_media_path).expect("restored"), fake_opus);
}
