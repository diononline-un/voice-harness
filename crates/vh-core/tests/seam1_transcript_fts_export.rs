use chrono::{TimeZone, Utc};
use rusqlite::Connection;
use serde_json::Value;
use std::fs;
use std::path::Path;
use tempfile::TempDir;
use vh_core::export::{ExportedCaptureFiles, WorkspaceExportReport};
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput, WordAnchor,
};
use vh_core::search::SearchEntityKind;
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

#[test]
fn inline_block_edit_preserves_timestamps_and_interpolates_words_json_monotonically() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("archive.db");
    let svc = VhService::open(&db_path, dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Engineering", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Timestamp Stability Check".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Shure MV7".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 50_000,
                waveform_peaks_20hz: vec![20, 50, 75],
                tags: vec!["timestamps".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 12_500,
                    end_ms: 32_500,
                    speaker_slot_id: None,
                    text: "Initial raw transcription phrase".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let block_id = cap.blocks[0].id.clone();
    assert_eq!(cap.blocks[0].words.len(), 4);
    assert_eq!(cap.blocks[0].words.first().unwrap().start_ms, 12_500);
    assert_eq!(cap.blocks[0].words.last().unwrap().end_ms, 32_500);

    // Edit text with words of distinctly different character lengths:
    // "go" (2 chars), "architecture" (12 chars), "test" (4 chars), "ok" (2 chars) => total 20 chars over 20_000 ms
    let edited = svc
        .update_transcript_block_text(&block_id, "go architecture test ok")
        .unwrap();

    // Block outer timestamps MUST remain strictly unchanged
    assert_eq!(edited.start_ms, 12_500);
    assert_eq!(edited.end_ms, 32_500);
    assert_eq!(edited.text, "go architecture test ok");
    assert_eq!(edited.words.len(), 4);

    // Verify monotonic character-weighted interpolation across [12_500, 32_500]
    assert_eq!(edited.words[0].text, "go");
    assert_eq!(edited.words[0].start_ms, 12_500);
    assert_eq!(edited.words[0].end_ms, 14_500); // 2/20 * 20_000 = 2_000 ms

    assert_eq!(edited.words[1].text, "architecture");
    assert_eq!(edited.words[1].start_ms, 14_500);
    assert_eq!(edited.words[1].end_ms, 26_500); // +12/20 * 20_000 = 12_000 ms

    assert_eq!(edited.words[2].text, "test");
    assert_eq!(edited.words[2].start_ms, 26_500);
    assert_eq!(edited.words[2].end_ms, 30_500); // +4/20 * 20_000 = 4_000 ms

    assert_eq!(edited.words[3].text, "ok");
    assert_eq!(edited.words[3].start_ms, 30_500);
    assert_eq!(edited.words[3].end_ms, 32_500); // exact outer end_ms

    for pair in edited.words.windows(2) {
        assert!(pair[0].start_ms <= pair[0].end_ms);
        assert!(pair[0].end_ms <= pair[1].start_ms);
    }

    // Verify words_json persisted directly in SQLite as [{ text, startMs, endMs }]
    let conn = Connection::open(&db_path).unwrap();
    let raw_words_json: String = conn
        .query_row(
            "SELECT words_json FROM transcript_blocks WHERE id = ?1",
            [&block_id],
            |r| r.get(0),
        )
        .unwrap();
    let parsed: Vec<WordAnchor> = serde_json::from_str(&raw_words_json).unwrap();
    assert_eq!(parsed, edited.words);
    assert!(raw_words_json.contains("\"startMs\""));
    assert!(raw_words_json.contains("\"endMs\""));
}

#[test]
fn proportional_split_snaps_to_word_boundaries_and_adjacent_merge_preserves_outer_bounds_and_editor_notes() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Engineering", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Split and Merge Session".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "cohere-transcribe-2.0".into(),
                duration_ms: 100_000,
                waveform_peaks_20hz: vec![30, 60, 80],
                tags: vec![],
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-lea".into(),
                    name: "Lea Weber".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: None,
                }],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 10_000,
                        end_ms: 50_000,
                        speaker_slot_id: Some("spk-lea".into()),
                        text: "Passive PipeWire tees keep desktop playback untouched".into(),
                    },
                    NewBlockInput {
                        start_ms: 50_000,
                        end_ms: 90_000,
                        speaker_slot_id: Some("spk-lea".into()),
                        text: "Trailing block stays sequenced cleanly".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let first_id = cap.blocks[0].id.clone();
    let trailing_id = cap.blocks[1].id.clone();
    let lea_id = cap.speakers[0].id.clone();

    // Seed explicit ASR word anchors with a distinct word boundary at 27_400 ms before "keep"
    let asr_words = vec![
        WordAnchor { text: "Passive".into(), start_ms: 10_000, end_ms: 14_200 },
        WordAnchor { text: "PipeWire".into(), start_ms: 14_200, end_ms: 21_000 },
        WordAnchor { text: "tees".into(), start_ms: 21_000, end_ms: 26_900 },
        WordAnchor { text: "keep".into(), start_ms: 27_400, end_ms: 31_000 },
        WordAnchor { text: "desktop".into(), start_ms: 31_000, end_ms: 38_500 },
        WordAnchor { text: "playback".into(), start_ms: 38_500, end_ms: 44_000 },
        WordAnchor { text: "untouched".into(), start_ms: 44_000, end_ms: 50_000 },
    ];
    svc.set_transcript_block_words(&first_id, &asr_words).unwrap();

    // Attach an Editor Note before splitting
    svc.upsert_editor_note(&first_id, "Highlight passive link-factory tee in ADR-0001")
        .unwrap();

    // Split right after "Passive PipeWire tees " (offset 22)
    let split_offset = "Passive PipeWire tees ".chars().count();
    let split_res = svc.split_transcript_block(&first_id, split_offset).unwrap();

    assert_eq!(split_res.first.text, "Passive PipeWire tees");
    assert_eq!(split_res.second.text, "keep desktop playback untouched");
    // Outer bounds [10_000, 50_000] preserved, mid_ms snapped to exact ASR word boundary 27_400
    assert_eq!(split_res.first.start_ms, 10_000);
    assert_eq!(split_res.first.end_ms, 27_400);
    assert_eq!(split_res.second.start_ms, 27_400);
    assert_eq!(split_res.second.end_ms, 50_000);
    // Speaker attribution preserved on both blocks
    assert_eq!(split_res.first.speaker_id.as_deref(), Some(lea_id.as_str()));
    assert_eq!(split_res.second.speaker_id.as_deref(), Some(lea_id.as_str()));
    // Editor Note preserved cleanly on first block
    assert_eq!(
        split_res.first.editor_note.as_deref(),
        Some("Highlight passive link-factory tee in ADR-0001")
    );
    assert_eq!(split_res.second.editor_note, None);

    // Check sequence ordering across all 3 blocks
    let after_split = svc.get_capture_detail(&cap.id, now).unwrap();
    assert_eq!(after_split.blocks.len(), 3);
    assert_eq!(after_split.blocks[0].seq, 0);
    assert_eq!(after_split.blocks[1].seq, 1);
    assert_eq!(after_split.blocks[2].seq, 2);
    assert_eq!(after_split.blocks[2].id, trailing_id);

    // Attach a second Editor Note to the second half, then merge them back together
    svc.upsert_editor_note(
        &split_res.second.id,
        "Verify zero sink hijack during live Discord call",
    )
    .unwrap();

    let merged = svc
        .merge_transcript_blocks(&split_res.first.id, &split_res.second.id)
        .unwrap();
    assert_eq!(merged.start_ms, 10_000);
    assert_eq!(merged.end_ms, 50_000);
    assert_eq!(
        merged.text,
        "Passive PipeWire tees keep desktop playback untouched"
    );
    assert_eq!(merged.words.len(), 7);
    assert_eq!(
        merged.editor_note.as_deref(),
        Some("Highlight passive link-factory tee in ADR-0001\nVerify zero sink hijack during live Discord call")
    );

    let after_merge = svc.get_capture_detail(&cap.id, now).unwrap();
    assert_eq!(after_merge.blocks.len(), 2);
    assert_eq!(after_merge.blocks[0].seq, 0);
    assert_eq!(after_merge.blocks[1].seq, 1);
    assert_eq!(after_merge.blocks[1].id, trailing_id);
}

