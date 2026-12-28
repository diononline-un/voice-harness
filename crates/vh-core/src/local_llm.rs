//! On-Device Local Polishing, Managed `llama-server` Sidecar, Anti-Hallucination
//! 3-Stage Commitment Extraction Pipeline, and Local PII Pseudonymizer.
//!
//! Provides:
//! 1. Curated Late-2026 Apache-2.0 local polishing & embedding GGUF catalog (DE + EN verified).
//! 2. `LocalLlmConfig` persisted in `app_settings.extra_json["local_llm_v1"]` and runtime
//!    `LocalLlmStatusSnapshot` hardware-aware status probing.
//! 3. Pure `llama-server` sidecar argument builder (`build_llama_server_args`) and safe binary
//!    discovery (`discover_llama_server_binary`).
//! 4. 3-stage anti-Gemini-bug extraction & reconciliation pipeline:
//!    - Speaker-turn chunking with overlap
//!    - OpenAI-compatible `llama.cpp` GBNF `json_schema` builder & HTTP caller
//!    - Deterministic evidence verification + mid-call resolution filtering + recap deduplication
//! 5. Deterministic local PII pseudonymizer (`pseudonymize_text_for_handoff`) for safe
//!    external Claude Desktop / MCP transcript handoff.

use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fmt;
use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

use crate::error::{VhError, VhResult};
use crate::service::VhService;
use crate::transcription::catalog::{
    build_loopback_aware_http_client, build_streaming_download_http_client,
    compute_download_percent_and_speed, validate_content_range_for_resume, verify_gguf_header,
    DOWNLOAD_PROGRESS_THROTTLE,
};
use crate::transcription::hardware::{probe_host_hardware, HardwareProfile};

/// Key inside `app_settings.extra_json` storing `LocalLlmConfig`.
pub const LOCAL_LLM_SETTINGS_KEY: &str = "local_llm_v1";

/// Default curated model selected for new workspaces.
pub const DEFAULT_LOCAL_LLM_MODEL_ID: &str = "qwen3.5-9b-q4km";

/// Default context window size for managed `llama-server` polishing sessions.
pub const DEFAULT_LOCAL_LLM_CTX_SIZE: u32 = 16_384;

/// Default loopback port probed for a managed `llama-server` sidecar instance.
pub const DEFAULT_LOCAL_LLM_SIDECAR_PORT: u16 = 18_080;

// ============================================================================
// 1. Curated Late-2026 On-Device Polishing & Embedding Model Catalog
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalLlmTier {
    Tier1Cpu,
    Tier2IgpuMac,
    Tier3Gpu,
    Embedding,
}

impl LocalLlmTier {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Tier1Cpu => "8-16 GB CPU Laptop",
            Self::Tier2IgpuMac => "16 GB Vulkan iGPU / Apple Silicon",
            Self::Tier3Gpu => "24 GB+ Dedicated GPU / 32 GB+ Mac",
            Self::Embedding => "Local Embeddings (All Tiers)",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tier1Cpu => "tier1_cpu",
            Self::Tier2IgpuMac => "tier2_igpu_mac",
            Self::Tier3Gpu => "tier3_gpu",
            Self::Embedding => "embedding",
        }
    }
}

impl fmt::Display for LocalLlmTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuratedLocalLlmModel {
    pub id: String,
    pub display_name: String,
    pub tier: LocalLlmTier,
    pub role: String,
    pub quantization: String,
    pub size_mib: u32,
    pub recommended_ram_gb: u16,
    pub context_window: u32,
    pub german_quality_note: String,
    pub download_url: String,
    pub filename: String,
    pub installed: bool,
    pub local_path: Option<String>,
}

/// Returns the curated Late-2026 Apache-2.0 local polishing and embedding model catalog.
pub fn curated_local_llm_catalog() -> Vec<CuratedLocalLlmModel> {
    vec![
        CuratedLocalLlmModel {
            id: "qwen3.5-4b-q4km".into(),
            display_name: "Qwen 3.5 4B".into(),
            tier: LocalLlmTier::Tier1Cpu,
            role: "chat".into(),
            quantization: "Q4_K_M".into(),
            size_mib: 2_806,
            recommended_ram_gb: 8,
            context_window: 262_144,
            german_quality_note:
                "Apache 2.0 · DE+EN · Fast CPU laptop preset"
                    .into(),
            download_url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf"
                .into(),
            filename: "Qwen3.5-4B-Q4_K_M.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "gemma-4-e4b-it-q4km".into(),
            display_name: "Gemma 4 E4B Instruct".into(),
            tier: LocalLlmTier::Tier1Cpu,
            role: "chat".into(),
            quantization: "Q4_K_M".into(),
            size_mib: 5_100,
            recommended_ram_gb: 8,
            context_window: 131_072,
            german_quality_note:
                "Apache 2.0 · DE+EN · Compact German prose & notes"
                    .into(),
            download_url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/gemma-4-E4B-it-Q4_K_M.gguf"
                .into(),
            filename: "gemma-4-E4B-it-Q4_K_M.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "qwen3.5-9b-q4km".into(),
            display_name: "Qwen 3.5 9B".into(),
            tier: LocalLlmTier::Tier2IgpuMac,
            role: "chat".into(),
            quantization: "Q4_K_M".into(),
            size_mib: 5_816,
            recommended_ram_gb: 16,
            context_window: 262_144,
            german_quality_note:
                "Apache 2.0 · DE+EN · Hybrid DeltaNet for long meetings"
                    .into(),
            download_url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf"
                .into(),
            filename: "Qwen3.5-9B-Q4_K_M.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "gemma-4-12b-it-q4km".into(),
            display_name: "Gemma 4 12B Instruct".into(),
            tier: LocalLlmTier::Tier2IgpuMac,
            role: "chat".into(),
            quantization: "Q4_0".into(),
            size_mib: 7_393,
            recommended_ram_gb: 16,
            context_window: 256_000,
            german_quality_note:
                "Apache 2.0 · DE+EN · High German prose fidelity"
                    .into(),
            download_url: "https://huggingface.co/ggml-org/gemma-4-12B-it-GGUF/resolve/main/gemma-4-12B-it-Q4_0.gguf"
                .into(),
            filename: "gemma-4-12B-it-Q4_0.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "gemma-4-26b-a4b-it-q4km".into(),
            display_name: "Gemma 4 26B-A4B MoE".into(),
            tier: LocalLlmTier::Tier3Gpu,
            role: "chat".into(),
            quantization: "UD-Q4_K_M".into(),
            size_mib: 17_306,
            recommended_ram_gb: 24,
            context_window: 256_000,
            german_quality_note:
                "Apache 2.0 · DE+EN · Fast sparse MoE throughput"
                    .into(),
            download_url: "https://huggingface.co/unsloth/gemma-4-26B-A4B-it-GGUF/resolve/main/gemma-4-26B-A4B-it-UD-Q4_K_M.gguf"
                .into(),
            filename: "gemma-4-26B-A4B-it-UD-Q4_K_M.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "muse-glimmer-1.5-30b-q4".into(),
            display_name: "Meta Muse Glimmer 1.5 (30B)".into(),
            tier: LocalLlmTier::Tier3Gpu,
            role: "chat".into(),
            quantization: "UD-Q4_K_XL".into(),
            size_mib: 16_080,
            recommended_ram_gb: 24,
            context_window: 1_048_576,
            german_quality_note:
                "Apache 2.0 · 1M context · Agentic & long-term memory"
                    .into(),
            download_url: "https://huggingface.co/unsloth/Muse-Glimmer-1.5-30B-GGUF/resolve/main/Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf"
                .into(),
            filename: "Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "qwen3.8-27b-q4km".into(),
            display_name: "Qwen 3.8 27B".into(),
            tier: LocalLlmTier::Tier3Gpu,
            role: "chat".into(),
            quantization: "UD-Q4_K_M".into(),
            size_mib: 17_000,
            recommended_ram_gb: 32,
            context_window: 262_144,
            german_quality_note:
                "Apache 2.0 · DE+EN · Deep synthesis & commitments"
                    .into(),
            download_url: "https://huggingface.co/unsloth/Qwen3.8-27B-GGUF/resolve/main/Qwen3.8-27B-UD-Q4_K_M.gguf"
                .into(),
            filename: "Qwen3.8-27B-UD-Q4_K_M.gguf".into(),
            installed: false,
            local_path: None,
        },
        CuratedLocalLlmModel {
            id: "qwen3-embedding-0.6b-q8".into(),
            display_name: "Qwen 3 Embedding 0.6B".into(),
            tier: LocalLlmTier::Embedding,
            role: "embedding".into(),
            quantization: "Q8_0".into(),
            size_mib: 640,
            recommended_ram_gb: 8,
            context_window: 32_768,
            german_quality_note:
                "Apache 2.0 · DE+EN · Multilingual clustering & search"
                    .into(),
            download_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/resolve/main/Qwen3-Embedding-0.6B-Q8_0.gguf"
                .into(),
            filename: "Qwen3-Embedding-0.6B-Q8_0.gguf".into(),
            installed: false,
            local_path: None,
        },
    ]
}

/// Recommends the best curated local polishing model ID for the probed host hardware profile.
pub fn recommend_local_llm_model_id(profile: &HardwareProfile) -> String {
    let has_gpu = profile.has_vulkan || profile.has_metal;
    if profile.total_ram_mib >= 32_768 && has_gpu {
        "muse-glimmer-1.5-30b-q4".into()
    } else if profile.total_ram_mib >= 24_576 && has_gpu {
        "gemma-4-26b-a4b-it-q4km".into()
    } else if profile.total_ram_mib >= 15_360 && has_gpu {
        "gemma-4-12b-it-q4km".into()
    } else if profile.total_ram_mib >= 14_336 {
        "qwen3.5-9b-q4km".into()
    } else {
        "gemma-4-e4b-it-q4km".into()
    }
}

/// Scans candidate directories for installed curated local LLM GGUF files.
pub fn discover_local_llm_models(search_dirs: &[PathBuf]) -> Vec<CuratedLocalLlmModel> {
    let mut catalog = curated_local_llm_catalog();
    for model in &mut catalog {
        if let Some(found) = find_model_file_in_dirs(search_dirs, &model.filename) {
            model.installed = true;
            model.local_path = Some(found.to_string_lossy().into_owned());
        }
    }
    catalog
}

