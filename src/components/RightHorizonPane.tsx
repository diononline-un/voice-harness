import React from "react";
import { formatDurationMs, vhIpc, type VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  LlmSettingsSnapshot,
  McpConnectorStatus,
  PolishProfileSummary,
  TaskItem,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
  WorkspaceTrackingSnapshot,
} from "../types";
import { AgentWorkerPanel } from "./AgentWorkerPanel";
import { TrackingPanel } from "./TrackingPanel";
import { UpcomingCalendar } from "./UpcomingCalendar";

export interface RightHorizonPaneProps {
  upcomingCalendar: UpcomingCalendarSnapshot;
  isCalendarRefreshing: boolean;
  onRefreshCalendar: () => void;
  onSaveMatonKey: (apiKey: string) => Promise<void> | void;
  onClearMatonKey: () => Promise<void> | void;
  onAddIcsSource: (
    provider: "ics_file" | "ics_url",
    endpointOrPath: string
  ) => Promise<void> | void;
  onRemoveCalendarSource: (sourceId: string) => Promise<void> | void;
  onSelectCalendarEvent: (
    event: UpcomingCalendarEvent
  ) => Promise<void> | void;
  activeCapture: CaptureDetail | null;
  workspaceOpenTasks: TaskItem[];
  onToggleTask: (taskId: string, done: boolean) => void;
  onSeekCurrentCaptureMs: (targetMs: number) => void;
  onJumpToCaptureMs: (captureId: string, targetMs: number) => void;
  workspaceId?: string;
  client?: VhIpcClient;
  onImportIcsContent?: (
    label: string | null,
    rawIcs: string
  ) => Promise<void> | void;
  onLoadCalendarView?: (
    horizonDays: number,
    forceRefresh: boolean
  ) => Promise<UpcomingCalendarSnapshot>;
  llmSettings?: LlmSettingsSnapshot | null;
  polishProfiles?: PolishProfileSummary[];
  isPolishing?: boolean;
  polishError?: string | null;
  onRunPolish?: (
    profileId: string,
    providerOverride?: string | null,
    modelOverride?: string | null
  ) => Promise<void> | void;
  onCaptureUpdated?: () => Promise<void> | void;
  onOpenProvidersModal?: () => void;
  mcpStatus?: McpConnectorStatus | null;
  onMcpStatusChange?: (status: McpConnectorStatus) => void;
  trackingSnapshot?: WorkspaceTrackingSnapshot | null;
  onTrackingSnapshotChange?: (snapshot: WorkspaceTrackingSnapshot) => void;
}

export function RightHorizonPane({
  upcomingCalendar,
  isCalendarRefreshing,
  onRefreshCalendar,
  onSaveMatonKey,
  onClearMatonKey,
  onAddIcsSource,
  onRemoveCalendarSource,
  onSelectCalendarEvent,
  activeCapture,
  workspaceOpenTasks,
  onToggleTask,
  onSeekCurrentCaptureMs,
  onJumpToCaptureMs,
  workspaceId,
  client = vhIpc,
  onImportIcsContent,
  onLoadCalendarView,
  llmSettings = null,
  polishProfiles,
  isPolishing = false,
  polishError = null,
  onRunPolish,
  onCaptureUpdated,
  onOpenProvidersModal,
  mcpStatus = null,
  onMcpStatusChange,
  trackingSnapshot = null,
  onTrackingSnapshotChange,
}: RightHorizonPaneProps): React.ReactElement {
  const resolvedWorkspaceId =
    workspaceId ||
    upcomingCalendar.workspaceId ||
    activeCapture?.workspaceId ||
    "";
  const currentTasks = activeCapture?.tasks ?? [];
  const crossWorkspaceTasks = workspaceOpenTasks.filter(
    (t) => !activeCapture || t.captureId !== activeCapture.id
  );

  return (
    <aside
      className="vh-pane-right"
      aria-label="Upcoming schedule and Workspace tasks"
    >
      <UpcomingCalendar
        snapshot={upcomingCalendar}
        isRefreshing={isCalendarRefreshing}
        onRefresh={onRefreshCalendar}
        onSaveMatonKey={onSaveMatonKey}
        onClearMatonKey={onClearMatonKey}
        onAddIcsSource={onAddIcsSource}
        onRemoveSource={onRemoveCalendarSource}
        onSelectEvent={onSelectCalendarEvent}
        workspaceId={resolvedWorkspaceId}
        client={client}
        onImportIcsContent={onImportIcsContent}
        onLoadCalendarView={onLoadCalendarView}
      />

      <section className="quiet-group" aria-label="Tasks · This Capture">
        <span className="quiet-group-label">Tasks · This Capture</span>
        {currentTasks.length > 0 ? (
          <div className="quiet-todo-list">
            {currentTasks.map((task) => (
              <div key={task.id} className="quiet-todo-item">
                <input
                  id={`vh-task-${task.id}`}
                  className="todo-check"
                  type="checkbox"
                  checked={task.done}
                  aria-label={`Complete task: ${task.text}`}
                  onChange={(e) => onToggleTask(task.id, e.target.checked)}
                />
                <div className="todo-body">
                  <label
                    htmlFor={`vh-task-${task.id}`}
                    className={`todo-text${task.done ? " is-done" : ""}`}
                  >
                    {task.text}
                  </label>
                  <button
                    type="button"
                    className="quiet-link-btn mono"
                    onClick={() => onSeekCurrentCaptureMs(task.sourceMs)}
                  >
                    Jump to {formatDurationMs(task.sourceMs)}
                  </button>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <span className="date-subgroup-label">No open tasks</span>
        )}
      </section>

      {crossWorkspaceTasks.length > 0 && (
        <section className="quiet-group" aria-label="Open Across Workspace">
          <span className="quiet-group-label">Open Across Workspace</span>
          <div className="quiet-todo-list">
            {crossWorkspaceTasks.map((task) => (
              <div key={task.id} className="quiet-todo-item">
                <input
                  id={`vh-cross-task-${task.id}`}
                  className="todo-check"
                  type="checkbox"
                  checked={task.done}
                  aria-label={`Complete task: ${task.text}`}
                  onChange={(e) => onToggleTask(task.id, e.target.checked)}
                />
                <div className="todo-body">
                  <label
                    htmlFor={`vh-cross-task-${task.id}`}
                    className="todo-text"
                  >
                    {task.text}
                  </label>
                  <button
                    type="button"
                    className="quiet-link-btn"
                    onClick={() =>
                      onJumpToCaptureMs(task.captureId, task.sourceMs)
                    }
                  >
                    <span>{task.captureTitle}</span>
                    <span>·</span>
                    <span className="mono">
                      {formatDurationMs(task.sourceMs)}
                    </span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      <AgentWorkerPanel
        client={client}
        activeCapture={activeCapture}
        llmSettings={llmSettings}
        polishProfiles={polishProfiles}
        isPolishing={isPolishing}
        polishError={polishError}
        onRunPolish={onRunPolish}
        onCaptureUpdated={onCaptureUpdated}
        onOpenProvidersModal={onOpenProvidersModal}
        mcpStatus={mcpStatus}
        onMcpStatusChange={onMcpStatusChange}
      />

      <TrackingPanel
        client={client}
        workspaceId={resolvedWorkspaceId}
        activeCapture={activeCapture}
        trackingSnapshot={trackingSnapshot}
        onSnapshotChange={onTrackingSnapshotChange}
        onSeekCurrentCaptureMs={onSeekCurrentCaptureMs}
        onJumpToCaptureMs={onJumpToCaptureMs}
      />
    </aside>
  );
}
