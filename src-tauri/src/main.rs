#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--worker") {
        std::process::exit(vh_core::transcription::run_cli_worker_from_env());
    }
    voice_harness_lib::run();
}
