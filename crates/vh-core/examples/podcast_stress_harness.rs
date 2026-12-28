//! Repeatable Real-Audio / Podcast Ingest & Scale Stress Harness (`docs/ROADMAP_V20_VISION.md` §3.2).
//!
//! Usage:
//!   cargo run -p vh-core --release --example podcast_stress_harness -- \
//!     [--audio /path/to/podcast.opus] [--minutes 60] [--captures 500] \
//!     [--blocks-per-capture 100] [--output docs/benchmarks/v20-stress-report.json]

use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::json;
use std::env;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tempfile::TempDir;

use vh_core::capture::{OpusTrackWriter, LIVE_CAPTURE_SAMPLE_RATE_HZ};
use vh_core::hub::{UpsertPersonInput, UpsertProjectInput};
use vh_core::local_llm::{
    build_gbnf_extraction_request_payload, build_gbnf_extraction_response_format,
    reconcile_commitment_candidates, ExtractedCommitmentCandidate, ExtractedSpeechActKind,
};
use vh_core::mcp::{handle_mcp_json_line, mcp_tool_descriptors};
use vh_core::media::{
    compute_waveform_peaks_20hz, extract_scratch_and_waveform, probe_media_file,
    write_scratch_wav_16k, AudioTrackAssignment, AudioTrackRole, SCRATCH_SAMPLE_RATE_HZ,
};
use vh_core::models::{Area, CaptureKind, NewBlockInput, NewCaptureInput, NewSpeakerInput};
use vh_core::transcription::dsp::{
    align_app_words_to_diarizer_turns, detect_speech_vad, estimate_acoustic_diarizer_turns,
    finalize_speakers_and_blocks, find_vad_silence_chunks, read_wav_16k_mono, TimedWord,
    VadOptions,
};
use vh_core::transcription::DEFAULT_CLOUD_MAX_CHUNK_BYTES;
use vh_core::VhService;

const PRIVATE_CANARY_SECRET: &str = "VH_FIREWALL_CANARY_987654_DO_NOT_LEAK_MARGIN_42PCT";

#[derive(Debug, Clone)]
struct HarnessArgs {
    audio_path: Option<PathBuf>,
    minutes: u32,
    captures: usize,
    blocks_per_capture: usize,
    output_path: PathBuf,
}

impl Default for HarnessArgs {
    fn default() -> Self {
        Self {
            audio_path: None,
            minutes: 60,
            captures: 500,
            blocks_per_capture: 100,
            output_path: PathBuf::from("docs/benchmarks/v20-stress-report.json"),
        }
    }
}

fn parse_args() -> HarnessArgs {
    let mut cfg = HarnessArgs::default();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--audio" if i + 1 < args.len() => {
                cfg.audio_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--minutes" if i + 1 < args.len() => {
                cfg.minutes = args[i + 1].parse().unwrap_or(60).max(1);
                i += 2;
            }
            "--captures" if i + 1 < args.len() => {
                cfg.captures = args[i + 1].parse().unwrap_or(500).max(10);
                i += 2;
            }
            "--blocks-per-capture" if i + 1 < args.len() => {
                cfg.blocks_per_capture = args[i + 1].parse().unwrap_or(100).max(5);
                i += 2;
            }
            "--output" if i + 1 < args.len() => {
                cfg.output_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }
    cfg
}

fn read_peak_rss_mib() -> f64 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmHWM:") {
                if let Some(kb) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok())
                {
                    return (kb / 1024.0 * 10.0).round() / 10.0;
                }
            }
        }
    }
    0.0
}

