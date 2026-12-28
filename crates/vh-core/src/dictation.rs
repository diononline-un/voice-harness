//! Pure Linux/Wayland dictation trigger state machine & compositor keybind helper.
//!
//! Inspired by `handy.computer`'s `CoordinatorState`, keeping trigger logic 100% pure
//! and unit-testable without Tauri or X11/evdev privileges.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationTriggerMode {
    #[default]
    Toggle,
    PushToTalk,
    HoldOrToggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationStage {
    Idle,
    Recording,
    Transcribing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatorAction {
    None,
    StartRecording,
    StopAndTranscribe,
    CancelRecording,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaylandKeybindSnippets {
    pub hyprland: String,
    pub niri: String,
    pub sway: String,
    pub signal_note: String,
}

/// Returns a concise default global dictation shortcut label for the target desktop OS.
pub fn default_platform_dictate_shortcut_hint(os: &str) -> &'static str {
    match os {
        "macos" => "Option+Space",
        "windows" => "Alt+Space",
        _ => "Super+Shift+D",
    }
}

/// Pure dictation trigger coordinator supporting `Toggle`, `PushToTalk`, and `HoldOrToggle`,
/// synthetic key auto-repeat filtering (`RELEASE_GRACE_MS`), external trigger parity
/// (CLI `--toggle-dictate` / `SIGUSR2`), and busy-pipeline `Remember`/`Forget` queuing.
#[derive(Debug, Clone)]
pub struct DictationCoordinator {
    mode: DictationTriggerMode,
    stage: DictationStage,
    key_down: bool,
    hold_locked: bool,
    press_started_ms: Option<u64>,
    last_press_ms: Option<u64>,
    last_release_ms: Option<u64>,
    queued_restart: bool,
}

impl DictationCoordinator {
    /// Absorbs synthetic key auto-repeat bursts immediately following a release.
    pub const RELEASE_GRACE_MS: u64 = 50;
    /// Debounces rapid duplicate hardware key presses (bypassed when `external: true`).
    pub const PRESS_DEBOUNCE_MS: u64 = 30;
    /// Hold duration threshold in `HoldOrToggle`: release `< threshold` locks recording;
    /// release `>= threshold` stops immediately like push-to-talk.
    pub const HOLD_LOCK_THRESHOLD_MS: u64 = 350;

    pub fn new(mode: DictationTriggerMode) -> Self {
        Self {
            mode,
            stage: DictationStage::Idle,
            key_down: false,
            hold_locked: false,
            press_started_ms: None,
            last_press_ms: None,
            last_release_ms: None,
            queued_restart: false,
        }
    }

    pub fn stage(&self) -> DictationStage {
        self.stage
    }

    pub fn mode(&self) -> DictationTriggerMode {
        self.mode
    }

    pub fn has_queued_restart(&self) -> bool {
        self.queued_restart
    }

    /// Handles a trigger press. Set `external = true` for single-pulse external triggers
    /// (CLI `--toggle-dictate` or `SIGUSR2`) to skip press debounce and release grace so
    /// toggle parity never desyncs.
    pub fn on_press(&mut self, now_ms: u64, external: bool) -> CoordinatorAction {
        if !external {
            if self.key_down {
                return CoordinatorAction::None;
            }
            if let Some(rel_ms) = self.last_release_ms {
                if now_ms.saturating_sub(rel_ms) < Self::RELEASE_GRACE_MS {
                    return CoordinatorAction::None;
                }
            }
            if let Some(prev_press_ms) = self.last_press_ms {
                if now_ms.saturating_sub(prev_press_ms) < Self::PRESS_DEBOUNCE_MS {
                    return CoordinatorAction::None;
                }
            }
        }

        self.last_press_ms = Some(now_ms);
        self.key_down = !external;

        match self.stage {
            DictationStage::Idle => {
                self.stage = DictationStage::Recording;
                self.press_started_ms = Some(now_ms);
                // External pulse has no matching release, so HoldOrToggle enters locked mode directly.
                self.hold_locked = external && self.mode == DictationTriggerMode::HoldOrToggle;
                self.queued_restart = false;
                CoordinatorAction::StartRecording
            }
            DictationStage::Recording => match self.mode {
                DictationTriggerMode::Toggle => {
                    self.stage = DictationStage::Transcribing;
                    self.hold_locked = false;
                    self.press_started_ms = None;
                    CoordinatorAction::StopAndTranscribe
                }
                DictationTriggerMode::HoldOrToggle => {
                    if self.hold_locked || external {
                        self.stage = DictationStage::Transcribing;
                        self.hold_locked = false;
                        self.press_started_ms = None;
                        CoordinatorAction::StopAndTranscribe
                    } else {
                        CoordinatorAction::None
                    }
                }
                DictationTriggerMode::PushToTalk => {
                    if external {
                        self.stage = DictationStage::Transcribing;
                        self.press_started_ms = None;
                        CoordinatorAction::StopAndTranscribe
                    } else {
                        CoordinatorAction::None
                    }
                }
            },
            DictationStage::Transcribing => {
                // Busy-pipeline Remember / Forget: 1st press queues restart, 2nd press cancels queue.
                self.queued_restart = !self.queued_restart;
                CoordinatorAction::None
            }
        }
    }

    pub fn on_release(&mut self, now_ms: u64) -> CoordinatorAction {
        self.key_down = false;
        self.last_release_ms = Some(now_ms);

        if self.stage != DictationStage::Recording {
            return CoordinatorAction::None;
        }

        match self.mode {
            DictationTriggerMode::Toggle => CoordinatorAction::None,
            DictationTriggerMode::PushToTalk => {
                self.stage = DictationStage::Transcribing;
                self.press_started_ms = None;
                CoordinatorAction::StopAndTranscribe
            }
            DictationTriggerMode::HoldOrToggle => {
                if self.hold_locked {
                    return CoordinatorAction::None;
                }
                let held_ms = self
                    .press_started_ms
                    .map(|start| now_ms.saturating_sub(start))
                    .unwrap_or(0);
                if held_ms < Self::HOLD_LOCK_THRESHOLD_MS {
                    self.hold_locked = true;
                    CoordinatorAction::None
                } else {
                    self.stage = DictationStage::Transcribing;
                    self.hold_locked = false;
                    self.press_started_ms = None;
                    CoordinatorAction::StopAndTranscribe
                }
            }
        }
    }

    pub fn on_cancel(&mut self) -> CoordinatorAction {
        self.key_down = false;
        self.hold_locked = false;
        self.press_started_ms = None;
        self.queued_restart = false;

        if self.stage == DictationStage::Recording {
            self.stage = DictationStage::Idle;
            CoordinatorAction::CancelRecording
        } else {
            CoordinatorAction::None
        }
    }

    pub fn on_transcription_finished(&mut self) -> CoordinatorAction {
        if self.stage != DictationStage::Transcribing {
            return CoordinatorAction::None;
        }
        if self.queued_restart {
            self.queued_restart = false;
            self.stage = DictationStage::Recording;
            self.press_started_ms = self.last_press_ms;
            self.hold_locked = self.mode == DictationTriggerMode::HoldOrToggle && !self.key_down;
            CoordinatorAction::StartRecording
        } else {
            self.stage = DictationStage::Idle;
            self.hold_locked = false;
            self.press_started_ms = None;
            CoordinatorAction::None
        }
    }
}

/// Generates ready-to-copy Wayland compositor keybind snippets for zero-privilege dictation.
pub fn build_wayland_dictate_keybind_snippets(binary_hint: &str) -> WaylandKeybindSnippets {
    let bin = binary_hint.trim();
    let bin = if bin.is_empty() { "voice-harness" } else { bin };

    WaylandKeybindSnippets {
        hyprland: format!("bind = SUPER, D, exec, {bin} --toggle-dictate"),
        niri: format!("Super+D {{ spawn \"{bin}\" \"--toggle-dictate\"; }}"),
        sway: format!("bindsym $mod+d exec {bin} --toggle-dictate"),
        signal_note: format!(
            "For zero-fork signal toggling on Linux/Wayland, send SIGUSR2 (`pkill -USR2 {bin}`). \
             NEVER use SIGUSR1 on Linux: WebKitGTK's JavaScriptCore GC uses SIGUSR1 to suspend threads \
             and would trigger phantom recordings."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_mode_starts_stops_and_cancels() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::Toggle);
        assert_eq!(c.stage(), DictationStage::Idle);

        assert_eq!(c.on_press(100, false), CoordinatorAction::StartRecording);
        assert_eq!(c.stage(), DictationStage::Recording);
        assert_eq!(c.on_release(180), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Recording);

        assert_eq!(c.on_press(500, false), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);
        assert_eq!(c.on_release(560), CoordinatorAction::None);

        assert_eq!(c.on_transcription_finished(), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Idle);

        // Start again and cancel mid-recording
        assert_eq!(c.on_press(900, false), CoordinatorAction::StartRecording);
        assert_eq!(c.on_cancel(), CoordinatorAction::CancelRecording);
        assert_eq!(c.stage(), DictationStage::Idle);
    }

    #[test]
    fn push_to_talk_stops_on_release() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::PushToTalk);

        assert_eq!(c.on_press(1_000, false), CoordinatorAction::StartRecording);
        // Key auto-repeat while held is ignored
        assert_eq!(c.on_press(1_080, false), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Recording);

        assert_eq!(c.on_release(1_450), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);

        assert_eq!(c.on_transcription_finished(), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Idle);
    }

    #[test]
    fn hold_or_toggle_short_tap_locks_and_long_hold_stops_on_release() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::HoldOrToggle);

        // Short tap (< 350ms) locks recording open
        assert_eq!(c.on_press(1_000, false), CoordinatorAction::StartRecording);
        assert_eq!(c.on_release(1_150), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Recording);

        // Subsequent press stops locked recording
        assert_eq!(c.on_press(1_500, false), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);
        assert_eq!(c.on_release(1_560), CoordinatorAction::None);
        assert_eq!(c.on_transcription_finished(), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Idle);

        // Long hold (>= 350ms) stops on release
        assert_eq!(c.on_press(2_000, false), CoordinatorAction::StartRecording);
        assert_eq!(c.on_release(2_400), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);
    }

    #[test]
    fn release_grace_50ms_absorbs_synthetic_auto_repeat() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::Toggle);

        assert_eq!(c.on_press(1_000, false), CoordinatorAction::StartRecording);
        assert_eq!(c.on_release(1_080), CoordinatorAction::None);

        // Press 25ms after release (< 50ms RELEASE_GRACE_MS) is absorbed
        assert_eq!(c.on_press(1_105, false), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Recording);

        // Press 50ms after release (>= 50ms) succeeds
        assert_eq!(c.on_press(1_130, false), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);
    }

    #[test]
    fn external_trigger_bypasses_debounce_and_preserves_toggle_parity() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::HoldOrToggle);

        // Rapid external CLI / SIGUSR2 pulses (< 30ms apart) must never drop or desync parity
        assert_eq!(c.on_press(1_000, true), CoordinatorAction::StartRecording);
        assert_eq!(c.stage(), DictationStage::Recording);

        assert_eq!(c.on_press(1_010, true), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);
    }

    #[test]
    fn busy_pipeline_remember_and_forget_queue() {
        let mut c = DictationCoordinator::new(DictationTriggerMode::Toggle);

        assert_eq!(c.on_press(100, true), CoordinatorAction::StartRecording);
        assert_eq!(c.on_press(200, true), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.stage(), DictationStage::Transcribing);

        // Single press during Transcribing -> Remember
        assert_eq!(c.on_press(210, true), CoordinatorAction::None);
        assert!(c.has_queued_restart());
        assert_eq!(
            c.on_transcription_finished(),
            CoordinatorAction::StartRecording
        );
        assert_eq!(c.stage(), DictationStage::Recording);
        assert!(!c.has_queued_restart());

        // Stop again, then press TWICE during Transcribing -> Remember then Forget (net no-op)
        assert_eq!(c.on_press(300, true), CoordinatorAction::StopAndTranscribe);
        assert_eq!(c.on_press(310, true), CoordinatorAction::None);
        assert!(c.has_queued_restart());
        assert_eq!(c.on_press(320, true), CoordinatorAction::None);
        assert!(!c.has_queued_restart());
        assert_eq!(c.on_transcription_finished(), CoordinatorAction::None);
        assert_eq!(c.stage(), DictationStage::Idle);
    }

    #[test]
    fn wayland_keybind_snippets_cover_compositors_and_sigusr2_warning() {
        let snippets = build_wayland_dictate_keybind_snippets("voice-harness");
        assert!(snippets.hyprland.contains("--toggle-dictate"));
        assert!(snippets.niri.contains("--toggle-dictate"));
        assert!(snippets.sway.contains("--toggle-dictate"));
        assert!(snippets.signal_note.contains("SIGUSR2"));
        assert!(snippets.signal_note.contains("SIGUSR1"));
    }
}