fn find_model_file_in_dirs(search_dirs: &[PathBuf], filename: &str) -> Option<PathBuf> {
    let target_lower = filename.to_ascii_lowercase();
    for dir in search_dirs {
        if !dir.is_dir() {
            continue;
        }
        // 1. Direct flat match
        let direct = dir.join(filename);
        if direct.is_file() && verify_gguf_header(&direct).is_ok() {
            return Some(direct);
        }
        // 2. Shallow case-insensitive scan inside dir and Hugging Face hub snapshot layout
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let matches_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case(&target_lower))
                        .unwrap_or(false);
                    if matches_name && verify_gguf_header(&path).is_ok() {
                        return Some(path);
                    }
                } else if path.is_dir() {
                    let snapshots_dir = path.join("snapshots");
                    if snapshots_dir.is_dir() {
                        if let Ok(snaps) = fs::read_dir(snapshots_dir) {
                            for snap in snaps.flatten() {
                                let candidate = snap.path().join(filename);
                                if candidate.is_file() && verify_gguf_header(&candidate).is_ok() {
                                    return Some(candidate);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

// ============================================================================
// 2. Local Polishing Engine Config, 3-Mode Setup Profile & Status
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupProfileMode {
    /// 100% on-device speech transcription + on-device polishing LLM (zero external calls).
    #[default]
    LocalOnly,
    /// On-device speech transcription (audio never leaves PC) + BYOK / Zero-Retention LLM API.
    Hybrid,
    /// Lightweight mode for low-RAM PCs: Cloud STT + BYOK / Zero-Retention LLM API.
    CloudApi,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LocalLlmConfig {
    pub enabled: bool,
    pub setup_profile: SetupProfileMode,
    pub selected_model_id: String,
    pub prefer_gpu_vulkan: bool,
    pub ctx_size: u32,
    pub sidecar_binary_override: Option<String>,
    pub pseudonymize_external_handoff: bool,
}

impl Default for LocalLlmConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            setup_profile: SetupProfileMode::LocalOnly,
            selected_model_id: DEFAULT_LOCAL_LLM_MODEL_ID.to_string(),
            prefer_gpu_vulkan: true,
            ctx_size: DEFAULT_LOCAL_LLM_CTX_SIZE,
            sidecar_binary_override: None,
            pseudonymize_external_handoff: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLlmStatusSnapshot {
    pub config: LocalLlmConfig,
    pub sidecar_installed: bool,
    pub sidecar_path: Option<String>,
    pub sidecar_running: bool,
    pub sidecar_endpoint: Option<String>,
    pub detected_external_servers: Vec<String>,
    pub recommended_model_id: String,
    pub models: Vec<CuratedLocalLlmModel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLlmDownloadProgress {
    pub target_id: String,
    pub label: String,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub bytes_per_sec: u64,
    pub phase: String,
}

// ============================================================================
// 3. Managed `llama-server` Sidecar Helper
// ============================================================================

/// Builds deterministic production CLI arguments for the managed `llama-server` sidecar.
///
/// Binds strictly to loopback (`127.0.0.1`), enables Jinja chat templates, quantizes KV caches
/// to `q8_0` (`-ctk q8_0 -ctv q8_0`), enables Flash Attention (`--flash-attn on`), and sets GPU
/// layer offloading (`-ngl 99` when `use_gpu` is true, `-ngl 0` for CPU-only execution).
pub fn build_llama_server_args(
    model_path: &Path,
    port: u16,
    api_key: &str,
    ctx_size: u32,
    use_gpu: bool,
) -> Vec<String> {
    let mut args = vec![
        "--model".to_string(),
        model_path.to_string_lossy().into_owned(),
        "--host".to_string(),
        "127.0.0.1".to_string(),
        "--port".to_string(),
        port.to_string(),
    ];

    let trimmed_key = api_key.trim();
    if !trimmed_key.is_empty() {
        args.push("--api-key".to_string());
        args.push(trimmed_key.to_string());
    }

    args.extend([
        "--ctx-size".to_string(),
        ctx_size.max(512).to_string(),
        "--jinja".to_string(),
        "-ctk".to_string(),
        "q8_0".to_string(),
        "-ctv".to_string(),
        "q8_0".to_string(),
        "--flash-attn".to_string(),
        "on".to_string(),
        "-ngl".to_string(),
        if use_gpu { "99" } else { "0" }.to_string(),
    ]);

    args
}

/// Safely locates the `llama-server` binary without spawning subprocesses.
///
/// Search priority:
/// 1. Explicit `override_path` (when non-empty and pointing to an existing file).
/// 2. `<config_dir>/../runtime/llama-server`.
/// 3. `~/.local/share/voice-harness/llm-runtime/llama-server` (respecting `XDG_DATA_HOME`).
/// 4. `$PATH` (`llama-server` executable).
pub fn discover_llama_server_binary(
    config_dir: &Path,
    override_path: Option<&str>,
) -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };

    // 1. Explicit user override
    if let Some(raw) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. Sibling app runtime directory: `config_dir/../runtime/llama-server`
    if let Some(parent) = config_dir.parent() {
        let managed = parent.join("runtime").join(bin_name);
        if managed.is_file() {
            return Some(managed);
        }
    }

    // 3. XDG / user local data directory: `~/.local/share/voice-harness/llm-runtime/llama-server`
    if let Some(local_data) = user_local_data_dir() {
        let shared_runtime = local_data
            .join("voice-harness")
            .join("llm-runtime")
            .join(bin_name);
        if shared_runtime.is_file() {
            return Some(shared_runtime);
        }
    }

    // 4. `$PATH` lookup requiring executable permissions on Unix
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

fn user_local_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        let p = PathBuf::from(xdg);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
}

fn user_hf_hub_dir() -> Option<PathBuf> {
    if let Some(hf_hub) = env::var_os("HF_HUB_CACHE") {
        let p = PathBuf::from(hf_hub);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    if let Some(hf_home) = env::var_os("HF_HOME") {
        let p = PathBuf::from(hf_home);
        if !p.as_os_str().is_empty() {
            return Some(p.join("hub"));
        }
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache").join("huggingface").join("hub"))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn is_loopback_port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(25)).is_ok()
}

struct RunningLlamaSidecar {
    child: Child,
    binary_path: PathBuf,
    model_path: PathBuf,
    prefer_gpu_vulkan: bool,
    ctx_size: u32,
    port: u16,
}

static MANAGED_LLAMA_SIDECAR: OnceLock<Mutex<Option<RunningLlamaSidecar>>> = OnceLock::new();

fn managed_sidecar_lock() -> &'static Mutex<Option<RunningLlamaSidecar>> {
    MANAGED_LLAMA_SIDECAR.get_or_init(|| Mutex::new(None))
}

/// Cleanly stops the process-managed `llama-server` sidecar, if running.
/// Never panics even if the supervisor mutex was poisoned.
pub fn shutdown_managed_local_llm_sidecar() {
    let taken = match managed_sidecar_lock().lock() {
        Ok(mut guard) => guard.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    };
    if let Some(mut running) = taken {
        let _ = running.child.kill();
        let _ = running.child.wait();
    }
}

fn local_llm_sidecar_config_changed(old: &LocalLlmConfig, new: &LocalLlmConfig) -> bool {
    old.enabled != new.enabled
        || old.selected_model_id != new.selected_model_id
        || old.prefer_gpu_vulkan != new.prefer_gpu_vulkan
        || old.ctx_size != new.ctx_size
        || old.sidecar_binary_override != new.sidecar_binary_override
}

fn is_shared_library_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".so")
        || lower.contains(".so.")
        || lower.ends_with(".dylib")
        || lower.ends_with(".dll")
}

/// Copies `llama-server` (`llama-server.exe` on Windows) and all sibling shared libraries
/// (`*.so*` / `*.dylib` / `*.dll`) from an extracted archive subdirectory into `runtime_dir`
/// so dynamic linking succeeds cleanly.
fn promote_extracted_llama_runtime_from_dir(src_dir: &Path, runtime_dir: &Path) -> bool {
    let bin_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    let src_bin = src_dir.join(bin_name);
    if !src_bin.is_file() {
        return false;
    }
    let target_bin = runtime_dir.join(bin_name);
    if src_bin != target_bin {
        let _ = fs::copy(&src_bin, &target_bin);
    }
    if let Ok(entries) = fs::read_dir(src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if is_shared_library_filename(name) {
                let dest = runtime_dir.join(name);
                if path != dest {
                    let _ = fs::copy(&path, &dest);
                }
            }
        }
    }
    true
}

#[cfg(unix)]
fn prepend_ld_library_path(dir: &Path, existing: Option<&std::ffi::OsStr>) -> std::ffi::OsString {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(raw) = existing {
        if !raw.is_empty() {
            paths.extend(env::split_paths(raw));
        }
    }
    env::join_paths(paths).unwrap_or_else(|_| dir.as_os_str().to_os_string())
}

// ============================================================================
// 4. 3-Stage Anti-Gemini-Bug Extraction & Reconciliation Pipeline
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractedSpeechActKind {
    CommitmentOpen,
    DecisionResolved,
    CompletedUpdate,
    TentativeIdea,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedCommitmentCandidate {
    pub rationale: String,
    #[serde(alias = "speech_act")]
    pub speech_act: ExtractedSpeechActKind,
    pub direction: String,
    pub text: String,
    #[serde(default, alias = "owner_hint")]
    pub owner_hint: Option<String>,
    #[serde(default, alias = "due_hint")]
    pub due_hint: Option<String>,
    pub evidence: String,
    #[serde(alias = "source_ms")]
    pub source_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptTurnChunk {
    pub chunk_index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub turn_count: usize,
    pub text: String,
}

/// Formats `(start_ms, speaker_opt, text)` turns into speaker-turn chunks bounded by
/// `max_chars_per_chunk`, retaining `overlap_turns` trailing turns as boundary context
/// between consecutive chunks.
pub fn chunk_transcript_by_speaker_turns(
    blocks: &[(i64, Option<String>, String)],
    max_chars_per_chunk: usize,
    overlap_turns: usize,
) -> Vec<TranscriptTurnChunk> {
    let formatted_turns: Vec<(i64, String)> = blocks
        .iter()
        .filter_map(|(ms, speaker, raw_text)| {
            let trimmed = raw_text.trim();
            if trimmed.is_empty() {
                return None;
            }
            let ts = format_ms_mm_ss(*ms);
            let line = match speaker.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(spk) => format!("[{ts}] {spk}: {trimmed}"),
                None => format!("[{ts}] {trimmed}"),
            };
            Some((*ms, line))
        })
        .collect();

    if formatted_turns.is_empty() {
        return Vec::new();
    }

    let limit = max_chars_per_chunk.max(1);
    let mut chunks = Vec::new();
    let mut start_idx = 0usize;

    while start_idx < formatted_turns.len() {
        let mut end_idx = start_idx;
        let mut char_len = 0usize;

        while end_idx < formatted_turns.len() {
            let turn_chars = formatted_turns[end_idx].1.chars().count();
            let sep_chars = if end_idx == start_idx { 0 } else { 1 };
            if end_idx > start_idx && char_len + sep_chars + turn_chars > limit {
                break;
            }
            char_len += sep_chars + turn_chars;
            end_idx += 1;
        }

        let slice = &formatted_turns[start_idx..end_idx];
        let start_ms = slice.first().map(|t| t.0).unwrap_or(0);
        let end_ms = slice.last().map(|t| t.0).unwrap_or(start_ms);
        let text = slice
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        chunks.push(TranscriptTurnChunk {
            chunk_index: chunks.len(),
            start_ms,
            end_ms,
            turn_count: slice.len(),
            text,
        });

        if end_idx >= formatted_turns.len() {
            break;
        }

        let effective_overlap = overlap_turns.min(slice.len().saturating_sub(1));
        let next_start = end_idx.saturating_sub(effective_overlap);
        start_idx = next_start.max(start_idx + 1);
    }

    chunks
}

/// Deterministic anti-hallucination evidence verification guard.
///
/// Returns `true` when `evidence` either appears as a normalized substring of
/// `transcript_chunk` or achieves >= 0.72 multiset token overlap against the transcript.
pub fn verify_evidence_in_transcript(evidence: &str, transcript_chunk: &str) -> bool {
    let norm_ev = normalize_for_matching(evidence);
    let norm_tr = normalize_for_matching(transcript_chunk);

    if norm_ev.is_empty() || norm_tr.is_empty() {
        return false;
    }

    let ev_tokens: Vec<&str> = norm_ev.split_whitespace().collect();
    if ev_tokens.is_empty() || (ev_tokens.len() == 1 && ev_tokens[0].chars().count() < 4) {
        return false;
    }

    if norm_tr.contains(&norm_ev) {
        return true;
    }

    let mut tr_counts: HashMap<&str, usize> = HashMap::new();
    for tok in norm_tr.split_whitespace() {
        *tr_counts.entry(tok).or_insert(0) += 1;
    }

    let mut matched = 0usize;
    for tok in &ev_tokens {
        if let Some(count) = tr_counts.get_mut(tok) {
            if *count > 0 {
                *count -= 1;
                matched += 1;
            }
        }
    }

    (matched as f64) / (ev_tokens.len() as f64) >= 0.72
}

const RESOLUTION_SIGNALS: &[&str] = &[
    // German resolution / cancellation / completion cues
    "erledigt",
    "schon gemacht",
    "hab ich gerade",
    "habe ich gerade",
    "ist bereits",
    "schon erledigt",
    "brauchen wir nicht",
    "brauchst du nicht",
    "hat sich erledigt",
    "doch nicht",
    "abgesagt",
    "schon verschickt",
    "gerade verschickt",
    "gerade erledigt",
    "geklärt",
    "geklaert",
    // English resolution / cancellation / completion cues
    "already done",
    "resolved",
    "never mind",
    "nevermind",
    "no longer needed",
    "dont bother",
    "don't bother",
    "just sent",
    "just finished",
    "already sent",
    "handled it",
    "taken care of",
    "scratch that",
    "cancel that",
    "we can skip",
];

const TOPIC_STOPWORDS: &[&str] = &[
    // German function words & generic commitment verbs
    "aber", "alle", "alles", "also", "auch", "auf", "aus", "bei", "bereits", "bin", "bis",
    "bitte", "brauchen", "brauchst", "dann", "das", "dass", "dein", "deine", "dem", "den", "der",
    "des", "dich", "die", "dies", "diese", "dir", "doch", "dort", "durch", "ein", "eine", "einem",
    "einen", "einer", "erledigt", "euch", "für", "fuer", "gemacht", "gerade", "gern", "gerne",
    "gibt", "gut", "hab", "habe", "haben", "hat", "hatte", "heute", "hier", "ich", "ihm", "ihn",
    "ihr", "ihre", "ist", "jetzt", "kann", "kein", "keine", "kommen", "können", "koennen",
    "machen", "mal", "man", "mehr", "mein", "meine", "mich", "mir", "mit", "morgen", "muss",
    "müssen", "muessen", "nach", "nein", "nicht", "noch", "nun", "nur", "oder", "okay", "per",
    "prüfen", "pruefen", "schicke", "schicken", "schon", "sehr", "sein", "seine", "senden",
    "sich", "sie", "sind", "soll", "sollen", "sollte", "später", "spaeter", "über", "ueber",
    "und", "uns", "unser", "verschickt", "vom", "von", "vor", "war", "was", "weil", "weiter",
    "wenn", "werden", "wie", "will", "wir", "wird", "wollen", "würde", "wuerde", "zum", "zur",
    // English function words & generic commitment verbs
    "about", "after", "again", "all", "already", "also", "and", "any", "are", "because", "been",
    "before", "bother", "but", "can", "cancel", "check", "could", "did", "does", "done", "dont",
    "finished", "for", "from", "get", "going", "got", "had", "handled", "has", "have", "her",
    "here", "him", "his", "how", "into", "its", "just", "later", "let", "like", "longer", "make",
    "maybe", "mind", "more", "must", "need", "needed", "never", "nevermind", "not", "now", "off",
    "okay", "one", "only", "our", "out", "over", "please", "really", "resolved", "review", "said",
    "same", "scratch", "send", "sent", "she", "should", "skip", "some", "still", "sure", "take",
    "taken", "tell", "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "thing", "think", "this", "those", "time", "today", "tomorrow", "too", "update", "very",
    "want", "was", "way", "were", "what", "when", "where", "which", "who", "will", "with",
    "would", "yes", "yet", "you", "your",
];

/// Reconciles extracted commitment candidates against the full transcript to eliminate
/// hallucinations, mid-call resolved items ("Gemini bug"), non-open speech acts, and
/// end-of-call recap duplicates.
pub fn reconcile_commitment_candidates(
    candidates: Vec<ExtractedCommitmentCandidate>,
    full_transcript: &str,
) -> Vec<ExtractedCommitmentCandidate> {
    // Stage 1: Anti-hallucination evidence verification + non-empty text gate
    let mut verified: Vec<ExtractedCommitmentCandidate> = candidates
        .into_iter()
        .filter(|c| {
            !c.text.trim().is_empty() && verify_evidence_in_transcript(&c.evidence, full_transcript)
        })
        .collect();

    // Sort chronologically so earlier commitments and later resolutions compare deterministically
    verified.sort_by_key(|c| c.source_ms);

    // Collect explicit resolution/completion events emitted by Stage 1 extraction
    let resolution_events: Vec<&ExtractedCommitmentCandidate> = verified
        .iter()
        .filter(|c| {
            matches!(
                c.speech_act,
                ExtractedSpeechActKind::DecisionResolved | ExtractedSpeechActKind::CompletedUpdate
            )
        })
        .collect();

    // Pre-split transcript lines for chronological turn-level resolution scanning
    let transcript_lines: Vec<&str> = full_transcript
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    // Stage 2: Keep only `CommitmentOpen` items not resolved later in the call
    let mut open_candidates: Vec<ExtractedCommitmentCandidate> = Vec::new();
    for cand in &verified {
        if cand.speech_act != ExtractedSpeechActKind::CommitmentOpen {
            continue;
        }

        let cand_topics = extract_topic_tokens(&format!("{} {}", cand.text, cand.evidence));

        // Check A: Resolved by a later explicit `DecisionResolved` or `CompletedUpdate` candidate
        let resolved_by_candidate = resolution_events.iter().any(|res| {
            if res.source_ms < cand.source_ms {
                return false;
            }
            let res_topics = extract_topic_tokens(&format!("{} {}", res.text, res.evidence));
            has_resolution_topic_overlap(&cand_topics, &res_topics)
        });
        if resolved_by_candidate {
            continue;
        }

        // Check B: Resolved by a later transcript turn carrying a DE/EN resolution signal
        let resolved_by_transcript =
            is_resolved_in_later_transcript_turns(&cand.evidence, &cand_topics, &transcript_lines);
        if resolved_by_transcript {
            continue;
        }

        open_candidates.push(cand.clone());
    }

    // Stage 3: Deduplicate restated end-of-call recaps while preserving earliest grounded timestamp
    // and merging richer owner/due metadata from restatements.
    let mut deduped: Vec<ExtractedCommitmentCandidate> = Vec::new();
    for cand in open_candidates {
        let cand_topics = extract_topic_tokens(&format!("{} {}", cand.text, cand.evidence));
        if let Some(existing) = deduped.iter_mut().find(|prev| {
            let directions_compatible = prev.direction.eq_ignore_ascii_case(&cand.direction)
                || prev.direction.eq_ignore_ascii_case("mutual")
                || cand.direction.eq_ignore_ascii_case("mutual");
            if !directions_compatible {
                return false;
            }
            let prev_topics = extract_topic_tokens(&format!("{} {}", prev.text, prev.evidence));
            is_duplicate_commitment_topic(&prev_topics, &cand_topics)
        }) {
            if existing
                .owner_hint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none()
            {
                existing.owner_hint = cand.owner_hint.clone();
            }
            if existing
                .due_hint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none()
            {
                existing.due_hint = cand.due_hint.clone();
            }
            if existing.direction.eq_ignore_ascii_case("mutual")
                && !cand.direction.eq_ignore_ascii_case("mutual")
            {
                existing.direction = cand.direction.clone();
            }
            continue;
        }

        deduped.push(cand);
    }

    deduped
}

fn is_resolved_in_later_transcript_turns(
    evidence: &str,
    cand_topics: &HashSet<String>,
    transcript_lines: &[&str],
) -> bool {
    if transcript_lines.is_empty() || cand_topics.is_empty() {
        return false;
    }

    let origin_idx = find_evidence_line_index(evidence, transcript_lines);
    let search_start = origin_idx.map(|idx| idx + 1).unwrap_or(0);

    for line in transcript_lines.iter().skip(search_start) {
        if !contains_resolution_signal(line) {
            continue;
        }
        let line_topics = extract_topic_tokens(line);
        if has_resolution_topic_overlap(cand_topics, &line_topics) {
            return true;
        }
    }

    false
}

fn find_evidence_line_index(evidence: &str, lines: &[&str]) -> Option<usize> {
    let norm_ev = normalize_for_matching(evidence);
    if norm_ev.is_empty() {
        return None;
    }
    // Prefer exact normalized line match first
    for (idx, line) in lines.iter().enumerate() {
        if normalize_for_matching(line).contains(&norm_ev) {
            return Some(idx);
        }
    }
    // Fallback to highest token-overlap line
    let ev_tokens: HashSet<String> = norm_ev.split_whitespace().map(str::to_string).collect();
    let mut best: Option<(usize, f64)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let line_tokens: HashSet<String> = normalize_for_matching(line)
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if line_tokens.is_empty() {
            continue;
        }
        let overlap = ev_tokens.intersection(&line_tokens).count() as f64 / ev_tokens.len() as f64;
        if overlap >= 0.55 && best.map(|(_, score)| overlap > score).unwrap_or(true) {
            best = Some((idx, overlap));
        }
    }
    best.map(|(idx, _)| idx)
}

fn contains_resolution_signal(text: &str) -> bool {
    let lowered = text.to_lowercase();
    let normalized = normalize_for_matching(text);
    RESOLUTION_SIGNALS
        .iter()
        .any(|sig| lowered.contains(sig) || normalized.contains(sig))
}

fn extract_topic_tokens(text: &str) -> HashSet<String> {
    normalize_for_matching(text)
        .split_whitespace()
        .filter(|tok| {
            let char_len = tok.chars().count();
            let has_alpha = tok.chars().any(|c| c.is_alphabetic());
            let has_digit = tok.chars().any(|c| c.is_ascii_digit());
            has_alpha
                && (char_len >= 3 || (char_len >= 2 && has_digit))
                && !is_topic_stopword(tok)
        })
        .map(str::to_string)
        .collect()
}

fn is_topic_stopword(tok: &str) -> bool {
    TOPIC_STOPWORDS.contains(&tok)
}

fn has_resolution_topic_overlap(
    open_topics: &HashSet<String>,
    resolution_topics: &HashSet<String>,
) -> bool {
    if open_topics.is_empty() || resolution_topics.is_empty() {
        return false;
    }
    let shared: Vec<&String> = open_topics.intersection(resolution_topics).collect();
    if shared.is_empty() {
        return false;
    }
    let min_len = open_topics.len().min(resolution_topics.len()) as f64;
    let containment = (shared.len() as f64) / min_len;

    if shared.len() >= 2 && containment >= 0.35 {
        return true;
    }
    // Single strong domain noun/identifier match when the resolution turn is concise
    shared.len() == 1
        && shared[0].chars().count() >= 5
        && containment >= 0.50
}

fn is_duplicate_commitment_topic(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let intersection = a.intersection(b).count() as f64;
    if intersection == 0.0 {
        return false;
    }
    let min_len = a.len().min(b.len()) as f64;
    let union_len = a.union(b).count() as f64;
    let containment = intersection / min_len;
    let jaccard = intersection / union_len;
    (intersection >= 2.0 && containment >= 0.60) || jaccard >= 0.50
}

fn normalize_for_matching(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_was_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            last_was_space = false;
        } else if !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn format_ms_mm_ss(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

/// Builds the flat OpenAI-compatible `llama.cpp` GBNF `json_schema` response format.
///
/// Places `rationale` FIRST in `required` before `speech_act` and `direction` so models
/// running with `enable_thinking: false` ground their classification before emitting labels,
/// and enforces `additionalProperties: false` throughout.
pub fn build_gbnf_extraction_response_format() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "commitment_extraction_v1",
            "strict": true,
            "schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["items"],
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": [
                                "rationale",
                                "speech_act",
                                "direction",
                                "text",
                                "owner_hint",
                                "due_hint",
                                "evidence",
                                "source_ms"
                            ],
                            "properties": {
                                "rationale": {
                                    "type": "string",
                                    "description": "Brief reasoning citing whether the commitment remains open or was resolved later"
                                },
                                "speech_act": {
                                    "type": "string",
                                    "enum": [
                                        "commitment_open",
                                        "decision_resolved",
                                        "completed_update",
                                        "tentative_idea"
                                    ]
                                },
                                "direction": {
                                    "type": "string",
                                    "enum": ["i_owe", "they_owe", "mutual"]
                                },
                                "text": { "type": "string" },
                                "owner_hint": { "type": ["string", "null"] },
                                "due_hint": { "type": ["string", "null"] },
                                "evidence": {
                                    "type": "string",
                                    "description": "Verbatim quote from the transcript chunk supporting this item"
                                },
                                "source_ms": { "type": "integer" }
                            }
                        }
                    }
                }
            }
        }
    })
}

