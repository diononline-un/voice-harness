use chrono::{Duration, TimeZone, Utc};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;
use vh_core::media::{
    default_storage_kind_for_size, probe_media_file, AudioTrackAssignment, AudioTrackRole,
    IngestMediaRequest, LINK_IN_PLACE_THRESHOLD_BYTES,
};
use vh_core::models::{
    Area, CaptureFilter, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput,
};
use vh_core::retention::ManualCleanupMode;
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap()
}

/// Synthesizes a valid 16-bit PCM RIFF WAV file in pure Rust (440 Hz tone + brief silent tail).
fn write_synthetic_wav(path: &Path, sample_rate: u32, duration_ms: u32) {
    let total_samples = ((sample_rate as u64 * duration_ms as u64) / 1000) as usize;
    let active_samples = (total_samples * 8) / 10; // first 80% audible tone, last 20% silence
    let mut pcm_bytes = Vec::with_capacity(total_samples * 2);

    for i in 0..total_samples {
        let sample_i16 = if i < active_samples {
            let t = i as f32 / sample_rate as f32;
            let val = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.45;
            (val * i16::MAX as f32) as i16
        } else {
            0_i16
        };
        pcm_bytes.extend_from_slice(&sample_i16.to_le_bytes());
    }

    let data_len = pcm_bytes.len() as u32;
    let riff_len = 36 + data_len;
    let byte_rate = sample_rate * 2;

    let mut f = File::create(path).expect("create synthetic wav");
    f.write_all(b"RIFF").unwrap();
    f.write_all(&riff_len.to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16_u32.to_le_bytes()).unwrap(); // PCM fmt chunk size
    f.write_all(&1_u16.to_le_bytes()).unwrap(); // AudioFormat = 1 (PCM)
    f.write_all(&1_u16.to_le_bytes()).unwrap(); // NumChannels = 1
    f.write_all(&sample_rate.to_le_bytes()).unwrap();
    f.write_all(&byte_rate.to_le_bytes()).unwrap();
    f.write_all(&2_u16.to_le_bytes()).unwrap(); // BlockAlign = 2
    f.write_all(&16_u16.to_le_bytes()).unwrap(); // BitsPerSample = 16
    f.write_all(b"data").unwrap();
    f.write_all(&data_len.to_le_bytes()).unwrap();
    f.write_all(&pcm_bytes).unwrap();
}

fn run_ffmpeg(args: &[&str]) {
    let output = Command::new("ffmpeg")
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .args(args)
        .output()
        .expect("spawn ffmpeg fixture generator");
    assert!(
        output.status.success(),
        "ffmpeg fixture command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

struct SixFormatFixtures {
    wav: PathBuf,
    opus: PathBuf,
    flac: PathBuf,
    mp3: PathBuf,
    mp4: PathBuf,
    multi_track_mkv: PathBuf,
    ac3_fallback_mkv: PathBuf,
}

fn generate_six_format_fixtures(dir: &Path) -> SixFormatFixtures {
    let wav = dir.join("sample.wav");
    write_synthetic_wav(&wav, 48_000, 1_200);

    let opus = dir.join("sample.opus");
    run_ffmpeg(&[
        "-i",
        wav.to_str().unwrap(),
        "-c:a",
        "libopus",
        "-b:a",
        "64k",
        opus.to_str().unwrap(),
    ]);

    let flac = dir.join("sample.flac");
    run_ffmpeg(&[
        "-i",
        wav.to_str().unwrap(),
        "-ar",
        "44100",
        "-c:a",
        "flac",
        flac.to_str().unwrap(),
    ]);

    let mp3 = dir.join("sample.mp3");
    run_ffmpeg(&[
        "-i",
        wav.to_str().unwrap(),
        "-ar",
        "44100",
        "-c:a",
        "libmp3lame",
        "-b:a",
        "128k",
        mp3.to_str().unwrap(),
    ]);

    let mp4 = dir.join("sample.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=160x90:r=10:d=1.2",
        "-i",
        wav.to_str().unwrap(),
        "-shortest",
        "-c:v",
        "mpeg4",
        "-c:a",
        "aac",
        "-b:a",
        "96k",
        mp4.to_str().unwrap(),
    ]);

    // Second distinct track (880 Hz tone) to simulate OBS separate Mic + App tracks in .mkv
    let app_wav = dir.join("app_track.wav");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=880:sample_rate=48000:duration=1.2",
        app_wav.to_str().unwrap(),
    ]);

    let multi_track_mkv = dir.join("obs_dual_track.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=160x90:r=10:d=1.2",
        "-i",
        wav.to_str().unwrap(),
        "-i",
        app_wav.to_str().unwrap(),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-map",
        "2:a:0",
        "-c:v",
        "mpeg4",
        "-c:a",
        "libopus",
        multi_track_mkv.to_str().unwrap(),
    ]);

    // AC-3 audio in MKV is unsupported by pure-Rust symphonia 0.5, exercising the ffmpeg CLI fallback
    let ac3_fallback_mkv = dir.join("exotic_ac3.mkv");
    run_ffmpeg(&[
        "-i",
        wav.to_str().unwrap(),
        "-c:a",
        "ac3",
        "-b:a",
        "192k",
        ac3_fallback_mkv.to_str().unwrap(),
    ]);

    SixFormatFixtures {
        wav,
        opus,
        flac,
        mp3,
        mp4,
        multi_track_mkv,
        ac3_fallback_mkv,
    }
}

