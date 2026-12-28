//! Linux host hardware probing (`CPU AVX-512 / AVX2`, `/proc/meminfo` `MemAvailable`,
//! optional Vulkan GPU detection) and deterministic Class A / B / C model tier grading.

use serde::{Deserialize, Serialize};
use std::fmt;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::str::FromStr;

use crate::error::{VhError, VhResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudSttProvider {
    GroqWhisper,
    #[serde(rename = "openai_audio")]
    OpenAiAudio,
    Deepgram,
}

impl CloudSttProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GroqWhisper => "groq_whisper",
            Self::OpenAiAudio => "openai_audio",
            Self::Deepgram => "deepgram",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::GroqWhisper => "Groq Whisper",
            Self::OpenAiAudio => "OpenAI Audio",
            Self::Deepgram => "Deepgram",
        }
    }

    pub fn secret_key_name(&self) -> &'static str {
        match self {
            Self::GroqWhisper => "GROQ_API_KEY",
            Self::OpenAiAudio => "OPENAI_API_KEY",
            Self::Deepgram => "DEEPGRAM_API_KEY",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            Self::GroqWhisper => "whisper-large-v3-turbo",
            Self::OpenAiAudio => "whisper-1",
            Self::Deepgram => "nova-3",
        }
    }

    pub fn default_endpoint(&self) -> &'static str {
        match self {
            Self::GroqWhisper => "https://api.groq.com/openai/v1/audio/transcriptions",
            Self::OpenAiAudio => "https://api.openai.com/v1/audio/transcriptions",
            Self::Deepgram => "https://api.deepgram.com/v1/listen",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::GroqWhisper, Self::OpenAiAudio, Self::Deepgram]
    }
}

impl fmt::Display for CloudSttProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CloudSttProvider {
    type Err = VhError;

    fn from_str(s: &str) -> VhResult<Self> {
        match s {
            "groq_whisper" => Ok(Self::GroqWhisper),
            "openai_audio" => Ok(Self::OpenAiAudio),
            "deepgram" => Ok(Self::Deepgram),
            other => Err(VhError::Validation(format!(
                "Invalid Cloud STT provider '{other}'; expected 'groq_whisper', 'openai_audio', or 'deepgram'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareTier {
    #[serde(rename = "Class A")]
    ClassA,
    #[serde(rename = "Class B")]
    ClassB,
    #[serde(rename = "Class C")]
    ClassC,
}

impl HardwareTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ClassA => "Class A",
            Self::ClassB => "Class B",
            Self::ClassC => "Class C",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub cpu_model: String,
    pub logical_cores: usize,
    pub available_ram_mib: u64,
    pub total_ram_mib: u64,
    pub has_avx2: bool,
    pub has_avx512: bool,
    pub has_vulkan: bool,
    pub vulkan_device_name: Option<String>,
    #[serde(default)]
    pub has_metal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareTierRecommendation {
    pub tier: HardwareTier,
    pub headline: String,
    pub rationale: String,
    pub prefers_cloud_stt: bool,
    pub recommended_asr_model_id: String,
    pub alternative_asr_model_ids: Vec<String>,
    pub recommended_diarizer_model_id: Option<String>,
    pub recommended_cloud_providers: Vec<CloudSttProvider>,
    pub profile: HardwareProfile,
}

/// Probes host CPU, RAM, and GPU (Linux `/proc` + `/sys/class/drm`, macOS Apple Silicon/Metal,
/// Windows non-blocking defaults) without spawning hanging subprocesses in headless CI.
pub fn probe_host_hardware() -> HardwareProfile {
    let logical_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    #[cfg(target_os = "macos")]
    {
        let is_arm64 = cfg!(target_arch = "aarch64");
        let cpu_model = if is_arm64 {
            "Apple Silicon (arm64 NEON + Metal)".to_string()
        } else {
            "macOS x86_64 CPU".to_string()
        };
        let total_ram_mib = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(|b| b / (1024 * 1024))
            .unwrap_or(16_384);
        let available_ram_mib = (total_ram_mib * 3) / 4;
        return HardwareProfile {
            cpu_model,
            logical_cores,
            available_ram_mib,
            total_ram_mib,
            has_avx2: !is_arm64,
            has_avx512: false,
            has_vulkan: false,
            vulkan_device_name: None,
            has_metal: is_arm64,
        };
    }

    #[cfg(target_os = "windows")]
    {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        let (has_avx2, has_avx512) = (
            std::arch::is_x86_feature_detected!("avx2"),
            std::arch::is_x86_feature_detected!("avx512f"),
        );
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        let (has_avx2, has_avx512) = (false, false);

        return HardwareProfile {
            cpu_model: std::env::var("PROCESSOR_IDENTIFIER")
                .unwrap_or_else(|_| "Windows x86_64 CPU".to_string()),
            logical_cores,
            available_ram_mib: 12_288,
            total_ram_mib: 16_384,
            has_avx2,
            has_avx512,
            has_vulkan: false,
            vulkan_device_name: None,
            has_metal: false,
        };
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let (mut cpu_model, mut proc_avx2, mut proc_avx512) =
            ("Linux x86_64 CPU".to_string(), false, false);
        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if let Some(rest) = line.strip_prefix("model name") {
                    if let Some((_, val)) = rest.split_once(':') {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            cpu_model = trimmed.to_string();
                        }
                    }
                } else if line.starts_with("flags") || line.starts_with("Features") {
                    if let Some((_, val)) = line.split_once(':') {
                        for flag in val.split_whitespace() {
                            if flag == "avx2" {
                                proc_avx2 = true;
                            }
                            if flag == "avx512f" {
                                proc_avx512 = true;
                            }
                        }
                    }
                }
            }
        }

        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        let (rt_avx2, rt_avx512) = (
            std::arch::is_x86_feature_detected!("avx2"),
            std::arch::is_x86_feature_detected!("avx512f"),
        );
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        let (rt_avx2, rt_avx512) = (false, false);

        let has_avx2 = proc_avx2 || rt_avx2;
        let has_avx512 = proc_avx512 || rt_avx512;

        let (mut available_ram_mib, mut total_ram_mib) = (8_192_u64, 16_384_u64);
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            let mut parsed_total_kb: Option<u64> = None;
            let mut parsed_avail_kb: Option<u64> = None;
            let mut parsed_free_kb: Option<u64> = None;
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    parsed_total_kb = parse_meminfo_kb(rest);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    parsed_avail_kb = parse_meminfo_kb(rest);
                } else if let Some(rest) = line.strip_prefix("MemFree:") {
                    parsed_free_kb = parse_meminfo_kb(rest);
                }
            }
            if let Some(tot) = parsed_total_kb {
                total_ram_mib = tot / 1024;
            }
            if let Some(avail) = parsed_avail_kb.or(parsed_free_kb) {
                available_ram_mib = avail / 1024;
            }
        }

