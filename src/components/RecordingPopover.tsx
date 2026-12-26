import React, { useEffect, useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type Area,
  type CaptureKind,
  type CaptureWorkbenchPrefs,
  type RecordingSessionStatus,
  type RecordingSetupProposal,
  type SourceRuleMatchField,
  type StartRecordingRequest,
  type UpsertSourceRuleInput,
} from "../types";
import { Icon } from "./Icons";

const ALL_TARGET_AREAS: ReadonlyArray<Area> = ["Unsorted", ...PRIMARY_AREAS];

export interface LiveRecordingControlBarProps {
  status: RecordingSessionStatus;
  activeModelLabel?: string;
  capturePrefs?: CaptureWorkbenchPrefs;
  onUpdateCapturePrefs?: (prefs: CaptureWorkbenchPrefs) => void;
  onPause: () => Promise<void>;
  onResume: () => Promise<void>;
  onStop: () => Promise<void>;
}

export function LiveRecordingControlBar({
  status,
  activeModelLabel,
  capturePrefs,
  onUpdateCapturePrefs,
  onPause,
  onResume,
  onStop,
}: LiveRecordingControlBarProps): React.ReactElement {
  const isPaused = status.state === "paused";
  const micPct = Math.round(Math.min(1, Math.max(0, status.micLevel)) * 100);
  const appPct = Math.round(Math.min(1, Math.max(0, status.appLevel)) * 100);
  const appNames = status.selectedStreams.map((s) => s.displayName);
  const sourceSummary =
    status.captureKind === "Capture-Meeting" && appNames.length > 0
      ? `${appNames.join(" + ")} + Mic`
      : "Microphone";
  const destSummary = status.targetSubArea
    ? `${status.targetArea} / ${status.targetSubArea}`
    : status.targetArea;

  return (
    <section
      className="recording-live-bar"
      aria-label="Live recording controls"
    >
      <div className="quiet-header-row">
        <div className="field-inline">
          <span
            className={`recording-dot${isPaused ? " is-paused" : ""}`}
            aria-hidden="true"
          />
          <span className="recording-state-label">
            {isPaused ? "Paused" : "Recording"}
          </span>
          <span className="kind-badge">{status.captureKind}</span>
        </div>
        <span
          className="mono recording-timer"
          aria-label="Elapsed recording duration"
        >
          {formatDurationMs(status.elapsedMs)}
        </span>
      </div>

      <div className="quiet-header-row">
        <div className="field-inline">
          <span className="field-label">
            {sourceSummary} · {destSummary} · 48 kHz .opus
          </span>
        </div>
        {activeModelLabel && (
          <span className="kind-badge mono" aria-label="Active ASR model">
            {activeModelLabel}
          </span>
        )}
      </div>

      <div className="meter-stack">
        <div className="meter-row">
          <span className="field-label mono">Mic</span>
          <div
            className="level-meter-track"
            role="meter"
            aria-label="Mic audio level"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={micPct}
          >
            <div
              className="level-meter-fill"
              style={{ width: `${micPct}%` }}
            />
          </div>
          <span className="field-label mono">{micPct}%</span>
        </div>

        {status.captureKind === "Capture-Meeting" && (
          <div className="meter-row">
            <span className="field-label mono">App</span>
            <div
              className="level-meter-track"
              role="meter"
              aria-label="App audio level"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={appPct}
            >
              <div
                className="level-meter-fill is-app"
                style={{ width: `${appPct}%` }}
              />
            </div>
            <span className="field-label mono">{appPct}%</span>
          </div>
        )}
      </div>

      {status.captureKind === "Capture-Single" &&
        capturePrefs &&
        onUpdateCapturePrefs && (
          <div className="stream-choice-row">
            <label className="stream-choice-label">
              <input
                type="checkbox"
                checked={capturePrefs.copyDictationToClipboard}
                aria-label="Auto-copy dictation"
                onChange={(e) =>
                  onUpdateCapturePrefs({
                    ...capturePrefs,
                    copyDictationToClipboard: e.target.checked,
                  })
                }
              />
              <span>Auto-copy dictation</span>
            </label>
          </div>
        )}

      <div className="quiet-header-row">
        {isPaused ? (
          <button
            type="button"
            className="btn"
            onClick={() => void onResume()}
          >
            <Icon name="play" />
            <span>Resume</span>
          </button>
        ) : (
          <button
            type="button"
            className="btn"
            onClick={() => void onPause()}
          >
            <Icon name="pause" />
            <span>Pause</span>
          </button>
        )}
        <div className="field-inline">
          <span className="field-label">Transcribes on stop</span>
          <button
            type="button"
            className="btn btn-primary"
            aria-label="Stop"
            title="Stop & Transcribe"
            onClick={() => void onStop()}
          >
            <Icon name="stop" />
            <span>Stop</span>
          </button>
        </div>
      </div>
    </section>
  );
}

