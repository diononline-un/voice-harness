//! Bundled `silero-vad-v6.2` GGUF v3 asset, zero-redownload model scanner for
//! `~/.local/share/com.pais.handy/models/` and `~/.cache/huggingface/hub/`,
//! GGUF header verification, and async HTTP `Range`-resumable Hugging Face model downloader.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration as StdDuration;
use tokio::io::AsyncWriteExt;

use crate::error::{VhError, VhResult};

pub const GGUF_MAGIC: &[u8; 4] = b"GGUF";
pub const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";

pub const BUNDLED_SILERO_VAD_ID: &str = "silero-vad-v6.2";
pub const BUNDLED_SILERO_VAD_FILENAME: &str = "silero-vad-v6.2.gguf";
pub const BUNDLED_SILERO_VAD_GGUF: &[u8] = include_bytes!("../../assets/silero-vad-v6.2.gguf");
pub const BUNDLED_SILERO_VAD_MANIFEST_JSON: &str =
    include_str!("../../assets/silero-vad-v6.2-manifest.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechModelRole {
    Asr,
    Diarize,
    Vad,
    LangId,
}

impl SpeechModelRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asr => "asr",
            Self::Diarize => "diarize",
            Self::Vad => "vad",
            Self::LangId => "lang_id",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAvailability {
    Bundled,
    ReadySharedHandy,
    ReadySharedHf,
    ReadyDownloaded,
    Downloadable,
}

impl ModelAvailability {
    pub fn is_ready(&self) -> bool {
        !matches!(self, Self::Downloadable)
    }