/// Builds an OpenAI-compatible `/v1/chat/completions` request payload configured for
/// `llama-server` GBNF structured JSON extraction with `enable_thinking: false`.
pub fn build_gbnf_extraction_request_payload(
    model: &str,
    system_prompt: &str,
    transcript_chunk: &str,
) -> Value {
    json!({
        "model": model,
        "temperature": 0.1,
        "chat_template_kwargs": {
            "enable_thinking": false
        },
        "response_format": build_gbnf_extraction_response_format(),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": transcript_chunk }
        ]
    })
}

#[derive(Debug, Deserialize)]
struct GbnfExtractionEnvelope {
    #[serde(default)]
    items: Vec<ExtractedCommitmentCandidate>,
}

/// Executes a GBNF-constrained commitment extraction call against a local OpenAI-compatible
/// `llama-server` (or Ollama/LM Studio) endpoint using loopback-aware HTTP client settings.
pub async fn request_local_gbnf_extraction(
    endpoint_base_url: &str,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    transcript_chunk: &str,
) -> VhResult<Vec<ExtractedCommitmentCandidate>> {
    let trimmed_base = endpoint_base_url.trim().trim_end_matches('/');
    if trimmed_base.is_empty() {
        return Err(VhError::Validation(
            "Local LLM endpoint URL cannot be empty".into(),
        ));
    }
    let url = if trimmed_base.ends_with("/chat/completions") {
        trimmed_base.to_string()
    } else if trimmed_base.ends_with("/v1") {
        format!("{trimmed_base}/chat/completions")
    } else {
        format!("{trimmed_base}/v1/chat/completions")
    };

    let client = build_loopback_aware_http_client(&url)?;
    let payload = build_gbnf_extraction_request_payload(model, system_prompt, transcript_chunk);

    let mut req = client
        .post(&url)
        .header("content-type", "application/json")
        .json(&payload);
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.header("Authorization", format!("Bearer {key}"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| VhError::Provider(format!("Local LLM extraction request failed: {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(VhError::Provider(format!(
            "Local LLM extraction returned HTTP {status}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| VhError::Provider(format!("Invalid local LLM JSON response: {e}")))?;

    let content = body
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            VhError::Provider("Local LLM extraction response missing choices[0].message.content".into())
        })?;

    let envelope: GbnfExtractionEnvelope = serde_json::from_str(content.trim()).map_err(|e| {
        VhError::Provider(format!(
            "Failed to parse GBNF commitment extraction JSON: {e}"
        ))
    })?;

    Ok(envelope.items)
}

// ============================================================================
// 5. Local PII Pseudonymizer
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PseudonymizeResult {
    pub sanitized_text: String,
    /// Deterministic mapping pairs of `(placeholder, original_value)` in order of assignment,
    /// e.g. `("[EMAIL_1]", "max@firma.de")`.
    pub replacements: Vec<(String, String)>,
}

struct PseudonymRegistry {
    prefix: &'static str,
    next_index: usize,
    key_to_placeholder: HashMap<String, String>,
    replacements: Vec<(String, String)>,
}

impl PseudonymRegistry {
    fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            next_index: 1,
            key_to_placeholder: HashMap::new(),
            replacements: Vec::new(),
        }
    }

    fn assign(&mut self, canonical_key: String, original: &str) -> String {
        if let Some(existing) = self.key_to_placeholder.get(&canonical_key) {
            return existing.clone();
        }
        let placeholder = format!("[{}_{}]", self.prefix, self.next_index);
        self.next_index += 1;
        self.key_to_placeholder
            .insert(canonical_key, placeholder.clone());
        self.replacements
            .push((placeholder.clone(), original.to_string()));
        placeholder
    }
}

/// Deterministically replaces emails, IBANs, phone numbers, and known person/project names
/// with `[EMAIL_N]`, `[IBAN_N]`, `[PHONE_N]`, `[PROJECT_N]`, and `[PERSON_N]` placeholders
/// for safe external handoff (e.g., Claude Desktop / MCP).
pub fn pseudonymize_text_for_handoff(
    text: &str,
    known_people: &[String],
    known_projects: &[String],
) -> PseudonymizeResult {
    let mut email_reg = PseudonymRegistry::new("EMAIL");
    let mut iban_reg = PseudonymRegistry::new("IBAN");
    let mut phone_reg = PseudonymRegistry::new("PHONE");
    let mut project_reg = PseudonymRegistry::new("PROJECT");
    let mut person_reg = PseudonymRegistry::new("PERSON");

    let step1 = replace_emails(text, &mut email_reg);
    let step2 = replace_ibans(&step1, &mut iban_reg);
    let step3 = replace_phone_numbers(&step2, &mut phone_reg);
    let step4 = replace_known_entities(&step3, known_projects, &mut project_reg);
    let sanitized_text = replace_known_entities(&step4, known_people, &mut person_reg);

    let mut replacements = Vec::new();
    replacements.extend(email_reg.replacements);
    replacements.extend(iban_reg.replacements);
    replacements.extend(phone_reg.replacements);
    replacements.extend(project_reg.replacements);
    replacements.extend(person_reg.replacements);

    PseudonymizeResult {
        sanitized_text,
        replacements,
    }
}

/// Restores `[PLACEHOLDER_N]` tokens back to their original values using `replacements`.
pub fn restore_pseudonymized_text(text: &str, replacements: &[(String, String)]) -> String {
    let mut restored = text.to_string();
    for (placeholder, original) in replacements {
        restored = restored.replace(placeholder, original);
    }
    restored
}

fn replace_emails(text: &str, reg: &mut PseudonymRegistry) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < len {
        if let Some((end_idx, slice)) = try_match_email(text, &chars, i) {
            let key = slice.to_ascii_lowercase();
            let token = reg.assign(key, slice);
            out.push_str(&token);
            i = end_idx;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }
    out
}

fn try_match_email<'a>(
    text: &'a str,
    chars: &[(usize, char)],
    start: usize,
) -> Option<(usize, &'a str)> {
    let len = chars.len();
    // Require non-email boundary before start
    if start > 0 && is_email_local_char(chars[start - 1].1) {
        return None;
    }
    if !chars[start].1.is_ascii_alphanumeric() {
        return None;
    }

    let mut idx = start;
    while idx < len && is_email_local_char(chars[idx].1) {
        idx += 1;
    }
    if idx == start || idx >= len || chars[idx].1 != '@' {
        return None;
    }
    // Local part must not end with dot
    if chars[idx - 1].1 == '.' {
        return None;
    }

    let domain_start = idx + 1;
    idx = domain_start;
    while idx < len && (chars[idx].1.is_ascii_alphanumeric() || chars[idx].1 == '-' || chars[idx].1 == '.') {
        idx += 1;
    }
    // Trim trailing dots/hyphens (e.g. sentence-ending period after email)
    while idx > domain_start && (chars[idx - 1].1 == '.' || chars[idx - 1].1 == '-') {
        idx -= 1;
    }
    if idx <= domain_start {
        return None;
    }

    let start_byte = chars[start].0;
    let end_byte = if idx < len { chars[idx].0 } else { text.len() };
    let candidate = &text[start_byte..end_byte];

    let (_, domain) = candidate.split_once('@')?;
    let mut label_count = 0usize;
    let mut last_label = "";
    for label in domain.split('.') {
        if label.is_empty() || label.starts_with('-') || label.ends_with('-') {
            return None;
        }
        label_count += 1;
        last_label = label;
    }
    if label_count < 2
        || last_label.len() < 2
        || !last_label.chars().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }

    Some((idx, candidate))
}

