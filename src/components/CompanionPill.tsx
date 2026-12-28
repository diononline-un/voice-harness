import React from "react";
import {
  formatMarkerTimestamp,
  type CompanionActionPayload,
  type CompanionStatePayload,
} from "../lib/companion";
import { Icon, IconBookmark, IconClose, IconPopOut } from "./Icons";

export interface CompanionPillProps {
  state: CompanionStatePayload;
  onAction: (action: CompanionActionPayload) => void;
  standalone?: boolean;
}

export function CompanionPill({
  state,
  onAction,
  standalone = false,
}: CompanionPillProps): React.ReactElement {
  const isRecording =
    state.recordingState === "recording" || state.recordingState === "paused";
  const isPaused = state.recordingState === "paused";
  const isMeeting = state.captureKind === "Capture-Meeting";
  const micSilent = isRecording && state.micSilentSecs >= 12;
  const appSilent = isRecording && isMeeting && state.appSilentSecs >= 12;

  const statusText = state.isTranscribing
    ? "Transcribing…"
    : isRecording
      ? `${isPaused ? "Paused" : formatMarkerTimestamp(state.elapsedMs)}`
      : state.callProposal
        ? state.callProposal.mode === "auto_record"
          ? `Call · ${state.callProposal.countdownSecs}s`
          : "Call detected"
        : "Ready";

  const dotClass = state.isTranscribing
    ? "is-transcribing"
    : isPaused
      ? "is-paused"
      : isRecording
        ? "is-recording"
        : "is-call";

  return (
    <div
      className={`vh-companion-pill ${standalone ? "is-standalone" : "is-overlay"}`}
      role="region"
      aria-label="Voice Harness companion pill"
    >
      <div
        className="vh-companion-pill-lead"
        {...(standalone ? { "data-tauri-drag-region": "" } : {})}
        title={standalone ? "Drag to reposition" : undefined}
      >
        <span className={`vh-live-dot ${dotClass}`} aria-hidden="true" />
        <span className="vh-companion-pill-status num">{statusText}</span>
        {isRecording && state.virtualOutputActive && (
          <span className="vh-pill-badge" title="Virtual Output active">
            VO
          </span>
        )}
      </div>

      {isRecording && (
        <>
          <div
            className="vh-companion-pill-meters"
            aria-label="Companion audio levels"
          >
            <div className="vh-meter-track vh-pill-meter-track" title="Mic">
              <div
                className="vh-meter-fill"
                style={{
                  width: `${Math.round(
                    Math.min(1, Math.max(0.08, state.micLevel)) * 100
                  )}%`,
                }}
              />
            </div>
            {isMeeting && (
              <div
                className="vh-meter-track vh-pill-meter-track"
                title="System audio"
              >
                <div
                  className="vh-meter-fill is-sys"
                  style={{
                    width: `${Math.round(
                      Math.min(1, Math.max(0.08, state.appLevel)) * 100
                    )}%`,
                  }}
                />
              </div>
            )}
          </div>

          {(micSilent || appSilent) && (
            <span className="vh-pill-warn" role="alert">
              {micSilent ? "Mic silent" : "No sys audio"}
            </span>
          )}

          <div className="vh-companion-pill-actions">
            <button
              type="button"
              className="vh-pill-icon-btn"
              aria-label="Flag moment from pill"
              title="Flag timestamp marker"
              onClick={() => onAction({ type: "flag_moment" })}
            >
              <IconBookmark size={13} />
            </button>
            <button
              type="button"
              className="vh-pill-icon-btn"
              aria-label="Pop out scratchpad from pill"
              title="Pop out Live Scratchpad"
              onClick={() => onAction({ type: "open_scratchpad" })}
            >
              <IconPopOut size={13} />
            </button>
            <button
              type="button"
              className={`vh-pill-icon-btn ${isPaused ? "is-active" : ""}`}
              aria-label={
                isPaused
                  ? "Resume recording from pill"
                  : "Pause recording from pill"
              }
              title={isPaused ? "Resume" : "Pause"}
              onClick={() => onAction({ type: "toggle_pause" })}
            >
              <Icon name={isPaused ? "play" : "pause"} />
            </button>
            <button
              type="button"
              className="vh-pill-stop-btn"
              aria-label="Stop recording from pill"
              title="Finish and transcribe"
              onClick={() => onAction({ type: "stop_recording" })}
            >
              <Icon name="stop" />
              <span>Stop</span>
            </button>
          </div>
        </>
      )}

      {!isRecording && !state.isTranscribing && state.callProposal && (
        <div className="vh-companion-pill-call">
          <span
            className="vh-companion-pill-call-title"
            title={state.callProposal.title}
          >
            {state.callProposal.title}
          </span>
          <button
            type="button"
            className="vh-pill-stop-btn"
            aria-label="Start recording detected call"
            onClick={() => onAction({ type: "start_call_now" })}
          >
            Record
          </button>
          <button
            type="button"
            className="vh-pill-icon-btn"
            aria-label="Dismiss call prompt from pill"
            onClick={() => onAction({ type: "cancel_call_proposal" })}
          >
            <IconClose size={13} />
          </button>
        </div>
      )}

      <div className="vh-companion-pill-util">
        <button
          type="button"
          className="vh-pill-ghost-btn"
          aria-label="Open Voice Harness"
          title="Open main window"
          onClick={() => onAction({ type: "show_main" })}
        >
          Open
        </button>
        <button
          type="button"
          className="vh-pill-icon-btn"
          aria-label="Hide companion pill"
          title="Hide pill for this session"
          onClick={() => onAction({ type: "hide_pill" })}
        >
          <IconClose size={13} />
        </button>
      </div>
    </div>
  );
}
