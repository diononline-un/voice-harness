import React from "react";
import { formatDurationMs } from "../lib/ipc";
import type { CaptureDetail } from "../types";
import { Icon } from "./Icons";

export interface PlayerWaveformProps {
  capture: CaptureDetail;
  currentTimeMs: number;
  isPlaying: boolean;
  onTogglePlay: () => void;
  onSeekMs: (targetMs: number) => void;
  onTogglePin: () => void;
  speakerFilterId: string | null;
  onToggleSpeakerFilter: (speakerId: string) => void;
}

export function PlayerWaveform({
  capture,
  currentTimeMs,
  isPlaying,
  onTogglePlay,
  onSeekMs,
  onTogglePin,
  speakerFilterId,
  onToggleSpeakerFilter,
}: PlayerWaveformProps): React.ReactElement {
  const peaks =
    capture.waveformPeaks20hz.length > 0
      ? capture.waveformPeaks20hz
      : [24, 48, 64, 52, 38, 60, 74, 56];

  const pct =
    capture.durationMs > 0
      ? Math.min(100, Math.max(0, (currentTimeMs / capture.durationMs) * 100))
      : 0;
  const playedBars = Math.round((pct / 100) * peaks.length);

  function handleWaveformClick(e: React.MouseEvent<HTMLDivElement>): void {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) {
      onSeekMs(Math.round(capture.durationMs * 0.5));
      return;
    }
    const ratio = Math.min(
      1,
      Math.max(0, (e.clientX - rect.left) / rect.width)
    );
    onSeekMs(Math.round(ratio * capture.durationMs));
  }

  function handleWaveformKeyDown(e: React.KeyboardEvent<HTMLDivElement>): void {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      onSeekMs(Math.min(capture.durationMs, currentTimeMs + 5_000));
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      onSeekMs(Math.max(0, currentTimeMs - 5_000));
    }
  }

  const showMeetingSpeakerTrack =
    capture.captureKind === "Capture-Meeting" && capture.speakers.length > 0;

  return (
    <section className="quiet-player" aria-label="Audio playback and waveform">
      {capture.mediaStorageKind === "removed" ? (
        <div className="quiet-header-row">
          <p className="retention-notice">
            Media file removed per Retention Policy · Transcript and Polish
            Outputs preserved
          </p>
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={capture.pinned}
            onClick={onTogglePin}
          >
            <Icon name="pin" />
            <span>{capture.pinned ? "Pinned" : "Pin"}</span>
          </button>
        </div>
      ) : (
        <div className="quiet-header-row">
          <div className="field-inline">
            <button
              type="button"
              className="btn btn-primary"
              aria-label={isPlaying ? "Pause" : "Play"}
              onClick={onTogglePlay}
            >
              <Icon name={isPlaying ? "pause" : "play"} />
              <span>{isPlaying ? "Pause" : "Play"}</span>
            </button>
            <span className="mono field-label">
              {formatDurationMs(currentTimeMs)} /{" "}
              {formatDurationMs(capture.durationMs)}
            </span>
          </div>

          <button
            type="button"
            className="quiet-tab"
            aria-pressed={capture.pinned}
            onClick={onTogglePin}
          >
            <Icon name="pin" />
            <span>{capture.pinned ? "Pinned" : "Pin"}</span>
          </button>
        </div>
      )}

      <div
        className="waveform-track"
        role="slider"
        tabIndex={0}
        aria-label="Audio waveform timeline"
        aria-valuemin={0}
        aria-valuemax={Math.floor(capture.durationMs / 1000)}
        aria-valuenow={Math.floor(currentTimeMs / 1000)}
        onClick={handleWaveformClick}
        onKeyDown={handleWaveformKeyDown}
      >
        {peaks.map((peak, idx) => (
          <span
            key={idx}
            className={`wave-bar${idx < playedBars ? " is-played" : ""}`}
            style={{ height: `${Math.max(16, peak)}%` }}
          />
        ))}
      </div>

      {showMeetingSpeakerTrack && (
        <div className="talktime-wrap">
          <div className="talktime-bar" aria-label="Synchronized speaker track">
            {capture.timelineSegments.map((seg, idx) => {
              const speaker =
                capture.speakers.find((s) => s.id === seg.speakerId) ??
                capture.speakers[0];
              return (
                <button
                  key={`${seg.speakerId}-${idx}`}
                  type="button"
                  className="talktime-seg"
                  style={{ width: `${seg.widthPct}%` }}
                  title={`${speaker.name} at ${formatDurationMs(seg.startMs)}`}
                  aria-label={`Jump to ${speaker.name} at ${formatDurationMs(
                    seg.startMs
                  )}`}
                  onClick={() => onSeekMs(seg.startMs)}
                >
                  <span
                    className="talktime-fill"
                    style={{ background: `var(${speaker.colorVar})` }}
                  />
                </button>
              );
            })}
          </div>

          <div className="capture-meta-row">
            {capture.speakers.map((spk) => (
              <button
                key={spk.id}
                type="button"
                className="quiet-tab"
                aria-pressed={speakerFilterId === spk.id}
                onClick={() => onToggleSpeakerFilter(spk.id)}
              >
                <span
                  className="spk-dot"
                  style={{ background: `var(${spk.colorVar})` }}
                />
                <span>{spk.name}</span>
                <span className="mono">{spk.sharePct}%</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
