use chrono::{TimeZone, Utc};
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use vh_core::calendar::EnvOrMemorySecretStore;
use vh_core::media::{write_scratch_wav_16k, SCRATCH_SAMPLE_RATE_HZ};
use vh_core::models::{
    Area, CaptureKind, MediaStorageKind, MediaType, NewCaptureInput,
};
use vh_core::transcription::{
    compute_sha256_hex, discover_speech_models, gate_mic_acoustic_bleed, probe_host_hardware,
    recommend_for_hardware, verify_gguf_bytes, BleedGateConfig, CloudSttBackend, CloudSttConfig,
    CloudSttProvider, EnqueueTranscriptionInput, HardwareProfile, HardwareTier, JobProcessOutcome,
    LocalComputeTarget, ModelAvailability, ModelDownloadOptions, ModelSearchDirs,
    TranscriptionBackendMode, TranscriptionJobStatus, TranscriptionTargetSelection,
    WorkerSupervisorConfig, BUNDLED_SILERO_VAD_GGUF, BUNDLED_SILERO_VAD_ID,
};
use vh_core::traits::TranscriptionRequest;
use vh_core::VhService;

fn make_minimal_gguf_v3_bytes(name: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GGUF");
    buf.extend_from_slice(&3_u32.to_le_bytes()); // version 3
    buf.extend_from_slice(&0_u64.to_le_bytes()); // tensor_count = 0
    buf.extend_from_slice(&1_u64.to_le_bytes()); // kv_count = 1
    let key = b"general.name";
    buf.extend_from_slice(&(key.len() as u64).to_le_bytes());
    buf.extend_from_slice(key);
    buf.extend_from_slice(&8_u32.to_le_bytes()); // string type
    let val = name.as_bytes();
    buf.extend_from_slice(&(val.len() as u64).to_le_bytes());
    buf.extend_from_slice(val);
    while buf.len() % 32 != 0 {
        buf.push(0);
    }
    buf
}

fn synth_speech_like_wave(samples: &mut [f32], f0_hz: f32, amp: f32) {
    let sr = SCRATCH_SAMPLE_RATE_HZ as f32;
    for (i, sample) in samples.iter_mut().enumerate() {
        let t = i as f32 / sr;
        // Multi-harmonic + FM-modulated synthetic speech waveform (non-periodic across 6ms lags!)
        let fm = 1.0 + 0.14 * (2.0 * PI * 4.7 * t).sin();
        let h1 = (2.0 * PI * f0_hz * fm * t).sin();
        let h2 = 0.55 * (2.0 * PI * (f0_hz * 2.13) * t + 0.4).sin();
        let h3 = 0.32 * (2.0 * PI * (f0_hz * 3.41) * t + 1.1).sin();
        let h4 = 0.18 * (2.0 * PI * 1173.0 * t + 0.7 * (2.0 * PI * 11.0 * t).cos()).sin();
        let env = 0.78 + 0.22 * (2.0 * PI * 3.3 * t).sin();
        *sample = (amp * env * (h1 + h2 + h3 + h4) * 0.55).clamp(-0.98, 0.98);
    }
}

