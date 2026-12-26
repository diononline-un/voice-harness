import React from "react";
import type { TelemetrySnapshot } from "../types";

export interface TelemetryStatusBarProps {
  telemetry: TelemetrySnapshot;
  onOpenEngine?: () => void;
}

export function TelemetryStatusBar({
  telemetry,
  onOpenEngine,
}: TelemetryStatusBarProps): React.ReactElement {
  return (
    <footer
      className="vh-status-bar"
      aria-label="Engine telemetry and keyboard shortcuts"
    >
      <div className="status-cluster mono">
        {onOpenEngine && (
          <button
            type="button"
            className="quiet-tab mono"
            onClick={onOpenEngine}
          >
            Engine
          </button>
        )}
        <span>Model: {telemetry.activeModel}</span>
        <span>{telemetry.cpuRtfLabel}</span>
        <span>
          Polish: {telemetry.sessionPolishTokens.toLocaleString("en-US")} tok
        </span>
      </div>
      <div className="status-cluster mono">
        <span>
          Memory: {telemetry.vocabTermCount} vocab terms ·{" "}
          {telemetry.contextSourceCount} repos
        </span>
        <span className="status-shortcuts">
          Ctrl+K Search · Space Play · Ctrl+Shift+R Record · Ctrl+Shift+D
          Dictate
        </span>
      </div>
    </footer>
  );
}
