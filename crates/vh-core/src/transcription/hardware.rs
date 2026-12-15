//! Linux host hardware probing (`CPU AVX-512 / AVX2`, `/proc/meminfo` `MemAvailable`,
//! optional Vulkan GPU detection) and deterministic Class A / B / C model tier grading.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use crate::error::{VhError, VhResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudSttProvider {
    GroqWhisper,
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
    #[serde(default)]
    pub spoken_languages: Vec<String>,
    #[serde(default)]
    pub best_for_language_model_id: String,
    #[serde(default)]
    pub fast_for_language_model_id: String,
    #[serde(default)]
    pub accurate_for_language_model_id: String,
    pub profile: HardwareProfile,
}

/// Detects the user's preferred spoken languages from POSIX locale environment variables
/// (`LC_ALL`, `LC_MESSAGES`, `LANG`), e.g. `de_DE.UTF-8` -> `["de", "en"]`, `en_US.UTF-8` -> `["en"]`.
pub fn detect_host_spoken_languages() -> Vec<String> {
    let raw_locale = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("LC_MESSAGES")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| std::env::var("LANG").ok().filter(|s| !s.trim().is_empty()));

    detect_spoken_languages_from_locale(raw_locale.as_deref())
}

pub fn detect_spoken_languages_from_locale(locale: Option<&str>) -> Vec<String> {
    let Some(raw) = locale else {
        return vec!["en".to_string()];
    };
    let Some(primary) = super::catalog::normalize_language_code(raw) else {
        return vec!["en".to_string()];
    };
    if primary == "en" {
        vec!["en".to_string()]
    } else {
        vec![primary, "en".to_string()]
    }
}

/// Probes Linux `/proc/cpuinfo`, `/proc/meminfo`, and `/sys/class/drm` without blocking or
/// spawning hanging GPU/D-Bus subprocesses in headless Cloud VMs.
pub fn probe_host_hardware() -> HardwareProfile {
    let logical_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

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
    }
}

fn parse_meminfo_kb(raw: &str) -> Option<u64> {
    raw.split_whitespace().next()?.parse::<u64>().ok()
}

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

fn classify_tier(profile: &HardwareProfile) -> HardwareTier {
    let has_vector_isa = profile.has_avx2 || profile.has_avx512;
    if profile.available_ram_mib < 8_192 || !has_vector_isa {
        HardwareTier::ClassA
    } else if profile.available_ram_mib >= 16_384 && (profile.has_avx512 || profile.has_vulkan) {
        HardwareTier::ClassC
    } else {
        HardwareTier::ClassB
    }
}

