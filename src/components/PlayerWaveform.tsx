import React, { useEffect, useMemo, useRef, useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import type { CaptureDetail, ManualCleanupMode } from "../types";
import { Icon } from "./Icons";

export interface PlayerWaveformProps {
  capture: CaptureDetail;
  mediaStreamUrl?: string | null;
  currentTimeMs: number;
  isPlaying: boolean;
  onTogglePlay: () => void;
  onSeekMs: (targetMs: number) => void;
  onTogglePin: () => void;
  speakerFilterId: string | null;
  onToggleSpeakerFilter: (speakerId: string) => void;
  onManualCleanup?: (mode: ManualCleanupMode) => void;
  onPlaybackTimeUpdate?: (currentMs: number) => void;
  onPlaybackEnded?: () => void;
  hideSpeakerBar?: boolean;
}

const MAX_DISPLAY_WAVEFORM_BARS = 120;

function buildNormalizedDisplayPeaks(
  rawPeaks: number[],
  channels: number
): number[] {
  if (rawPeaks.length === 0) {
    return [24, 48, 64, 52, 38, 60, 74, 56];
  }

  // Collapse interleaved dual-channel 20 Hz peaks ([mic, app]) into envelope buckets
  const monoBuckets: number[] = [];
  if (channels >= 2 && rawPeaks.length >= 2) {
    for (let i = 0; i < rawPeaks.length; i += channels) {
      let maxCh = 0;
      for (let c = 0; c < channels && i + c < rawPeaks.length; c += 1) {
        if (rawPeaks[i + c] > maxCh) {
          maxCh = rawPeaks[i + c];
        }
      }
      monoBuckets.push(maxCh);
    }
  } else {
    monoBuckets.push(...rawPeaks);
  }

  // Max-pool long 20 Hz arrays down to <= 120 crisp visual bars
  let pooled: number[];
  if (monoBuckets.length <= MAX_DISPLAY_WAVEFORM_BARS) {
    pooled = monoBuckets;
  } else {
    pooled = [];
    for (let b = 0; b < MAX_DISPLAY_WAVEFORM_BARS; b += 1) {
      const start = Math.floor(
        (b * monoBuckets.length) / MAX_DISPLAY_WAVEFORM_BARS
      );
      const end = Math.max(
        start + 1,
        Math.floor(((b + 1) * monoBuckets.length) / MAX_DISPLAY_WAVEFORM_BARS)
      );
      let bucketMax = 0;
      for (let i = start; i < end && i < monoBuckets.length; i += 1) {
        if (monoBuckets[i] > bucketMax) {
          bucketMax = monoBuckets[i];
        }
      }
      pooled.push(bucketMax);
    }
  }

  // Scale u8 perceptual peaks (0..255) into 0..100% CSS bar heights while preserving 0..100 seed arrays
  const scale = pooled.some((p) => p > 100) ? 100 / 255 : 1;
  return pooled.map((p) => Math.min(100, Math.max(12, Math.round(p * scale))));
}

export function PlayerWaveform({
  capture,
  mediaStreamUrl = null,
  currentTimeMs,
  isPlaying,
  onTogglePlay,
  onSeekMs,
  onTogglePin,
  speakerFilterId,
  onToggleSpeakerFilter,
  onManualCleanup,
  onPlaybackTimeUpdate,
  onPlaybackEnded,
  hideSpeakerBar = false,
}: PlayerWaveformProps): React.ReactElement {
  const [playbackRate, setPlaybackRate] = useState<number>(1);
  const [showCleanupMenu, setShowCleanupMenu] = useState(false);
  const [mediaActivated, setMediaActivated] = useState(false);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const lastMediaReportedMsRef = useRef<number | null>(null);
  const onPlaybackEndedRef = useRef(onPlaybackEnded);
  onPlaybackEndedRef.current = onPlaybackEnded;

  const isMediaAvailable =
    capture.mediaStorageKind !== "removed" && Boolean(mediaStreamUrl);

  useEffect(() => {
    setShowCleanupMenu(false);
    setMediaActivated(false);
    lastMediaReportedMsRef.current = null;
  }, [capture.id]);

  useEffect(() => {
    if (isPlaying) {
      setMediaActivated(true);
    }
  }, [isPlaying]);

  // Preserve chosen playback speed across capture switches and src reloads
  useEffect(() => {
    const el =
      capture.mediaType === "video" ? videoRef.current : audioRef.current;
    if (!el || capture.mediaStorageKind === "removed") return;
    try {
      el.defaultPlaybackRate = playbackRate;
      el.playbackRate = playbackRate;
    } catch {
      // Ignore jsdom stub
    }
  }, [
    playbackRate,
    mediaStreamUrl,
    capture.id,
    capture.mediaType,
    capture.mediaStorageKind,
  ]);

  // Synchronize HTMLMediaElement currentTime when user scrubs waveform, talk-time bar, or block timestamps
  useEffect(() => {
    const el =
      capture.mediaType === "video" ? videoRef.current : audioRef.current;
    if (!el || capture.mediaStorageKind === "removed") return;
    if (
      lastMediaReportedMsRef.current !== null &&
      Math.abs(currentTimeMs - lastMediaReportedMsRef.current) <= 300
    ) {
      return;
    }
    if (!isPlaying && el.readyState === 0) {
      return;
    }
    const targetSec = Math.max(0, currentTimeMs / 1000);
    if (Math.abs(el.currentTime - targetSec) > 0.35) {
      try {
        el.currentTime = targetSec;
      } catch {
        // Ignore seek errors on unloaded jsdom media elements
      }
    }
  }, [currentTimeMs, isPlaying, capture.mediaType, capture.mediaStorageKind]);

  useEffect(() => {
    const el =
      capture.mediaType === "video" ? videoRef.current : audioRef.current;
    if (!el || !isMediaAvailable) {
      if (isPlaying) {
        onPlaybackEndedRef.current?.();
      }
      return;
    }
    if (isPlaying) {
      try {
        const targetSec = Math.max(0, currentTimeMs / 1000);
        if (
          currentTimeMs > 0 &&
          el.readyState >= 1 &&
          Math.abs(el.currentTime - targetSec) > 0.35
        ) {
          el.currentTime = targetSec;
        }
        const playPromise = el.play?.();
        if (playPromise && typeof playPromise.catch === "function") {
          playPromise.catch(() => {
            onPlaybackEndedRef.current?.();
          });
        }
      } catch {
        onPlaybackEndedRef.current?.();
      }
    } else if (!el.paused) {
      try {
        el.pause?.();
      } catch {
        // Ignore jsdom stub
      }
    }
  }, [isPlaying, isMediaAvailable, capture.mediaType, capture.mediaStorageKind]);

  const peaks = useMemo(
    () =>
      buildNormalizedDisplayPeaks(
        capture.waveformPeaks20hz,
        capture.waveformChannels
      ),
    [capture.waveformPeaks20hz, capture.waveformChannels]
  );

  const pct =
    capture.durationMs > 0
      ? Math.min(100, Math.max(0, (currentTimeMs / capture.durationMs) * 100))
      : 0;
  const playedBars = Math.round((pct / 100) * peaks.length);

  function handleWaveformClick(e: React.MouseEvent<HTMLDivElement>): void {
    lastMediaReportedMsRef.current = null;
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

  function handleBarClick(
    e: React.MouseEvent<HTMLSpanElement>,
    barIdx: number
  ): void {
    e.stopPropagation();
    if (peaks.length === 0 || capture.durationMs <= 0) return;
    lastMediaReportedMsRef.current = null;
    const targetMs = Math.round((barIdx / peaks.length) * capture.durationMs);
    onSeekMs(targetMs);
  }

  function handleWaveformKeyDown(e: React.KeyboardEvent<HTMLDivElement>): void {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      lastMediaReportedMsRef.current = null;
      onSeekMs(Math.min(capture.durationMs, currentTimeMs + 5_000));
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      lastMediaReportedMsRef.current = null;
      onSeekMs(Math.max(0, currentTimeMs - 5_000));
    }
  }

  function handleMediaTimeUpdate(
    e: React.SyntheticEvent<HTMLMediaElement>
  ): void {
    const el = e.currentTarget;
    if (el.paused) return;
    const nextMs = Math.round(el.currentTime * 1000);
    lastMediaReportedMsRef.current = nextMs;
    onPlaybackTimeUpdate?.(nextMs);
  }

  function handleMediaLoadedMetadata(
    e: React.SyntheticEvent<HTMLMediaElement>
  ): void {
    const el = e.currentTarget;
    const targetSec = Math.max(0, currentTimeMs / 1000);
    if (currentTimeMs > 0 && Math.abs(el.currentTime - targetSec) > 0.35) {
      try {
        el.currentTime = targetSec;
      } catch {
        // Ignore seek errors on unloaded jsdom media elements
      }
    }
  }

  function handleMediaEnded(): void {
    lastMediaReportedMsRef.current = null;
    onPlaybackEnded?.();
  }

  function triggerCleanup(mode: ManualCleanupMode): void {
    setShowCleanupMenu(false);
    onManualCleanup?.(mode);
  }

  const showMeetingSpeakerTrack =
    !hideSpeakerBar &&
    capture.captureKind === "Capture-Meeting" &&
    capture.speakers.length > 0;

  const cyclePlaybackRate = () => {
    const rates = [1, 1.25, 1.5, 2];
    const next = rates[(rates.indexOf(playbackRate) + 1) % rates.length];
    setPlaybackRate(next);
    if (audioRef.current) audioRef.current.playbackRate = next;
    if (videoRef.current) videoRef.current.playbackRate = next;
  };

  return (
    <section className="quiet-player" aria-label="Audio playback and waveform">
      {isMediaAvailable &&
        (mediaActivated || isPlaying) &&
        capture.mediaType === "video" &&
        mediaStreamUrl && (
        <video
          ref={videoRef}
          className="capture-video-stage"
          aria-label="Capture video stream"
          src={mediaStreamUrl}
          preload="none"
          playsInline
          onLoadedMetadata={handleMediaLoadedMetadata}
          onTimeUpdate={handleMediaTimeUpdate}
          onEnded={handleMediaEnded}
          onError={handleMediaEnded}
        />
      )}
      {isMediaAvailable &&
        (mediaActivated || isPlaying) &&
        capture.mediaType === "audio" &&
        mediaStreamUrl && (
        <audio
          ref={audioRef}
          aria-label="Capture audio stream"
          src={mediaStreamUrl}
          preload="none"
          onLoadedMetadata={handleMediaLoadedMetadata}
          onTimeUpdate={handleMediaTimeUpdate}
          onEnded={handleMediaEnded}
          onError={handleMediaEnded}
        />
      )}

      {capture.mediaStorageKind === "removed" ? (
        <div className="quiet-header-row">
          <p className="retention-notice">
            Media file removed per Retention Policy · Transcript and Polish
            Outputs preserved
          </p>
          <div className="field-inline">
            <button
              type="button"
              className="quiet-tab"
              aria-pressed={capture.pinned}
              onClick={onTogglePin}
            >
              <Icon name="pin" />
              <span>{capture.pinned ? "Pinned" : "Pin"}</span>
            </button>
            {onManualCleanup && (
              <button
                type="button"
                className="quiet-tab"
                aria-expanded={showCleanupMenu}
                aria-label="Manual cleanup"
                onClick={() => setShowCleanupMenu((v) => !v)}
              >
                Cleanup
              </button>
            )}
          </div>
        </div>
      ) : (
        <div className="vh-player-toolbar">
          <div className="vh-player-controls">
            <button
              type="button"
              className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
              aria-label={isPlaying ? "Pause" : "Play"}
              disabled={!isMediaAvailable}
              onClick={() => {
                if (!isMediaAvailable) return;
                onTogglePlay();
              }}
            >
              <Icon name={isPlaying ? "pause" : "play"} />
              <span>{isPlaying ? "Pause" : "Play"}</span>
            </button>
            <button
              type="button"
              className="vh-ghost-pill vh-magnetic num"
              aria-label="Back 10 seconds"
              onClick={() => onSeekMs(Math.max(0, currentTimeMs - 10_000))}
            >
              −10s
            </button>
            <button
              type="button"
              className="vh-ghost-pill vh-magnetic num"
              aria-label="Forward 10 seconds"
              onClick={() =>
                onSeekMs(Math.min(capture.durationMs, currentTimeMs + 10_000))
              }
            >
              +10s
            </button>
            <span className="mono vh-player-time">
              {formatDurationMs(currentTimeMs)} /{" "}
              {formatDurationMs(capture.durationMs)}
            </span>
          </div>

          <div className="vh-player-controls">
            <button
              type="button"
              className="vh-ghost-pill vh-magnetic num"
              aria-label="Playback speed"
              title="Cycle playback speed"
              onClick={cyclePlaybackRate}
            >
              {playbackRate}×
            </button>
            <button
              type="button"
              className={`vh-ghost-pill vh-magnetic ${
                capture.pinned ? "is-pinned" : ""
              }`}
              aria-pressed={capture.pinned}
              onClick={onTogglePin}
            >
              <Icon name="pin" />
              <span>{capture.pinned ? "Pinned" : "Pin"}</span>
            </button>
          </div>
        </div>
      )}

      {showCleanupMenu && onManualCleanup && (
        <div
          className="chip-list"
          role="group"
          aria-label="Manual cleanup options"
        >
          {capture.mediaStorageKind !== "removed" && (
            <button
              type="button"
              className="pill"
              onClick={() => triggerCleanup("keep_transcript_and_polish_only")}
            >
              Keep Transcript &amp; Polish only
            </button>
          )}
          <button
            type="button"
            className="pill"
            onClick={() => triggerCleanup("keep_media_only")}
          >
            Keep media only
          </button>
          <button
            type="button"
            className="pill"
            onClick={() => triggerCleanup("remove_completely")}
          >
            Remove completely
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
            data-bar-index={idx}
            className={`wave-bar${idx < playedBars ? " is-played" : ""}`}
            style={{ height: `${peak}%` }}
            onClick={(e) => handleBarClick(e, idx)}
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
