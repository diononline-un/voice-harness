use chrono::Utc;
use std::sync::Mutex;
use tauri::State;
use vh_core::http_range::BackgroundMediaServer;
use vh_core::media::{IngestMediaRequest, IngestMediaResult, MediaProbeResult};
use vh_core::models::{
    AppearanceState, Area, CaptureDetail, CaptureFilter, GroupedArchiveView, NewCaptureInput,
    PolishOutputSummary, TaskItem, TranscriptBlock, UpdateAppearanceInput, WorkbenchBootstrap,
    WorkspaceSummary,
};
use vh_core::retention::{
    AreaRetentionPolicy, ManualCleanupMode, ManualCleanupOutcome, RetentionSweepReport,
};
use vh_core::{ThemeWatcherHandle, VhService};

pub struct AppState {
    pub service: VhService,
    pub _theme_watcher: Mutex<Option<ThemeWatcherHandle>>,
    pub media_server: BackgroundMediaServer,
}

impl AppState {
    pub fn new(service: VhService, watcher: Option<ThemeWatcherHandle>) -> Self {
        let media_server = BackgroundMediaServer::start(service.clone())
            .expect("start loopback 127.0.0.1 HTTP 206 media streaming server");
        Self {
            service,
            _theme_watcher: Mutex::new(watcher),
            media_server,
        }
    }
}

fn map_err(err: vh_core::VhError) -> String {
    err.to_string()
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