    pub fn ui_label(&self) -> &'static str {
        match self {
            Self::Bundled => "Ready · Bundled",
            Self::ReadySharedHandy | Self::ReadySharedHf => "Ready · Shared cache",
            Self::ReadyDownloaded => "Ready · Local",
            Self::Downloadable => "Download",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufHeaderInfo {
    pub version: u32,
    pub tensor_count: u64,
    pub metadata_kv_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechModelCatalogEntry {
    pub id: String,
    pub catalog_id: String,
    pub display_name: String,
    pub description: String,
    pub parameters: Option<String>,
    pub languages: Vec<String>,
    pub role: SpeechModelRole,
    pub quantization: String,
    pub filename: String,
    pub aliases: Vec<String>,
    pub size_mib: f32,
    pub license: String,
    pub supports_word_timestamps: bool,
    pub supports_segment_timestamps: bool,
    pub hf_repo: String,
    pub hf_revision: String,
    pub expected_sha256: Option<String>,
    pub bundled: bool,
}

impl SpeechModelCatalogEntry {
    pub fn resolve_url(&self, base_url: &str) -> String {
        let base = base_url.trim_end_matches('/');
        format!(
            "{base}/{}/resolve/{}/{}",
            self.hf_repo, self.hf_revision, self.filename
        )
    }

    pub fn matches_id(&self, query_id: &str) -> bool {
        self.id.eq_ignore_ascii_case(query_id) || self.catalog_id.eq_ignore_ascii_case(query_id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSpeechModel {
    pub id: String,
    #[serde(default)]
    pub catalog_id: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parameters: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    pub role: SpeechModelRole,
    pub quantization: String,
    pub filename: String,
    pub size_mib: f32,
    pub license: String,
    pub supports_word_timestamps: bool,
    #[serde(default)]
    pub supports_segment_timestamps: bool,
    pub hf_repo: String,
    pub hf_revision: String,
    pub download_url: String,
    pub expected_sha256: Option<String>,
    pub availability: ModelAvailability,
    pub availability_label: String,
    pub local_path: Option<String>,
    pub gguf_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadOptions {
    pub base_url: String,
    pub expected_sha256: Option<String>,
}

impl Default for ModelDownloadOptions {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_HF_BASE_URL.to_string(),
            expected_sha256: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelSearchDirs {
    pub handy_models_dir: Option<PathBuf>,
    pub hf_cache_dir: Option<PathBuf>,
    pub app_models_dir: Option<PathBuf>,
}

impl ModelSearchDirs {
    pub fn from_env_and_app_dir(app_models_dir: PathBuf) -> Self {
        let home = env::var("HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let xdg_data = env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")));

        let handy_models_dir = xdg_data.map(|d| d.join("com.pais.handy").join("models"));

        let hf_cache_dir = env::var("HF_HUB_CACHE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env::var("HF_HOME")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(|p| PathBuf::from(p).join("hub"))
            })
            .or_else(|| {
                home.as_ref()
                    .map(|h| h.join(".cache").join("huggingface").join("hub"))
            });

        Self {
            handy_models_dir,
            hf_cache_dir,
            app_models_dir: Some(app_models_dir),
        }
    }
}

/// Normalizes a BCP-47 or POSIX locale language tag (`"de-DE"`, `"de_DE.UTF-8"`, `"zh-CN"`)
/// into its canonical lowercase primary subtag (`"de"`, `"en"`, `"zh"`).
pub fn normalize_language_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let before_dot = trimmed.split('.').next().unwrap_or(trimmed);
    let before_at = before_dot.split('@').next().unwrap_or(before_dot);
    let primary = before_at
        .split(|c: char| c == '-' || c == '_')
        .next()
        .unwrap_or(before_at)
        .trim()
        .to_ascii_lowercase();
    if primary.is_empty() || primary == "c" || primary == "posix" {
        return None;
    }
    Some(primary)
}

fn normalize_language_list(raw_langs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in raw_langs {
        if let Some(code) = normalize_language_code(raw) {
            if !out.contains(&code) {
                out.push(code);
            }
        }
    }
    out
}

fn format_spdx_license(raw: &str, model_id: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mit" => "MIT".into(),
        "apache-2.0" => "Apache-2.0".into(),
        "cc-by-4.0" => "CC-BY-4.0".into(),
        "bsd-2-clause" => "BSD-2-Clause".into(),
        "bsd-3-clause" => "BSD-3-Clause".into(),
        _ => {
            if model_id.eq_ignore_ascii_case("Nemotron-3-Diarization") {
                "OpenMDW-1.1".into()
            } else if model_id.to_ascii_lowercase().contains("parakeet")
                || model_id.to_ascii_lowercase().contains("nemotron")
                || model_id.to_ascii_lowercase().contains("sortformer")
            {
                "NVIDIA-Open".into()
            } else {
                "Upstream".into()
            }
        }
    }
}

fn entry_from_handy_model(model: &handy_models::Model, role: SpeechModelRole) -> Option<SpeechModelCatalogEntry> {
    let file = model.default_file()?;
    let id = if model.id == "parakeet-ultra" {
        "parakeet-ultra-Q8_0".to_string()
    } else {
        model.id.clone()
    };
    let mut aliases = vec![format!("{}.gguf", model.id)];
    if id != model.id {
        aliases.push(format!("{id}.gguf"));
    }
    let size_mib = (((file.size as f64) / (1024.0 * 1024.0)) * 10.0).round() as f32 / 10.0;
    let supports_word_timestamps = model
        .timestamp_granularities
        .iter()
        .any(|g| g == "word" || g == "token");
    let supports_segment_timestamps = model.capabilities.timestamps;

    Some(SpeechModelCatalogEntry {
        id,
        catalog_id: model.id.clone(),
        display_name: model.name.clone(),
        description: model.description.clone(),
        parameters: model.parameters.clone(),
        languages: normalize_language_list(&model.languages),
        role,
        quantization: model.quant.clone(),
        filename: file.filename.clone(),
        aliases,
        size_mib: size_mib.max(0.1),
        license: format_spdx_license(&model.license, &model.id),
        supports_word_timestamps,
        supports_segment_timestamps,
        hf_repo: model.repository.clone(),
        hf_revision: model.revision.clone(),
        expected_sha256: Some(file.sha256.clone()),
        bundled: false,
    })
}

/// Verifies a GGUF v2/v3 header in-memory (`"GGUF"` magic bytes + version + counts).
pub fn verify_gguf_bytes(bytes: &[u8]) -> VhResult<GgufHeaderInfo> {
    if bytes.len() < 24 {
        return Err(VhError::Validation(format!(
            "Invalid GGUF header: expected at least 24 bytes, got {}",
            bytes.len()
        )));
    }
    if &bytes[0..4] != GGUF_MAGIC {
        return Err(VhError::Validation(
            "Invalid GGUF file: missing 'GGUF' magic header bytes".into(),
        ));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if !matches!(version, 2 | 3) {
        return Err(VhError::Validation(format!(
            "Unsupported GGUF version {version}; expected v2 or v3"
        )));
    }
    let tensor_count = u64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    let metadata_kv_count = u64::from_le_bytes([
        bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
    ]);
    Ok(GgufHeaderInfo {
        version,
        tensor_count,
        metadata_kv_count,
    })
}

/// Opens `path` read-only and verifies the first 24 bytes carry a valid GGUF v2/v3 header.
pub fn verify_gguf_header(path: &Path) -> VhResult<GgufHeaderInfo> {
    let mut f = File::open(path)?;
    let mut header = [0_u8; 24];
    let n = f.read(&mut header)?;
    verify_gguf_bytes(&header[..n])
}

/// Materializes the bundled `silero-vad-v6.2.gguf` resource into `app_models_dir` if missing,
/// guaranteeing 100% offline VAD availability on first launch before any ASR download.
pub fn ensure_bundled_silero_vad_on_disk(app_models_dir: &Path) -> VhResult<PathBuf> {
    let header = verify_gguf_bytes(BUNDLED_SILERO_VAD_GGUF)?;
    debug_assert_eq!(header.version, 3);
    fs::create_dir_all(app_models_dir)?;
    let dest = app_models_dir.join(BUNDLED_SILERO_VAD_FILENAME);
    if !dest.exists() || verify_gguf_header(&dest).is_err() {
        fs::write(&dest, BUNDLED_SILERO_VAD_GGUF)?;
    }
    Ok(dest)
}

/// Curated speech model catalog backed directly by `handy-models` `0.5.0` (`transcribe.cpp` `0.6.0`).
/// Uses pinned Hugging Face commit resolve URLs (`huggingface.co/handy-computer/*-gguf`) with
/// SHA-256 verification exclusively — never `blob.handy.computer`.
pub fn curated_speech_model_catalog() -> Vec<SpeechModelCatalogEntry> {
    let upstream = handy_models::catalog();
    let bundled_sha = compute_sha256_hex(BUNDLED_SILERO_VAD_GGUF);
    let silero_rev = upstream
        .model(BUNDLED_SILERO_VAD_ID)
        .map(|m| m.revision.clone())
        .unwrap_or_else(|| "97bbd75179f535e4708bccdf61e9278b8b60dfc7".into());

    let mut entries = Vec::with_capacity(36);
    entries.push(SpeechModelCatalogEntry {
        id: BUNDLED_SILERO_VAD_ID.into(),
        catalog_id: BUNDLED_SILERO_VAD_ID.into(),
        display_name: "Silero VAD v6.2".into(),
        description: "Bundled offline voice-activity detector for speech segmentation and silence chunking.".into(),
        parameters: Some("2M".into()),
        languages: Vec::new(),
        role: SpeechModelRole::Vad,
        quantization: "F32".into(),
        filename: "silero-vad-v6.2-F32.gguf".into(),
        aliases: vec![BUNDLED_SILERO_VAD_FILENAME.into()],
        size_mib: 1.2,
        license: "MIT".into(),
        supports_word_timestamps: false,
        supports_segment_timestamps: true,
        hf_repo: "handy-computer/silero-vad-v6.2-gguf".into(),
        hf_revision: silero_rev,
        expected_sha256: Some(bundled_sha),
        bundled: true,
    });

    for model in upstream.curated() {
        // Skip non-commercial legacy weights superseded by Cohere Transcribe 2.0 / Canary v2
        if model.id == "cohere-transcribe-03-2026"
            || model.id == "canary-1b"
            || model.id.ends_with("-nc")
        {
            continue;
        }
        if let Some(entry) = entry_from_handy_model(model, SpeechModelRole::Asr) {
            entries.push(entry);
        }
    }

    if let Some(nemotron) = upstream.model("Nemotron-3-Diarization") {
        if let Some(mut entry) = entry_from_handy_model(nemotron, SpeechModelRole::Diarize) {
            if entry.description.is_empty() {
                entry.description =
                    "Arrival-order multi-speaker diarizer (up to 8 speakers) for Capture-Meeting App tracks."
                        .into();
            }
            entries.push(entry);
        }
    }

    if let Some(lang_det) = upstream.language_detector() {
        if let Some(mut entry) = entry_from_handy_model(lang_det, SpeechModelRole::LangId) {
            if entry.description.is_empty() {
                entry.description =
                    "VoxLingua107 spoken-language detector for automatic language switching.".into();
            }
            entries.push(entry);
        }
    }

    entries
}

fn find_valid_gguf_in_flat_dir(
    dir: &Path,
    primary_filename: &str,
    aliases: &[String],
) -> Option<(PathBuf, GgufHeaderInfo)> {
    if !dir.is_dir() {
        return None;
    }
    let candidates = std::iter::once(primary_filename)
        .chain(aliases.iter().map(String::as_str));
    for name in candidates {
        let candidate = dir.join(name);
        if candidate.is_file() {
            if let Ok(hdr) = verify_gguf_header(&candidate) {
                return Some((candidate, hdr));
            }
        }
    }
    None
}

fn find_valid_gguf_in_hf_cache(
    hf_cache_dir: &Path,
    hf_repo: &str,
    hf_revision: &str,
    primary_filename: &str,
    aliases: &[String],
) -> Option<(PathBuf, GgufHeaderInfo)> {
    if !hf_cache_dir.is_dir() {
        return None;
    }
    let repo_dir_name = format!("models--{}", hf_repo.replace('/', "--"));
    let repo_root = hf_cache_dir.join(repo_dir_name);
    let snapshots_dir = repo_root.join("snapshots");
    if !snapshots_dir.is_dir() {
        return None;
    }

    // 1. Check exact pinned catalog revision first
    if !hf_revision.trim().is_empty() && hf_revision != "main" {
        let pinned_dir = snapshots_dir.join(hf_revision.trim());
        if let Some(found) = find_valid_gguf_in_flat_dir(&pinned_dir, primary_filename, aliases) {
            return Some(found);
        }
    }

    // 2. Check `refs/main` snapshot commit if present
    let refs_main = repo_root.join("refs").join("main");
    if let Ok(rev) = fs::read_to_string(&refs_main) {
        let rev_trimmed = rev.trim();
        if !rev_trimmed.is_empty() {
            let snap_dir = snapshots_dir.join(rev_trimmed);
            if let Some(found) = find_valid_gguf_in_flat_dir(&snap_dir, primary_filename, aliases) {
                return Some(found);
            }
        }
    }

    // 3. Scan any existing snapshot directory in deterministic sorted order
    let mut snap_entries: Vec<PathBuf> = fs::read_dir(&snapshots_dir)
        .ok()?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_dir())
        .collect();
    snap_entries.sort();

    for snap_dir in snap_entries {
        if let Some(found) = find_valid_gguf_in_flat_dir(&snap_dir, primary_filename, aliases) {
            return Some(found);
        }
    }

    None
}

fn build_discovered_from_entry(
    entry: SpeechModelCatalogEntry,
    download_url: String,
    availability: ModelAvailability,
    local_path: Option<String>,
    gguf_version: Option<u32>,
) -> DiscoveredSpeechModel {
    DiscoveredSpeechModel {
        id: entry.id,
        catalog_id: entry.catalog_id,
        display_name: entry.display_name,
        description: entry.description,
        parameters: entry.parameters,
        languages: entry.languages,
        role: entry.role,
        quantization: entry.quantization,
        filename: entry.filename,
        size_mib: entry.size_mib,
        license: entry.license,
        supports_word_timestamps: entry.supports_word_timestamps,
        supports_segment_timestamps: entry.supports_segment_timestamps,
        hf_repo: entry.hf_repo,
        hf_revision: entry.hf_revision,
        download_url,
        expected_sha256: entry.expected_sha256,
        availability,
        availability_label: availability.ui_label().to_string(),
        local_path,
        gguf_version,
    }
}

/// Scans `~/.local/share/com.pais.handy/models/` (strictly read-only!),
/// `~/.cache/huggingface/hub/` (zero-copy HF Hub snapshots), and `app_models_dir`
/// while reporting bundled `silero-vad-v6.2` out-of-the-box.
pub fn discover_speech_models(
    handy_models_dir: Option<&Path>,
    hf_cache_dir: Option<&Path>,
    app_models_dir: Option<&Path>,
) -> VhResult<Vec<DiscoveredSpeechModel>> {
    let catalog = curated_speech_model_catalog();
    let mut matched_paths: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::with_capacity(catalog.len());

    for entry in catalog {
        let download_url = entry.resolve_url(DEFAULT_HF_BASE_URL);
        debug_assert!(!download_url.contains("blob.handy.computer"));

        if entry.bundled {
            let bundled_hdr = verify_gguf_bytes(BUNDLED_SILERO_VAD_GGUF)?;
            let local_path = app_models_dir
                .and_then(|dir| {
                    find_valid_gguf_in_flat_dir(dir, &entry.filename, &entry.aliases)
                        .map(|(p, _)| p)
                })
                .map(|p| p.to_string_lossy().into_owned());
            if let Some(ref lp) = local_path {
                matched_paths.insert(PathBuf::from(lp));
            }
            out.push(build_discovered_from_entry(
                entry,
                download_url,
                ModelAvailability::Bundled,
                local_path,
                Some(bundled_hdr.version),
            ));
            continue;
        }

        // Priority 1: Hugging Face Hub shared cache (`~/.cache/huggingface/hub`)
        if let Some(hf_dir) = hf_cache_dir {
            if let Some((path, hdr)) = find_valid_gguf_in_hf_cache(
                hf_dir,
                &entry.hf_repo,
                &entry.hf_revision,
                &entry.filename,
                &entry.aliases,
            ) {
                matched_paths.insert(path.clone());
                out.push(build_discovered_from_entry(
                    entry,
                    download_url,
                    ModelAvailability::ReadySharedHf,
                    Some(path.to_string_lossy().into_owned()),
                    Some(hdr.version),
                ));
                continue;
            }
        }

        // Priority 2: Read-only Handy models dir (`~/.local/share/com.pais.handy/models`)
        if let Some(handy_dir) = handy_models_dir {
            if let Some((path, hdr)) =
                find_valid_gguf_in_flat_dir(handy_dir, &entry.filename, &entry.aliases)
            {
                matched_paths.insert(path.clone());
                out.push(build_discovered_from_entry(
                    entry,
                    download_url,
                    ModelAvailability::ReadySharedHandy,
                    Some(path.to_string_lossy().into_owned()),
                    Some(hdr.version),
                ));
                continue;
            }
        }

        // Priority 3: Voice Harness managed app models dir
        if let Some(app_dir) = app_models_dir {
            if let Some((path, hdr)) =
                find_valid_gguf_in_flat_dir(app_dir, &entry.filename, &entry.aliases)
            {
                matched_paths.insert(path.clone());
                out.push(build_discovered_from_entry(
                    entry,
                    download_url,
                    ModelAvailability::ReadyDownloaded,
                    Some(path.to_string_lossy().into_owned()),
                    Some(hdr.version),
                ));
                continue;
            }
        }

        out.push(build_discovered_from_entry(
            entry,
            download_url,
            ModelAvailability::Downloadable,
            None,
            None,
        ));
    }

    // Also discover any custom user-dropped `.gguf` files in Handy's dir (read-only)
    if let Some(handy_dir) = handy_models_dir {
        if handy_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(handy_dir) {
                let mut extras: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|entry| entry.path()))
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .and_then(|x| x.to_str())
                                .map(|x| x.eq_ignore_ascii_case("gguf"))
                                .unwrap_or(false)
                            && !matched_paths.contains(p)
                    })
                    .collect();
                extras.sort();
                for custom_path in extras {
                    if let Ok(hdr) = verify_gguf_header(&custom_path) {
                        let fname = custom_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom.gguf")
                            .to_string();
                        let stem = custom_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom-gguf")
                            .to_string();
                        let bytes_len = fs::metadata(&custom_path).map(|m| m.len()).unwrap_or(0);
                        let size_mib = (bytes_len as f32 / (1024.0 * 1024.0)).max(0.1);
                        let availability = ModelAvailability::ReadySharedHandy;
                        out.push(DiscoveredSpeechModel {
                            id: stem.clone(),
                            catalog_id: stem.clone(),
                            display_name: stem,
                            description: "Custom GGUF model discovered in shared Handy directory.".into(),
                            parameters: None,
                            languages: Vec::new(),
                            role: SpeechModelRole::Asr,
                            quantization: if fname.contains("Q8_0") {
                                "Q8_0".into()
                            } else {
                                "Custom".into()
                            },
                            filename: fname.clone(),
                            size_mib,
                            license: "Custom".into(),
                            supports_word_timestamps: true,
                            supports_segment_timestamps: true,
                            hf_repo: "custom/local".into(),
                            hf_revision: "local".into(),
                            download_url: String::new(),
                            expected_sha256: None,
                            availability,
                            availability_label: availability.ui_label().to_string(),
                            local_path: Some(custom_path.to_string_lossy().into_owned()),
                            gguf_version: Some(hdr.version),
                        });
                    }
                }
            }
        }
    }

    Ok(out)
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn compute_file_sha256_hex(path: &Path) -> VhResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 32 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

