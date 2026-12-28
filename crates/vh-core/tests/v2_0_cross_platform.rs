use vh_core::coreaudio_macos::{
    aggregate_macos_audio_processes, macos_permission_status,
    parse_macos_system_profiler_audio_json, select_macos_system_audio_backend,
    MacOsAudioBackendKind, MacOsProcessAudioDescriptor,
};
use vh_core::dictation::default_platform_dictate_shortcut_hint;
use vh_core::local_llm::recommend_local_llm_model_id;
use vh_core::traits::AudioOutputDevice;
use vh_core::transcription::hardware::{recommend_for_hardware, HardwareProfile, HardwareTier};
use vh_core::transcription::native_ffi::{
    native_runtime_download_url_for_target, native_runtime_library_filename_for_os,
    TRANSCRIBE_LINUX_X86_64_URL, TRANSCRIBE_MACOS_ARM64_URL, TRANSCRIBE_WINDOWS_X64_URL,
};
use vh_core::updater::{
    parse_unified_latest_manifest_json, select_release_asset_for_channel, InstallChannel,
};
use vh_core::wasapi_windows::{
    aggregate_wasapi_sessions, detect_windows_virtual_cable_sinks,
    select_windows_loopback_backend, WasapiProcessSessionDescriptor, WindowsAudioBackendKind,
    WIN10_PROCESS_LOOPBACK_MIN_BUILD,
};

#[test]
fn macos_coreaudio_backend_selection_permissions_parser_and_aggregation() {
    assert_eq!(
        select_macos_system_audio_backend(14, 2),
        MacOsAudioBackendKind::CoreAudioProcessTap
    );
    assert_eq!(
        select_macos_system_audio_backend(15, 1),
        MacOsAudioBackendKind::CoreAudioProcessTap
    );
    assert_eq!(
        select_macos_system_audio_backend(13, 5),
        MacOsAudioBackendKind::ScreenCaptureKitFallback
    );
    assert_eq!(
        select_macos_system_audio_backend(12, 6),
        MacOsAudioBackendKind::MicOnly
    );

    let p14 = macos_permission_status(14, 4);
    assert!(!p14.requires_screen_recording_prompt);
    assert!(p14
        .usage_descriptions
        .contains(&"NSAudioCaptureUsageDescription".to_string()));
    let p13 = macos_permission_status(13, 6);
    assert!(p13.requires_screen_recording_prompt);

    let sample = r#"{
      "SPAudioDataType": [{
        "_items": [
          {
            "_name": "MacBook Pro Microphone",
            "coreaudio_device_manufacturer": "Apple Inc.",
            "coreaudio_device_input": 1,
            "coreaudio_default_audio_input_device": "spaudio_yes"
          },
          {
            "_name": "AirPods Pro",
            "coreaudio_device_manufacturer": "Apple Inc.",
            "coreaudio_device_output": 2,
            "coreaudio_default_audio_output_device": "spaudio_yes"
          },
          {
            "_name": "Voice Harness Output",
            "coreaudio_device_output": 2
          }
        ]
      }]
    }"#;
    let (inputs, outputs) = parse_macos_system_profiler_audio_json(sample);
    assert!(inputs.iter().any(|d| d.name == "MacBook Pro Microphone" && d.is_default));
    assert!(outputs.iter().any(|d| d.name == "AirPods Pro" && d.is_default));
    assert!(!outputs.iter().any(|d| d.name == "Voice Harness Output"));

    let streams = aggregate_macos_audio_processes(&[
        MacOsProcessAudioDescriptor {
            pid: 100,
            bundle_id: "us.zoom.xos".into(),
            display_name: "Zoom".into(),
            is_output_active: true,
            is_input_active: true,
        },
        MacOsProcessAudioDescriptor {
            pid: 101,
            bundle_id: "com.spotify.client".into(),
            display_name: "Spotify".into(),
            is_output_active: true,
            is_input_active: false,
        },
        MacOsProcessAudioDescriptor {
            pid: 102,
            bundle_id: "io.voice-harness.desktop".into(),
            display_name: "Voice Harness".into(),
            is_output_active: true,
            is_input_active: true,
        },
    ]);
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0].display_name, "Zoom");
}

#[test]
fn windows_wasapi_backend_virtual_cables_and_session_ranking() {
    assert_eq!(
        select_windows_loopback_backend(WIN10_PROCESS_LOOPBACK_MIN_BUILD),
        WindowsAudioBackendKind::WasapiProcessLoopback
    );
    assert_eq!(
        select_windows_loopback_backend(22_631),
        WindowsAudioBackendKind::WasapiProcessLoopback
    );
    assert_eq!(
        select_windows_loopback_backend(18_363),
        WindowsAudioBackendKind::WasapiDeviceLoopback
    );

    let cables = detect_windows_virtual_cable_sinks(&[
        AudioOutputDevice {
            id: "1".into(),
            name: "Speakers (Realtek)".into(),
            description: "".into(),
            is_default: true,
            is_virtual: false,
        },
        AudioOutputDevice {
            id: "2".into(),
            name: "CABLE Input (VB-Audio Virtual Cable)".into(),
            description: "".into(),
            is_default: false,
            is_virtual: false,
        },
        AudioOutputDevice {
            id: "3".into(),
            name: "VoiceMeeter Input".into(),
            description: "".into(),
            is_default: false,
            is_virtual: false,
        },
    ]);
    assert_eq!(cables.len(), 2);

    let sessions = aggregate_wasapi_sessions(&[
        WasapiProcessSessionDescriptor {
            pid: 20,
            exe_name: "ms-teams.exe".into(),
            display_name: "Microsoft Teams".into(),
            has_render: true,
            has_capture: true,
        },
        WasapiProcessSessionDescriptor {
            pid: 21,
            exe_name: "vlc.exe".into(),
            display_name: "VLC".into(),
            has_render: true,
            has_capture: false,
        },
    ]);
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0].display_name, "Microsoft Teams");
}

