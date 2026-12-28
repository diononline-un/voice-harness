import React, { useMemo, useState } from "react";
import {
  appendChecklistItem,
  formatMarkerTimestamp,
  parseChecklistItems,
  toggleChecklistLine,
  type CompanionActionPayload,
  type CompanionStatePayload,
} from "../lib/companion";
import { Icon, IconBookmark, IconClose, IconPopOut } from "./Icons";

export interface LiveScratchpadProps {
  state: CompanionStatePayload;
  onAction: (action: CompanionActionPayload) => void;
  standalone?: boolean;
}

export function LiveScratchpad({
  state,
  onAction,
  standalone = false,
}: LiveScratchpadProps): React.ReactElement {
  const [activeTab, setActiveTab] = useState<"hybrid" | "private">("hybrid");
  const isRecording =
    state.recordingState === "recording" || state.recordingState === "paused";
  const isPaused = state.recordingState === "paused";

  const checklistItems = useMemo(
    () => parseChecklistItems(state.meetingNotesMd),
    [state.meetingNotesMd]
  );

  return (
    <div
      className={`vh-live-scratchpad ${standalone ? "is-standalone" : "is-overlay"}`}
      role="region"
      aria-label="Live Scratchpad"
    >
      <header
        className="vh-scratchpad-head"
        {...(standalone ? { "data-tauri-drag-region": "" } : {})}
      >
        <div
          className="vh-scratchpad-title-wrap"
          {...(standalone ? { "data-tauri-drag-region": "" } : {})}
        >
          <div className="vh-scratchpad-title-row">
            {isRecording && (
              <span
                className={`vh-live-dot ${isPaused ? "is-paused" : "is-recording"}`}
                aria-hidden="true"
              />
            )}
            <h2 className="vh-scratchpad-title">Live Scratchpad</h2>
            {isRecording && (
              <span className="vh-pill-badge num">
                {formatMarkerTimestamp(state.elapsedMs)}
              </span>
            )}
          </div>
          <span className="vh-scratchpad-subtitle">
            {state.notesContextLabel}
          </span>
        </div>
        <div className="vh-scratchpad-head-actions">
          {standalone && (
            <button
              type="button"
              className="vh-pill-icon-btn"
              aria-label="Open Voice Harness window"
              title="Open main window"
              onClick={() => onAction({ type: "show_main" })}
            >
              <IconPopOut size={13} />
            </button>
          )}
          <button
            type="button"
            className="vh-pill-icon-btn"
            aria-label="Close Live Scratchpad"
            title="Close"
            onClick={() => onAction({ type: "hide_scratchpad" })}
          >
            <IconClose size={14} />
          </button>
        </div>
      </header>

      <div
        className="vh-scratchpad-tabs"
        role="tablist"
        aria-label="Scratchpad notes mode"
      >
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "hybrid"}
          className={`vh-scratchpad-tab ${activeTab === "hybrid" ? "is-active" : ""}`}
          onClick={() => setActiveTab("hybrid")}
        >
          Hybrid Notes
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "private"}
          className={`vh-scratchpad-tab ${activeTab === "private" ? "is-active" : ""}`}
          onClick={() => setActiveTab("private")}
        >
          Private Notes
        </button>
      </div>

      {activeTab === "hybrid" ? (
        <div className="vh-scratchpad-body" role="tabpanel" aria-label="Hybrid Notes">
          <div className="vh-scratchpad-toolbar">
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() =>
                onAction({
                  type: "update_meeting_notes",
                  contentMd: appendChecklistItem(state.meetingNotesMd, "Follow-up"),
                })
              }
            >
              <Icon name="plus" />
              <span>Checklist</span>
            </button>
            {isRecording && (
              <button
                type="button"
                className="vh-ghost-pill"
                aria-label="Insert timestamp marker"
                onClick={() => onAction({ type: "flag_moment" })}
              >
                <IconBookmark size={12} />
                <span className="num">
                  Flag {formatMarkerTimestamp(state.elapsedMs)}
                </span>
              </button>
            )}
          </div>

          {checklistItems.length > 0 && (
            <div className="vh-scratchpad-checklist" aria-label="Scratchpad checklist">
              {checklistItems.map((item) => (
                <button
                  key={`${item.lineIndex}-${item.text}`}
                  type="button"
                  role="checkbox"
                  aria-checked={item.checked}
                  className={`vh-scratchpad-check-row ${item.checked ? "is-checked" : ""}`}
                  onClick={() =>
                    onAction({
                      type: "update_meeting_notes",
                      contentMd: toggleChecklistLine(
                        state.meetingNotesMd,
                        item.lineIndex
                      ),
                    })
                  }
                >
                  <span className="vh-scratchpad-checkbox" aria-hidden="true">
                    {item.checked ? <Icon name="check" /> : null}
                  </span>
                  <span className="vh-scratchpad-check-text">
                    {item.text || "Untitled item"}
                  </span>
                </button>
              ))}
            </div>
          )}

          <textarea
            className="vh-scratchpad-textarea"
            aria-label="Live hybrid scratchpad"
            placeholder="Jot notes or - [ ] checklist items during the call — merges on Enhance."
            value={state.meetingNotesMd}
            onChange={(e) =>
              onAction({
                type: "update_meeting_notes",
                contentMd: e.target.value,
              })
            }
          />

          {state.markers.length > 0 && (
            <div className="vh-scratchpad-markers" aria-label="Flagged moments">
              {state.markers.map((marker) => (
                <span key={marker.id} className="vh-scratchpad-marker-chip num">
                  <span>{marker.formattedTime}</span>
                  <button
                    type="button"
                    className="vh-scratchpad-marker-del"
                    aria-label={`Remove marker ${marker.formattedTime}`}
                    onClick={() =>
                      onAction({ type: "remove_marker", markerId: marker.id })
                    }
                  >
                    <IconClose size={10} />
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>
      ) : (
        <div className="vh-scratchpad-body" role="tabpanel" aria-label="Private Notes">
          <div className="vh-scratchpad-firewall">
            <span className="vh-scratchpad-firewall-text">
              Local-only · Firewalled — never included in Polish, Recaps, Briefs, or Sync.
            </span>
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => onAction({ type: "toggle_private_reveal" })}
            >
              {state.privateNoteRevealed ? "Blur" : "Reveal"}
            </button>
          </div>
          <textarea
            className={`vh-scratchpad-textarea ${state.privateNoteRevealed ? "" : "is-blurred"}`}
            aria-label="Live private scratchpad"
            placeholder="Private thoughts stored locally in capture_private_notes."
            value={state.privateNoteMd}
            onChange={(e) =>
              onAction({
                type: "update_private_note",
                contentMd: e.target.value,
              })
            }
          />
        </div>
      )}

      <footer className="vh-scratchpad-foot">
        <span className="vh-muted-copy">
          {activeTab === "private" ? "Local-only · Firewalled" : state.lastSavedLabel}
        </span>
        <span className="vh-muted-copy num">
          {activeTab === "hybrid" && checklistItems.length > 0
            ? `${checklistItems.filter((c) => c.checked).length}/${checklistItems.length} done`
            : `${state.markers.length} ${state.markers.length === 1 ? "marker" : "markers"}`}
        </span>
      </footer>
    </div>
  );
}
