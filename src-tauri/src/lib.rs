pub mod commands;
pub mod companion_windows;
pub mod paste;
pub mod tray_and_trigger;
pub mod webkit_renderer;

use commands::AppState;
use std::env;
use std::path::PathBuf;
use tauri::{Emitter, Manager};
use vh_core::VhService;

pub const THEME_CSS_EVENT: &str = "vh://theme-css-updated";

/// Resolves XDG-compliant `(db_path, config_dir)` for Voice Harness.
/// `config_dir` resolves to `~/.config/voice-harness` (or `$XDG_CONFIG_HOME/voice-harness`)
/// so `~/.config/voice-harness/theme.css` is loaded and watched automatically.
pub fn resolve_app_paths(
    xdg_config_home: Option<&str>,
    xdg_data_home: Option<&str>,
    home_dir: Option<&str>,
) -> (PathBuf, PathBuf) {
    let base_home = home_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);

    let config_root = xdg_config_home
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| base_home.join(".config"));
    let config_dir = config_root.join("voice-harness");

    let data_root = xdg_data_home
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| base_home.join(".local").join("share"));
    let db_path = data_root.join("voice-harness").join("archive.db");

    (db_path, config_dir)
}

/// Resolves platform-idiomatic `(db_path, config_dir)` across Linux, macOS, and Windows.
pub fn resolve_platform_app_paths(
    os: &str,
    xdg_config_home: Option<&str>,
    xdg_data_home: Option<&str>,
    home_dir: Option<&str>,
    appdata: Option<&str>,
    localappdata: Option<&str>,
) -> (PathBuf, PathBuf) {
    let base_home = home_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    match os {
        "macos" => {
            let support = base_home
                .join("Library")
                .join("Application Support")
                .join("voice-harness");
            (support.join("archive.db"), support)
        }
        "windows" => {
            let cfg_root = appdata
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| base_home.join("AppData").join("Roaming"));
            let data_root = localappdata
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| base_home.join("AppData").join("Local"));
            (
                data_root.join("voice-harness").join("archive.db"),
                cfg_root.join("voice-harness"),
            )
        }
        _ => resolve_app_paths(xdg_config_home, xdg_data_home, home_dir),
    }
}

pub fn run_mcp() -> vh_core::VhResult<()> {
    let xdg_cfg = env::var("XDG_CONFIG_HOME").ok();
    let xdg_data = env::var("XDG_DATA_HOME").ok();
    let home = env::var("HOME").or_else(|_| env::var("USERPROFILE")).ok();
    let appdata = env::var("APPDATA").ok();
    let localappdata = env::var("LOCALAPPDATA").ok();
    let (db_path, config_dir) = resolve_platform_app_paths(
        env::consts::OS,
        xdg_cfg.as_deref(),
        xdg_data.as_deref(),
        home.as_deref(),
        appdata.as_deref(),
        localappdata.as_deref(),
    );
    let service = VhService::open(&db_path, &config_dir)?;
    let _ = service.ensure_seeded(chrono::Utc::now())?;
    vh_core::mcp::run_mcp_stdio(service)
}

fn install_crash_log_panic_hook() {
    let xdg_cfg = env::var("XDG_CONFIG_HOME").ok();
    let xdg_data = env::var("XDG_DATA_HOME").ok();
    let home = env::var("HOME").or_else(|_| env::var("USERPROFILE")).ok();
    let appdata = env::var("APPDATA").ok();
    let localappdata = env::var("LOCALAPPDATA").ok();
    let (_, config_dir) = resolve_platform_app_paths(
        env::consts::OS,
        xdg_cfg.as_deref(),
        xdg_data.as_deref(),
        home.as_deref(),
        appdata.as_deref(),
        localappdata.as_deref(),
    );
    let crash_log_path = config_dir.join("crash.log");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let timestamp = chrono::Utc::now().to_rfc3339();
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let backtrace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "[{timestamp}] PANIC thread={thread_name} location={location}\nmessage={payload}\nbacktrace:\n{backtrace}\n---\n"
        );
        if let Some(parent) = crash_log_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&crash_log_path)
        {
            use std::io::Write;
            let _ = file.write_all(entry.as_bytes());
        }
        default_hook(info);
    }));
}