export interface RecordingPopoverProps {
  workspaceId: string;
  proposal: RecordingSetupProposal | null;
  capturePrefs?: CaptureWorkbenchPrefs;
  onUpdateCapturePrefs?: (prefs: CaptureWorkbenchPrefs) => void;
  onRefreshProposal: () => Promise<void>;
  onStartRecording: (request: StartRecordingRequest) => Promise<void>;
  onToggleSourceRule: (ruleId: string, enabled: boolean) => Promise<void>;
  onUpsertSourceRule: (input: UpsertSourceRuleInput) => Promise<void>;
  onDeleteSourceRule: (ruleId: string) => Promise<void>;
  onClose: () => void;
}

export function RecordingPopover({
  workspaceId,
  proposal,
  capturePrefs,
  onUpdateCapturePrefs,
  onRefreshProposal,
  onStartRecording,
  onToggleSourceRule,
  onUpsertSourceRule,
  onDeleteSourceRule,
  onClose,
}: RecordingPopoverProps): React.ReactElement {
  const [title, setTitle] = useState<string>("");
  const [captureKind, setCaptureKind] = useState<CaptureKind>("Capture-Single");
  const [selectedNodeIds, setSelectedNodeIds] = useState<string[]>([]);
  const [targetArea, setTargetArea] = useState<Area>("Unsorted");
  const [targetSubArea, setTargetSubArea] = useState<string>("Work");
  const [showRules, setShowRules] = useState<boolean>(false);
  const [localCopyDictation, setLocalCopyDictation] = useState<boolean>(false);

  const [newRulePattern, setNewRulePattern] = useState<string>("");
  const [newRuleField, setNewRuleField] =
    useState<SourceRuleMatchField>("portal.app_id");
  const [newRuleArea, setNewRuleArea] = useState<Area>("Meetings");
  const [newRuleSubArea, setNewRuleSubArea] = useState<string>("Work");

  useEffect(() => {
    if (!proposal) return;
    setCaptureKind(proposal.suggestedCaptureKind);
    setSelectedNodeIds(proposal.preselectedStreamNodeIds);
    setTargetArea(proposal.suggestedArea);
    setTargetSubArea(proposal.suggestedSubArea ?? "Work");
  }, [proposal]);

  function handleToggleStreamNode(nodeId: string): void {
    setSelectedNodeIds((prev) => {
      const exists = prev.includes(nodeId);
      const next = exists
        ? prev.filter((id) => id !== nodeId)
        : [...prev, nodeId];
      setCaptureKind(next.length > 0 ? "Capture-Meeting" : "Capture-Single");
      return next;
    });
  }

  function handleSelectMode(nextKind: CaptureKind): void {
    setCaptureKind(nextKind);
    if (nextKind === "Capture-Single") {
      setSelectedNodeIds([]);
    } else if (
      selectedNodeIds.length === 0 &&
      proposal &&
      proposal.detectedStreams.length > 0
    ) {
      setSelectedNodeIds([proposal.detectedStreams[0].nodeId]);
    }
  }

  async function handleStartSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    await onStartRecording({
      workspaceId,
      title: title.trim() || null,
      captureKind,
      selectedStreamNodeIds:
        captureKind === "Capture-Meeting" ? selectedNodeIds : [],
      targetArea,
      targetSubArea: targetArea === "Meetings" ? targetSubArea : null,
      lockRuleDestination: targetArea !== "Unsorted",
    });
  }

  async function handleAddRule(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const trimmed = newRulePattern.trim();
    if (!trimmed) return;
    await onUpsertSourceRule({
      workspaceId,
      matchPattern: trimmed,
      matchField: newRuleField,
      targetArea: newRuleArea,
      targetSubArea: newRuleArea === "Meetings" ? newRuleSubArea : null,
      captureKind:
        newRuleArea === "Meetings" || newRuleArea === "Conversations"
          ? "Capture-Meeting"
          : "Capture-Single",
      enabled: true,
      priority: 110,
    });
    setNewRulePattern("");
  }

  const detectedStreams = proposal?.detectedStreams ?? [];
  const sourceRules = proposal?.sourceRules ?? [];

  return (
    <section
      className="theme-popover"
      aria-label="PipeWire recording setup"
    >
      <div className="quiet-header-row">
        <span className="field-label">PipeWire 48 kHz Opus capture</span>
        <button
          type="button"
          className="quiet-tab"
          onClick={() => void onRefreshProposal()}
        >
          Refresh streams
        </button>
      </div>

      {proposal?.matchedRule && (
        <div className="matched-rule-notice" role="status">
          <span className="field-label">Matched Source Rule</span>
          <span className="mono">{proposal.matchedRule.ruleLabel}</span>
        </div>
      )}

      <form className="field-stack" onSubmit={(e) => void handleStartSubmit(e)}>
        <div className="field-inline" role="group" aria-label="Capture Kind">
          <button
            type="button"
            className="pill"
            aria-pressed={captureKind === "Capture-Single"}
            onClick={() => handleSelectMode("Capture-Single")}
          >
            Capture-Single
          </button>
          <button
            type="button"
            className="pill"
            aria-pressed={captureKind === "Capture-Meeting"}
            onClick={() => handleSelectMode("Capture-Meeting")}
          >
            Capture-Meeting
          </button>
        </div>

        <div className="field-stack">
          <span className="field-label">PipeWire application streams</span>
          {detectedStreams.length === 0 ? (
            <span className="field-label">
              No active application streams · Microphone ready
            </span>
          ) : (
            <ul className="quiet-list" aria-label="Detected PipeWire streams">
              {detectedStreams.map((stream) => {
                const checked = selectedNodeIds.includes(stream.nodeId);
                const isDuplexCall =
                  stream.hasActiveOutput && stream.hasActiveMic;
                return (
                  <li key={stream.nodeId} className="stream-choice-row">
                    <label className="stream-choice-label">
                      <input
                        type="checkbox"
                        checked={checked}
                        aria-label={`Select stream ${stream.displayName}`}
                        onChange={() => handleToggleStreamNode(stream.nodeId)}
                      />
                      <span>{stream.displayName}</span>
                    </label>
                    <span className="kind-badge mono">
                      {isDuplexCall ? "Mic + Output" : "Output"}
                    </span>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="field-inline">
          <label className="sr-only" htmlFor="vh-rec-target-area">
            Target Area
          </label>
          <select
            id="vh-rec-target-area"
            aria-label="Target Area"
            className="select-control"
            value={targetArea}
            onChange={(e) => setTargetArea(e.target.value as Area)}
          >
            {ALL_TARGET_AREAS.map((area) => (
              <option key={area} value={area}>
                {area}
              </option>
            ))}
          </select>

          {targetArea === "Meetings" && (
            <>
              <label className="sr-only" htmlFor="vh-rec-target-subarea">
                Target sub-area
              </label>
              <select
                id="vh-rec-target-subarea"
                aria-label="Target sub-area"
                className="select-control"
                value={targetSubArea}
                onChange={(e) => setTargetSubArea(e.target.value)}
              >
                {MEETINGS_SUB_AREAS.map((sub) => (
                  <option key={sub} value={sub}>
                    {sub}
                  </option>
                ))}
              </select>
            </>
          )}
        </div>

        <label className="sr-only" htmlFor="vh-rec-title-input">
          Session title
        </label>
        <input
          id="vh-rec-title-input"
          aria-label="Session title"
          className="text-input"
          type="text"
          placeholder="Optional session title"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
        />

        <div className="stream-choice-row">
          <label className="stream-choice-label">
            <input
              type="checkbox"
              checked={
                capturePrefs?.copyDictationToClipboard ?? localCopyDictation
              }
              aria-label="Auto-copy dictation"
              onChange={(e) => {
                const nextChecked = e.target.checked;
                if (onUpdateCapturePrefs) {
                  onUpdateCapturePrefs({
                    autoMeetingMonitor: capturePrefs?.autoMeetingMonitor ?? false,
                    autoStartOnRuleMatch:
                      capturePrefs?.autoStartOnRuleMatch ?? false,
                    copyDictationToClipboard: nextChecked,
                  });
                } else {
                  setLocalCopyDictation(nextChecked);
                }
              }}
            />
            <span>Auto-copy dictation</span>
          </label>
        </div>

        <div className="quiet-header-row">
          <button type="submit" className="btn btn-primary">
            <Icon name="mic" />
            <span>Start recording</span>
          </button>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
        </div>
      </form>

      <div className="quiet-header-row">
        <button
          type="button"
          className="quiet-tab"
          aria-expanded={showRules}
          onClick={() => setShowRules((v) => !v)}
        >
          <span>Source Rules</span>
          <span className="mono">({sourceRules.length})</span>
        </button>
      </div>

      {showRules && (
        <div className="field-stack" aria-label="Source Rules manager">
          <ul className="quiet-list">
            {sourceRules.map((rule) => (
              <li key={rule.id} className="stream-choice-row">
                <label className="stream-choice-label">
                  <input
                    type="checkbox"
                    checked={rule.enabled}
                    aria-label={`Enable Source Rule ${rule.matchPattern}`}
                    onChange={() =>
                      void onToggleSourceRule(rule.id, !rule.enabled)
                    }
                  />
                  <span className="mono">{rule.matchPattern}</span>
                </label>
                <div className="field-inline">
                  <span className="field-label">
                    {rule.targetSubArea
                      ? `${rule.targetArea} / ${rule.targetSubArea}`
                      : rule.targetArea}
                  </span>
                  <button
                    type="button"
                    className="quiet-tab"
                    aria-label={`Delete Source Rule ${rule.matchPattern}`}
                    onClick={() => void onDeleteSourceRule(rule.id)}
                  >
                    Remove
                  </button>
                </div>
              </li>
            ))}
          </ul>

          <form
            className="field-inline"
            onSubmit={(e) => void handleAddRule(e)}
            aria-label="Add Source Rule"
          >
            <input
              aria-label="Rule match pattern"
              className="text-input"
              type="text"
              placeholder="App ID or binary"
              value={newRulePattern}
              onChange={(e) => setNewRulePattern(e.target.value)}
            />
            <select
              aria-label="Rule match field"
              className="select-control mono"
              value={newRuleField}
              onChange={(e) =>
                setNewRuleField(e.target.value as SourceRuleMatchField)
              }
            >
              <option value="portal.app_id">portal.app_id</option>
              <option value="application.id">application.id</option>
              <option value="binary">binary</option>
              <option value="any">any</option>
            </select>
            <select
              aria-label="Rule target Area"
              className="select-control"
              value={newRuleArea}
              onChange={(e) => setNewRuleArea(e.target.value as Area)}
            >
              {PRIMARY_AREAS.map((a) => (
                <option key={a} value={a}>
                  {a}
                </option>
              ))}
            </select>
            {newRuleArea === "Meetings" && (
              <select
                aria-label="Rule target sub-area"
                className="select-control"
                value={newRuleSubArea}
                onChange={(e) => setNewRuleSubArea(e.target.value)}
              >
                {MEETINGS_SUB_AREAS.map((sub) => (
                  <option key={sub} value={sub}>
                    {sub}
                  </option>
                ))}
              </select>
            )}
            <button type="submit" className="btn">
              Add rule
            </button>
          </form>
        </div>
      )}
    </section>
  );
}