#[test]
fn speaker_rename_and_speaker_merge_update_all_blocks_fts_and_recompute_talk_time_shares() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Meetings Archive", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Diarization Cleanup Call".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Discord + Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 100_000,
                waveform_peaks_20hz: vec![25, 55, 70],
                tags: vec![],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "you".into(),
                        name: "You (Mic)".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: None,
                    },
                    NewSpeakerInput {
                        slot_id: "spk-a".into(),
                        name: "Speaker 1".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: None,
                    },
                    NewSpeakerInput {
                        slot_id: "spk-b".into(),
                        name: "Speaker 2".into(),
                        is_self: false,
                        color_var: "--spk-3".into(),
                        talk_ms: None,
                    },
                ],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 25_000, // 25%
                        speaker_slot_id: Some("you".into()),
                        text: "Opening agenda items.".into(),
                    },
                    NewBlockInput {
                        start_ms: 25_000,
                        end_ms: 55_000, // 30%
                        speaker_slot_id: Some("spk-a".into()),
                        text: "First remote turn before reconnect.".into(),
                    },
                    NewBlockInput {
                        start_ms: 55_000,
                        end_ms: 100_000, // 45%
                        speaker_slot_id: Some("spk-b".into()),
                        text: "Second remote turn after headset reconnect.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let spk_you = cap.speakers.iter().find(|s| s.slot_id == "you").unwrap().clone();
    let spk_a = cap.speakers.iter().find(|s| s.slot_id == "spk-a").unwrap().clone();
    let spk_b = cap.speakers.iter().find(|s| s.slot_id == "spk-b").unwrap().clone();
    assert_eq!(spk_you.share_pct, 25);
    assert_eq!(spk_a.share_pct, 30);
    assert_eq!(spk_b.share_pct, 45);

    // 1. Rename Speaker 1 -> "Nora Lindqvist"
    let renamed = svc
        .rename_speaker(&cap.id, &spk_a.id, "Nora Lindqvist")
        .unwrap();
    let nora = renamed.speakers.iter().find(|s| s.id == spk_a.id).unwrap();
    assert_eq!(nora.name, "Nora Lindqvist");

    // FTS5 reflects renamed speaker immediately
    let speaker_hits = svc.search_workspace(&ws.id, "Lindqvist", 10).unwrap();
    assert!(
        speaker_hits
            .iter()
            .any(|h| h.capture_id == cap.id && h.entity_kind == SearchEntityKind::Speaker),
        "Expected FTS5 speaker hit for renamed speaker 'Nora Lindqvist'"
    );

    // 2. Merge Speaker 2 (45%) into Nora Lindqvist (30%) => Nora becomes 75% (75_000 ms), You stays 25% (25_000 ms)
    let merged = svc
        .merge_speakers(&cap.id, &spk_b.id, &spk_a.id)
        .unwrap();
    assert_eq!(merged.speakers.len(), 2);
    assert!(!merged.speakers.iter().any(|s| s.id == spk_b.id));

    let you_after = merged.speakers.iter().find(|s| s.id == spk_you.id).unwrap();
    let nora_after = merged.speakers.iter().find(|s| s.id == spk_a.id).unwrap();
    assert_eq!(you_after.talk_ms, 25_000);
    assert_eq!(you_after.share_pct, 25);
    assert_eq!(nora_after.talk_ms, 75_000);
    assert_eq!(nora_after.share_pct, 75);

    // Both remote blocks are now attributed to Nora Lindqvist
    assert_eq!(merged.blocks[1].speaker_id.as_deref(), Some(spk_a.id.as_str()));
    assert_eq!(merged.blocks[2].speaker_id.as_deref(), Some(spk_a.id.as_str()));
}

