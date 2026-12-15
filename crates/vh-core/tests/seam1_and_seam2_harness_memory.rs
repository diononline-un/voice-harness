use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use vh_core::calendar::EnvOrMemorySecretStore;
use vh_core::context::{
    estimate_tokens, AddWorkspaceContextSourceInput, ContextSourceKind,
    MAX_WORKSPACE_CONTEXT_TOKENS,
};
use vh_core::error::VhResult;
use vh_core::media::{write_scratch_wav_16k, SCRATCH_SAMPLE_RATE_HZ};
use vh_core::memory::{
    ConfirmMemoryCardInput, HarnessVocabStatus, UpsertHarnessVocabInput,
};
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
    NewSpeakerInput, WordAnchor,
};
use vh_core::polish::RunPolishRequest;
use vh_core::traits::{
    LlmCompletionRequest, LlmCompletionResponse, LlmProvider, SecretStore, TranscriptionBackend,
    TranscriptionOutput, TranscriptionRequest,
};
use vh_core::transcription::{
    CloudSttConfig, CloudSttProvider, EnqueueTranscriptionInput, JobProcessOutcome,
    LocalComputeTarget, TranscriptionBackendMode, TranscriptionTargetSelection,
};
use vh_core::VhService;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 17, 0, 0).unwrap()
}

struct StaticJsonLlmProvider {
    response_json: String,
}

#[async_trait]
impl LlmProvider for StaticJsonLlmProvider {
    fn provider_id(&self) -> &str {
        "mock-byok"
    }

    async fn complete(&self, request: LlmCompletionRequest) -> VhResult<LlmCompletionResponse> {
        Ok(LlmCompletionResponse {
            provider_id: self.provider_id().to_string(),
            model: request.model,
            content: self.response_json.clone(),
            tokens_used: 512,
        })
    }
}

struct RecordingTranscriptionBackend {
    observed_requests: Mutex<Vec<TranscriptionRequest>>,
}

