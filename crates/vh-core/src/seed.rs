use chrono::{DateTime, Duration, Utc};

use crate::error::VhResult;
use crate::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput, SuggestedDestination,
};
use crate::service::VhService;

pub fn seed_starter_archive(svc: &VhService, now: DateTime<Utc>) -> VhResult<bool> {
    svc.ensure_builtin_profiles(now)?;

    if !svc.list_workspaces()?.is_empty() {
        return Ok(false);
    }

    let ws_eng = svc.create_workspace("Engineering", now)?;
    let ws_studio = svc.create_workspace("Personal Studio", now)?;
    svc.set_active_workspace(&ws_eng.id)?;

    // Seed workspace vocabulary & context metadata so telemetry reflects realistic state
    svc.seed_workspace_context_defaults(&ws_eng.id, now)?;
    svc.seed_workspace_context_defaults(&ws_studio.id, now)?;

    // 1. Pinned Capture-Meeting (Today)
    let meeting = svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "PipeWire Audio Routing and Wayland Scrubbing Sync".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Meetings),
            sub_area: Some("Work".into()),
            folder: Some("E1 Architecture".into()),
            pinned: true,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Brave Meet + Shure MV7 (Dual-track .opus)".into(),
            asr_model: "cohere-transcribe-2.0 · Q8_0 (CPU)".into(),
            duration_ms: 1_120_000,
            waveform_peaks_20hz: vec![
                24, 42, 68, 55, 31, 62, 84, 79, 48, 36, 71, 88, 92, 64, 40, 29, 58, 76, 81, 53,
                45, 67, 73, 38, 22, 60, 85, 90, 74, 52, 41, 63, 77, 69, 34, 49, 82, 95, 78, 56,
                39, 64, 72, 61, 30, 54, 79, 86, 65, 44, 51, 70, 83, 59, 37, 66, 75, 48, 33, 26,
            ],
            tags: vec!["pipewire".into(), "wayland".into(), "e1-spec".into()],
            speakers: vec![
                NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(425_600),
                },
                NewSpeakerInput {
                    slot_id: "spk-lea".into(),
                    name: "Lea Weber".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: Some(492_800),
                },
                NewSpeakerInput {
                    slot_id: "spk-marc".into(),
                    name: "Marc Koenig".into(),
                    is_self: false,
                    color_var: "--spk-3".into(),
                    talk_ms: Some(201_600),
                },
            ],
            blocks: vec![
                NewBlockInput {
                    start_ms: 12_000,
                    end_ms: 94_000,
                    speaker_slot_id: Some("spk-you".into()),
                    text: "Let us lock the two open audio and media decisions for E1: how we tap individual apps like Discord or a browser tab under PipeWire without hijacking the desktop default audio sink.".into(),
                },
                NewBlockInput {
                    start_ms: 94_000,
                    end_ms: 265_000,
                    speaker_slot_id: Some("spk-lea".into()),
                    text: "We spawn a private support.null-audio-sink per session as Stream/Input/Audio and attach passive link-factory tees to the selected app output ports so desktop listening stays completely untouched while recording 48 kHz Opus.".into(),
                },
                NewBlockInput {
                    start_ms: 265_000,
                    end_ms: 418_000,
                    speaker_slot_id: Some("spk-you".into()),
                    text: "Clean. And Source Rules match node plus client metadata in priority order: portal.app_id first for Flatpaks, then application.id, then process binary?".into(),
                },
                NewBlockInput {
                    start_ms: 418_000,
                    end_ms: 710_000,
                    speaker_slot_id: Some("spk-marc".into()),
                    text: "Yes. And for media scrubbing on Wayland WebKitGTK we bypass protocol-asset in favor of a token-authenticated 127.0.0.1 HTTP 206 Partial Content server paired with the DMA-BUF SHM safeguard.".into(),
                },
                NewBlockInput {
                    start_ms: 710_000,
                    end_ms: 1_120_000,
                    speaker_slot_id: Some("spk-lea".into()),
                    text: "On the transcript side, the spoken Transcript remains the permanent source of truth with stable time anchors while Polish Profiles open as non-destructive sibling tabs.".into(),
                },
            ],
            suggested_destination: None,
            recorded_at: Some((now - Duration::hours(1)).to_rfc3339()),
        },
        now,
    )?;

    svc.insert_seed_polish_and_tasks(
        &ws_eng.id,
        &meeting.id,
        "prof-meeting-distill",
        "Meeting Distill & Tasks",
        "claude-sonnet-4-5",
        3_420,
        "Locked three E1 architecture decisions: private passive PipeWire null-audio-sink routing into 48 kHz Opus, token-authenticated 127.0.0.1 HTTP 206 range streaming on Wayland WebKitGTK, and CPU-first post-recording diarization.",
        "- Flatpak-safe Source Rules resolve `portal.app_id` -> `application.id` -> binary.\n- Pre-computed 20 Hz waveform peaks render long sessions without full-file decode spikes.\n- Transcript stays untouched while Polish Profiles append versioned sibling outputs.",
        &[
            (94_000, "Encapsulate private PipeWire null-audio-sink behind AudioCaptureSource trait", Some("Lea"), false),
            (418_000, "Verify 127.0.0.1 HTTP 206 byte-range media seeking on Wayland WebKitGTK", Some("Marc"), true),
            (710_000, "Map Mic track deterministically to You via Silero-VAD and diarize App track", Some("Dion"), false),
        ],
        now,
    )?;

    // 2. Pinned Capture-Single (Yesterday)
    let single = svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "Why the Spoken Transcript Is Never Overwritten".into(),
            capture_kind: CaptureKind::CaptureSingle,
            area: Some(Area::Journal),
            sub_area: None,
            folder: Some("Design Principles".into()),
            pinned: true,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Shure MV7 · Mono 48 kHz (.opus)".into(),
            asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
            duration_ms: 405_000,
            waveform_peaks_20hz: vec![
                18, 32, 54, 61, 49, 44, 63, 70, 52, 28, 35, 58, 67, 73, 60, 41, 25, 48, 64, 69,
                57, 46, 39, 62, 75, 68, 50, 31, 43, 59, 66, 53, 38, 29, 51, 65, 71, 56, 42, 24,
            ],
            tags: vec!["polish-profiles".into(), "journal".into()],
            speakers: vec![],
            blocks: vec![
                NewBlockInput {
                    start_ms: 0,
                    end_ms: 112_000,
                    speaker_slot_id: None,
                    text: "In ephemeral push-to-talk tools, the spoken wording disappears the instant a language model smooths the text. For clipboard dictation that trade-off is fine, but in a long-term archive losing the original phrasing destroys the historical record.".into(),
                },
                NewBlockInput {
                    start_ms: 112_000,
                    end_ms: 274_000,
                    speaker_slot_id: None,
                    text: "Separating the time-aligned Transcript from derived Polish Outputs lets us run a concise task extraction today and a technical specification draft next week against the exact same source paragraphs.".into(),
                },
                NewBlockInput {
                    start_ms: 274_000,
                    end_ms: 405_000,
                    speaker_slot_id: None,
                    text: "Even after a 90-day Retention Policy removes a large unpinned video recording, the editable Transcript and every Polish Output remain searchable offline.".into(),
                },
            ],
            suggested_destination: None,
            recorded_at: Some((now - Duration::days(1)).to_rfc3339()),
        },
        now,
    )?;

    svc.insert_seed_polish_and_tasks(
        &ws_eng.id,
        &single.id,
        "prof-clean-monologue",
        "Clean Monologue",
        "deepseek-chat",
        980,
        "Voice Harness preserves the spoken Transcript as the editable source of truth while Polish Profiles generate independent sibling tabs.",
        "- Capture-Single omits speaker diarization in favor of continuous time-marked prose.\n- Retention Policies clean up managed media while keeping text and waveform peaks searchable.",
        &[(
            112_000,
            "Keep block start_ms and end_ms stable across inline human typo edits",
            Some("Dion"),
            false,
        )],
        now,
    )?;

    // 3. Unsorted Capture-Meeting (Today)
    let unsorted = svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Unsorted),
            sub_area: None,
            folder: None,
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Discord + Mic (Dual-track .opus)".into(),
            asr_model: "cohere-transcribe-2.0-nano · Q8_0 (CPU)".into(),
            duration_ms: 640_000,
            waveform_peaks_20hz: vec![
                30, 58, 74, 62, 41, 35, 69, 83, 77, 50, 29, 64, 81, 72, 46, 38, 67, 88, 71, 43,
                33, 59, 76, 68, 47, 52, 79, 84, 61, 39,
            ],
            tags: vec!["rust-ipc".into(), "worker".into()],
            speakers: vec![
                NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(345_600),
                },
                NewSpeakerInput {
                    slot_id: "spk-jan".into(),
                    name: "Jan (Discord)".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: Some(294_400),
                },
            ],
            blocks: vec![
                NewBlockInput {
                    start_ms: 0,
                    end_ms: 88_000,
                    speaker_slot_id: Some("spk-you".into()),
                    text: "Piping raw PCM over stdin works for five-second dictations, but a two-hour meeting would push over half a gigabyte through a pipe.".into(),
                },
                NewBlockInput {
                    start_ms: 88_000,
                    end_ms: 240_000,
                    speaker_slot_id: Some("spk-jan".into()),
                    text: "Passing the decoded 16 kHz mono scratch WAV file path to the isolated transcribe-cpp worker avoids pipe backpressure completely.".into(),
                },
            ],
            suggested_destination: Some(SuggestedDestination {
                area: Area::Meetings,
                sub_area: Some("Work".into()),
                rule: "Discord -> Meetings / Work".into(),
            }),
            recorded_at: Some((now - Duration::minutes(25)).to_rfc3339()),
        },
        now,
    )?;

    svc.insert_seed_tasks_only(
        &ws_eng.id,
        &unsorted.id,
        &[(
            88_000,
            "Pass scratch WAV file path instead of stdin PCM pipe to transcribe-cpp worker",
            Some("Dion"),
            false,
        )],
        now,
    )?;

    // 4. Yesterday unpinned Meetings / Professional
    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "Open Source Wayland Audio Contract Check-in".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Meetings),
            sub_area: Some("Professional".into()),
            folder: Some("E1 Architecture".into()),
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Brave Meet + Mic".into(),
            asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
            duration_ms: 480_000,
            waveform_peaks_20hz: vec![28, 52, 64, 71, 49, 38, 61, 79, 68, 44, 35, 57],
            tags: vec!["pipewire".into(), "community".into()],
            speakers: vec![
                NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(240_000),
                },
                NewSpeakerInput {
                    slot_id: "spk-guest".into(),
                    name: "Alex Rivera".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: Some(240_000),
                },
            ],
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 120_000,
                speaker_slot_id: Some("spk-you".into()),
                text: "Keeping Linux PipeWire behind a clean Rust trait lets E1 ship dual-track per-app capture now without blocking future OS adapters.".into(),
            }],
            suggested_destination: None,
            recorded_at: Some((now - Duration::days(1) - Duration::hours(2)).to_rfc3339()),
        },
        now,
    )?;

    // 5. This Week Recordings (Video)
    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark".into(),
            capture_kind: CaptureKind::CaptureSingle,
            area: Some(Area::Recordings),
            sub_area: None,
            folder: Some("Benchmarks".into()),
            pinned: false,
            media_type: MediaType::Video,
            media_storage_kind: MediaStorageKind::Linked,
            media_path: Some("/home/user/Videos/wayland-scrub-demo.mp4".into()),
            source_label: "Linked in-place · wayland-scrub-demo.mp4 (1080p)".into(),
            asr_model: "cohere-transcribe-2.0 · Q8_0 (CPU)".into(),
            duration_ms: 310_000,
            waveform_peaks_20hz: vec![
                22, 47, 63, 71, 58, 40, 52, 78, 84, 66, 45, 36, 61, 74, 69, 49, 31, 55, 73, 62,
            ],
            tags: vec!["video-import".into(), "wayland".into()],
            speakers: vec![],
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 158_000,
                speaker_slot_id: None,
                text: "Linking a multi-hundred-megabyte OBS recording in-place avoids duplicating media on disk and permanently exempts user-owned files from automatic retention deletion.".into(),
            }],
            suggested_destination: None,
            recorded_at: Some((now - Duration::days(3)).to_rfc3339()),
        },
        now,
    )?;

    // 6. Older Conversations
    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_eng.id.clone(),
            title: "1:1 Sparring: Open-Speaker Acoustic Bleed Gate".into(),
            capture_kind: CaptureKind::CaptureMeeting,
            area: Some(Area::Conversations),
            sub_area: None,
            folder: None,
            pinned: false,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Discord + Laptop Mic".into(),
            asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
            duration_ms: 520_000,
            waveform_peaks_20hz: vec![
                26, 44, 69, 75, 58, 39, 61, 82, 70, 48, 34, 57, 79, 64, 42, 31, 53, 72, 60, 38,
            ],
            tags: vec!["audio-bleed".into(), "vad".into()],
            speakers: vec![
                NewSpeakerInput {
                    slot_id: "spk-you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(249_600),
                },
                NewSpeakerInput {
                    slot_id: "spk-nora".into(),
                    name: "Nora Blum".into(),
                    is_self: false,
                    color_var: "--spk-2".into(),
                    talk_ms: Some(270_400),
                },
            ],
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 95_000,
                speaker_slot_id: Some("spk-nora".into()),
                text: "An RMS and cross-correlation bleed gate between the App track and Mic track suppresses open-speaker echo windows before Silero-VAD runs.".into(),
            }],
            suggested_destination: None,
            recorded_at: Some((now - Duration::days(14)).to_rfc3339()),
        },
        now,
    )?;

    // 7. Personal Studio workspace item
    svc.create_capture(
        NewCaptureInput {
            workspace_id: ws_studio.id,
            title: "Evening Note: Quiet Acoustic Instruments Over Dashboard Clutter".into(),
            capture_kind: CaptureKind::CaptureSingle,
            area: Some(Area::Journal),
            sub_area: None,
            folder: Some("Reflections".into()),
            pinned: true,
            media_type: MediaType::Audio,
            media_storage_kind: MediaStorageKind::Managed,
            media_path: None,
            source_label: "Zoom H5 Import (.flac)".into(),
            asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
            duration_ms: 230_000,
            waveform_peaks_20hz: vec![16, 34, 52, 48, 39, 57, 64, 46, 30, 44, 58, 50, 33, 22],
            tags: vec!["focus".into(), "design".into()],
            speakers: vec![],
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 115_000,
                speaker_slot_id: None,
                text: "A personal voice archive should read like an open notebook page with calm typography and instant jumps back to the spoken second.".into(),
            }],
            suggested_destination: None,
            recorded_at: Some((now - Duration::days(2)).to_rfc3339()),
        },
        now,
    )?;

    Ok(true)
}
