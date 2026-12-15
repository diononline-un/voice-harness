use chrono::{Duration, TimeZone, Utc};
use rusqlite::Connection;
use std::fs;
use std::sync::mpsc;
use std::time::Duration as StdDuration;
use tempfile::TempDir;
use vh_core::models::{
    AccentKey, Area, CaptureFilter, CaptureKind, DateGroup, MediaStorageKind, MediaType,
    NewBlockInput, NewCaptureInput, NewSpeakerInput, SuggestedDestination, ThemeKey,
    UpdateAppearanceInput,
};
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

#[test]
fn schema_initializes_wal_and_all_spec8_tables_plus_fts5() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");

    let _svc = VhService::open(&db_path, &config_dir).unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");

    let expected_tables = [
        "workspaces",
        "captures",
        "tags",
        "capture_tags",
        "speakers",
        "transcript_blocks",
        "editor_notes",
        "polish_profiles",
        "polish_outputs",
        "tasks",
        "source_rules",
        "harness_vocab",
        "workspace_context_sources",
        "calendar_sources",
        "calendar_cache",
        "area_retention_policies",
        "app_settings",
        "jobs",
        "archive_fts",
    ];

    for table in expected_tables {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = ?1",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "Expected table '{table}' to exist in schema");
    }
}

#[test]
fn workspace_crud_switching_and_isolation() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("config");
    let now = fixed_now();

    let svc = VhService::open(&db_path, &config_dir).unwrap();
    let ws_work = svc.create_workspace("Work Engineering", now).unwrap();
    let ws_studio = svc.create_workspace("Personal Studio", now).unwrap();

    svc.set_active_workspace(&ws_studio.id).unwrap();
    assert_eq!(svc.get_active_workspace_id().unwrap(), Some(ws_studio.id.clone()));

    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_work.id.clone(),
            title: "Work Architecture Sync".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Meetings),
            sub_area: Some("Work".into()),
            folder: Some("E1".into()),
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "PipeWire".into(),
            asr_model: "parakeet-ultra-Q8_0".into(),
            duration_ms: 120_000,
            waveform_peaks_20hz: vec![25, 60, 80],
            tags: vec!["architecture".into()],
            speakers: vec![],
            blocks: vec![],
            suggested_destination: None,
            recorded_at: Some(now.to_rfc3339()),
        },
        now,
    )
    .unwrap();

    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_studio.id.clone(),
            title: "Evening Acoustic Idea".into(),
            capture_kind: CaptureKind::CaptureSingle,
            area: Some(Area::Journal),
            sub_area: None,
            folder: None,
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Mic".into(),
            asr_model: "parakeet-ultra-Q8_0".into(),
            duration_ms: 45_000,
            waveform_peaks_20hz: vec![15, 40, 50],
            tags: vec!["acoustic".into()],
            speakers: vec![],
            blocks: vec![],
            suggested_destination: None,
            recorded_at: Some(now.to_rfc3339()),
        },
        now,
    )
    .unwrap();

    let work_list = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws_work.id.clone(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(work_list.len(), 1);
    assert_eq!(work_list[0].title, "Work Architecture Sync");

    let studio_list = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws_studio.id.clone(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(studio_list.len(), 1);
    assert_eq!(studio_list[0].title, "Evening Acoustic Idea");

    // Reopen service and verify active_workspace_id persisted
    drop(svc);
    let reopened = VhService::open(&db_path, &config_dir).unwrap();
    assert_eq!(reopened.get_active_workspace_id().unwrap(), Some(ws_studio.id));
    assert_eq!(reopened.list_workspaces().unwrap().len(), 2);
}

#[test]
fn capture_organization_areas_subareas_single_folder_tags_pinned_and_history_groups() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Main Archive", now).unwrap();

    // 1. Default omitted area lands in Unsorted
    let unsorted = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Quick Discord Note".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: None,
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Discord".into(),
                asr_model: "cohere-transcribe-2.0-nano".into(),
                duration_ms: 90_000,
                waveform_peaks_20hz: vec![20, 50, 70],
                tags: vec!["#Discord".into(), "ipc".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 8_000,
                    speaker_slot_id: None,
                    text: "Passing memmap scratch files avoids huge stdin pipes.".into(),
                }],
                suggested_destination: Some(SuggestedDestination {
                    area: Area::Meetings,
                    sub_area: Some("Work".into()),
                    rule: "Discord -> Meetings / Work".into(),
                }),
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    assert_eq!(unsorted.area, Area::Unsorted);
    assert_eq!(unsorted.tags, vec!["discord", "ipc"]);

    // 2. Reject invalid Meetings sub-area
    let bad_sub = svc.update_capture_organization(
        &unsorted.id,
        Area::Meetings,
        Some("InvalidSubArea".into()),
        None,
    );
    assert!(bad_sub.is_err(), "Meetings only allows Work, Professional, or Private");

    // 3. Move to Meetings / Work and assign single folder, then replace folder (single-folder invariant)
    let moved = svc
        .update_capture_organization(
            &unsorted.id,
            Area::Meetings,
            Some("Work".into()),
            Some("Folder Alpha".into()),
        )
        .unwrap();
    assert_eq!(moved.area, Area::Meetings);
    assert_eq!(moved.sub_area.as_deref(), Some("Work"));
    assert_eq!(moved.folder.as_deref(), Some("Folder Alpha"));

    let folder_replaced = svc
        .update_capture_organization(
            &unsorted.id,
            Area::Meetings,
            Some("Professional".into()),
            Some("Folder Beta".into()),
        )
        .unwrap();
    assert_eq!(folder_replaced.sub_area.as_deref(), Some("Professional"));
    assert_eq!(folder_replaced.folder.as_deref(), Some("Folder Beta"));

    // 4. Multi-#tag attach / detach & cross-Area filtering
    let after_tag = svc.attach_tag(&unsorted.id, "#Wayland").unwrap();
    assert!(after_tag.contains(&"wayland".to_string()));
    let after_detach = svc.detach_tag(&unsorted.id, "discord").unwrap();
    assert!(!after_detach.contains(&"discord".to_string()));

    // 5. Create items across Yesterday, This Week, Older + Pinned
    let make_dated = |title: &str, area: Area, sub: Option<&str>, offset_days: i64, pinned: bool, tag: &str| {
        let ts = (now - Duration::days(offset_days)).to_rfc3339();
        svc.create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: title.into(),
                capture_kind: area.default_capture_kind(),
                area: Some(area),
                sub_area: sub.map(String::from),
                folder: None,
                pinned,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 60_000,
                waveform_peaks_20hz: vec![30, 50],
                tags: vec![tag.into()],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: Some(ts),
            },
            now,
        )
        .unwrap()
    };

    let pinned_cap = make_dated("Pinned Reference Spec", Area::Meetings, Some("Work"), 12, true, "wayland");
    make_dated("Yesterday Reflection", Area::Journal, None, 1, false, "notes");
    make_dated("This Week Walkthrough", Area::Recordings, None, 4, false, "obs");
    make_dated("Older Sparring Call", Area::Conversations, None, 18, false, "wayland");

    // Tag filter across Areas
    let wayland_tagged = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("All".into()),
                tag: Some("wayland".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(wayland_tagged.len(), 3);

    // Meetings sub-area filter
    let meetings_work = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("Meetings".into()),
                sub_area: Some("Work".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(meetings_work.len(), 1);
    assert_eq!(meetings_work[0].id, pinned_cap.id);

    // Grouped archive view: Pinned strictly separated from chronological History (Today, Yesterday, This Week, Older)
    let grouped = svc
        .list_grouped_archive(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();

    assert_eq!(grouped.pinned.len(), 1);
    assert_eq!(grouped.pinned[0].title, "Pinned Reference Spec");
    assert_eq!(grouped.folders.len(), 1);
    assert_eq!(grouped.folders[0].name, "Folder Beta");

    let groups: Vec<DateGroup> = grouped.history_groups.iter().map(|g| g.group).collect();
    assert_eq!(
        groups,
        vec![
            DateGroup::Today,
            DateGroup::Yesterday,
            DateGroup::ThisWeek,
            DateGroup::Older,
        ]
    );

    // Unpinning moves item from Pinned into Older history
    svc.set_capture_pinned(&pinned_cap.id, false).unwrap();
    let grouped_after_unpin = svc
        .list_grouped_archive(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("All".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert!(grouped_after_unpin.pinned.is_empty());
    let older_group = grouped_after_unpin
        .history_groups
        .iter()
        .find(|g| g.group == DateGroup::Older)
        .unwrap();
    assert_eq!(older_group.captures.len(), 2);

    // FTS5 search hits transcript block text
    let fts_hits = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                bucket: Some("All".into()),
                search_query: Some("memmap".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(fts_hits[0].id, unsorted.id);
}

#[test]
fn capture_single_vs_capture_meeting_and_nondestructive_polish() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Audio Modes", now).unwrap();

    let single = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Journal Entry on Calm Tools".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Journal),
                sub_area: None,
                folder: None,
                pinned: true,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Shure MV7".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 60_000,
                waveform_peaks_20hz: vec![20, 40, 60, 45],
                tags: vec!["journal".into()],
                // Even if speaker metadata were accidentally supplied, Capture-Single omits speaker diarization & talk-time
                speakers: vec![],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 30_000,
                        speaker_slot_id: None,
                        text: "First calm monologue paragraph.".into(),
                    },
                    NewBlockInput {
                        start_ms: 30_000,
                        end_ms: 60_000,
                        speaker_slot_id: None,
                        text: "Second time-marked paragraph.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    assert_eq!(single.capture_kind, CaptureKind::CaptureSingle);
    assert!(single.speakers.is_empty());
    assert!(single.timeline_segments.is_empty());
    assert_eq!(single.blocks.len(), 2);

    let meeting = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "PipeWire Routing Review".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Brave + Mic".into(),
                asr_model: "cohere-transcribe-2.0".into(),
                duration_ms: 100_000,
                waveform_peaks_20hz: vec![30, 70, 85, 50],
                tags: vec!["pipewire".into()],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "you".into(),
                        name: "You (Mic)".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: None,
                    },
                    NewSpeakerInput {
                        slot_id: "spk-2".into(),
                        name: "Lea Weber".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: None,
                    },
                ],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 40_000,
                        speaker_slot_id: Some("you".into()),
                        text: "We need passive PipeWire tees.".into(),
                    },
                    NewBlockInput {
                        start_ms: 40_000,
                        end_ms: 100_000,
                        speaker_slot_id: Some("spk-2".into()),
                        text: "Agreed, null-audio-sink keeps desktop audio untouched.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    assert_eq!(meeting.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(meeting.speakers.len(), 2);
    let you = meeting.speakers.iter().find(|s| s.is_self).unwrap();
    let lea = meeting.speakers.iter().find(|s| !s.is_self).unwrap();
    assert_eq!(you.share_pct, 40);
    assert_eq!(lea.share_pct, 60);
    assert_eq!(meeting.timeline_segments.len(), 2);

    // Inline edit preserves block start_ms and end_ms
    let first_block_id = meeting.blocks[0].id.clone();
    let updated_block = svc
        .update_transcript_block_text(
            &first_block_id,
            "We need passive PipeWire link-factory tees.",
        )
        .unwrap();
    assert_eq!(updated_block.start_ms, 0);
    assert_eq!(updated_block.end_ms, 40_000);

    // Non-destructive Polish run creates sibling Polish Output without altering Transcript
    svc.ensure_builtin_profiles(now).unwrap();
    let profiles = svc.list_polish_profiles(Some(&ws.id)).unwrap();
    assert!(!profiles.is_empty());

    let out_v1 = svc
        .run_starter_polish(&meeting.id, &profiles[0].id, now)
        .unwrap();
    assert_eq!(out_v1.version_num, 1);
    let out_v2 = svc
        .run_starter_polish(&meeting.id, &profiles[0].id, now)
        .unwrap();
    assert_eq!(out_v2.version_num, 2);

    let reloaded = svc.get_capture_detail(&meeting.id, now).unwrap();
    assert_eq!(
        reloaded.blocks[0].text,
        "We need passive PipeWire link-factory tees."
    );
    assert_eq!(reloaded.polish_outputs.len(), 2);
}

#[test]
fn theme_service_persists_all_5_themes_3_accents_and_hot_reloads_theme_css() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let config_dir = dir.path().join("voice-harness-config");

    let svc = VhService::open(&db_path, &config_dir).unwrap();
    let initial = svc.get_appearance().unwrap();
    assert_eq!(initial.theme, ThemeKey::Carbon);
    assert_eq!(initial.accent, AccentKey::Copper);
    assert!((initial.tile_opacity - 0.76).abs() < 1e-6);
    assert_eq!(initial.glass_blur, 16);
    assert!(config_dir.join("theme.css").exists());

    // Cycle through all 5 themes and 3 accents
    for theme in [
        ThemeKey::Carbon,
        ThemeKey::SmokeGlass,
        ThemeKey::WhiteGlass,
        ThemeKey::Midnight,
        ThemeKey::Paper,
    ] {
        for accent in [AccentKey::Copper, AccentKey::Teal, AccentKey::Cobalt] {
            let updated = svc
                .update_appearance(UpdateAppearanceInput {
                    theme: Some(theme),
                    accent: Some(accent),
                    tile_opacity: Some(0.82),
                    glass_blur: Some(20),
                    custom_css: None,
                })
                .unwrap();
            assert_eq!(updated.theme, theme);
            assert_eq!(updated.accent, accent);
            assert!((updated.tile_opacity - 0.82).abs() < 1e-6);
            assert_eq!(updated.glass_blur, 20);
        }
    }

    // Watch theme.css for external disk edits and verify hot-reload callback fires
    let (tx, rx) = mpsc::channel::<String>();
    let _watcher = svc
        .watch_theme_css(move |new_css| {
            let _ = tx.send(new_css);
        })
        .unwrap();

    let external_override = ":root {\n  --tile-opacity: 0.64;\n  --glass-blur: 24px;\n}\n";
    fs::write(config_dir.join("theme.css"), external_override).unwrap();

    let received = rx
        .recv_timeout(StdDuration::from_secs(5))
        .expect("Expected notify file watcher to emit updated theme.css content");
    assert!(received.contains("--tile-opacity: 0.64;"));

    // Reopen service and confirm SQLite + theme.css persistence
    let reopened = VhService::open(&db_path, &config_dir).unwrap();
    let persisted = reopened.get_appearance().unwrap();
    assert_eq!(persisted.theme, ThemeKey::Paper);
    assert_eq!(persisted.accent, AccentKey::Cobalt);
    assert!(persisted.custom_css.contains("--tile-opacity: 0.64;"));
}

#[test]
fn workbench_bootstrap_seeds_idempotently_and_toggles_tasks() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();

    let boot = svc.get_workbench_bootstrap(now).unwrap();
    assert_eq!(boot.workspaces.len(), 2);
    assert_eq!(boot.workspaces[0].name, "Engineering");
    assert_eq!(boot.polish_profiles.len(), 4);
    assert!(!boot.archive.pinned.is_empty());
    assert!(!boot.archive.folders.is_empty());
    assert!(!boot.archive.history_groups.is_empty());
    assert!(boot.active_capture.is_some());
    assert!(!boot.workspace_open_tasks.is_empty());

    // Calling ensure_seeded again is idempotent
    assert!(!svc.ensure_seeded(now).unwrap());
    assert_eq!(svc.list_workspaces().unwrap().len(), 2);

    // Toggle first open task done -> disappears from workspace_open_tasks
    let first_task = &boot.workspace_open_tasks[0];
    let toggled = svc.toggle_task(&first_task.id, true).unwrap();
    assert!(toggled.done);
    let remaining_open = svc
        .list_workspace_open_tasks(&boot.active_workspace_id)
        .unwrap();
    assert_eq!(remaining_open.len(), boot.workspace_open_tasks.len() - 1);
}