#[test]
fn editor_note_crud_and_fts5_search_across_all_six_facets_with_exact_jump_ms() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    svc.ensure_builtin_profiles(now).unwrap();
    let ws = svc.create_workspace("Search Facets", now).unwrap();

    let cap1 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Zephyr Kernel Audio Latency Audit".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("Kernel".into()),
                pinned: true,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "PipeWire".into(),
                asr_model: "cohere-transcribe-2.0".into(),
                duration_ms: 180_000,
                waveform_peaks_20hz: vec![40, 70, 90],
                tags: vec!["#chronosync".into()],
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-k".into(),
                    name: "Katarina Voss".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: None,
                }],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 14_000,
                        end_ms: 62_000,
                        speaker_slot_id: Some("spk-k".into()),
                        text: "Baseline ringbuffer jitter stayed below four hundred microseconds.".into(),
                    },
                    NewBlockInput {
                        start_ms: 83_500,
                        end_ms: 140_000,
                        speaker_slot_id: Some("spk-k".into()),
                        text: "Lockfree ringbuffer eliminated priority inversion spikes.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Attach Editor Note to second block (start_ms = 83_500)
    let second_block_id = cap1.blocks[1].id.clone();
    let noted = svc
        .upsert_editor_note(
            &second_block_id,
            "Cross-check lockfree invariant with quartzitic memory barrier proof",
        )
        .unwrap();
    assert_eq!(
        noted.editor_note.as_deref(),
        Some("Cross-check lockfree invariant with quartzitic memory barrier proof")
    );
    // Spoken Transcript text MUST remain completely unmodified
    assert_eq!(
        noted.text,
        "Lockfree ringbuffer eliminated priority inversion spikes."
    );

    // Run a Polish Profile to create a persisted Polish Output on a second Capture
    let cap2 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Evening Monologue on Local Archives".into(),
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
                duration_ms: 60_000,
                waveform_peaks_20hz: vec![20, 40],
                tags: vec!["soliloquy".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 45_000,
                    speaker_slot_id: None,
                    text: "Heliotropic indexing keeps spoken ideas durable offline.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    svc.run_starter_polish(&cap2.id, "prof-journal-reflection", now)
        .unwrap();

    // Facet 1: Capture title -> entity_kind = Capture, jump_ms = 0
    let title_hits = svc.search_workspace(&ws.id, "Zephyr", 10).unwrap();
    assert_eq!(title_hits.len(), 1);
    assert_eq!(title_hits[0].capture_id, cap1.id);
    assert_eq!(title_hits[0].entity_kind, SearchEntityKind::Capture);
    assert_eq!(title_hits[0].start_ms, 0);
    assert_eq!(title_hits[0].jump_ms, 0);

    // Facet 2: #tag -> entity_kind = Tag, jump_ms = 0
    let tag_hits = svc.search_workspace(&ws.id, "#chronosync", 10).unwrap();
    assert_eq!(tag_hits.len(), 1);
    assert_eq!(tag_hits[0].capture_id, cap1.id);
    assert_eq!(tag_hits[0].entity_kind, SearchEntityKind::Tag);
    assert_eq!(tag_hits[0].jump_ms, 0);

    // Facet 3: Speaker name -> entity_kind = Speaker, jump_ms = first block start_ms (14_000)
    let spk_hits = svc.search_workspace(&ws.id, "Katarina Voss", 10).unwrap();
    assert_eq!(spk_hits.len(), 1);
    assert_eq!(spk_hits[0].capture_id, cap1.id);
    assert_eq!(spk_hits[0].entity_kind, SearchEntityKind::Speaker);
    assert_eq!(spk_hits[0].start_ms, 14_000);
    assert_eq!(spk_hits[0].jump_ms, 14_000);

    // Facet 4: Transcript block text -> entity_kind = Block, exact start_ms = 83_500
    let blk_hits = svc
        .search_workspace(&ws.id, "priority inversion", 10)
        .unwrap();
    assert_eq!(blk_hits.len(), 1);
    assert_eq!(blk_hits[0].capture_id, cap1.id);
    assert_eq!(blk_hits[0].entity_kind, SearchEntityKind::Block);
    assert_eq!(blk_hits[0].start_ms, 83_500);
    assert_eq!(blk_hits[0].jump_ms, 83_500);

    // Facet 5: Editor Note text -> entity_kind = EditorNote, exact start_ms = 83_500
    let note_hits = svc.search_workspace(&ws.id, "quartzitic", 10).unwrap();
    assert_eq!(note_hits.len(), 1);
    assert_eq!(note_hits[0].capture_id, cap1.id);
    assert_eq!(note_hits[0].entity_kind, SearchEntityKind::EditorNote);
    assert_eq!(note_hits[0].start_ms, 83_500);
    assert_eq!(note_hits[0].jump_ms, 83_500);

    // Facet 6: Polish Output markdown -> entity_kind = PolishOutput, jump_ms = 0
    let polish_hits = svc
        .search_workspace(&ws.id, "Journal Reflection", 10)
        .unwrap();
    assert!(polish_hits
        .iter()
        .any(|h| h.capture_id == cap2.id && h.entity_kind == SearchEntityKind::PolishOutput && h.jump_ms == 0));

    // Upserting whitespace-only Editor Note deletes it and removes it from FTS5
    let cleared = svc.upsert_editor_note(&second_block_id, "   ").unwrap();
    assert_eq!(cleared.editor_note, None);
    let deleted_note_hits = svc.search_workspace(&ws.id, "quartzitic", 10).unwrap();
    assert!(deleted_note_hits.is_empty());
}

#[test]
fn export_capture_and_export_workspace_write_markdown_meta_json_and_optional_opus_bundle() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    svc.ensure_builtin_profiles(now).unwrap();
    let ws = svc.create_workspace("Export Archive", now).unwrap();

    // Create a real dummy .opus file on disk to test audio bundling
    let media_dir = dir.path().join("media");
    fs::create_dir_all(&media_dir).unwrap();
    let opus_src_path = media_dir.join("session-recording.opus");
    let fake_opus_bytes = b"OggS\x00\x02OpusHead\x01\x02\x38\x01\x80\xbb\x00\x00";
    fs::write(&opus_src_path, fake_opus_bytes).unwrap();

    let cap1 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "PipeWire Routing Review".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: Some("E1".into()),
                pinned: true,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: Some(opus_src_path.to_string_lossy().into_owned()),
                source_label: "Brave + Mic (.opus)".into(),
                asr_model: "cohere-transcribe-2.0".into(),
                duration_ms: 90_000,
                waveform_peaks_20hz: vec![35, 65, 85],
                tags: vec!["pipewire".into(), "adr".into()],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "you".into(),
                        name: "You (Mic)".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: None,
                    },
                    NewSpeakerInput {
                        slot_id: "lea".into(),
                        name: "Lea Weber".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: None,
                    },
                ],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 36_000,
                        speaker_slot_id: Some("you".into()),
                        text: "Let us document passive PipeWire tees.".into(),
                    },
                    NewBlockInput {
                        start_ms: 36_000,
                        end_ms: 90_000,
                        speaker_slot_id: Some("lea".into()),
                        text: "Agreed, null-audio-sink avoids desktop sink hijack.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    svc.upsert_editor_note(
        &cap1.blocks[1].id,
        "Cite node.passive = true in export summary",
    )
    .unwrap();
    svc.run_starter_polish(&cap1.id, "prof-meeting-distill", now)
        .unwrap();

    let _cap2 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Quiet Journal Reflection".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Journal),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Removed,
                media_path: None,
                source_label: "Shure MV7".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 45_000,
                waveform_peaks_20hz: vec![20, 45],
                tags: vec!["journal".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 45_000,
                    speaker_slot_id: None,
                    text: "Spoken Transcript survives media cleanup intact.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // 1. Single Capture export WITHOUT audio
    let single_no_audio_dir = dir.path().join("export-single-no-audio");
    let exp_no_audio: ExportedCaptureFiles = svc
        .export_capture(&cap1.id, &single_no_audio_dir, false)
        .unwrap();
    assert!(exp_no_audio.audio_path.is_none());
    assert!(Path::new(&exp_no_audio.markdown_path).is_file());
    assert!(Path::new(&exp_no_audio.meta_json_path).is_file());

    let md_content = fs::read_to_string(&exp_no_audio.markdown_path).unwrap();
    assert!(md_content.contains("# PipeWire Routing Review"));
    assert!(md_content.contains("#pipewire"));
    assert!(md_content.contains("#adr"));
    assert!(md_content.contains("Lea Weber"));
    assert!(md_content.contains("60%"));
    assert!(md_content.contains("null-audio-sink avoids desktop sink hijack."));
    assert!(md_content.contains("> **Editor Note:** Cite node.passive = true in export summary"));
    assert!(md_content.contains("## Polish Outputs"));
    assert!(md_content.contains("Meeting Distill & Tasks"));

    let meta_json: Value =
        serde_json::from_str(&fs::read_to_string(&exp_no_audio.meta_json_path).unwrap()).unwrap();
    assert_eq!(meta_json["id"], cap1.id);
    assert_eq!(meta_json["captureKind"], "Capture-Meeting");
    assert_eq!(meta_json["blocks"].as_array().unwrap().len(), 2);

    // 2. Single Capture export WITH audio (include_audio = true)
    let single_with_audio_dir = dir.path().join("export-single-with-audio");
    let exp_with_audio = svc
        .export_capture(&cap1.id, &single_with_audio_dir, true)
        .unwrap();
    let copied_audio_path = exp_with_audio
        .audio_path
        .as_ref()
        .expect("Expected bundled .opus path when include_audio = true");
    assert!(copied_audio_path.ends_with(".opus"));
    assert_eq!(fs::read(copied_audio_path).unwrap(), fake_opus_bytes);

    // 3. Full Workspace export WITH audio (include_audio = true) and without audio (include_audio = false)
    let ws_dir_with_audio = dir.path().join("export-ws-audio");
    let ws_report: WorkspaceExportReport = svc
        .export_workspace(&ws.id, &ws_dir_with_audio, true)
        .unwrap();
    assert_eq!(ws_report.captures.len(), 2);
    assert!(Path::new(&ws_report.workspace_index_path).is_file());
    assert!(ws_report.workspace_index_path.ends_with("workspace.json"));

    let ws_index: Value =
        serde_json::from_str(&fs::read_to_string(&ws_report.workspace_index_path).unwrap())
            .unwrap();
    assert_eq!(ws_index["workspaceId"], ws.id);
    assert_eq!(ws_index["captures"].as_array().unwrap().len(), 2);

    // Capture 1 bundled its .opus file; Capture 2 (Removed media) exported Markdown + JSON cleanly without audio
    let c1_entry = ws_report
        .captures
        .iter()
        .find(|c| c.capture_id == cap1.id)
        .unwrap();
    assert!(c1_entry.audio_path.is_some());
    assert!(Path::new(c1_entry.audio_path.as_ref().unwrap()).is_file());

    let ws_dir_no_audio = dir.path().join("export-ws-text-only");
    let ws_text_report = svc
        .export_workspace(&ws.id, &ws_dir_no_audio, false)
        .unwrap();
    assert_eq!(ws_text_report.captures.len(), 2);
    assert!(ws_text_report.captures.iter().all(|c| c.audio_path.is_none()));
}

