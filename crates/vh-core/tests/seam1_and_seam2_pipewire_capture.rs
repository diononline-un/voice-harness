use chrono::{TimeZone, Utc};
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use vh_core::capture::{
    FixtureAudioCaptureSource, OpusTrackWriter, RecordingLifecycleState, StartRecordingRequest,
    LIVE_CAPTURE_SAMPLE_RATE_HZ,
};
use vh_core::media::probe_media_file;
use vh_core::models::{Area, CaptureKind};
use vh_core::pipewire_linux::{
    aggregate_pipewire_streams, build_app_capture_stream_props, build_mic_capture_stream_props,
    build_passive_tee_link_props, build_private_virtual_mixer_props, resolve_pipewire_app_identity,
    LinuxPipewireCaptureSource, RawPipewireNodeSnapshot,
};
use vh_core::source_rules::{prioritize_detected_streams, UpsertSourceRuleInput};
use vh_core::traits::{AudioCaptureSource, CaptureSessionConfig, DetectedAudioStream};
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

#[test]
fn pipewire_merged_node_and_client_identity_resolves_discord_webrtc_flatpak_and_native() {
    // (a) Electron Discord `"WEBRTC VoiceEngine"` trap:
    // Both `node["application.name"]` and `node["node.name"]` are `"WEBRTC VoiceEngine"`,
    // while `application.process.binary` is `"/usr/lib/discord/Discord"` and `media.name` is volatile.
    let discord_node = BTreeMap::from([
        ("application.name".into(), "WEBRTC VoiceEngine".into()),
        ("node.name".into(), "WEBRTC VoiceEngine".into()),
        (
            "application.process.binary".into(),
            "/usr/lib/discord/Discord".into(),
        ),
        ("application.process.id".into(), "68882".into()),
        ("media.name".into(), "Playback #491".into()),
    ]);
    let discord_client = BTreeMap::from([("application.name".into(), "Discord".into())]);

    let resolved_electron =
        resolve_pipewire_app_identity(&discord_node, &discord_client).expect("resolve Discord");
    assert_eq!(resolved_electron.portal_app_id, None);
    assert_eq!(resolved_electron.application_id, None);
    assert_eq!(resolved_electron.binary_name.as_deref(), Some("discord"));
    assert_eq!(resolved_electron.canonical_key, "discord");
    assert_eq!(resolved_electron.display_name, "Discord");
    // Volatile PID and tab media.name are NEVER used as Source Rule identity keys
    assert!(!resolved_electron.canonical_key.contains("68882"));
    assert!(!resolved_electron.canonical_key.contains("Playback"));

    // (b) Flatpak Discord: Node omits binary metadata and sets `"WEBRTC VoiceEngine"`,
    // while owning Client carries sandbox-verified `pipewire.access.portal.app_id`.
    let flatpak_node = BTreeMap::from([
        ("application.name".into(), "WEBRTC VoiceEngine".into()),
        ("node.name".into(), "WEBRTC VoiceEngine".into()),
        ("client.id".into(), "186".into()),
    ]);
    let flatpak_client = BTreeMap::from([
        (
            "pipewire.access.portal.app_id".into(),
            "com.discordapp.Discord".into(),
        ),
        ("application.process.binary".into(), "Discord".into()),
    ]);

    let resolved_flatpak =
        resolve_pipewire_app_identity(&flatpak_node, &flatpak_client).expect("resolve Flatpak");
    assert_eq!(
        resolved_flatpak.portal_app_id.as_deref(),
        Some("com.discordapp.Discord")
    );
    assert_eq!(resolved_flatpak.binary_name.as_deref(), Some("discord"));
    assert_eq!(resolved_flatpak.canonical_key, "com.discordapp.Discord");
    assert_eq!(resolved_flatpak.display_name, "Discord");

    // (c) Native `application.id` (e.g. Firefox or native Wayland app)
    let native_node = BTreeMap::from([
        ("application.id".into(), "org.mozilla.firefox".into()),
        ("application.name".into(), "Firefox".into()),
        ("application.process.binary".into(), "/usr/bin/firefox".into()),
        ("media.name".into(), "Google Meet - Architecture Sync".into()),
    ]);
    let resolved_native =
        resolve_pipewire_app_identity(&native_node, &BTreeMap::new()).expect("resolve Firefox");
    assert_eq!(resolved_native.portal_app_id, None);
    assert_eq!(
        resolved_native.application_id.as_deref(),
        Some("org.mozilla.firefox")
    );
    assert_eq!(resolved_native.binary_name.as_deref(), Some("firefox"));
    assert_eq!(resolved_native.canonical_key, "org.mozilla.firefox");
    assert_eq!(resolved_native.display_name, "Firefox");

    // (d) Stream aggregation + prioritization: active duplex `output + mic` calls rank strictly
    // above music-only (`output` only) streams, and internal `voice-harness.*` nodes are ignored.
    let mut clients = HashMap::new();
    clients.insert(
        10,
        BTreeMap::from([
            ("application.name".into(), "Spotify".into()),
            ("application.process.binary".into(), "spotify".into()),
        ]),
    );
    clients.insert(
        20,
        BTreeMap::from([(
            "pipewire.access.portal.app_id".into(),
            "com.discordapp.Discord".into(),
        )]),
    );

    let nodes = vec![
        // Music player listed first in raw graph (output only, no mic)
        RawPipewireNodeSnapshot {
            node_id: 101,
            client_id: Some(10),
            media_class: "Stream/Output/Audio".into(),
            is_active: true,
            props: BTreeMap::from([("node.name".into(), "Spotify".into())]),
        },
        // Discord playback stream
        RawPipewireNodeSnapshot {
            node_id: 202,
            client_id: Some(20),
            media_class: "Stream/Output/Audio".into(),
            is_active: true,
            props: BTreeMap::from([("application.name".into(), "WEBRTC VoiceEngine".into())]),
        },
        // Discord voice input stream (active mic!)
        RawPipewireNodeSnapshot {
            node_id: 203,
            client_id: Some(20),
            media_class: "Stream/Input/Audio".into(),
            is_active: true,
            props: BTreeMap::from([("application.name".into(), "WEBRTC VoiceEngine".into())]),
        },
        // Our own virtual mixer node — must be excluded from detected app list
        RawPipewireNodeSnapshot {
            node_id: 999,
            client_id: None,
            media_class: "Stream/Input/Audio".into(),
            is_active: true,
            props: BTreeMap::from([("node.name".into(), "voice-harness.app-capture".into())]),
        },
    ];

    let aggregated = aggregate_pipewire_streams(&nodes, &clients);
    assert_eq!(aggregated.len(), 2);
    // Discord (active output + active mic) MUST rank #0 ahead of Spotify (output only)
    assert_eq!(aggregated[0].display_name, "Discord");
    assert_eq!(aggregated[0].node_id, "202");
    assert!(aggregated[0].has_active_output);
    assert!(aggregated[0].has_active_mic);

    assert_eq!(aggregated[1].display_name, "Spotify");
    assert!(aggregated[1].has_active_output);
    assert!(!aggregated[1].has_active_mic);
}