#[tokio::test]
async fn discovers_handy_and_hf_cache_gguf_models_zero_copy_bundles_silero_vad_and_downloads_with_range_and_sha256() {
    // 1. Bundled silero-vad-v6.2 GGUF v3 header is valid out-of-the-box offline
    let vad_hdr = verify_gguf_bytes(BUNDLED_SILERO_VAD_GGUF).unwrap();
    assert_eq!(vad_hdr.version, 3);

    let tmp = TempDir::new().unwrap();
    let handy_dir = tmp.path().join("handy_models");
    let hf_dir = tmp.path().join("hf_hub_cache");
    let app_models_dir = tmp.path().join("vh_models");
    fs::create_dir_all(&handy_dir).unwrap();
    fs::create_dir_all(&hf_dir).unwrap();
    fs::create_dir_all(&app_models_dir).unwrap();

    // Populate fake Handy models dir (`~/.local/share/com.pais.handy/models/parakeet-ultra-Q8_0.gguf`)
    let parakeet_path = handy_dir.join("parakeet-ultra-Q8_0.gguf");
    let parakeet_bytes = make_minimal_gguf_v3_bytes("parakeet-ultra-Q8_0");
    fs::write(&parakeet_path, &parakeet_bytes).unwrap();

    // Put a corrupted non-GGUF file in Handy dir to verify GGUF magic header check rejects it
    let bogus_whisper = handy_dir.join("whisper-large-v3-turbo-Q8_0.gguf");
    fs::write(&bogus_whisper, b"NOT_A_VALID_GGUF_FILE_HEADER_AT_ALL").unwrap();

    // Populate fake Hugging Face Hub cache snapshot (`models--handy-computer--cohere-transcribe-2.0-nano-gguf/snapshots/<rev>/...`)
    let hf_snap_dir = hf_dir
        .join("models--handy-computer--cohere-transcribe-2.0-nano-gguf")
        .join("snapshots")
        .join("9f8e7d6c5b4a");
    fs::create_dir_all(&hf_snap_dir).unwrap();
    let cohere_nano_path = hf_snap_dir.join("cohere-transcribe-2.0-nano-Q8_0.gguf");
    fs::write(
        &cohere_nano_path,
        make_minimal_gguf_v3_bytes("cohere-transcribe-2.0-nano"),
    )
    .unwrap();

    let discovered = discover_speech_models(
        Some(&handy_dir),
        Some(&hf_dir),
        Some(&app_models_dir),
    )
    .unwrap();

    // Verify bundled Silero VAD
    let silero = discovered
        .iter()
        .find(|m| m.id == BUNDLED_SILERO_VAD_ID)
        .unwrap();
    assert_eq!(silero.availability, ModelAvailability::Bundled);
    assert_eq!(silero.license, "MIT");

    // Verify Handy shared discovery without modifying Handy's directory
    let parakeet = discovered
        .iter()
        .find(|m| m.id == "parakeet-ultra-Q8_0")
        .unwrap();
    assert_eq!(parakeet.availability, ModelAvailability::ReadySharedHandy);
    assert_eq!(parakeet.availability_label, "Ready · Shared cache");
    assert!(parakeet.supports_word_timestamps);
    assert_eq!(
        parakeet.local_path.as_deref(),
        Some(parakeet_path.to_str().unwrap())
    );

    // Verify HF Hub snapshot discovery
    let cohere_nano = discovered
        .iter()
        .find(|m| m.id == "cohere-transcribe-2.0-nano")
        .unwrap();
    assert_eq!(cohere_nano.availability, ModelAvailability::ReadySharedHf);
    assert_eq!(cohere_nano.availability_label, "Ready · Shared cache");
    assert!(cohere_nano.supports_word_timestamps);
    assert_eq!(
        cohere_nano.local_path.as_deref(),
        Some(cohere_nano_path.to_str().unwrap())
    );

    // Verify bogus non-GGUF file was rejected and remains Downloadable
    let whisper = discovered
        .iter()
        .find(|m| m.id == "whisper-large-v3-turbo")
        .unwrap();
    assert_eq!(whisper.availability, ModelAvailability::Downloadable);
    assert!(bogus_whisper.exists(), "Handy dir must remain strictly read-only");

    // Verify NO catalog URL ever points to Handy's private `blob.handy.computer` mirror
    for model in &discovered {
        assert!(
            !model.download_url.contains("blob.handy.computer"),
            "Prohibited mirror found in {}",
            model.download_url
        );
        if !model.download_url.is_empty() {
            assert!(model.download_url.starts_with("https://huggingface.co/handy-computer/"));
        }
    }

    // 2. Test 1-click download with HTTP Range resume + progress callback + SHA-256 check on 127.0.0.1
    let mut nemotron_payload = make_minimal_gguf_v3_bytes("Nemotron-3-Diarization");
    nemotron_payload.extend_from_slice(&vec![0x42_u8; 4096]);
    let expected_sha = compute_sha256_hex(&nemotron_payload);

    // Pre-seed first 128 bytes into `.part` file to verify HTTP `Range: bytes=128-` resume!
    let part_path = app_models_dir.join("Nemotron-3-Diarization-Q8_0.gguf.part");
    fs::write(&part_path, &nemotron_payload[..128]).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let observed_range = Arc::new(Mutex::new(None::<String>));
    let observed_range_srv = observed_range.clone();
    let payload_srv = nemotron_payload.clone();

    tokio::spawn(async move {
        // Serve two requests: (1) valid Range resume download, (2) corrupt SHA-256 test
        for attempt in 0..2 {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = vec![0_u8; 4096];
                let n = sock.read(&mut req_buf).await.unwrap_or(0);
                let req_text = String::from_utf8_lossy(&req_buf[..n]);

                if attempt == 0 {
                    let mut start_byte = 0_usize;
                    for line in req_text.lines() {
                        if line.to_ascii_lowercase().starts_with("range:") {
                            *observed_range_srv.lock().unwrap() = Some(line.trim().to_string());
                            if let Some(idx) = line.find("bytes=") {
                                let spec = &line[idx + 6..];
                                if let Some(num_s) = spec.trim().strip_suffix('-') {
                                    start_byte = num_s.parse::<usize>().unwrap_or(0);
                                }
                            }
                        }
                    }
                    let slice = &payload_srv[start_byte..];
                    let header = if start_byte > 0 {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            start_byte,
                            payload_srv.len() - 1,
                            payload_srv.len()
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            slice.len()
                        )
                    };
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                } else {
                    let bad = make_minimal_gguf_v3_bytes("tampered-weights");
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bad.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&bad).await;
                }
            }
        }
    });

    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    svc.set_model_search_dirs_override(Some(ModelSearchDirs {
        handy_models_dir: Some(handy_dir),
        hf_cache_dir: Some(hf_dir),
        app_models_dir: Some(app_models_dir.clone()),
    }))
    .unwrap();
    svc.set_model_download_options(ModelDownloadOptions {
        base_url: format!("http://{addr}"),
        expected_sha256: Some(expected_sha.clone()),
    })
    .unwrap();

    let mut progress_percents = Vec::new();
    let downloaded = svc
        .download_model_with_progress("Nemotron-3-Diarization", |prog| {
            progress_percents.push(prog.percent);
        })
        .await
        .unwrap();

    assert!(
        observed_range
            .lock()
            .unwrap()
            .as_deref()
            .map(|h| h.eq_ignore_ascii_case("Range: bytes=128-"))
            .unwrap_or(false),
        "Expected Range: bytes=128- header, got {:?}",
        observed_range.lock().unwrap()
    );
    assert_eq!(downloaded.availability, ModelAvailability::ReadyDownloaded);
    assert_eq!(progress_percents.last().copied(), Some(100));
    assert!(app_models_dir
        .join("Nemotron-3-Diarization-Q8_0.gguf")
        .exists());

    // 3. Verify SHA-256 mismatch is rejected cleanly
    svc.set_model_download_options(ModelDownloadOptions {
        base_url: format!("http://{addr}"),
        expected_sha256: Some("0000000000000000000000000000000000000000000000000000000000000000".into()),
    })
    .unwrap();
    let bad_err = svc
        .download_model_with_progress("cohere-transcribe-2.0", |_| {})
        .await
        .unwrap_err();
    assert!(bad_err.to_string().contains("SHA-256 mismatch"));
    assert!(!app_models_dir
        .join("cohere-transcribe-2.0-Q8_0.gguf")
        .exists());
}

