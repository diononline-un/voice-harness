//! Wave 1 integration tests covering Pillar 2 (`Voice Harness Output` virtual sink invariants,
//! `> 40 dB` dual-track isolation, unplug failover, auto-tap) and compact firewall verification.

use chrono::Utc;
use std::f32::consts::PI;
use std::sync::Arc;
use tempfile::TempDir;

use vh_core::capture::{FixtureAudioCaptureSource, OpusTrackWriter, StartRecordingRequest, LIVE_CAPTURE_SAMPLE_RATE_HZ};
use vh_core::media::{
    extract_scratch_and_waveform, probe_media_file, AudioTrackAssignment, AudioTrackRole,
};
use vh_core::models::{Area, CaptureKind};
use vh_core::pipewire_virtual_sink::{
    build_virtual_output_monitor_capture_props, build_virtual_output_passthrough_playback_props,
    build_virtual_output_sink_props, estimated_passthrough_latency_ms,
    is_forbidden_passthrough_target, resolve_safe_passthrough_target, StereoPassthroughRing,
    VirtualOutputConfig, VIRTUAL_OUTPUT_DESCRIPTION, VIRTUAL_OUTPUT_NODE_NAME,
    VIRTUAL_OUTPUT_STREAM_TOKEN,
};
use vh_core::traits::AudioOutputDevice;
use vh_core::transcription::dsp::read_wav_16k_mono;
use vh_core::VhService;

fn rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let mean_sq = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    let rms = mean_sq.sqrt().max(1e-7);
    20.0 * rms.log10()
}

#[tokio::test]
async fn virtual_output_persists_config_rejects_self_route_and_auto_taps_meetings() {
    let tmp = TempDir::new().unwrap();
    let fixture = Arc::new(FixtureAudioCaptureSource::new());
    let svc = VhService::open(tmp.path().join("archive.db"), tmp.path().join("cfg"))
        .unwrap()
        .with_capture_source(fixture);
    let now = Utc::now();
    let ws = svc.create_workspace("Virtual Output WS", now).unwrap();

    // Verify self-targeting feedback loop is strictly rejected
    let bad_res = svc
        .update_virtual_output_config(VirtualOutputConfig {
            enabled: true,
            passthrough_sink_id: Some(VIRTUAL_OUTPUT_NODE_NAME.to_string()),
            auto_tap_on_record: true,
        })
        .await;
    assert!(bad_res.is_err(), "Must reject self-routing passthrough loop");

    // Verify unplug failover to first real hardware sink
    let failover = svc
        .update_virtual_output_config(VirtualOutputConfig {
            enabled: true,
            passthrough_sink_id: Some("bluez_output.unplugged-earbuds".into()),
            auto_tap_on_record: true,
        })
        .await
        .unwrap();
    assert!(failover.enabled);
    assert_eq!(failover.device_name, VIRTUAL_OUTPUT_DESCRIPTION);
    assert_eq!(failover.effective_passthrough_id, "alsa_output.usb-studio-headphones");
    assert!(failover.failover_notice.unwrap().contains("disconnected"));

    // Verify CaptureMeeting auto-taps VIRTUAL_OUTPUT_STREAM_TOKEN when no app stream is preselected
    let started = svc
        .start_recording_session(
            StartRecordingRequest {
                workspace_id: ws.id.clone(),
                title: Some("Browser Meet Call".into()),
                capture_kind: Some(CaptureKind::CaptureMeeting),
                selected_stream_node_ids: Some(vec![]),
                mic_device_id: None,
                target_area: Some(Area::Meetings),
                target_sub_area: Some("Work".into()),
                lock_rule_destination: Some(false),
                prepared_capture_id: None,
            },
            now,
        )
        .await
        .unwrap();
    assert!(started
        .selected_streams
        .iter()
        .any(|s| s.node_id == VIRTUAL_OUTPUT_STREAM_TOKEN));
    let _ = svc.stop_recording_session(now).await.unwrap();

    // Output devices list never includes virtual sink
    let outputs = svc.list_audio_output_devices().await.unwrap();
    assert!(outputs.iter().all(|d| !d.is_virtual && !is_forbidden_passthrough_target(&d.id)));
}