#[test]
fn apple_silicon_metal_tier_grading_native_ffi_and_unified_manifest() {
    let m3_pro = HardwareProfile {
        cpu_model: "Apple Silicon (arm64 NEON + Metal)".into(),
        logical_cores: 12,
        available_ram_mib: 18_432,
        total_ram_mib: 24_576,
        has_avx2: false,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
        has_metal: true,
    };
    let rec = recommend_for_hardware(&m3_pro);
    assert_eq!(rec.tier, HardwareTier::ClassC);
    assert!(!rec.prefers_cloud_stt);
    assert!(rec.rationale.contains("Metal"));
    assert_eq!(recommend_local_llm_model_id(&m3_pro), "gemma-4-26b-a4b-it-q4km");

    let m1_8gb = HardwareProfile {
        cpu_model: "Apple Silicon (arm64 NEON + Metal)".into(),
        logical_cores: 8,
        available_ram_mib: 9_216,
        total_ram_mib: 12_288,
        has_avx2: false,
        has_avx512: false,
        has_vulkan: false,
        vulkan_device_name: None,
        has_metal: true,
    };
    assert_eq!(recommend_for_hardware(&m1_8gb).tier, HardwareTier::ClassB);

    assert_eq!(native_runtime_library_filename_for_os("linux"), "libtranscribe.so");
    assert_eq!(native_runtime_library_filename_for_os("macos"), "libtranscribe.dylib");
    assert_eq!(native_runtime_library_filename_for_os("windows"), "transcribe.dll");

    assert_eq!(
        native_runtime_download_url_for_target("linux", "x86_64"),
        TRANSCRIBE_LINUX_X86_64_URL
    );
    assert_eq!(
        native_runtime_download_url_for_target("macos", "aarch64"),
        TRANSCRIBE_MACOS_ARM64_URL
    );
    assert_eq!(
        native_runtime_download_url_for_target("windows", "x86_64"),
        TRANSCRIBE_WINDOWS_X64_URL
    );

    assert_eq!(default_platform_dictate_shortcut_hint("macos"), "Option+Space");
    assert_eq!(default_platform_dictate_shortcut_hint("windows"), "Alt+Space");
    assert_eq!(default_platform_dictate_shortcut_hint("linux"), "Super+Shift+D");

    let manifest = r#"{
      "version": "v2.0.0",
      "notes": "Cross-platform v2.0.0",
      "pub_date": "2026-12-28T00:00:00Z",
      "platforms": {
        "linux-x86_64": { "url": "https://example.test/vh.AppImage", "signature": "sig-linux" },
        "darwin-aarch64": { "url": "https://example.test/vh.app.tar.gz", "signature": "sig-mac" },
        "windows-x86_64": { "url": "https://example.test/vh-setup.exe", "signature": "sig-win" }
      }
    }"#;
    for (plat, sig) in [
        ("linux-x86_64", "sig-linux"),
        ("darwin-aarch64", "sig-mac"),
        ("windows-x86_64", "sig-win"),
    ] {
        let (ver, entry) =
            parse_unified_latest_manifest_json(manifest, plat).expect("parse manifest");
        assert_eq!(ver, "2.0.0");
        assert_eq!(entry.signature, sig);
    }

    let assets = vec![
        ("VoiceHarness_2.0.0_aarch64.dmg".into(), "https://example.test/a.dmg".into(), 100),
        ("VoiceHarness_2.0.0_aarch64.app.tar.gz".into(), "https://example.test/a.app.tar.gz".into(), 90),
        ("VoiceHarness_2.0.0_x64_en-US.msi".into(), "https://example.test/a.msi".into(), 80),
        ("VoiceHarness_2.0.0_x64-setup.exe".into(), "https://example.test/a-setup.exe".into(), 70),
    ];
    assert_eq!(
        select_release_asset_for_channel(&assets, InstallChannel::MacOsDmg).unwrap().0,
        "VoiceHarness_2.0.0_aarch64.dmg"
    );
    assert_eq!(
        select_release_asset_for_channel(&assets, InstallChannel::MacOsAppTarGz).unwrap().0,
        "VoiceHarness_2.0.0_aarch64.app.tar.gz"
    );
    assert_eq!(
        select_release_asset_for_channel(&assets, InstallChannel::WindowsMsi).unwrap().0,
        "VoiceHarness_2.0.0_x64_en-US.msi"
    );
    assert_eq!(
        select_release_asset_for_channel(&assets, InstallChannel::WindowsNsis).unwrap().0,
        "VoiceHarness_2.0.0_x64-setup.exe"
    );
}