fn is_email_local_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

fn replace_ibans(text: &str, reg: &mut PseudonymRegistry) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < len {
        if let Some((end_idx, slice, compact_key)) = try_match_iban(text, &chars, i) {
            let token = reg.assign(compact_key, slice);
            out.push_str(&token);
            i = end_idx;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }
    out
}

fn try_match_iban<'a>(
    text: &'a str,
    chars: &[(usize, char)],
    start: usize,
) -> Option<(usize, &'a str, String)> {
    let len = chars.len();
    if start > 0 && chars[start - 1].1.is_alphanumeric() {
        return None;
    }
    if start + 4 > len {
        return None;
    }
    // Country code (2 uppercase ASCII letters) + check digits (2 ASCII digits)
    if !chars[start].1.is_ascii_uppercase()
        || !chars[start + 1].1.is_ascii_uppercase()
        || !chars[start + 2].1.is_ascii_digit()
        || !chars[start + 3].1.is_ascii_digit()
    {
        return None;
    }

    let mut idx = start + 4;
    let mut compact = String::with_capacity(34);
    for k in start..start + 4 {
        compact.push(chars[k].1);
    }

    let mut last_alnum_end = idx;
    let mut digit_count = 2usize;

    while idx < len {
        let ch = chars[idx].1;
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            if compact.len() >= 34 {
                break;
            }
            compact.push(ch);
            if ch.is_ascii_digit() {
                digit_count += 1;
            }
            idx += 1;
            last_alnum_end = idx;
        } else if ch == ' ' && idx + 1 < len && (chars[idx + 1].1.is_ascii_uppercase() || chars[idx + 1].1.is_ascii_digit()) {
            // Allow single space grouping inside formatted IBANs (e.g., DE89 3704 0044 ...)
            idx += 1;
        } else {
            break;
        }
    }

    // Must terminate on a non-alphanumeric boundary
    if last_alnum_end < len && chars[last_alnum_end].1.is_alphanumeric() {
        return None;
    }
    // Standard IBAN length is 15..=34 characters and contains predominantly digits
    if !(15..=34).contains(&compact.len()) || digit_count < 8 {
        return None;
    }

    let start_byte = chars[start].0;
    let end_byte = if last_alnum_end < len {
        chars[last_alnum_end].0
    } else {
        text.len()
    };
    Some((last_alnum_end, &text[start_byte..end_byte], compact))
}

fn replace_phone_numbers(text: &str, reg: &mut PseudonymRegistry) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < len {
        if let Some((end_idx, slice, key)) = try_match_phone(text, &chars, i) {
            let token = reg.assign(key, slice);
            out.push_str(&token);
            i = end_idx;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }
    out
}

fn try_match_phone<'a>(
    text: &'a str,
    chars: &[(usize, char)],
    start: usize,
) -> Option<(usize, &'a str, String)> {
    let len = chars.len();
    // Skip placeholder tags like [EMAIL_1]
    if start > 0 && (chars[start - 1].1.is_alphanumeric() || chars[start - 1].1 == '_') {
        return None;
    }

    let first = chars[start].1;
    let starts_intl = first == '+';
    let starts_zero_or_paren = first == '0' || first == '(';
    if !starts_intl && !starts_zero_or_paren {
        return None;
    }
    if starts_intl && (start + 1 >= len || !chars[start + 1].1.is_ascii_digit()) {
        return None;
    }
    if first == '(' && (start + 1 >= len || chars[start + 1].1 != '0') {
        return None;
    }

    let mut idx = start;
    let mut last_digit_end = start;
    let mut digit_count = 0usize;
    let mut has_separator = false;
    let mut canonical = String::with_capacity(18);
    if starts_intl {
        canonical.push('+');
        idx += 1;
    }

    let mut open_parens = 0usize;
    while idx < len {
        let ch = chars[idx].1;
        if ch.is_ascii_digit() {
            digit_count += 1;
            canonical.push(ch);
            idx += 1;
            last_digit_end = idx;
        } else if matches!(ch, ' ' | '-' | '/' | '.') {
            // Stop before double separators or trailing non-digit context
            if idx + 1 >= len
                || (!chars[idx + 1].1.is_ascii_digit() && chars[idx + 1].1 != '(')
            {
                break;
            }
            has_separator = true;
            idx += 1;
        } else if ch == '(' && open_parens == 0 {
            open_parens += 1;
            has_separator = true;
            idx += 1;
        } else if ch == ')' && open_parens > 0 {
            open_parens -= 1;
            has_separator = true;
            idx += 1;
        } else {
            break;
        }
    }

    if last_digit_end < len && chars[last_digit_end].1.is_alphanumeric() {
        return None;
    }
    if !(8..=15).contains(&digit_count) {
        return None;
    }
    // Plain unformatted 0-prefixed numbers require at least 10 digits (e.g. 01701234567)
    // unless formatted with separators or international `+` prefix.
    if !starts_intl && !has_separator && digit_count < 10 {
        return None;
    }

    let start_byte = chars[start].0;
    let end_byte = if last_digit_end < len {
        chars[last_digit_end].0
    } else {
        text.len()
    };
    let slice = &text[start_byte..end_byte];
    // Reject ISO or European dates (e.g. 01.02.2026)
    if looks_like_date(slice) {
        return None;
    }

    Some((last_digit_end, slice, canonical))
}

fn looks_like_date(slice: &str) -> bool {
    let parts_dot: Vec<&str> = slice.split('.').collect();
    if parts_dot.len() == 3
        && parts_dot[0].len() == 2
        && parts_dot[1].len() == 2
        && parts_dot[2].len() == 4
        && parts_dot.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return true;
    }
    let parts_dash: Vec<&str> = slice.split('-').collect();
    if parts_dash.len() == 3
        && parts_dash[0].len() == 4
        && parts_dash[1].len() == 2
        && parts_dash[2].len() == 2
        && parts_dash.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return true;
    }
    false
}

