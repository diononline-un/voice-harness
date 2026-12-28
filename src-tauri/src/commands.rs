use chrono::Utc;
use std::env;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, State};
use vh_core::calendar::{
    CalendarSourceConfig, UpcomingCalendarSnapshot, UpsertCalendarSourceInput,
};
use vh_core::capture::{
    CaptureWorkbenchPrefs, RecordingSessionStatus, StartRecordingRequest, StoppedRecordingResult,
};
use vh_core::context::{
    AddWorkspaceContextSourceInput, AssembledWorkspaceContext, WorkspaceContextSource,
};
use vh_core::export::{ExportedCaptureFiles, WorkspaceExportReport};
use vh_core::github_context::{
    GitHubCachedItem, GitHubContextSnapshot, LinkedGitHubRepo, LiveContextCard,
    VoiceyCompanionPrefs,
};
use vh_core::http_range::BackgroundMediaServer;
use vh_core::hub::{
    ClientRecapDraft, CommitmentItem, PersonHubSummary, PrivateNoteRecord, ProjectHubSummary,
    UpsertCommitmentInput, UpsertPersonInput, UpsertProjectInput, WorkspaceHubSnapshot,
};
use vh_core::listener::{CallDetectionProposal, ListenerConfig};
use vh_core::llm::{ConfigureLlmProviderInput, LlmProviderStatus, LlmSettingsSnapshot};
use vh_core::local_llm::{
    LocalLlmConfig, LocalLlmStatusSnapshot, PseudonymizeResult, SetupProfileMode,
};
use vh_core::mcp::McpConnectorStatus;
use vh_core::media::{IngestMediaRequest, IngestMediaResult, MediaProbeResult};
use vh_core::memory::{
    ConfirmMemoryCardInput, ConfirmMemoryCardResult, HarnessMemorySnapshot, HarnessVocabEntry,
    SelfHealReport, UpsertHarnessVocabInput,
};
use vh_core::models::{
    AppearanceState, Area, CaptureDetail, CaptureFilter, GroupedArchiveView, NewCaptureInput,
    PolishOutputSummary, PolishProfileSummary, TaskItem, TelemetrySnapshot, TranscriptBlock,
    UpdateAppearanceInput, WorkbenchBootstrap, WorkspaceSummary,
};
use vh_core::notion::{
    NotionConnectionTestResult, NotionConnectorConfig, NotionExportResult, UpdateNotionConfigInput,
};
use vh_core::polish::{
    CreatePolishProfileInput, RunPolishRequest, RunPolishResult, UpdatePolishProfileInput,
};
use vh_core::retention::{
    AreaRetentionPolicy, ManualCleanupMode, ManualCleanupOutcome, RetentionSweepReport,
};
use vh_core::review::{
    CalendarDeadlinePushResult, RitualAndReviewConfig, RitualEntryRecord, SubmitRitualResult,
    WeeklyReviewSnapshot,
};
use vh_core::search::SearchHit;
use vh_core::source_rules::{RecordingSetupProposal, SourceRule, UpsertSourceRuleInput};
use vh_core::tracking::{
    ProjectTrackSummary, TrackingSettings, UpdateTrackingSettingsInput, WorkspaceTrackingSnapshot,
};
use vh_core::traits::{AudioInputDevice, DetectedAudioStream};
use vh_core::transcript::SplitTranscriptBlocks;
use vh_core::dictation::{build_wayland_dictate_keybind_snippets, WaylandKeybindSnippets};
use vh_core::skills::{
    HarnessSkill, HarnessSkillsSnapshot, MatchedSkill, SkillCompactionReport,
    SkillGlossaryApplyReport, SkillMiningReport, SkillStatus, SkillsPrefs,
    UpsertHarnessSkillInput,
};
use vh_core::updater::{
    execute_relaunch_for_outcome, AppUpdateInfo, ApplyUpdateOutcome, DownloadedUpdateBundle,
};
use vh_core::{ThemeWatcherHandle, VhService};
use crate::paste::{paste_dictated_text as run_wayland_paste, DictationPasteResult, PasteShortcutStyle};

pub const UPDATE_DOWNLOAD_PROGRESS_EVENT: &str = "vh://update-download-progress";
pub const LOCAL_LLM_DOWNLOAD_PROGRESS_EVENT: &str = "vh://local-llm-download-progress";
pub const SYNC_UPDATED_EVENT: &str = "vh://sync-updated";

pub struct AppState {
    pub service: VhService,
    pub _theme_watcher: Mutex<Option<ThemeWatcherHandle>>,
    pub _sync_watcher: Mutex<Option<vh_core::sync::SyncWatcherHandle>>,
    pub media_server: BackgroundMediaServer,
}

impl AppState {
    pub fn new(service: VhService, watcher: Option<ThemeWatcherHandle>) -> Self {
        let media_server = BackgroundMediaServer::start(service.clone())
            .expect("start loopback 127.0.0.1 HTTP 206 media streaming server");
        Self {
            service,
            _theme_watcher: Mutex::new(watcher),
            _sync_watcher: Mutex::new(None),
            media_server,
        }
    }
}

fn map_err(err: vh_core::VhError) -> String {
    err.to_string()
}

fn resolve_export_dir(service: &VhService, raw_dir: Option<String>) -> PathBuf {
    let trimmed = raw_dir.unwrap_or_default().trim().to_string();
    if trimmed.is_empty() {
        return service.config_dir().join("exports");
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(rest);
            }
        }
    } else if trimmed == "~" {
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home);
            }
        }
    }
    PathBuf::from(trimmed)
}

