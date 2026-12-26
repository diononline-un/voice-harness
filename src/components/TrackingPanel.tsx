import React, { useEffect, useState } from "react";
import { formatDurationMs, vhIpc, type VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  TrackingSettings,
  UpdateTrackingSettingsInput,
  WorkspaceTrackingSnapshot,
} from "../types";

export interface TrackingPanelProps {
  client?: VhIpcClient;
  workspaceId: string;
  activeCapture?: CaptureDetail | null;
  trackingSnapshot?: WorkspaceTrackingSnapshot | null;
  onSnapshotChange?: (snapshot: WorkspaceTrackingSnapshot) => void;
  onSeekCurrentCaptureMs?: (targetMs: number) => void;
  onJumpToCaptureMs?: (captureId: string, targetMs: number) => void;
}

function defaultTrackingSettings(workspaceId: string): TrackingSettings {
  return {
    workspaceId,
    enabled: false,
    autoAnalyzeOnTranscribe: false,
    trackOutcomes: true,
    trackMeetingProgress: true,
    trackProjectTracks: true,
  };
}

function formatProgressStatusLabel(status: string): string {
  switch (status) {
    case "on_track":
      return "On Track";
    case "in_progress":
      return "In Progress";
    case "blocked":
      return "Blocked";
    case "completed":
      return "Completed";
    case "not_started":
      return "Not Started";
    case "at_risk":
      return "At Risk";
    case "paused":
      return "Paused";
    case "active":
      return "Active";
    default:
      return status;
  }
}