impl RecordingTranscriptionBackend {
    fn new() -> Self {
        Self {
            observed_requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<TranscriptionRequest> {
        self.observed_requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl TranscriptionBackend for RecordingTranscriptionBackend {
    fn backend_id(&self) -> &str {
        "recording-mock-stt"
    }

    async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput> {
        self.observed_requests.lock().unwrap().push(request.clone());
        Ok(TranscriptionOutput {
            model_label: format!("{} · Q8_0 (CPU)", request.model_id),
            rtf_x: 36.5,
            peak_rss_mib: 640,
            speakers: Vec::new(),
            blocks: vec![NewBlockInput {
                start_ms: 0,
                end_ms: 2_000,
                speaker_slot_id: None,
                text: format!(
                    "Transcribed with hints: {}",
                    request.vocabulary_hints.join(", ")
                ),
            }],
        })
    }
}

fn run_git(repo_dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "Dion")
        .env("GIT_AUTHOR_EMAIL", "dion@example.com")
        .env("GIT_COMMITTER_NAME", "Dion")
        .env("GIT_COMMITTER_EMAIL", "dion@example.com")
        .output()
        .expect("git command should execute in headless VM");
    assert!(
        out.status.success(),
        "git {:?} failed in {:?}: {}",
        args,
        repo_dir,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn manual_word_correction_enqueues_pending_memory_card_with_audio_snippet_and_skips_trivial_edits() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let ws = svc.create_workspace("Ryoku Shell", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Hyprland Status Bar Architecture".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Shure MV7".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 30_000,
                waveform_peaks_20hz: vec![24, 52, 76, 61],
                tags: vec!["shell".into()],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 10_000,
                    end_ms: 24_000,
                    speaker_slot_id: None,
                    text: "Today we tested rioku bar widgets on Wayland. Everything rendered fast."
                        .into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let blk_id = cap.blocks[0].id.clone();

    // Set explicit ASR word timestamps so "rioku" sits at [14_200, 14_800]
    svc.set_transcript_block_words(
        &blk_id,
        &[
            WordAnchor {
                text: "Today".into(),
                start_ms: 10_000,
                end_ms: 11_000,
            },
            WordAnchor {
                text: "we".into(),
                start_ms: 11_000,
                end_ms: 12_000,
            },
            WordAnchor {
                text: "tested".into(),
                start_ms: 12_000,
                end_ms: 14_200,
            },
            WordAnchor {
                text: "rioku".into(),
                start_ms: 14_200,
                end_ms: 14_800,
            },
            WordAnchor {
                text: "bar".into(),
                start_ms: 14_800,
                end_ms: 15_500,
            },
            WordAnchor {
                text: "widgets".into(),
                start_ms: 15_500,
                end_ms: 17_000,
            },
            WordAnchor {
                text: "on".into(),
                start_ms: 17_000,
                end_ms: 17_600,
            },
            WordAnchor {
                text: "Wayland.".into(),
                start_ms: 17_600,
                end_ms: 19_000,
            },
            WordAnchor {
                text: "Everything".into(),
                start_ms: 19_200,
                end_ms: 21_000,
            },
            WordAnchor {
                text: "rendered".into(),
                start_ms: 21_000,
                end_ms: 22_500,
            },
            WordAnchor {
                text: "fast.".into(),
                start_ms: 22_500,
                end_ms: 24_000,
            },
        ],
    )
    .unwrap();

    assert_eq!(
        svc.get_telemetry(&ws.id, None)
            .unwrap()
            .pending_memory_cards,
        0
    );

    // 1. Trivial punctuation-only edit must NOT enqueue noisy false-positive Memory Cards
    svc.update_transcript_block_text(
        &blk_id,
        "Today, we tested rioku bar widgets on Wayland! Everything rendered fast.",
    )
    .unwrap();
    assert_eq!(svc.list_memory_cards(&ws.id).unwrap().len(), 0);

    // Re-anchor words for the exact snippet assertion before correcting "rioku" -> "Ryoku"
    svc.set_transcript_block_words(
        &blk_id,
        &[
            WordAnchor {
                text: "Today,".into(),
                start_ms: 10_000,
                end_ms: 11_000,
            },
            WordAnchor {
                text: "we".into(),
                start_ms: 11_000,
                end_ms: 12_000,
            },
            WordAnchor {
                text: "tested".into(),
                start_ms: 12_000,
                end_ms: 14_200,
            },
            WordAnchor {
                text: "rioku".into(),
                start_ms: 14_200,
                end_ms: 14_800,
            },
            WordAnchor {
                text: "bar".into(),
                start_ms: 14_800,
                end_ms: 15_500,
            },
            WordAnchor {
                text: "widgets".into(),
                start_ms: 15_500,
                end_ms: 17_000,
            },
            WordAnchor {
                text: "on".into(),
                start_ms: 17_000,
                end_ms: 17_600,
            },
            WordAnchor {
                text: "Wayland!".into(),
                start_ms: 17_600,
                end_ms: 19_000,
            },
            WordAnchor {
                text: "Everything".into(),
                start_ms: 19_200,
                end_ms: 21_000,
            },
            WordAnchor {
                text: "rendered".into(),
                start_ms: 21_000,
                end_ms: 22_500,
            },
            WordAnchor {
                text: "fast.".into(),
                start_ms: 22_500,
                end_ms: 24_000,
            },
        ],
    )
    .unwrap();

    // 2. Manual proper-noun correction ("rioku" -> "Ryoku") enqueues a pending_card
    svc.update_transcript_block_text(
        &blk_id,
        "Today, we tested Ryoku bar widgets on Wayland! Everything rendered fast.",
    )
    .unwrap();

    let cards = svc.list_memory_cards(&ws.id).unwrap();
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert_eq!(card.status, HarnessVocabStatus::PendingCard);
    assert_eq!(card.wrong_variant, "rioku");
    assert_eq!(card.canonical_term, "Ryoku");
    assert_eq!(card.capture_id.as_deref(), Some(cap.id.as_str()));
    assert_eq!(
        card.capture_title.as_deref(),
        Some("Hyprland Status Bar Architecture")
    );
    assert_eq!(card.block_id.as_deref(), Some(blk_id.as_str()));

    // Snippet should pad ~1.5s around [14_200, 14_800] -> [12_700, 16_300]
    let s_ms = card.start_ms.expect("start_ms populated");
    let e_ms = card.end_ms.expect("end_ms populated");
    assert!(
        (12_000..=14_200).contains(&s_ms),
        "Expected padded snippet start near 12700ms, got {s_ms}"
    );
    assert!(
        (14_800..=17_000).contains(&e_ms),
        "Expected padded snippet end near 16300ms, got {e_ms}"
    );
    assert!(e_ms > s_ms);

    let ctx = card
        .context_sentence
        .as_deref()
        .expect("context_sentence populated");
    assert!(
        ctx.contains("rioku"),
        "context_sentence should preserve spoken wrong_variant: {ctx}"
    );
    assert_eq!(
        card.candidates.first().map(String::as_str),
        Some("Ryoku"),
        "User's edited spelling must appear first in candidates"
    );

    // TelemetrySnapshot.pending_memory_cards must increment to 1
    let telem = svc.get_telemetry(&ws.id, None).unwrap();
    assert_eq!(telem.pending_memory_cards, 1);

    // 3. Whole-sentence rewrite must NOT enqueue noisy false positives
    svc.update_transcript_block_text(
        &blk_id,
        "Completely rewritten architectural summary covering totally different sentences and layout choices.",
    )
    .unwrap();
    assert_eq!(svc.list_memory_cards(&ws.id).unwrap().len(), 1);
}

#[tokio::test]
async fn post_polish_discrepancy_detection_from_llm_output_and_linked_glossary_enqueues_memory_cards() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let ws = svc.create_workspace("Linux Desktop", now).unwrap();

    // Create a linked project directory with GLOSSARY.md defining "Rashin" and "Ryoku"
    let proj_dir = tmp.path().join("ryoku-project");
    fs::create_dir_all(&proj_dir).unwrap();
    fs::write(
        proj_dir.join("GLOSSARY.md"),
        "# Ryoku Glossary\n\n**Rashin**:\nCompass-inspired companion indicator.\n\n**CachyOS**:\nArch-based Linux distribution.\n",
    )
    .unwrap();

    svc.add_workspace_context_source(
        AddWorkspaceContextSourceInput {
            workspace_id: ws.id.clone(),
            source_kind: ContextSourceKind::Directory,
            label: Some("ryoku-project".into()),
            path_or_content: proj_dir.to_string_lossy().into_owned(),
            token_budget: Some(1500),
        },
        now,
    )
    .unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Compass Needle & Kernel Tuning".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Discord".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 90_000,
                waveform_peaks_20hz: vec![30, 60, 75],
                tags: vec![],
                speakers: vec![NewSpeakerInput {
                    slot_id: "spk-1".into(),
                    name: "Dion".into(),
                    is_self: true,
                    color_var: "--spk-1".into(),
                    talk_ms: Some(90_000),
                }],
                blocks: vec![
                    NewBlockInput {
                        start_ms: 5_000,
                        end_ms: 40_000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "We tuned the PipeWire scheduler on cachyos for low-latency capture."
                            .into(),
                    },
                    NewBlockInput {
                        start_ms: 40_000,
                        end_ms: 82_000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Then we aligned the rashin compass mark with the companion seal."
                            .into(),
                    },
                ],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Mock LLM returns Polish Output using canonical "CachyOS" in summary/content_md
    // while linked GLOSSARY.md defines "Rashin".
    let mock_llm = StaticJsonLlmProvider {
        response_json: json!({
            "summary": "Tuned PipeWire scheduling on CachyOS and aligned the companion seal.",
            "content_md": "- Validated low-latency capture on CachyOS.\n- Kept spoken Transcript untouched.",
            "tasks": []
        })
        .to_string(),
    };

    svc.run_polish_profile_with_provider(
        RunPolishRequest {
            capture_id: cap.id.clone(),
            profile_id: "prof-meeting-distill".into(),
            provider_override: None,
            model_override: None,
        },
        Some(&mock_llm),
        now,
    )
    .await
    .unwrap();

    let cards = svc.list_memory_cards(&ws.id).unwrap();
    assert!(
        cards.iter().any(|c| {
            c.wrong_variant.eq_ignore_ascii_case("cachyos") && c.canonical_term == "CachyOS"
        }),
        "Expected pending Memory Card for cachyos -> CachyOS, got: {cards:?}"
    );
    assert!(
        cards.iter().any(|c| {
            c.wrong_variant.eq_ignore_ascii_case("rashin") && c.canonical_term == "Rashin"
        }),
        "Expected pending Memory Card for rashin -> Rashin from linked GLOSSARY.md, got: {cards:?}"
    );

    let telem = svc.get_telemetry(&ws.id, None).unwrap();
    assert_eq!(telem.pending_memory_cards, cards.len());
    assert!(telem.pending_memory_cards >= 2);
}

#[test]
fn confirm_memory_card_self_heals_workspace_isolates_other_workspaces_updates_fts_supports_revert_and_ignore_prevents_renag() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();

    let ws_a = svc.create_workspace("Workspace Alpha", now).unwrap();
    let ws_b = svc.create_workspace("Workspace Beta", now).unwrap();

    // Historical Capture #1 in Workspace Alpha (has "rioku" and "rashin")
    let cap_a1 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_a.id.clone(),
                title: "Alpha Session 1".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Journal),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 20_000,
                waveform_peaks_20hz: vec![20, 40, 60],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 1_000,
                    end_ms: 19_000,
                    speaker_slot_id: None,
                    text: "First note mentions rioku shell and rashin needle.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Historical Capture #2 in Workspace Alpha (also has "rioku" twice, including punctuation)
    let cap_a2 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_a.id.clone(),
                title: "Alpha Session 2".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 25_000,
                waveform_peaks_20hz: vec![25, 50, 75],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 2_000,
                    end_ms: 22_000,
                    speaker_slot_id: None,
                    text: "Second session compares rioku, plus RIOKU themes on Hyprland.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Capture #3 in Workspace Alpha where user manually corrects "rioku" -> "Ryoku"
    let cap_a3 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_a.id.clone(),
                title: "Alpha Session 3".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 15_000,
                waveform_peaks_20hz: vec![30, 50],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 15_000,
                    speaker_slot_id: None,
                    text: "Third session configuring rioku keybinds.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Capture in Workspace Beta (must NEVER be touched by Workspace Alpha self-healing!)
    let cap_b1 = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws_b.id.clone(),
                title: "Beta Isolated Capture".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Journal),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 12_000,
                waveform_peaks_20hz: vec![15, 35],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 12_000,
                    speaker_slot_id: None,
                    text: "Isolated workspace still spells rioku raw.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // Trigger pending card #1 ("rioku" -> "Ryoku") on cap_a3, and pending card #2 ("rashin" -> "Rashin") on cap_a1
    svc.update_transcript_block_text(
        &cap_a3.blocks[0].id,
        "Third session configuring Ryoku keybinds.",
    )
    .unwrap();
    svc.update_transcript_block_text(
        &cap_a1.blocks[0].id,
        "First note mentions rioku shell and Rashin needle.",
    )
    .unwrap();

    let pending = svc.list_memory_cards(&ws_a.id).unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(
        svc.get_telemetry(&ws_a.id, None)
            .unwrap()
            .pending_memory_cards,
        2
    );

    let rioku_card = pending
        .iter()
        .find(|c| c.wrong_variant.eq_ignore_ascii_case("rioku"))
        .unwrap();
    let rashin_card = pending
        .iter()
        .find(|c| c.wrong_variant.eq_ignore_ascii_case("rashin"))
        .unwrap();

    // 1. Confirm "rioku" -> "Ryoku" with 1-click self-healing across Workspace Alpha
    let confirm_res = svc
        .confirm_memory_card(
            ConfirmMemoryCardInput {
                card_id: rioku_card.id.clone(),
                canonical_term: Some("Ryoku".into()),
                self_heal: true,
            },
            now,
        )
        .unwrap();

    assert_eq!(confirm_res.entry.status, HarnessVocabStatus::Active);
    assert_eq!(confirm_res.entry.canonical_term, "Ryoku");
    assert_eq!(confirm_res.telemetry.pending_memory_cards, 1);
    assert_eq!(confirm_res.telemetry.vocab_term_count, 1);

    let heal_report = confirm_res.heal_report.expect("self-heal report returned");
    assert_eq!(heal_report.healed_capture_ids.len(), 2);
    assert_eq!(heal_report.total_replacements, 3); // 1 in cap_a1 + 2 in cap_a2

    // Verify cap_a1 and cap_a2 were healed and carry healed_history_json records
    let reloaded_a1 = svc.get_capture_detail(&cap_a1.id, now).unwrap();
    assert_eq!(
        reloaded_a1.blocks[0].text,
        "First note mentions Ryoku shell and Rashin needle."
    );
    assert_eq!(reloaded_a1.blocks[0].healed_history.len(), 1);
    assert_eq!(
        reloaded_a1.blocks[0].healed_history[0].wrong_variant,
        "rioku"
    );
    assert_eq!(
        reloaded_a1.blocks[0].healed_history[0].canonical_term,
        "Ryoku"
    );
    assert_eq!(
        reloaded_a1.blocks[0].healed_history[0].previous_text,
        "First note mentions rioku shell and Rashin needle."
    );

    let reloaded_a2 = svc.get_capture_detail(&cap_a2.id, now).unwrap();
    assert_eq!(
        reloaded_a2.blocks[0].text,
        "Second session compares Ryoku, plus Ryoku themes on Hyprland."
    );
    assert_eq!(reloaded_a2.blocks[0].healed_history.len(), 1);
    assert_eq!(reloaded_a2.blocks[0].healed_history[0].occurrences, 2);

    // Verify Workspace Beta was completely untouched!
    let reloaded_b1 = svc.get_capture_detail(&cap_b1.id, now).unwrap();
    assert_eq!(
        reloaded_b1.blocks[0].text,
        "Isolated workspace still spells rioku raw."
    );
    assert!(reloaded_b1.blocks[0].healed_history.is_empty());

    // Verify FTS5 search in Workspace Alpha now matches "Ryoku" across all 3 Captures!
    let ryoku_hits = svc.search_workspace(&ws_a.id, "Ryoku", 10).unwrap();
    assert_eq!(ryoku_hits.len(), 3);

    // 2. Revert healed block on cap_a2 and verify exact raw text ("rioku" / "RIOKU") + FTS5 update!
    let reverted_blk = svc
        .revert_transcript_block_heal(&reloaded_a2.blocks[0].id, None)
        .unwrap();
    assert_eq!(
        reverted_blk.text,
        "Second session compares rioku, plus RIOKU themes on Hyprland."
    );
    assert!(reverted_blk.healed_history.is_empty());

    let ryoku_hits_after_revert = svc.search_workspace(&ws_a.id, "Ryoku", 10).unwrap();
    assert_eq!(ryoku_hits_after_revert.len(), 2);
    let raw_rioku_hits = svc.search_workspace(&ws_a.id, "rioku", 10).unwrap();
    assert_eq!(raw_rioku_hits.len(), 1);
    assert_eq!(raw_rioku_hits[0].capture_id, cap_a2.id);

    // 3. Ignore "rashin" Memory Card and verify status = 'ignored' prevents duplicate re-nagging!
    let ignored = svc.ignore_memory_card(&rashin_card.id).unwrap();
    assert_eq!(ignored.status, HarnessVocabStatus::Ignored);
    assert_eq!(
        svc.get_telemetry(&ws_a.id, None)
            .unwrap()
            .pending_memory_cards,
        0
    );

    // Editing another occurrence of "rashin" -> "Rashin" must NOT re-nag with a new pending_card
    svc.update_transcript_block_text(
        &cap_a2.blocks[0].id,
        "Second session compares rashin indicator themes on Hyprland.",
    )
    .unwrap();
    svc.update_transcript_block_text(
        &cap_a2.blocks[0].id,
        "Second session compares Rashin indicator themes on Hyprland.",
    )
    .unwrap();
    assert_eq!(
        svc.list_memory_cards(&ws_a.id).unwrap().len(),
        0,
        "Ignored variant must never re-nag with duplicate pending Memory Cards"
    );
}

#[test]
fn linked_git_repo_and_durable_notes_index_glossary_readme_branch_and_commits_under_strict_4000_token_cap_and_inject_into_polish() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let ws = svc.create_workspace("Systems Engineering", now).unwrap();

