//! Encrypted Local-First Multi-Device Sync (Voice Harness v2.0, Pillar 1.4).
//!
//! Architecture & Security Invariants:
//! - Transport-agnostic shared folder (`Syncthing`, `Nextcloud`, `iCloud Drive`, `OneDrive`, `WebDAV`, USB).
//! - End-to-End Encrypted: `Argon2id` derives a 32-byte master key from the user's passphrase;
//!   the derived key lives exclusively in OS `SecretStore` (`vh.sync.<workspace_id>.master_key`)
//!   and is NEVER persisted in plaintext in SQLite or on disk.
//! - Every op segment, snapshot, checkpoint, and audio blob is encrypted with `XChaCha20-Poly1305`
//!   using a fresh 24-byte CSPRNG nonce (`getrandom`) and explicit AAD domain separation.
//! - CRDT convergence via Hybrid Logical Clocks (`HlcTimestamp`): LWW registers for scalar fields,
//!   immutable transcript bases + LWW block revisions, OR-Sets for tags/links/vocab/skills, and
//!   LWW tombstones for deletes.
//! - Hard Privacy Firewall: `capture_private_notes` stays `Local-Only` unless the user explicitly
//!   opts in (`include_private_notes: true`). Neither push nor pull touches private notes when false.
//! - Audio Blob Policy: `text_and_context_only` (default) avoids syncing raw audio bytes;
//!   `last_30_days_audio` and `full_audio_archive` upload content-addressed `blobs/<sha256>.opus.enc`.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{VhError, VhResult};
use crate::search::rebuild_capture_fts;
use crate::service::VhService;

pub const SYNC_PROTOCOL_VERSION: u32 = 1;
pub const EXTRA_JSON_SYNC_KEY: &str = "sync_v1";
const KEYCHECK_PLAINTEXT: &[u8] = b"vh-sync-keycheck-v1";
const COMPACTION_SEGMENT_THRESHOLD: usize = 16;

// ============================================================================
// Public DTOs (1:1 camelCase parity with src/types.ts)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAudioBlobPolicy {
    #[default]
    TextAndContextOnly,
    Last30DaysAudio,
    FullAudioArchive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureSyncInput {
    pub workspace_id: String,
    pub enabled: bool,
    pub sync_folder: String,
    #[serde(default)]
    pub passphrase: Option<String>,
    #[serde(default)]
    pub include_private_notes: Option<bool>,
    #[serde(default)]
    pub audio_blob_policy: Option<SyncAudioBlobPolicy>,
    #[serde(default)]
    pub auto_watch: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPeerSummary {
    pub device_id: String,
    pub last_hlc_wall_ms: i64,
    pub segment_count: usize,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusSnapshot {
    pub configured: bool,
    pub enabled: bool,
    pub has_sync_key: bool,
    pub workspace_uuid: Option<String>,
    pub sync_folder: String,
    pub device_id: String,
    pub device_name: String,
    pub include_private_notes: bool,
    pub audio_blob_policy: SyncAudioBlobPolicy,
    pub auto_watch: bool,
    pub peers: Vec<SyncPeerSummary>,
    pub last_sync_at: Option<String>,
    pub last_pushed_ops: usize,
    pub last_pulled_ops: usize,
    pub local_blob_count: usize,
    pub remote_blob_count: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRunReport {
    pub pushed_ops: usize,
    pub pulled_ops: usize,
    pub merged_captures: usize,
    pub conflicts_resolved: usize,
    pub blobs_uploaded: usize,
    pub remote_blobs_available: usize,
    pub snapshot_written: bool,
    pub synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBlobFetchResult {
    pub capture_id: String,
    pub restored_media_path: String,
    pub bytes_restored: u64,
}

// ============================================================================
// Persisted Non-Secret Sync Config (app_settings.extra_json["sync_v1"])
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedWorkspaceSyncConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    sync_folder: String,
    #[serde(default)]
    workspace_uuid: Option<String>,
    #[serde(default)]
    include_private_notes: bool,
    #[serde(default)]
    audio_blob_policy: SyncAudioBlobPolicy,
    #[serde(default = "default_true")]
    auto_watch: bool,
    #[serde(default)]
    last_sync_at: Option<String>,
    #[serde(default)]
    last_pushed_ops: usize,
    #[serde(default)]
    last_pulled_ops: usize,
    #[serde(default)]
    last_error: Option<String>,
    #[serde(default)]
    last_hlc_wall_ms: i64,
    #[serde(default)]
    last_hlc_logical: u32,
    #[serde(default)]
    local_segment_seq: u64,
    /// Content hash index mapping `capture_id -> sha256_hex` (non-secret).
    #[serde(default)]
    media_blobs: BTreeMap<String, String>,
    /// Tracks SHA-256 hashes of already-pushed entity payloads to avoid duplicate writes.
    #[serde(default)]
    exported_hashes: BTreeMap<String, String>,
}

impl Default for PersistedWorkspaceSyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sync_folder: String::new(),
            workspace_uuid: None,
            include_private_notes: false,
            audio_blob_policy: SyncAudioBlobPolicy::TextAndContextOnly,
            auto_watch: true,
            last_sync_at: None,
            last_pushed_ops: 0,
            last_pulled_ops: 0,
            last_error: None,
            last_hlc_wall_ms: 0,
            last_hlc_logical: 0,
            local_segment_seq: 0,
            media_blobs: BTreeMap::new(),
            exported_hashes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedSyncRoot {
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    workspaces: BTreeMap<String, PersistedWorkspaceSyncConfig>,
}

fn default_true() -> bool {
    true
}

// ============================================================================
// Hybrid Logical Clock (HLC)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HlcTimestamp {
    pub wall_ms: i64,
    pub logical: u32,
    pub device_id: String,
}

impl HlcTimestamp {
    pub fn new(wall_ms: i64, logical: u32, device_id: impl Into<String>) -> Self {
        Self {
            wall_ms,
            logical,
            device_id: device_id.into(),
        }
    }

    pub fn tick(&self, physical_now_ms: i64) -> Self {
        if physical_now_ms > self.wall_ms {
            Self {
                wall_ms: physical_now_ms,
                logical: 0,
                device_id: self.device_id.clone(),
            }
        } else {
            Self {
                wall_ms: self.wall_ms,
                logical: self.logical.saturating_add(1),
                device_id: self.device_id.clone(),
            }
        }
    }

    pub fn receive(&self, remote: &HlcTimestamp, physical_now_ms: i64) -> Self {
        let max_wall = self.wall_ms.max(remote.wall_ms).max(physical_now_ms);
        let logical = if max_wall == self.wall_ms && max_wall == remote.wall_ms {
            self.logical.max(remote.logical).saturating_add(1)
        } else if max_wall == self.wall_ms {
            self.logical.saturating_add(1)
        } else if max_wall == remote.wall_ms {
            remote.logical.saturating_add(1)
        } else {
            0
        };
        Self {
            wall_ms: max_wall,
            logical,
            device_id: self.device_id.clone(),
        }
    }
}

impl Ord for HlcTimestamp {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.wall_ms
            .cmp(&other.wall_ms)
            .then_with(|| self.logical.cmp(&other.logical))
            .then_with(|| self.device_id.cmp(&other.device_id))
    }
}

impl PartialOrd for HlcTimestamp {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

// ============================================================================
// Cryptographic Primitives (Argon2id + XChaCha20-Poly1305)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            // Fast yet strong interactive desktop defaults (19 MiB, 2 iterations, 1 lane)
            m_cost_kib: 19_456,
            t_cost: 2,
            p_cost: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncManifest {
    pub protocol_version: u32,
    pub workspace_uuid: String,
    pub kdf_salt_b64: String,
    pub kdf_params: KdfParams,
    pub key_check_b64: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncryptedEnvelope {
    version: u32,
    nonce_b64: String,
    ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceCheckpoint {
    device_id: String,
    device_name: String,
    last_hlc_wall_ms: i64,
    last_hlc_logical: u32,
    segment_count: usize,
    updated_at: String,
}

pub fn sync_master_key_secret_name(workspace_id: &str) -> String {
    format!("vh.sync.{workspace_id}.master_key")
}

pub fn derive_sync_key(
    passphrase: &str,
    salt: &[u8],
    params: &KdfParams,
) -> VhResult<[u8; 32]> {
    if passphrase.trim().is_empty() {
        return Err(VhError::Validation("Sync passphrase cannot be empty".into()));
    }
    let argon_params = Params::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(32))
        .map_err(|e| VhError::Validation(format!("Invalid Argon2id parameters: {e}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| VhError::Provider(format!("Argon2id key derivation failed: {e}")))?;
    Ok(key)
}

pub fn encrypt_bytes_xchacha(
    key: &[u8; 32],
    aad: &[u8],
    plaintext: &[u8],
) -> VhResult<Vec<u8>> {
    let mut nonce_bytes = [0u8; 24];
    getrandom::fill(&mut nonce_bytes)
        .map_err(|e| VhError::Provider(format!("CSPRNG nonce generation failed: {e}")))?;
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|e| VhError::Provider(format!("Sync encryption failed: {e}")))?;
    let env = EncryptedEnvelope {
        version: SYNC_PROTOCOL_VERSION,
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
    };
    serde_json::to_vec(&env).map_err(VhError::from)
}

pub fn decrypt_bytes_xchacha(
    key: &[u8; 32],
    aad: &[u8],
    encoded: &[u8],
) -> VhResult<Vec<u8>> {
    let env: EncryptedEnvelope = serde_json::from_slice(encoded)
        .map_err(|e| VhError::Validation(format!("Corrupt sync envelope: {e}")))?;
    let nonce_vec = B64
        .decode(&env.nonce_b64)
        .map_err(|e| VhError::Validation(format!("Corrupt sync nonce: {e}")))?;
    if nonce_vec.len() != 24 {
        return Err(VhError::Validation("Invalid XChaCha20 nonce length".into()));
    }
    let ciphertext = B64
        .decode(&env.ciphertext_b64)
        .map_err(|e| VhError::Validation(format!("Corrupt sync ciphertext: {e}")))?;
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = XNonce::from_slice(&nonce_vec);
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: &ciphertext,
                aad,
            },
        )
        .map_err(|_| {
            VhError::Validation(
                "Sync decryption failed: wrong passphrase, tampered payload, or mismatched AAD"
                    .into(),
            )
        })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn write_file_atomic(target: &Path, bytes: &[u8]) -> VhResult<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sync-file");
    let tmp = target.with_file_name(format!(".{file_name}.{}.part", Uuid::new_v4()));
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, target)?;
    Ok(())
}

// ============================================================================
// CRDT Sync Operations
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCapturePayload {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub capture_kind: String,
    pub area: String,
    pub sub_area: Option<String>,
    pub folder: Option<String>,
    pub pinned: bool,
    pub media_type: String,
    pub media_storage_kind: String,
    pub source_label: String,
    pub asr_model: String,
    pub duration_ms: i64,
    pub waveform_peaks_b64: String,
    pub waveform_channels: i64,
    pub retention_override: Option<String>,
    pub meeting_notes_md: String,
    pub recorded_at: String,
    pub created_at: String,
    #[serde(default)]
    pub media_blob_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSpeakerPayload {
    pub id: String,
    pub capture_id: String,
    pub slot_id: String,
    pub name: String,
    pub is_self: bool,
    pub color_var: String,
    pub talk_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBlockBasePayload {
    pub id: String,
    pub capture_id: String,
    pub seq: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker_id: Option<String>,
    pub text: String,
    pub words_json: Option<String>,
    pub healed_history_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPolishOutputPayload {
    pub id: String,
    pub capture_id: String,
    pub profile_id: Option<String>,
    pub profile_name: String,
    pub version_num: i64,
    pub provider: String,
    pub model: String,
    pub tokens_used: i64,
    pub summary: String,
    pub content_md: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncTaskPayload {
    pub id: String,
    pub workspace_id: String,
    pub capture_id: String,
    pub source_ms: i64,
    pub text: String,
    pub owner: Option<String>,
    pub done: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPersonPayload {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub email: Option<String>,
    pub role_or_org: String,
    pub notes: String,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProjectPayload {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub description: String,
    pub status: String,
    pub rolling_brief: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCommitmentPayload {
    pub id: String,
    pub workspace_id: String,
    pub capture_id: Option<String>,
    pub project_id: Option<String>,
    pub person_id: Option<String>,
    pub direction: String,
    pub text: String,
    pub owner_name: String,
    pub evidence_quote: String,
    pub source_ms: i64,
    pub deadline_at: Option<String>,
    pub status: String,
    pub times_deferred: i64,
    pub confirmed: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncVocabPayload {
    pub id: String,
    pub workspace_id: String,
    pub wrong_variant: String,
    pub canonical_term: String,
    pub confidence: f64,
    pub status: String,
    pub capture_id: Option<String>,
    pub block_id: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub context_sentence: Option<String>,
    pub candidates_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSkillPayload {
    pub id: String,
    pub workspace_id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub skill_kind: String,
    pub status: String,
    pub pinned: bool,
    pub origin: String,
    pub project_id: Option<String>,
    pub area_filter: Option<String>,
    pub trigger_keywords_json: String,
    pub trigger_people_json: String,
    pub trigger_title_globs_json: String,
    pub glossary_rules_json: String,
    pub polish_instructions: String,
    pub summary_template_md: String,
    pub recap_template_json: String,
    pub preferred_profile_id: Option<String>,
    pub evidence_capture_ids_json: String,
    pub confidence: f64,
    pub usage_count: i64,
    pub thumbs_up: i64,
    pub thumbs_down: i64,
    pub post_edit_count: i64,
    pub last_applied_at: Option<String>,
    pub previous_revision_json: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SyncOp {
    UpsertCapture {
        hlc: HlcTimestamp,
        capture: SyncCapturePayload,
    },
    UpsertSpeaker {
        hlc: HlcTimestamp,
        speaker: SyncSpeakerPayload,
    },
    UpsertTranscriptBlockBase {
        hlc: HlcTimestamp,
        block: SyncBlockBasePayload,
    },
    UpdateTranscriptBlockText {
        hlc: HlcTimestamp,
        block_id: String,
        capture_id: String,
        text: String,
        words_json: Option<String>,
        healed_history_json: Option<String>,
    },
    UpsertEditorNote {
        hlc: HlcTimestamp,
        block_id: String,
        capture_id: String,
        text: String,
        updated_at: String,
    },
    UpsertPolishOutput {
        hlc: HlcTimestamp,
        output: SyncPolishOutputPayload,
    },
    UpsertTask {
        hlc: HlcTimestamp,
        task: SyncTaskPayload,
    },
    UpsertPerson {
        hlc: HlcTimestamp,
        person: SyncPersonPayload,
    },
    UpsertProject {
        hlc: HlcTimestamp,
        project: SyncProjectPayload,
    },
    UpsertCommitment {
        hlc: HlcTimestamp,
        commitment: SyncCommitmentPayload,
    },
    UpsertVocab {
        hlc: HlcTimestamp,
        vocab: SyncVocabPayload,
    },
    UpsertSkill {
        hlc: HlcTimestamp,
        skill: SyncSkillPayload,
    },
    OrSetAdd {
        hlc: HlcTimestamp,
        set_kind: String,
        item_key: String,
        dot_id: String,
        payload: serde_json::Value,
    },
    OrSetRemove {
        hlc: HlcTimestamp,
        set_kind: String,
        item_key: String,
        observed_dots: Vec<String>,
    },
    TombstoneEntity {
        hlc: HlcTimestamp,
        entity_kind: String,
        entity_id: String,
    },
    /// Strictly gated by `include_private_notes == true` on BOTH sender and receiver.
    UpsertPrivateNote {
        hlc: HlcTimestamp,
        capture_id: String,
        content_md: String,
        updated_at: String,
    },
}

impl SyncOp {
    pub fn hlc(&self) -> &HlcTimestamp {
        match self {
            Self::UpsertCapture { hlc, .. }
            | Self::UpsertSpeaker { hlc, .. }
            | Self::UpsertTranscriptBlockBase { hlc, .. }
            | Self::UpdateTranscriptBlockText { hlc, .. }
            | Self::UpsertEditorNote { hlc, .. }
            | Self::UpsertPolishOutput { hlc, .. }
            | Self::UpsertTask { hlc, .. }
            | Self::UpsertPerson { hlc, .. }
            | Self::UpsertProject { hlc, .. }
            | Self::UpsertCommitment { hlc, .. }
            | Self::UpsertVocab { hlc, .. }
            | Self::UpsertSkill { hlc, .. }
            | Self::OrSetAdd { hlc, .. }
            | Self::OrSetRemove { hlc, .. }
            | Self::TombstoneEntity { hlc, .. }
            | Self::UpsertPrivateNote { hlc, .. } => hlc,
        }
    }
}

// ============================================================================
// Sync Watcher Handle (notify)
// ============================================================================

pub struct SyncWatcherHandle {
    _watcher: RecommendedWatcher,
}

/// Watches a sync folder for incoming encrypted segments (`*.enc`) or `manifest.json`.
pub fn watch_sync_folder<F>(sync_folder: &Path, on_change: F) -> VhResult<SyncWatcherHandle>
where
    F: Fn() + Send + Sync + 'static,
{
    fs::create_dir_all(sync_folder)?;
    let cb = Arc::new(on_change);
    let mut watcher =
        notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(ev) = res {
                match ev.kind {
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        let relevant = ev.paths.iter().any(|p| {
                            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                            !name.starts_with('.')
                                && !name.ends_with(".part")
                                && (name.ends_with(".enc") || name == "manifest.json")
                        });
                        if relevant {
                            cb();
                        }
                    }
                    _ => {}
                }
            }
        })
        .map_err(|e| VhError::Provider(format!("Failed to start sync folder watcher: {e}")))?;
    watcher
        .watch(sync_folder, RecursiveMode::Recursive)
        .map_err(|e| VhError::Provider(format!("Failed to watch sync folder: {e}")))?;
    Ok(SyncWatcherHandle { _watcher: watcher })
}

// ============================================================================
// Helpers for Settings & Clock Storage
// ============================================================================

fn load_sync_root(conn: &Connection) -> VhResult<PersistedSyncRoot> {
    let raw: Option<String> = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let json_str = raw.unwrap_or_else(|| "{}".to_string());
    let root: serde_json::Value =
        serde_json::from_str(&json_str).unwrap_or_else(|_| serde_json::json!({}));
    let mut parsed: PersistedSyncRoot = root
        .get(EXTRA_JSON_SYNC_KEY)
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if parsed.device_id.trim().is_empty() {
        parsed.device_id = format!("dev-{}", &Uuid::new_v4().to_string()[..12]);
        parsed.device_name = default_device_name();
        save_sync_root(conn, &parsed)?;
    }
    if parsed.device_name.trim().is_empty() {
        parsed.device_name = default_device_name();
    }
    Ok(parsed)
}

fn save_sync_root(conn: &Connection, sync_root: &PersistedSyncRoot) -> VhResult<()> {
    let raw: String = conn
        .query_row("SELECT extra_json FROM app_settings WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap_or_else(|_| "{}".to_string());
    let mut root: serde_json::Value =
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}));
    if !root.is_object() {
        root = serde_json::json!({});
    }
    root[EXTRA_JSON_SYNC_KEY] = serde_json::to_value(sync_root)?;
    let encoded = serde_json::to_string(&root)?;
    conn.execute(
        "UPDATE app_settings SET extra_json = ?1 WHERE id = 1",
        params![encoded],
    )?;
    Ok(())
}

fn default_device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "Desktop".to_string());
    format!("Voice Harness ({host})")
}

fn load_manifest(folder: &Path) -> VhResult<Option<SyncManifest>> {
    let p = folder.join("manifest.json");
    if !p.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&p)?;
    let m: SyncManifest = serde_json::from_slice(&bytes)
        .map_err(|e| VhError::Validation(format!("Invalid sync manifest.json: {e}")))?;
    Ok(Some(m))
}

fn verify_key_against_manifest(key: &[u8; 32], manifest: &SyncManifest) -> VhResult<()> {
    let enc = B64
        .decode(&manifest.key_check_b64)
        .map_err(|_| VhError::Validation("Corrupt manifest keyCheck".into()))?;
    let aad = format!("manifest:{}", manifest.workspace_uuid);
    let plain = decrypt_bytes_xchacha(key, aad.as_bytes(), &enc)?;
    if plain != KEYCHECK_PLAINTEXT {
        return Err(VhError::Validation(
            "Passphrase does not match sync folder manifest".into(),
        ));
    }
    Ok(())
}

fn count_remote_blobs(folder: &Path) -> usize {
    let dir = folder.join("blobs");
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            !name.starts_with('.') && name.ends_with(".opus.enc")
        })
        .count()
}

fn collect_peers(folder: &Path) -> Vec<SyncPeerSummary> {
    let dir = folder.join("devices");
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut peers = Vec::new();
    for entry in entries.flatten() {
        let dev_id = entry.file_name().to_string_lossy().to_string();
        if dev_id.starts_with('.') {
            continue;
        }
        let ops_dir = folder.join("ops").join(&dev_id);
        let seg_count = fs::read_dir(ops_dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        !n.starts_with('.') && n.ends_with(".jsonl.enc")
                    })
                    .count()
            })
            .unwrap_or(0);
        let updated_at = fs::metadata(entry.path())
            .and_then(|m| m.modified())
            .map(|t| {
                let dt: DateTime<Utc> = t.into();
                dt.to_rfc3339_opts(SecondsFormat::Secs, true)
            })
            .unwrap_or_default();
        peers.push(SyncPeerSummary {
            device_id: dev_id,
            last_hlc_wall_ms: 0,
            segment_count: seg_count,
            last_seen_at: updated_at,
        });
    }
    peers.sort_by(|a, b| a.device_id.cmp(&b.device_id));
    peers
}

