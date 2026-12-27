import React, { useEffect, useRef, useState } from "react";
import { formatBytesLabel, formatDurationMs } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type Area,
  type AudioTrackAssignment,
  type AudioTrackRole,
  type CaptureKind,
  type IngestMediaRequest,
  type MediaProbeResult,
  type MediaStorageKind,
} from "../types";

import { GlassSelect } from "./GlassSelect";
import { IconClose } from "./Icons";

export interface ImportMediaModalProps {
  workspaceId: string;
  onProbeFile: (path: string) => Promise<MediaProbeResult>;
  onSubmitImport: (request: IngestMediaRequest) => Promise<void>;
  onClose: () => void;
}

const TRACK_ROLE_OPTIONS: ReadonlyArray<{ value: AudioTrackRole; label: string }> = [
  { value: "mic", label: "Mic (You)" },
  { value: "app", label: "App / Speakers" },
  { value: "mixed", label: "Single / Mixed" },
  { value: "ignore", label: "Ignore" },
];

const AREA_OPTIONS: ReadonlyArray<{ value: Area; label: string }> = [
  { value: "Unsorted", label: "Unsorted" },
  ...PRIMARY_AREAS.map((a) => ({ value: a, label: a })),
];

const KIND_OPTIONS: ReadonlyArray<{ value: "" | CaptureKind; label: string }> = [
  { value: "", label: "Auto" },
  { value: "Capture-Single", label: "Dictation" },
  { value: "Capture-Meeting", label: "Meeting" },
];

const SUBAREA_OPTIONS: ReadonlyArray<{ value: string; label: string }> =
  MEETINGS_SUB_AREAS.map((sub) => ({ value: sub, label: sub }));