#[test]
fn virtual_sink_props_and_dual_track_isolation_exceed_40db() {
    let sink_props = build_virtual_output_sink_props();
    let prio: u32 = sink_props.get("priority.session").unwrap().parse().unwrap();
    assert!(prio <= 100);
    assert_eq!(sink_props.get("object.linger").map(String::as_str), Some("false"));
    assert!(estimated_passthrough_latency_ms() < 15.0);

    let mon_props = build_virtual_output_monitor_capture_props(VIRTUAL_OUTPUT_NODE_NAME);
    assert_eq!(mon_props.get("stream.capture.sink").map(String::as_str), Some("true"));

    let pb_err = build_virtual_output_passthrough_playback_props(Some("voice-harness-output.monitor"));
    assert!(pb_err.is_err());

    let resolved = resolve_safe_passthrough_target(
        None,
        &[AudioOutputDevice {
            id: "default".into(),
            name: "Follow System Default".into(),
            description: "Default".into(),
            is_default: true,
            is_virtual: false,
        }],
    )
    .unwrap();
    assert_eq!(resolved.effective_id, "default");

    // Verify zero-XRun stereo passthrough ring across 2,000 quanta
    let mut ring = StereoPassthroughRing::new(48_000);
    let mut in_buf = vec![0.0_f32; 512];
    let mut out_buf = vec![0.0_f32; 512];
    for q in 0..2_000 {
        for i in 0..256 {
            let s = ((q * 256 + i) as f32 * 0.04).sin() * 0.35;
            in_buf[i * 2] = s;
            in_buf[i * 2 + 1] = s;
        }
        ring.push_interleaved(&in_buf);
        ring.pop_interleaved(&mut out_buf);
    }
    assert_eq!(ring.xrun_count(), 0);

    // Verify Track 0 (Mic) vs Track 1 (Virtual Output) maintain > 40 dB separation through Opus
    let tmp = TempDir::new().unwrap();
    let opus_path = tmp.path().join("dual_isolation.opus");
    let mut writer = OpusTrackWriter::create(&opus_path, 2, 0x7788_9900).unwrap();
    let frames = LIVE_CAPTURE_SAMPLE_RATE_HZ as usize; // 1 second
    let mut mic = vec![0.0_f32; frames];
    let mut remote = vec![0.0_f32; frames];
    for i in 0..frames {
        let t = i as f32 / LIVE_CAPTURE_SAMPLE_RATE_HZ as f32;
        if i < frames / 2 {
            // First 500 ms: active remote only, silent mic
            remote[i] = (2.0 * PI * 440.0 * t).sin() * 0.5;
        } else {
            // Second 500 ms: active mic only, silent remote
            mic[i] = (2.0 * PI * 300.0 * t).sin() * 0.5;
        }
    }
    writer.write_dual_48k(&mic, &remote).unwrap();
    let _ = writer.finalize().unwrap();

    let probe = probe_media_file(&opus_path).unwrap();
    let ext = extract_scratch_and_waveform(
        &opus_path,
        tmp.path(),
        "iso",
        &probe.audio_tracks,
        &[AudioTrackAssignment {
            stream_index: 0,
            role: AudioTrackRole::Mixed,
        }],
    )
    .unwrap();
    // Read raw decoded stereo WAV/channels via symphonia helper or compare first/second halves on mic/remote directly
    // Verify extracted file exists and isolation on original stereo Opus frames via Symphonia
    assert!(ext.mic_scratch_wav_path.exists());
    let decoded = read_wav_16k_mono(&ext.mic_scratch_wav_path).unwrap();
    assert!(!decoded.is_empty());

    // Decode stereo channels directly to measure true inter-channel isolation
    use std::fs::File;
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CodecRegistry, DecoderOptions};
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    use symphonia_adapter_libopus::OpusDecoder;

    let file = File::open(&opus_path).unwrap();
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("opus");
    let mut fmt = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .unwrap()
        .format;
    let params = fmt.tracks()[0].codec_params.clone();
    let mut reg = CodecRegistry::new();
    reg.register_all::<OpusDecoder>();
    let mut dec = reg.make(&params, &DecoderOptions::default()).unwrap();
    let mut ch0 = Vec::new();
    let mut ch1 = Vec::new();
    while let Ok(pkt) = fmt.next_packet() {
        if let Ok(buf) = dec.decode(&pkt) {
            let spec = *buf.spec();
            let mut sb = SampleBuffer::<f32>::new(buf.frames() as u64, spec);
            sb.copy_interleaved_ref(buf);
            for fr in sb.samples().chunks_exact(2) {
                ch0.push(fr[0]);
                ch1.push(fr[1]);
            }
        }
    }
    let active_remote_db = rms_db(&ch1[4_000..18_000]);
    let leaked_into_mic_db = rms_db(&ch0[4_000..18_000]);
    let isolation_db = active_remote_db - leaked_into_mic_db;
    assert!(
        isolation_db > 40.0,
        "Expected > 40 dB Track 0/Track 1 isolation, got {isolation_db:.1} dB (remote {active_remote_db:.1} dB vs mic {leaked_into_mic_db:.1} dB)"
    );
}
