//! Pluggable external boundary traits defined by Spec #8 (Seam 2).
//!
//! Downstream Wave 2–4 adapters implement these traits so `vh-core` remains
//! deterministic and testable inside headless Linux CI without physical audio
//! devices, PipeWire daemons, `libsecret` D-Bus services, or live cloud APIs.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::error::VhResult;
use crate::models::{Area, CaptureKind, NewBlockInput, NewSpeakerInput};

// ============================================================================
// 1. AudioCaptureSource (Linux PipeWire in E1; future macOS / Windows adapters)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedAudioStream {
    pub node_id: String,
    pub portal_app_id: Option<String>,
    pub application_id: Option<String>,
    pub binary_name: Option<String>,
    pub display_name: String,
    pub has_active_output: bool,
    pub has_active_mic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInputDevice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
    #[serde(default)]
    pub is_virtual: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSessionConfig {
    pub session_id: String,
    pub capture_kind: CaptureKind,
    pub mic_device_id: Option<String>,
    pub selected_stream_node_ids: Vec<String>,
    pub output_dir: PathBuf,
    pub sample_rate_hz: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSessionArtifacts {
    pub session_id: String,
    pub primary_media_path: PathBuf,
    pub app_track_path: Option<PathBuf>,
    pub duration_ms: i64,
    pub waveform_peaks_20hz: Vec<u8>,
}

#[async_trait]
pub trait AudioCaptureSource: Send + Sync {
    async fn list_streams(&self) -> VhResult<Vec<DetectedAudioStream>>;
    async fn list_input_devices(&self) -> VhResult<Vec<AudioInputDevice>> {
        Ok(vec![AudioInputDevice {
            id: "default".to_string(),
            name: "System Default".to_string(),
            description: "Follows active desktop microphone".to_string(),
            is_default: true,
        }])
    }
    async fn list_output_devices(&self) -> VhResult<Vec<AudioOutputDevice>> {
        Ok(vec![AudioOutputDevice {
            id: "default".to_string(),
            name: "Follow System Default".to_string(),
            description: "Routes passthrough to active desktop speakers or headphones".to_string(),
            is_default: true,
            is_virtual: false,
        }])
    }
    async fn start_session(&self, config: CaptureSessionConfig) -> VhResult<()>;
    async fn pause_session(&self, session_id: &str) -> VhResult<()>;
    async fn resume_session(&self, session_id: &str) -> VhResult<()>;
    async fn stop_session(&self, session_id: &str) -> VhResult<CaptureSessionArtifacts>;

    /// Non-blocking live `(mic_level, app_level)` meter snapshot in `0.0..=1.0`.
    fn read_live_levels(&self, _session_id: &str) -> (f32, f32) {
        (0.0, 0.0)
    }
}

// ============================================================================
// 2. TranscriptionBackend (transcribe-cpp GGUF worker & Cloud STT APIs)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionRequest {
    pub capture_id: String,
    pub capture_kind: CaptureKind,
    pub mic_scratch_wav_path: PathBuf,
    pub app_scratch_wav_path: Option<PathBuf>,
    pub model_id: String,
    pub language_hint: Option<String>,
    pub prefer_cpu_only: bool,
    #[serde(default)]
    pub vocabulary_hints: Vec<String>,
}

pub type TranscriptionJobRequest = TranscriptionRequest;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionOutput {
    pub model_label: String,
    pub rtf_x: f32,
    pub peak_rss_mib: u32,
    pub speakers: Vec<NewSpeakerInput>,
    pub blocks: Vec<NewBlockInput>,
}

#[async_trait]
pub trait TranscriptionBackend: Send + Sync {
    fn backend_id(&self) -> &str;
    async fn transcribe(&self, request: TranscriptionRequest) -> VhResult<TranscriptionOutput>;
}

// ============================================================================
// 3. LlmProvider (Anthropic, OpenAI-compatible, DeepSeek, Qwen, Gemini, Local)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmCompletionRequest {
    pub provider_id: String,
    pub model: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_tokens: u32,
    pub temperature: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmCompletionResponse {
    pub provider_id: String,
    pub model: String,
    pub content: String,
    pub tokens_used: i64,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn provider_id(&self) -> &str;
    async fn complete(&self, request: LlmCompletionRequest) -> VhResult<LlmCompletionResponse>;
}

// ============================================================================
// 4. CalendarSource (Maton AI Google Calendar gateway & local .ics feeds)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCalendarEvent {
    pub external_id: String,
    pub title: String,
    pub starts_at: String,
    pub ends_at: String,
    pub attendees: Vec<String>,
    pub location_or_url: Option<String>,
    pub suggested_area: Area,
    pub suggested_sub_area: Option<String>,
}

#[async_trait]
pub trait CalendarSource: Send + Sync {
    fn source_kind(&self) -> &str;
    async fn fetch_upcoming(
        &self,
        from: DateTime<Utc>,
        limit: usize,
    ) -> VhResult<Vec<ExternalCalendarEvent>>;
}

// ============================================================================
// 5. SecretStore (OS Keyring / libsecret with headless in-memory/env fallback)
// ============================================================================

pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>>;
    fn set_secret(&self, key: &str, value: &str) -> VhResult<()>;
    fn delete_secret(&self, key: &str) -> VhResult<()>;
}