        let (has_vulkan, vulkan_device_name) = probe_drm_vulkan_gpu();

        HardwareProfile {
            cpu_model,
            logical_cores,
            available_ram_mib,
            total_ram_mib,
            has_avx2,
            has_avx512,
            has_vulkan,
            vulkan_device_name,
            has_metal: false,
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn parse_meminfo_kb(raw: &str) -> Option<u64> {
    raw.split_whitespace().next()?.parse::<u64>().ok()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn probe_drm_vulkan_gpu() -> (bool, Option<String>) {
    let drm_root = Path::new("/sys/class/drm");
    if !drm_root.is_dir() {
        return (false, None);
    }

    // Check if Vulkan ICD manifests exist on Linux (`radv`, `nvidia`, `intel`/`anv`)
    let has_hw_icd = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"]
        .iter()
        .map(Path::new)
        .filter(|p| p.is_dir())
        .any(|dir| {
            fs::read_dir(dir)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok())
                .any(|entry| {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    name.ends_with(".json") && !name.contains("lvp") && !name.contains("lavapipe")
                })
        });

    if let Ok(entries) = fs::read_dir(drm_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let vendor_path = entry.path().join("device").join("vendor");
            if let Ok(vendor_hex) = fs::read_to_string(&vendor_path) {
                let v = vendor_hex.trim().to_ascii_lowercase();
                let vendor_label = match v.as_str() {
                    "0x1002" => Some("AMD Radeon (Vulkan)"),
                    "0x10de" => Some("NVIDIA GPU (Vulkan)"),
                    "0x8086" => Some("Intel Graphics (Vulkan)"),
                    _ => None,
                };
                if let Some(label) = vendor_label {
                    if has_hw_icd {
                        return (true, Some(label.to_string()));
                    }
                }
            }
        }
    }

    (false, None)
}

/// Grades a `HardwareProfile` deterministically into Spec #8 / Issue #12 Class A, B, or C:
/// - **Class A** (`available_ram_mib < 8192` or `!has_avx2`): recommends Cloud STT API
///   (`groq_whisper`, `openai_audio`, `deepgram`) or `cohere-transcribe-2.0-nano` (`Q8_0`, 503 MiB).
/// - **Class B** (`8192 <= available_ram_mib < 16384` and `has_avx2`, or `>= 16384` with AVX2 only):
///   recommends `parakeet-ultra-Q8_0` (`706 MiB`) + `Nemotron-3-Diarization` (`Q8_0`, `104 MiB`)
///   with `cohere-transcribe-2.0-nano` alternative.
/// - **Class C** (`available_ram_mib >= 16384` and `has_avx2` and (`has_avx512` or `has_vulkan`)):
///   recommends `parakeet-ultra-Q8_0` + `cohere-transcribe-2.0` (`Q8_0`, `2243 MiB`) +
///   `Nemotron-3-Diarization`.
pub fn recommend_for_hardware(profile: &HardwareProfile) -> HardwareTierRecommendation {
    let has_vector_isa = profile.has_avx2 || profile.has_avx512 || profile.has_metal;
    let has_gpu_accel = profile.has_vulkan || profile.has_metal;

    if profile.available_ram_mib < 8_192 || !has_vector_isa {
        let reason = if !has_vector_isa {
            format!(
                "CPU lacks AVX2 vector instructions ({} MiB free RAM) · Cloud STT or compact Q8_0 nano recommended",
                profile.available_ram_mib
            )
        } else {
            format!(
                "{} MiB free RAM (< 8,192 MiB) · Cloud STT or cohere-transcribe-2.0-nano Q8_0 (503 MiB) recommended",
                profile.available_ram_mib
            )
        };
        return HardwareTierRecommendation {
            tier: HardwareTier::ClassA,
            headline: "Class A · Cloud STT or compact Nano Q8_0".into(),
            rationale: reason,
            prefers_cloud_stt: true,
            recommended_asr_model_id: "cohere-transcribe-2.0-nano".into(),
            alternative_asr_model_ids: vec![],
            recommended_diarizer_model_id: None,
            recommended_cloud_providers: vec![
                CloudSttProvider::GroqWhisper,
                CloudSttProvider::OpenAiAudio,
                CloudSttProvider::Deepgram,
            ],
            profile: profile.clone(),
        };
    }

    if profile.available_ram_mib >= 16_384 && (profile.has_avx512 || has_gpu_accel) {
        let accel = match (profile.has_avx512, profile.has_vulkan, profile.has_metal) {
            (_, _, true) => "Apple Silicon Metal",
            (true, true, false) => "AVX-512 + Vulkan",
            (true, false, false) => "AVX-512 CPU",
            (false, true, false) => "AVX2 + Vulkan",
            (false, false, false) => "CPU",
        };
        return HardwareTierRecommendation {
            tier: HardwareTier::ClassC,
            headline: "Class C · High-headroom CPU/RAM & 2B offline Q8_0".into(),
            rationale: format!(
                "{} MiB free RAM with {accel} · parakeet-ultra-Q8_0 + cohere-transcribe-2.0 (2,243 MiB) + Nemotron-3-Diarization",
                profile.available_ram_mib
            ),
            prefers_cloud_stt: false,
            recommended_asr_model_id: "parakeet-ultra-Q8_0".into(),
            alternative_asr_model_ids: vec![
                "cohere-transcribe-2.0".into(),
                "cohere-transcribe-2.0-nano".into(),
            ],
            recommended_diarizer_model_id: Some("Nemotron-3-Diarization".into()),
            recommended_cloud_providers: vec![
                CloudSttProvider::GroqWhisper,
                CloudSttProvider::OpenAiAudio,
                CloudSttProvider::Deepgram,
            ],
            profile: profile.clone(),
        };
    }

    HardwareTierRecommendation {
        tier: HardwareTier::ClassB,
        headline: "Class B · Balanced local Q8_0".into(),
        rationale: format!(
            "{} MiB free RAM · parakeet-ultra-Q8_0 (706 MiB) + Nemotron-3-Diarization (104 MiB)",
            profile.available_ram_mib
        ),
        prefers_cloud_stt: false,
        recommended_asr_model_id: "parakeet-ultra-Q8_0".into(),
        alternative_asr_model_ids: vec!["cohere-transcribe-2.0-nano".into()],
        recommended_diarizer_model_id: Some("Nemotron-3-Diarization".into()),
        recommended_cloud_providers: vec![
            CloudSttProvider::GroqWhisper,
            CloudSttProvider::OpenAiAudio,
            CloudSttProvider::Deepgram,
        ],
        profile: profile.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_stt_provider_serde_matches_as_str_and_roundtrips() {
        for provider in CloudSttProvider::all() {
            let serialized = serde_json::to_string(&provider).expect("serialize provider");
            let expected = format!("\"{}\"", provider.as_str());
            assert_eq!(serialized, expected);

            let deserialized: CloudSttProvider =
                serde_json::from_str(&serialized).expect("deserialize provider");
            assert_eq!(deserialized, provider);
            assert_eq!(
                provider.as_str().parse::<CloudSttProvider>().unwrap(),
                provider
            );
        }
        assert_eq!(
            serde_json::to_string(&CloudSttProvider::OpenAiAudio).unwrap(),
            "\"openai_audio\""
        );
    }
}