export function TrackingPanel({
  client = vhIpc,
  workspaceId,
  activeCapture = null,
  trackingSnapshot: externalSnapshot = null,
  onSnapshotChange,
  onSeekCurrentCaptureMs,
  onJumpToCaptureMs,
}: TrackingPanelProps): React.ReactElement {
  const [loadedSnapshot, setLoadedSnapshot] =
    useState<WorkspaceTrackingSnapshot | null>(null);
  const [isUpdating, setIsUpdating] = useState<boolean>(false);
  const [isAnalyzing, setIsAnalyzing] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [showNewTrackForm, setShowNewTrackForm] = useState<boolean>(false);
  const [trackNameDraft, setTrackNameDraft] = useState<string>("");
  const [trackStatusDraft, setTrackStatusDraft] = useState<string>("active");
  const [trackProgressDraft, setTrackProgressDraft] = useState<string>("25");
  const [trackOutcomeDraft, setTrackOutcomeDraft] = useState<string>("");

  const snapshot = externalSnapshot ?? loadedSnapshot;
  const settings = snapshot?.settings ?? defaultTrackingSettings(workspaceId);
  const insight = snapshot?.activeCaptureInsight ?? null;
  const projectTracks = snapshot?.projectTracks ?? [];

  useEffect(() => {
    if (!workspaceId || externalSnapshot) return;
    let cancelled = false;
    void client
      .getTrackingSnapshot(workspaceId, activeCapture?.id ?? null)
      .then((next) => {
        if (!cancelled) {
          setLoadedSnapshot(next);
          setErrorMsg(null);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [client, workspaceId, activeCapture?.id, externalSnapshot]);

  function commitSnapshot(next: WorkspaceTrackingSnapshot): void {
    setLoadedSnapshot(next);
    onSnapshotChange?.(next);
  }

  async function refreshSnapshot(): Promise<void> {
    if (!workspaceId) return;
    const next = await client.getTrackingSnapshot(
      workspaceId,
      activeCapture?.id ?? null
    );
    commitSnapshot(next);
  }

  async function handleUpdateSetting(
    patch: Omit<UpdateTrackingSettingsInput, "workspaceId">
  ): Promise<void> {
    if (!workspaceId || isUpdating) return;
    setIsUpdating(true);
    setErrorMsg(null);
    try {
      const updatedSettings = await client.updateTrackingSettings({
        workspaceId,
        ...patch,
      });
      const base: WorkspaceTrackingSnapshot = snapshot ?? {
        settings: updatedSettings,
        activeCaptureInsight: null,
        projectTracks: [],
      };
      commitSnapshot({
        ...base,
        settings: updatedSettings,
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsUpdating(false);
    }
  }

  async function handleAnalyzeTranscript(): Promise<void> {
    if (!activeCapture || !settings.enabled || isAnalyzing) return;
    setIsAnalyzing(true);
    setErrorMsg(null);
    try {
      const next = await client.analyzeCaptureTranscript(activeCapture.id, true);
      commitSnapshot(next);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsAnalyzing(false);
    }
  }

  async function handleSaveTrack(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const name = trackNameDraft.trim();
    if (!workspaceId || !name) return;
    setErrorMsg(null);
    const pct = Math.min(
      100,
      Math.max(0, Number.parseInt(trackProgressDraft, 10) || 0)
    );
    try {
      await client.upsertProjectTrack(
        workspaceId,
        name,
        trackStatusDraft,
        pct,
        trackOutcomeDraft.trim()
      );
      setTrackNameDraft("");
      setTrackOutcomeDraft("");
      setShowNewTrackForm(false);
      await refreshSnapshot();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleDeleteTrack(trackId: string): Promise<void> {
    setErrorMsg(null);
    try {
      await client.deleteProjectTrack(trackId);
      await refreshSnapshot();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  return (
    <section
      className="tracking-panel"
      aria-label="Transcript Analysis and Tracking"
    >
      <div className="tracking-toggle-row">
        <span className="quiet-group-label">Transcript Analysis</span>
        <button
          type="button"
          role="switch"
          aria-label="Transcript Analysis"
          aria-checked={settings.enabled}
          className="tracking-switch"
          disabled={!workspaceId || isUpdating}
          onClick={() =>
            void handleUpdateSetting({ enabled: !settings.enabled })
          }
        >
          {settings.enabled ? "Enabled" : "Off"}
        </button>
      </div>

      {!settings.enabled ? (
        <span className="date-subgroup-label">
          Transcript analysis is disabled for this Workspace. Enable it above to
          extract outcomes, meeting progress, and project tracks.
        </span>
      ) : (
        <>
          <div
            className="tracking-section"
            role="group"
            aria-label="Tracking dimensions"
          >
            <label className="stream-choice-label field-label">
              <input
                type="checkbox"
                checked={settings.trackOutcomes}
                disabled={isUpdating}
                onChange={(e) =>
                  void handleUpdateSetting({ trackOutcomes: e.target.checked })
                }
              />
              <span>Outcomes &amp; Decisions</span>
            </label>
            <label className="stream-choice-label field-label">
              <input
                type="checkbox"
                checked={settings.trackMeetingProgress}
                disabled={isUpdating}
                onChange={(e) =>
                  void handleUpdateSetting({
                    trackMeetingProgress: e.target.checked,
                  })
                }
              />
              <span>Meeting Progress</span>
            </label>
            <label className="stream-choice-label field-label">
              <input
                type="checkbox"
                checked={settings.trackProjectTracks}
                disabled={isUpdating}
                onChange={(e) =>
                  void handleUpdateSetting({
                    trackProjectTracks: e.target.checked,
                  })
                }
              />
              <span>Project Tracks</span>
            </label>
            <label className="stream-choice-label field-label">
              <input
                type="checkbox"
                checked={settings.autoAnalyzeOnTranscribe}
                disabled={isUpdating}
                onChange={(e) =>
                  void handleUpdateSetting({
                    autoAnalyzeOnTranscribe: e.target.checked,
                  })
                }
              />
              <span>Auto-analyze on transcribe</span>
            </label>
          </div>

          <button
            type="button"
            className="btn btn-primary"
            disabled={!activeCapture || isAnalyzing}
            onClick={() => void handleAnalyzeTranscript()}
          >
            {isAnalyzing ? "Analyzing..." : "Analyze Transcript"}
          </button>

          {errorMsg && (
            <div className="retention-notice" role="alert">
              <span>{errorMsg}</span>
            </div>
          )}

          {settings.trackMeetingProgress && insight && (
            <div
              className="tracking-section"
              aria-label="Meeting Progress"
            >
              <div className="quiet-header-row">
                <span className="field-label">Meeting Progress</span>
                <span className="track-status-badge">
                  {formatProgressStatusLabel(insight.progress.status)}
                </span>
              </div>
              <div className="tracking-progress-wrap">
                <div className="quiet-header-row">
                  <span className="field-label">Completion</span>
                  <span className="field-label mono">
                    {insight.progress.progressPercent}%
                  </span>
                </div>
                <div className="tracking-progress-bar">
                  <div
                    className="tracking-progress-fill"
                    style={{ width: `${insight.progress.progressPercent}%` }}
                  />
                </div>
                {insight.progress.summary && (
                  <span className="field-label">
                    {insight.progress.summary}
                  </span>
                )}
              </div>
            </div>
          )}

          {settings.trackOutcomes && insight && (
            <div
              className="tracking-section"
              aria-label="Outcomes and Decisions"
            >
              <span className="field-label">Outcomes &amp; Decisions</span>
              {insight.outcomes.length > 0 ? (
                <ul className="tracking-outcome-list">
                  {insight.outcomes.map((item) => (
                    <li key={item.id} className="tracking-outcome-row">
                      <div className="quiet-header-row">
                        <span className="outcome-kind-badge">{item.kind}</span>
                        {onSeekCurrentCaptureMs && (
                          <button
                            type="button"
                            className="quiet-link-btn mono"
                            onClick={() =>
                              onSeekCurrentCaptureMs(item.sourceMs)
                            }
                          >
                            Jump to {formatDurationMs(item.sourceMs)}
                          </button>
                        )}
                      </div>
                      <span>{item.summary}</span>
                    </li>
                  ))}
                </ul>
              ) : (
                <span className="date-subgroup-label">
                  No outcomes recorded for this Capture yet.
                </span>
              )}
            </div>
          )}

          {settings.trackProjectTracks && (
            <div
              className="tracking-section"
              aria-label="Project Tracks"
            >
              <div className="quiet-header-row">
                <span className="field-label">Project Tracks</span>
                <button
                  type="button"
                  className="quiet-tab"
                  aria-expanded={showNewTrackForm}
                  onClick={() => setShowNewTrackForm((prev) => !prev)}
                >
                  {showNewTrackForm ? "Cancel" : "Add track"}
                </button>
              </div>

              {showNewTrackForm && (
                <form
                  className="provider-worker-form"
                  onSubmit={(e) => void handleSaveTrack(e)}
                >
                  <label className="sr-only" htmlFor="vh-track-name-input">
                    Track name
                  </label>
                  <input
                    id="vh-track-name-input"
                    className="text-input"
                    type="text"
                    placeholder="Track name"
                    value={trackNameDraft}
                    onChange={(e) => setTrackNameDraft(e.target.value)}
                  />
                  <div className="calendar-form-row">
                    <label className="sr-only" htmlFor="vh-track-status-select">
                      Track status
                    </label>
                    <select
                      id="vh-track-status-select"
                      className="select-control"
                      value={trackStatusDraft}
                      onChange={(e) => setTrackStatusDraft(e.target.value)}
                    >
                      <option value="active">Active</option>
                      <option value="at_risk">At Risk</option>
                      <option value="blocked">Blocked</option>
                      <option value="completed">Completed</option>
                      <option value="paused">Paused</option>
                    </select>
                    <label
                      className="sr-only"
                      htmlFor="vh-track-progress-input"
                    >
                      Track progress percent
                    </label>
                    <input
                      id="vh-track-progress-input"
                      className="text-input context-budget-input mono"
                      type="number"
                      min={0}
                      max={100}
                      value={trackProgressDraft}
                      onChange={(e) => setTrackProgressDraft(e.target.value)}
                    />
                  </div>
                  <label className="sr-only" htmlFor="vh-track-outcome-input">
                    Latest outcome
                  </label>
                  <input
                    id="vh-track-outcome-input"
                    className="text-input"
                    type="text"
                    placeholder="Latest outcome summary"
                    value={trackOutcomeDraft}
                    onChange={(e) => setTrackOutcomeDraft(e.target.value)}
                  />
                  <button type="submit" className="btn">
                    Save track
                  </button>
                </form>
              )}

              {projectTracks.length > 0 ? (
                <ul className="project-track-list">
                  {projectTracks.map((trk) => (
                    <li key={trk.id} className="project-track-row">
                      <div className="quiet-header-row">
                        <span className="meeting-title">{trk.name}</span>
                        <div className="field-inline">
                          <span className="track-status-badge">
                            {formatProgressStatusLabel(trk.status)} ·{" "}
                            <span className="mono">{trk.progressPercent}%</span>
                          </span>
                          <button
                            type="button"
                            className="quiet-link-btn"
                            aria-label={`Remove track ${trk.name}`}
                            onClick={() => void handleDeleteTrack(trk.id)}
                          >
                            Remove
                          </button>
                        </div>
                      </div>
                      {trk.latestOutcome && (
                        <span className="field-label">{trk.latestOutcome}</span>
                      )}
                      {trk.lastCaptureId &&
                        trk.lastCaptureTitle &&
                        onJumpToCaptureMs && (
                          <button
                            type="button"
                            className="quiet-link-btn"
                            onClick={() =>
                              onJumpToCaptureMs(trk.lastCaptureId!, 0)
                            }
                          >
                            {trk.lastCaptureTitle}
                          </button>
                        )}
                    </li>
                  ))}
                </ul>
              ) : (
                <span className="date-subgroup-label">
                  No project tracks yet.
                </span>
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}