    // Create a real temporary Git repository with branch, GLOSSARY.md, oversized README.md, and real commits
    let repo_dir = tmp.path().join("voice-harness-repo");
    fs::create_dir_all(&repo_dir).unwrap();
    run_git(&repo_dir, &["init"]);
    run_git(&repo_dir, &["checkout", "-b", "feat/hermes-memory"]);

    fs::write(
        repo_dir.join("GLOSSARY.md"),
        "# Project Glossary\n\n**Harness Memory**: Workspace-scoped vocabulary and linked repo context.\n**Rashin**: Geometric resonance needle.\n",
    )
    .unwrap();

    // Build an oversized README.md (> 30,000 chars / > 7,500 tokens) to test strict <= 4,000-token truncation
    let mut big_readme = String::from(
        "# Voice Harness Architecture\n\nLocal-first Linux PipeWire and CPU GGUF voice archive.\n\n",
    );
    for idx in 1..=600 {
        big_readme.push_str(&format!(
            "- Detailed subsystem specification line #{idx:03}: PipeWire passive link-factory routing and Wayland HTTP 206 byte-range scrubbing.\n"
        ));
    }
    fs::write(repo_dir.join("README.md"), &big_readme).unwrap();

    run_git(&repo_dir, &["add", "GLOSSARY.md", "README.md"]);
    run_git(
        &repo_dir,
        &["commit", "-m", "feat: initialize glossary and architecture docs"],
    );