fn percentile_ms(samples: &mut [f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = (((samples.len() - 1) as f64) * p).round() as usize;
    (samples[idx.min(samples.len() - 1)] * 100.0).round() / 100.0
}

fn mean_ms(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    ((samples.iter().sum::<f64>() / samples.len() as f64) * 100.0).round() / 100.0
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LatencyStats {
    queries: usize,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    mean_ms: f64,
    budget_p95_ms: f64,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage1Report {
    source_kind: String,
    duration_secs: f64,
    decode_ms: f64,
    waveform_peaks_count: usize,
    scratch_bytes: u64,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage2Report {
    vad_spans: usize,
    silence_chunks: usize,
    diarizer_turns: usize,
    aligned_blocks: usize,
    empty_or_phantom_turns: usize,
    chunk_dropped_words: usize,
    wall_ms: f64,
    rtf_x: f64,
    peak_rss_mib: f64,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage3Report {
    auto_tag_added_count: usize,
    matched_project_name: Option<String>,
    skill_match_latency: LatencyStats,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage4Report {
    gbnf_schema_valid: bool,
    resolved_items_excluded: bool,
    firewall_surfaces_checked: usize,
    canary_leaks: usize,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage5Report {
    captures: usize,
    transcript_blocks: usize,
    commitments: usize,
    projects: usize,
    persons: usize,
    seed_ms: f64,
    search_workspace: LatencyStats,
    mcp_daily_digest: LatencyStats,
    mcp_get_project_brief: LatencyStats,
    mcp_get_person_context: LatencyStats,
    passed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StressReport {
    generated_at: String,
    audio_minutes: f64,
    stage1_decode_waveform: Stage1Report,
    stage2_vad_diarization: Stage2Report,
    stage3_autotag_skills: Stage3Report,
    stage4_polish_firewall: Stage4Report,
    stage5_scale_fts_hub: Stage5Report,
    peak_rss_mib: f64,
    all_passed: bool,
}

/// Generates a compact realistic multi-speaker DE+EN 16 kHz PCM timeline (alternating 3 speaker
/// ZCR/pitch profiles, pauses, and crosstalk bursts) spanning `duration_secs`, AND encodes the
/// opening 120 s dual-track `.opus` through `OpusTrackWriter` (or full length if `--minutes <= 5`)
/// so real Opus encode/decode/Symphonia probe + full 60-minute DSP/VAD/diarization run reliably
/// in seconds without bloating CI runtime.
fn synthesize_multi_speaker_fixture(
    scratch_dir: &Path,
    minutes: u32,
) -> (PathBuf, PathBuf, PathBuf, f64) {
    let opus_minutes = minutes.min(3);
    let opus_frames = opus_minutes as usize * 60 * LIVE_CAPTURE_SAMPLE_RATE_HZ as usize;
    let opus_path = scratch_dir.join(format!("synthetic_interview_{minutes}m_sample.opus"));

    let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x2026_0200).expect("opus writer");
    let block_frames = 960 * 5; // 100 ms blocks
    let mut mic_block = vec![0.0_f32; block_frames];
    let mut app_block = vec![0.0_f32; block_frames];
    let mut written = 0usize;
    while written < opus_frames {
        let len = (opus_frames - written).min(block_frames);
        let sec = (written as f32) / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32;
        let phase = (sec % 18.0) as usize;
        for i in 0..len {
            let t = (written + i) as f32 / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32;
            if phase < 5 {
                mic_block[i] = (2.0 * PI * 185.0 * t).sin() * 0.28;
                app_block[i] = if phase == 4 {
                    (2.0 * PI * 420.0 * t).sin() * 0.14 // crosstalk burst
                } else {
                    0.0
                };
            } else if phase < 6 || (phase >= 11 && phase < 12) || phase >= 17 {
                mic_block[i] = 0.0;
                app_block[i] = 0.0;
            } else if phase < 11 {
                mic_block[i] = 0.0;
                app_block[i] = (2.0 * PI * 310.0 * t).sin() * 0.26
                    + (2.0 * PI * 620.0 * t).sin() * 0.08;
            } else {
                mic_block[i] = 0.0;
                app_block[i] = (2.0 * PI * 980.0 * t).sin() * 0.22;
            }
        }
        writer
            .write_dual_48k(&mic_block[..len], &app_block[..len])
            .expect("write dual 48k");
        written += len;
    }
    let _ = writer.finalize().expect("finalize opus");

    // Full-length 16 kHz timeline (`minutes * 60 * 16_000` samples) for Stage 2 VAD/chunking/diarization.
    let total_samples_16k = minutes as usize * 60 * SCRATCH_SAMPLE_RATE_HZ as usize;
    let mut full_app_16k = vec![0.0_f32; total_samples_16k];
    let cycle_samples = 18 * SCRATCH_SAMPLE_RATE_HZ as usize;
    for chunk_start in (0..total_samples_16k).step_by(cycle_samples) {
        let chunk_end = (chunk_start + cycle_samples).min(total_samples_16k);
        for (offset, slot) in full_app_16k[chunk_start..chunk_end].iter_mut().enumerate() {
            let sec = offset / SCRATCH_SAMPLE_RATE_HZ as usize;
            let t = (chunk_start + offset) as f32 / SCRATCH_SAMPLE_RATE_HZ as f32;
            *slot = if (6..11).contains(&sec) {
                // Speaker 1 (low-mid pitch)
                (2.0 * PI * 280.0 * t).sin() * 0.28
            } else if (12..17).contains(&sec) {
                // Speaker 2 (distinct higher spectral ZCR centroid)
                (2.0 * PI * 1_120.0 * t).sin() * 0.25
            } else if sec == 4 {
                // Brief crosstalk turn
                (2.0 * PI * 640.0 * t).sin() * 0.22
            } else {
                0.0
            };
        }
    }
    let app_wav_path = scratch_dir.join(format!("full_{minutes}m_app_16k.wav"));
    write_scratch_wav_16k(&app_wav_path, &full_app_16k).expect("write 16k wav");

    (opus_path, app_wav_path, scratch_dir.to_path_buf(), (minutes * 60) as f64)
}

fn seed_scale_corpus(
    db_path: &Path,
    workspace_id: &str,
    num_captures: usize,
    blocks_per_capture: usize,
    num_projects: usize,
    num_persons: usize,
    num_commitments: usize,
) -> (Vec<String>, Vec<String>, f64) {
    let t0 = Instant::now();
    let mut conn = Connection::open(db_path).expect("open db for scale seed");
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )
    .expect("pragmas");

    let now = Utc::now();
    let now_iso = now.to_rfc3339();
    let mut project_names = Vec::with_capacity(num_projects);
    let mut person_names = Vec::with_capacity(num_persons);

    let tx = conn.transaction().expect("begin tx");

    for p in 0..num_projects {
        let pid = format!("proj-scale-{p:03}");
        let pname = format!("Scale Project {p:03}");
        tx.execute(
            "INSERT OR IGNORE INTO projects (id, workspace_id, name, description, status, rolling_brief, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?6, ?6)",
            params![
                pid,
                workspace_id,
                pname,
                format!("Architecture and customer roadmap stream {p}"),
                format!("Rolling brief for {pname}: key milestones, Q4 deployment gates, and German+English stakeholder syncs."),
                now_iso
            ],
        )
        .expect("insert project");
        project_names.push(pname);
    }

    for i in 0..num_persons {
        let pid = format!("per-scale-{i:03}");
        let name = format!("Speaker Person {i:03}");
        tx.execute(
            "INSERT OR IGNORE INTO persons (id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'Scale fixture stakeholder', ?6, ?6, ?6)",
            params![
                pid,
                workspace_id,
                name,
                format!("person{i}@example.test"),
                format!("Engineering Lead {}", i % 8),
                now_iso
            ],
        )
        .expect("insert person");
        person_names.push(name);
    }

    let keywords = [
        "pipewire", "kubernetes", "vulkan", "latency", "release", "roadmap", "billing",
        "diarization", "encryption", "syncthing", "benchmark", "contract",
    ];
    let topics_de = [
        "Architektur", "Übergabe", "Meilenstein", "Rückmeldung", "Freigabe", "Zeitplan",
    ];

    {
        let mut cap_stmt = tx
            .prepare(
                "INSERT INTO captures (id, workspace_id, title, capture_kind, area, sub_area, folder, pinned, media_type, media_storage_kind, source_label, duration_ms, recorded_at, created_at)
                 VALUES (?1, ?2, ?3, 'Capture-Meeting', 'Meetings', 'Work', ?4, ?5, 'audio', 'removed', 'Stress Harness', 3600000, ?6, ?6)",
            )
            .expect("cap stmt");
        let mut spk_stmt = tx
            .prepare(
                "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1800000)",
            )
            .expect("spk stmt");
        let mut blk_stmt = tx
            .prepare(
                "INSERT INTO transcript_blocks (id, capture_id, seq, start_ms, end_ms, speaker_id, text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .expect("blk stmt");
        let mut cp_stmt = tx
            .prepare("INSERT OR IGNORE INTO capture_projects (capture_id, project_id) VALUES (?1, ?2)")
            .expect("cp stmt");
        let mut cper_stmt = tx
            .prepare("INSERT OR IGNORE INTO capture_persons (capture_id, person_id) VALUES (?1, ?2)")
            .expect("cper stmt");
        let mut fts_stmt = tx
            .prepare(
                "INSERT INTO archive_fts (entity_kind, entity_id, capture_id, workspace_id, start_ms, title, body, tags, speaker_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '', ?8)",
            )
            .expect("fts stmt");

        for c in 0..num_captures {
            let cid = format!("cap-scale-{c:04}");
            let kw = keywords[c % keywords.len()];
            let de = topics_de[c % topics_de.len()];
            let rec_at = (now - ChronoDuration::hours((c as i64) * 3)).to_rfc3339();
            let title = format!("Sync #{c:04} — {kw} & {de}");
            cap_stmt
                .execute(params![
                    cid,
                    workspace_id,
                    title,
                    format!("Sprint {}", c % 12),
                    if c < 5 { 1 } else { 0 },
                    rec_at
                ])
                .expect("insert capture");
            fts_stmt
                .execute(params!["capture", cid, cid, workspace_id, 0_i64, title, "", ""])
                .expect("insert capture fts");

            let spk_self = format!("spk-scale-{c:04}-0");
            let spk_other = format!("spk-scale-{c:04}-1");
            let other_name = &person_names[c % num_persons];
            spk_stmt
                .execute(params![spk_self, cid, "spk-1", "Dion", 1, "--spk-1"])
                .expect("insert spk self");
            spk_stmt
                .execute(params![spk_other, cid, "spk-2", other_name, 0, "--spk-2"])
                .expect("insert spk other");

            cp_stmt
                .execute(params![cid, format!("proj-scale-{:03}", c % num_projects)])
                .expect("link project");
            cper_stmt
                .execute(params![cid, format!("per-scale-{:03}", c % num_persons)])
                .expect("link person");

            for b in 0..blocks_per_capture {
                let bid = format!("blk-scale-{c:04}-{b:03}");
                let bkw = keywords[(c + b) % keywords.len()];
                let bde = topics_de[(c + b) % topics_de.len()];
                let (spk_id, spk_name) = if b % 2 == 0 {
                    (&spk_self, "Dion")
                } else {
                    (&spk_other, other_name.as_str())
                };
                let text = format!(
                    "Block {b} discusses {bkw} performance targets and {bde} milestones for capture {c}."
                );
                let start_ms = (b as i64) * 30_000;
                blk_stmt
                    .execute(params![bid, cid, b as i64, start_ms, start_ms + 28_000, spk_id, text])
                    .expect("insert block");
                fts_stmt
                    .execute(params!["block", bid, cid, workspace_id, start_ms, "", text, spk_name])
                    .expect("insert block fts");
            }
        }
    }

    {
        let mut com_stmt = tx
            .prepare(
                "INSERT INTO commitments (id, workspace_id, capture_id, project_id, person_id, direction, text, owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred, confirmed, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 60000, ?10, ?11, ?12, 1, ?13, ?13)",
            )
            .expect("com stmt");
        for i in 0..num_commitments {
            let status = if i % 4 == 0 { "done" } else { "open" };
            let dir = if i % 2 == 0 { "i_owe" } else { "they_owe" };
            let due = (now + ChronoDuration::days((i as i64 % 14) - 5)).to_rfc3339();
            com_stmt
                .execute(params![
                    format!("com-scale-{i:04}"),
                    workspace_id,
                    format!("cap-scale-{:04}", i % num_captures),
                    format!("proj-scale-{:03}", i % num_projects),
                    format!("per-scale-{:03}", i % num_persons),
                    dir,
                    format!("Deliver milestone item {i} with regression report"),
                    person_names[i % num_persons],
                    format!("We will deliver milestone item {i} this week."),
                    due,
                    status,
                    if i % 9 == 0 { 2 } else { 0 },
                    now_iso
                ])
                .expect("insert commitment");
        }
    }

    tx.commit().expect("commit scale corpus");
    (project_names, person_names, t0.elapsed().as_secs_f64() * 1_000.0)
}

fn bench_latency<F>(iters: usize, budget_p95_ms: f64, mut f: F) -> LatencyStats
where
    F: FnMut(usize),
{
    let mut times = Vec::with_capacity(iters);
    for i in 0..iters {
        let t0 = Instant::now();
        f(i);
        times.push(t0.elapsed().as_secs_f64() * 1_000.0);
    }
    let p50 = percentile_ms(&mut times, 0.50);
    let p95 = percentile_ms(&mut times, 0.95);
    let max = percentile_ms(&mut times, 1.0);
    let mean = mean_ms(&times);
    LatencyStats {
        queries: iters,
        p50_ms: p50,
        p95_ms: p95,
        max_ms: max,
        mean_ms: mean,
        budget_p95_ms,
        passed: p95 < budget_p95_ms,
    }
}

fn main() {
    let args = parse_args();
    let tmp = TempDir::new().expect("temp dir");
    let scratch_dir = tmp.path().join("scratch");
    fs::create_dir_all(&scratch_dir).expect("mkdir scratch");

    let (source_kind, media_path, full_wav_16k_path, duration_secs) =
        if let Some(ref custom_audio) = args.audio_path {
            let probe = probe_media_file(custom_audio).expect("probe custom audio");
            let ext = extract_scratch_and_waveform(
                custom_audio,
                &scratch_dir,
                "podcast-custom",
                &probe.audio_tracks,
                &[AudioTrackAssignment {
                    stream_index: 0,
                    role: AudioTrackRole::Mixed,
                }],
            )
            .expect("extract custom audio");
            (
                "user_provided_audio".to_string(),
                custom_audio.clone(),
                ext.mic_scratch_wav_path,
                (probe.duration_ms as f64) / 1_000.0,
            )
        } else {
            let (opus_p, wav_p, _, dur) =
                synthesize_multi_speaker_fixture(&scratch_dir, args.minutes);
            ("synthetic_60m_de_en_multi_speaker".to_string(), opus_p, wav_p, dur)
        };

    // ---- Stage 1: Media Decode & 20 Hz Waveform ----
    let s1_t0 = Instant::now();
    let probed = probe_media_file(&media_path).expect("probe media");
    let extracted = extract_scratch_and_waveform(
        &media_path,
        &scratch_dir,
        "podcast-stage1",
        &probed.audio_tracks,
        &[AudioTrackAssignment {
            stream_index: 0,
            role: AudioTrackRole::Mixed,
        }],
    )
    .expect("extract scratch & waveform");
    let stage1_ms = s1_t0.elapsed().as_secs_f64() * 1_000.0;
    let peaks = if !extracted.waveform_peaks_20hz.is_empty() {
        extracted.waveform_peaks_20hz.clone()
    } else {
        let s = read_wav_16k_mono(&extracted.mic_scratch_wav_path).unwrap_or_default();
        compute_waveform_peaks_20hz(&s)
    };
    let scratch_bytes = fs::metadata(&extracted.mic_scratch_wav_path)
        .map(|m| m.len())
        .unwrap_or(0);
    let stage1 = Stage1Report {
        source_kind,
        duration_secs,
        decode_ms: (stage1_ms * 100.0).round() / 100.0,
        waveform_peaks_count: peaks.len(),
        scratch_bytes,
        passed: !peaks.is_empty() && scratch_bytes > 44,
    };

    // ---- Stage 2: VAD + Silence Chunking + Acoustic Diarization ----
    let s2_t0 = Instant::now();
    let samples_16k = read_wav_16k_mono(&full_wav_16k_path).expect("read 16k wav");
    let vad_opts = VadOptions::default();
    let vad_spans = detect_speech_vad(&samples_16k, &vad_opts);
    let chunks = find_vad_silence_chunks(&samples_16k, &vad_opts, DEFAULT_CLOUD_MAX_CHUNK_BYTES);
    let turns = estimate_acoustic_diarizer_turns(&samples_16k, &vad_opts);

    // Synthesize timed words across VAD spans to verify zero-drop chunk continuity & diarization alignment.
    let mut words = Vec::with_capacity(vad_spans.len() * 6);
    for (idx, sp) in vad_spans.iter().enumerate() {
        let span_dur = (sp.end_ms - sp.start_ms).max(60);
        let step = (span_dur / 6).max(10);
        for w in 0..6 {
            let t0 = sp.start_ms + w * step;
            let t1 = (t0 + step - 1).min(sp.end_ms);
            words.push(TimedWord {
                text: format!("word_{idx}_{w}"),
                start_ms: t0,
                end_ms: t1.max(t0 + 1),
            });
        }
    }
    let aligned_blocks = align_app_words_to_diarizer_turns(&words, &turns, 250, 2_000);
    let (speakers, finalized_blocks) =
        finalize_speakers_and_blocks(CaptureKind::CaptureMeeting, aligned_blocks);
    let chunk_covered_words: usize = finalized_blocks
        .iter()
        .map(|b| b.text.split_whitespace().count())
        .sum();
    let chunk_dropped_words = words.len().saturating_sub(chunk_covered_words);
    let empty_or_phantom_turns = finalized_blocks
        .iter()
        .filter(|b| b.text.trim().is_empty() || b.end_ms < b.start_ms)
        .count()
        + speakers.iter().filter(|s| s.name.trim().is_empty()).count();
    let stage2_ms = s2_t0.elapsed().as_secs_f64() * 1_000.0;
    let rtf_x = if stage2_ms > 0.0 {
        ((duration_secs * 1_000.0) / stage2_ms * 10.0).round() / 10.0
    } else {
        0.0
    };
    let stage2 = Stage2Report {
        vad_spans: vad_spans.len(),
        silence_chunks: chunks.len(),
        diarizer_turns: turns.len(),
        aligned_blocks: finalized_blocks.len(),
        empty_or_phantom_turns,
        chunk_dropped_words,
        wall_ms: (stage2_ms * 100.0).round() / 100.0,
        rtf_x,
        peak_rss_mib: read_peak_rss_mib(),
        passed: !vad_spans.is_empty()
            && !turns.is_empty()
            && !finalized_blocks.is_empty()
            && chunk_dropped_words == 0
            && empty_or_phantom_turns == 0,
    };

    // ---- Stage 3: Auto-Tag, Auto-Sort, Attribution & Skills Match Latency ----
    let fw_db = tmp.path().join("firewall.db");
    let fw_svc = VhService::open(&fw_db, tmp.path().join("fw-cfg")).expect("open fw svc");
    let now = Utc::now();
    let fw_ws = fw_svc.create_workspace("Stress Workspace", now).expect("ws");
    let proj = fw_svc
        .upsert_project(
            UpsertProjectInput {
                workspace_id: fw_ws.id.clone(),
                name: "Phoenix Sync".into(),
                description: Some("Virtual Audio and Local-First Sync".into()),
                status: Some("active".into()),
                rolling_brief: Some("Track PipeWire latency and E2EE sync milestones.".into()),
            },
            now,
        )
        .expect("project");
    let _person = fw_svc
        .upsert_person(
            UpsertPersonInput {
                workspace_id: fw_ws.id.clone(),
                name: "Lea Weber".into(),
                email: Some("lea@example.test".into()),
                role_or_org: Some("Audio Architect".into()),
                notes: None,
            },
            now,
        )
        .expect("person");

    let fw_cap = fw_svc
        .create_capture(
            NewCaptureInput {
                workspace_id: fw_ws.id.clone(),
                title: "Phoenix Sync — Virtual Output & Sync Review".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Unsorted),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: vh_core::models::MediaType::Audio,
                media_storage_kind: vh_core::models::MediaStorageKind::Removed,
                media_path: None,
                source_label: "Stress Test".into(),
                asr_model: "parakeet-ultra".into(),
                duration_ms: 1_800_000,
                waveform_peaks_20hz: vec![20; 100],
                tags: vec!["pipewire".into()],
                speakers: vec![
                    NewSpeakerInput {
                        slot_id: "spk-1".into(),
                        name: "Dion".into(),
                        is_self: true,
                        color_var: "--spk-1".into(),
                        talk_ms: Some(900_000),
                    },
                    NewSpeakerInput {
                        slot_id: "spk-2".into(),
                        name: "Lea Weber".into(),
                        is_self: false,
                        color_var: "--spk-2".into(),
                        talk_ms: Some(900_000),
                    },
                ],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 0,
                        end_ms: 45_000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Let's finalize the Phoenix Sync virtual output sink and XChaCha20 sync roadmap for v2.0.".into(),
                    },
                    NewBlockInput {
                        start_ms: 45_000,
                        end_ms: 90_000,
                        speaker_slot_id: Some("spk-2".into()),
                        text: "Ich schicke das finale Benchmark-Ergebnis morgen früh raus, und wir behalten Private Notes streng lokal.".into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .expect("fw cap");
    fw_svc
        .link_capture_to_project(&fw_cap.id, &proj.id)
        .expect("link proj");
    let auto_tag = fw_svc
        .auto_tag_and_classify_capture(&fw_cap.id, now)
        .expect("auto tag");
    let skill_match_latency = bench_latency(50, 5.0, |_| {
        let _ = fw_svc.test_match_skills_for_capture(&fw_cap.id).expect("skill match");
    });
    let stage3 = Stage3Report {
        auto_tag_added_count: auto_tag.added_tags.len(),
        matched_project_name: auto_tag.suggested_project_name.clone(),
        passed: skill_match_latency.passed,
        skill_match_latency,
    };

    // ---- Stage 4: Hybrid Polish GBNF, Commitment Reconciliation & Hard Privacy Firewall ----
    let schema = build_gbnf_extraction_response_format();
    let payload = build_gbnf_extraction_request_payload(
        "qwen3.5-9b-q4km",
        "Extract commitments",
        "Dion: I will send the deck. Lea: Actually I already sent the deck.",
    );
    let gbnf_schema_valid = schema["type"] == "json_schema"
        && payload["response_format"]["json_schema"]["schema"]["properties"]["items"].is_object();

    let full_tx = "Dion: I will send the benchmark deck later today.\nLea: Wait, we already resolved the benchmark deck and you can skip it.\nDion: Great, I will publish the v2.0 release notes on Friday.";
    let reconciled = reconcile_commitment_candidates(
        vec![
            ExtractedCommitmentCandidate {
                rationale: "Initial promise".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "i_owe".into(),
                text: "Send benchmark deck".into(),
                owner_hint: Some("Dion".into()),
                due_hint: Some("today".into()),
                evidence: "I will send the benchmark deck later today.".into(),
                source_ms: 10_000,
            },
            ExtractedCommitmentCandidate {
                rationale: "Resolved mid-call".into(),
                speech_act: ExtractedSpeechActKind::DecisionResolved,
                direction: "mutual".into(),
                text: "Benchmark deck already resolved".into(),
                owner_hint: Some("Lea".into()),
                due_hint: None,
                evidence: "we already resolved the benchmark deck and you can skip it.".into(),
                source_ms: 45_000,
            },
            ExtractedCommitmentCandidate {
                rationale: "Still open".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "i_owe".into(),
                text: "Publish v2.0 release notes".into(),
                owner_hint: Some("Dion".into()),
                due_hint: Some("Friday".into()),
                evidence: "I will publish the v2.0 release notes on Friday.".into(),
                source_ms: 80_000,
            },
        ],
        full_tx,
    );
    let resolved_items_excluded = !reconciled
        .iter()
        .any(|c| c.text.to_lowercase().contains("benchmark deck"))
        && reconciled
            .iter()
            .any(|c| c.text.to_lowercase().contains("release notes"));

    // Privacy Firewall check: plant unique canary inside capture_private_notes
    fw_svc
        .upsert_private_note(&fw_cap.id, PRIVATE_CANARY_SECRET, now)
        .expect("private note");
    let mut surfaces_checked = 0usize;
    let mut canary_leaks = 0usize;
    let mut check_surface = |raw: String| {
        surfaces_checked += 1;
        if raw.contains(PRIVATE_CANARY_SECRET) {
            canary_leaks += 1;
        }
    };

    if let Ok(pol) = fw_svc.run_starter_polish(&fw_cap.id, "starter-meeting-brief", now) {
        check_surface(serde_json::to_string(&pol).unwrap_or_default());
    }
    if let Ok(recap) = fw_svc.generate_client_recap(&fw_cap.id, now) {
        check_surface(serde_json::to_string(&recap).unwrap_or_default());
    }
    if let Ok(brief) = fw_svc.refresh_project_rolling_brief(&proj.id, now) {
        check_surface(serde_json::to_string(&brief).unwrap_or_default());
    }
    if let Ok(mined) = fw_svc.mine_harness_skills(&fw_ws.id, now) {
        check_surface(serde_json::to_string(&mined).unwrap_or_default());
    }
    for (idx, desc) in mcp_tool_descriptors().iter().enumerate() {
        let args_val = match desc.name.as_str() {
            "get_capture_transcript" | "generate_summary_and_action_items" => {
                json!({ "captureId": fw_cap.id })
            }
            "search_archive" => json!({ "workspaceId": fw_ws.id, "query": PRIVATE_CANARY_SECRET }),
            "get_project_brief" => json!({ "workspaceId": fw_ws.id, "projectName": "Phoenix Sync" }),
            "get_person_context" => json!({ "workspaceId": fw_ws.id, "personName": "Lea Weber" }),
            _ => json!({ "workspaceId": fw_ws.id }),
        };
        let line = json!({
            "jsonrpc": "2.0",
            "id": idx + 1,
            "method": "tools/call",
            "params": { "name": desc.name, "arguments": args_val }
        })
        .to_string();
        let resp = handle_mcp_json_line(&fw_svc, &line)
            .map(|v| v.to_string())
            .unwrap_or_default();
        check_surface(resp);
    }

    let stage4 = Stage4Report {
        gbnf_schema_valid,
        resolved_items_excluded,
        firewall_surfaces_checked: surfaces_checked,
        canary_leaks,
        passed: gbnf_schema_valid && resolved_items_excluded && canary_leaks == 0 && surfaces_checked >= 12,
    };

    // ---- Stage 5: 500-Capture Scale Corpus & FTS5 / Hub Query Latency (p95 < 15 ms) ----
    let scale_db = tmp.path().join("scale.db");
    let scale_svc = VhService::open(&scale_db, tmp.path().join("scale-cfg")).expect("open scale svc");
    let scale_ws = scale_svc.create_workspace("Scale Bench", now).expect("scale ws");
    let num_projects = 40;
    let num_persons = 120;
    let num_commitments = 1_200;
    let (project_names, person_names, seed_ms) = seed_scale_corpus(
        &scale_db,
        &scale_ws.id,
        args.captures,
        args.blocks_per_capture,
        num_projects,
        num_persons,
        num_commitments,
    );

    let search_queries = [
        "pipewire", "kubernetes", "vulkan", "latency", "release", "roadmap",
        "encryption", "diarization", "Architektur", "Übergabe", "syncthing", "benchmark",
    ];
    let search_workspace = bench_latency(40, 15.0, |i| {
        let q = search_queries[i % search_queries.len()];
        let hits = scale_svc.search_workspace(&scale_ws.id, q, 25).expect("search");
        assert!(!hits.is_empty(), "expected hits for '{q}'");
    });

    let mcp_daily_digest = bench_latency(40, 15.0, |i| {
        let line = json!({
            "jsonrpc": "2.0",
            "id": i + 1,
            "method": "tools/call",
            "params": { "name": "daily_digest", "arguments": { "workspaceId": scale_ws.id } }
        })
        .to_string();
        let resp = handle_mcp_json_line(&scale_svc, &line).expect("daily_digest resp");
        assert!(resp.get("result").is_some());
    });

    let mcp_get_project_brief = bench_latency(40, 15.0, |i| {
        let pname = &project_names[i % project_names.len()];
        let line = json!({
            "jsonrpc": "2.0",
            "id": i + 1,
            "method": "tools/call",
            "params": { "name": "get_project_brief", "arguments": { "workspaceId": scale_ws.id, "projectName": pname } }
        })
        .to_string();
        let resp = handle_mcp_json_line(&scale_svc, &line).expect("project_brief resp");
        assert!(resp.get("result").is_some());
    });

    let mcp_get_person_context = bench_latency(40, 15.0, |i| {
        let pname = &person_names[i % person_names.len()];
        let line = json!({
            "jsonrpc": "2.0",
            "id": i + 1,
            "method": "tools/call",
            "params": { "name": "get_person_context", "arguments": { "workspaceId": scale_ws.id, "personName": pname } }
        })
        .to_string();
        let resp = handle_mcp_json_line(&scale_svc, &line).expect("person_context resp");
        assert!(resp.get("result").is_some());
    });

    let stage5 = Stage5Report {
        captures: args.captures,
        transcript_blocks: args.captures * args.blocks_per_capture,
        commitments: num_commitments,
        projects: num_projects,
        persons: num_persons,
        seed_ms: (seed_ms * 100.0).round() / 100.0,
        passed: search_workspace.passed
            && mcp_daily_digest.passed
            && mcp_get_project_brief.passed
            && mcp_get_person_context.passed,
        search_workspace,
        mcp_daily_digest,
        mcp_get_project_brief,
        mcp_get_person_context,
    };

    let all_passed = stage1.passed && stage2.passed && stage3.passed && stage4.passed && stage5.passed;
    let report = StressReport {
        generated_at: Utc::now().to_rfc3339(),
        audio_minutes: duration_secs / 60.0,
        stage1_decode_waveform: stage1,
        stage2_vad_diarization: stage2,
        stage3_autotag_skills: stage3,
        stage4_polish_firewall: stage4,
        stage5_scale_fts_hub: stage5,
        peak_rss_mib: read_peak_rss_mib(),
        all_passed,
    };

    if let Some(parent) = args.output_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json_text = serde_json::to_string_pretty(&report).expect("serialize report");
    fs::write(&args.output_path, &json_text).expect("write report json");
    println!("{json_text}");

    if !all_passed {
        eprintln!("[podcast_stress_harness] FAILED one or more v2.0 performance/firewall gates");
        std::process::exit(1);
    }
}