#[test]
fn pipewire_private_virtual_mixer_and_passive_link_topology_contracts() {
    let mixer = build_private_virtual_mixer_props("rec-test-1");
    assert_eq!(
        mixer.get("factory.name").map(String::as_str),
        Some("support.null-audio-sink")
    );
    // Must be Stream/Input/Audio (never Audio/Sink) so desktop default output is untouched
    assert_eq!(
        mixer.get("media.class").map(String::as_str),
        Some("Stream/Input/Audio")
    );
    assert_eq!(
        mixer.get("node.name").map(String::as_str),
        Some("voice-harness.app-capture-rec-test-1")
    );
    assert_eq!(mixer.get("node.virtual").map(String::as_str), Some("true"));
    assert_eq!(mixer.get("audio.channels").map(String::as_str), Some("2"));
    assert_eq!(
        mixer.get("audio.position").map(String::as_str),
        Some("FL,FR")
    );
    assert_eq!(
        mixer.get("object.linger").map(String::as_str),
        Some("false")
    );

    let app_stream = build_app_capture_stream_props("101715");
    assert_eq!(
        app_stream.get("stream.capture.sink").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        app_stream.get("node.want-driver").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        app_stream.get("node.dont-fallback").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        app_stream.get("media.role").map(String::as_str),
        Some("Production")
    );
    assert_eq!(
        app_stream.get("target.object").map(String::as_str),
        Some("101715")
    );

    let mic_stream = build_mic_capture_stream_props(Some("alsa_input.shure_mv7"));
    assert_eq!(
        mic_stream.get("stream.capture.sink").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        mic_stream.get("target.object").map(String::as_str),
        Some("alsa_input.shure_mv7")
    );

    let link = build_passive_tee_link_props(174, 175, 310, 311);
    assert_eq!(link.get("link.output.node").map(String::as_str), Some("174"));
    assert_eq!(link.get("link.output.port").map(String::as_str), Some("175"));
    assert_eq!(link.get("link.input.node").map(String::as_str), Some("310"));
    assert_eq!(link.get("link.input.port").map(String::as_str), Some("311"));
    assert_eq!(link.get("link.passive").map(String::as_str), Some("true"));
    assert_eq!(link.get("object.linger").map(String::as_str), Some("false"));
}