pub fn run() {
    install_crash_log_panic_hook();
    webkit_renderer::apply_linux_wayland_webkit_safeguard();
    webkit_renderer::apply_linux_gstreamer_appimage_safeguard();

    tauri::Builder::default()
        .setup(|app| {
            let xdg_cfg = env::var("XDG_CONFIG_HOME").ok();
            let xdg_data = env::var("XDG_DATA_HOME").ok();
            let home = env::var("HOME").or_else(|_| env::var("USERPROFILE")).ok();
            let appdata = env::var("APPDATA").ok();
            let localappdata = env::var("LOCALAPPDATA").ok();
            let (db_path, config_dir) = resolve_platform_app_paths(
                env::consts::OS,
                xdg_cfg.as_deref(),
                xdg_data.as_deref(),
                home.as_deref(),
                appdata.as_deref(),
                localappdata.as_deref(),
            );

            let service = VhService::open(&db_path, &config_dir)
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
            let _ = service.enable_native_local_asr(true);
            let prefs = service.get_capture_workbench_prefs().unwrap_or_default();
            tray_and_trigger::set_minimize_to_tray_on_close(prefs.minimize_to_tray_on_close);

            let app_handle = app.handle().clone();
            let watcher = service
                .watch_theme_css(move |updated_css| {
                    let _ = app_handle.emit(THEME_CSS_EVENT, updated_css);
                })
                .ok();

            let app_state = AppState::new(service.clone(), watcher);
            if let Ok(boot_ws) = service.list_workspaces() {
                if let Some(first_ws) = boot_ws.first() {
                    if let Ok(st) = service.get_sync_status(&first_ws.id) {
                        if st.enabled && st.auto_watch && st.has_sync_key {
                            let sw = commands::start_sync_watcher_for_workspace(
                                app.handle().clone(),
                                service.clone(),
                                first_ws.id.clone(),
                            );
                            if let Ok(mut guard) = app_state._sync_watcher.lock() {
                                *guard = sw;
                            }
                        }
                    }
                }
            }
            app.manage(app_state);

            tray_and_trigger::start_control_socket_listener(app.handle().clone());
            tray_and_trigger::install_sigusr2_trigger(app.handle().clone());
            let _ = tray_and_trigger::setup_system_tray(app);

            let service_for_vo = service.clone();
            if let Ok(vo_cfg) = service_for_vo.get_virtual_output_config() {
                if vo_cfg.enabled {
                    tauri::async_runtime::spawn(async move {
                        let _ = service_for_vo.update_virtual_output_config(vo_cfg).await;
                    });
                }
            }

            let args: Vec<String> = env::args().collect();
            if tray_and_trigger::has_start_hidden_flag(&args) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            #[cfg(target_os = "linux")]
            {
                let config_dir_for_promote = config_dir.clone();
                let _ = std::thread::Builder::new()
                    .name("vh-update-promote".into())
                    .spawn(move || {
                        let _ = vh_core::updater::promote_running_update_appimage_if_needed(
                            &config_dir_for_promote,
                        );
                    });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if companion_windows::is_companion_window_label(window.label()) {
                    if !crate::tray_and_trigger::is_app_quitting() {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                } else if crate::tray_and_trigger::should_hide_on_window_close() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap_workbench,
            commands::list_workspaces,
            commands::create_workspace,
            commands::set_active_workspace,
            commands::list_grouped_archive,
            commands::get_capture_detail,
            commands::create_capture,
            commands::update_capture_title,
            commands::delete_capture,
            commands::update_capture_organization,
            commands::set_capture_pinned,
            commands::attach_tag,
            commands::detach_tag,
            commands::list_workspace_tags,
            commands::update_transcript_block_text,
            commands::split_transcript_block,
            commands::merge_transcript_blocks,
            commands::rename_speaker,
            commands::merge_speakers,
            commands::upsert_editor_note,
            commands::delete_editor_note,
            commands::search_workspace,
            commands::export_capture,
            commands::export_workspace,
            commands::run_starter_polish,
            commands::toggle_task,
            commands::list_workspace_open_tasks,
            commands::get_appearance,
            commands::update_appearance,
            commands::list_upcoming_calendar,
            commands::set_maton_api_key,
            commands::clear_maton_api_key,
            commands::upsert_calendar_source,
            commands::remove_calendar_source,
            commands::prepare_capture_from_event,
            commands::get_media_stream_url,
            commands::probe_media_file,
            commands::ingest_media_file,
            commands::list_retention_policies,
            commands::update_retention_policy,
            commands::run_retention_sweep,
            commands::manual_cleanup_capture,
            commands::list_llm_providers,
            commands::configure_llm_provider,
            commands::set_llm_provider_api_key,
            commands::clear_llm_provider_api_key,
            commands::list_polish_profiles,
            commands::create_polish_profile,
            commands::update_polish_profile,
            commands::delete_polish_profile,
            commands::run_polish_profile,
            commands::get_transcription_engine_snapshot,
            commands::set_workspace_transcription_selection,
            commands::set_capture_transcription_override,
            commands::set_cloud_stt_api_key,
            commands::clear_cloud_stt_api_key,
            commands::download_speech_model,
            commands::enqueue_transcription_job,
            commands::process_next_transcription_job,
            commands::enqueue_and_run_transcription,
            commands::list_capture_streams,
            commands::inspect_recording_setup,
            commands::get_recording_status,
            commands::start_recording_session,
            commands::pause_recording_session,
            commands::resume_recording_session,
            commands::stop_recording_session,
            commands::list_source_rules,
            commands::upsert_source_rule,
            commands::toggle_source_rule,
            commands::delete_source_rule,
            commands::get_telemetry,
            commands::get_harness_memory_snapshot,
            commands::list_memory_cards,
            commands::list_harness_vocab,
            commands::confirm_memory_card,
            commands::ignore_memory_card,
            commands::upsert_harness_vocab,
            commands::delete_harness_vocab,
            commands::self_heal_workspace_vocab,
            commands::revert_transcript_block_heal,
            commands::list_workspace_context_sources,
            commands::add_workspace_context_source,
            commands::toggle_workspace_context_source,
            commands::remove_workspace_context_source,
            commands::assemble_workspace_context,
            commands::get_mcp_connector_status,
            commands::install_claude_desktop_mcp,
            commands::list_calendar_view,
            commands::import_ics_content,
            commands::get_tracking_snapshot,
            commands::update_tracking_settings,
            commands::analyze_capture_transcript,
            commands::upsert_project_track,
            commands::delete_project_track,
            commands::get_capture_workbench_prefs,
            commands::update_capture_workbench_prefs,
            commands::install_native_runtime,
            commands::warmup_transcription_model,
            commands::get_notion_config,
            commands::update_notion_config,
            commands::set_notion_api_key,
            commands::clear_notion_api_key,
            commands::test_notion_connection,
            commands::export_capture_to_notion,
            commands::list_audio_input_devices,
            commands::set_google_calendar_token,
            commands::clear_google_calendar_token,
            commands::set_outlook_calendar_token,
            commands::clear_outlook_calendar_token,
            commands::get_workspace_hub,
            commands::upsert_person,
            commands::upsert_project,
            commands::link_capture_to_project,
            commands::upsert_commitment,
            commands::update_commitment_status,
            commands::list_commitments,
            commands::extract_commitments_locally_for_capture,
            commands::get_private_note,
            commands::upsert_private_note,
            commands::generate_client_recap,
            commands::get_listener_config,
            commands::update_listener_config,
            commands::poll_call_listener,
            commands::send_desktop_notification,
            commands::get_local_llm_status,
            commands::update_local_llm_config,
            commands::apply_setup_profile,
            commands::install_local_llm_runtime,
            commands::download_local_llm_model,
            commands::pseudonymize_capture_for_handoff,
            commands::check_for_app_update,
            commands::download_app_update_asset,
            commands::get_ritual_review_config,
            commands::update_ritual_review_config,
            commands::get_weekly_review,
            commands::submit_ritual_dump,
            commands::list_ritual_entries,
            commands::push_commitment_to_calendar,
            commands::set_github_context_token,
            commands::clear_github_context_token,
            commands::get_github_context_snapshot,
            commands::link_github_repo,
            commands::unlink_github_repo,
            commands::sync_github_repo,
            commands::match_live_context_for_text,
            commands::get_voicey_prefs,
            commands::update_voicey_prefs,
            commands::update_capture_meeting_notes,
            commands::snapshot_pre_meeting_notes,
            commands::apply_and_relaunch_app_update,
            commands::paste_dictated_text,
            commands::get_wayland_dictate_keybind_snippets,
            commands::list_harness_skills,
            commands::update_skills_prefs,
            commands::upsert_harness_skill,
            commands::set_harness_skill_status,
            commands::delete_harness_skill,
            commands::rollback_harness_skill,
            commands::mine_harness_skills,
            commands::compact_harness_skills,
            commands::record_skill_feedback,
            commands::apply_skill_glossary_to_capture,
            commands::test_match_skills_for_capture,
            commands::export_skill_markdown,
            commands::import_skill_markdown,
            commands::refine_harness_skill_llm,
            commands::refresh_project_rolling_brief,
            commands::set_tray_recording_state,
            commands::auto_tag_and_classify_capture,
            commands::build_notion_ready_markdown,
            commands::list_audio_output_devices,
            commands::get_virtual_output_status,
            commands::update_virtual_output_config,
            commands::get_sync_status,
            commands::configure_sync,
            commands::run_sync_now,
            commands::clear_sync_key,
            commands::fetch_synced_audio_blob,
            commands::sync_companion_pill,
            commands::open_live_scratchpad,
            commands::hide_live_scratchpad,
            commands::publish_companion_state,
            commands::get_companion_state,
            commands::dispatch_companion_action,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Voice Harness Tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                companion_windows::hide_all_companion_windows(app_handle);
                vh_core::pipewire_virtual_sink::shutdown_virtual_output_sink();
                tray_and_trigger::cleanup_control_socket();
                tray_and_trigger::release_single_instance_lock();
                vh_core::local_llm::shutdown_managed_local_llm_sidecar();
                vh_core::transcription::unload_warm_native_sessions();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use tempfile::TempDir;

    #[test]
    fn resolves_xdg_and_home_config_paths_cleanly() {
        let (db, cfg) = resolve_app_paths(None, None, Some("/home/dion"));
        assert_eq!(cfg, PathBuf::from("/home/dion/.config/voice-harness"));
        assert_eq!(
            db,
            PathBuf::from("/home/dion/.local/share/voice-harness/archive.db")
        );

        let (db_xdg, cfg_xdg) =
            resolve_app_paths(Some("/custom/cfg"), Some("/custom/data"), Some("/home/dion"));
        assert_eq!(cfg_xdg, PathBuf::from("/custom/cfg/voice-harness"));
        assert_eq!(
            db_xdg,
            PathBuf::from("/custom/data/voice-harness/archive.db")
        );
    }

    #[test]
    fn app_state_initializes_headlessly_with_loopback_media_server() {
        let dir = TempDir::new().unwrap();
        let svc =
            VhService::open(dir.path().join("archive.db"), dir.path().join("config")).unwrap();
        let state = AppState::new(svc, None);
        let boot = state
            .service
            .get_workbench_bootstrap(Utc::now())
            .unwrap();
        assert_eq!(boot.workspaces[0].name, "Engineering");
        assert!(state.media_server.port() > 0);
        assert_eq!(state.media_server.session_token().len(), 64);
        let url = state.media_server.stream_url_for_capture("cap-test");
        assert!(url.starts_with("http://127.0.0.1:"));
        assert!(url.ends_with("/cap-test"));
    }
}
