import React from "react";
import { formatDurationMs } from "../lib/ipc";
import type { CaptureDetail, HorizonEvent, TaskItem } from "../types";

export interface RightHorizonPaneProps {
  horizonEvents: HorizonEvent[];
  activeCapture: CaptureDetail | null;
  workspaceOpenTasks: TaskItem[];
  onRecordLiveEvent: () => void;
  onToggleTask: (taskId: string, done: boolean) => void;
  onSeekCurrentCaptureMs: (targetMs: number) => void;
  onJumpToCaptureMs: (captureId: string, targetMs: number) => void;
}

export function RightHorizonPane({
  horizonEvents,
  activeCapture,
  workspaceOpenTasks,
  onRecordLiveEvent,
  onToggleTask,
  onSeekCurrentCaptureMs,
  onJumpToCaptureMs,
}: RightHorizonPaneProps): React.ReactElement {
  const currentTasks = activeCapture?.tasks ?? [];
  const crossWorkspaceTasks = workspaceOpenTasks.filter(
    (t) => !activeCapture || t.captureId !== activeCapture.id
  );

  return (
    <aside
      className="vh-pane-right"
      aria-label="Upcoming schedule and Workspace tasks"
    >
      <section className="quiet-group" aria-label="Upcoming & Active">
        <span className="quiet-group-label">Upcoming &amp; Active</span>
        {horizonEvents.map((ev) => (
          <div
            key={ev.id}
            className={`quiet-meeting-row${ev.isLive ? " is-live" : ""}`}
          >
            <div className="field-stack">
              <span className="meeting-title">{ev.title}</span>
              <span className="field-label">
                {ev.isLive ? (
                  <>
                    ● {ev.timeLabel} · {ev.sourceHint}
                  </>
                ) : (
                  <>
                    <span className="mono">{ev.timeLabel}</span> ·{" "}
                    {ev.sourceHint}
                  </>
                )}
              </span>
            </div>
            {ev.isLive && (
              <button
                type="button"
                className="btn"
                onClick={onRecordLiveEvent}
              >
                Capture
              </button>
            )}
          </div>
        ))}
      </section>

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
    </aside>
  );
}