    fs::write(repo_dir.join("NOTES.txt"), "second commit touch\n").unwrap();
    run_git(&repo_dir, &["add", "NOTES.txt"]);
    run_git(
        &repo_dir,
        &["commit", "-m", "fix: enforce 4000 token workspace context budget"],
    );

    // Attach Git repo + durable note + a missing directory (to verify graceful missing-path handling)
    let git_src = svc
        .add_workspace_context_source(
            AddWorkspaceContextSourceInput {
                workspace_id: ws.id.clone(),
                source_kind: ContextSourceKind::GitRepo,
                label: Some("voice-harness-repo".into()),
                path_or_content: repo_dir.to_string_lossy().into_owned(),
                token_budget: Some(3600),
            },
            now,
        )
        .unwrap();

    let _note_src = svc
        .add_workspace_context_source(
            AddWorkspaceContextSourceInput {
                workspace_id: ws.id.clone(),
                source_kind: ContextSourceKind::Note,
                label: Some("Team conventions".into()),
                path_or_content:
                    "Always prefer CPU/RAM Q8_0 speech inference by default on CachyOS workstations."
                        .into(),
                token_budget: Some(600),
            },
            now,
        )
        .unwrap();

    let missing_src = svc
        .add_workspace_context_source(
            AddWorkspaceContextSourceInput {
                workspace_id: ws.id.clone(),
                source_kind: ContextSourceKind::Directory,
                label: Some("moved-dir".into()),
                path_or_content: tmp
                    .path()
                    .join("does-not-exist-anywhere")
                    .to_string_lossy()
                    .into_owned(),
                token_budget: Some(500),
            },
            now,
        )
        .unwrap();