#[test]
fn ingests_all_six_formats_with_16khz_scratch_and_20hz_u8_perceptual_peaks() {
    let dir = TempDir::new().unwrap();
    let fixtures_dir = dir.path().join("fixtures");
    fs::create_dir_all(&fixtures_dir).unwrap();
    let fx = generate_six_format_fixtures(&fixtures_dir);

    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Ingest Lab", now).unwrap();

    let single_cases = [
        ("WAV Note", &fx.wav, MediaType::Audio),
        ("Opus Session", &fx.opus, MediaType::Audio),
        ("FLAC Studio Clip", &fx.flac, MediaType::Audio),
        ("MP3 Voice Memo", &fx.mp3, MediaType::Audio),
        ("MP4 Screen Recording", &fx.mp4, MediaType::Video),
    ];

    for (title, path, expected_media_type) in single_cases {
        let probe = probe_media_file(path).unwrap();
        assert_eq!(probe.media_type, expected_media_type, "media_type for {title}");
        assert!(
            (1_050..=1_400).contains(&probe.duration_ms),
            "probed duration_ms for {title} was {}",
            probe.duration_ms
        );
        assert!(!probe.audio_tracks.is_empty(), "expected >= 1 audio track for {title}");

        let res = svc
            .ingest_media(
                IngestMediaRequest {
                    workspace_id: ws.id.clone(),
                    source_path: path.clone(),
                    title: Some(title.to_string()),
                    area: Some(Area::Recordings),
                    sub_area: None,
                    folder: None,
                    capture_kind: None,
                    storage_kind: Some(MediaStorageKind::Managed),
                    track_assignments: Vec::new(),
                    tags: vec!["ingest-test".into()],
                    pinned: false,
                    recorded_at: Some(now.to_rfc3339()),
                },
                now,
            )
            .unwrap();

        assert_eq!(res.capture.media_type, expected_media_type);
        assert_eq!(res.capture.media_storage_kind, MediaStorageKind::Managed);
        assert!(
            (1_050..=1_400).contains(&res.capture.duration_ms),
            "ingested duration_ms for {title} was {}",
            res.capture.duration_ms
        );
        // 1.2s @ 20 Hz -> ~24 buckets
        assert!(
            res.capture.waveform_peaks_20hz.len() >= 20,
            "expected >= 20 20Hz peaks for {title}, got {}",
            res.capture.waveform_peaks_20hz.len()
        );
        let max_peak = *res.capture.waveform_peaks_20hz.iter().max().unwrap();
        assert!(
            max_peak > 120,
            "perceptual dB peak for -7 dBFS tone should be well above 120/255, got {max_peak} for {title}"
        );

        // Verify 16 kHz mono scratch WAV exists and probes at 16,000 Hz
        assert!(res.mic_scratch_wav_path.exists());
        assert!(res.app_scratch_wav_path.is_none());
        let scratch_probe = probe_media_file(&res.mic_scratch_wav_path).unwrap();
        assert_eq!(scratch_probe.audio_tracks[0].sample_rate_hz, 16_000);
        assert_eq!(scratch_probe.audio_tracks[0].channels, 1);

        // Verify managed archive copy lives inside svc.media_dir()
        let stored_path = PathBuf::from(res.capture.media_path.as_ref().unwrap());
        assert!(stored_path.exists());
        assert!(stored_path.starts_with(svc.media_dir()));
    }

    // 6th format: Multi-track OBS .mkv mapped to Mic (You) + App / Speakers
    let mkv_probe = probe_media_file(&fx.multi_track_mkv).unwrap();
    assert_eq!(mkv_probe.media_type, MediaType::Video);
    assert_eq!(mkv_probe.audio_tracks.len(), 2);
    assert_eq!(mkv_probe.audio_tracks[0].suggested_role, AudioTrackRole::Mic);
    assert_eq!(mkv_probe.audio_tracks[1].suggested_role, AudioTrackRole::App);

    let mkv_res = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: fx.multi_track_mkv.clone(),
                title: Some("OBS Dual-Track Meeting".into()),
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                capture_kind: Some(CaptureKind::CaptureMeeting),
                storage_kind: Some(MediaStorageKind::Linked),
                track_assignments: vec![
                    AudioTrackAssignment {
                        stream_index: 0,
                        role: AudioTrackRole::Mic,
                    },
                    AudioTrackAssignment {
                        stream_index: 1,
                        role: AudioTrackRole::App,
                    },
                ],
                tags: vec!["obs".into(), "dual-track".into()],
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    assert_eq!(mkv_res.capture.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(mkv_res.capture.media_storage_kind, MediaStorageKind::Linked);
    assert_eq!(mkv_res.capture.waveform_channels, 2);
    assert!(mkv_res.capture.waveform_peaks_20hz.len() >= 40);
    assert!(mkv_res.mic_scratch_wav_path.exists());
    let app_scratch = mkv_res
        .app_scratch_wav_path
        .expect("expected second 16 kHz scratch WAV for App track");
    assert!(app_scratch.exists());
    let app_probe = probe_media_file(&app_scratch).unwrap();
    assert_eq!(app_probe.audio_tracks[0].sample_rate_hz, 16_000);
    assert_eq!(app_probe.audio_tracks[0].channels, 1);

    // Exotic AC-3 MKV exercises automatic ffmpeg CLI fallback seamlessly
    let ac3_res = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: fx.ac3_fallback_mkv.clone(),
                title: Some("AC-3 Fallback MKV".into()),
                area: None, // defaults to Unsorted
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: None,
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    assert!(ac3_res.used_ffmpeg_fallback);
    assert_eq!(ac3_res.capture.area, Area::Unsorted);
    assert!(!ac3_res.capture.waveform_peaks_20hz.is_empty());
}

#[test]
fn size_threshold_over_100mb_defaults_to_link_in_place_without_duplicating_disk() {
    assert_eq!(
        default_storage_kind_for_size(LINK_IN_PLACE_THRESHOLD_BYTES),
        MediaStorageKind::Managed
    );
    assert_eq!(
        default_storage_kind_for_size(LINK_IN_PLACE_THRESHOLD_BYTES + 1),
        MediaStorageKind::Linked
    );

    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Threshold Lab", now).unwrap();

    // Small file (< 100 MiB) defaults to Copy to Archive (managed) when storage_kind is None
    let small_wav = dir.path().join("small_note.wav");
    write_synthetic_wav(&small_wav, 16_000, 600);
    let small_probe = probe_media_file(&small_wav).unwrap();
    assert!(!small_probe.exceeds_copy_threshold);
    assert_eq!(small_probe.default_storage_kind, MediaStorageKind::Managed);

    let small_ingested = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: small_wav.clone(),
                title: None,
                area: None,
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: None,
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    assert_eq!(
        small_ingested.capture.media_storage_kind,
        MediaStorageKind::Managed
    );
    let small_managed_path = PathBuf::from(small_ingested.capture.media_path.unwrap());
    assert_ne!(small_managed_path, small_wav);
    assert!(small_managed_path.starts_with(svc.media_dir()));

    // Sparse > 100 MiB file (valid 0.5s WAV data chunk + sparse padding to 105 MiB)
    let large_wav = dir.path().join("obs_large_105mb.wav");
    write_synthetic_wav(&large_wav, 16_000, 500);
    let f = fs::OpenOptions::new().write(true).open(&large_wav).unwrap();
    f.set_len(105 * 1024 * 1024).unwrap();
    drop(f);

    let large_probe = probe_media_file(&large_wav).unwrap();
    assert_eq!(large_probe.file_size_bytes, 105 * 1024 * 1024);
    assert!(large_probe.exceeds_copy_threshold);
    assert_eq!(large_probe.default_storage_kind, MediaStorageKind::Linked);

    let large_ingested = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: large_wav.clone(),
                title: Some("105 MiB OBS Capture".into()),
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: None, // must auto-default to Linked!
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    assert_eq!(
        large_ingested.capture.media_storage_kind,
        MediaStorageKind::Linked
    );
    let linked_path = PathBuf::from(large_ingested.capture.media_path.unwrap());
    assert_eq!(
        linked_path.canonicalize().unwrap(),
        large_wav.canonicalize().unwrap()
    );
}

#[test]
fn retention_sweep_enforces_area_defaults_immunity_and_never_deletes_linked_files() {
    let dir = TempDir::new().unwrap();
    let external_dir = dir.path().join("user_videos");
    fs::create_dir_all(&external_dir).unwrap();

    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Retention Safety", now).unwrap();
    svc.ensure_builtin_profiles(now).unwrap();

    // Verify Spec #8 default retention policies were seeded for the Workspace
    let policies = svc.list_retention_policies(&ws.id).unwrap();
    let find_days = |a: Area| {
        policies
            .iter()
            .find(|p| p.area == a)
            .expect("policy exists")
            .retain_days
    };
    assert_eq!(find_days(Area::Meetings), Some(90));
    assert_eq!(find_days(Area::Conversations), Some(60));
    assert_eq!(find_days(Area::Recordings), Some(30));
    assert_eq!(find_days(Area::Journal), None);

    let src_wav = dir.path().join("seed_tone.wav");
    write_synthetic_wav(&src_wav, 16_000, 800);

    let ingest_case = |title: &str,
                       area: Area,
                       age_days: i64,
                       pinned: bool,
                       storage: MediaStorageKind,
                       source: &Path| {
        let recorded_at = (now - Duration::days(age_days)).to_rfc3339();
        let res = svc
            .ingest_media(
                IngestMediaRequest {
                    workspace_id: ws.id.clone(),
                    source_path: source.to_path_buf(),
                    title: Some(title.into()),
                    area: Some(area),
                    sub_area: if area == Area::Meetings {
                        Some("Work".into())
                    } else {
                        None
                    },
                    folder: None,
                    capture_kind: Some(CaptureKind::CaptureSingle),
                    storage_kind: Some(storage),
                    track_assignments: Vec::new(),
                    tags: vec!["retention-check".into()],
                    pinned,
                    recorded_at: Some(recorded_at),
                },
                now,
            )
            .unwrap();
        res.capture
    };

    // 1. Expired managed items across Meetings (95d > 90d), Conversations (65d > 60d), Recordings (35d > 30d)
    let cap_meetings_exp = ingest_case(
        "Expired Meeting 95d",
        Area::Meetings,
        95,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );
    let cap_conv_exp = ingest_case(
        "Expired Conversation 65d",
        Area::Conversations,
        65,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );
    let cap_rec_exp = ingest_case(
        "Expired Recording 35d",
        Area::Recordings,
        35,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );

    // Attach Transcript block + Polish Output to cap_rec_exp to prove preservation after media cleanup
    let rec_with_text = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Expired Recording With Transcript & Polish".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 800,
                waveform_peaks_20hz: cap_rec_exp.waveform_peaks_20hz.clone(),
                tags: vec!["searchable-after-cleanup".into()],
                speakers: vec![NewSpeakerInput {
                    slot_id: "you".into(),
                    name: "You (Mic)".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(800),
                }],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 800,
                    speaker_slot_id: Some("you".into()),
                    text: "UniqueHistoricalPhraseSurvivesRetention".into(),
                }],
                suggested_destination: None,
                recorded_at: Some((now - Duration::days(45)).to_rfc3339()),
            },
            now,
        )
        .unwrap();
    svc.run_starter_polish(&rec_with_text.id, "prof-meeting-distill", now)
        .unwrap();

    // 2. Fresh managed items (must survive)
    let cap_meetings_fresh = ingest_case(
        "Fresh Meeting 40d",
        Area::Meetings,
        40,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );
    let cap_rec_fresh = ingest_case(
        "Fresh Recording 12d",
        Area::Recordings,
        12,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );

    // 3. Pinned 180-day-old managed Recording (MUST be immune!)
    let cap_pinned_old = ingest_case(
        "Pinned Recording 180d",
        Area::Recordings,
        180,
        true,
        MediaStorageKind::Managed,
        &src_wav,
    );

    // 4. 365-day-old unpinned managed Journal entry (Journal = keep forever!)
    let cap_journal_old = ingest_case(
        "Journal Entry 365d",
        Area::Journal,
        365,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );

    // 5. 180-day-old Unsorted item (untouched until filed into an Area)
    let cap_unsorted_old = ingest_case(
        "Unsorted Entry 180d",
        Area::Unsorted,
        180,
        false,
        MediaStorageKind::Managed,
        &src_wav,
    );

    // 6. CRITICAL INVARIANT: 120-day-old unpinned LINKED external file in Recordings (30d policy)
    let external_linked_file = external_dir.join("irreplaceable_user_master.wav");
    write_synthetic_wav(&external_linked_file, 48_000, 1_000);
    let cap_linked_expired = ingest_case(
        "External Linked Recording 120d",
        Area::Recordings,
        120,
        false,
        MediaStorageKind::Linked,
        &external_linked_file,
    );

    let peaks_before = cap_rec_exp.waveform_peaks_20hz.clone();
    let exp_meeting_path = PathBuf::from(cap_meetings_exp.media_path.unwrap());
    let exp_conv_path = PathBuf::from(cap_conv_exp.media_path.unwrap());
    let exp_rec_path = PathBuf::from(cap_rec_exp.media_path.unwrap());
    assert!(exp_meeting_path.exists());
    assert!(exp_conv_path.exists());
    assert!(exp_rec_path.exists());

    // Execute Retention Policy sweep
    let report = svc.run_retention_sweep(&ws.id, now).unwrap();
    assert!(report.cleaned_capture_ids.contains(&cap_meetings_exp.id));
    assert!(report.cleaned_capture_ids.contains(&cap_conv_exp.id));
    assert!(report.cleaned_capture_ids.contains(&cap_rec_exp.id));
    assert!(report.cleaned_capture_ids.contains(&rec_with_text.id));
    assert!(report.bytes_reclaimed > 0);

    // Managed expired files deleted on disk & marked 'removed'
    assert!(!exp_meeting_path.exists());
    assert!(!exp_conv_path.exists());
    assert!(!exp_rec_path.exists());

    let reloaded_rec = svc.get_capture_detail(&cap_rec_exp.id, now).unwrap();
    assert_eq!(reloaded_rec.media_storage_kind, MediaStorageKind::Removed);
    assert!(reloaded_rec.media_path.is_none());
    assert_eq!(reloaded_rec.waveform_peaks_20hz, peaks_before);
    assert_eq!(reloaded_rec.duration_ms, cap_rec_exp.duration_ms);

    // Transcript & Polish Output preserved and FTS-searchable after retention cleanup!
    let reloaded_text = svc.get_capture_detail(&rec_with_text.id, now).unwrap();
    assert_eq!(reloaded_text.media_storage_kind, MediaStorageKind::Removed);
    assert_eq!(reloaded_text.blocks.len(), 1);
    assert_eq!(reloaded_text.polish_outputs.len(), 1);
    assert!(!reloaded_text.waveform_peaks_20hz.is_empty());

    let fts_hits = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                search_query: Some("UniqueHistoricalPhraseSurvivesRetention".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(fts_hits[0].id, rec_with_text.id);

    // Fresh, Pinned, Journal, and Unsorted managed files MUST still exist on disk
    for surviving in [
        &cap_meetings_fresh,
        &cap_rec_fresh,
        &cap_pinned_old,
        &cap_journal_old,
        &cap_unsorted_old,
    ] {
        let p = PathBuf::from(surviving.media_path.as_ref().unwrap());
        assert!(p.exists(), "Expected {} to survive sweep", surviving.title);
        let d = svc.get_capture_detail(&surviving.id, now).unwrap();
        assert_eq!(d.media_storage_kind, MediaStorageKind::Managed);
    }

    // CRITICAL PROOF ON DISK: 120-day-old unpinned LINKED external file is untouched!
    assert!(
        external_linked_file.exists(),
        "CRITICAL: External linked user file must NEVER be deleted by retention!"
    );
    let reloaded_linked = svc.get_capture_detail(&cap_linked_expired.id, now).unwrap();
    assert_eq!(reloaded_linked.media_storage_kind, MediaStorageKind::Linked);
    assert!(reloaded_linked.media_path.is_some());
}

