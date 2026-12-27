#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--mcp") {
        if let Err(err) = voice_harness_lib::run_mcp() {
            eprintln!("voice-harness --mcp error: {err}");
            std::process::exit(1);
        }
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    if voice_harness_lib::tray_and_trigger::try_forward_cli_command(&args) {
        return;
    }
    voice_harness_lib::run();
}