// ============================================================================
// CRDT Clock / Tombstone / Field Helpers
// ============================================================================

fn read_field_clock(
    conn: &Connection,
    entity_kind: &str,
    entity_id: &str,
    field_name: &str,
) -> VhResult<Option<HlcTimestamp>> {
    conn.query_row(
        "SELECT hlc_wall_ms, hlc_logical, device_id
         FROM sync_field_clocks
         WHERE entity_kind = ?1 AND entity_id = ?2 AND field_name = ?3",
        params![entity_kind, entity_id, field_name],
        |r| {
            Ok(HlcTimestamp {
                wall_ms: r.get(0)?,
                logical: r.get::<_, i64>(1)? as u32,
                device_id: r.get(2)?,
            })
        },
    )
    .optional()
    .map_err(VhError::from)
}

fn write_field_clock(
    conn: &Connection,
    entity_kind: &str,
    entity_id: &str,
    field_name: &str,
    hlc: &HlcTimestamp,
) -> VhResult<()> {
    conn.execute(
        "INSERT INTO sync_field_clocks (entity_kind, entity_id, field_name, hlc_wall_ms, hlc_logical, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(entity_kind, entity_id, field_name) DO UPDATE SET
             hlc_wall_ms = excluded.hlc_wall_ms,
             hlc_logical = excluded.hlc_logical,
             device_id = excluded.device_id",
        params![
            entity_kind,
            entity_id,
            field_name,
            hlc.wall_ms,
            hlc.logical as i64,
            hlc.device_id
        ],
    )?;
    Ok(())
}

fn read_tombstone(
    conn: &Connection,
    entity_kind: &str,
    entity_id: &str,
) -> VhResult<Option<HlcTimestamp>> {
    conn.query_row(
        "SELECT hlc_wall_ms, hlc_logical, device_id
         FROM sync_tombstones
         WHERE entity_kind = ?1 AND entity_id = ?2",
        params![entity_kind, entity_id],
        |r| {
            Ok(HlcTimestamp {
                wall_ms: r.get(0)?,
                logical: r.get::<_, i64>(1)? as u32,
                device_id: r.get(2)?,
            })
        },
    )
    .optional()
    .map_err(VhError::from)
}

