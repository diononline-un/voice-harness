import React from "react";
import type { TelemetrySnapshot } from "../types";

export interface TelemetryStatusBarProps {
  telemetry: TelemetrySnapshot;
}

export function TelemetryStatusBar({
  telemetry,
}: TelemetryStatusBarProps): React.ReactElement {
  return (
    <footer
      className="vh-status-bar"
      aria-label="Engine telemetry and keyboard shortcuts"
    >
      <div className="status-cluster mono">
        <span>Model: {telemetry.activeModel}</span>
        <span>·</span>
        <span>{telemetry.cpuRtfLabel}</span>
        <span>·</span>
        <span>
          Polish: {telemetry.sessionPolishTokens.toLocaleString("en-US")} tok
        </span>
      </div>
      <div className="status-cluster mono">
        <span>
          Memory: {telemetry.vocabTermCount} vocab terms ·{" "}
          {telemetry.contextSourceCount} repos
        </span>
        <span>·</span>
        <span>Ctrl+K Search · Space Play · Ctrl+Shift+R Record</span>
      </div>
    </footer>
  );
}