pub(crate) fn build_loopback_aware_http_client(target_url: &str) -> VhResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder().timeout(StdDuration::from_secs(60));
    let lower = target_url.to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
    {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| VhError::Provider(format!("Failed to initialize HTTP client: {e}")))
}

/// 1-click async GGUF model downloader from Hugging Face (`huggingface.co/handy-computer/*-gguf`)
/// with HTTP `Range` resume on `.part` files, streaming progress callback, GGUF header validation,
/// and SHA-256 verification.
pub async fn download_speech_model<F>(
    model_id: &str,
    app_models_dir: &Path,
    options: &ModelDownloadOptions,
    mut on_progress: F,
) -> VhResult<DiscoveredSpeechModel>
where
    F: FnMut(ModelDownloadProgress) + Send,
{
    if options.base_url.to_ascii_lowercase().contains("blob.handy.computer") {
        return Err(VhError::Validation(
            "Downloading from private mirror blob.handy.computer is prohibited; use huggingface.co"
                .into(),
        ));
    }

    let catalog = curated_speech_model_catalog();
    let mut entry = catalog
        .into_iter()
        .find(|m| m.matches_id(model_id))
        .ok_or_else(|| VhError::NotFound(format!("Speech model '{model_id}' is not in catalog")))?;

    tokio::fs::create_dir_all(app_models_dir).await?;

    if entry.bundled {
        let path = ensure_bundled_silero_vad_on_disk(app_models_dir)?;
        let total = BUNDLED_SILERO_VAD_GGUF.len() as u64;
        on_progress(ModelDownloadProgress {
            model_id: entry.id.clone(),
            downloaded_bytes: total,
            total_bytes: Some(total),
            percent: 100,
        });
        let dl_url = entry.resolve_url(&options.base_url);
        return Ok(build_discovered_from_entry(
            entry,
            dl_url,
            ModelAvailability::Bundled,
            Some(path.to_string_lossy().into_owned()),
            Some(3),
        ));
    }

    let url = entry.resolve_url(&options.base_url);
    let final_path = app_models_dir.join(&entry.filename);
    let part_path = app_models_dir.join(format!("{}.part", entry.filename));

    let existing_part_len = tokio::fs::metadata(&part_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let client = build_loopback_aware_http_client(&url)?;
    let mut req = client.get(&url);
    if existing_part_len > 0 {
        req = req.header("Range", format!("bytes={existing_part_len}-"));
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| VhError::Provider(format!("Model download request failed for '{url}': {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(VhError::Provider(format!(
            "Model download returned HTTP {} for '{}'",
            status, url
        )));
    }

    let is_partial = status.as_u16() == 206 && existing_part_len > 0;
    let start_offset = if is_partial { existing_part_len } else { 0 };
    let total_bytes = resp
        .content_length()
        .map(|rem| start_offset.saturating_add(rem));

    let std_file = if is_partial {
        OpenOptions::new().create(true).append(true).open(&part_path)?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)?
    };
    let mut async_file = tokio::fs::File::from_std(std_file);

    let mut downloaded = start_offset;
    on_progress(ModelDownloadProgress {
        model_id: entry.id.clone(),
        downloaded_bytes: downloaded,
        total_bytes,
        percent: total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
            .unwrap_or(0),
    });

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| VhError::Provider(format!("Model download stream interrupted: {e}")))?
    {
        async_file.write_all(&chunk).await?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        let pct = total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
            .unwrap_or(50);
        on_progress(ModelDownloadProgress {
            model_id: entry.id.clone(),
            downloaded_bytes: downloaded,
            total_bytes,
            percent: pct,
        });
    }
    async_file.flush().await?;
    drop(async_file);

    // 1. Verify GGUF magic header bytes
    let hdr = match verify_gguf_header(&part_path) {
        Ok(h) => h,
        Err(err) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(err);
        }
    };

    // 2. Verify SHA-256 checksum when configured
    let expected_sha = options
        .expected_sha256
        .as_ref()
        .or(entry.expected_sha256.as_ref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if let Some(ref want_sha) = expected_sha {
        let actual_sha = compute_file_sha256_hex(&part_path)?;
        if &actual_sha != want_sha {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(VhError::Validation(format!(
                "SHA-256 mismatch for '{}': expected {}, got {}",
                entry.filename, want_sha, actual_sha
            )));
        }
    }

    tokio::fs::rename(&part_path, &final_path).await?;

    on_progress(ModelDownloadProgress {
        model_id: entry.id.clone(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 100,
    });

    entry.expected_sha256 = expected_sha;
    Ok(build_discovered_from_entry(
        entry,
        url,
        ModelAvailability::ReadyDownloaded,
        Some(final_path.to_string_lossy().into_owned()),
        Some(hdr.version),
    ))
}