    // Add an active Harness Memory vocabulary term as well
    svc.upsert_harness_vocab(
        UpsertHarnessVocabInput {
            id: None,
            workspace_id: ws.id.clone(),
            wrong_variant: "rioku".into(),
            canonical_term: "Ryoku".into(),
            status: Some(HarnessVocabStatus::Active),
        },
        now,
    )
    .unwrap();

    let assembled = svc.assemble_workspace_context(&ws.id).unwrap();
    assert!(
        assembled.total_estimated_tokens <= MAX_WORKSPACE_CONTEXT_TOKENS,
        "Assembled context exceeded 4000 tokens: {}",
        assembled.total_estimated_tokens
    );
    assert!(
        estimate_tokens(&assembled.assembled_text) <= MAX_WORKSPACE_CONTEXT_TOKENS,
        "estimate_tokens(assembled_text) exceeded 4000: {}",
        estimate_tokens(&assembled.assembled_text)
    );
    assert!(
        assembled.assembled_text.chars().count() <= 16_000,
        "Assembled chars exceeded 16000: {}",
        assembled.assembled_text.chars().count()
    );
    assert!(assembled.was_truncated, "Oversized README should trigger clean truncation");

    // Must contain Git branch, commit titles, GLOSSARY.md, README.md lead, and durable note!
    assert!(assembled.assembled_text.contains("feat/hermes-memory"));
    assert!(assembled
        .assembled_text
        .contains("enforce 4000 token workspace context budget"));
    assert!(assembled
        .assembled_text
        .contains("initialize glossary and architecture docs"));
    assert!(assembled.assembled_text.contains("GLOSSARY.md"));
    assert!(assembled.assembled_text.contains("Rashin"));
    assert!(assembled
        .assembled_text
        .contains("Voice Harness Architecture"));
    assert!(assembled
        .assembled_text
        .contains("Always prefer CPU/RAM Q8_0 speech inference"));