#[test]
fn grades_hardware_profiles_into_class_a_b_and_c_tiers_deterministically() {
    // Host probe runs fast and non-blocking in headless Linux VM
    let host = probe_host_hardware();
    assert!(host.logical_cores >= 1);
    assert!(host.total_ram_mib > 0);

    // Class A: < 8 GiB free RAM
    let low_ram = HardwareProfile {
        cpu_model: "Intel Core i5-8250U".into(),
        logical_cores: 8,
        available_ram_mib: 6_144,
        total_ram_mib: 8_192,
        has_avx2: true,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
    };
    let rec_a1 = recommend_for_hardware(&low_ram);
    assert_eq!(rec_a1.tier, HardwareTier::ClassA);
    assert!(rec_a1.prefers_cloud_stt);
    assert_eq!(rec_a1.recommended_asr_model_id, "cohere-transcribe-2.0-nano");
    assert_eq!(
        rec_a1.recommended_cloud_providers,
        vec![
            CloudSttProvider::GroqWhisper,
            CloudSttProvider::OpenAiAudio,
            CloudSttProvider::Deepgram
        ]
    );

    // Class A: >= 8 GiB RAM but no AVX2
    let no_avx2 = HardwareProfile {
        cpu_model: "Legacy x86_64 Celeron".into(),
        logical_cores: 4,
        available_ram_mib: 16_384,
        total_ram_mib: 16_384,
        has_avx2: false,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
    };
    let rec_a2 = recommend_for_hardware(&no_avx2);
    assert_eq!(rec_a2.tier, HardwareTier::ClassA);
    assert!(rec_a2.prefers_cloud_stt);

    // Class B: 8..16 GiB free RAM + AVX2
    let mid_rig = HardwareProfile {
        cpu_model: "AMD Ryzen 7 PRO 4750U".into(),
        logical_cores: 16,
        available_ram_mib: 12_288,
        total_ram_mib: 16_384,
        has_avx2: true,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
    };
    let rec_b = recommend_for_hardware(&mid_rig);
    assert_eq!(rec_b.tier, HardwareTier::ClassB);
    assert!(!rec_b.prefers_cloud_stt);
    assert_eq!(rec_b.recommended_asr_model_id, "parakeet-ultra-Q8_0");
    assert_eq!(
        rec_b.recommended_diarizer_model_id.as_deref(),
        Some("Nemotron-3-Diarization")
    );
    assert!(rec_b
        .alternative_asr_model_ids
        .contains(&"cohere-transcribe-2.0-nano".to_string()));

    // Class C: >= 16 GiB free RAM + AVX-512 (e.g. Ryzen 7 7800X3D)
    let high_avx512 = HardwareProfile {
        cpu_model: "AMD Ryzen 7 7800X3D".into(),
        logical_cores: 16,
        available_ram_mib: 48_128,
        total_ram_mib: 65_536,
        has_avx2: true,
        has_avx512: true,
        has_vulkan: false,
        vulkan_device_name: None,
    };
    let rec_c1 = recommend_for_hardware(&high_avx512);
    assert_eq!(rec_c1.tier, HardwareTier::ClassC);
    assert_eq!(rec_c1.recommended_asr_model_id, "parakeet-ultra-Q8_0");
    assert!(rec_c1
        .alternative_asr_model_ids
        .contains(&"cohere-transcribe-2.0".to_string()));
    assert_eq!(
        rec_c1.recommended_diarizer_model_id.as_deref(),
        Some("Nemotron-3-Diarization")
    );

    // Class C: >= 16 GiB free RAM + Vulkan GPU (even on AVX2-only Zen 3)
    let high_vulkan = HardwareProfile {
        cpu_model: "AMD Ryzen 7 5800X3D".into(),
        logical_cores: 16,
        available_ram_mib: 24_576,
        total_ram_mib: 32_768,
        has_avx2: true,
        has_avx512: false,
        has_vulkan: true,
        vulkan_device_name: Some("AMD Radeon (Vulkan)".into()),
    };
    let rec_c2 = recommend_for_hardware(&high_vulkan);
    assert_eq!(rec_c2.tier, HardwareTier::ClassC);
}