#[tokio::test]
async fn source_rules_crud_toggleable_precedence_and_never_auto_starts_capture() {
    let dir = TempDir::new().unwrap();
    let fixture = Arc::new(FixtureAudioCaptureSource::with_streams(vec![
        DetectedAudioStream {
            node_id: "55".into(),
            portal_app_id: None,
            application_id: None,
            binary_name: Some("spotify".into()),
            display_name: "Spotify".into(),
            has_active_output: true,
            has_active_mic: false,
        },
        DetectedAudioStream {
            node_id: "174".into(),
            portal_app_id: Some("org.custom.CallApp".into()),
            application_id: Some("callapp.desktop".into()),
            binary_name: Some("callapp-bin".into()),
            display_name: "CallApp".into(),
            has_active_output: true,
            has_active_mic: true,
        },
    ]));

    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture.clone());

    let now = fixed_now();
    let ws = svc.create_workspace("Audio Lab", now).unwrap();

    // Default Source Rules are seeded per Workspace
    let seeded_rules = svc.list_source_rules(&ws.id).unwrap();
    assert!(!seeded_rules.is_empty());
    assert!(seeded_rules
        .iter()
        .any(|r| r.match_pattern == "com.discordapp.Discord"));

    // Create 3 rules for CallApp at portal.app_id, application.id, and binary tiers
    let rule_binary = svc
        .upsert_source_rule(
            UpsertSourceRuleInput {
                id: None,
                workspace_id: ws.id.clone(),
                match_pattern: "callapp-bin".into(),
                match_field: Some("binary".into()),
                target_area: Area::Recordings,
                target_sub_area: None,
                capture_kind: Some(CaptureKind::CaptureMeeting),
                enabled: Some(true),
                priority: Some(90),
            },
            now,
        )
        .unwrap();

    let rule_app_id = svc
        .upsert_source_rule(
            UpsertSourceRuleInput {
                id: None,
                workspace_id: ws.id.clone(),
                match_pattern: "callapp.desktop".into(),
                match_field: Some("application.id".into()),
                target_area: Area::Meetings,
                target_sub_area: Some("Professional".into()),
                capture_kind: Some(CaptureKind::CaptureMeeting),
                enabled: Some(true),
                priority: Some(50),
            },
            now,
        )
        .unwrap();

    let rule_portal = svc
        .upsert_source_rule(
            UpsertSourceRuleInput {
                id: None,
                workspace_id: ws.id.clone(),
                match_pattern: "org.custom.CallApp".into(),
                match_field: Some("portal.app_id".into()),
                target_area: Area::Meetings,
                target_sub_area: Some("Private".into()),
                capture_kind: Some(CaptureKind::CaptureMeeting),
                enabled: Some(true),
                priority: Some(10),
            },
            now,
        )
        .unwrap();

    // 1. Even with lower numeric priority, Tier 1 (`portal.app_id`) beats Tier 2 & Tier 3!
    let setup1 = svc.inspect_recording_setup(&ws.id).await.unwrap();
    assert!(!setup1.auto_started);
    assert_eq!(setup1.detected_streams[0].display_name, "CallApp");
    assert_eq!(setup1.preselected_stream_node_ids, vec!["174".to_string()]);
    assert_eq!(setup1.suggested_capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(setup1.suggested_area, Area::Meetings);
    assert_eq!(setup1.suggested_sub_area.as_deref(), Some("Private"));
    assert_eq!(
        setup1
            .matched_rule
            .as_ref()
            .map(|m| m.matched_on_field.as_str()),
        Some("portal.app_id")
    );

    // CRITICAL PRIVACY INVARIANT: Matching a Source Rule NEVER auto-starts a capture session!
    let status_after_inspect = svc.get_recording_status().unwrap();
    assert_eq!(status_after_inspect.state, RecordingLifecycleState::Idle);
    assert!(status_after_inspect.session_id.is_none());

    // 2. Toggle off `portal.app_id` rule -> falls back to `application.id` (`Meetings / Professional`)
    let toggled = svc.toggle_source_rule(&rule_portal.id, false).unwrap();
    assert!(!toggled.enabled);

    let setup2 = svc.inspect_recording_setup(&ws.id).await.unwrap();
    assert_eq!(setup2.suggested_area, Area::Meetings);
    assert_eq!(setup2.suggested_sub_area.as_deref(), Some("Professional"));
    assert_eq!(
        setup2
            .matched_rule
            .as_ref()
            .map(|m| m.matched_on_field.as_str()),
        Some("application.id")
    );

    // 3. Toggle off `application.id` rule -> falls back to `binary` (`Recordings`)
    svc.toggle_source_rule(&rule_app_id.id, false).unwrap();
    let setup3 = svc.inspect_recording_setup(&ws.id).await.unwrap();
    assert_eq!(setup3.suggested_area, Area::Recordings);
    assert_eq!(setup3.suggested_sub_area, None);
    assert_eq!(
        setup3
            .matched_rule
            .as_ref()
            .map(|m| m.matched_on_field.as_str()),
        Some("binary")
    );

    // 4. Delete `binary` rule -> no rule matches, defaults safely to `Unsorted` without auto-starting
    svc.delete_source_rule(&rule_binary.id).unwrap();
    let setup4 = svc.inspect_recording_setup(&ws.id).await.unwrap();
    assert!(setup4.matched_rule.is_none());
    assert_eq!(setup4.suggested_area, Area::Unsorted);
    assert_eq!(svc.get_recording_status().unwrap().state, RecordingLifecycleState::Idle);
}

