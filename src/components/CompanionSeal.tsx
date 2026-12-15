import React from "react";
import type { CompanionEngineState } from "../types";

export interface CompanionSealProps {
  engineState: CompanionEngineState;
  pendingMemoryCards?: number;
  onClick?: () => void;
}

const STATE_LABELS: Record<CompanionEngineState, string> = {
  idle: "Voice Harness companion seal — idle",
  recording: "Voice Harness companion seal — recording",
  transcribing: "Voice Harness companion seal — transcribing",
  polishing: "Voice Harness companion seal — polishing",
};

export function CompanionSeal({
  engineState,
  pendingMemoryCards = 0,
  onClick,
}: CompanionSealProps): React.ReactElement {
  const isActive = engineState !== "idle";

  return (
    <span
      className={`companion-seal-wrap${onClick ? " is-clickable" : ""}`}
      data-engine-state={engineState}
      tabIndex={onClick ? 0 : undefined}
      title={onClick ? "Open Harness Memory" : undefined}
      onClick={onClick}
      onKeyDown={
        onClick
          ? (e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                onClick();
              }
            }
          : undefined
      }
    >
      <svg
        className={`companion-seal${isActive ? " is-active" : ""}`}
        viewBox="0 0 24 24"
        role="img"
        aria-label={STATE_LABELS[engineState]}
      >
        <path
          fill="var(--surface-2)"
          stroke="var(--line-strong)"
          strokeWidth="1"
          d="M3 12C3 5 5 3 12 3C19 3 21 5 21 12C21 19 19 21 12 21C5 21 3 19 3 12Z"
        />
        <rect
          x="6"
          y="11.2"
          width="12"
          height="1.6"
          rx="0.8"
          fill="var(--ink-secondary)"
        />
        <g className="seal-needle">
          <path d="M12 5L14.2 12L9.8 12Z" fill="var(--accent-fill)" />
          <path d="M12 19L9.8 12L14.2 12Z" fill="var(--ink-primary)" />
        </g>
        <circle cx="12" cy="12" r="1.2" fill="var(--ground)" />
      </svg>
      {pendingMemoryCards > 0 && (
        <span
          className="seal-memory-badge mono"
          aria-label={`${pendingMemoryCards} unread Memory Cards`}
          title={`${pendingMemoryCards} unread Memory Cards`}
        >
          ?
        </span>
      )}
    </span>
  );
}