fn replace_known_entities(
    text: &str,
    known_terms: &[String],
    reg: &mut PseudonymRegistry,
) -> String {
    let mut terms: Vec<(String, Vec<char>)> = known_terms
        .iter()
        .map(|s| s.trim())
        .filter(|s| s.chars().count() >= 2)
        .map(|s| (s.to_string(), s.chars().collect::<Vec<_>>()))
        .collect();

    if terms.is_empty() {
        return text.to_string();
    }

    // Match longer multi-word names before shorter substrings (e.g. "Anna Schmidt" before "Anna")
    terms.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    terms.dedup_by(|a, b| a.0.to_lowercase() == b.0.to_lowercase());

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < len {
        // Skip existing placeholder brackets like `[EMAIL_1]`
        if chars[i].1 == '[' {
            if let Some(close_rel) = chars[i..].iter().position(|&(_, c)| c == ']') {
                let close_idx = i + close_rel;
                let start_byte = chars[i].0;
                let end_byte = if close_idx + 1 < len {
                    chars[close_idx + 1].0
                } else {
                    text.len()
                };
                let bracket_span = &text[start_byte..end_byte];
                if is_placeholder_tag(bracket_span) {
                    out.push_str(bracket_span);
                    i = close_idx + 1;
                    continue;
                }
            }
        }

        let mut matched: Option<(usize, String)> = None;
        for (canonical_term, term_chars) in &terms {
            let tlen = term_chars.len();
            if i + tlen > len {
                continue;
            }
            let left_ok = i == 0 || !chars[i - 1].1.is_alphanumeric();
            let right_ok = i + tlen == len || !chars[i + tlen].1.is_alphanumeric();
            if !left_ok || !right_ok {
                continue;
            }
            let eq = (0..tlen).all(|k| {
                chars[i + k]
                    .1
                    .to_lowercase()
                    .eq(term_chars[k].to_lowercase())
            });
            if eq {
                let start_byte = chars[i].0;
                let end_byte = if i + tlen < len {
                    chars[i + tlen].0
                } else {
                    text.len()
                };
                let matched_slice = &text[start_byte..end_byte];
                let token = reg.assign(canonical_term.to_lowercase(), matched_slice);
                matched = Some((i + tlen, token));
                break;
            }
        }

        if let Some((next_idx, token)) = matched {
            out.push_str(&token);
            i = next_idx;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }

    out
}

fn is_placeholder_tag(span: &str) -> bool {
    let Some(inner) = span.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    let Some((prefix, num)) = inner.rsplit_once('_') else {
        return false;
    };
    matches!(prefix, "EMAIL" | "IBAN" | "PHONE" | "PERSON" | "PROJECT")
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
}

fn is_generic_speaker_or_project_label(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    matches!(
        lower.as_str(),
        "you"
            | "me"
            | "ich"
            | "du"
            | "speaker"
            | "system"
            | "unknown"
            | "unsorted"
            | "general"
            | "meetings"
            | "recordings"
            | "conversations"
            | "journal"
            | "work"
            | "professional"
            | "private"
    ) || lower.starts_with("speaker ")
        || lower.starts_with("sprecher ")
}

// ============================================================================
// 6. VhService Integration
// ============================================================================

impl VhService {
    pub(crate) fn load_local_llm_config(&self) -> VhResult<LocalLlmConfig> {
        let conn = self.lock_conn()?;
        Self::load_local_llm_config_in_conn(&conn)
    }

    fn load_local_llm_config_in_conn(conn: &rusqlite::Connection) -> VhResult<LocalLlmConfig> {
        let raw_extra: String = conn.query_row(
            "SELECT extra_json FROM app_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let root: Value = serde_json::from_str(&raw_extra).unwrap_or_else(|_| json!({}));
        let val = root
            .get(LOCAL_LLM_SETTINGS_KEY)
            .cloned()
            .unwrap_or_else(|| json!({}));
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    fn save_local_llm_config_in_conn(
        conn: &rusqlite::Connection,
        cfg: &LocalLlmConfig,
    ) -> VhResult<()> {
        let raw_extra: String = conn.query_row(
            "SELECT extra_json FROM app_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let mut root: Value = serde_json::from_str(&raw_extra).unwrap_or_else(|_| json!({}));
        if !root.is_object() {
            root = json!({});
        }
        root[LOCAL_LLM_SETTINGS_KEY] = serde_json::to_value(cfg)?;
        let serialized = serde_json::to_string(&root)?;
        conn.execute(
            "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
            params![serialized],
        )?;
        Ok(())
    }

    fn local_llm_model_search_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(parent) = self.config_dir().parent() {
            dirs.push(parent.join("models").join("llm"));
        }
        dirs.push(self.config_dir().join("models").join("llm"));
        if let Some(local_data) = user_local_data_dir() {
            dirs.push(local_data.join("voice-harness").join("models").join("llm"));
        }
        if let Some(hf_hub) = user_hf_hub_dir() {
            dirs.push(hf_hub);
        }
        dirs
    }

    /// Returns the live status snapshot of the local polishing engine, sidecar discovery,
    /// safely probed external local servers, hardware recommendation, and curated GGUF catalog.
    pub fn get_local_llm_status(&self) -> VhResult<LocalLlmStatusSnapshot> {
        let config = self.load_local_llm_config()?;
        let sidecar_path_buf = discover_llama_server_binary(
            self.config_dir(),
            config.sidecar_binary_override.as_deref(),
        );
        let sidecar_installed = sidecar_path_buf.is_some();
        let sidecar_path = sidecar_path_buf.map(|p| p.to_string_lossy().into_owned());

        let sidecar_running = is_loopback_port_open(DEFAULT_LOCAL_LLM_SIDECAR_PORT);
        let sidecar_endpoint = if sidecar_running {
            Some(format!("http://127.0.0.1:{DEFAULT_LOCAL_LLM_SIDECAR_PORT}"))
        } else {
            None
        };

        let mut detected_external_servers = Vec::new();
        if is_loopback_port_open(11_434) {
            detected_external_servers.push("Ollama (http://127.0.0.1:11434)".to_string());
        }
        if is_loopback_port_open(1_234) {
            detected_external_servers.push("LM Studio (http://127.0.0.1:1234)".to_string());
        }
        if let Ok(llm_cfg) = self.load_llm_app_config() {
            if let Some(local_ep) = llm_cfg.providers.get("local_openai") {
                if let Some(url) = local_ep
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let label = format!("Configured Local OpenAI ({url})");
                    if !detected_external_servers.iter().any(|s| s.contains(url)) {
                        detected_external_servers.push(label);
                    }
                }
            }
        }

        let hw = probe_host_hardware();
        let recommended_model_id = recommend_local_llm_model_id(&hw);
        let models = discover_local_llm_models(&self.local_llm_model_search_dirs());

        Ok(LocalLlmStatusSnapshot {
            config,
            sidecar_installed,
            sidecar_path,
            sidecar_running,
            sidecar_endpoint,
            detected_external_servers,
            recommended_model_id,
            models,
        })
    }

    /// Validates and persists `LocalLlmConfig` inside `app_settings.extra_json["local_llm_v1"]`
    /// and returns the refreshed `LocalLlmStatusSnapshot`.
    pub fn update_local_llm_config(
        &self,
        mut config: LocalLlmConfig,
    ) -> VhResult<LocalLlmStatusSnapshot> {
        config.selected_model_id = config.selected_model_id.trim().to_string();
        if config.selected_model_id.is_empty() {
            return Err(VhError::Validation(
                "Local LLM selected_model_id cannot be empty".into(),
            ));
        }
        if config.ctx_size < 512 || config.ctx_size > 524_288 {
            return Err(VhError::Validation(format!(
                "Local LLM ctx_size {} must be between 512 and 524288",
                config.ctx_size
            )));
        }
        config.sidecar_binary_override = config
            .sidecar_binary_override
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let old_config = self.load_local_llm_config()?;
        let sidecar_changed = local_llm_sidecar_config_changed(&old_config, &config);

        {
            let conn = self.lock_conn()?;
            Self::save_local_llm_config_in_conn(&conn, &config)?;
        }

        if sidecar_changed {
            shutdown_managed_local_llm_sidecar();
        }

        self.get_local_llm_status()
    }

    /// Lazily ensures the managed `llama-server` sidecar is running on loopback for the
    /// configured GGUF model and returns its OpenAI-compatible `/v1` base URL when available.
    ///
    /// Returns `Ok(None)` when local polishing is disabled or when `llama-server` / the selected
    /// GGUF model is not installed.
    pub async fn ensure_local_llm_sidecar_running(&self) -> VhResult<Option<String>> {
        let config = self.load_local_llm_config()?;
        if !config.enabled {
            return Ok(None);
        }

        let Some(binary_path) = discover_llama_server_binary(
            self.config_dir(),
            config.sidecar_binary_override.as_deref(),
        ) else {
            return Ok(None);
        };

        let models = discover_local_llm_models(&self.local_llm_model_search_dirs());
        let Some(model_path) = models
            .into_iter()
            .find(|m| m.id == config.selected_model_id)
            .and_then(|m| m.local_path)
            .map(PathBuf::from)
        else {
            return Ok(None);
        };

        let port = DEFAULT_LOCAL_LLM_SIDECAR_PORT;
        let v1_url = format!("http://127.0.0.1:{port}/v1");

        let mut stale_child: Option<RunningLlamaSidecar> = None;
        let mut reuse_existing = false;
        {
            let mut guard = match managed_sidecar_lock().lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(running) = guard.as_mut() {
                let alive = matches!(running.child.try_wait(), Ok(None));
                let matches_cfg = running.binary_path == binary_path
                    && running.model_path == model_path
                    && running.prefer_gpu_vulkan == config.prefer_gpu_vulkan
                    && running.ctx_size == config.ctx_size
                    && running.port == port;
                if alive && matches_cfg && is_loopback_port_open(port) {
                    reuse_existing = true;
                } else {
                    stale_child = guard.take();
                }
            }
        }

        if reuse_existing {
            return Ok(Some(v1_url));
        }

        if let Some(mut old) = stale_child {
            let _ = old.child.kill();
            let _ = old.child.wait();
        }

        // Reuse an externally managed llama-server already listening on the default sidecar port.
        if is_loopback_port_open(port) {
            return Ok(Some(v1_url));
        }

        let args = build_llama_server_args(
            &model_path,
            port,
            "",
            config.ctx_size,
            config.prefer_gpu_vulkan,
        );
        let mut cmd = Command::new(&binary_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        if let Some(bin_dir) = binary_path.parent() {
            cmd.env(
                "LD_LIBRARY_PATH",
                prepend_ld_library_path(bin_dir, env::var_os("LD_LIBRARY_PATH").as_deref()),
            );
        }

        let child = cmd.spawn().map_err(|e| {
            VhError::Provider(format!(
                "Failed to spawn managed llama-server '{}': {e}",
                binary_path.display()
            ))
        })?;

        let replaced = {
            let mut guard = match managed_sidecar_lock().lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.replace(RunningLlamaSidecar {
                child,
                binary_path,
                model_path,
                prefer_gpu_vulkan: config.prefer_gpu_vulkan,
                ctx_size: config.ctx_size,
                port,
            })
        };
        if let Some(mut prev) = replaced {
            let _ = prev.child.kill();
            let _ = prev.child.wait();
        }

        let health_url = format!("http://127.0.0.1:{port}/health");
        let client = build_loopback_aware_http_client(&health_url)?;
        let deadline = Instant::now() + Duration::from_secs(20);

        loop {
            let early_exit = {
                let mut guard = match managed_sidecar_lock().lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                match guard.as_mut() {
                    Some(running) => match running.child.try_wait() {
                        Ok(Some(status)) => {
                            guard.take();
                            Some(format!("Managed llama-server exited early with {status}"))
                        }
                        Ok(None) => None,
                        Err(e) => {
                            guard.take();
                            Some(format!("Failed to inspect managed llama-server status: {e}"))
                        }
                    },
                    None => Some("Managed llama-server was stopped while starting".to_string()),
                }
            };
            if let Some(reason) = early_exit {
                return Err(VhError::Provider(reason));
            }

            if let Ok(resp) = client
                .get(&health_url)
                .timeout(Duration::from_secs(2))
                .send()
                .await
            {
                if resp.status().is_success() {
                    return Ok(Some(v1_url));
                }
            }

            if Instant::now() >= deadline {
                shutdown_managed_local_llm_sidecar();
                return Err(VhError::Provider(format!(
                    "Timed out waiting for managed llama-server readiness at {health_url}"
                )));
            }

            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Switches the workspace between the 3 clear setup profiles:
    /// - `LocalOnly`: 100% on-device speech ASR + on-device polishing LLM (zero external calls).
    /// - `Hybrid`: On-device speech ASR (audio stays local) + BYOK / Zero-Retention LLM API.
    /// - `CloudApi`: Lightweight mode for low-RAM PCs (Cloud STT + BYOK / Zero-Retention LLM API).
    pub fn apply_setup_profile(
        &self,
        workspace_id: &str,
        profile: SetupProfileMode,
    ) -> VhResult<LocalLlmStatusSnapshot> {
        let mut cfg = self.load_local_llm_config()?;
        cfg.setup_profile = profile;
        cfg.enabled = matches!(profile, SetupProfileMode::LocalOnly);
        {
            let conn = self.lock_conn()?;
            Self::save_local_llm_config_in_conn(&conn, &cfg)?;
            if matches!(profile, SetupProfileMode::LocalOnly) {
                let mut llm_cfg = Self::load_llm_app_config_in_conn(&conn)?;
                let is_cloud_active = llm_cfg
                    .active_provider_id
                    .as_deref()
                    .map(crate::llm::canonical_provider_id)
                    .map(|pid| !pid.is_empty() && pid != "local_openai" && pid != "offline_local")
                    .unwrap_or(false);
                if is_cloud_active {
                    llm_cfg.active_provider_id = None;
                    llm_cfg.active_model = None;
                    Self::save_llm_app_config_in_conn(&conn, &llm_cfg)?;
                }
            }
        }

        if !matches!(profile, SetupProfileMode::LocalOnly) {
            shutdown_managed_local_llm_sidecar();
        }

        // Also coordinate the workspace's speech transcription backend mode cleanly.
        if let Ok(mut tr_sel) = self
            .get_transcription_engine_snapshot(workspace_id, None)
            .map(|s| s.workspace_default)
        {
            tr_sel.backend_mode = match profile {
                SetupProfileMode::CloudApi => crate::transcription::TranscriptionBackendMode::CloudStt,
                SetupProfileMode::LocalOnly | SetupProfileMode::Hybrid => {
                    crate::transcription::TranscriptionBackendMode::LocalGguf
                }
            };
            let _ = self.set_workspace_transcription_selection(workspace_id, tr_sel);
        }

        self.get_local_llm_status()
    }

    /// Zero-setup 1-click installer for the bundled `llama-server` binary (no Ollama or LM Studio).
    /// Downloads the official `ggml-org/llama.cpp` Linux CPU/Vulkan tarball from GitHub Releases
    /// into `<config_parent>/runtime/`, extracts `llama-server` + shared libs, and marks it executable.
    pub async fn install_local_llm_runtime(
        &self,
        release_api_override: Option<&str>,
    ) -> VhResult<LocalLlmStatusSnapshot> {
        self.install_local_llm_runtime_inner(release_api_override, |_| {})
            .await
    }

    /// Zero-setup 1-click installer for the bundled `llama-server` binary emitting throttled
    /// (`>= 100ms`) [`LocalLlmDownloadProgress`] updates (`downloading` -> `extracting` -> `ready`).
    pub async fn install_local_llm_runtime_with_progress<F>(
        &self,
        on_progress: F,
    ) -> VhResult<LocalLlmStatusSnapshot>
    where
        F: FnMut(LocalLlmDownloadProgress) + Send,
    {
        self.install_local_llm_runtime_inner(None, on_progress).await
    }

    async fn install_local_llm_runtime_inner<F>(
        &self,
        release_api_override: Option<&str>,
        mut on_progress: F,
    ) -> VhResult<LocalLlmStatusSnapshot>
    where
        F: FnMut(LocalLlmDownloadProgress) + Send,
    {
        let target_id = "llama-server".to_string();
        let label = "llama-server runtime".to_string();
        let api_url = release_api_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.github.com/repos/ggml-org/llama.cpp/releases/latest");
        let client = build_loopback_aware_http_client(api_url)?;

        let resp = match client
            .get(api_url)
            .header("User-Agent", "voice-harness-local-llm")
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                on_progress(LocalLlmDownloadProgress {
                    target_id,
                    label,
                    bytes_downloaded: 0,
                    total_bytes: None,
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Could not reach llama.cpp releases: {e}"
                )));
            }
        };

        if !resp.status().is_success() {
            on_progress(LocalLlmDownloadProgress {
                target_id,
                label,
                bytes_downloaded: 0,
                total_bytes: None,
                percent: 0.0,
                bytes_per_sec: 0,
                phase: "error".into(),
            });
            return Err(VhError::Provider(format!(
                "llama.cpp release lookup returned HTTP {}",
                resp.status()
            )));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| VhError::Provider(format!("Invalid llama.cpp release JSON: {e}")))?;

        let assets = body
            .get("assets")
            .and_then(|a| a.as_array())
            .ok_or_else(|| VhError::Provider("No assets found in llama.cpp release".into()))?;

        // Select platform-appropriate llama-server tarball/zip asset (macOS Metal, Windows Vulkan/CPU, Linux Vulkan/CPU)
        let preferred_patterns: &[&str] = match std::env::consts::OS {
            "macos" => &["macos-arm64", "macos-x64", "llama-server"],
            "windows" => &["win-vulkan-x64", "win-cpu-x64", "win-avx2-x64", "llama-server"],
            _ => &["ubuntu-vulkan-x64", "ubuntu-x64", "linux-x64", "llama-server"],
        };
        let mut chosen_url: Option<String> = None;
        let mut chosen_name: Option<String> = None;
        let mut chosen_size: Option<u64> = None;
        for preferred in preferred_patterns {
            for asset in assets {
                let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let dl = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let lower = name.to_ascii_lowercase();
                if lower.contains(preferred) && !dl.is_empty() {
                    chosen_url = Some(dl.to_string());
                    chosen_name = Some(name.to_string());
                    chosen_size = asset.get("size").and_then(|v| v.as_u64());
                    break;
                }
            }
            if chosen_url.is_some() {
                break;
            }
        }

        let (dl_url, asset_name) = chosen_url
            .zip(chosen_name)
            .ok_or_else(|| VhError::Provider("No compatible llama-server asset found for this OS".into()))?;

        let runtime_dir = self
            .config_dir()
            .parent()
            .map(|p| p.join("runtime"))
            .unwrap_or_else(|| self.config_dir().join("runtime"));
        fs::create_dir_all(&runtime_dir)?;

        let dl_client = build_streaming_download_http_client(&dl_url)?;
        let mut dl_resp = match dl_client
            .get(&dl_url)
            .header("User-Agent", "voice-harness-local-llm")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                on_progress(LocalLlmDownloadProgress {
                    target_id,
                    label,
                    bytes_downloaded: 0,
                    total_bytes: chosen_size,
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Failed to download llama-server runtime: {e}"
                )));
            }
        };
        if !dl_resp.status().is_success() {
            on_progress(LocalLlmDownloadProgress {
                target_id,
                label,
                bytes_downloaded: 0,
                total_bytes: chosen_size,
                percent: 0.0,
                bytes_per_sec: 0,
                phase: "error".into(),
            });
            return Err(VhError::Provider(format!(
                "llama-server download returned HTTP {}",
                dl_resp.status()
            )));
        }

        let total_bytes = dl_resp.content_length().or(chosen_size);
        let started_at = Instant::now();
        let mut last_emit = started_at;
        let mut downloaded: u64 = 0;

        on_progress(LocalLlmDownloadProgress {
            target_id: target_id.clone(),
            label: label.clone(),
            bytes_downloaded: 0,
            total_bytes,
            percent: 0.0,
            bytes_per_sec: 0,
            phase: "downloading".into(),
        });

        let target_bin = runtime_dir.join(if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        });
        let lower_name = asset_name.to_ascii_lowercase();
        let is_zip = lower_name.ends_with(".zip");
        let is_archive = is_zip || lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz");
        let staging_path = if is_zip {
            runtime_dir.join("llama-runtime.zip")
        } else if is_archive {
            runtime_dir.join("llama-runtime.tar.gz")
        } else {
            runtime_dir.join("llama-server.part")
        };

        let mut f = tokio::fs::File::create(&staging_path).await?;
        loop {
            match dl_resp.chunk().await {
                Ok(Some(chunk)) => {
                    if let Err(err) = f.write_all(&chunk).await {
                        drop(f);
                        let _ = tokio::fs::remove_file(&staging_path).await;
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            downloaded,
                            total_bytes,
                            downloaded,
                            started_at.elapsed(),
                        );
                        on_progress(LocalLlmDownloadProgress {
                            target_id,
                            label,
                            bytes_downloaded: downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "error".into(),
                        });
                        return Err(err.into());
                    }
                    downloaded = downloaded.saturating_add(chunk.len() as u64);
                    if last_emit.elapsed() >= DOWNLOAD_PROGRESS_THROTTLE {
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            downloaded,
                            total_bytes,
                            downloaded,
                            started_at.elapsed(),
                        );
                        on_progress(LocalLlmDownloadProgress {
                            target_id: target_id.clone(),
                            label: label.clone(),
                            bytes_downloaded: downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "downloading".into(),
                        });
                        last_emit = Instant::now();
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    drop(f);
                    let _ = tokio::fs::remove_file(&staging_path).await;
                    let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                        downloaded,
                        total_bytes,
                        downloaded,
                        started_at.elapsed(),
                    );
                    on_progress(LocalLlmDownloadProgress {
                        target_id,
                        label,
                        bytes_downloaded: downloaded,
                        total_bytes,
                        percent,
                        bytes_per_sec,
                        phase: "error".into(),
                    });
                    return Err(VhError::Provider(format!(
                        "Failed reading llama-server runtime stream: {e}"
                    )));
                }
            }
        }
        f.flush().await?;
        drop(f);

        let (_, final_speed) = compute_download_percent_and_speed(
            downloaded,
            Some(downloaded),
            downloaded,
            started_at.elapsed(),
        );
        on_progress(LocalLlmDownloadProgress {
            target_id: target_id.clone(),
            label: label.clone(),
            bytes_downloaded: downloaded,
            total_bytes: Some(downloaded),
            percent: 100.0,
            bytes_per_sec: final_speed,
            phase: "extracting".into(),
        });

        shutdown_managed_local_llm_sidecar();

        if is_archive {
            let status = if is_zip {
                let zip_esc = staging_path.to_string_lossy().replace('\'', "''");
                let dst_esc = runtime_dir.to_string_lossy().replace('\'', "''");
                tokio::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "Expand-Archive -LiteralPath '{zip_esc}' -DestinationPath '{dst_esc}' -Force"
                        ),
                    ])
                    .status()
                    .await
                    .map_err(|e| {
                        VhError::Provider(format!(
                            "Failed to extract llama-server zip archive: {e}"
                        ))
                    })
            } else {
                tokio::process::Command::new("tar")
                    .args([
                        "-xzf",
                        &staging_path.to_string_lossy(),
                        "-C",
                        &runtime_dir.to_string_lossy(),
                    ])
                    .status()
                    .await
                    .map_err(|e| {
                        VhError::Provider(format!("Failed to extract llama-server archive: {e}"))
                    })
            };
            let _ = tokio::fs::remove_file(&staging_path).await;
            match status {
                Ok(st) if st.success() => {}
                Ok(_) => {
                    on_progress(LocalLlmDownloadProgress {
                        target_id,
                        label,
                        bytes_downloaded: downloaded,
                        total_bytes: Some(downloaded),
                        percent: 100.0,
                        bytes_per_sec: final_speed,
                        phase: "error".into(),
                    });
                    return Err(VhError::Provider(if is_zip {
                        "Failed to extract llama-server zip archive".into()
                    } else {
                        "Failed to extract llama-server tar.gz archive".into()
                    }));
                }
                Err(err) => {
                    on_progress(LocalLlmDownloadProgress {
                        target_id,
                        label,
                        bytes_downloaded: downloaded,
                        total_bytes: Some(downloaded),
                        percent: 100.0,
                        bytes_per_sec: final_speed,
                        phase: "error".into(),
                    });
                    return Err(err);
                }
            }
            // Locate extracted `llama-server` and sibling shared libs inside nested subdirs if needed.
            if let Ok(entries) = fs::read_dir(&runtime_dir) {
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if !dir.is_dir() {
                        continue;
                    }
                    if promote_extracted_llama_runtime_from_dir(&dir, &runtime_dir)
                        || promote_extracted_llama_runtime_from_dir(
                            &dir.join("build").join("bin"),
                            &runtime_dir,
                        )
                    {
                        break;
                    }
                }
            }
        } else {
            tokio::fs::rename(&staging_path, &target_bin).await?;
        }

        #[cfg(unix)]
        if target_bin.is_file() {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&target_bin)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&target_bin, perms)?;
        }

        on_progress(LocalLlmDownloadProgress {
            target_id,
            label,
            bytes_downloaded: downloaded,
            total_bytes: Some(downloaded),
            percent: 100.0,
            bytes_per_sec: final_speed,
            phase: "ready".into(),
        });

        self.get_local_llm_status()
    }

    /// Zero-setup 1-click streaming GGUF model downloader for curated local polishing models.
    /// Streams directly to `<config_parent>/models/llm/<filename>.part` with HTTP `Range` resume,
    /// verifies the GGUF magic header, and atomically renames into place.
    pub async fn download_local_llm_model(
        &self,
        model_id: &str,
        url_override: Option<&str>,
    ) -> VhResult<LocalLlmStatusSnapshot> {
        self.download_local_llm_model_inner(model_id, url_override, |_| {})
            .await
    }

    /// Streaming GGUF model downloader with `Content-Range` resume integrity checking and
    /// throttled (`>= 100ms`) [`LocalLlmDownloadProgress`] updates.
    pub async fn download_local_llm_model_with_progress<F>(
        &self,
        model_id: &str,
        on_progress: F,
    ) -> VhResult<LocalLlmStatusSnapshot>
    where
        F: FnMut(LocalLlmDownloadProgress) + Send,
    {
        self.download_local_llm_model_inner(model_id, None, on_progress)
            .await
    }

    async fn download_local_llm_model_inner<F>(
        &self,
        model_id: &str,
        url_override: Option<&str>,
        mut on_progress: F,
    ) -> VhResult<LocalLlmStatusSnapshot>
    where
        F: FnMut(LocalLlmDownloadProgress) + Send,
    {
        let model = curated_local_llm_catalog()
            .into_iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| VhError::NotFound(format!("Unknown local LLM model '{model_id}'")))?;

        let dl_url = url_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(model.download_url.as_str());

        let models_dir = self
            .config_dir()
            .parent()
            .map(|p| p.join("models").join("llm"))
            .unwrap_or_else(|| self.config_dir().join("models").join("llm"));
        fs::create_dir_all(&models_dir)?;

        let part_path = models_dir.join(format!("{}.part", model.filename));
        let final_path = models_dir.join(&model.filename);

        let mut existing_len = tokio::fs::metadata(&part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);

        let client = build_streaming_download_http_client(dl_url)?;
        let mut req = client
            .get(dl_url)
            .header("User-Agent", "voice-harness-local-llm");
        if existing_len > 0 {
            req = req.header("Range", format!("bytes={existing_len}-"));
        }

        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                on_progress(LocalLlmDownloadProgress {
                    target_id: model.id.clone(),
                    label: model.display_name.clone(),
                    bytes_downloaded: existing_len,
                    total_bytes: None,
                    percent: 0.0,
                    bytes_per_sec: 0,
                    phase: "error".into(),
                });
                return Err(VhError::Provider(format!(
                    "Failed to download {}: {e}",
                    model.display_name
                )));
            }
        };

        if resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing_len > 0 {
            // Existing .part is already full length or stale; fall back to clean download if header fails.
            if verify_gguf_header(&part_path).is_ok() {
                fs::rename(&part_path, &final_path)?;
                if model.role == "chat" {
                    let mut cfg = self.load_local_llm_config()?;
                    cfg.selected_model_id = model.id.clone();
                    cfg.enabled = true;
                    let conn = self.lock_conn()?;
                    Self::save_local_llm_config_in_conn(&conn, &cfg)?;
                }
                on_progress(LocalLlmDownloadProgress {
                    target_id: model.id,
                    label: model.display_name,
                    bytes_downloaded: existing_len,
                    total_bytes: Some(existing_len),
                    percent: 100.0,
                    bytes_per_sec: 0,
                    phase: "ready".into(),
                });
                return self.get_local_llm_status();
            }
            let _ = tokio::fs::remove_file(&part_path).await;
            existing_len = 0;
            resp = client
                .get(dl_url)
                .header("User-Agent", "voice-harness-local-llm")
                .send()
                .await
                .map_err(|e| {
                    VhError::Provider(format!("Failed to download {}: {e}", model.display_name))
                })?;
        }

        let mut append = false;
        let mut content_range_total: Option<u64> = None;
        if existing_len > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let cr_header = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok());
            match validate_content_range_for_resume(cr_header, existing_len) {
                Ok(total_opt) => {
                    append = true;
                    content_range_total = total_opt;
                }
                Err(_) => {
                    // Mismatched or missing Content-Range on 206: discard stale `.part` and restart from 0.
                    drop(resp);
                    let _ = tokio::fs::remove_file(&part_path).await;
                    existing_len = 0;
                    resp = client
                        .get(dl_url)
                        .header("User-Agent", "voice-harness-local-llm")
                        .send()
                        .await
                        .map_err(|e| {
                            VhError::Provider(format!(
                                "Failed to download {}: {e}",
                                model.display_name
                            ))
                        })?;
                }
            }
        }

        if !resp.status().is_success() {
            on_progress(LocalLlmDownloadProgress {
                target_id: model.id.clone(),
                label: model.display_name.clone(),
                bytes_downloaded: existing_len,
                total_bytes: None,
                percent: 0.0,
                bytes_per_sec: 0,
                phase: "error".into(),
            });
            return Err(VhError::Provider(format!(
                "Download for {} returned HTTP {} ({})",
                model.display_name,
                resp.status(),
                dl_url
            )));
        }

        let start_offset = if append { existing_len } else { 0 };
        let total_bytes = content_range_total
            .or_else(|| resp.content_length().map(|rem| start_offset.saturating_add(rem)));

        let mut file = if append {
            tokio::fs::OpenOptions::new()
                .append(true)
                .open(&part_path)
                .await?
        } else {
            tokio::fs::File::create(&part_path).await?
        };

        let started_at = Instant::now();
        let mut last_emit = started_at;
        let mut downloaded = start_offset;
        let (initial_pct, _) =
            compute_download_percent_and_speed(downloaded, total_bytes, 0, Duration::ZERO);
        on_progress(LocalLlmDownloadProgress {
            target_id: model.id.clone(),
            label: model.display_name.clone(),
            bytes_downloaded: downloaded,
            total_bytes,
            percent: initial_pct,
            bytes_per_sec: 0,
            phase: "downloading".into(),
        });

        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if let Err(err) = file.write_all(&chunk).await {
                        drop(file);
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            downloaded,
                            total_bytes,
                            downloaded.saturating_sub(start_offset),
                            started_at.elapsed(),
                        );
                        on_progress(LocalLlmDownloadProgress {
                            target_id: model.id.clone(),
                            label: model.display_name.clone(),
                            bytes_downloaded: downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "error".into(),
                        });
                        return Err(err.into());
                    }
                    downloaded = downloaded.saturating_add(chunk.len() as u64);
                    if last_emit.elapsed() >= DOWNLOAD_PROGRESS_THROTTLE {
                        let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                            downloaded,
                            total_bytes,
                            downloaded.saturating_sub(start_offset),
                            started_at.elapsed(),
                        );
                        on_progress(LocalLlmDownloadProgress {
                            target_id: model.id.clone(),
                            label: model.display_name.clone(),
                            bytes_downloaded: downloaded,
                            total_bytes,
                            percent,
                            bytes_per_sec,
                            phase: "downloading".into(),
                        });
                        last_emit = Instant::now();
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    drop(file);
                    let (percent, bytes_per_sec) = compute_download_percent_and_speed(
                        downloaded,
                        total_bytes,
                        downloaded.saturating_sub(start_offset),
                        started_at.elapsed(),
                    );
                    on_progress(LocalLlmDownloadProgress {
                        target_id: model.id.clone(),
                        label: model.display_name.clone(),
                        bytes_downloaded: downloaded,
                        total_bytes,
                        percent,
                        bytes_per_sec,
                        phase: "error".into(),
                    });
                    return Err(VhError::Provider(format!(
                        "Failed reading {}: {e}",
                        model.display_name
                    )));
                }
            }
        }
        file.flush().await?;
        drop(file);

        let (_, final_speed) = compute_download_percent_and_speed(
            downloaded,
            Some(downloaded),
            downloaded.saturating_sub(start_offset),
            started_at.elapsed(),
        );

        if let Err(err) = verify_gguf_header(&part_path) {
            let _ = fs::remove_file(&part_path);
            on_progress(LocalLlmDownloadProgress {
                target_id: model.id.clone(),
                label: model.display_name.clone(),
                bytes_downloaded: downloaded,
                total_bytes,
                percent: 0.0,
                bytes_per_sec: final_speed,
                phase: "error".into(),
            });
            return Err(err);
        }
        fs::rename(&part_path, &final_path)?;

        // Automatically select the freshly downloaded chat model
        if model.role == "chat" {
            let mut cfg = self.load_local_llm_config()?;
            cfg.selected_model_id = model.id.clone();
            cfg.enabled = true;
            let conn = self.lock_conn()?;
            Self::save_local_llm_config_in_conn(&conn, &cfg)?;
        }

        on_progress(LocalLlmDownloadProgress {
            target_id: model.id,
            label: model.display_name,
            bytes_downloaded: downloaded,
            total_bytes: Some(downloaded),
            percent: 100.0,
            bytes_per_sec: final_speed,
            phase: "ready".into(),
        });

        self.get_local_llm_status()
    }

    /// Formats a capture's transcript and pseudonymizes PII (emails, IBANs, phone numbers,
    /// capture speaker names, folder/sub-area project names, and caller-provided `known_names`)
    /// for safe external Claude Desktop / MCP handoff.
    ///
    /// Entries in `known_names` prefixed with `project:` are replaced as `[PROJECT_N]`;
    /// all other entries are replaced as `[PERSON_N]`.
    pub fn pseudonymize_capture_for_handoff(
        &self,
        capture_id: &str,
        known_names: &[String],
        now: DateTime<Utc>,
    ) -> VhResult<PseudonymizeResult> {
        let detail = self.get_capture_detail(capture_id, now)?;

        let speaker_map: HashMap<&str, &str> = detail
            .speakers
            .iter()
            .map(|s| (s.id.as_str(), s.name.as_str()))
            .collect();

        let mut known_people: Vec<String> = detail
            .speakers
            .iter()
            .filter(|s| !s.is_self && !is_generic_speaker_or_project_label(&s.name))
            .map(|s| s.name.clone())
            .collect();

        let mut known_projects: Vec<String> = Vec::new();
        if let Some(ref folder) = detail.folder {
            if !is_generic_speaker_or_project_label(folder) {
                known_projects.push(folder.clone());
            }
        }
        if let Some(ref sub_area) = detail.sub_area {
            if !is_generic_speaker_or_project_label(sub_area) {
                known_projects.push(sub_area.clone());
            }
        }

        for raw in known_names {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(proj) = trimmed
                .strip_prefix("project:")
                .or_else(|| trimmed.strip_prefix("PROJECT:"))
            {
                let p = proj.trim();
                if !p.is_empty() {
                    known_projects.push(p.to_string());
                }
            } else if let Some(person) = trimmed
                .strip_prefix("person:")
                .or_else(|| trimmed.strip_prefix("PERSON:"))
            {
                let p = person.trim();
                if !p.is_empty() {
                    known_people.push(p.to_string());
                }
            } else {
                known_people.push(trimmed.to_string());
            }
        }

        let mut transcript_lines = Vec::with_capacity(detail.blocks.len() + 1);
        transcript_lines.push(format!("# {}", detail.title));
        for block in &detail.blocks {
            let ts = format_ms_mm_ss(block.start_ms);
            let speaker_label = block
                .speaker_id
                .as_deref()
                .and_then(|id| speaker_map.get(id).copied());
            match speaker_label {
                Some(spk) => {
                    transcript_lines.push(format!("[{ts}] {spk}: {}", block.text.trim()));
                }
                None => {
                    transcript_lines.push(format!("[{ts}] {}", block.text.trim()));
                }
            }
        }
        let formatted = transcript_lines.join("\n");

        Ok(pseudonymize_text_for_handoff(
            &formatted,
            &known_people,
            &known_projects,
        ))
    }
}