fn select_language_and_hardware_models(
    tier: HardwareTier,
    langs: &[String],
) -> (String, String, String, Vec<String>) {
    let catalog = super::catalog::curated_speech_model_catalog();
    let asr: Vec<&super::catalog::SpeechModelCatalogEntry> = catalog
        .iter()
        .filter(|e| e.role == super::catalog::SpeechModelRole::Asr)
        .collect();

    let compatible: Vec<&super::catalog::SpeechModelCatalogEntry> = asr
        .iter()
        .copied()
        .filter(|entry| {
            !entry.languages.is_empty()
                && langs.iter().all(|want| entry.languages.iter().any(|l| l == want))
        })
        .collect();

    let has_compat = |id: &str| compatible.iter().any(|e| e.id == id);
    let max_size_mib = match tier {
        HardwareTier::ClassA => 860.0_f32,
        HardwareTier::ClassB => 1_650.0_f32,
        HardwareTier::ClassC => 8_192.0_f32,
    };

    let within_ram: Vec<&super::catalog::SpeechModelCatalogEntry> = compatible
        .iter()
        .copied()
        .filter(|e| e.size_mib <= max_size_mib)
        .collect();
    let has_within_ram = |id: &str| within_ram.iter().any(|e| e.id == id);

    let is_en_only = langs.len() == 1 && langs[0] == "en";

    // Pick Fast: compact CPU-friendly model covering every chosen language
    let fast = if is_en_only && tier == HardwareTier::ClassA && has_within_ram("parakeet-tdt_ctc-110m") {
        "parakeet-tdt_ctc-110m".to_string()
    } else if is_en_only && tier != HardwareTier::ClassA && has_within_ram("parakeet-unified-en-0.6b") {
        "parakeet-unified-en-0.6b".to_string()
    } else if has_within_ram("cohere-transcribe-2.0-nano") {
        "cohere-transcribe-2.0-nano".to_string()
    } else if has_within_ram("canary-180m-flash") {
        "canary-180m-flash".to_string()
    } else if has_within_ram("SenseVoiceSmall") {
        "SenseVoiceSmall".to_string()
    } else if has_within_ram("whisper-small") {
        "whisper-small".to_string()
    } else {
        within_ram
            .iter()
            .min_by(|a, b| a.size_mib.total_cmp(&b.size_mib))
            .or_else(|| {
                compatible
                    .iter()
                    .min_by(|a, b| a.size_mib.total_cmp(&b.size_mib))
            })
            .map(|e| e.id.clone())
            .unwrap_or_else(|| "whisper-small".to_string())
    };

    // Pick Best: balanced accuracy + speed + word-level timestamps within hardware RAM budget
    let best = if tier == HardwareTier::ClassA {
        if has_within_ram("cohere-transcribe-2.0-nano") {
            "cohere-transcribe-2.0-nano".to_string()
        } else if has_within_ram("whisper-small") {
            "whisper-small".to_string()
        } else {
            fast.clone()
        }
    } else if is_en_only && has_within_ram("parakeet-unified-en-0.6b") {
        "parakeet-unified-en-0.6b".to_string()
    } else if tier == HardwareTier::ClassC
        && langs.len() == 1
        && langs[0] != "en"
        && has_within_ram("cohere-transcribe-2.0")
    {
        "cohere-transcribe-2.0".to_string()
    } else if has_within_ram("parakeet-ultra-Q8_0") {
        "parakeet-ultra-Q8_0".to_string()
    } else if has_within_ram("cohere-transcribe-2.0-nano") {
        "cohere-transcribe-2.0-nano".to_string()
    } else if has_within_ram("Qwen3-ASR-0.6B") {
        "Qwen3-ASR-0.6B".to_string()
    } else if has_within_ram("whisper-large-v3-turbo") {
        "whisper-large-v3-turbo".to_string()
    } else {
        fast.clone()
    };

    // Pick Accurate: highest-quality model for the chosen languages within RAM tier
    let accurate = if tier == HardwareTier::ClassC {
        if is_en_only && has_compat("Qwen3-ASR-1.7B") {
            "Qwen3-ASR-1.7B".to_string()
        } else if has_compat("cohere-transcribe-2.0") {
            "cohere-transcribe-2.0".to_string()
        } else if has_compat("Qwen3-ASR-1.7B") {
            "Qwen3-ASR-1.7B".to_string()
        } else if has_compat("whisper-large-v3") {
            "whisper-large-v3".to_string()
        } else {
            best.clone()
        }
    } else if tier == HardwareTier::ClassB {
        if has_within_ram("parakeet-ultra-Q8_0") && best != "parakeet-ultra-Q8_0" {
            "parakeet-ultra-Q8_0".to_string()
        } else if has_within_ram("whisper-large-v3") {
            "whisper-large-v3".to_string()
        } else if has_within_ram("whisper-large-v3-turbo") {
            "whisper-large-v3-turbo".to_string()
        } else if has_within_ram("Qwen3-ASR-0.6B") {
            "Qwen3-ASR-0.6B".to_string()
        } else {
            best.clone()
        }
    } else if has_within_ram("parakeet-ultra-Q8_0") {
        "parakeet-ultra-Q8_0".to_string()
    } else if has_within_ram("whisper-large-v3-turbo") {
        "whisper-large-v3-turbo".to_string()
    } else {
        best.clone()
    };

    let mut alternatives = Vec::new();
    let candidate_ids = [
        accurate.as_str(),
        fast.as_str(),
        "cohere-transcribe-2.0-nano",
        "whisper-large-v3-turbo",
    ];
    for candidate in candidate_ids {
        if candidate != best
            && has_within_ram(candidate)
            && !alternatives.iter().any(|existing| existing == candidate)
        {
            alternatives.push(candidate.to_string());
        }
    }

    (best, fast, accurate, alternatives)
}