    let git_preview = assembled
        .sources
        .iter()
        .find(|s| s.source.id == git_src.id)
        .unwrap();
    assert!(git_preview.reachable);
    assert_eq!(
        git_preview.git_branch.as_deref(),
        Some("feat/hermes-memory")
    );
    assert_eq!(git_preview.recent_commits.len(), 2);

    let missing_preview = assembled
        .sources
        .iter()
        .find(|s| s.source.id == missing_src.id)
        .unwrap();
    assert!(!missing_preview.reachable);

    // Remove the missing directory source and toggle test
    svc.remove_workspace_context_source(&missing_src.id).unwrap();
    assert_eq!(svc.list_workspace_context_sources(&ws.id).unwrap().len(), 2);
    assert_eq!(
        svc.get_telemetry(&ws.id, None)
            .unwrap()
            .context_source_count,
        2
    );

    // Verify build_polish_completion_request injects BOTH HARNESS MEMORY VOCABULARY and LINKED WORKSPACE CONTEXT
    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Context Injection Verification".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 10_000,
                waveform_peaks_20hz: vec![20, 40],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 10_000,
                    speaker_slot_id: None,
                    text: "Reviewing rioku companion needle integration.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    let (req, _, _) = svc
        .build_polish_completion_request(
            &cap.id,
            "prof-adr-draft",
            "deepseek",
            "deepseek-chat",
            now,
        )
        .unwrap();

    assert!(req.user_prompt.contains("HARNESS MEMORY VOCABULARY:"));
    assert!(req.user_prompt.contains("\"rioku\" -> \"Ryoku\""));
    assert!(req.user_prompt.contains("LINKED WORKSPACE CONTEXT:"));
    assert!(req.user_prompt.contains("feat/hermes-memory"));
    assert!(req
        .user_prompt
        .contains("Always prefer CPU/RAM Q8_0 speech inference"));
}