#[tauri::command]
pub fn bootstrap_workbench(state: State<'_, AppState>) -> Result<WorkbenchBootstrap, String> {
    state
        .service
        .get_workbench_bootstrap(Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_workspaces(state: State<'_, AppState>) -> Result<Vec<WorkspaceSummary>, String> {
    state.service.list_workspaces().map_err(map_err)
}

#[tauri::command]
pub fn create_workspace(
    state: State<'_, AppState>,
    name: String,
) -> Result<WorkspaceSummary, String> {
    let now = Utc::now();
    let ws = state.service.create_workspace(&name, now).map_err(map_err)?;
    state
        .service
        .set_active_workspace(&ws.id)
        .map_err(map_err)?;
    Ok(ws)
}

#[tauri::command]
pub fn set_active_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<WorkbenchBootstrap, String> {
    state
        .service
        .set_active_workspace(&workspace_id)
        .map_err(map_err)?;
    state
        .service
        .get_workbench_bootstrap(Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_grouped_archive(
    state: State<'_, AppState>,
    filter: CaptureFilter,
) -> Result<GroupedArchiveView, String> {
    state
        .service
        .list_grouped_archive(&filter, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn get_capture_detail(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<CaptureDetail, String> {
    state
        .service
        .get_capture_detail(&capture_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn create_capture(
    state: State<'_, AppState>,
    input: NewCaptureInput,
) -> Result<CaptureDetail, String> {
    state
        .service
        .create_capture(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn update_capture_title(
    state: State<'_, AppState>,
    capture_id: String,
    new_title: String,
) -> Result<CaptureDetail, String> {
    state
        .service
        .update_capture_title(&capture_id, &new_title)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_capture(state: State<'_, AppState>, capture_id: String) -> Result<(), String> {
    state.service.delete_capture(&capture_id).map_err(map_err)
}

#[tauri::command]
pub fn update_capture_organization(
    state: State<'_, AppState>,
    capture_id: String,
    area: Area,
    sub_area: Option<String>,
    folder: Option<String>,
) -> Result<CaptureDetail, String> {
    state
        .service
        .update_capture_organization(&capture_id, area, sub_area, folder)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_capture_pinned(
    state: State<'_, AppState>,
    capture_id: String,
    pinned: bool,
) -> Result<bool, String> {
    state
        .service
        .set_capture_pinned(&capture_id, pinned)
        .map_err(map_err)
}

#[tauri::command]
pub fn attach_tag(
    state: State<'_, AppState>,
    capture_id: String,
    tag: String,
) -> Result<Vec<String>, String> {
    state
        .service
        .attach_tag(&capture_id, &tag)
        .map_err(map_err)
}

#[tauri::command]
pub fn detach_tag(
    state: State<'_, AppState>,
    capture_id: String,
    tag: String,
) -> Result<Vec<String>, String> {
    state
        .service
        .detach_tag(&capture_id, &tag)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_workspace_tags(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<String>, String> {
    state
        .service
        .list_workspace_tags(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn update_transcript_block_text(
    state: State<'_, AppState>,
    block_id: String,
    text: String,
) -> Result<TranscriptBlock, String> {
    state
        .service
        .update_transcript_block_text(&block_id, &text)
        .map_err(map_err)
}

#[tauri::command]
pub fn split_transcript_block(
    state: State<'_, AppState>,
    block_id: String,
    char_offset: usize,
) -> Result<SplitTranscriptBlocks, String> {
    state
        .service
        .split_transcript_block(&block_id, char_offset)
        .map_err(map_err)
}

#[tauri::command]
pub fn merge_transcript_blocks(
    state: State<'_, AppState>,
    first_block_id: String,
    second_block_id: String,
) -> Result<TranscriptBlock, String> {
    state
        .service
        .merge_transcript_blocks(&first_block_id, &second_block_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn rename_speaker(
    state: State<'_, AppState>,
    capture_id: String,
    speaker_id: String,
    new_name: String,
) -> Result<CaptureDetail, String> {
    state
        .service
        .rename_speaker(&capture_id, &speaker_id, &new_name)
        .map_err(map_err)
}

#[tauri::command]
pub fn merge_speakers(
    state: State<'_, AppState>,
    capture_id: String,
    source_speaker_id: String,
    target_speaker_id: String,
) -> Result<CaptureDetail, String> {
    state
        .service
        .merge_speakers(&capture_id, &source_speaker_id, &target_speaker_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_editor_note(
    state: State<'_, AppState>,
    block_id: String,
    text: String,
) -> Result<TranscriptBlock, String> {
    state
        .service
        .upsert_editor_note(&block_id, &text)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_editor_note(
    state: State<'_, AppState>,
    block_id: String,
) -> Result<TranscriptBlock, String> {
    state
        .service
        .delete_editor_note(&block_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn search_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchHit>, String> {
    state
        .service
        .search_workspace(&workspace_id, &query, limit.unwrap_or(24))
        .map_err(map_err)
}

#[tauri::command]
pub fn export_capture(
    state: State<'_, AppState>,
    capture_id: String,
    dest_dir: Option<String>,
    include_audio: bool,
) -> Result<ExportedCaptureFiles, String> {
    let dest = resolve_export_dir(&state.service, dest_dir);
    state
        .service
        .export_capture(&capture_id, dest, include_audio)
        .map_err(map_err)
}

#[tauri::command]
pub fn export_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
    dest_dir: Option<String>,
    include_audio: bool,
) -> Result<WorkspaceExportReport, String> {
    let dest = resolve_export_dir(&state.service, dest_dir);
    state
        .service
        .export_workspace(&workspace_id, dest, include_audio)
        .map_err(map_err)
}

#[tauri::command]
pub fn run_starter_polish(
    state: State<'_, AppState>,
    capture_id: String,
    profile_id: String,
) -> Result<PolishOutputSummary, String> {
    state
        .service
        .run_starter_polish(&capture_id, &profile_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn toggle_task(
    state: State<'_, AppState>,
    task_id: String,
    done: bool,
) -> Result<TaskItem, String> {
    state.service.toggle_task(&task_id, done).map_err(map_err)
}

#[tauri::command]
pub fn list_workspace_open_tasks(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<TaskItem>, String> {
    state
        .service
        .list_workspace_open_tasks(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn get_appearance(state: State<'_, AppState>) -> Result<AppearanceState, String> {
    state.service.get_appearance().map_err(map_err)
}

#[tauri::command]
pub fn update_appearance(
    state: State<'_, AppState>,
    input: UpdateAppearanceInput,
) -> Result<AppearanceState, String> {
    state.service.update_appearance(input).map_err(map_err)
}

#[tauri::command]
pub async fn list_upcoming_calendar(
    state: State<'_, AppState>,
    workspace_id: String,
    force_refresh: Option<bool>,
) -> Result<UpcomingCalendarSnapshot, String> {
    state
        .service
        .list_upcoming_calendar(&workspace_id, force_refresh.unwrap_or(false), Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn set_maton_api_key(state: State<'_, AppState>, api_key: String) -> Result<bool, String> {
    state
        .service
        .set_maton_api_key(&api_key)
        .map_err(map_err)?;
    state.service.has_maton_api_key().map_err(map_err)
}

#[tauri::command]
pub fn clear_maton_api_key(state: State<'_, AppState>) -> Result<bool, String> {
    state.service.clear_maton_api_key().map_err(map_err)?;
    state.service.has_maton_api_key().map_err(map_err)
}

#[tauri::command]
pub fn upsert_calendar_source(
    state: State<'_, AppState>,
    input: UpsertCalendarSourceInput,
) -> Result<CalendarSourceConfig, String> {
    state
        .service
        .upsert_calendar_source(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn remove_calendar_source(
    state: State<'_, AppState>,
    source_id: String,
) -> Result<(), String> {
    state
        .service
        .remove_calendar_source(&source_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn prepare_capture_from_event(
    state: State<'_, AppState>,
    workspace_id: String,
    event_id_or_title: String,
    sub_area: Option<String>,
) -> Result<CaptureDetail, String> {
    state
        .service
        .prepare_capture_from_event(&workspace_id, &event_id_or_title, sub_area, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn get_media_stream_url(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<String, String> {
    let trimmed = capture_id.trim();
    if trimmed.is_empty() {
        return Err("capture_id cannot be empty".into());
    }
    Ok(state.media_server.stream_url_for_capture(trimmed))
}

#[tauri::command]
pub fn probe_media_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<MediaProbeResult, String> {
    state.service.probe_media(path).map_err(map_err)
}

#[tauri::command]
pub fn ingest_media_file(
    state: State<'_, AppState>,
    request: IngestMediaRequest,
) -> Result<IngestMediaResult, String> {
    state
        .service
        .ingest_media(request, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_retention_policies(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<AreaRetentionPolicy>, String> {
    state
        .service
        .list_retention_policies(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn update_retention_policy(
    state: State<'_, AppState>,
    workspace_id: String,
    area: Area,
    retain_days: Option<i64>,
    enabled: bool,
) -> Result<AreaRetentionPolicy, String> {
    state
        .service
        .update_retention_policy(&workspace_id, area, retain_days, enabled, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn run_retention_sweep(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<RetentionSweepReport, String> {
    state
        .service
        .run_retention_sweep(&workspace_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn manual_cleanup_capture(
    state: State<'_, AppState>,
    capture_id: String,
    mode: ManualCleanupMode,
) -> Result<ManualCleanupOutcome, String> {
    state
        .service
        .manual_cleanup_capture(&capture_id, mode, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_llm_providers(state: State<'_, AppState>) -> Result<LlmSettingsSnapshot, String> {
    state.service.list_llm_providers().map_err(map_err)
}

#[tauri::command]
pub fn configure_llm_provider(
    state: State<'_, AppState>,
    input: ConfigureLlmProviderInput,
) -> Result<LlmProviderStatus, String> {
    state
        .service
        .configure_llm_provider(input)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_llm_provider_api_key(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<bool, String> {
    state
        .service
        .set_llm_provider_api_key(&provider_id, &api_key)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_llm_provider_api_key(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<bool, String> {
    state
        .service
        .clear_llm_provider_api_key(&provider_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_polish_profiles(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<Vec<PolishProfileSummary>, String> {
    state
        .service
        .list_polish_profiles(workspace_id.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn create_polish_profile(
    state: State<'_, AppState>,
    input: CreatePolishProfileInput,
) -> Result<PolishProfileSummary, String> {
    state
        .service
        .create_polish_profile(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn update_polish_profile(
    state: State<'_, AppState>,
    input: UpdatePolishProfileInput,
) -> Result<PolishProfileSummary, String> {
    state.service.update_polish_profile(input).map_err(map_err)
}

#[tauri::command]
pub fn delete_polish_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<(), String> {
    state
        .service
        .delete_polish_profile(&profile_id)
        .map_err(map_err)
}

#[tauri::command]
pub async fn run_polish_profile(
    state: State<'_, AppState>,
    request: RunPolishRequest,
) -> Result<RunPolishResult, String> {
    state
        .service
        .run_polish_profile(request, Utc::now())
        .await
        .map_err(map_err)
}

pub const MODEL_DOWNLOAD_PROGRESS_EVENT: &str = "vh://model-download-progress";

#[tauri::command]
pub fn get_transcription_engine_snapshot(
    state: State<'_, AppState>,
    workspace_id: String,
    capture_id: Option<String>,
) -> Result<vh_core::transcription::TranscriptionEngineSnapshot, String> {
    state
        .service
        .get_transcription_engine_snapshot(&workspace_id, capture_id.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn set_workspace_transcription_selection(
    state: State<'_, AppState>,
    workspace_id: String,
    selection: vh_core::transcription::TranscriptionTargetSelection,
) -> Result<vh_core::transcription::TranscriptionTargetSelection, String> {
    state
        .service
        .set_workspace_transcription_selection(&workspace_id, selection)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_capture_transcription_override(
    state: State<'_, AppState>,
    capture_id: String,
    selection: Option<vh_core::transcription::TranscriptionTargetSelection>,
) -> Result<Option<vh_core::transcription::TranscriptionTargetSelection>, String> {
    state
        .service
        .set_capture_transcription_override(&capture_id, selection)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_cloud_stt_api_key(
    state: State<'_, AppState>,
    provider: vh_core::transcription::CloudSttProvider,
    api_key: String,
) -> Result<bool, String> {
    state
        .service
        .set_cloud_stt_api_key(provider, &api_key)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_cloud_stt_api_key(
    state: State<'_, AppState>,
    provider: vh_core::transcription::CloudSttProvider,
) -> Result<bool, String> {
    state
        .service
        .clear_cloud_stt_api_key(provider)
        .map_err(map_err)
}

#[tauri::command]
pub async fn download_speech_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<vh_core::transcription::DiscoveredSpeechModel, String> {
    use tauri::Emitter;
    state
        .service
        .download_model_with_progress(&model_id, move |progress| {
            let _ = app.emit(MODEL_DOWNLOAD_PROGRESS_EVENT, progress);
        })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn enqueue_transcription_job(
    state: State<'_, AppState>,
    input: vh_core::transcription::EnqueueTranscriptionInput,
) -> Result<vh_core::transcription::TranscriptionJobSummary, String> {
    state
        .service
        .enqueue_transcription_job(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub async fn process_next_transcription_job(
    state: State<'_, AppState>,
) -> Result<vh_core::transcription::JobProcessOutcome, String> {
    state
        .service
        .process_next_transcription_job(Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn enqueue_and_run_transcription(
    state: State<'_, AppState>,
    input: vh_core::transcription::EnqueueTranscriptionInput,
) -> Result<vh_core::transcription::JobProcessOutcome, String> {
    let now = Utc::now();
    state
        .service
        .enqueue_transcription_job(input, now)
        .map_err(map_err)?;
    state
        .service
        .process_next_transcription_job(now)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_capture_streams(
    state: State<'_, AppState>,
) -> Result<Vec<DetectedAudioStream>, String> {
    state.service.list_capture_streams().await.map_err(map_err)
}

#[tauri::command]
pub async fn inspect_recording_setup(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<RecordingSetupProposal, String> {
    state
        .service
        .inspect_recording_setup(&workspace_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_recording_status(
    state: State<'_, AppState>,
) -> Result<RecordingSessionStatus, String> {
    state.service.get_recording_status().map_err(map_err)
}

#[tauri::command]
pub async fn start_recording_session(
    state: State<'_, AppState>,
    request: StartRecordingRequest,
) -> Result<RecordingSessionStatus, String> {
    state
        .service
        .start_recording_session(request, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn pause_recording_session(
    state: State<'_, AppState>,
) -> Result<RecordingSessionStatus, String> {
    state
        .service
        .pause_recording_session()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn resume_recording_session(
    state: State<'_, AppState>,
) -> Result<RecordingSessionStatus, String> {
    state
        .service
        .resume_recording_session()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn stop_recording_session(
    state: State<'_, AppState>,
) -> Result<StoppedRecordingResult, String> {
    state
        .service
        .stop_recording_session(Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn list_source_rules(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<SourceRule>, String> {
    state
        .service
        .list_source_rules(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_source_rule(
    state: State<'_, AppState>,
    input: UpsertSourceRuleInput,
) -> Result<SourceRule, String> {
    state
        .service
        .upsert_source_rule(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn toggle_source_rule(
    state: State<'_, AppState>,
    rule_id: String,
    enabled: bool,
) -> Result<SourceRule, String> {
    state
        .service
        .toggle_source_rule(&rule_id, enabled)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_source_rule(state: State<'_, AppState>, rule_id: String) -> Result<(), String> {
    state.service.delete_source_rule(&rule_id).map_err(map_err)
}

#[tauri::command]
pub fn get_telemetry(
    state: State<'_, AppState>,
    workspace_id: String,
    active_model: Option<String>,
) -> Result<TelemetrySnapshot, String> {
    state
        .service
        .get_telemetry(&workspace_id, active_model.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn get_harness_memory_snapshot(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<HarnessMemorySnapshot, String> {
    state
        .service
        .get_harness_memory_snapshot(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_memory_cards(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<HarnessVocabEntry>, String> {
    state
        .service
        .list_memory_cards(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_harness_vocab(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<HarnessVocabEntry>, String> {
    state
        .service
        .list_harness_vocab(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn confirm_memory_card(
    state: State<'_, AppState>,
    input: ConfirmMemoryCardInput,
) -> Result<ConfirmMemoryCardResult, String> {
    state
        .service
        .confirm_memory_card(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn ignore_memory_card(
    state: State<'_, AppState>,
    card_id: String,
) -> Result<HarnessVocabEntry, String> {
    state
        .service
        .ignore_memory_card(&card_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_harness_vocab(
    state: State<'_, AppState>,
    input: UpsertHarnessVocabInput,
) -> Result<HarnessVocabEntry, String> {
    state
        .service
        .upsert_harness_vocab(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_harness_vocab(
    state: State<'_, AppState>,
    vocab_id: String,
) -> Result<(), String> {
    state
        .service
        .delete_harness_vocab(&vocab_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn self_heal_workspace_vocab(
    state: State<'_, AppState>,
    vocab_id: String,
) -> Result<SelfHealReport, String> {
    state
        .service
        .self_heal_workspace_vocab(&vocab_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn revert_transcript_block_heal(
    state: State<'_, AppState>,
    block_id: String,
    heal_id: Option<String>,
) -> Result<TranscriptBlock, String> {
    state
        .service
        .revert_transcript_block_heal(&block_id, heal_id.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_workspace_context_sources(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<WorkspaceContextSource>, String> {
    state
        .service
        .list_workspace_context_sources(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn add_workspace_context_source(
    state: State<'_, AppState>,
    input: AddWorkspaceContextSourceInput,
) -> Result<WorkspaceContextSource, String> {
    state
        .service
        .add_workspace_context_source(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn toggle_workspace_context_source(
    state: State<'_, AppState>,
    source_id: String,
    enabled: bool,
) -> Result<WorkspaceContextSource, String> {
    state
        .service
        .toggle_workspace_context_source(&source_id, enabled)
        .map_err(map_err)
}

#[tauri::command]
pub fn remove_workspace_context_source(
    state: State<'_, AppState>,
    source_id: String,
) -> Result<(), String> {
    state
        .service
        .remove_workspace_context_source(&source_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn assemble_workspace_context(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<AssembledWorkspaceContext, String> {
    state
        .service
        .assemble_workspace_context(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn get_mcp_connector_status() -> Result<McpConnectorStatus, String> {
    vh_core::mcp::get_mcp_connector_status().map_err(map_err)
}

#[tauri::command]
pub fn install_claude_desktop_mcp() -> Result<McpConnectorStatus, String> {
    vh_core::mcp::install_claude_desktop_mcp().map_err(map_err)
}

#[tauri::command]
pub async fn list_calendar_view(
    state: State<'_, AppState>,
    workspace_id: String,
    horizon_days: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<UpcomingCalendarSnapshot, String> {
    state
        .service
        .list_calendar_view(
            &workspace_id,
            horizon_days.unwrap_or(7),
            force_refresh.unwrap_or(false),
            Utc::now(),
        )
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn import_ics_content(
    state: State<'_, AppState>,
    workspace_id: String,
    label: Option<String>,
    raw_ics: String,
) -> Result<CalendarSourceConfig, String> {
    state
        .service
        .import_ics_content(&workspace_id, label, &raw_ics, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn get_tracking_snapshot(
    state: State<'_, AppState>,
    workspace_id: String,
    capture_id: Option<String>,
) -> Result<WorkspaceTrackingSnapshot, String> {
    state
        .service
        .get_tracking_snapshot(&workspace_id, capture_id.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn update_tracking_settings(
    state: State<'_, AppState>,
    input: UpdateTrackingSettingsInput,
) -> Result<TrackingSettings, String> {
    state
        .service
        .update_tracking_settings(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub async fn analyze_capture_transcript(
    state: State<'_, AppState>,
    capture_id: String,
    use_llm: Option<bool>,
) -> Result<WorkspaceTrackingSnapshot, String> {
    state
        .service
        .analyze_capture_transcript(&capture_id, use_llm.unwrap_or(true), Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_project_track(
    state: State<'_, AppState>,
    workspace_id: String,
    name: String,
    status: String,
    progress_percent: u8,
    latest_outcome: String,
) -> Result<ProjectTrackSummary, String> {
    state
        .service
        .upsert_project_track(
            &workspace_id,
            &name,
            &status,
            progress_percent,
            &latest_outcome,
            Utc::now(),
        )
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_project_track(
    state: State<'_, AppState>,
    track_id: String,
) -> Result<(), String> {
    state
        .service
        .delete_project_track(&track_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn get_capture_workbench_prefs(
    state: State<'_, AppState>,
) -> Result<CaptureWorkbenchPrefs, String> {
    state
        .service
        .get_capture_workbench_prefs()
        .map_err(map_err)
}

#[tauri::command]
pub fn update_capture_workbench_prefs(
    state: State<'_, AppState>,
    prefs: CaptureWorkbenchPrefs,
) -> Result<CaptureWorkbenchPrefs, String> {
    let updated = state
        .service
        .update_capture_workbench_prefs(prefs)
        .map_err(map_err)?;
    crate::tray_and_trigger::set_minimize_to_tray_on_close(updated.minimize_to_tray_on_close);
    let _ = crate::tray_and_trigger::sync_linux_login_autostart(updated.launch_at_login);
    Ok(updated)
}

#[tauri::command]
pub async fn install_native_runtime(
    state: State<'_, AppState>,
) -> Result<vh_core::transcription::NativeRuntimeStatus, String> {
    state
        .service
        .install_native_runtime()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn warmup_transcription_model(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<vh_core::transcription::NativeRuntimeStatus, String> {
    state
        .service
        .warmup_transcription_model(&workspace_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_notion_config(state: State<'_, AppState>) -> Result<NotionConnectorConfig, String> {
    state.service.get_notion_config().map_err(map_err)
}

#[tauri::command]
pub fn update_notion_config(
    state: State<'_, AppState>,
    input: UpdateNotionConfigInput,
) -> Result<NotionConnectorConfig, String> {
    state
        .service
        .update_notion_config(input)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_notion_api_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<NotionConnectorConfig, String> {
    state
        .service
        .set_notion_api_key(&api_key)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_notion_api_key(
    state: State<'_, AppState>,
) -> Result<NotionConnectorConfig, String> {
    state.service.clear_notion_api_key().map_err(map_err)
}

#[tauri::command]
pub async fn test_notion_connection(
    state: State<'_, AppState>,
) -> Result<NotionConnectionTestResult, String> {
    state
        .service
        .test_notion_connection()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn export_capture_to_notion(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<NotionExportResult, String> {
    state
        .service
        .export_capture_to_notion(&capture_id, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_audio_input_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioInputDevice>, String> {
    state
        .service
        .list_audio_input_devices()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_audio_output_devices(
    state: State<'_, AppState>,
) -> Result<Vec<vh_core::traits::AudioOutputDevice>, String> {
    state
        .service
        .list_audio_output_devices()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_virtual_output_status(
    state: State<'_, AppState>,
) -> Result<vh_core::pipewire_virtual_sink::VirtualOutputStatus, String> {
    state.service.get_virtual_output_status().map_err(map_err)
}

#[tauri::command]
pub async fn update_virtual_output_config(
    state: State<'_, AppState>,
    config: vh_core::pipewire_virtual_sink::VirtualOutputConfig,
) -> Result<vh_core::pipewire_virtual_sink::VirtualOutputStatus, String> {
    state
        .service
        .update_virtual_output_config(config)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn set_google_calendar_token(
    state: State<'_, AppState>,
    token: String,
) -> Result<(), String> {
    state
        .service
        .set_google_calendar_token(&token)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_google_calendar_token(state: State<'_, AppState>) -> Result<(), String> {
    state
        .service
        .clear_google_calendar_token()
        .map_err(map_err)
}

#[tauri::command]
pub fn set_outlook_calendar_token(
    state: State<'_, AppState>,
    token: String,
) -> Result<(), String> {
    state
        .service
        .set_outlook_calendar_token(&token)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_outlook_calendar_token(state: State<'_, AppState>) -> Result<(), String> {
    state
        .service
        .clear_outlook_calendar_token()
        .map_err(map_err)
}

// ============================================================================
// v1.4 / v1.5 — Unified Hub, Commitments, Daily Scrub, Private Notes, Recap
// ============================================================================

#[tauri::command]
pub fn get_workspace_hub(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<WorkspaceHubSnapshot, String> {
    state
        .service
        .get_workspace_hub(&workspace_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_person(
    state: State<'_, AppState>,
    input: UpsertPersonInput,
) -> Result<PersonHubSummary, String> {
    state
        .service
        .upsert_person(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_project(
    state: State<'_, AppState>,
    input: UpsertProjectInput,
) -> Result<ProjectHubSummary, String> {
    state
        .service
        .upsert_project(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn link_capture_to_project(
    state: State<'_, AppState>,
    capture_id: String,
    project_id: String,
) -> Result<(), String> {
    state
        .service
        .link_capture_to_project(&capture_id, &project_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_commitment(
    state: State<'_, AppState>,
    input: UpsertCommitmentInput,
) -> Result<CommitmentItem, String> {
    state
        .service
        .upsert_commitment(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn update_commitment_status(
    state: State<'_, AppState>,
    commitment_id: String,
    status: String,
    new_deadline_at: Option<String>,
) -> Result<CommitmentItem, String> {
    state
        .service
        .update_commitment_status(&commitment_id, &status, new_deadline_at, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_commitments(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<CommitmentItem>, String> {
    state
        .service
        .list_commitments(&workspace_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn extract_commitments_locally_for_capture(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<Vec<CommitmentItem>, String> {
    state
        .service
        .extract_commitments_locally_for_capture(&capture_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn get_private_note(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<PrivateNoteRecord, String> {
    state
        .service
        .get_private_note(&capture_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_private_note(
    state: State<'_, AppState>,
    capture_id: String,
    content_md: String,
) -> Result<PrivateNoteRecord, String> {
    state
        .service
        .upsert_private_note(&capture_id, &content_md, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn generate_client_recap(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<ClientRecapDraft, String> {
    state
        .service
        .generate_client_recap(&capture_id, Utc::now())
        .map_err(map_err)
}

// ============================================================================
// Always-On Call Listener & Native Desktop Notifications
// ============================================================================

#[tauri::command]
pub fn get_listener_config(state: State<'_, AppState>) -> Result<ListenerConfig, String> {
    state.service.get_listener_config().map_err(map_err)
}

#[tauri::command]
pub fn update_listener_config(
    state: State<'_, AppState>,
    config: ListenerConfig,
) -> Result<ListenerConfig, String> {
    state
        .service
        .update_listener_config(config)
        .map_err(map_err)
}

#[tauri::command]
pub async fn poll_call_listener(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Option<CallDetectionProposal>, String> {
    state
        .service
        .poll_call_listener(&workspace_id, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn send_desktop_notification(title: String, body: String) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let status = std::process::Command::new("notify-send")
            .args([
                "--app-name=Voice Harness",
                "--expire-time=6000",
                &title,
                &body,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        Ok(status.is_ok())
    }
    #[cfg(target_os = "macos")]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            esc(&body),
            esc(&title)
        );
        let status = std::process::Command::new("osascript")
            .args(["-e", &script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        return Ok(status.is_ok());
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (title, body);
        return Ok(false);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (title, body);
        Ok(false)
    }
}

// ============================================================================
// On-Device Local Polishing LLM (`llama-server`) & PII Pseudonymizer
// ============================================================================

#[tauri::command]
pub fn get_local_llm_status(state: State<'_, AppState>) -> Result<LocalLlmStatusSnapshot, String> {
    state.service.get_local_llm_status().map_err(map_err)
}

#[tauri::command]
pub fn update_local_llm_config(
    state: State<'_, AppState>,
    config: LocalLlmConfig,
) -> Result<LocalLlmStatusSnapshot, String> {
    state
        .service
        .update_local_llm_config(config)
        .map_err(map_err)
}

#[tauri::command]
pub fn apply_setup_profile(
    state: State<'_, AppState>,
    workspace_id: String,
    profile: SetupProfileMode,
) -> Result<LocalLlmStatusSnapshot, String> {
    state
        .service
        .apply_setup_profile(&workspace_id, profile)
        .map_err(map_err)
}

#[tauri::command]
pub async fn install_local_llm_runtime(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalLlmStatusSnapshot, String> {
    state
        .service
        .install_local_llm_runtime_with_progress(move |progress| {
            let _ = app.emit(LOCAL_LLM_DOWNLOAD_PROGRESS_EVENT, progress);
        })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn download_local_llm_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<LocalLlmStatusSnapshot, String> {
    state
        .service
        .download_local_llm_model_with_progress(&model_id, move |progress| {
            let _ = app.emit(LOCAL_LLM_DOWNLOAD_PROGRESS_EVENT, progress);
        })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn pseudonymize_capture_for_handoff(
    state: State<'_, AppState>,
    capture_id: String,
    known_names: Option<Vec<String>>,
) -> Result<PseudonymizeResult, String> {
    let names = known_names.unwrap_or_default();
    state
        .service
        .pseudonymize_capture_for_handoff(&capture_id, &names, Utc::now())
        .map_err(map_err)
}

// ============================================================================
// v1.6 — GitHub Release Updater
// ============================================================================

#[tauri::command]
pub async fn check_for_app_update(state: State<'_, AppState>) -> Result<AppUpdateInfo, String> {
    state
        .service
        .check_for_app_update(None, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn download_app_update_asset(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    info: AppUpdateInfo,
) -> Result<DownloadedUpdateBundle, String> {
    state
        .service
        .download_app_update_asset_with_progress(&info, move |progress| {
            let _ = app.emit(UPDATE_DOWNLOAD_PROGRESS_EVENT, progress);
        })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn apply_and_relaunch_app_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    info: AppUpdateInfo,
) -> Result<ApplyUpdateOutcome, String> {
    let app_for_dl = app.clone();
    let bundle = state
        .service
        .download_app_update_asset_with_progress(&info, move |progress| {
            let _ = app_for_dl.emit(UPDATE_DOWNLOAD_PROGRESS_EVENT, progress);
        })
        .await
        .map_err(map_err)?;

    let outcome = state
        .service
        .apply_downloaded_update_for_relaunch(&bundle)
        .await
        .map_err(map_err)?;

    if outcome.will_relaunch {
        let _ = app.emit(
            UPDATE_DOWNLOAD_PROGRESS_EVENT,
            vh_core::updater::UpdateDownloadProgress {
                version: outcome.version.clone(),
                bytes_downloaded: bundle.bytes_downloaded,
                total_bytes: Some(bundle.bytes_downloaded),
                percent: 100.0,
                bytes_per_sec: 0,
                phase: "relaunching".to_string(),
            },
        );
        crate::tray_and_trigger::release_single_instance_for_relaunch();
        execute_relaunch_for_outcome(&outcome).map_err(map_err)?;
        let app_exit = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(180));
            app_exit.exit(0);
        });
    }

    Ok(outcome)
}

// ============================================================================
// v1.6 — Personal Review Mode, Rituals & Calendar Deadline Push
// ============================================================================

#[tauri::command]
pub fn get_ritual_review_config(
    state: State<'_, AppState>,
) -> Result<RitualAndReviewConfig, String> {
    state.service.get_ritual_review_config().map_err(map_err)
}

#[tauri::command]
pub fn update_ritual_review_config(
    state: State<'_, AppState>,
    config: RitualAndReviewConfig,
) -> Result<RitualAndReviewConfig, String> {
    state
        .service
        .update_ritual_review_config(config)
        .map_err(map_err)
}

#[tauri::command]
pub fn get_weekly_review(
    state: State<'_, AppState>,
    workspace_id: String,
    period_days: Option<u32>,
) -> Result<WeeklyReviewSnapshot, String> {
    state
        .service
        .get_weekly_review(&workspace_id, period_days.unwrap_or(7), Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn submit_ritual_dump(
    state: State<'_, AppState>,
    workspace_id: String,
    kind: String,
    raw_text: String,
    capture_id: Option<String>,
) -> Result<SubmitRitualResult, String> {
    state
        .service
        .submit_ritual_dump(&workspace_id, &kind, &raw_text, capture_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn list_ritual_entries(
    state: State<'_, AppState>,
    workspace_id: String,
    limit: Option<usize>,
) -> Result<Vec<RitualEntryRecord>, String> {
    state
        .service
        .list_ritual_entries(&workspace_id, limit.unwrap_or(20))
        .map_err(map_err)
}

#[tauri::command]
pub async fn push_commitment_to_calendar(
    state: State<'_, AppState>,
    commitment_id: String,
    preferred_provider: Option<String>,
) -> Result<CalendarDeadlinePushResult, String> {
    state
        .service
        .push_commitment_to_calendar(&commitment_id, preferred_provider.as_deref(), None, Utc::now())
        .await
        .map_err(map_err)
}

// ============================================================================
// v1.6 — GitHub Repo Context & Floating Voicey Companion
// ============================================================================

#[tauri::command]
pub fn set_github_context_token(
    state: State<'_, AppState>,
    token: String,
) -> Result<(), String> {
    state
        .service
        .set_github_context_token(&token)
        .map_err(map_err)
}

#[tauri::command]
pub fn clear_github_context_token(state: State<'_, AppState>) -> Result<(), String> {
    state.service.clear_github_context_token().map_err(map_err)
}

#[tauri::command]
pub fn get_github_context_snapshot(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<GitHubContextSnapshot, String> {
    state
        .service
        .get_github_context_snapshot(&workspace_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn link_github_repo(
    state: State<'_, AppState>,
    workspace_id: String,
    owner_repo: String,
    project_id: Option<String>,
) -> Result<LinkedGitHubRepo, String> {
    state
        .service
        .link_github_repo(&workspace_id, &owner_repo, project_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn unlink_github_repo(state: State<'_, AppState>, repo_id: String) -> Result<(), String> {
    state.service.unlink_github_repo(&repo_id).map_err(map_err)
}

#[tauri::command]
pub async fn sync_github_repo(
    state: State<'_, AppState>,
    workspace_id: String,
    repo_id: String,
) -> Result<Vec<GitHubCachedItem>, String> {
    state
        .service
        .sync_github_repo(&workspace_id, &repo_id, None, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn match_live_context_for_text(
    state: State<'_, AppState>,
    workspace_id: String,
    text: String,
    active_attendees: Option<Vec<String>>,
    current_user_login: Option<String>,
    exclude_capture_id: Option<String>,
) -> Result<Vec<LiveContextCard>, String> {
    let attendees = active_attendees.unwrap_or_default();
    state
        .service
        .match_live_context_for_text(
            &workspace_id,
            &text,
            &attendees,
            current_user_login.as_deref(),
            exclude_capture_id.as_deref(),
        )
        .map_err(map_err)
}

#[tauri::command]
pub fn get_voicey_prefs(state: State<'_, AppState>) -> Result<VoiceyCompanionPrefs, String> {
    state.service.get_voicey_prefs().map_err(map_err)
}

#[tauri::command]
pub fn update_voicey_prefs(
    state: State<'_, AppState>,
    prefs: VoiceyCompanionPrefs,
) -> Result<VoiceyCompanionPrefs, String> {
    state.service.update_voicey_prefs(prefs).map_err(map_err)
}

// ============================================================================
// v1.7 — Hybrid Notes, Wayland Dictation Paste & Self-Improving Skill Engine
// ============================================================================

#[tauri::command]
pub fn update_capture_meeting_notes(
    state: State<'_, AppState>,
    capture_id: String,
    content_md: String,
) -> Result<CaptureDetail, String> {
    state
        .service
        .update_capture_meeting_notes(&capture_id, &content_md)
        .map_err(map_err)
}

#[tauri::command]
pub fn snapshot_pre_meeting_notes(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<(), String> {
    state
        .service
        .snapshot_pre_meeting_notes(&capture_id)
        .map_err(map_err)
}

#[tauri::command]
pub async fn paste_dictated_text(
    text: String,
    style: Option<String>,
) -> Result<DictationPasteResult, String> {
    let parsed = PasteShortcutStyle::from_pref(style.as_deref().unwrap_or("ctrl_v"));
    tauri::async_runtime::spawn_blocking(move || run_wayland_paste(&text, parsed))
        .await
        .map_err(|e| format!("Paste worker panicked: {e}"))
}

#[tauri::command]
pub fn get_wayland_dictate_keybind_snippets() -> Result<WaylandKeybindSnippets, String> {
    let bin_hint = env::var("APPIMAGE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "voice-harness".to_string());
    Ok(build_wayland_dictate_keybind_snippets(&bin_hint))
}

#[tauri::command]
pub fn list_harness_skills(
    state: State<'_, AppState>,
    workspace_id: String,
    status_filter: Option<String>,
) -> Result<HarnessSkillsSnapshot, String> {
    state
        .service
        .list_harness_skills(&workspace_id, status_filter.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn update_skills_prefs(
    state: State<'_, AppState>,
    prefs: SkillsPrefs,
) -> Result<SkillsPrefs, String> {
    state.service.update_skills_prefs(prefs).map_err(map_err)
}

#[tauri::command]
pub fn upsert_harness_skill(
    state: State<'_, AppState>,
    input: UpsertHarnessSkillInput,
) -> Result<HarnessSkill, String> {
    state
        .service
        .upsert_harness_skill(input, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn set_harness_skill_status(
    state: State<'_, AppState>,
    skill_id: String,
    status: SkillStatus,
    pinned: Option<bool>,
) -> Result<HarnessSkill, String> {
    state
        .service
        .set_harness_skill_status(&skill_id, status, pinned, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_harness_skill(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<(), String> {
    state
        .service
        .delete_harness_skill(&skill_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn rollback_harness_skill(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<HarnessSkill, String> {
    state
        .service
        .rollback_harness_skill(&skill_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn mine_harness_skills(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<SkillMiningReport, String> {
    state
        .service
        .mine_harness_skills(&workspace_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn compact_harness_skills(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<SkillCompactionReport, String> {
    state
        .service
        .compact_harness_skills(&workspace_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn record_skill_feedback(
    state: State<'_, AppState>,
    skill_id: String,
    capture_id: String,
    stage: String,
    feedback: i32,
) -> Result<HarnessSkill, String> {
    state
        .service
        .record_skill_feedback(&skill_id, &capture_id, &stage, feedback, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn apply_skill_glossary_to_capture(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<SkillGlossaryApplyReport, String> {
    state
        .service
        .apply_skill_glossary_to_capture(&capture_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn test_match_skills_for_capture(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<Vec<MatchedSkill>, String> {
    state
        .service
        .test_match_skills_for_capture(&capture_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn export_skill_markdown(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<String, String> {
    state
        .service
        .export_skill_markdown(&skill_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn import_skill_markdown(
    state: State<'_, AppState>,
    workspace_id: String,
    raw_md: String,
) -> Result<HarnessSkill, String> {
    state
        .service
        .import_skill_markdown(&workspace_id, &raw_md, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub async fn refine_harness_skill_llm(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<HarnessSkill, String> {
    state
        .service
        .refine_harness_skill_llm(&skill_id, Utc::now())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn refresh_project_rolling_brief(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectHubSummary, String> {
    state
        .service
        .refresh_project_rolling_brief(&project_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn set_tray_recording_state(app: tauri::AppHandle, state: String) -> Result<(), String> {
    crate::tray_and_trigger::update_tray_recording_state(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn auto_tag_and_classify_capture(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<vh_core::tracking::AutoTagClassificationReport, String> {
    state
        .service
        .auto_tag_and_classify_capture(&capture_id, Utc::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn build_notion_ready_markdown(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<vh_core::export::NotionReadyExport, String> {
    state
        .service
        .build_notion_ready_markdown(&capture_id, Utc::now())
        .map_err(map_err)
}

pub fn start_sync_watcher_for_workspace(
    app: tauri::AppHandle,
    service: VhService,
    workspace_id: String,
) -> Option<vh_core::sync::SyncWatcherHandle> {
    let last_run = std::sync::Arc::new(Mutex::new(None::<std::time::Instant>));
    let svc_cb = service.clone();
    let ws_cb = workspace_id.clone();
    service
        .watch_workspace_sync_folder(&workspace_id, move || {
            let debounce = VhService::sync_debounce_interval();
            if let Ok(mut guard) = last_run.lock() {
                let now = std::time::Instant::now();
                if let Some(prev) = *guard {
                    if now.duration_since(prev) < debounce {
                        return;
                    }
                }
                *guard = Some(now);
            }
            let svc_run = svc_cb.clone();
            let ws_run = ws_cb.clone();
            let app_run = app.clone();
            std::thread::spawn(move || {
                if let Ok(rep) = svc_run.run_sync_now(&ws_run) {
                    if rep.pulled_ops > 0 {
                        let _ = app_run.emit(SYNC_UPDATED_EVENT, &rep);
                    }
                }
            });
        })
        .ok()
        .flatten()
}

#[tauri::command]
pub fn get_sync_status(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<vh_core::sync::SyncStatusSnapshot, String> {
    state.service.get_sync_status(&workspace_id).map_err(map_err)
}

#[tauri::command]
pub fn configure_sync(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    input: vh_core::sync::ConfigureSyncInput,
) -> Result<vh_core::sync::SyncStatusSnapshot, String> {
    let ws_id = input.workspace_id.clone();
    let snap = state.service.configure_sync(input).map_err(map_err)?;
    let next_watcher = if snap.enabled && snap.auto_watch && snap.has_sync_key {
        start_sync_watcher_for_workspace(app, state.service.clone(), ws_id)
    } else {
        None
    };
    if let Ok(mut guard) = state._sync_watcher.lock() {
        *guard = next_watcher;
    }
    Ok(snap)
}

#[tauri::command]
pub fn run_sync_now(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<vh_core::sync::SyncRunReport, String> {
    let report = state.service.run_sync_now(&workspace_id).map_err(map_err)?;
    if report.pulled_ops > 0 {
        let _ = app.emit(SYNC_UPDATED_EVENT, &report);
    }
    Ok(report)
}

#[tauri::command]
pub fn clear_sync_key(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<vh_core::sync::SyncStatusSnapshot, String> {
    if let Ok(mut guard) = state._sync_watcher.lock() {
        *guard = None;
    }
    state.service.clear_sync_key(&workspace_id).map_err(map_err)
}

#[tauri::command]
pub fn fetch_synced_audio_blob(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<vh_core::sync::SyncBlobFetchResult, String> {
    state
        .service
        .fetch_synced_audio_blob(&capture_id)
        .map_err(map_err)
}

// ============================================================================
// v2.1 — Contextual Companion Pill & Detachable Live Scratchpad
// ============================================================================

#[tauri::command]
pub fn sync_companion_pill(app: tauri::AppHandle, visible: bool) -> Result<(), String> {
    crate::companion_windows::sync_companion_pill(&app, visible)
}

#[tauri::command]
pub fn open_live_scratchpad(app: tauri::AppHandle) -> Result<(), String> {
    crate::companion_windows::open_live_scratchpad(&app)
}

#[tauri::command]
pub fn hide_live_scratchpad(app: tauri::AppHandle) -> Result<(), String> {
    crate::companion_windows::hide_live_scratchpad(&app)
}

#[tauri::command]
pub fn publish_companion_state(
    app: tauri::AppHandle,
    payload: serde_json::Value,
) -> Result<(), String> {
    crate::companion_windows::publish_companion_state(&app, payload)
}

#[tauri::command]
pub fn get_companion_state() -> Result<Option<serde_json::Value>, String> {
    Ok(crate::companion_windows::load_companion_state())
}

#[tauri::command]
pub fn dispatch_companion_action(
    app: tauri::AppHandle,
    action: serde_json::Value,
) -> Result<(), String> {
    crate::companion_windows::dispatch_companion_action(&app, action)
}