/// Grades a `HardwareProfile` deterministically into Spec #8 / Issue #12 Class A, B, or C.
pub fn recommend_for_hardware(profile: &HardwareProfile) -> HardwareTierRecommendation {
    recommend_for_hardware_and_languages(profile, &[])
}

/// Grades a `HardwareProfile` jointly with the user's `spoken_languages` (e.g. `["de", "en"]`),
/// ensuring English-only ASR weights are never recommended for multilingual or non-English users
/// and respecting Class A / B / C RAM headroom.
pub fn recommend_for_hardware_and_languages(
    profile: &HardwareProfile,
    spoken_languages: &[String],
) -> HardwareTierRecommendation {
    let mut normalized_langs = Vec::new();
    for raw in spoken_languages {
        if let Some(code) = super::catalog::normalize_language_code(raw) {
            if !normalized_langs.contains(&code) {
                normalized_langs.push(code);
            }
        }
    }

    let tier = classify_tier(profile);
    let has_vector_isa = profile.has_avx2 || profile.has_avx512;
    let cloud_providers = vec![
        CloudSttProvider::GroqWhisper,
        CloudSttProvider::OpenAiAudio,
        CloudSttProvider::Deepgram,
    ];

    if normalized_langs.is_empty() {
        return match tier {
            HardwareTier::ClassA => {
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
                HardwareTierRecommendation {
                    tier: HardwareTier::ClassA,
                    headline: "Class A · Cloud STT or compact Nano Q8_0".into(),
                    rationale: reason,
                    prefers_cloud_stt: true,
                    recommended_asr_model_id: "cohere-transcribe-2.0-nano".into(),
                    alternative_asr_model_ids: vec![],
                    recommended_diarizer_model_id: None,
                    recommended_cloud_providers: cloud_providers,
                    spoken_languages: vec![],
                    best_for_language_model_id: "cohere-transcribe-2.0-nano".into(),
                    fast_for_language_model_id: "cohere-transcribe-2.0-nano".into(),
                    accurate_for_language_model_id: "parakeet-ultra-Q8_0".into(),
                    profile: profile.clone(),
                }
            }
            HardwareTier::ClassC => {
                let accel = match (profile.has_avx512, profile.has_vulkan) {
                    (true, true) => "AVX-512 + Vulkan",
                    (true, false) => "AVX-512 CPU",
                    (false, true) => "AVX2 + Vulkan",
                    (false, false) => "CPU",
                };
                HardwareTierRecommendation {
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
                    recommended_cloud_providers: cloud_providers,
                    spoken_languages: vec![],
                    best_for_language_model_id: "parakeet-ultra-Q8_0".into(),
                    fast_for_language_model_id: "cohere-transcribe-2.0-nano".into(),
                    accurate_for_language_model_id: "cohere-transcribe-2.0".into(),
                    profile: profile.clone(),
                }
            }
            HardwareTier::ClassB => HardwareTierRecommendation {
                tier: HardwareTier::ClassB,
                headline: "Class B · Balanced AVX2 CPU/RAM local Q8_0".into(),
                rationale: format!(
                    "{} MiB free RAM with AVX2 · parakeet-ultra-Q8_0 (706 MiB) + Nemotron-3-Diarization (104 MiB)",
                    profile.available_ram_mib
                ),
                prefers_cloud_stt: false,
                recommended_asr_model_id: "parakeet-ultra-Q8_0".into(),
                alternative_asr_model_ids: vec!["cohere-transcribe-2.0-nano".into()],
                recommended_diarizer_model_id: Some("Nemotron-3-Diarization".into()),
                recommended_cloud_providers: cloud_providers,
                spoken_languages: vec![],
                best_for_language_model_id: "parakeet-ultra-Q8_0".into(),
                fast_for_language_model_id: "cohere-transcribe-2.0-nano".into(),
                accurate_for_language_model_id: "whisper-large-v3-turbo".into(),
                profile: profile.clone(),
            },
        };
    }

    let (best, fast, accurate, alternatives) =
        select_language_and_hardware_models(tier, &normalized_langs);
    let langs_badge = normalized_langs.join(" + ").to_ascii_uppercase();
    let best_size_label = super::catalog::curated_speech_model_catalog()
        .into_iter()
        .find(|e| e.id == best)
        .map(|e| format!("{} ({:.0} MiB)", e.id, e.size_mib))
        .unwrap_or_else(|| best.clone());

    match tier {
        HardwareTier::ClassA => HardwareTierRecommendation {
            tier: HardwareTier::ClassA,
            headline: format!("Class A · Cloud STT or compact Nano Q8_0 ({langs_badge})"),
            rationale: format!(
                "{} MiB free RAM · tailored for {} -> {} (Best) or Cloud STT",
                profile.available_ram_mib,
                normalized_langs.join(", "),
                best_size_label
            ),
            prefers_cloud_stt: true,
            recommended_asr_model_id: best.clone(),
            alternative_asr_model_ids: alternatives,
            recommended_diarizer_model_id: None,
            recommended_cloud_providers: cloud_providers,
            spoken_languages: normalized_langs,
            best_for_language_model_id: best,
            fast_for_language_model_id: fast,
            accurate_for_language_model_id: accurate,
            profile: profile.clone(),
        },
        HardwareTier::ClassB => HardwareTierRecommendation {
            tier: HardwareTier::ClassB,
            headline: format!("Class B · Balanced AVX2 local Q8_0 ({langs_badge})"),
            rationale: format!(
                "{} MiB free RAM with AVX2 · tailored for {} -> {} (Best) · {} (Fast) + Nemotron-3-Diarization (104 MiB)",
                profile.available_ram_mib,
                normalized_langs.join(", "),
                best_size_label,
                fast
            ),
            prefers_cloud_stt: false,
            recommended_asr_model_id: best.clone(),
            alternative_asr_model_ids: alternatives,
            recommended_diarizer_model_id: Some("Nemotron-3-Diarization".into()),
            recommended_cloud_providers: cloud_providers,
            spoken_languages: normalized_langs,
            best_for_language_model_id: best,
            fast_for_language_model_id: fast,
            accurate_for_language_model_id: accurate,
            profile: profile.clone(),
        },
        HardwareTier::ClassC => {
            let accel = match (profile.has_avx512, profile.has_vulkan) {
                (true, true) => "AVX-512 + Vulkan",
                (true, false) => "AVX-512 CPU",
                (false, true) => "AVX2 + Vulkan",
                (false, false) => "CPU",
            };
            HardwareTierRecommendation {
                tier: HardwareTier::ClassC,
                headline: format!("Class C · High-headroom local Q8_0 ({langs_badge})"),
                rationale: format!(
                    "{} MiB free RAM with {accel} · tailored for {} -> {} (Best) · {} (Accurate) + Nemotron-3-Diarization",
                    profile.available_ram_mib,
                    normalized_langs.join(", "),
                    best_size_label,
                    accurate
                ),
                prefers_cloud_stt: false,
                recommended_asr_model_id: best.clone(),
                alternative_asr_model_ids: alternatives,
                recommended_diarizer_model_id: Some("Nemotron-3-Diarization".into()),
                recommended_cloud_providers: cloud_providers,
                spoken_languages: normalized_langs,
                best_for_language_model_id: best,
                fast_for_language_model_id: fast,
                accurate_for_language_model_id: accurate,
                profile: profile.clone(),
            }
        }
    }
}