#[test]
fn manual_cleanup_modes_work_and_protect_external_linked_files() {
    let dir = TempDir::new().unwrap();
    let external_dir = dir.path().join("external");
    fs::create_dir_all(&external_dir).unwrap();

    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Manual Cleanup Lab", now).unwrap();
    svc.ensure_builtin_profiles(now).unwrap();

    let src_wav = dir.path().join("tone.wav");
    write_synthetic_wav(&src_wav, 16_000, 600);

    // Mode 1a: KeepTranscriptAndPolishOnly on Managed -> deletes managed file, keeps peaks/blocks/polish
    let m1 = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: src_wav.clone(),
                title: Some("Managed Keep Text".into()),
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                capture_kind: Some(CaptureKind::CaptureSingle),
                storage_kind: Some(MediaStorageKind::Managed),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    svc.run_starter_polish(&m1.capture.id, "prof-clean-monologue", now)
        .unwrap();
    let m1_file = PathBuf::from(m1.capture.media_path.unwrap());
    assert!(m1_file.exists());

    let out1 = svc
        .manual_cleanup_capture(
            &m1.capture.id,
            ManualCleanupMode::KeepTranscriptAndPolishOnly,
            now,
        )
        .unwrap();
    assert!(out1.deleted_managed_media_file);
    assert!(!m1_file.exists());
    let m1_after = out1.capture.unwrap();
    assert_eq!(m1_after.media_storage_kind, MediaStorageKind::Removed);
    assert!(!m1_after.waveform_peaks_20hz.is_empty());
    assert_eq!(m1_after.polish_outputs.len(), 1);

    // Mode 1b: KeepTranscriptAndPolishOnly on Linked -> unlinks DB reference WITHOUT deleting external file!
    let ext_file_1 = external_dir.join("external_keep_text.wav");
    write_synthetic_wav(&ext_file_1, 16_000, 600);
    let l1 = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: ext_file_1.clone(),
                title: Some("Linked Keep Text".into()),
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: Some(MediaStorageKind::Linked),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    let out1b = svc
        .manual_cleanup_capture(
            &l1.capture.id,
            ManualCleanupMode::KeepTranscriptAndPolishOnly,
            now,
        )
        .unwrap();
    assert!(!out1b.deleted_managed_media_file);
    assert!(
        ext_file_1.exists(),
        "External linked file must stay intact on disk"
    );
    assert_eq!(
        out1b.capture.unwrap().media_storage_kind,
        MediaStorageKind::Removed
    );

    // Mode 2: KeepMediaOnly -> deletes blocks, notes, polish_outputs, tasks, speakers & FTS text, keeps media + peaks
    let m2_ing = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: src_wav.clone(),
                title: Some("Keep Media Only Capture".into()),
                area: Some(Area::Conversations),
                sub_area: None,
                folder: None,
                capture_kind: Some(CaptureKind::CaptureMeeting),
                storage_kind: Some(MediaStorageKind::Managed),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    // Create a rich capture with transcript + polish + managed media path
    let m2_media_path = m2_ing.capture.media_path.clone().unwrap();
    let m2_rich = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Rich Keep Media Capture".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: Some(m2_media_path.clone()),
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 600,
                waveform_peaks_20hz: m2_ing.capture.waveform_peaks_20hz.clone(),
                tags: vec!["keep-media".into()],
                speakers: vec![NewSpeakerInput {
                    slot_id: "s1".into(),
                    name: "You".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(600),
                }],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 600,
                    speaker_slot_id: Some("s1".into()),
                    text: "EphemeralTranscriptToPurge".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    svc.run_starter_polish(&m2_rich.id, "prof-meeting-distill", now)
        .unwrap();

    let out2 = svc
        .manual_cleanup_capture(&m2_rich.id, ManualCleanupMode::KeepMediaOnly, now)
        .unwrap();
    let m2_after = out2.capture.unwrap();
    assert!(Path::new(&m2_media_path).exists());
    assert_eq!(m2_after.media_storage_kind, MediaStorageKind::Managed);
    assert!(!m2_after.waveform_peaks_20hz.is_empty());
    assert!(m2_after.blocks.is_empty());
    assert!(m2_after.polish_outputs.is_empty());
    assert!(m2_after.tasks.is_empty());
    assert!(m2_after.speakers.is_empty());

    let purged_fts = svc
        .list_captures(
            &CaptureFilter {
                workspace_id: ws.id.clone(),
                search_query: Some("EphemeralTranscriptToPurge".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
    assert!(purged_fts.is_empty());

    // Mode 3a: RemoveCompletely on Managed -> deletes Capture row AND managed media file
    let m3 = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: src_wav.clone(),
                title: Some("Managed Remove Completely".into()),
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: Some(MediaStorageKind::Managed),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    let m3_file = PathBuf::from(m3.capture.media_path.unwrap());
    assert!(m3_file.exists());
    let out3a = svc
        .manual_cleanup_capture(&m3.capture.id, ManualCleanupMode::RemoveCompletely, now)
        .unwrap();
    assert!(out3a.deleted_managed_media_file);
    assert!(out3a.capture.is_none());
    assert!(!m3_file.exists());
    assert!(svc.get_capture_detail(&m3.capture.id, now).is_err());

    // Mode 3b: RemoveCompletely on Linked -> deletes Capture row while preserving external file on disk!
    let ext_file_2 = external_dir.join("external_remove_capture_only.wav");
    write_synthetic_wav(&ext_file_2, 16_000, 600);
    let l3 = svc
        .ingest_media(
            IngestMediaRequest {
                workspace_id: ws.id.clone(),
                source_path: ext_file_2.clone(),
                title: Some("Linked Remove Completely".into()),
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                capture_kind: None,
                storage_kind: Some(MediaStorageKind::Linked),
                track_assignments: Vec::new(),
                tags: Vec::new(),
                pinned: false,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();
    let out3b = svc
        .manual_cleanup_capture(&l3.capture.id, ManualCleanupMode::RemoveCompletely, now)
        .unwrap();
    assert!(!out3b.deleted_managed_media_file);
    assert!(svc.get_capture_detail(&l3.capture.id, now).is_err());
    assert!(
        ext_file_2.exists(),
        "CRITICAL: RemoveCompletely must NEVER delete an external linked user file!"
    );
}
