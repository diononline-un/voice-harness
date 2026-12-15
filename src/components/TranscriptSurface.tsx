import React from "react";
import { formatDurationMs } from "../lib/ipc";
import type { CaptureDetail } from "../types";

export interface TranscriptSurfaceProps {
  capture: CaptureDetail;
  currentTimeMs: number;
  speakerFilterId: string | null;
  onSeekMs: (targetMs: number) => void;
  onUpdateBlockText: (blockId: string, nextText: string) => void;
}

export function TranscriptSurface({
  capture,
  currentTimeMs,
  speakerFilterId,
  onSeekMs,
  onUpdateBlockText,
}: TranscriptSurfaceProps): React.ReactElement {
  let activeBlockId = capture.blocks[0]?.id ?? null;
  for (const blk of capture.blocks) {
    if (currentTimeMs >= blk.startMs) {
      activeBlockId = blk.id;
    }
  }

  const visibleBlocks =
    capture.captureKind === "Capture-Meeting" && speakerFilterId
      ? capture.blocks.filter(
          (b) => !b.speakerId || b.speakerId === speakerFilterId
        )
      : capture.blocks;

  if (capture.captureKind === "Capture-Single") {
    return (
      <div
        className="transcript-single"
        aria-label="Continuous Capture-Single Transcript"
      >
        {visibleBlocks.map((blk) => (
          <article
            key={blk.id}
            className={`single-paragraph${
              activeBlockId === blk.id ? " is-current" : ""
            }`}
          >
            <button
              type="button"
              className="ts-btn mono"
              aria-label={`Jump to ${formatDurationMs(blk.startMs)}`}
              onClick={() => onSeekMs(blk.startMs)}
            >
              {formatDurationMs(blk.startMs)}
            </button>
            <textarea
              className="block-prose"
              rows={Math.max(2, Math.ceil(blk.text.length / 68))}
              aria-label={`Transcript paragraph at ${formatDurationMs(
                blk.startMs
              )}`}
              value={blk.text}
              onChange={(e) => onUpdateBlockText(blk.id, e.target.value)}
            />
          </article>
        ))}
      </div>
    );
  }

  return (
    <div
      className="transcript-sheet"
      aria-label="Speaker-attributed Capture-Meeting Transcript"
    >
      {visibleBlocks.map((blk) => {
        const speaker = capture.speakers.find(
          (s) => s.id === blk.speakerId
        ) ?? {
          name: "You (Mic)",
          colorVar: "--spk-1",
        };
        return (
          <article
            key={blk.id}
            className={`transcript-block${
              activeBlockId === blk.id ? " is-current" : ""
            }`}
          >
            <div className="block-header">
              <span className="speaker-label">
                <span
                  className="spk-dot"
                  style={{ background: `var(${speaker.colorVar})` }}
                />
                <span>{speaker.name}</span>
              </span>
              <button
                type="button"
                className="ts-btn mono"
                aria-label={`Jump to ${formatDurationMs(blk.startMs)}`}
                onClick={() => onSeekMs(blk.startMs)}
              >
                {formatDurationMs(blk.startMs)}
              </button>
            </div>
            <textarea
              className="block-prose"
              rows={Math.max(2, Math.ceil(blk.text.length / 68))}
              aria-label={`Spoken turn by ${speaker.name} at ${formatDurationMs(
                blk.startMs
              )}`}
              value={blk.text}
              onChange={(e) => onUpdateBlockText(blk.id, e.target.value)}
            />
          </article>
        );
      })}
    </div>
  );
}