#[tokio::test]
async fn gates_open_speaker_acoustic_bleed_in_0_to_2s_and_attributes_2_to_4s_to_you() {
    let sr = SCRATCH_SAMPLE_RATE_HZ as usize; // 16,000 Hz
    let total_samples = sr * 4; // 4.0 seconds = 64,000 samples
    let half_samples = sr * 2; // 2.0 seconds = 32,000 samples
    let delay_6ms = (sr * 6) / 1_000; // 96 samples @ 16 kHz

    // [0..2s]: Remote speaker talking on `App` track (0.10s .. 1.90s)
    let mut app_16k = vec![0.0_f32; total_samples];
    synth_speech_like_wave(&mut app_16k[1_600..(half_samples - 1_600)], 165.0, 0.48);

    // [0..2s] on `Mic`: Pure open-speaker acoustic bleed from `App`, delayed by 6 ms at 0.18x amplitude
    let mut mic_16k = vec![0.0_f32; total_samples];
    for n in delay_6ms..half_samples {
        mic_16k[n] = 0.18 * app_16k[n - delay_6ms];
    }

    // [2..4s] on `Mic`: Genuine `You` speech (2.15s .. 3.85s)
    synth_speech_like_wave(
        &mut mic_16k[(half_samples + 2_400)..(total_samples - 2_400)],
        235.0,
        0.44,
    );

    // 1. Direct DSP verification on `gate_mic_acoustic_bleed`
    let gate_res = gate_mic_acoustic_bleed(&mic_16k, &app_16k, &BleedGateConfig::default());
    // Pre-gate Mic VAD sees speech in BOTH [0..2s] (from the 0.18x bleed!) and [2..4s]
    assert!(
        gate_res.pre_gate_mic_spans.iter().any(|s| s.end_ms <= 2_000),
        "Pre-gate VAD should detect the un-gated 0.18x speaker bleed in [0..2s]"
    );
    assert!(gate_res.suppressed_window_count >= 30);

    // Verify lag estimator locked onto the 6 ms (96-sample) propagation delay
    let suppressed_lags: Vec<usize> = gate_res
        .windows
        .iter()
        .filter(|w| w.suppressed)
        .map(|w| w.best_lag_samples)
        .collect();
    assert!(suppressed_lags.iter().all(|&lag| lag == delay_6ms));

    // Surviving `You` VAD spans must be 100% excluded from [0..2s] and present in [2..4s]!
    assert!(
        !gate_res
            .surviving_you_spans
            .iter()
            .any(|s| s.start_ms < 2_000),
        "Bleed window [0..2s] must be completely gated out from You: got {:?}",
        gate_res.surviving_you_spans
    );
    assert_eq!(gate_res.surviving_you_spans.len(), 1);
    assert!(gate_res.surviving_you_spans[0].start_ms >= 2_000);
    assert!(gate_res.surviving_you_spans[0].end_ms <= 4_000);

    // 2. Also verify simultaneous `You + App` cross-talk is NOT suppressed!
    let mut crosstalk_mic = mic_16k.clone();
    synth_speech_like_wave(&mut crosstalk_mic[3_200..28_800], 250.0, 0.42);
    let crosstalk_res =
        gate_mic_acoustic_bleed(&crosstalk_mic, &app_16k, &BleedGateConfig::default());
    assert!(
        crosstalk_res
            .surviving_you_spans
            .iter()
            .any(|s| s.start_ms < 1_000 && s.end_ms > 1_500),
        "Simultaneous You + App cross-talk must survive the bleed gate"
    );

    // 3. End-to-end `VhService` dual-track Capture-Meeting transcription verification
    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 15, 14, 0, 0).unwrap();
    let ws = svc.create_workspace("Audio Lab", now).unwrap();

    let cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Open-Speaker Dual-Track Call".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                area: Some(Area::Meetings),
                sub_area: Some("Work".into()),
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Dual-track PipeWire".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 4_000,
                waveform_peaks_20hz: vec![40, 80, 30, 90],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: None,
            },
            now,
        )
        .unwrap();

    let mic_wav = tmp.path().join("dual_mic_16k.wav");
    let app_wav = tmp.path().join("dual_app_16k.wav");
    write_scratch_wav_16k(&mic_wav, &mic_16k).unwrap();
    write_scratch_wav_16k(&app_wav, &app_16k).unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap.id.clone(),
            mic_scratch_wav_path: Some(mic_wav.clone()),
            app_scratch_wav_path: Some(app_wav),
            override_selection: None,
            vocabulary_hints: vec!["PipeWire".into()],
            priority: 10,
        },
        now,
    )
    .unwrap();

    let outcome = svc.process_next_transcription_job(now).await.unwrap();
    let JobProcessOutcome::Processed { capture: updated, .. } = outcome else {
        panic!("Expected Processed outcome");
    };

    let you_spk = updated
        .speakers
        .iter()
        .find(|s| s.is_self && s.slot_id == "spk-you")
        .expect("You speaker must exist");
    let remote_spk = updated
        .speakers
        .iter()
        .find(|s| !s.is_self)
        .expect("Remote App speaker must exist");

    // Blocks in [0..2s] belong strictly to Remote Speaker; blocks in [2..4s] belong strictly to You!
    let blocks_0_to_2s: Vec<_> = updated
        .blocks
        .iter()
        .filter(|b| b.end_ms <= 2_000)
        .collect();
    let blocks_2_to_4s: Vec<_> = updated
        .blocks
        .iter()
        .filter(|b| b.start_ms >= 2_000)
        .collect();
    assert!(!blocks_0_to_2s.is_empty());
    assert!(!blocks_2_to_4s.is_empty());
    assert!(blocks_0_to_2s
        .iter()
        .all(|b| b.speaker_id.as_deref() == Some(remote_spk.id.as_str())));
    assert!(blocks_2_to_4s
        .iter()
        .all(|b| b.speaker_id.as_deref() == Some(you_spk.id.as_str())));

    // 4. Verify `Capture-Single` skips diarization and bleed gating completely
    let single_cap = svc
        .create_capture(
            NewCaptureInput {
                workspace_id: ws.id.clone(),
                title: "Journal Monologue".into(),
                capture_kind: CaptureKind::CaptureSingle,
                area: Some(Area::Journal),
                sub_area: None,
                folder: None,
                pinned: false,
                media_type: MediaType::Audio,
                media_storage_kind: MediaStorageKind::Managed,
                media_path: None,
                source_label: "Single Mic".into(),
                asr_model: "parakeet-ultra-Q8_0".into(),
                duration_ms: 4_000,
                waveform_peaks_20hz: vec![50, 70],
                tags: vec![],
                speakers: vec![],
                blocks: vec![],
                suggested_destination: None,
                recorded_at: None,
            },
            now,
        )
        .unwrap();

    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: single_cap.id.clone(),
            mic_scratch_wav_path: Some(mic_wav),
            app_scratch_wav_path: None,
            override_selection: None,
            vocabulary_hints: vec![],
            priority: 5,
        },
        now,
    )
    .unwrap();

    let single_out = svc.process_next_transcription_job(now).await.unwrap();
    let JobProcessOutcome::Processed {
        capture: single_updated,
        ..
    } = single_out
    else {
        panic!("Expected Processed outcome for Capture-Single");
    };
    assert!(
        single_updated.speakers.is_empty(),
        "Capture-Single must not create diarized speakers"
    );
    assert!(!single_updated.blocks.is_empty());
    assert!(single_updated
        .blocks
        .iter()
        .all(|b| b.speaker_id.is_none()));
}