// ============================================================================
// 7. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        Area, CaptureKind, MediaStorageKind, MediaType, NewBlockInput, NewCaptureInput,
        NewSpeakerInput,
    };
    use tempfile::TempDir;

    fn sample_hardware(total_ram_mib: u64, has_vulkan: bool) -> HardwareProfile {
        HardwareProfile {
            cpu_model: "Test CPU".into(),
            logical_cores: 8,
            available_ram_mib: total_ram_mib.saturating_sub(2048),
            total_ram_mib,
            has_avx2: true,
            has_avx512: false,
            has_vulkan,
            vulkan_device_name: if has_vulkan {
                Some("Test Vulkan GPU".into())
            } else {
                None
            },
            has_metal: false,
        }
    }

    #[test]
    fn curated_catalog_contains_all_eight_late_2026_models() {
        let catalog = curated_local_llm_catalog();
        assert_eq!(catalog.len(), 8);

        let ids: Vec<&str> = catalog.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "qwen3.5-4b-q4km",
                "gemma-4-e4b-it-q4km",
                "qwen3.5-9b-q4km",
                "gemma-4-12b-it-q4km",
                "gemma-4-26b-a4b-it-q4km",
                "muse-glimmer-1.5-30b-q4",
                "qwen3.8-27b-q4km",
                "qwen3-embedding-0.6b-q8",
            ]
        );

        assert_eq!(catalog[0].tier, LocalLlmTier::Tier1Cpu);
        assert_eq!(catalog[1].tier, LocalLlmTier::Tier1Cpu);
        assert_eq!(catalog[5].tier, LocalLlmTier::Tier3Gpu);
        assert_eq!(catalog[5].context_window, 1_048_576);
        assert_eq!(catalog[7].tier, LocalLlmTier::Embedding);
        assert_eq!(catalog[7].role, "embedding");

        for model in &catalog {
            assert!(model.german_quality_note.contains("Apache 2.0"));
            assert!(model.download_url.starts_with("https://huggingface.co/"));
            assert!(model.filename.ends_with(".gguf"));
        }

        // Hardware recommendation tiers
        assert_eq!(
            recommend_local_llm_model_id(&sample_hardware(8_192, false)),
            "gemma-4-e4b-it-q4km"
        );
        assert_eq!(
            recommend_local_llm_model_id(&sample_hardware(16_384, false)),
            "qwen3.5-9b-q4km"
        );
        assert_eq!(
            recommend_local_llm_model_id(&sample_hardware(16_384, true)),
            "gemma-4-12b-it-q4km"
        );
        assert_eq!(
            recommend_local_llm_model_id(&sample_hardware(24_576, true)),
            "gemma-4-26b-a4b-it-q4km"
        );
        assert_eq!(
            recommend_local_llm_model_id(&sample_hardware(32_768, true)),
            "muse-glimmer-1.5-30b-q4"
        );
    }

    #[test]
    fn apply_setup_profile_switches_local_hybrid_and_cloud_api_modes() {
        let dir = tempfile::tempdir().unwrap();
        let svc = VhService::open(dir.path().join("vh.sqlite"), dir.path().join("cfg")).unwrap();
        let now = Utc::now();
        let ws = svc.create_workspace("Work", now).unwrap();

        let cloud = svc
            .apply_setup_profile(&ws.id, SetupProfileMode::CloudApi)
            .unwrap();
        assert_eq!(cloud.config.setup_profile, SetupProfileMode::CloudApi);
        assert!(!cloud.config.enabled);
        let tr_cloud = svc
            .get_transcription_engine_snapshot(&ws.id, None)
            .unwrap();
        assert_eq!(
            tr_cloud.workspace_default.backend_mode,
            crate::transcription::TranscriptionBackendMode::CloudStt
        );

        let local = svc
            .apply_setup_profile(&ws.id, SetupProfileMode::LocalOnly)
            .unwrap();
        assert_eq!(local.config.setup_profile, SetupProfileMode::LocalOnly);
        assert!(local.config.enabled);
        let tr_local = svc
            .get_transcription_engine_snapshot(&ws.id, None)
            .unwrap();
        assert_eq!(
            tr_local.workspace_default.backend_mode,
            crate::transcription::TranscriptionBackendMode::LocalGguf
        );
    }

    #[test]
    fn build_llama_server_args_emits_production_flags_for_gpu_and_cpu() {
        let model = Path::new("/models/Qwen3.5-9B-Text-Only-Q4_K_M.gguf");

        let gpu_args = build_llama_server_args(model, 18080, "vh-secret-token", 16384, true);
        assert_eq!(
            gpu_args,
            vec![
                "--model",
                "/models/Qwen3.5-9B-Text-Only-Q4_K_M.gguf",
                "--host",
                "127.0.0.1",
                "--port",
                "18080",
                "--api-key",
                "vh-secret-token",
                "--ctx-size",
                "16384",
                "--jinja",
                "-ctk",
                "q8_0",
                "-ctv",
                "q8_0",
                "--flash-attn",
                "on",
                "-ngl",
                "99",
            ]
        );

        let cpu_args = build_llama_server_args(model, 18081, "", 8192, false);
        assert!(!cpu_args.contains(&"--api-key".to_string()));
        assert_eq!(cpu_args.windows(2).find(|w| w[0] == "-ngl").unwrap()[1], "0");
        assert_eq!(
            cpu_args.windows(2).find(|w| w[0] == "--ctx-size").unwrap()[1],
            "8192"
        );
    }

    #[test]
    fn discover_llama_server_binary_prefers_override_and_sibling_runtime() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let runtime_dir = tmp.path().join("runtime");
        fs::create_dir_all(&config_dir).unwrap();
        fs::create_dir_all(&runtime_dir).unwrap();

        let bin_name = if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        };
        let runtime_bin = runtime_dir.join(bin_name);
        fs::write(&runtime_bin, b"#!/bin/sh\n").unwrap();

        let found_runtime = discover_llama_server_binary(&config_dir, None);
        assert_eq!(found_runtime.as_deref(), Some(runtime_bin.as_path()));

        let override_bin = tmp.path().join("custom-llama-server");
        fs::write(&override_bin, b"#!/bin/sh\n").unwrap();
        let found_override =
            discover_llama_server_binary(&config_dir, override_bin.to_str());
        assert_eq!(found_override.as_deref(), Some(override_bin.as_path()));
    }

    #[test]
    fn chunk_transcript_by_speaker_turns_preserves_overlap_and_timestamps() {
        let blocks = vec![
            (
                1_000,
                Some("You".into()),
                "Guten Morgen zusammen, wir starten mit dem Sprint-Review.".into(),
            ),
            (
                12_000,
                Some("Anna".into()),
                "Ich schicke nachher die aktualisierte Q3-Rechnung an Max.".into(),
            ),
            (
                35_000,
                Some("Max".into()),
                "Perfekt, und wir sollten das Deployment für Freitag einplanen.".into(),
            ),
            (
                62_000,
                Some("Anna".into()),
                "Ach so, die Q3-Rechnung ist schon erledigt, hab ich gerade verschickt.".into(),
            ),
        ];

        let chunks = chunk_transcript_by_speaker_turns(&blocks, 145, 1);
        assert!(chunks.len() >= 3);
        assert_eq!(chunks[0].chunk_index, 0);
        assert_eq!(chunks[0].start_ms, 1_000);
        // Verify overlap: second chunk starts at or before the end timestamp of the first chunk
        assert!(chunks[1].start_ms <= chunks[0].end_ms);
        assert_eq!(chunks.last().unwrap().end_ms, 62_000);
        assert!(chunks.last().unwrap().text.contains("[01:02] Anna:"));
    }

    #[test]
    fn verify_evidence_in_transcript_accepts_grounded_and_rejects_hallucinations() {
        let transcript = "[00:12] Anna: Ich schicke Max später noch die Q3-Rechnung per E-Mail.\n\
                          [01:05] Max: Super, danke dir!";

        // Exact normalized substring
        assert!(verify_evidence_in_transcript(
            "Ich schicke Max später noch die Q3-Rechnung",
            transcript
        ));
        // Minor ASR punctuation / single-word variation still >= 0.72 overlap
        assert!(verify_evidence_in_transcript(
            "schicke Max später noch die Q3 Rechnung Mail",
            transcript
        ));
        // Completely hallucinated claim fails anti-hallucination guard
        assert!(!verify_evidence_in_transcript(
            "Max will negotiate the Tokyo enterprise license renewal tomorrow",
            transcript
        ));
        // Empty or trivial 1-word evidence rejected
        assert!(!verify_evidence_in_transcript("ja", transcript));
        assert!(!verify_evidence_in_transcript("   ", transcript));
    }

    #[test]
    fn reconcile_filters_gemini_bug_resolved_commitments_hallucinations_and_recaps() {
        let full_transcript = "\
[00:12] Anna: Ich schicke Max später die Q3-Rechnung per Mail.
[00:45] You: Ich bereite bis Donnerstag das Onboarding-Deck für das Kestrel-Projekt vor.
[01:10] Max: Vielleicht könnten wir irgendwann mal einen Podcast starten.
[02:30] You: Wir müssen noch die Berlin-Bahntickets buchen.
[04:15] Anna: Ach, die Q3-Rechnung ist schon erledigt, hab ich gerade verschickt.
[05:00] Max: Die Berlin-Bahntickets brauchen wir nicht mehr, ist schon gemacht.
[06:20] You: Kurz zusammengefasst: Ich bereite das Onboarding-Deck für das Kestrel-Projekt bis Donnerstag vor.";

        let candidates = vec![
            // 1. Early commitment resolved later by explicit `CompletedUpdate` candidate
            ExtractedCommitmentCandidate {
                rationale: "Anna offers to send the Q3 invoice later".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "they_owe".into(),
                text: "Send Q3-Rechnung to Max".into(),
                owner_hint: Some("Anna".into()),
                due_hint: None,
                evidence: "Ich schicke Max später die Q3-Rechnung per Mail".into(),
                source_ms: 12_000,
            },
            // 2. Genuine open commitment that remains open
            ExtractedCommitmentCandidate {
                rationale: "Speaker commits to preparing onboarding deck".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "i_owe".into(),
                text: "Prepare Onboarding-Deck for Kestrel-Projekt".into(),
                owner_hint: None,
                due_hint: None,
                evidence: "Ich bereite bis Donnerstag das Onboarding-Deck für das Kestrel-Projekt vor"
                    .into(),
                source_ms: 45_000,
            },
            // 3. Tentative brainstorm idea — must be dropped
            ExtractedCommitmentCandidate {
                rationale: "Speculative idea without commitment".into(),
                speech_act: ExtractedSpeechActKind::TentativeIdea,
                direction: "mutual".into(),
                text: "Start a podcast someday".into(),
                owner_hint: None,
                due_hint: None,
                evidence: "Vielleicht könnten wir irgendwann mal einen Podcast starten".into(),
                source_ms: 70_000,
            },
            // 4. Early commitment resolved ONLY in later transcript text (no explicit resolved candidate!)
            ExtractedCommitmentCandidate {
                rationale: "Team mentions needing to book Berlin train tickets".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "mutual".into(),
                text: "Book Berlin-Bahntickets".into(),
                owner_hint: None,
                due_hint: None,
                evidence: "Wir müssen noch die Berlin-Bahntickets buchen".into(),
                source_ms: 150_000,
            },
            // 5. Hallucinated commitment not grounded in transcript — must be dropped
            ExtractedCommitmentCandidate {
                rationale: "Hallucinated obligation".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "i_owe".into(),
                text: "Sign NDA with Zurich Legal".into(),
                owner_hint: Some("You".into()),
                due_hint: Some("Monday".into()),
                evidence: "I will sign the Zurich Legal NDA on Monday morning".into(),
                source_ms: 160_000,
            },
            // 6. Later completion event cancelling candidate #1 (Gemini bug fix)
            ExtractedCommitmentCandidate {
                rationale: "Anna confirms Q3 invoice is already sent".into(),
                speech_act: ExtractedSpeechActKind::CompletedUpdate,
                direction: "they_owe".into(),
                text: "Q3-Rechnung already sent".into(),
                owner_hint: Some("Anna".into()),
                due_hint: None,
                evidence: "die Q3-Rechnung ist schon erledigt, hab ich gerade verschickt".into(),
                source_ms: 255_000,
            },
            // 7. End-of-call recap restating candidate #2 with richer metadata — must deduplicate
            ExtractedCommitmentCandidate {
                rationale: "End-of-call recap of onboarding deck commitment".into(),
                speech_act: ExtractedSpeechActKind::CommitmentOpen,
                direction: "i_owe".into(),
                text: "Prepare Onboarding-Deck for Kestrel-Projekt by Thursday".into(),
                owner_hint: Some("You".into()),
                due_hint: Some("Donnerstag".into()),
                evidence: "Ich bereite das Onboarding-Deck für das Kestrel-Projekt bis Donnerstag vor"
                    .into(),
                source_ms: 380_000,
            },
        ];

        let open = reconcile_commitment_candidates(candidates, full_transcript);
        assert_eq!(open.len(), 1, "Expected exactly 1 open commitment, got: {open:?}");
        assert_eq!(open[0].source_ms, 45_000);
        assert_eq!(open[0].owner_hint.as_deref(), Some("You"));
        assert_eq!(open[0].due_hint.as_deref(), Some("Donnerstag"));
        assert!(open[0].text.contains("Onboarding-Deck"));
    }

    #[test]
    fn gbnf_extraction_schema_puts_rationale_first_and_disallows_extra_properties() {
        let fmt = build_gbnf_extraction_response_format();
        assert_eq!(fmt["type"], "json_schema");
        assert_eq!(fmt["json_schema"]["strict"], true);

        let root_schema = &fmt["json_schema"]["schema"];
        assert_eq!(root_schema["additionalProperties"], false);

        let item_schema = &root_schema["properties"]["items"]["items"];
        assert_eq!(item_schema["additionalProperties"], false);

        let required = item_schema["required"].as_array().unwrap();
        assert_eq!(required[0], "rationale");
        assert_eq!(required[1], "speech_act");
        assert_eq!(required[2], "direction");

        let payload =
            build_gbnf_extraction_request_payload("qwen3.5-9b-q4km", "system", "transcript");
        assert_eq!(payload["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(payload["response_format"], fmt);
    }

    #[test]
    fn pseudonymize_text_deterministically_redacts_pii_and_restores() {
        let input = "Bitte schicke den Vertrag für Projekt Nordlicht an Anna Müller \
                     (anna.mueller@firma.de) und in CC nochmal an ANNA.MUELLER@FIRMA.DE. \
                     Konto: DE89 3704 0044 0532 0130 00, Mobil: +49 170 9876543. \
                     Termin am 26.12.2026 mit Anna Müller zu Nordlicht.";

        let res = pseudonymize_text_for_handoff(
            input,
            &["Anna Müller".into()],
            &["Nordlicht".into()],
        );

        assert!(!res.sanitized_text.contains("anna.mueller@firma.de"));
        assert!(!res.sanitized_text.contains("ANNA.MUELLER@FIRMA.DE"));
        assert!(!res.sanitized_text.contains("DE89 3704 0044 0532 0130 00"));
        assert!(!res.sanitized_text.contains("+49 170 9876543"));
        assert!(!res.sanitized_text.contains("Anna Müller"));
        assert!(!res.sanitized_text.contains("Nordlicht"));

        // Preserves calendar date cleanly (not misclassified as phone number)
        assert!(res.sanitized_text.contains("26.12.2026"));

        // Deterministic reuse of placeholders across repeated mentions
        assert_eq!(res.sanitized_text.matches("[EMAIL_1]").count(), 2);
        assert_eq!(res.sanitized_text.matches("[IBAN_1]").count(), 1);
        assert_eq!(res.sanitized_text.matches("[PHONE_1]").count(), 1);
        assert_eq!(res.sanitized_text.matches("[PROJECT_1]").count(), 2);
        assert_eq!(res.sanitized_text.matches("[PERSON_1]").count(), 2);

        // Verify replacements map and restore helper
        assert!(res
            .replacements
            .iter()
            .any(|(k, v)| k == "[EMAIL_1]" && v == "anna.mueller@firma.de"));
        assert!(res
            .replacements
            .iter()
            .any(|(k, v)| k == "[IBAN_1]" && v == "DE89 3704 0044 0532 0130 00"));

        let restored = restore_pseudonymized_text(&res.sanitized_text, &res.replacements);
        assert!(restored.contains("anna.mueller@firma.de"));
        assert!(restored.contains("DE89 3704 0044 0532 0130 00"));
        assert!(restored.contains("Anna Müller"));
        assert!(restored.contains("Nordlicht"));
    }

    #[test]
    fn service_persists_local_llm_config_and_pseudonymizes_capture() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("archive.db");
        let cfg_dir = tmp.path().join("config");
        let svc = VhService::open(&db_path, &cfg_dir).unwrap();
        let now = Utc::now();

        let initial = svc.get_local_llm_status().unwrap();
        assert!(initial.config.enabled);
        assert_eq!(initial.config.selected_model_id, DEFAULT_LOCAL_LLM_MODEL_ID);
        assert_eq!(initial.config.ctx_size, DEFAULT_LOCAL_LLM_CTX_SIZE);
        assert_eq!(initial.models.len(), 8);

        let updated = svc
            .update_local_llm_config(LocalLlmConfig {
                enabled: true,
                setup_profile: SetupProfileMode::LocalOnly,
                selected_model_id: "gemma-4-12b-it-q4km".into(),
                prefer_gpu_vulkan: false,
                ctx_size: 32_768,
                sidecar_binary_override: None,
                pseudonymize_external_handoff: true,
            })
            .unwrap();
        assert_eq!(updated.config.selected_model_id, "gemma-4-12b-it-q4km");
        assert!(!updated.config.prefer_gpu_vulkan);
        assert_eq!(updated.config.ctx_size, 32_768);

        let ws = svc.create_workspace("Work", now).unwrap();
        let cap = svc
            .create_capture(
                NewCaptureInput {
                    workspace_id: ws.id,
                    title: "Client Sync Apollo".into(),
                    capture_kind: CaptureKind::CaptureMeeting,
                    area: Some(Area::Meetings),
                    sub_area: None,
                    folder: Some("Apollo".into()),
                    pinned: false,
                    media_type: MediaType::Audio,
                    media_storage_kind: MediaStorageKind::Removed,
                    media_path: None,
                    source_label: "Zoom".into(),
                    asr_model: "parakeet-v3".into(),
                    duration_ms: 45_000,
                    waveform_peaks_20hz: vec![10, 20, 30],
                    tags: vec![],
                    speakers: vec![
                        NewSpeakerInput {
                            slot_id: "spk-0".into(),
                            name: "You".into(),
                            is_self: true,
                            color_var: "--spk-1".into(),
                            talk_ms: Some(20_000),
                        },
                        NewSpeakerInput {
                            slot_id: "spk-1".into(),
                            name: "Lukas Weber".into(),
                            is_self: false,
                            color_var: "--spk-2".into(),
                            talk_ms: Some(25_000),
                        },
                    ],
                    blocks: vec![NewBlockInput {
                        start_ms: 5_000,
                        end_ms: 15_000,
                        speaker_slot_id: Some("spk-1".into()),
                        text: "Schick die Apollo-Unterlagen bitte an lukas@weber-gmbh.de."
                            .into(),
                    }],
                    suggested_destination: None,
                    recorded_at: None,
                },
                now,
            )
            .unwrap();

        let handoff = svc
            .pseudonymize_capture_for_handoff(&cap.id, &[], now)
            .unwrap();
        assert!(!handoff.sanitized_text.contains("Lukas Weber"));
        assert!(!handoff.sanitized_text.contains("lukas@weber-gmbh.de"));
        assert!(!handoff.sanitized_text.contains("Apollo"));
        assert!(handoff.sanitized_text.contains("[PERSON_1]"));
        assert!(handoff.sanitized_text.contains("[EMAIL_1]"));
        assert!(handoff.sanitized_text.contains("[PROJECT_1]"));
    }

    fn make_valid_test_gguf(extra_bytes: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(24 + extra_bytes);
        bytes.extend_from_slice(crate::transcription::catalog::GGUF_MAGIC);
        bytes.extend_from_slice(&3_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        bytes.resize(24 + extra_bytes, 0x42);
        bytes
    }

    #[tokio::test]
    async fn download_local_llm_model_emits_throttled_progress_and_recovers_from_bad_content_range()
    {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpListener;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("archive.db");
        let cfg_dir = tmp.path().join("config");
        let svc = VhService::open(&db_path, &cfg_dir).unwrap();

        let models_dir = tmp.path().join("models").join("llm");
        fs::create_dir_all(&models_dir).unwrap();

        let payload = make_valid_test_gguf(2048);
        // Seed a stale `.part` file so the first request sends Range: bytes=64-.
        let part_path = models_dir.join("Qwen3.5-4B-Q4_K_M.gguf.part");
        fs::write(&part_path, vec![0x99_u8; 64]).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_srv = payload.clone();

        let server = tokio::spawn(async move {
            for attempt in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0_u8; 1024];
                loop {
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                if attempt == 0 {
                    // Mismatched Content-Range start (0 instead of 64) triggers clean restart.
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len() - 1,
                        payload_srv.len(),
                        payload_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&payload_srv).await;
                } else {
                    let mid = payload_srv.len() / 2;
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&payload_srv[..mid]).await;
                    let _ = sock.flush().await;
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    let _ = sock.write_all(&payload_srv[mid..]).await;
                }
                let _ = sock.shutdown().await;
            }
        });

        let mut events: Vec<LocalLlmDownloadProgress> = Vec::new();
        let url = format!("http://{addr}/Qwen3.5-4B-Q4_K_M.gguf");
        let status = svc
            .download_local_llm_model_inner("qwen3.5-4b-q4km", Some(&url), |prog| {
                events.push(prog)
            })
            .await
            .expect("model download should recover and complete");

        server.await.unwrap();
        assert_eq!(status.config.selected_model_id, "qwen3.5-4b-q4km");
        assert_eq!(
            fs::read(models_dir.join("Qwen3.5-4B-Q4_K_M.gguf")).unwrap(),
            payload
        );
        assert!(
            events.len() >= 3,
            "Expected initial + throttled + ready progress events, got: {events:?}"
        );
        assert_eq!(events.first().unwrap().phase, "downloading");
        assert_eq!(events.first().unwrap().target_id, "qwen3.5-4b-q4km");
        assert_eq!(events.last().unwrap().phase, "ready");
        assert_eq!(events.last().unwrap().percent, 100.0);
        assert_eq!(events.last().unwrap().bytes_downloaded, payload.len() as u64);

        let json_str = serde_json::to_string(events.last().unwrap()).unwrap();
        assert!(json_str.contains("\"targetId\":\"qwen3.5-4b-q4km\""));
        assert!(json_str.contains("\"bytesPerSec\""));
    }

    #[tokio::test]
    async fn install_local_llm_runtime_emits_downloading_extracting_ready_phases() {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpListener;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("archive.db");
        let cfg_dir = tmp.path().join("config");
        let svc = VhService::open(&db_path, &cfg_dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let bin_payload = b"#!/bin/sh\necho llama-server-test\n".to_vec();
        let bin_payload_srv = bin_payload.clone();

        let server = tokio::spawn(async move {
            for idx in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = [0_u8; 1024];
                let _ = sock.read(&mut req).await;
                if idx == 0 {
                    let release_json = json!({
                        "assets": [{
                            "name": "llama-server-linux-x64",
                            "browser_download_url": format!("http://{addr}/bin/llama-server"),
                            "size": bin_payload_srv.len()
                        }]
                    })
                    .to_string()
                    .into_bytes();
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        release_json.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&release_json).await;
                } else {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bin_payload_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&bin_payload_srv).await;
                }
                let _ = sock.shutdown().await;
            }
        });

        let mut events: Vec<LocalLlmDownloadProgress> = Vec::new();
        let api_url = format!("http://{addr}/releases/latest");
        let status = svc
            .install_local_llm_runtime_inner(Some(&api_url), |prog| events.push(prog))
            .await
            .expect("runtime install should succeed");

        server.await.unwrap();
        assert!(status.sidecar_installed);
        let phases: Vec<&str> = events.iter().map(|e| e.phase.as_str()).collect();
        assert_eq!(phases.first().copied(), Some("downloading"));
        assert!(phases.contains(&"extracting"));
        assert_eq!(phases.last().copied(), Some("ready"));
        assert_eq!(events.last().unwrap().target_id, "llama-server");
        assert_eq!(
            events.last().unwrap().bytes_downloaded,
            bin_payload.len() as u64
        );
    }

    #[test]
    fn promote_extracted_llama_runtime_copies_binary_and_sibling_shared_libs() {
        let tmp = TempDir::new().unwrap();
        let runtime_dir = tmp.path().join("runtime");
        let nested_bin_dir = runtime_dir.join("llama-b5000").join("build").join("bin");
        fs::create_dir_all(&nested_bin_dir).unwrap();

        let bin_name = if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        };
        fs::write(nested_bin_dir.join(bin_name), b"bin-payload").unwrap();
        fs::write(nested_bin_dir.join("libllama.so"), b"libllama").unwrap();
        fs::write(nested_bin_dir.join("libggml.so.0"), b"libggml").unwrap();
        fs::write(nested_bin_dir.join("libggml-vulkan.so"), b"libggml-vk").unwrap();
        fs::write(nested_bin_dir.join("libllama.dylib"), b"dylib").unwrap();
        fs::write(nested_bin_dir.join("llama.dll"), b"dll").unwrap();
        fs::write(nested_bin_dir.join("README.md"), b"ignore-me").unwrap();

        assert!(promote_extracted_llama_runtime_from_dir(
            &nested_bin_dir,
            &runtime_dir
        ));
        assert_eq!(fs::read(runtime_dir.join(bin_name)).unwrap(), b"bin-payload");
        assert_eq!(fs::read(runtime_dir.join("libllama.so")).unwrap(), b"libllama");
        assert_eq!(fs::read(runtime_dir.join("libggml.so.0")).unwrap(), b"libggml");
        assert_eq!(
            fs::read(runtime_dir.join("libggml-vulkan.so")).unwrap(),
            b"libggml-vk"
        );
        assert_eq!(fs::read(runtime_dir.join("libllama.dylib")).unwrap(), b"dylib");
        assert_eq!(fs::read(runtime_dir.join("llama.dll")).unwrap(), b"dll");
        assert!(!runtime_dir.join("README.md").exists());

        // Missing binary returns false without copying anything.
        let empty_dir = tmp.path().join("empty");
        fs::create_dir_all(&empty_dir).unwrap();
        assert!(!promote_extracted_llama_runtime_from_dir(&empty_dir, &runtime_dir));
    }

    #[test]
    fn sidecar_config_change_detection_catches_runtime_fields_only() {
        let base = LocalLlmConfig::default();
        assert!(!local_llm_sidecar_config_changed(&base, &base));

        // Non-runtime preference changes do not force a sidecar restart.
        let mut only_handoff = base.clone();
        only_handoff.pseudonymize_external_handoff = !base.pseudonymize_external_handoff;
        assert!(!local_llm_sidecar_config_changed(&base, &only_handoff));

        // Runtime-affecting fields must trigger sidecar shutdown/restart.
        let mut flipped_gpu = base.clone();
        flipped_gpu.prefer_gpu_vulkan = !base.prefer_gpu_vulkan;
        assert!(local_llm_sidecar_config_changed(&base, &flipped_gpu));

        let mut changed_model = base.clone();
        changed_model.selected_model_id = "qwen3.5-4b-q4km".into();
        assert!(local_llm_sidecar_config_changed(&base, &changed_model));

        let mut changed_ctx = base.clone();
        changed_ctx.ctx_size = 32_768;
        assert!(local_llm_sidecar_config_changed(&base, &changed_ctx));

        let mut changed_override = base.clone();
        changed_override.sidecar_binary_override = Some("/opt/llama-server".into());
        assert!(local_llm_sidecar_config_changed(&base, &changed_override));

        let mut disabled = base.clone();
        disabled.enabled = false;
        assert!(local_llm_sidecar_config_changed(&base, &disabled));

        // Calling shutdown when idle must never panic.
        shutdown_managed_local_llm_sidecar();
    }
}