#[test]
fn mid_word_proportional_split_and_fts5_synchronization_across_renames_and_deletions() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Lifecycle Sync", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Initial Alpha Heading".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 40_000,
                waveform_peaks_20hz: vec![25, 50],
                tags: vec!["ephemeraltag".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 10_000,
                    end_ms: 30_000,
                    speaker_slot_id: None,
                    text: "abcdefghij".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Split mid-word at char offset 3 ("abc" = 3 chars, "defghij" = 7 chars => 30% of 20_000 = +6_000 => 16_000 ms)
    let split = svc
        .split_transcript_block(&cap.blocks[0].id, 3)
        .unwrap();
    assert_eq!(split.first.text, "abc");
    assert_eq!(split.first.start_ms, 10_000);
    assert_eq!(split.first.end_ms, 16_000);
    assert_eq!(split.second.text, "defghij");
    assert_eq!(split.second.start_ms, 16_000);
    assert_eq!(split.second.end_ms, 30_000);

    // Rename Capture title and detach tag -> FTS5 drops old tokens and indexes new title
    svc.update_capture_title(&cap.id, "Renamed Omega Heading")
        .unwrap();
    svc.detach_tag(&cap.id, "ephemeraltag").unwrap();

    assert!(svc.search_workspace(&ws.id, "Alpha", 10).unwrap().is_empty());
    assert!(svc
        .search_workspace(&ws.id, "#ephemeraltag", 10)
        .unwrap()
        .is_empty());
    let omega_hits = svc.search_workspace(&ws.id, "Omega", 10).unwrap();
    assert_eq!(omega_hits.len(), 1);
    assert_eq!(omega_hits[0].entity_kind, SearchEntityKind::Capture);

    // Delete Capture -> all FTS5 rows for this Capture are removed
    svc.delete_capture(&cap.id).unwrap();
    assert!(svc.search_workspace(&ws.id, "Omega", 10).unwrap().is_empty());
    assert!(svc.search_workspace(&ws.id, "defghij", 10).unwrap().is_empty());
}