#[tokio::test]
async fn dual_track_capture_meeting_full_lifecycle_writes_48khz_stereo_opus_waveforms_and_queues_job() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let fixture = Arc::new(FixtureAudioCaptureSource::with_streams(vec![
        DetectedAudioStream {
            node_id: "174".into(),
            portal_app_id: Some("com.discordapp.Discord".into()),
            application_id: None,
            binary_name: Some("discord".into()),
            display_name: "Discord".into(),
            has_active_output: true,
            has_active_mic: true,
        },
    ]));

    let svc = VhService::open(&db_path, dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture);

    let now = fixed_now();
    let ws = svc.create_workspace("Engineering", now).unwrap();

    // Configure Discord rule -> Meetings / Work
    svc.upsert_source_rule(
        UpsertSourceRuleInput {
            id: None,
            workspace_id: ws.id.clone(),
            match_pattern: "com.discordapp.Discord".into(),
            match_field: Some("portal.app_id".into()),
            target_area: Area::Meetings,
            target_sub_area: Some("Work".into()),
            capture_kind: Some(CaptureKind::CaptureMeeting),
            enabled: Some(true),
            priority: Some(200),
        },
        now,
    )
    .unwrap();

    // 1. Explicit start_recording_session (picking up pre-matched Source Rule stream & destination)
    let started = svc
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Discord Architecture Call".into()),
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

    assert_eq!(started.state, RecordingLifecycleState::Recording);
    assert_eq!(started.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(started.target_area, Area::Meetings);
    assert_eq!(started.target_sub_area.as_deref(), Some("Work"));
    assert_eq!(
        started.matched_rule_label.as_deref(),
        Some("Discord -> Meetings / Work")
    );
    assert_eq!(started.selected_streams.len(), 1);
    assert_eq!(started.selected_streams[0].display_name, "Discord");

    tokio::time::sleep(Duration::from_millis(60)).await;
    let live_status = svc.get_recording_status().unwrap();
    assert_eq!(live_status.state, RecordingLifecycleState::Recording);
    assert!(live_status.elapsed_ms >= 40);
    assert!(
        live_status.mic_level > 0.1,
        "expected active mic_level > 0.1, got {}",
        live_status.mic_level
    );
    assert!(
        live_status.app_level > 0.1,
        "expected active app_level > 0.1, got {}",
        live_status.app_level
    );

    // 2. Pause -> levels drop to 0.0 and elapsed duration freezes
    let paused = svc.pause_recording_session().await.unwrap();
    assert_eq!(paused.state, RecordingLifecycleState::Paused);
    assert_eq!(paused.mic_level, 0.0);
    assert_eq!(paused.app_level, 0.0);
    let frozen_elapsed = paused.elapsed_ms;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let still_paused = svc.get_recording_status().unwrap();
    assert_eq!(still_paused.elapsed_ms, frozen_elapsed);

    // 3. Resume -> levels recover and elapsed advances
    let resumed = svc.resume_recording_session().await.unwrap();
    assert_eq!(resumed.state, RecordingLifecycleState::Recording);
    assert!(resumed.mic_level > 0.1);
    assert!(resumed.app_level > 0.1);
    tokio::time::sleep(Duration::from_millis(50)).await;

    // 4. Stop -> finalizes 2-channel 48 kHz `.opus`, ingests into SQLite with 20 Hz peaks, queues job
    let stopped = svc.stop_recording_session(now).await.unwrap();
    assert_eq!(
        svc.get_recording_status().unwrap().state,
        RecordingLifecycleState::Idle
    );

    assert!(stopped.primary_media_path.exists());
    assert_eq!(
        stopped
            .primary_media_path
            .extension()
            .and_then(|e| e.to_str()),
        Some("opus")
    );
    let opus_bytes = fs::read(&stopped.primary_media_path).unwrap();
    assert!(opus_bytes.starts_with(b"OggS"));
    assert!(
        opus_bytes.windows(8).any(|w| w == b"OpusHead"),
        "expected RFC 7845 OpusHead header inside Ogg Opus file"
    );

    // Probe via vh-core media prober (`symphonia` + `libopus`) to verify genuine 2-ch 48 kHz Opus
    let probed = probe_media_file(&stopped.primary_media_path).unwrap();
    assert_eq!(probed.audio_tracks.len(), 1);
    assert_eq!(probed.audio_tracks[0].codec, "opus");
    assert_eq!(probed.audio_tracks[0].channels, 2);
    assert_eq!(
        probed.audio_tracks[0].sample_rate_hz,
        LIVE_CAPTURE_SAMPLE_RATE_HZ
    );
    assert!(probed.duration_ms >= 350);

    // Separate 16 kHz mono scratch WAVs exist for Mic (`Ch0`) and App (`Ch1`)
    assert!(stopped.mic_scratch_wav_path.exists());
    let app_wav = stopped
        .app_scratch_wav_path
        .as_ref()
        .expect("dual-track app_scratch_wav_path");
    assert!(app_wav.exists());

    // Capture row in SQLite has dual-channel 20 Hz waveform peaks & speaker entries
    assert_eq!(stopped.capture.title, "Discord Architecture Call");
    assert_eq!(stopped.capture.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(stopped.capture.area, Area::Meetings);
    assert_eq!(stopped.capture.sub_area.as_deref(), Some("Work"));
    assert_eq!(stopped.capture.waveform_channels, 2);
    assert!(!stopped.capture.waveform_peaks_20hz.is_empty());
    assert!(stopped
        .capture
        .waveform_peaks_20hz
        .iter()
        .any(|&peak| peak > 0));
    assert_eq!(stopped.capture.speakers.len(), 2);
    assert_eq!(stopped.capture.speakers[0].name, "You (Mic)");
    assert_eq!(stopped.capture.speakers[1].name, "Discord");

    // Verify `transcribe_capture` job row is queued in `jobs` table
    let conn = Connection::open(&db_path).unwrap();
    let (job_kind, job_status, job_capture_id): (String, String, String) = conn
        .query_row(
            "SELECT job_kind, status, capture_id FROM jobs WHERE id = ?1",
            params![stopped.queued_job_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(job_kind, "transcribe_capture");
    assert_eq!(job_status, "queued");
    assert_eq!(job_capture_id, stopped.capture.id);
}

#[tokio::test]
async fn single_mic_capture_single_lifecycle_writes_48khz_mono_opus_and_queues_job() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let fixture = Arc::new(FixtureAudioCaptureSource::new());
    let svc = VhService::open(&db_path, dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture);

    let now = fixed_now();
    let ws = svc.create_workspace("Personal Studio", now).unwrap();

    let started = svc
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Evening Thought on PipeWire".into()),
                capture_kind: Some(CaptureKind::CaptureSingle),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: None,
                target_sub_area: None,
                lock_rule_destination: Some(false),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();

    assert_eq!(started.state, RecordingLifecycleState::Recording);
    assert_eq!(started.capture_kind, CaptureKind::CaptureSingle);
    assert_eq!(started.target_area, Area::Unsorted);

    tokio::time::sleep(Duration::from_millis(50)).await;
    let status = svc.get_recording_status().unwrap();
    assert!(status.mic_level > 0.1);
    assert_eq!(status.app_level, 0.0);

    let stopped = svc.stop_recording_session(now).await.unwrap();
    assert!(stopped.primary_media_path.exists());
    assert!(stopped.app_scratch_wav_path.is_none());

    let probed = probe_media_file(&stopped.primary_media_path).unwrap();
    assert_eq!(probed.audio_tracks.len(), 1);
    assert_eq!(probed.audio_tracks[0].codec, "opus");
    assert_eq!(probed.audio_tracks[0].channels, 1);
    assert_eq!(
        probed.audio_tracks[0].sample_rate_hz,
        LIVE_CAPTURE_SAMPLE_RATE_HZ
    );

    assert_eq!(stopped.capture.capture_kind, CaptureKind::CaptureSingle);
    assert_eq!(stopped.capture.area, Area::Unsorted);
    assert_eq!(stopped.capture.waveform_channels, 1);
    assert!(!stopped.capture.waveform_peaks_20hz.is_empty());
    assert_eq!(
        stopped
            .capture
            .suggested_destination
            .as_ref()
            .map(|d| d.area),
        Some(Area::Journal)
    );
}

#[test]
fn opus_track_writer_flushes_crash_safe_200ms_pages_before_finalize() {
    let dir = TempDir::new().unwrap();
    let opus_path = dir.path().join("crash_safe_live.opus");
    let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x1234_5678).unwrap();

    // Feed 300 ms (`14,400` frames @ 48 kHz > 200 ms page flush threshold) WITHOUT calling finalize()
    let frames_300ms = (LIVE_CAPTURE_SAMPLE_RATE_HZ as usize * 300) / 1_000;
    let mic: Vec<f32> = (0..frames_300ms)
        .map(|i| ((i as f32 / 48_000.0) * 2.0 * std::f32::consts::PI * 440.0).sin() * 0.5)
        .collect();
    // Simulate silent app stream (empty slice -> padded with sample-accurate 0.0 silence)
    writer.write_dual_48k(&mic, &[]).unwrap();

    // Even before finalize(), OggHead + OpusTags + first 200 ms audio page MUST already be on disk!
    let partial_bytes = fs::read(&opus_path).unwrap();
    let ogg_page_count = partial_bytes.windows(4).filter(|w| *w == b"OggS").count();
    assert!(
        ogg_page_count >= 3,
        "expected >= 3 flushed Ogg pages on disk before finalize(), found {ogg_page_count}"
    );

    let finalized = writer.finalize().unwrap();
    assert_eq!(finalized.duration_ms, 300);
}

#[tokio::test]
async fn linux_pipewire_capture_source_degrades_gracefully_in_headless_vm_without_daemon() {
    let adapter = LinuxPipewireCaptureSource::with_runtime_env(
        Some("pipewire-nonexistent-ci-0"),
        Some("/nonexistent/vh-headless-pw-runtime"),
    );
    assert!(!adapter.has_live_daemon_socket());

    let t0 = Instant::now();
    let streams = adapter.list_streams().await.unwrap();
    assert!(
        t0.elapsed() < Duration::from_millis(50),
        "headless list_streams() took {:?}",
        t0.elapsed()
    );
    assert!(streams.is_empty());

    let err = adapter
        .start_session(CaptureSessionConfig {
            session_id: "headless-sess".into(),
            capture_kind: CaptureKind::CaptureSingle,
            mic_device_id: None,
            selected_stream_node_ids: vec![],
            output_dir: PathBuf::from("/tmp/vh-headless-test"),
            sample_rate_hz: LIVE_CAPTURE_SAMPLE_RATE_HZ,
        })
        .await
        .expect_err("expected clean error when no PipeWire daemon socket exists");
    assert!(err.to_string().contains("PipeWire daemon socket"));

    // Also verify prioritize_detected_streams handles empty vectors cleanly
    assert!(prioritize_detected_streams(vec![]).is_empty());
}

#[test]
fn drain_capture_rings_preserves_initial_mic_samples_and_drains_app_only_frames() {
    use vh_core::capture::{spsc_ring_pair, OPUS_FRAME_SAMPLES_48K};
    use vh_core::pipewire_linux::drain_capture_rings;

    let dir = TempDir::new().unwrap();
    let opus_path = dir.path().join("dual_ring_drain.opus");
    let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x7777_8888).unwrap();

    let (mut mic_prod, mut mic_cons, _) = spsc_ring_pair(96_000);
    let (mut app_prod, app_cons, _) = spsc_ring_pair(96_000);
    let mut app_cons_opt = Some(app_cons);
    let mut mic_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];
    let mut app_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES_48K * 4];

    // Phase 1: 100 ms of Mic audio arrives before App emits any frames
    let frames_100ms = 4_800_usize;
    let mic_intro: Vec<f32> = (0..frames_100ms)
        .map(|i| ((i as f32 / 48_000.0) * 2.0 * std::f32::consts::PI * 330.0).sin() * 0.5)
        .collect();
    assert_eq!(mic_prod.push_rt(None, &mic_intro), frames_100ms);
    drain_capture_rings(
        &mut mic_cons,
        &mut app_cons_opt,
        &mut mic_buf,
        &mut app_buf,
        &mut writer,
        true,
    )
    .unwrap();
    assert_eq!(mic_cons.available(), 0);

    // Phase 2: 200 ms of App-only audio arrives while Mic is suspended (0 frames)
    let frames_200ms = 9_600_usize;
    let app_only: Vec<f32> = (0..frames_200ms)
        .map(|i| ((i as f32 / 48_000.0) * 2.0 * std::f32::consts::PI * 660.0).sin() * 0.45)
        .collect();
    assert_eq!(app_prod.push_rt(None, &app_only), frames_200ms);
    drain_capture_rings(
        &mut mic_cons,
        &mut app_cons_opt,
        &mut mic_buf,
        &mut app_buf,
        &mut writer,
        true,
    )
    .unwrap();
    assert_eq!(
        app_cons_opt.as_ref().unwrap().available(),
        0,
        "App SPSC ring must drain completely even when Mic produces 0 frames"
    );

    let finalized = writer.finalize().unwrap();
    assert_eq!(
        finalized.total_frames,
        (frames_100ms + frames_200ms) as u64,
        "No initial Mic samples may be dropped and all App-only frames must be written"
    );
    assert_eq!(finalized.duration_ms, 300);
}