export function ImportMediaModal({
  workspaceId,
  onProbeFile,
  onSubmitImport,
  onClose,
}: ImportMediaModalProps): React.ReactElement {
  const [filePath, setFilePath] = useState<string>("");
  const [title, setTitle] = useState<string>("");
  const [area, setArea] = useState<Area>("Unsorted");
  const [subArea, setSubArea] = useState<string>("Work");
  const [captureKindOverride, setCaptureKindOverride] = useState<"" | CaptureKind>("");
  const [storageKind, setStorageKind] = useState<MediaStorageKind>("managed");
  const [probe, setProbe] = useState<MediaProbeResult | null>(null);
  const [trackRoles, setTrackRoles] = useState<Record<number, AudioTrackRole>>({});
  const [probeError, setProbeError] = useState<string | null>(null);
  const [isImporting, setIsImporting] = useState<boolean>(false);
  const probeReqSeq = useRef<number>(0);

  async function runProbe(targetPath: string): Promise<void> {
    const trimmed = targetPath.trim();
    if (!trimmed) {
      setProbe(null);
      setProbeError(null);
      return;
    }
    const seq = ++probeReqSeq.current;
    try {
      const res = await onProbeFile(trimmed);
      if (seq !== probeReqSeq.current) return;
      setProbe(res);
      setProbeError(null);
      setStorageKind(res.defaultStorageKind);
      const nextRoles: Record<number, AudioTrackRole> = {};
      for (const t of res.audioTracks) {
        nextRoles[t.streamIndex] = t.suggestedRole;
      }
      setTrackRoles(nextRoles);
    } catch (err) {
      if (seq !== probeReqSeq.current) return;
      setProbe(null);
      setProbeError(err instanceof Error ? err.message : String(err));
    }
  }

  useEffect(() => {
    void runProbe(filePath);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filePath]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  async function handleSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const trimmed = filePath.trim();
    if (!trimmed || isImporting) return;

    setIsImporting(true);
    try {
      const trackAssignments: AudioTrackAssignment[] = (probe?.audioTracks ?? []).map(
        (t) => ({
          streamIndex: t.streamIndex,
          role: trackRoles[t.streamIndex] ?? t.suggestedRole,
        })
      );

      await onSubmitImport({
        workspaceId,
        sourcePath: trimmed,
        title: title.trim() || null,
        area,
        subArea: area === "Meetings" ? subArea : null,
        folder: null,
        captureKind: captureKindOverride || null,
        storageKind,
        trackAssignments,
        tags: [],
        pinned: false,
      });
      onClose();
    } finally {
      setIsImporting(false);
    }
  }

  const isMultiTrack = (probe?.audioTracks.length ?? 0) > 1;

  return (
    <div
      className="vh-modal-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="vh-settings-sheet vh-recap-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Import local media"
      >
        <header className="vh-settings-header">
          <h2>Import Media</h2>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close import"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </header>

        <form className="vh-settings-body" onSubmit={(e) => void handleSubmit(e)}>
          <div className="vh-settings-stack">
            <div className="vh-field-stack">
              <label className="vh-micro-label" htmlFor="vh-import-path-input">
                File path (.opus, .wav, .flac, .mp3, .mp4, .mkv)
              </label>
              <div className="vh-inline-add">
                <input
                  id="vh-import-path-input"
                  className="vh-pill-input"
                  type="text"
                  aria-label="Media file path"
                  placeholder="/home/user/Videos/session.mkv"
                  value={filePath}
                  onChange={(e) => setFilePath(e.target.value)}
                />
                <button
                  type="button"
                  className="vh-pill-btn"
                  onClick={() => void runProbe(filePath)}
                >
                  Inspect
                </button>
              </div>
            </div>

            {probeError && <p className="vh-muted-copy">{probeError}</p>}

            {probe && (
              <div className="vh-setting-card" aria-label="Detected media details">
                <div className="vh-inline-actions">
                  <span className="vh-meta-pill">{probe.mediaType}</span>
                  <span className="vh-meta-fact num">{formatBytesLabel(probe.fileSizeBytes)}</span>
                  <span className="vh-meta-fact num">{formatDurationMs(probe.durationMs)}</span>
                  <span className="vh-meta-fact num">
                    {probe.audioTracks.length}{" "}
                    {probe.audioTracks.length === 1 ? "audio track" : "audio tracks"}
                  </span>
                </div>
                {probe.exceedsCopyThreshold && (
                  <p className="vh-muted-copy">
                    Over 100 MB — defaulted to Link in-place to save disk space.
                  </p>
                )}
              </div>
            )}

            <div
              className="vh-field-stack"
              role="radiogroup"
              aria-label="Storage mode"
            >
              <span className="vh-micro-label">Storage</span>
              <div className="vh-inline-actions">
                <button
                  type="button"
                  role="radio"
                  className={`vh-pill-btn ${storageKind === "linked" ? "vh-pill-btn-primary" : ""}`}
                  aria-checked={storageKind === "linked"}
                  aria-pressed={storageKind === "linked"}
                  onClick={() => setStorageKind("linked")}
                >
                  Link in-place
                </button>
                <button
                  type="button"
                  role="radio"
                  className={`vh-pill-btn ${storageKind === "managed" ? "vh-pill-btn-primary" : ""}`}
                  aria-checked={storageKind === "managed"}
                  aria-pressed={storageKind === "managed"}
                  onClick={() => setStorageKind("managed")}
                >
                  Copy to Archive
                </button>
              </div>
              <span className="vh-muted-copy">
                {storageKind === "linked"
                  ? "Keeps original file path (exempt from auto-cleanup)."
                  : "Copies media into your local Voice Harness archive."}
              </span>
            </div>

            {isMultiTrack && probe && (
              <div
                className="vh-setting-card"
                role="group"
                aria-label="Track role mapping"
              >
                <span className="vh-micro-label">Track roles</span>
                {probe.audioTracks.map((track, idx) => (
                  <div key={track.streamIndex} className="vh-setting-row">
                    <span className="vh-muted-copy num">
                      Track {idx + 1} · {track.codec} · {track.sampleRateHz} Hz
                    </span>
                    <GlassSelect
                      value={trackRoles[track.streamIndex] ?? track.suggestedRole}
                      options={TRACK_ROLE_OPTIONS}
                      ariaLabel={`Role for Track ${idx + 1}`}
                      align="right"
                      onChange={(val) =>
                        setTrackRoles((prev) => ({
                          ...prev,
                          [track.streamIndex]: val,
                        }))
                      }
                    />
                  </div>
                ))}
              </div>
            )}

            <div className="vh-field-stack">
              <label className="vh-micro-label" htmlFor="vh-import-title-input">
                Title
              </label>
              <input
                id="vh-import-title-input"
                className="vh-pill-input"
                type="text"
                placeholder="Optional title (defaults to filename)"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
              />
            </div>

            <div className="vh-inline-actions">
              <div className="vh-field-stack">
                <span className="vh-micro-label">Folder</span>
                <GlassSelect
                  value={area}
                  options={AREA_OPTIONS}
                  ariaLabel="Destination folder"
                  onChange={setArea}
                />
              </div>

              <div className="vh-field-stack">
                <span className="vh-micro-label">Mode</span>
                <GlassSelect
                  value={captureKindOverride}
                  options={KIND_OPTIONS}
                  ariaLabel="Capture mode"
                  onChange={setCaptureKindOverride}
                />
              </div>

              {area === "Meetings" && (
                <div className="vh-field-stack">
                  <span className="vh-micro-label">Sub-folder</span>
                  <GlassSelect
                    value={subArea}
                    options={SUBAREA_OPTIONS}
                    ariaLabel="Meeting sub-folder"
                    onChange={setSubArea}
                  />
                </div>
              )}
            </div>

            <div className="vh-inline-actions">
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={!filePath.trim() || isImporting}
              >
                {isImporting ? "Importing…" : "Import"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