#[tokio::test]
async fn chunks_cloud_stt_at_vad_silence_boundaries_and_reassembles_global_timestamps_for_groq_and_deepgram() {
    let sr = SCRATCH_SAMPLE_RATE_HZ as usize;
    // Build a 3.6-second 16 kHz fixture (~115,200 bytes WAV) containing 3 speech bursts
    // separated by clean 400 ms VAD silence boundaries:
    // Burst 1: [0.10s .. 0.90s], Silence: [0.90s .. 1.30s] (~1.10s midpoint)
    // Burst 2: [1.30s .. 2.10s], Silence: [2.10s .. 2.50s] (~2.30s midpoint)
    // Burst 3: [2.50s .. 3.40s]
    let mut pcm = vec![0.0_f32; (sr * 36) / 10];
    synth_speech_like_wave(&mut pcm[(sr / 10)..((sr * 9) / 10)], 190.0, 0.42);
    synth_speech_like_wave(&mut pcm[((sr * 13) / 10)..((sr * 21) / 10)], 215.0, 0.42);
    synth_speech_like_wave(&mut pcm[((sr * 25) / 10)..((sr * 34) / 10)], 240.0, 0.42);

    let tmp = TempDir::new().unwrap();
    let wav_path = tmp.path().join("long_cloud_input.wav");
    write_scratch_wav_16k(&wav_path, &pcm).unwrap();

    // `max_chunk_bytes = 48 * 1024` (49,152 bytes = max ~1.53s per chunk) forces 3 chunks
    // split cleanly at the two VAD silence gaps (~1.10s and ~2.30s)!
    let max_chunk_bytes = 48 * 1024;

    // --- Part A: Groq Whisper / OpenAI Audio (`/v1/audio/transcriptions`) ---
    let groq_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let groq_addr = groq_listener.local_addr().unwrap();
    let groq_chunk_sizes = Arc::new(Mutex::new(Vec::<usize>::new()));
    let groq_sizes_srv = groq_chunk_sizes.clone();

    tokio::spawn(async move {
        for chunk_idx in 0..3 {
            if let Ok((mut sock, _)) = groq_listener.accept().await {
                let raw_req = read_full_http_request(&mut sock).await;
                let req_str = String::from_utf8_lossy(&raw_req);
                let req_lower = req_str.to_ascii_lowercase();
                assert!(req_lower.contains("authorization: bearer test-groq-secret"));
                assert!(req_lower.contains("multipart/form-data"));

                // Verify embedded RIFF WAVE slice is strictly `< max_chunk_bytes`
                let riff_pos = raw_req
                    .windows(4)
                    .position(|w| w == b"RIFF")
                    .expect("Multipart upload must contain RIFF WAV payload");
                let riff_len = u32::from_le_bytes([
                    raw_req[riff_pos + 4],
                    raw_req[riff_pos + 5],
                    raw_req[riff_pos + 6],
                    raw_req[riff_pos + 7],
                ]) as usize
                    + 8;
                assert!(riff_len < max_chunk_bytes);
                groq_sizes_srv.lock().unwrap().push(riff_len);

                let body = serde_json::json!({
                    "text": format!("Groqpart{}", chunk_idx + 1),
                    "words": [
                        {
                            "word": format!("Groqpart{}", chunk_idx + 1),
                            "start": 0.10,
                            "end": 0.75
                        }
                    ]
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        }
    });

    let secrets = Arc::new(EnvOrMemorySecretStore::in_memory_only());
    vk_set_secrets(&secrets);

    let groq_backend = CloudSttBackend::new(
        CloudSttConfig::for_provider(CloudSttProvider::GroqWhisper)
            .with_endpoint(format!("http://{groq_addr}/v1/audio/transcriptions"))
            .with_max_chunk_bytes(max_chunk_bytes),
        secrets.clone(),
    );

    let groq_res = groq_backend
        .transcribe_rich(
            &TranscriptionRequest {
                capture_id: "cap-groq".into(),
                capture_kind: CaptureKind::CaptureSingle,
                mic_scratch_wav_path: wav_path.clone(),
                app_scratch_wav_path: None,
                model_id: "whisper-large-v3-turbo".into(),
                language_hint: Some("en".into()),
                prefer_cpu_only: true,
                vocabulary_hints: vec![],
            },
            &["PipeWire".into()],
        )
        .await
        .unwrap();

    assert_eq!(groq_res.chunk_count, 3);
    assert_eq!(groq_chunk_sizes.lock().unwrap().len(), 3);
    let all_groq_words: Vec<_> = groq_res
        .rich_blocks
        .iter()
        .flat_map(|b| b.words.iter())
        .collect();
    assert_eq!(all_groq_words.len(), 3);
    assert_eq!(all_groq_words[0].text, "Groqpart1");
    assert_eq!(all_groq_words[1].text, "Groqpart2");
    assert_eq!(all_groq_words[2].text, "Groqpart3");
    // Verify chunk offsets were added monotonically (~100ms, ~1200ms, ~2400ms)!
    assert!((80..=200).contains(&all_groq_words[0].start_ms));
    assert!(
        (1_000..=1_450).contains(&all_groq_words[1].start_ms),
        "Chunk 2 global timestamp should include chunk 1 silence offset, got {}",
        all_groq_words[1].start_ms
    );
    assert!(
        (2_200..=2_650).contains(&all_groq_words[2].start_ms),
        "Chunk 3 global timestamp should include chunk 2 silence offset, got {}",
        all_groq_words[2].start_ms
    );

    // --- Part B: Deepgram (`/v1/listen`) with diarized speaker turns across chunks ---
    let dg_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dg_addr = dg_listener.local_addr().unwrap();

    tokio::spawn(async move {
        for chunk_idx in 0..3 {
            if let Ok((mut sock, _)) = dg_listener.accept().await {
                let raw_req = read_full_http_request(&mut sock).await;
                let hdr_end = raw_req
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .unwrap_or(0);
                let headers_str = String::from_utf8_lossy(&raw_req[..hdr_end]);
                assert!(headers_str
                    .to_ascii_lowercase()
                    .contains("authorization: token test-deepgram-secret"));
                let wav_body = &raw_req[hdr_end + 4..];
                assert_eq!(&wav_body[0..4], b"RIFF");
                assert!(wav_body.len() < max_chunk_bytes);

                let body = serde_json::json!({
                    "results": {
                        "utterances": [
                            { "start": 0.10, "end": 0.80, "speaker": chunk_idx % 2 }
                        ],
                        "channels": [{
                            "alternatives": [{
                                "transcript": format!("DeepgramTurn{}", chunk_idx + 1),
                                "words": [{
                                    "word": format!("deepgramturn{}", chunk_idx + 1),
                                    "punctuated_word": format!("DeepgramTurn{}", chunk_idx + 1),
                                    "start": 0.12,
                                    "end": 0.78,
                                    "speaker": chunk_idx % 2
                                }]
                            }]
                        }]
                    }
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        }
    });

    let dg_backend = CloudSttBackend::new(
        CloudSttConfig::for_provider(CloudSttProvider::Deepgram)
            .with_endpoint(format!("http://{dg_addr}/v1/listen"))
            .with_max_chunk_bytes(max_chunk_bytes),
        secrets,
    );

    let dg_res = dg_backend
        .transcribe_rich(
            &TranscriptionRequest {
                capture_id: "cap-dg".into(),
                capture_kind: CaptureKind::CaptureMeeting,
                mic_scratch_wav_path: wav_path,
                app_scratch_wav_path: None,
                model_id: "nova-3".into(),
                language_hint: Some("en".into()),
                prefer_cpu_only: true,
                vocabulary_hints: vec![],
            },
            &[],
        )
        .await
        .unwrap();

    assert_eq!(dg_res.chunk_count, 3);
    assert_eq!(dg_res.output.speakers.len(), 2);
    assert_eq!(dg_res.output.blocks.len(), 3);
    assert!(dg_res.output.blocks[0].start_ms < dg_res.output.blocks[1].start_ms);
    assert!(dg_res.output.blocks[1].start_ms < dg_res.output.blocks[2].start_ms);
    assert!(dg_res.output.blocks[2].start_ms >= 2_200);
}

fn vk_set_secrets(secrets: &Arc<EnvOrMemorySecretStore>) {
    use vh_core::traits::SecretStore;
    secrets
        .set_secret("GROQ_API_KEY", "test-groq-secret")
        .unwrap();
    secrets
        .set_secret("DEEPGRAM_API_KEY", "test-deepgram-secret")
        .unwrap();
}

async fn read_full_http_request(sock: &mut tokio::net::TcpStream) -> Vec<u8> {
    let mut buf = Vec::with_capacity(65536);
    let mut tmp = [0_u8; 8192];
    let mut expected_total: Option<usize> = None;

    loop {
        let n = sock.read(&mut tmp).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if expected_total.is_none() {
            if let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let hdr_text = String::from_utf8_lossy(&buf[..hdr_end]);
                let mut content_len = 0_usize;
                for line in hdr_text.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
                expected_total = Some(hdr_end + 4 + content_len);
            }
        }
        if let Some(tot) = expected_total {
            if buf.len() >= tot {
                break;
            }
        }
    }
    buf
}

#[tokio::test]
async fn enforces_serial_sqlite_job_queue_max_concurrency_1_worker_cli_flags_zero_stdin_recording_yield_and_telemetry() {
    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 15, 15, 0, 0).unwrap();
    let ws = svc.create_workspace("Serial Queue Lab", now).unwrap();

    // Write a real child-process mock worker script in Python that verifies:
    // 1. `sys.stdin.buffer.read()` is empty (0 bytes — Stdio::null(), NEVER piping PCM over stdin!)
    // 2. `--worker` and `--cpu-only` (or `--vulkan` on explicit opt-in) flags are passed
    // 3. `--mic-wav` and `--vad-model` point to existing valid files on disk
    // 4. Records an entry/exit log + sleeps 40 ms so concurrent tasks overlap in wall-clock if not serialized!
    let log_path = tmp.path().join("worker_invocations.jsonl");
    let worker_script = tmp.path().join("mock_transcribe_cpp_worker.py");
    fs::write(
        &worker_script,
        format!(
            r#"import json, os, pathlib, sys, time

stdin_bytes = sys.stdin.buffer.read()
assert len(stdin_bytes) == 0, f"Expected 0 stdin bytes, got {{len(stdin_bytes)}}"

args = sys.argv[1:]
assert "--worker" in args, f"Missing --worker in {{args}}"
mode = "cpu" if "--cpu-only" in args else ("vulkan" if "--vulkan" in args else "missing")
assert mode in ("cpu", "vulkan"), f"Missing compute flag in {{args}}"

mic_idx = args.index("--mic-wav")
mic_wav = pathlib.Path(args[mic_idx + 1])
assert mic_wav.is_file(), f"Mic WAV not on disk: {{mic_wav}}"
assert mic_wav.read_bytes()[:4] == b"RIFF"

vad_idx = args.index("--vad-model")
vad_gguf = pathlib.Path(args[vad_idx + 1])
assert vad_gguf.is_file() and vad_gguf.read_bytes()[:4] == b"GGUF"

cap_idx = args.index("--capture-id")
cap_id = args[cap_idx + 1]

t_enter = time.monotonic()
time.sleep(0.045)
t_exit = time.monotonic()

record = {{"captureId": cap_id, "mode": mode, "args": args, "tEnter": t_enter, "tExit": t_exit}}
with open({log_file:?}, "a", encoding="utf-8") as f:
    f.write(json.dumps(record) + "\n")

label_mode = "CPU" if mode == "cpu" else "Vulkan"
out = {{
    "modelLabel": f"parakeet-ultra-Q8_0 · Q8_0 ({{label_mode}})",
    "rtfX": 34.2,
    "peakRssMib": 684,
    "blocks": [
        {{
            "startMs": 120,
            "endMs": 1880,
            "speakerSlotId": None,
            "text": f"Worker verified file-path inference for {{cap_id}} on {{label_mode}}",
            "words": [
                {{"text": "Worker", "startMs": 120, "endMs": 520}},
                {{"text": "verified", "startMs": 520, "endMs": 1120}},
                {{"text": cap_id, "startMs": 1120, "endMs": 1880}}
            ]
        }}
    ]
}}
print(json.dumps(out))
"#,
            log_file = log_path.to_str().unwrap()
        ),
    )
    .unwrap();

    svc.set_worker_supervisor_config(WorkerSupervisorConfig {
        executable: Some(PathBuf::from("python3")),
        leading_args: vec![worker_script.to_string_lossy().into_owned()],
        bleed_gate: BleedGateConfig::default(),
    })
    .unwrap();

    // Prepare 3 Captures + 16 kHz scratch WAVs on disk
    let sr = SCRATCH_SAMPLE_RATE_HZ as usize;
    let mut pcm = vec![0.0_f32; sr * 2];
    synth_speech_like_wave(&mut pcm[1_600..30_000], 200.0, 0.40);
    let wav_path = tmp.path().join("job_fixture_16k.wav");
    write_scratch_wav_16k(&wav_path, &pcm).unwrap();

    let mut cap_ids = Vec::new();
    for i in 1..=3 {
        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id.clone(),
                    title: format!("Queued Capture #{i}"),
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
                    duration_ms: 2_000,
                    waveform_peaks_20hz: vec![32, 64, 96],
                    tags: vec![],
                    speakers: vec![],
                    blocks: vec![],
                    suggested_destination: None,
                    recorded_at: None,
                },
                now,
            )
            .unwrap();
        cap_ids.push(cap.id);
    }

    // Set per-Capture Vulkan override ONLY on Capture #3; Captures #1 and #2 use Workspace `--cpu-only` default
    svc.set_capture_transcription_override(
        &cap_ids[2],
        Some(TranscriptionTargetSelection {
            backend_mode: TranscriptionBackendMode::LocalGguf,
            local_model_id: "parakeet-ultra-Q8_0".into(),
            compute_target: LocalComputeTarget::Vulkan,
            cloud_provider: CloudSttProvider::GroqWhisper,
            cloud_model: "whisper-large-v3-turbo".into(),
            language_hint: Some("en".into()),
        }),
    )
    .unwrap();

    for cid in &cap_ids {
        svc.enqueue_transcription_job(
            EnqueueTranscriptionInput {
                capture_id: cid.clone(),
                mic_scratch_wav_path: Some(wav_path.clone()),
                app_scratch_wav_path: None,
                override_selection: None,
                vocabulary_hints: vec!["Ryoku".into()],
                priority: 0,
            },
            now,
        )
        .unwrap();
    }

    // 1. Live recording priority yield: while `is_recording_active == true`, queue yields immediately!
    svc.set_recording_active(true);
    assert!(svc.is_recording_active());
    let yielded = svc.process_next_transcription_job(now).await.unwrap();
    assert_eq!(yielded, JobProcessOutcome::YieldedToRecording);
    assert!(!log_path.exists(), "Zero worker subprocesses may spawn during active recording");

    let queued_jobs = svc.list_transcription_jobs(Some(&ws.id)).unwrap();
    assert_eq!(queued_jobs.len(), 3);
    assert!(queued_jobs
        .iter()
        .all(|j| j.status == TranscriptionJobStatus::Queued));

    // Spawn background waiter that must stay yielded until `set_recording_active(false)`,
    // PLUS two concurrent queue runners once recording stops, to test max concurrency == 1!
    let svc_bg = svc.clone();
    let waiter_started = Arc::new(AtomicUsize::new(0));
    let waiter_flag = waiter_started.clone();
    let waiter_handle = tokio::spawn(async move {
        waiter_flag.store(1, Ordering::SeqCst);
        svc_bg.wait_until_recording_stops_and_drain(now).await
    });

    tokio::time::sleep(std::time::Duration::from_millis(35)).await;
    assert_eq!(waiter_started.load(Ordering::SeqCst), 1);
    assert!(
        !log_path.exists(),
        "Background queue waiter must remain yielded while recording is active"
    );

    // Stop live recording and simultaneously fire 2 extra concurrent `process_next_transcription_job` calls!
    svc.set_recording_active(false);
    let svc_c1 = svc.clone();
    let svc_c2 = svc.clone();
    let (bg_res, c1_res, c2_res) = tokio::join!(
        waiter_handle,
        svc_c1.process_next_transcription_job(now),
        svc_c2.process_next_transcription_job(now),
    );
    bg_res.unwrap().unwrap();
    c1_res.unwrap();
    c2_res.unwrap();

    // Ensure queue is completely drained
    svc.drain_transcription_queue(now).await.unwrap();

    // 2. Assert strict serial execution (`max_observed_concurrency == 1` AND non-overlapping subprocess timestamps!)
    assert_eq!(
        svc.max_observed_transcription_concurrency(),
        1,
        "Heavy CPU inference queue must never exceed concurrency == 1"
    );

    let lines: Vec<serde_json::Value> = fs::read_to_string(&log_path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);

    for pair in lines.windows(2) {
        let prev_exit = pair[0]["tExit"].as_f64().unwrap();
        let next_enter = pair[1]["tEnter"].as_f64().unwrap();
        assert!(
            next_enter >= prev_exit,
            "Worker subprocesses overlapped in time: prev_exit={prev_exit}, next_enter={next_enter}"
        );
    }

    // Captures #1 and #2 used `--cpu-only` by default; Capture #3 used explicit `--vulkan` override
    assert_eq!(lines[0]["mode"].as_str(), Some("cpu"));
    assert_eq!(lines[1]["mode"].as_str(), Some("cpu"));
    assert_eq!(lines[2]["mode"].as_str(), Some("vulkan"));

    // 3. Verify SQLite `jobs` status, FTS5 indexing, `words_json`, and updated bottom TelemetrySnapshot!
    let finished_jobs = svc.list_transcription_jobs(Some(&ws.id)).unwrap();
    assert!(finished_jobs
        .iter()
        .all(|j| j.status == TranscriptionJobStatus::Succeeded));

    let hits = svc
        .search_workspace(&ws.id, "verified file-path inference", 10)
        .unwrap();
    assert_eq!(hits.len(), 3);

    let first_detail = svc.get_capture_detail(&cap_ids[0], now).unwrap();
    assert_eq!(first_detail.blocks.len(), 1);
    assert_eq!(first_detail.blocks[0].words.len(), 3);
    assert_eq!(first_detail.blocks[0].words[0].text, "Worker");

    // Verify CPU RTF/RAM telemetry format (`CPU 34.2x RTF · 684 MiB`) by running one CPU job last
    svc.enqueue_transcription_job(
        EnqueueTranscriptionInput {
            capture_id: cap_ids[0].clone(),
            mic_scratch_wav_path: Some(wav_path),
            app_scratch_wav_path: None,
            override_selection: None,
            vocabulary_hints: vec![],
            priority: 1,
        },
        now,
    )
    .unwrap();
    svc.process_next_transcription_job(now).await.unwrap();

    let telem = svc.get_telemetry(&ws.id, None).unwrap();
    assert_eq!(telem.active_model, "parakeet-ultra-Q8_0 · Q8_0 (CPU)");
    assert_eq!(telem.cpu_rtf_label, "CPU 34.2x RTF · 684 MiB");
}

#[test]
fn handy_models_catalog_pins_revisions_and_recommends_by_hardware_and_spoken_languages() {
    use vh_core::transcription::{
        curated_speech_model_catalog, detect_spoken_languages_from_locale,
        recommend_for_hardware_and_languages, SpeechModelRole,
    };

    // 1. Real 1.2 MiB Silero VAD v6.2 asset matches upstream SHA-256 and pinned HF commit
    assert_eq!(BUNDLED_SILERO_VAD_GGUF.len(), 1_241_056);
    assert_eq!(
        compute_sha256_hex(BUNDLED_SILERO_VAD_GGUF),
        "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6"
    );

    let catalog = curated_speech_model_catalog();
    assert!(
        catalog.len() >= 28,
        "Expected full handy-models 0.5.0 curated catalog, got {}",
        catalog.len()
    );
    for entry in &catalog {
        assert_eq!(
            entry.hf_revision.len(),
            40,
            "Model {} must use 40-char pinned git commit revision",
            entry.id
        );
        assert_eq!(
            entry.expected_sha256.as_deref().map(str::len),
            Some(64),
            "Model {} must carry 64-char SHA-256 digest",
            entry.id
        );
    }

    // 2. Locale detection maps German desktop locale (`de_DE.UTF-8`) -> `["de", "en"]`
    assert_eq!(
        detect_spoken_languages_from_locale(Some("de_DE.UTF-8")),
        vec!["de".to_string(), "en".to_string()]
    );
    assert_eq!(
        detect_spoken_languages_from_locale(Some("en_US.UTF-8")),
        vec!["en".to_string()]
    );

    let class_b_rig = HardwareProfile {
        cpu_model: "AMD Ryzen 7 6800U".into(),
        logical_cores: 16,
        available_ram_mib: 12_288,
        total_ram_mib: 16_384,
        has_avx2: true,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
    };
    let class_c_rig = HardwareProfile {
        cpu_model: "AMD Ryzen 7 7800X3D".into(),
        logical_cores: 16,
        available_ram_mib: 32_768,
        total_ram_mib: 65_536,
        has_avx2: true,
        has_avx512: true,
        has_vulkan: true,
        vulkan_device_name: Some("AMD Radeon (Vulkan)".into()),
    };

    // English-only on Class B picks English-specialized Parakeet Unified
    let rec_en = recommend_for_hardware_and_languages(&class_b_rig, &["en".into()]);
    assert_eq!(rec_en.best_for_language_model_id, "parakeet-unified-en-0.6b");

    // German + English on Class B/C NEVER recommends an English-only model
    let rec_de_en_b =
        recommend_for_hardware_and_languages(&class_b_rig, &["de".into(), "en".into()]);
    assert_ne!(
        rec_de_en_b.recommended_asr_model_id,
        "parakeet-unified-en-0.6b"
    );
    let picked_b = catalog
        .iter()
        .find(|m| m.id == rec_de_en_b.recommended_asr_model_id && m.role == SpeechModelRole::Asr)
        .unwrap();
    assert!(picked_b.languages.contains(&"de".to_string()));
    assert!(picked_b.languages.contains(&"en".to_string()));
    assert_eq!(rec_de_en_b.fast_for_language_model_id, "cohere-transcribe-2.0-nano");

    // German-only on Class C recommends 2B Cohere Transcribe 2.0 (`cohere-transcribe-2.0`)
    let rec_de_c = recommend_for_hardware_and_languages(&class_c_rig, &["de".into()]);
    assert_eq!(rec_de_c.best_for_language_model_id, "cohere-transcribe-2.0");
    assert_eq!(rec_de_c.accurate_for_language_model_id, "cohere-transcribe-2.0");
    assert_eq!(rec_de_c.fast_for_language_model_id, "cohere-transcribe-2.0-nano");

    // Chinese + Japanese picks multilingual Qwen3-ASR / SenseVoice / Whisper (covering zh + ja)
    let rec_zh_ja =
        recommend_for_hardware_and_languages(&class_b_rig, &["zh".into(), "ja".into()]);
    let picked_cjk = catalog
        .iter()
        .find(|m| m.id == rec_zh_ja.recommended_asr_model_id)
        .unwrap();
    assert!(picked_cjk.languages.contains(&"zh".to_string()));
    assert!(picked_cjk.languages.contains(&"ja".to_string()));

    // Persists per-Workspace spoken languages in SQLite and updates snapshot
    let tmp = TempDir::new().unwrap();
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg")).unwrap();
    svc.set_hardware_profile_override(Some(class_c_rig)).unwrap();
    let ws = svc.create_workspace("Engineering", Utc::now()).unwrap();

    let saved = svc
        .set_workspace_spoken_languages(&ws.id, vec!["de-DE".into(), "en".into()])
        .unwrap();
    assert_eq!(saved, vec!["de".to_string(), "en".to_string()]);

    let snap = svc.get_transcription_engine_snapshot(&ws.id, None).unwrap();
    assert_eq!(snap.spoken_languages, vec!["de".to_string(), "en".to_string()]);
    assert_eq!(
        snap.hardware.accurate_for_language_model_id,
        "cohere-transcribe-2.0"
    );
}

#[test]
fn native_transcribe_cpp_loads_bundled_silero_vad_gguf_and_runs_vad_session() {
    use vh_core::transcription::{verify_native_silero_vad_inference, WorkerCliArgs};

    let tmp = TempDir::new().unwrap();
    let frame_count = verify_native_silero_vad_inference(tmp.path()).unwrap();
    assert!(
        frame_count >= 25,
        "Expected native transcribe-cpp Silero VAD v6.2 to score 1s of audio frames, got {frame_count}"
    );

    let parsed = WorkerCliArgs::parse([
        "--worker",
        "--cpu-only",
        "--model",
        "/tmp/parakeet-ultra-Q8_0.gguf",
        "--vad-model",
        "/tmp/silero-vad-v6.2.gguf",
        "--diarize-model",
        "/tmp/Nemotron-3-Diarization-Q8_0.gguf",
        "--capture-kind",
        "Capture-Meeting",
        "--capture-id",
        "cap-123",
        "--mic-wav",
        "/tmp/mic.wav",
        "--app-wav",
        "/tmp/app.wav",
        "--language",
        "de",
        "--vocab-hints",
        "PipeWire,Hyprland",
    ])
    .unwrap();
    assert!(parsed.cpu_only);
    assert_eq!(parsed.capture_kind, CaptureKind::CaptureMeeting);
    assert_eq!(parsed.language.as_deref(), Some("de"));
    assert_eq!(
        parsed.vocabulary_hints,
        vec!["PipeWire".to_string(), "Hyprland".to_string()]
    );
}