#[tokio::test]
async fn stop_recording_session_propagates_workspace_transcription_selection_and_vocab_hints() {
    use async_trait::async_trait;
    use std::sync::Mutex;
    use vh_core::memory::UpsertHarnessVocabInput;
    use vh_core::models::{NewBlockInput, NewSpeakerInput};
    use vh_core::traits::{TranscriptionBackend, TranscriptionOutput, TranscriptionRequest};
    use vh_core::transcription::{
        CloudSttProvider, JobProcessOutcome, LocalComputeTarget, TranscriptionBackendMode,
        TranscriptionTargetSelection,
    };

    struct RecordingBackend {
        captured: Mutex<Vec<TranscriptionRequest>>,
    }

    #[async_trait]
    impl TranscriptionBackend for RecordingBackend {
        fn backend_id(&self) -> &str {
            "recording-test-backend"
        }

        async fn transcribe(
            &self,
            req: TranscriptionRequest,
        ) -> vh_core::error::VhResult<TranscriptionOutput> {
            self.captured.lock().unwrap().push(req);
            Ok(TranscriptionOutput {
                model_label: "cohere-transcribe-2.0-nano · Q8_0 (Vulkan)".into(),
                rtf_x: 44.0,
                peak_rss_mib: 510,
                speakers: vec![NewSpeakerInput {
                    slot_id: "you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(1_000),
                }],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 1_000,
                    speaker_slot_id: Some("you".into()),
                    text: "Verified Rashin and Ryoku.".into(),
                }],
            })
        }
    }

    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let fixture = Arc::new(FixtureAudioCaptureSource::new());
    let backend = Arc::new(RecordingBackend {
        captured: Mutex::new(Vec::new()),
    });
    let svc = VhService::open(&db_path, dir.path().join("config"))
        .unwrap()
        .with_capture_source(fixture);
    svc.set_custom_transcription_backend(Some(backend.clone()))
        .unwrap();

    let now = fixed_now();
    let ws = svc.create_workspace("Custom Engine Workspace", now).unwrap();

    svc.set_workspace_transcription_selection(
        &ws.id,
        TranscriptionTargetSelection {
            backend_mode: TranscriptionBackendMode::LocalGguf,
            local_model_id: "cohere-transcribe-2.0-nano".into(),
            compute_target: LocalComputeTarget::Vulkan,
            cloud_provider: CloudSttProvider::GroqWhisper,
            cloud_model: "whisper-large-v3-turbo".into(),
            language_hint: Some("en".into()),
        },
    )
    .unwrap();

    svc.upsert_harness_vocab(
        UpsertHarnessVocabInput {
            id: None,
            workspace_id: ws.id.clone(),
            wrong_variant: "rashin".into(),
            canonical_term: "Rashin".into(),
            status: None,
        },
        now,
    )
    .unwrap();

    svc.start_recording_session(
        StartRecordingRequest {
            workspace_id: ws.id.clone(),
            title: Some("Engine Handoff Session".into()),
            capture_kind: Some(CaptureKind::CaptureSingle),
            selected_stream_node_ids: Some(vec![]),
            mic_device_id: None,
            target_area: None,
            target_sub_area: None,
            lock_rule_destination: Some(false),
            prepared_capture_id: None,
        },
        now,
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let stopped = svc.stop_recording_session(now).await.unwrap();

    let outcome = svc.process_next_transcription_job(now).await.unwrap();
    match outcome {
        JobProcessOutcome::Processed { capture, .. } => {
            assert_eq!(capture.id, stopped.capture.id);
            assert_eq!(capture.blocks[0].text, "Verified Rashin and Ryoku.");
        }
        other => panic!("expected Processed outcome, got {other:?}"),
    }

    let calls = backend.captured.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].model_id, "cohere-transcribe-2.0-nano");
    assert!(!calls[0].prefer_cpu_only);
    assert_eq!(calls[0].language_hint.as_deref(), Some("en"));
    assert!(calls[0].vocabulary_hints.iter().any(|h| h == "Rashin"));
}