#[tokio::test]
async fn active_harness_memory_terms_are_automatically_injected_into_transcription_backend_and_cloud_stt_vocabulary_hints() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    secrets
        .set_secret("GROQ_API_KEY", "groq-vocab-test-key")
        .unwrap();
    secrets
        .set_secret("DEEPGRAM_API_KEY", "dg-vocab-test-key")
        .unwrap();

    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg"))
        .unwrap()
        .with_secret_store(secrets);
    let ws = svc.create_workspace("STT Vocab Injection", now).unwrap();

    // Curate active + ignored Harness Memory terms
    for (wrong, canonical, status) in [
        ("rioku", "Ryoku", HarnessVocabStatus::Active),
        ("cachy os", "CachyOS", HarnessVocabStatus::Active),
        ("maton", "Maton AI", HarnessVocabStatus::Active),
        ("ignored-raw", "IgnoredTerm", HarnessVocabStatus::Ignored),
    ] {
        svc.upsert_harness_vocab(
            UpsertHarnessVocabInput {
                id: None,
                workspace_id: ws.id.clone(),
                wrong_variant: wrong.into(),
                canonical_term: canonical.into(),
                status: Some(status),
            },
            now,
        )
        .unwrap();
    }

    // Write a short 16 kHz WAV with speech energy so VAD produces a valid chunk
    let sr = SCRATCH_SAMPLE_RATE_HZ as usize;
    let mut pcm = vec![0.0_f32; sr];
    for (i, sample) in pcm[1_600..14_000].iter_mut().enumerate() {
        let t = i as f32 / (sr as f32);
        *sample = 0.35 * (2.0 * std::f32::consts::PI * 220.0 * t).sin();
    }
    let wav_path = tmp.path().join("vocab_hint_16k.wav");
    write_scratch_wav_16k(&wav_path, &pcm).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Vocab Hint Capture".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "pending".into(),
                duration_ms: 1_000,
                waveform_peaks_20hz: vec![30, 60],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // 1. Verify custom/recording TranscriptionBackend receives active Harness Memory terms in TranscriptionRequest.vocabulary_hints!
    let recording_backend = Arc::new(RecordingTranscriptionBackend::new());
    svc.set_custom_transcription_backend(Some(recording_backend.clone()))
        .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            mic_scratch_wav_path: Some(wav_path.clone()),
            app_scratch_wav_path: None,
            override_selection: None,
            vocabulary_hints: vec!["PipeWire".into(), "ryoku".into()], // "ryoku" should deduplicate case-insensitively
            priority: 0,
        },
        now,
    )
    .unwrap();

    let outcome = svc.process_next_transcription_job(now).await.unwrap();
    assert!(matches!(outcome, JobProcessOutcome::Processed { .. }));

    let recorded = recording_backend.requests();
    assert_eq!(recorded.len(), 1);
    let hints = &recorded[0].vocabulary_hints;
    assert!(hints.iter().any(|h| h == "PipeWire"));
    assert!(
        hints.iter().any(|h| h.eq_ignore_ascii_case("Ryoku")),
        "Expected Ryoku in vocabulary_hints: {hints:?}"
    );
    assert!(
        hints.iter().any(|h| h == "CachyOS"),
        "Expected CachyOS in vocabulary_hints: {hints:?}"
    );
    assert!(
        hints.iter().any(|h| h == "Maton AI"),
        "Expected Maton AI in vocabulary_hints: {hints:?}"
    );
    assert!(
        !hints.iter().any(|h| h == "IgnoredTerm"),
        "Ignored terms must not be injected into vocabulary_hints: {hints:?}"
    );
    assert_eq!(
        hints
            .iter()
            .filter(|h| h.eq_ignore_ascii_case("Ryoku"))
            .count(),
        1,
        "Duplicate hints must be deduplicated case-insensitively: {hints:?}"
    );

    // 2. Clear custom backend and verify Cloud STT (Groq `prompt` + Deepgram `keywords`) receives learned Harness Memory terms over loopback HTTP!
    svc.set_custom_transcription_backend(None).unwrap();

    // Groq loopback verification
    let groq_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let groq_addr = groq_listener.local_addr().unwrap();
    let observed_groq_body = Arc::new(Mutex::new(String::new()));
    let observed_groq_clone = observed_groq_body.clone();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = groq_listener.accept().await {
            let mut buf = vec![0_u8; 65536];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            *observed_groq_clone.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = json!({ "text": "Ryoku on CachyOS" }).to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    svc.set_cloud_stt_config(
        CloudSttConfig::for_provider(CloudSttProvider::GroqWhisper)
            .with_endpoint(format!("http://{groq_addr}/v1/audio/transcriptions")),
    )
    .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            mic_scratch_wav_path: Some(wav_path.clone()),
            app_scratch_wav_path: None,
            override_selection: Some(TranscriptionTargetSelection {
                backend_mode: TranscriptionBackendMode::CloudStt,
                local_model_id: "parakeet-ultra-Q8_0".into(),
                compute_target: LocalComputeTarget::CpuOnly,
                cloud_provider: CloudSttProvider::GroqWhisper,
                cloud_model: "whisper-large-v3-turbo".into(),
                language_hint: Some("en".into()),
            }),
            vocabulary_hints: vec![],
            priority: 1,
        },
        now,
    )
    .unwrap();
    svc.process_next_transcription_job(now).await.unwrap();

    let groq_raw = observed_groq_body.lock().unwrap().clone();
    assert!(
        groq_raw.contains("name=\"prompt\"") && groq_raw.contains("Ryoku") && groq_raw.contains("CachyOS"),
        "Groq multipart body must forward learned Harness Memory terms in prompt field:\n{groq_raw}"
    );

    // Deepgram loopback verification
    let dg_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dg_addr = dg_listener.local_addr().unwrap();
    let observed_dg_req_line = Arc::new(Mutex::new(String::new()));
    let observed_dg_clone = observed_dg_req_line.clone();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = dg_listener.accept().await {
            let mut buf = vec![0_u8; 65536];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let first_line = String::from_utf8_lossy(&buf[..n])
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            *observed_dg_clone.lock().unwrap() = first_line;
            let body = json!({
                "results": { "channels": [{ "alternatives": [{ "transcript": "Ryoku on CachyOS", "words": [] }] }] }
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

    svc.set_cloud_stt_config(
        CloudSttConfig::for_provider(CloudSttProvider::Deepgram)
            .with_endpoint(format!("http://{dg_addr}/v1/listen")),
    )
    .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            mic_scratch_wav_path: Some(wav_path),
            app_scratch_wav_path: None,
            override_selection: Some(TranscriptionTargetSelection {
                backend_mode: TranscriptionBackendMode::CloudStt,
                local_model_id: "parakeet-ultra-Q8_0".into(),
                compute_target: LocalComputeTarget::CpuOnly,
                cloud_provider: CloudSttProvider::Deepgram,
                cloud_model: "nova-3".into(),
                language_hint: Some("en".into()),
            }),
            vocabulary_hints: vec![],
            priority: 1,
        },
        now,
    )
    .unwrap();
    svc.process_next_transcription_job(now).await.unwrap();

    let dg_line = observed_dg_req_line.lock().unwrap().clone();
    assert!(
        dg_line.contains("keywords=Ryoku") && dg_line.contains("keywords=CachyOS"),
        "Deepgram request query must forward learned Harness Memory terms as keywords: {dg_line}"
    );
}