fn should_apply_lww(
    conn: &Connection,
    entity_kind: &str,
    entity_id: &str,
    field_name: &str,
    incoming: &HlcTimestamp,
) -> VhResult<(bool, bool)> {
    if let Some(tomb) = read_tombstone(conn, entity_kind, entity_id)? {
        if tomb >= *incoming {
            return Ok((false, true));
        }
    }
    match read_field_clock(conn, entity_kind, entity_id, field_name)? {
        None => Ok((true, false)),
        Some(existing) if *incoming > existing => Ok((true, true)),
        Some(_) => Ok((false, true)),
    }
}

fn collect_segment_files(folder: &Path) -> Vec<(String, PathBuf, String)> {
    let ops_root = folder.join("ops");
    let Ok(dev_entries) = fs::read_dir(&ops_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in dev_entries.flatten() {
        let dev_id = dev.file_name().to_string_lossy().to_string();
        if dev_id.starts_with('.') || !dev.path().is_dir() {
            continue;
        }
        if let Ok(files) = fs::read_dir(dev.path()) {
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !name.ends_with(".jsonl.enc") {
                    continue;
                }
                let rel = format!("{dev_id}/{name}");
                out.push((rel, file.path(), dev_id.clone()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn is_within_last_30_days(recorded_at: &str, now: DateTime<Utc>) -> bool {
    let Ok(dt) = DateTime::parse_from_rfc3339(recorded_at) else {
        return false;
    };
    dt.with_timezone(&Utc) >= now - ChronoDuration::days(30)
}

// ============================================================================
// VhService Public Sync API
// ============================================================================

impl VhService {
    fn get_sync_master_key(&self, workspace_id: &str) -> VhResult<Option<[u8; 32]>> {
        let secret_name = sync_master_key_secret_name(workspace_id);
        let Some(encoded) = self.secret_store().get_secret(&secret_name)? else {
            return Ok(None);
        };
        let bytes = B64
            .decode(encoded.trim())
            .map_err(|_| VhError::Validation("Stored sync master key is corrupt".into()))?;
        if bytes.len() != 32 {
            return Err(VhError::Validation("Stored sync master key has invalid length".into()));
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        Ok(Some(key))
    }

    fn set_sync_master_key(&self, workspace_id: &str, key: &[u8; 32]) -> VhResult<()> {
        let secret_name = sync_master_key_secret_name(workspace_id);
        self.secret_store().set_secret(&secret_name, &B64.encode(key))
    }

    pub fn get_sync_status(&self, workspace_id: &str) -> VhResult<SyncStatusSnapshot> {
        let has_sync_key = self.get_sync_master_key(workspace_id)?.is_some();
        let conn = self.lock_conn()?;
        let root = load_sync_root(&conn)?;
        let ws_cfg = root
            .workspaces
            .get(workspace_id)
            .cloned()
            .unwrap_or_default();
        let folder = PathBuf::from(&ws_cfg.sync_folder);
        let has_folder = !ws_cfg.sync_folder.trim().is_empty();
        let (remote_blob_count, peers) = if has_folder && folder.exists() {
            (count_remote_blobs(&folder), collect_peers(&folder))
        } else {
            (0, Vec::new())
        };
        Ok(SyncStatusSnapshot {
            configured: ws_cfg.workspace_uuid.is_some() && has_folder,
            enabled: ws_cfg.enabled,
            has_sync_key,
            workspace_uuid: ws_cfg.workspace_uuid,
            sync_folder: ws_cfg.sync_folder,
            device_id: root.device_id,
            device_name: root.device_name,
            include_private_notes: ws_cfg.include_private_notes,
            audio_blob_policy: ws_cfg.audio_blob_policy,
            auto_watch: ws_cfg.auto_watch,
            peers,
            last_sync_at: ws_cfg.last_sync_at,
            last_pushed_ops: ws_cfg.last_pushed_ops,
            last_pulled_ops: ws_cfg.last_pulled_ops,
            local_blob_count: ws_cfg.media_blobs.len(),
            remote_blob_count,
            last_error: ws_cfg.last_error,
        })
    }

    pub fn configure_sync(&self, input: ConfigureSyncInput) -> VhResult<SyncStatusSnapshot> {
        let folder_trimmed = input.sync_folder.trim();
        if folder_trimmed.is_empty() && input.enabled {
            return Err(VhError::Validation(
                "Sync folder path is required when enabling sync".into(),
            ));
        }
        let folder_path = PathBuf::from(folder_trimmed);
        let mut ws_uuid: Option<String> = None;

        if !folder_trimmed.is_empty() {
            fs::create_dir_all(&folder_path)?;
            for sub in ["ops", "snapshots", "devices", "blobs"] {
                fs::create_dir_all(folder_path.join(sub))?;
            }

            let manifest_opt = load_manifest(&folder_path)?;
            let pass_opt = input
                .passphrase
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            match (manifest_opt, pass_opt) {
                (Some(manifest), Some(pass)) => {
                    let salt = B64
                        .decode(&manifest.kdf_salt_b64)
                        .map_err(|_| VhError::Validation("Invalid manifest salt".into()))?;
                    let key = derive_sync_key(pass, &salt, &manifest.kdf_params)?;
                    verify_key_against_manifest(&key, &manifest)?;
                    self.set_sync_master_key(&input.workspace_id, &key)?;
                    ws_uuid = Some(manifest.workspace_uuid);
                }
                (Some(manifest), None) => {
                    if let Some(existing_key) = self.get_sync_master_key(&input.workspace_id)? {
                        verify_key_against_manifest(&existing_key, &manifest)?;
                    } else if input.enabled {
                        return Err(VhError::Validation(
                            "Passphrase required to unlock existing sync folder".into(),
                        ));
                    }
                    ws_uuid = Some(manifest.workspace_uuid);
                }
                (None, Some(pass)) => {
                    let new_uuid = format!("ws-sync-{}", Uuid::new_v4());
                    let mut salt = [0u8; 16];
                    getrandom::fill(&mut salt)
                        .map_err(|e| VhError::Provider(format!("Salt generation failed: {e}")))?;
                    let params = KdfParams::default();
                    let key = derive_sync_key(pass, &salt, &params)?;
                    let aad = format!("manifest:{new_uuid}");
                    let key_check = encrypt_bytes_xchacha(&key, aad.as_bytes(), KEYCHECK_PLAINTEXT)?;
                    let manifest = SyncManifest {
                        protocol_version: SYNC_PROTOCOL_VERSION,
                        workspace_uuid: new_uuid.clone(),
                        kdf_salt_b64: B64.encode(salt),
                        kdf_params: params,
                        key_check_b64: B64.encode(key_check),
                        created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
                    };
                    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
                    write_file_atomic(&folder_path.join("manifest.json"), &manifest_bytes)?;
                    self.set_sync_master_key(&input.workspace_id, &key)?;
                    ws_uuid = Some(new_uuid);
                }
                (None, None) => {
                    if input.enabled {
                        return Err(VhError::Validation(
                            "Provide a passphrase to initialize encrypted sync folder".into(),
                        ));
                    }
                }
            }
        }

        {
            let conn = self.lock_conn()?;
            let mut root = load_sync_root(&conn)?;
            let entry = root
                .workspaces
                .entry(input.workspace_id.clone())
                .or_default();
            let folder_changed = entry.sync_folder != folder_trimmed;
            entry.enabled = input.enabled;
            entry.sync_folder = folder_trimmed.to_string();
            if let Some(u) = ws_uuid {
                entry.workspace_uuid = Some(u);
            }
            if let Some(p) = input.include_private_notes {
                entry.include_private_notes = p;
            }
            if let Some(pol) = input.audio_blob_policy {
                entry.audio_blob_policy = pol;
            }
            if let Some(w) = input.auto_watch {
                entry.auto_watch = w;
            }
            if folder_changed {
                entry.exported_hashes.clear();
            }
            entry.last_error = None;
            save_sync_root(&conn, &root)?;
        }

        self.get_sync_status(&input.workspace_id)
    }

    pub fn clear_sync_key(&self, workspace_id: &str) -> VhResult<SyncStatusSnapshot> {
        let secret_name = sync_master_key_secret_name(workspace_id);
        self.secret_store().delete_secret(&secret_name)?;
        {
            let conn = self.lock_conn()?;
            let mut root = load_sync_root(&conn)?;
            if let Some(entry) = root.workspaces.get_mut(workspace_id) {
                entry.enabled = false;
                entry.last_error = None;
            }
            save_sync_root(&conn, &root)?;
        }
        self.get_sync_status(workspace_id)
    }

    /// Runs a full push + pull encrypted CRDT synchronization pass for `workspace_id`.
    pub fn run_sync_now(&self, workspace_id: &str) -> VhResult<SyncRunReport> {
        let now = Utc::now();
        let now_ms = now.timestamp_millis();
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);

        let key = self
            .get_sync_master_key(workspace_id)?
            .ok_or_else(|| {
                VhError::Validation("Sync passphrase key is not unlocked on this device".into())
            })?;

        let (device_id, device_name, mut ws_cfg) = {
            let conn = self.lock_conn()?;
            let root = load_sync_root(&conn)?;
            let cfg = root
                .workspaces
                .get(workspace_id)
                .cloned()
                .ok_or_else(|| VhError::Validation("Sync is not configured for this workspace".into()))?;
            (root.device_id, root.device_name, cfg)
        };

        let folder = PathBuf::from(&ws_cfg.sync_folder);
        if ws_cfg.sync_folder.trim().is_empty() || !folder.exists() {
            return Err(VhError::Validation("Configured sync folder does not exist".into()));
        }
        let manifest = load_manifest(&folder)?.ok_or_else(|| {
            VhError::Validation("Sync folder is missing manifest.json".into())
        })?;
        verify_key_against_manifest(&key, &manifest)?;

        let mut hlc = HlcTimestamp::new(ws_cfg.last_hlc_wall_ms, ws_cfg.last_hlc_logical, &device_id);
        let mut pulled_ops = 0usize;
        let mut merged_captures: HashSet<String> = HashSet::new();
        let mut conflicts_resolved = 0usize;

        // 1. Upload opt-in encrypted Opus blobs BEFORE collecting local capture payloads
        let mut blobs_uploaded = 0usize;
        if ws_cfg.audio_blob_policy != SyncAudioBlobPolicy::TextAndContextOnly {
            let media_candidates: Vec<(String, String, String)> = {
                let conn = self.lock_conn()?;
                let mut stmt = conn.prepare(
                    "SELECT id, media_path, recorded_at FROM captures
                     WHERE workspace_id = ?1 AND media_storage_kind = 'managed' AND media_path IS NOT NULL",
                )?;
                let rows = stmt.query_map(params![workspace_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?;
                rows.collect::<Result<Vec<_>, _>>()?
            };

            for (cap_id, media_path_str, recorded_at) in media_candidates {
                if ws_cfg.audio_blob_policy == SyncAudioBlobPolicy::Last30DaysAudio
                    && !is_within_last_30_days(&recorded_at, now)
                {
                    continue;
                }
                let p = Path::new(&media_path_str);
                if !p.exists() {
                    continue;
                }
                let raw_audio = fs::read(p)?;
                let hash = sha256_hex(&raw_audio);
                let blob_path = folder.join("blobs").join(format!("{hash}.opus.enc"));
                if !blob_path.exists() {
                    let aad = format!("blob:{hash}");
                    let enc = encrypt_bytes_xchacha(&key, aad.as_bytes(), &raw_audio)?;
                    write_file_atomic(&blob_path, &enc)?;
                    blobs_uploaded += 1;
                }
                ws_cfg.media_blobs.insert(cap_id, hash);
            }
        }

        // 2. Collect genuinely dirty local delta ops BEFORE pulling remote segments,
        // and persist their HLC clocks so local offline edits are protected during LWW compare.
        let mut pending_ops: Vec<SyncOp> = Vec::new();
        {
            let conn = self.lock_conn()?;
            collect_local_ops(
                &conn,
                workspace_id,
                &mut hlc,
                now_ms,
                ws_cfg.include_private_notes,
                &ws_cfg.media_blobs,
                &mut ws_cfg.exported_hashes,
                &mut pending_ops,
                true,
            )?;
            record_local_op_clocks(&conn, &pending_ops)?;
        }

        // 3. PULL unseen remote segments in a single SQLite transaction
        let segments = collect_segment_files(&folder);
        {
            let mut conn = self.lock_conn()?;
            let mut already_applied: HashSet<String> = HashSet::new();
            {
                let mut stmt = conn.prepare(
                    "SELECT segment_name FROM sync_applied_segments WHERE workspace_id = ?1",
                )?;
                let rows = stmt.query_map(params![workspace_id], |r| r.get::<_, String>(0))?;
                for row in rows {
                    already_applied.insert(row?);
                }
            }

            let tx = conn.transaction()?;
            let mut touched_caps: HashSet<String> = HashSet::new();

            for (seg_name, seg_path, seg_dev_id) in &segments {
                if seg_dev_id == &device_id || already_applied.contains(seg_name) {
                    continue;
                }
                let raw = fs::read(seg_path)?;
                let aad = format!("ops:{}:{}", manifest.workspace_uuid, seg_name);
                let plain = decrypt_bytes_xchacha(&key, aad.as_bytes(), &raw)?;
                let text = String::from_utf8(plain)
                    .map_err(|_| VhError::Validation("Decrypted sync segment is not UTF-8".into()))?;

                let mut seg_max_wall = 0i64;
                let mut seg_op_count = 0usize;
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let op: SyncOp = serde_json::from_str(trimmed).map_err(|e| {
                        VhError::Validation(format!("Invalid sync op in {seg_name}: {e}"))
                    })?;
                    seg_max_wall = seg_max_wall.max(op.hlc().wall_ms);
                    hlc = hlc.receive(op.hlc(), now_ms);
                    let (applied, conflict, cap_opt) = apply_sync_op(
                        &tx,
                        workspace_id,
                        &op,
                        ws_cfg.include_private_notes,
                        &mut ws_cfg.media_blobs,
                    )?;
                    if conflict {
                        conflicts_resolved += 1;
                    }
                    if applied {
                        pulled_ops += 1;
                    }
                    if let Some(cid) = cap_opt {
                        touched_caps.insert(cid.clone());
                        merged_captures.insert(cid);
                    }
                    seg_op_count += 1;
                }

                tx.execute(
                    "INSERT OR REPLACE INTO sync_applied_segments
                        (workspace_id, segment_name, device_id, max_hlc_wall_ms, op_count, applied_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        workspace_id,
                        seg_name,
                        seg_dev_id,
                        seg_max_wall,
                        seg_op_count as i64,
                        now_iso
                    ],
                )?;
            }

            for cid in &touched_caps {
                let _ = rebuild_capture_fts(&tx, cid);
            }
            tx.commit()?;

            // 4. Refresh exported_hashes from post-pull DB so pulled remote state is never echoed back
            refresh_exported_hashes_from_db(
                &conn,
                workspace_id,
                ws_cfg.include_private_notes,
                &ws_cfg.media_blobs,
                &mut ws_cfg.exported_hashes,
            )?;
        }

        // 5. Write pending local ops segment
        let pushed_ops = pending_ops.len();
        if !pending_ops.is_empty() {
            ws_cfg.local_segment_seq = ws_cfg.local_segment_seq.saturating_add(1);
            let seg_file = format!(
                "ops-{}-{:06}.jsonl.enc",
                now_ms.max(0),
                ws_cfg.local_segment_seq
            );
            let rel_name = format!("{device_id}/{seg_file}");
            let mut buf = String::new();
            for op in &pending_ops {
                buf.push_str(&serde_json::to_string(op)?);
                buf.push('\n');
            }
            let aad = format!("ops:{}:{}", manifest.workspace_uuid, rel_name);
            let enc = encrypt_bytes_xchacha(&key, aad.as_bytes(), buf.as_bytes())?;
            write_file_atomic(&folder.join("ops").join(&device_id).join(&seg_file), &enc)?;

            let conn = self.lock_conn()?;
            conn.execute(
                "INSERT OR REPLACE INTO sync_applied_segments
                    (workspace_id, segment_name, device_id, max_hlc_wall_ms, op_count, applied_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    workspace_id,
                    rel_name,
                    device_id,
                    hlc.wall_ms,
                    pushed_ops as i64,
                    now_iso
                ],
            )?;
        }

        // 4. Periodic compacted snapshot & device checkpoint
        let total_segments = collect_segment_files(&folder).len();
        let mut snapshot_written = false;
        if pushed_ops > 0 && total_segments >= COMPACTION_SEGMENT_THRESHOLD && total_segments % COMPACTION_SEGMENT_THRESHOLD == 0 {
            let snap_name = format!("state-{}.json.enc", now_ms.max(0));
            let aad = format!("snapshot:{}:{}", manifest.workspace_uuid, snap_name);
            let snap_payload = serde_json::to_vec(&serde_json::json!({
                "workspaceUuid": manifest.workspace_uuid,
                "hlcWallMs": hlc.wall_ms,
                "segmentCount": total_segments,
                "createdAt": now_iso,
            }))?;
            let enc = encrypt_bytes_xchacha(&key, aad.as_bytes(), &snap_payload)?;
            write_file_atomic(&folder.join("snapshots").join(&snap_name), &enc)?;
            snapshot_written = true;
        }

        let checkpoint = DeviceCheckpoint {
            device_id: device_id.clone(),
            device_name,
            last_hlc_wall_ms: hlc.wall_ms,
            last_hlc_logical: hlc.logical,
            segment_count: ws_cfg.local_segment_seq as usize,
            updated_at: now_iso.clone(),
        };
        let cp_aad = format!("checkpoint:{}:{}", manifest.workspace_uuid, device_id);
        let cp_enc = encrypt_bytes_xchacha(
            &key,
            cp_aad.as_bytes(),
            &serde_json::to_vec(&checkpoint)?,
        )?;
        write_file_atomic(
            &folder
                .join("devices")
                .join(&device_id)
                .join("checkpoint.json.enc"),
            &cp_enc,
        )?;

        ws_cfg.last_hlc_wall_ms = hlc.wall_ms;
        ws_cfg.last_hlc_logical = hlc.logical;
        ws_cfg.last_sync_at = Some(now_iso.clone());
        ws_cfg.last_pushed_ops = pushed_ops;
        ws_cfg.last_pulled_ops = pulled_ops;
        ws_cfg.last_error = None;
        {
            let conn = self.lock_conn()?;
            let mut root = load_sync_root(&conn)?;
            root.workspaces.insert(workspace_id.to_string(), ws_cfg);
            save_sync_root(&conn, &root)?;
        }

        let remote_blobs_available = count_remote_blobs(&folder);
        Ok(SyncRunReport {
            pushed_ops,
            pulled_ops,
            merged_captures: merged_captures.len(),
            conflicts_resolved,
            blobs_uploaded,
            remote_blobs_available,
            snapshot_written,
            synced_at: now_iso,
        })
    }

    /// Decrypts and restores an opt-in synced `.opus` blob onto disk for `capture_id`.
    pub fn fetch_synced_audio_blob(&self, capture_id: &str) -> VhResult<SyncBlobFetchResult> {
        let (workspace_id, sync_folder, blob_hash) = {
            let conn = self.lock_conn()?;
            let ws_id: String = conn.query_row(
                "SELECT workspace_id FROM captures WHERE id = ?1",
                params![capture_id],
                |r| r.get(0),
            )?;
            let root = load_sync_root(&conn)?;
            let cfg = root
                .workspaces
                .get(&ws_id)
                .ok_or_else(|| VhError::Validation("Sync is not configured for this workspace".into()))?;
            let hash = cfg.media_blobs.get(capture_id).cloned().ok_or_else(|| {
                VhError::NotFound(format!("No synced audio blob registered for capture '{capture_id}'"))
            })?;
            (ws_id, cfg.sync_folder.clone(), hash)
        };

        let key = self
            .get_sync_master_key(&workspace_id)?
            .ok_or_else(|| VhError::Validation("Sync passphrase key is locked".into()))?;
        let blob_path = PathBuf::from(&sync_folder)
            .join("blobs")
            .join(format!("{blob_hash}.opus.enc"));
        if !blob_path.exists() {
            return Err(VhError::NotFound(format!(
                "Encrypted audio blob '{blob_hash}.opus.enc' not found in sync folder"
            )));
        }

        let enc = fs::read(&blob_path)?;
        let aad = format!("blob:{blob_hash}");
        let plain = decrypt_bytes_xchacha(&key, aad.as_bytes(), &enc)?;
        let actual_hash = sha256_hex(&plain);
        if actual_hash != blob_hash {
            return Err(VhError::Validation(
                "Synced audio blob SHA-256 verification failed".into(),
            ));
        }

        let target = self.media_dir().join(format!("{capture_id}.opus"));
        write_file_atomic(&target, &plain)?;
        let target_str = target.to_string_lossy().to_string();
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE captures SET media_storage_kind = 'managed', media_path = ?1 WHERE id = ?2",
            params![target_str, capture_id],
        )?;

        Ok(SyncBlobFetchResult {
            capture_id: capture_id.to_string(),
            restored_media_path: target_str,
            bytes_restored: plain.len() as u64,
        })
    }

    /// Starts a background `notify` watcher on the workspace's configured sync folder.
    pub fn watch_workspace_sync_folder<F>(
        &self,
        workspace_id: &str,
        on_change: F,
    ) -> VhResult<Option<SyncWatcherHandle>>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let status = self.get_sync_status(workspace_id)?;
        if !status.enabled || !status.auto_watch || status.sync_folder.trim().is_empty() {
            return Ok(None);
        }
        let handle = watch_sync_folder(Path::new(&status.sync_folder), on_change)?;
        Ok(Some(handle))
    }

    /// Convenience helper used by background sync watcher loops to debounce bursts.
    pub fn sync_debounce_interval() -> Duration {
        Duration::from_millis(600)
    }
}

// ============================================================================
// Export Local State -> SyncOp List (Content-Hashed Delta)
// ============================================================================

fn maybe_emit<T: Serialize>(
    key: String,
    payload: &T,
    exported_hashes: &mut BTreeMap<String, String>,
    make_op: impl FnOnce() -> SyncOp,
    out: &mut Vec<SyncOp>,
) -> VhResult<()> {
    let digest = sha256_hex(&serde_json::to_vec(payload)?);
    if exported_hashes.get(&key).map(String::as_str) == Some(digest.as_str()) {
        return Ok(());
    }
    exported_hashes.insert(key, digest);
    out.push(make_op());
    Ok(())
}

fn record_local_op_clocks(conn: &Connection, ops: &[SyncOp]) -> VhResult<()> {
    for op in ops {
        match op {
            SyncOp::UpsertProject { hlc, project } => {
                write_field_clock(conn, "project", &project.id, "*", hlc)?;
            }
            SyncOp::UpsertPerson { hlc, person } => {
                write_field_clock(conn, "person", &person.id, "*", hlc)?;
            }
            SyncOp::UpsertCapture { hlc, capture } => {
                write_field_clock(conn, "capture", &capture.id, "*", hlc)?;
            }
            SyncOp::UpsertSpeaker { hlc, speaker } => {
                write_field_clock(conn, "speaker", &speaker.id, "*", hlc)?;
            }
            SyncOp::UpdateTranscriptBlockText { hlc, block_id, .. } => {
                write_field_clock(conn, "block", block_id, "text", hlc)?;
            }
            SyncOp::UpsertEditorNote { hlc, block_id, .. } => {
                write_field_clock(conn, "editor_note", block_id, "*", hlc)?;
            }
            SyncOp::UpsertTask { hlc, task } => {
                write_field_clock(conn, "task", &task.id, "*", hlc)?;
            }
            SyncOp::UpsertCommitment { hlc, commitment } => {
                write_field_clock(conn, "commitment", &commitment.id, "*", hlc)?;
            }
            SyncOp::UpsertVocab { hlc, vocab } => {
                write_field_clock(conn, "vocab", &vocab.id, "*", hlc)?;
            }
            SyncOp::UpsertSkill { hlc, skill } => {
                write_field_clock(conn, "skill", &skill.id, "*", hlc)?;
            }
            SyncOp::UpsertPrivateNote {
                hlc, capture_id, ..
            } => {
                write_field_clock(conn, "private_note", capture_id, "*", hlc)?;
            }
            SyncOp::OrSetAdd {
                hlc,
                set_kind,
                item_key,
                dot_id,
                ..
            } => {
                conn.execute(
                    "INSERT OR IGNORE INTO sync_orset_dots
                        (set_kind, item_key, dot_id, hlc_wall_ms, hlc_logical, device_id, removed)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                    params![
                        set_kind,
                        item_key,
                        dot_id,
                        hlc.wall_ms,
                        hlc.logical as i64,
                        hlc.device_id
                    ],
                )?;
            }
            SyncOp::OrSetRemove {
                set_kind,
                item_key,
                observed_dots,
                ..
            } => {
                for dot in observed_dots {
                    conn.execute(
                        "UPDATE sync_orset_dots SET removed = 1
                         WHERE set_kind = ?1 AND item_key = ?2 AND dot_id = ?3",
                        params![set_kind, item_key, dot],
                    )?;
                }
            }
            SyncOp::TombstoneEntity {
                hlc,
                entity_kind,
                entity_id,
            } => {
                conn.execute(
                    "INSERT INTO sync_tombstones (entity_kind, entity_id, hlc_wall_ms, hlc_logical, device_id)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(entity_kind, entity_id) DO UPDATE SET
                         hlc_wall_ms = excluded.hlc_wall_ms,
                         hlc_logical = excluded.hlc_logical,
                         device_id = excluded.device_id",
                    params![entity_kind, entity_id, hlc.wall_ms, hlc.logical as i64, hlc.device_id],
                )?;
            }
            SyncOp::UpsertTranscriptBlockBase { .. } | SyncOp::UpsertPolishOutput { .. } => {}
        }
    }
    Ok(())
}

fn refresh_exported_hashes_from_db(
    conn: &Connection,
    workspace_id: &str,
    include_private_notes: bool,
    media_blobs: &BTreeMap<String, String>,
    exported_hashes: &mut BTreeMap<String, String>,
) -> VhResult<()> {
    let mut dummy_hlc = HlcTimestamp::new(0, 0, "local-refresh");
    let mut dummy_ops = Vec::new();
    collect_local_ops(
        conn,
        workspace_id,
        &mut dummy_hlc,
        0,
        include_private_notes,
        media_blobs,
        exported_hashes,
        &mut dummy_ops,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn collect_local_ops(
    conn: &Connection,
    workspace_id: &str,
    hlc: &mut HlcTimestamp,
    now_ms: i64,
    include_private_notes: bool,
    media_blobs: &BTreeMap<String, String>,
    exported_hashes: &mut BTreeMap<String, String>,
    out: &mut Vec<SyncOp>,
    emit_ops: bool,
) -> VhResult<()> {
    // 1. Projects
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, description, status, rolling_brief, created_at, updated_at
             FROM projects WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncProjectPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                description: r.get(3)?,
                status: r.get(4)?,
                rolling_brief: r.get(5)?,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?;
        for row in rows {
            let p = row?;
            let id = p.id.clone();
            let p_clone = p.clone();
            maybe_emit(
                format!("project:{id}"),
                &p,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertProject {
                        hlc: hlc.clone(),
                        project: p_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 2. Persons
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at, created_at
             FROM persons WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncPersonPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                email: r.get(3)?,
                role_or_org: r.get(4)?,
                notes: r.get(5)?,
                first_seen_at: r.get(6)?,
                last_seen_at: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?;
        for row in rows {
            let p = row?;
            let id = p.id.clone();
            let p_clone = p.clone();
            maybe_emit(
                format!("person:{id}"),
                &p,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertPerson {
                        hlc: hlc.clone(),
                        person: p_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 3. Captures
    let mut capture_ids = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                    media_type, media_storage_kind, source_label, asr_model, duration_ms,
                    waveform_peaks_20hz, waveform_channels, retention_override, meeting_notes_md,
                    recorded_at, created_at
             FROM captures WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            let peaks: Vec<u8> = r.get(13)?;
            let id: String = r.get(0)?;
            Ok(SyncCapturePayload {
                media_blob_sha256: media_blobs.get(&id).cloned(),
                id,
                workspace_id: r.get(1)?,
                title: r.get(2)?,
                capture_kind: r.get(3)?,
                area: r.get(4)?,
                sub_area: r.get(5)?,
                folder: r.get(6)?,
                pinned: r.get::<_, i64>(7)? != 0,
                media_type: r.get(8)?,
                media_storage_kind: r.get(9)?,
                source_label: r.get(10)?,
                asr_model: r.get(11)?,
                duration_ms: r.get(12)?,
                waveform_peaks_b64: B64.encode(peaks),
                waveform_channels: r.get(14)?,
                retention_override: r.get(15)?,
                meeting_notes_md: r.get(16)?,
                recorded_at: r.get(17)?,
                created_at: r.get(18)?,
            })
        })?;
        for row in rows {
            let c = row?;
            capture_ids.push(c.id.clone());
            let id = c.id.clone();
            let c_clone = c.clone();
            maybe_emit(
                format!("capture:{id}"),
                &c,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertCapture {
                        hlc: hlc.clone(),
                        capture: c_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 4. Speakers
    {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.capture_id, s.slot_id, s.name, s.is_self, s.color_var, s.talk_ms
             FROM speakers s JOIN captures c ON c.id = s.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncSpeakerPayload {
                id: r.get(0)?,
                capture_id: r.get(1)?,
                slot_id: r.get(2)?,
                name: r.get(3)?,
                is_self: r.get::<_, i64>(4)? != 0,
                color_var: r.get(5)?,
                talk_ms: r.get(6)?,
            })
        })?;
        for row in rows {
            let s = row?;
            let id = s.id.clone();
            let s_clone = s.clone();
            maybe_emit(
                format!("speaker:{id}"),
                &s,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertSpeaker {
                        hlc: hlc.clone(),
                        speaker: s_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 5. Transcript Blocks (immutable base + LWW text revision)
    {
        let mut stmt = conn.prepare(
            "SELECT tb.id, tb.capture_id, tb.seq, tb.start_ms, tb.end_ms, tb.speaker_id,
                    tb.text, tb.words_json, tb.healed_history_json
             FROM transcript_blocks tb JOIN captures c ON c.id = tb.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncBlockBasePayload {
                id: r.get(0)?,
                capture_id: r.get(1)?,
                seq: r.get(2)?,
                start_ms: r.get(3)?,
                end_ms: r.get(4)?,
                speaker_id: r.get(5)?,
                text: r.get(6)?,
                words_json: r.get(7)?,
                healed_history_json: r.get(8)?,
            })
        })?;
        for row in rows {
            let b = row?;
            let base_key = format!("block_base:{}", b.id);
            if !exported_hashes.contains_key(&base_key) {
                exported_hashes.insert(base_key, "1".to_string());
                *hlc = hlc.tick(now_ms);
                out.push(SyncOp::UpsertTranscriptBlockBase {
                    hlc: hlc.clone(),
                    block: b.clone(),
                });
            }
            let rev_payload = serde_json::json!({
                "text": b.text,
                "wordsJson": b.words_json,
                "healedHistoryJson": b.healed_history_json,
            });
            let rev_key = format!("block_rev:{}", b.id);
            let rev_digest = sha256_hex(&serde_json::to_vec(&rev_payload)?);
            if exported_hashes.get(&rev_key).map(String::as_str) != Some(rev_digest.as_str()) {
                exported_hashes.insert(rev_key, rev_digest);
                *hlc = hlc.tick(now_ms);
                out.push(SyncOp::UpdateTranscriptBlockText {
                    hlc: hlc.clone(),
                    block_id: b.id,
                    capture_id: b.capture_id,
                    text: b.text,
                    words_json: b.words_json,
                    healed_history_json: b.healed_history_json,
                });
            }
        }
    }

    // 6. Editor Notes
    {
        let mut stmt = conn.prepare(
            "SELECT en.block_id, en.capture_id, en.text, en.updated_at
             FROM editor_notes en JOIN captures c ON c.id = en.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (block_id, capture_id, text, updated_at) = row?;
            let payload = serde_json::json!({ "text": text, "updatedAt": updated_at });
            maybe_emit(
                format!("editor_note:{block_id}"),
                &payload,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertEditorNote {
                        hlc: hlc.clone(),
                        block_id,
                        capture_id,
                        text,
                        updated_at,
                    }
                },
                out,
            )?;
        }
    }

    // 7. Polish Outputs
    {
        let mut stmt = conn.prepare(
            "SELECT po.id, po.capture_id, po.profile_id, po.profile_name, po.version_num,
                    po.provider, po.model, po.tokens_used, po.summary, po.content_md, po.created_at
             FROM polish_outputs po JOIN captures c ON c.id = po.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncPolishOutputPayload {
                id: r.get(0)?,
                capture_id: r.get(1)?,
                profile_id: r.get(2)?,
                profile_name: r.get(3)?,
                version_num: r.get(4)?,
                provider: r.get(5)?,
                model: r.get(6)?,
                tokens_used: r.get(7)?,
                summary: r.get(8)?,
                content_md: r.get(9)?,
                created_at: r.get(10)?,
            })
        })?;
        for row in rows {
            let po = row?;
            let id = po.id.clone();
            let po_clone = po.clone();
            maybe_emit(
                format!("polish:{id}"),
                &po,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertPolishOutput {
                        hlc: hlc.clone(),
                        output: po_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 8. Tasks
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, capture_id, source_ms, text, owner, done, created_at
             FROM tasks WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncTaskPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                capture_id: r.get(2)?,
                source_ms: r.get(3)?,
                text: r.get(4)?,
                owner: r.get(5)?,
                done: r.get::<_, i64>(6)? != 0,
                created_at: r.get(7)?,
            })
        })?;
        for row in rows {
            let t = row?;
            let id = t.id.clone();
            let t_clone = t.clone();
            maybe_emit(
                format!("task:{id}"),
                &t,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertTask {
                        hlc: hlc.clone(),
                        task: t_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 9. Commitments
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, capture_id, project_id, person_id, direction, text,
                    owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred,
                    confirmed, created_at, updated_at
             FROM commitments WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncCommitmentPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                capture_id: r.get(2)?,
                project_id: r.get(3)?,
                person_id: r.get(4)?,
                direction: r.get(5)?,
                text: r.get(6)?,
                owner_name: r.get(7)?,
                evidence_quote: r.get(8)?,
                source_ms: r.get(9)?,
                deadline_at: r.get(10)?,
                status: r.get(11)?,
                times_deferred: r.get(12)?,
                confirmed: r.get::<_, i64>(13)? != 0,
                created_at: r.get(14)?,
                updated_at: r.get(15)?,
            })
        })?;
        for row in rows {
            let cm = row?;
            let id = cm.id.clone();
            let cm_clone = cm.clone();
            maybe_emit(
                format!("commitment:{id}"),
                &cm,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertCommitment {
                        hlc: hlc.clone(),
                        commitment: cm_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 10. OR-Set: Capture Tags, Project Links, Person Links
    {
        let mut stmt = conn.prepare(
            "SELECT ct.capture_id, t.name
             FROM capture_tags ct JOIN tags t ON t.id = ct.tag_id
             WHERE t.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (cap_id, tag) = row?;
            let item_key = format!("{cap_id}:{tag}");
            let h_key = format!("orset_tag:{item_key}");
            if !exported_hashes.contains_key(&h_key) {
                *hlc = hlc.tick(now_ms);
                let dot_id = format!("{}-{}-{}", hlc.wall_ms, hlc.logical, hlc.device_id);
                exported_hashes.insert(h_key, dot_id.clone());
                out.push(SyncOp::OrSetAdd {
                    hlc: hlc.clone(),
                    set_kind: "capture_tag".to_string(),
                    item_key,
                    dot_id,
                    payload: serde_json::json!({ "captureId": cap_id, "tag": tag }),
                });
            }
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT cp.capture_id, cp.project_id
             FROM capture_projects cp JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (cap_id, proj_id) = row?;
            let item_key = format!("{cap_id}:{proj_id}");
            let h_key = format!("orset_proj:{item_key}");
            if !exported_hashes.contains_key(&h_key) {
                *hlc = hlc.tick(now_ms);
                let dot_id = format!("{}-{}-{}", hlc.wall_ms, hlc.logical, hlc.device_id);
                exported_hashes.insert(h_key, dot_id.clone());
                out.push(SyncOp::OrSetAdd {
                    hlc: hlc.clone(),
                    set_kind: "capture_project".to_string(),
                    item_key,
                    dot_id,
                    payload: serde_json::json!({ "captureId": cap_id, "projectId": proj_id }),
                });
            }
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT cp.capture_id, cp.person_id
             FROM capture_persons cp JOIN captures c ON c.id = cp.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (cap_id, per_id) = row?;
            let item_key = format!("{cap_id}:{per_id}");
            let h_key = format!("orset_per:{item_key}");
            if !exported_hashes.contains_key(&h_key) {
                *hlc = hlc.tick(now_ms);
                let dot_id = format!("{}-{}-{}", hlc.wall_ms, hlc.logical, hlc.device_id);
                exported_hashes.insert(h_key, dot_id.clone());
                out.push(SyncOp::OrSetAdd {
                    hlc: hlc.clone(),
                    set_kind: "capture_person".to_string(),
                    item_key,
                    dot_id,
                    payload: serde_json::json!({ "captureId": cap_id, "personId": per_id }),
                });
            }
        }
    }

    // 11. Local-Only Private Notes HARD FIREWALL: only exported when user explicitly opts in
    if include_private_notes && !capture_ids.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT pn.capture_id, pn.content_md, pn.updated_at
             FROM capture_private_notes pn JOIN captures c ON c.id = pn.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (capture_id, content_md, updated_at) = row?;
            let payload = serde_json::json!({ "contentMd": content_md, "updatedAt": updated_at });
            maybe_emit(
                format!("private_note:{capture_id}"),
                &payload,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertPrivateNote {
                        hlc: hlc.clone(),
                        capture_id,
                        content_md,
                        updated_at,
                    }
                },
                out,
            )?;
        }
    }

    // 12. Harness Vocabulary (Memory Cards + Active Glossary)
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, wrong_variant, canonical_term, confidence, status,
                    capture_id, block_id, start_ms, end_ms, context_sentence, candidates_json,
                    created_at
             FROM harness_vocab WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncVocabPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                wrong_variant: r.get(2)?,
                canonical_term: r.get(3)?,
                confidence: r.get(4)?,
                status: r.get(5)?,
                capture_id: r.get(6)?,
                block_id: r.get(7)?,
                start_ms: r.get(8)?,
                end_ms: r.get(9)?,
                context_sentence: r.get(10)?,
                candidates_json: r.get(11)?,
                created_at: r.get(12)?,
            })
        })?;
        for row in rows {
            let v = row?;
            let id = v.id.clone();
            let v_clone = v.clone();
            maybe_emit(
                format!("vocab:{id}"),
                &v,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertVocab {
                        hlc: hlc.clone(),
                        vocab: v_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 13. Harness Skills
    {
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, slug, name, description, skill_kind, status, pinned, origin,
                    project_id, area_filter, trigger_keywords_json, trigger_people_json,
                    trigger_title_globs_json, glossary_rules_json, polish_instructions,
                    summary_template_md, recap_template_json, preferred_profile_id,
                    evidence_capture_ids_json, confidence, usage_count, thumbs_up, thumbs_down,
                    post_edit_count, last_applied_at, previous_revision_json, created_at, updated_at
             FROM harness_skills WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(SyncSkillPayload {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                slug: r.get(2)?,
                name: r.get(3)?,
                description: r.get(4)?,
                skill_kind: r.get(5)?,
                status: r.get(6)?,
                pinned: r.get::<_, i64>(7)? != 0,
                origin: r.get(8)?,
                project_id: r.get(9)?,
                area_filter: r.get(10)?,
                trigger_keywords_json: r.get(11)?,
                trigger_people_json: r.get(12)?,
                trigger_title_globs_json: r.get(13)?,
                glossary_rules_json: r.get(14)?,
                polish_instructions: r.get(15)?,
                summary_template_md: r.get(16)?,
                recap_template_json: r.get(17)?,
                preferred_profile_id: r.get(18)?,
                evidence_capture_ids_json: r.get(19)?,
                confidence: r.get(20)?,
                usage_count: r.get(21)?,
                thumbs_up: r.get(22)?,
                thumbs_down: r.get(23)?,
                post_edit_count: r.get(24)?,
                last_applied_at: r.get(25)?,
                previous_revision_json: r.get(26)?,
                created_at: r.get(27)?,
                updated_at: r.get(28)?,
            })
        })?;
        for row in rows {
            let s = row?;
            let id = s.id.clone();
            let s_clone = s.clone();
            maybe_emit(
                format!("skill:{id}"),
                &s,
                exported_hashes,
                || {
                    *hlc = hlc.tick(now_ms);
                    SyncOp::UpsertSkill {
                        hlc: hlc.clone(),
                        skill: s_clone,
                    }
                },
                out,
            )?;
        }
    }

    // 14. Tombstone & OR-Set-Remove delta detection (or stale-key pruning on post-pull refresh)
    emit_deletes_and_prune_hashes(
        conn,
        workspace_id,
        include_private_notes,
        hlc,
        now_ms,
        exported_hashes,
        out,
        emit_ops,
    )?;

    Ok(())
}

fn collect_live_sync_keys(
    conn: &Connection,
    workspace_id: &str,
    include_private_notes: bool,
) -> VhResult<(HashSet<String>, HashSet<String>)> {
    let mut live_keys = HashSet::new();
    let mut live_capture_ids = HashSet::new();

    for (prefix, sql) in [
        ("project:", "SELECT id FROM projects WHERE workspace_id = ?1"),
        ("person:", "SELECT id FROM persons WHERE workspace_id = ?1"),
        ("capture:", "SELECT id FROM captures WHERE workspace_id = ?1"),
        ("task:", "SELECT id FROM tasks WHERE workspace_id = ?1"),
        ("commitment:", "SELECT id FROM commitments WHERE workspace_id = ?1"),
        ("vocab:", "SELECT id FROM harness_vocab WHERE workspace_id = ?1"),
        ("skill:", "SELECT id FROM harness_skills WHERE workspace_id = ?1"),
        ("speaker:", "SELECT s.id FROM speakers s JOIN captures c ON c.id = s.capture_id WHERE c.workspace_id = ?1"),
        ("editor_note:", "SELECT en.block_id FROM editor_notes en JOIN captures c ON c.id = en.capture_id WHERE c.workspace_id = ?1"),
        ("polish:", "SELECT po.id FROM polish_outputs po JOIN captures c ON c.id = po.capture_id WHERE c.workspace_id = ?1"),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![workspace_id], |r| r.get::<_, String>(0))?;
        for row in rows {
            let id = row?;
            if prefix == "capture:" {
                live_capture_ids.insert(id.clone());
            }
            live_keys.insert(format!("{prefix}{id}"));
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT tb.id FROM transcript_blocks tb JOIN captures c ON c.id = tb.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| r.get::<_, String>(0))?;
        for row in rows {
            let id = row?;
            live_keys.insert(format!("block_base:{id}"));
            live_keys.insert(format!("block_rev:{id}"));
        }
    }

    for (prefix, sql) in [
        (
            "orset_tag:",
            "SELECT ct.capture_id, t.name FROM capture_tags ct JOIN tags t ON t.id = ct.tag_id WHERE t.workspace_id = ?1",
        ),
        (
            "orset_proj:",
            "SELECT cp.capture_id, cp.project_id FROM capture_projects cp JOIN captures c ON c.id = cp.capture_id WHERE c.workspace_id = ?1",
        ),
        (
            "orset_per:",
            "SELECT cp.capture_id, cp.person_id FROM capture_persons cp JOIN captures c ON c.id = cp.capture_id WHERE c.workspace_id = ?1",
        ),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (cap_id, rhs) = row?;
            live_keys.insert(format!("{prefix}{cap_id}:{rhs}"));
        }
    }

    if include_private_notes {
        let mut stmt = conn.prepare(
            "SELECT pn.capture_id FROM capture_private_notes pn JOIN captures c ON c.id = pn.capture_id
             WHERE c.workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |r| r.get::<_, String>(0))?;
        for row in rows {
            live_keys.insert(format!("private_note:{}", row?));
        }
    }

    Ok((live_keys, live_capture_ids))
}

#[allow(clippy::too_many_arguments)]
fn emit_deletes_and_prune_hashes(
    conn: &Connection,
    workspace_id: &str,
    include_private_notes: bool,
    hlc: &mut HlcTimestamp,
    now_ms: i64,
    exported_hashes: &mut BTreeMap<String, String>,
    out: &mut Vec<SyncOp>,
    emit_ops: bool,
) -> VhResult<()> {
    let (live_keys, live_capture_ids) =
        collect_live_sync_keys(conn, workspace_id, include_private_notes)?;

    if !emit_ops {
        exported_hashes.retain(|k, _| live_keys.contains(k));
        return Ok(());
    }

    let missing: Vec<(String, String)> = exported_hashes
        .iter()
        .filter(|(k, _)| !live_keys.contains(*k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    for (key, stored_val) in missing {
        let mut remove_key = false;
        for (prefix, entity_kind) in [
            ("capture:", "capture"),
            ("task:", "task"),
            ("commitment:", "commitment"),
            ("person:", "person"),
            ("project:", "project"),
            ("vocab:", "vocab"),
            ("skill:", "skill"),
        ] {
            if let Some(entity_id) = key.strip_prefix(prefix) {
                *hlc = hlc.tick(now_ms);
                out.push(SyncOp::TombstoneEntity {
                    hlc: hlc.clone(),
                    entity_kind: entity_kind.to_string(),
                    entity_id: entity_id.to_string(),
                });
                remove_key = true;
                break;
            }
        }
        if !remove_key {
            for (prefix, set_kind) in [
                ("orset_tag:", "capture_tag"),
                ("orset_proj:", "capture_project"),
                ("orset_per:", "capture_person"),
            ] {
                if let Some(item_key) = key.strip_prefix(prefix) {
                    if let Some((cap_id, _)) = item_key.split_once(':') {
                        if live_capture_ids.contains(cap_id) {
                            let mut stmt = conn.prepare(
                                "SELECT dot_id FROM sync_orset_dots
                                 WHERE set_kind = ?1 AND item_key = ?2 AND removed = 0",
                            )?;
                            let rows = stmt.query_map(params![set_kind, item_key], |r| {
                                r.get::<_, String>(0)
                            })?;
                            let mut observed_dots = Vec::new();
                            for row in rows {
                                observed_dots.push(row?);
                            }
                            if observed_dots.is_empty() && !stored_val.is_empty() {
                                observed_dots.push(stored_val.clone());
                            }
                            *hlc = hlc.tick(now_ms);
                            out.push(SyncOp::OrSetRemove {
                                hlc: hlc.clone(),
                                set_kind: set_kind.to_string(),
                                item_key: item_key.to_string(),
                                observed_dots,
                            });
                        }
                    }
                    remove_key = true;
                    break;
                }
            }
        }
        if remove_key {
            exported_hashes.remove(&key);
        } else if key.starts_with("speaker:")
            || key.starts_with("block_base:")
            || key.starts_with("block_rev:")
            || key.starts_with("editor_note:")
            || key.starts_with("polish:")
        {
            exported_hashes.remove(&key);
        }
    }

    Ok(())
}

// ============================================================================
// Apply Remote SyncOp into SQLite Transaction (CRDT Convergence)
// ============================================================================

fn apply_sync_op(
    conn: &Connection,
    local_workspace_id: &str,
    op: &SyncOp,
    include_private_notes: bool,
    media_blobs: &mut BTreeMap<String, String>,
) -> VhResult<(bool, bool, Option<String>)> {
    match op {
        SyncOp::UpsertProject { hlc, project } => {
            let (apply, conflict) = should_apply_lww(conn, "project", &project.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO projects (id, workspace_id, name, description, status, rolling_brief, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                     name = excluded.name,
                     description = excluded.description,
                     status = excluded.status,
                     rolling_brief = excluded.rolling_brief,
                     updated_at = excluded.updated_at",
                params![
                    project.id,
                    local_workspace_id,
                    project.name,
                    project.description,
                    project.status,
                    project.rolling_brief,
                    project.created_at,
                    project.updated_at
                ],
            )
            .or_else(|_| {
                conn.execute(
                    "UPDATE projects SET description = ?1, status = ?2, rolling_brief = ?3, updated_at = ?4
                     WHERE workspace_id = ?5 AND LOWER(name) = LOWER(?6)",
                    params![
                        project.description,
                        project.status,
                        project.rolling_brief,
                        project.updated_at,
                        local_workspace_id,
                        project.name
                    ],
                )
            })?;
            write_field_clock(conn, "project", &project.id, "*", hlc)?;
            Ok((true, conflict, None))
        }
        SyncOp::UpsertPerson { hlc, person } => {
            let (apply, conflict) = should_apply_lww(conn, "person", &person.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO persons (id, workspace_id, name, email, role_or_org, notes, first_seen_at, last_seen_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                     name = excluded.name,
                     email = excluded.email,
                     role_or_org = excluded.role_or_org,
                     notes = excluded.notes,
                     last_seen_at = CASE WHEN excluded.last_seen_at > persons.last_seen_at THEN excluded.last_seen_at ELSE persons.last_seen_at END",
                params![
                    person.id,
                    local_workspace_id,
                    person.name,
                    person.email,
                    person.role_or_org,
                    person.notes,
                    person.first_seen_at,
                    person.last_seen_at,
                    person.created_at
                ],
            )
            .or_else(|_| {
                conn.execute(
                    "UPDATE persons SET email = COALESCE(?1, email), role_or_org = ?2, notes = ?3,
                                         last_seen_at = CASE WHEN ?4 > last_seen_at THEN ?4 ELSE last_seen_at END
                     WHERE workspace_id = ?5 AND LOWER(name) = LOWER(?6)",
                    params![
                        person.email,
                        person.role_or_org,
                        person.notes,
                        person.last_seen_at,
                        local_workspace_id,
                        person.name
                    ],
                )
            })?;
            write_field_clock(conn, "person", &person.id, "*", hlc)?;
            Ok((true, conflict, None))
        }
        SyncOp::UpsertCapture { hlc, capture } => {
            if let Some(ref hash) = capture.media_blob_sha256 {
                media_blobs.insert(capture.id.clone(), hash.clone());
            }
            let (apply, conflict) = should_apply_lww(conn, "capture", &capture.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            let peaks = B64.decode(&capture.waveform_peaks_b64).unwrap_or_default();
            // Do not overwrite locally available managed audio path when remote node reports 'removed'
            let local_has_media: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT media_storage_kind, media_path FROM captures WHERE id = ?1",
                    params![capture.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (storage_kind, media_path) = match local_has_media {
                Some((k, Some(p))) if k == "managed" && Path::new(&p).exists() => (k, Some(p)),
                _ => ("removed".to_string(), None),
            };
            conn.execute(
                "INSERT INTO captures
                    (id, workspace_id, title, capture_kind, area, sub_area, folder, pinned,
                     media_type, media_storage_kind, media_path, source_label, asr_model, duration_ms,
                     waveform_peaks_20hz, waveform_channels, retention_override, meeting_notes_md,
                     recorded_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
                 ON CONFLICT(id) DO UPDATE SET
                     title = excluded.title,
                     area = excluded.area,
                     sub_area = excluded.sub_area,
                     folder = excluded.folder,
                     pinned = excluded.pinned,
                     media_storage_kind = ?10,
                     media_path = ?11,
                     source_label = excluded.source_label,
                     asr_model = excluded.asr_model,
                     duration_ms = excluded.duration_ms,
                     retention_override = excluded.retention_override,
                     meeting_notes_md = excluded.meeting_notes_md",
                params![
                    capture.id,
                    local_workspace_id,
                    capture.title,
                    capture.capture_kind,
                    capture.area,
                    capture.sub_area,
                    capture.folder,
                    if capture.pinned { 1 } else { 0 },
                    capture.media_type,
                    storage_kind,
                    media_path,
                    capture.source_label,
                    capture.asr_model,
                    capture.duration_ms,
                    peaks,
                    capture.waveform_channels,
                    capture.retention_override,
                    capture.meeting_notes_md,
                    capture.recorded_at,
                    capture.created_at
                ],
            )?;
            write_field_clock(conn, "capture", &capture.id, "*", hlc)?;
            Ok((true, conflict, Some(capture.id.clone())))
        }
        SyncOp::UpsertSpeaker { hlc, speaker } => {
            let (apply, conflict) = should_apply_lww(conn, "speaker", &speaker.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            let cap_exists: bool = conn
                .query_row(
                    "SELECT 1 FROM captures WHERE id = ?1",
                    params![speaker.capture_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !cap_exists {
                return Ok((false, false, None));
            }
            conn.execute(
                "INSERT INTO speakers (id, capture_id, slot_id, name, is_self, color_var, talk_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                     name = excluded.name,
                     is_self = excluded.is_self,
                     color_var = excluded.color_var,
                     talk_ms = excluded.talk_ms",
                params![
                    speaker.id,
                    speaker.capture_id,
                    speaker.slot_id,
                    speaker.name,
                    if speaker.is_self { 1 } else { 0 },
                    speaker.color_var,
                    speaker.talk_ms
                ],
            )?;
            write_field_clock(conn, "speaker", &speaker.id, "*", hlc)?;
            Ok((true, conflict, Some(speaker.capture_id.clone())))
        }
        SyncOp::UpsertTranscriptBlockBase { hlc, block } => {
            let cap_exists: bool = conn
                .query_row(
                    "SELECT 1 FROM captures WHERE id = ?1",
                    params![block.capture_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !cap_exists {
                return Ok((false, false, None));
            }
            let inserted = conn.execute(
                "INSERT OR IGNORE INTO transcript_blocks
                    (id, capture_id, seq, start_ms, end_ms, speaker_id, text, words_json, healed_history_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    block.id,
                    block.capture_id,
                    block.seq,
                    block.start_ms,
                    block.end_ms,
                    block.speaker_id,
                    block.text,
                    block.words_json,
                    block.healed_history_json
                ],
            )?;
            let _ = hlc;
            Ok((inserted > 0, false, Some(block.capture_id.clone())))
        }
        SyncOp::UpdateTranscriptBlockText {
            hlc,
            block_id,
            capture_id,
            text,
            words_json,
            healed_history_json,
        } => {
            let (apply, conflict) = should_apply_lww(conn, "block", block_id, "text", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            let updated = conn.execute(
                "UPDATE transcript_blocks
                 SET text = ?1, words_json = ?2, healed_history_json = ?3
                 WHERE id = ?4",
                params![text, words_json, healed_history_json, block_id],
            )?;
            if updated > 0 {
                write_field_clock(conn, "block", block_id, "text", hlc)?;
                return Ok((true, conflict, Some(capture_id.clone())));
            }
            Ok((false, conflict, None))
        }
        SyncOp::UpsertEditorNote {
            hlc,
            block_id,
            capture_id,
            text,
            updated_at,
        } => {
            let (apply, conflict) = should_apply_lww(conn, "editor_note", block_id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO editor_notes (block_id, capture_id, text, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(block_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
                params![block_id, capture_id, text, updated_at],
            )?;
            write_field_clock(conn, "editor_note", block_id, "*", hlc)?;
            Ok((true, conflict, Some(capture_id.clone())))
        }
        SyncOp::UpsertPolishOutput { hlc, output } => {
            let inserted = conn.execute(
                "INSERT OR IGNORE INTO polish_outputs
                    (id, capture_id, profile_id, profile_name, version_num, provider, model, tokens_used, summary, content_md, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    output.id,
                    output.capture_id,
                    output.profile_id,
                    output.profile_name,
                    output.version_num,
                    output.provider,
                    output.model,
                    output.tokens_used,
                    output.summary,
                    output.content_md,
                    output.created_at
                ],
            )?;
            let _ = hlc;
            Ok((inserted > 0, false, Some(output.capture_id.clone())))
        }
        SyncOp::UpsertTask { hlc, task } => {
            let (apply, conflict) = should_apply_lww(conn, "task", &task.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO tasks (id, workspace_id, capture_id, source_ms, text, owner, done, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                     text = excluded.text,
                     owner = excluded.owner,
                     done = excluded.done",
                params![
                    task.id,
                    local_workspace_id,
                    task.capture_id,
                    task.source_ms,
                    task.text,
                    task.owner,
                    if task.done { 1 } else { 0 },
                    task.created_at
                ],
            )?;
            write_field_clock(conn, "task", &task.id, "*", hlc)?;
            Ok((true, conflict, Some(task.capture_id.clone())))
        }
        SyncOp::UpsertCommitment { hlc, commitment } => {
            let (apply, conflict) =
                should_apply_lww(conn, "commitment", &commitment.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO commitments
                    (id, workspace_id, capture_id, project_id, person_id, direction, text,
                     owner_name, evidence_quote, source_ms, deadline_at, status, times_deferred,
                     confirmed, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(id) DO UPDATE SET
                     text = excluded.text,
                     direction = excluded.direction,
                     owner_name = excluded.owner_name,
                     deadline_at = excluded.deadline_at,
                     status = excluded.status,
                     times_deferred = excluded.times_deferred,
                     confirmed = excluded.confirmed,
                     updated_at = excluded.updated_at",
                params![
                    commitment.id,
                    local_workspace_id,
                    commitment.capture_id,
                    commitment.project_id,
                    commitment.person_id,
                    commitment.direction,
                    commitment.text,
                    commitment.owner_name,
                    commitment.evidence_quote,
                    commitment.source_ms,
                    commitment.deadline_at,
                    commitment.status,
                    commitment.times_deferred,
                    if commitment.confirmed { 1 } else { 0 },
                    commitment.created_at,
                    commitment.updated_at
                ],
            )?;
            write_field_clock(conn, "commitment", &commitment.id, "*", hlc)?;
            Ok((true, conflict, commitment.capture_id.clone()))
        }
        SyncOp::UpsertVocab { hlc, vocab } => {
            let (apply, conflict) = should_apply_lww(conn, "vocab", &vocab.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO harness_vocab
                    (id, workspace_id, wrong_variant, canonical_term, confidence, status,
                     capture_id, block_id, start_ms, end_ms, context_sentence, candidates_json,
                     created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(id) DO UPDATE SET
                     wrong_variant = excluded.wrong_variant,
                     canonical_term = excluded.canonical_term,
                     confidence = excluded.confidence,
                     status = excluded.status",
                params![
                    vocab.id,
                    local_workspace_id,
                    vocab.wrong_variant,
                    vocab.canonical_term,
                    vocab.confidence,
                    vocab.status,
                    vocab.capture_id,
                    vocab.block_id,
                    vocab.start_ms,
                    vocab.end_ms,
                    vocab.context_sentence,
                    vocab.candidates_json,
                    vocab.created_at
                ],
            )?;
            write_field_clock(conn, "vocab", &vocab.id, "*", hlc)?;
            Ok((true, conflict, vocab.capture_id.clone()))
        }
        SyncOp::UpsertSkill { hlc, skill } => {
            let (apply, conflict) = should_apply_lww(conn, "skill", &skill.id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            conn.execute(
                "INSERT INTO harness_skills
                    (id, workspace_id, slug, name, description, skill_kind, status, pinned, origin,
                     project_id, area_filter, trigger_keywords_json, trigger_people_json,
                     trigger_title_globs_json, glossary_rules_json, polish_instructions,
                     summary_template_md, recap_template_json, preferred_profile_id,
                     evidence_capture_ids_json, confidence, usage_count, thumbs_up, thumbs_down,
                     post_edit_count, last_applied_at, previous_revision_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29)
                 ON CONFLICT(id) DO UPDATE SET
                     name = excluded.name,
                     description = excluded.description,
                     skill_kind = excluded.skill_kind,
                     status = excluded.status,
                     pinned = excluded.pinned,
                     area_filter = excluded.area_filter,
                     trigger_keywords_json = excluded.trigger_keywords_json,
                     trigger_people_json = excluded.trigger_people_json,
                     trigger_title_globs_json = excluded.trigger_title_globs_json,
                     glossary_rules_json = excluded.glossary_rules_json,
                     polish_instructions = excluded.polish_instructions,
                     summary_template_md = excluded.summary_template_md,
                     recap_template_json = excluded.recap_template_json,
                     confidence = excluded.confidence,
                     usage_count = excluded.usage_count,
                     thumbs_up = excluded.thumbs_up,
                     thumbs_down = excluded.thumbs_down,
                     post_edit_count = excluded.post_edit_count,
                     last_applied_at = excluded.last_applied_at,
                     previous_revision_json = excluded.previous_revision_json,
                     updated_at = excluded.updated_at",
                params![
                    skill.id,
                    local_workspace_id,
                    skill.slug,
                    skill.name,
                    skill.description,
                    skill.skill_kind,
                    skill.status,
                    if skill.pinned { 1 } else { 0 },
                    skill.origin,
                    skill.project_id,
                    skill.area_filter,
                    skill.trigger_keywords_json,
                    skill.trigger_people_json,
                    skill.trigger_title_globs_json,
                    skill.glossary_rules_json,
                    skill.polish_instructions,
                    skill.summary_template_md,
                    skill.recap_template_json,
                    skill.preferred_profile_id,
                    skill.evidence_capture_ids_json,
                    skill.confidence,
                    skill.usage_count,
                    skill.thumbs_up,
                    skill.thumbs_down,
                    skill.post_edit_count,
                    skill.last_applied_at,
                    skill.previous_revision_json,
                    skill.created_at,
                    skill.updated_at
                ],
            )
            .or_else(|_| {
                conn.execute(
                    "UPDATE harness_skills SET
                         name = ?1, description = ?2, status = ?3, pinned = ?4,
                         polish_instructions = ?5, summary_template_md = ?6,
                         recap_template_json = ?7, glossary_rules_json = ?8, updated_at = ?9
                     WHERE workspace_id = ?10 AND slug = ?11",
                    params![
                        skill.name,
                        skill.description,
                        skill.status,
                        if skill.pinned { 1 } else { 0 },
                        skill.polish_instructions,
                        skill.summary_template_md,
                        skill.recap_template_json,
                        skill.glossary_rules_json,
                        skill.updated_at,
                        local_workspace_id,
                        skill.slug
                    ],
                )
            })?;
            write_field_clock(conn, "skill", &skill.id, "*", hlc)?;
            Ok((true, conflict, None))
        }
        SyncOp::OrSetAdd {
            hlc,
            set_kind,
            item_key,
            dot_id,
            payload,
        } => {
            conn.execute(
                "INSERT OR IGNORE INTO sync_orset_dots (set_kind, item_key, dot_id, hlc_wall_ms, hlc_logical, device_id, removed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![set_kind, item_key, dot_id, hlc.wall_ms, hlc.logical as i64, hlc.device_id],
            )?;
            let cap_opt = apply_orset_materialization(conn, local_workspace_id, set_kind, payload)?;
            Ok((true, false, cap_opt))
        }
        SyncOp::OrSetRemove {
            hlc: _,
            set_kind,
            item_key,
            observed_dots,
        } => {
            for dot in observed_dots {
                conn.execute(
                    "UPDATE sync_orset_dots SET removed = 1 WHERE set_kind = ?1 AND item_key = ?2 AND dot_id = ?3",
                    params![set_kind, item_key, dot],
                )?;
            }
            let remaining: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sync_orset_dots WHERE set_kind = ?1 AND item_key = ?2 AND removed = 0",
                params![set_kind, item_key],
                |r| r.get(0),
            )?;
            if remaining == 0 {
                if let Some((cap_id, rhs)) = item_key.split_once(':') {
                    match set_kind.as_str() {
                        "capture_tag" => {
                            conn.execute(
                                "DELETE FROM capture_tags WHERE capture_id = ?1 AND tag_id IN (SELECT id FROM tags WHERE workspace_id = ?2 AND name = ?3)",
                                params![cap_id, local_workspace_id, rhs],
                            )?;
                        }
                        "capture_project" => {
                            conn.execute(
                                "DELETE FROM capture_projects WHERE capture_id = ?1 AND project_id = ?2",
                                params![cap_id, rhs],
                            )?;
                        }
                        "capture_person" => {
                            conn.execute(
                                "DELETE FROM capture_persons WHERE capture_id = ?1 AND person_id = ?2",
                                params![cap_id, rhs],
                            )?;
                        }
                        _ => {}
                    }
                    return Ok((true, false, Some(cap_id.to_string())));
                }
            }
            Ok((true, false, None))
        }
        SyncOp::TombstoneEntity {
            hlc,
            entity_kind,
            entity_id,
        } => {
            if let Some(existing) = read_tombstone(conn, entity_kind, entity_id)? {
                if existing >= *hlc {
                    return Ok((false, true, None));
                }
            }
            conn.execute(
                "INSERT INTO sync_tombstones (entity_kind, entity_id, hlc_wall_ms, hlc_logical, device_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(entity_kind, entity_id) DO UPDATE SET
                     hlc_wall_ms = excluded.hlc_wall_ms,
                     hlc_logical = excluded.hlc_logical,
                     device_id = excluded.device_id",
                params![entity_kind, entity_id, hlc.wall_ms, hlc.logical as i64, hlc.device_id],
            )?;
            match entity_kind.as_str() {
                "capture" => {
                    conn.execute("DELETE FROM captures WHERE id = ?1", params![entity_id])?;
                }
                "task" => {
                    conn.execute("DELETE FROM tasks WHERE id = ?1", params![entity_id])?;
                }
                "commitment" => {
                    conn.execute("DELETE FROM commitments WHERE id = ?1", params![entity_id])?;
                }
                "person" => {
                    conn.execute("DELETE FROM persons WHERE id = ?1", params![entity_id])?;
                }
                "project" => {
                    conn.execute("DELETE FROM projects WHERE id = ?1", params![entity_id])?;
                }
                "vocab" => {
                    conn.execute("DELETE FROM harness_vocab WHERE id = ?1", params![entity_id])?;
                }
                "skill" => {
                    conn.execute("DELETE FROM harness_skills WHERE id = ?1", params![entity_id])?;
                }
                _ => {}
            }
            Ok((true, false, None))
        }
        SyncOp::UpsertPrivateNote {
            hlc,
            capture_id,
            content_md,
            updated_at,
        } => {
            // HARD PRIVACY FIREWALL: Never ingest private notes unless explicitly opted in locally.
            if !include_private_notes {
                return Ok((false, false, None));
            }
            let (apply, conflict) =
                should_apply_lww(conn, "private_note", capture_id, "*", hlc)?;
            if !apply {
                return Ok((false, conflict, None));
            }
            let cap_exists: bool = conn
                .query_row(
                    "SELECT 1 FROM captures WHERE id = ?1",
                    params![capture_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !cap_exists {
                return Ok((false, false, None));
            }
            conn.execute(
                "INSERT INTO capture_private_notes (capture_id, content_md, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(capture_id) DO UPDATE SET
                     content_md = excluded.content_md,
                     updated_at = excluded.updated_at",
                params![capture_id, content_md, updated_at],
            )?;
            write_field_clock(conn, "private_note", capture_id, "*", hlc)?;
            Ok((true, conflict, None))
        }
    }
}

fn apply_orset_materialization(
    conn: &Connection,
    local_workspace_id: &str,
    set_kind: &str,
    payload: &serde_json::Value,
) -> VhResult<Option<String>> {
    match set_kind {
        "capture_tag" => {
            let Some(cap_id) = payload.get("captureId").and_then(|v| v.as_str()) else {
                return Ok(None);
            };
            let Some(tag) = payload.get("tag").and_then(|v| v.as_str()) else {
                return Ok(None);
            };
            let tag_id = format!("tag-{}", Uuid::new_v4());
            conn.execute(
                "INSERT OR IGNORE INTO tags (id, workspace_id, name) VALUES (?1, ?2, ?3)",
                params![tag_id, local_workspace_id, tag],
            )?;
            let actual_tag_id: String = conn.query_row(
                "SELECT id FROM tags WHERE workspace_id = ?1 AND name = ?2",
                params![local_workspace_id, tag],
                |r| r.get(0),
            )?;
            let _ = conn.execute(
                "INSERT OR IGNORE INTO capture_tags (capture_id, tag_id) VALUES (?1, ?2)",
                params![cap_id, actual_tag_id],
            );
            Ok(Some(cap_id.to_string()))
        }
        "capture_project" => {
            let (Some(cap_id), Some(proj_id)) = (
                payload.get("captureId").and_then(|v| v.as_str()),
                payload.get("projectId").and_then(|v| v.as_str()),
            ) else {
                return Ok(None);
            };
            let _ = conn.execute(
                "INSERT OR IGNORE INTO capture_projects (capture_id, project_id) VALUES (?1, ?2)",
                params![cap_id, proj_id],
            );
            Ok(Some(cap_id.to_string()))
        }
        "capture_person" => {
            let (Some(cap_id), Some(per_id)) = (
                payload.get("captureId").and_then(|v| v.as_str()),
                payload.get("personId").and_then(|v| v.as_str()),
            ) else {
                return Ok(None);
            };
            let _ = conn.execute(
                "INSERT OR IGNORE INTO capture_persons (capture_id, person_id) VALUES (?1, ?2)",
                params![cap_id, per_id],
            );
            Ok(Some(cap_id.to_string()))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlc_tick_and_receive_are_strictly_monotonic() {
        let a = HlcTimestamp::new(1000, 0, "dev-a");
        let a1 = a.tick(1000);
        assert!(a1 > a);
        assert_eq!(a1.logical, 1);

        let remote = HlcTimestamp::new(1000, 5, "dev-b");
        let merged = a1.receive(&remote, 1000);
        assert!(merged > a1);
        assert!(merged > remote);
        assert_eq!(merged.logical, 6);
    }

    #[test]
    fn xchacha_roundtrip_and_aad_tamper_rejection() {
        let key = derive_sync_key("correct horse battery staple", b"0123456789abcdef", &KdfParams::default())
            .expect("derive");
        let ct = encrypt_bytes_xchacha(&key, b"ops:ws1:dev1/seg1", b"hello secret").expect("enc");
        assert!(!String::from_utf8_lossy(&ct).contains("hello secret"));
        let pt = decrypt_bytes_xchacha(&key, b"ops:ws1:dev1/seg1", &ct).expect("dec");
        assert_eq!(pt, b"hello secret");
        assert!(decrypt_bytes_xchacha(&key, b"ops:ws1:dev1/seg2", &ct).is_err());

        let wrong_key =
            derive_sync_key("wrong passphrase", b"0123456789abcdef", &KdfParams::default())
                .expect("wrong key");
        assert!(decrypt_bytes_xchacha(&wrong_key, b"ops:ws1:dev1/seg1", &ct).is_err());
    }
}