#[tokio::test]
async fn multi_word_phrase_self_healing_and_structured_llm_memory_cards_json_work_end_to_end() {
    let tmp = TempDir::new().unwrap();
    let now = fixed_now();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let ws = svc.create_workspace("Phrase Healing Lab", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Calendar Bridge & Distro Notes".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Recordings),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Mic".into(),
                asr_model: "parakeet-ultra · Q8_0 (CPU)".into(),
                duration_ms: 40_000,
                waveform_peaks_20hz: vec![25, 50, 75],
                tags: vec![],
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 40_000,
                    speaker_slot_id: None,
                    text: "Syncing calendar via maton while benchmarking cachy os packages.".into(),
                }],
                suggested_destination: None,
                recorded_at: Some(now.to_rfc3339()),
            },
            now,
        )
        .unwrap();

    // LLM explicitly emits structured `memory_cards` JSON for "maton" -> "Maton AI"
    let mock_llm = StaticJsonLlmProvider {
        response_json: json!({
            "summary": "Configured Maton AI calendar bridge on CachyOS.",
            "content_md": "- Connected Maton AI gateway.\n- Verified CachyOS package build.",
            "tasks": [],
            "memory_cards": [
                {
                    "wrong_variant": "maton",
                    "canonical_term": "Maton AI",
                    "candidates": ["Maton AI", "Maton"],
                    "confidence": 0.91
                }
            ]
        })
        .to_string(),
    };

    svc.run_polish_profile_with_provider(
        RunPolishRequest {
            capture_id: cap.id.clone(),
            profile_id: "prof-clean-monologue".into(),
            provider_override: None,
            model_override: None,
        },
        Some(&mock_llm),
        now,
    )
    .await
    .unwrap();

    let cards = svc.list_memory_cards(&ws.id).unwrap();
    let maton_card = cards
        .iter()
        .find(|c| c.wrong_variant.eq_ignore_ascii_case("maton"))
        .expect("Expected explicit LLM memory_card for maton -> Maton AI");
    assert_eq!(maton_card.canonical_term, "Maton AI");

    let cachy_card = cards
        .iter()
        .find(|c| c.wrong_variant.eq_ignore_ascii_case("cachy os"))
        .expect("Expected 2-token compound discrepancy card for cachy os -> CachyOS");
    assert_eq!(cachy_card.canonical_term, "CachyOS");

    // Confirm both with self-healing and verify multi-word -> single-word and single-word -> multi-word healing!
    svc.confirm_memory_card(
        ConfirmMemoryCardInput {
            card_id: maton_card.id.clone(),
            canonical_term: None,
            self_heal: true,
        },
        now,
    )
    .unwrap();
    svc.confirm_memory_card(
        ConfirmMemoryCardInput {
            card_id: cachy_card.id.clone(),
            canonical_term: None,
            self_heal: true,
        },
        now,
    )
    .unwrap();

    let healed = svc.get_capture_detail(&cap.id, now).unwrap();
    assert_eq!(
        healed.blocks[0].text,
        "Syncing calendar via Maton AI while benchmarking CachyOS packages."
    );
    assert_eq!(healed.blocks[0].healed_history.len(), 2);
}

#[test]
fn character_by_character_keystroke_burst_coalesces_into_single_final_memory_card() {
    let dir = TempDir::new().unwrap();
    let svc = VhService::open(dir.path().join("archive.db"), dir.path().join("cfg")).unwrap();
    let now = fixed_now();
    let ws = svc.create_workspace("Keystroke Burst Coalesce", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Keystroke Coalesce Check".into(),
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
                duration_ms: 12_000,
                waveform_peaks_20hz: vec![20, 40, 60],
                suggested_destination: None,
                tags: vec![],
                recorded_at: None,
                speakers: vec![],
                blocks: vec![NewBlockInput {
                    start_ms: 0,
                    end_ms: 12_000,
                    speaker_slot_id: None,
                    text: "Testing rioku compositor on Wayland.".into(),
                }],
            },
            now,
        )
        .unwrap();

    let blk_id = cap.blocks[0].id.clone();

    // Simulate selecting "rioku" and typing "R", "Ry", "Ryo", "Ryok", "Ryoku" one keystroke at a time
    for partial in ["R", "Ry", "Ryo", "Ryok", "Ryoku"] {
        let next_sentence = format!("Testing {partial} compositor on Wayland.");
        svc.update_transcript_block_text(&blk_id, &next_sentence)
            .unwrap();
    }

    let cards = svc.list_memory_cards(&ws.id).unwrap();
    assert_eq!(
        cards.len(),
        1,
        "Expected exactly 1 coalesced Memory Card, found: {cards:?}"
    );
    assert_eq!(cards[0].wrong_variant, "rioku");
    assert_eq!(cards[0].canonical_term, "Ryoku");
}
