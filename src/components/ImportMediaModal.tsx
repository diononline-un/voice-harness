import React, { useEffect, useRef, useState } from "react";
import { formatBytesLabel, formatDurationMs, vhIpc } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type Area,
  type AudioTrackAssignment,
  type AudioTrackRole,
  type CaptureKind,
  type FilesystemPickerMode,
  type IngestMediaRequest,
  type MediaProbeResult,
  type MediaStorageKind,
} from "../types";

export interface ImportMediaModalProps {
  workspaceId: string;
  onProbeFile: (path: string) => Promise<MediaProbeResult>;
  onSubmitImport: (request: IngestMediaRequest) => Promise<void>;
  onPickPath?: (mode: FilesystemPickerMode) => Promise<string | null>;
  onClose: () => void;
}

const TRACK_ROLE_OPTIONS: ReadonlyArray<{ value: AudioTrackRole; label: string }> = [
  { value: "mic", label: "Mic (You)" },
  { value: "app", label: "App / Speakers" },
  { value: "mixed", label: "Single / Mixed" },
  { value: "ignore", label: "Ignore" },
];

export function ImportMediaModal({
  workspaceId,
  onProbeFile,
  onSubmitImport,
  onPickPath,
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

  async function handleBrowseFile(): Promise<void> {
    const pick = onPickPath ?? ((mode) => vhIpc.pickFilesystemPath(mode));
    const chosen = await pick("media_file");
    if (chosen) {
      setFilePath(chosen);
    }
  }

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
    <div className="modal-backdrop" role="presentation">
      <div
        className="modal-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Import local media"
      >
        <div className="quiet-header-row">
          <h2 className="modal-heading">Import local media</h2>
          <button type="button" className="quiet-tab" onClick={onClose}>
            Close
          </button>
        </div>

        <form className="modal-form" onSubmit={(e) => void handleSubmit(e)}>
          <div className="field-stack">
            <label className="field-label" htmlFor="vh-import-path-input">
              Media file path (.opus, .wav, .flac, .mp3, .mp4, .mkv)
            </label>
            <div className="field-inline">
              <input
                id="vh-import-path-input"
                className="text-input input-grow"
                type="text"
                aria-label="Media file path"
                placeholder="/home/user/Videos/session.mkv"
                value={filePath}
                onChange={(e) => setFilePath(e.target.value)}
              />
              <button
                type="button"
                className="btn"
                onClick={() => void handleBrowseFile()}
              >
                Browse
              </button>
              <button
                type="button"
                className="btn"
                onClick={() => void runProbe(filePath)}
              >
                Inspect
              </button>
            </div>
          </div>

          {probeError && <p className="retention-notice">{probeError}</p>}

          {probe && (
            <div className="probe-summary" aria-label="Detected media details">
              <div className="capture-meta-row">
                <span className="kind-badge">{probe.mediaType}</span>
                <span className="mono">{formatBytesLabel(probe.fileSizeBytes)}</span>
                <span className="mono">{formatDurationMs(probe.durationMs)}</span>
                <span className="mono">
                  {probe.audioTracks.length}{" "}
                  {probe.audioTracks.length === 1 ? "audio track" : "audio tracks"}
                </span>
              </div>
              {probe.exceedsCopyThreshold && (
                <p className="field-label">
                  File exceeds <span className="mono">100 MB</span> · defaulted to Link
                  in-place to avoid disk duplication
                </p>
              )}
            </div>
          )}

          <div
            className="field-stack"
            role="radiogroup"
            aria-label="Storage mode"
          >
            <span className="field-label">Storage mode</span>
            <div className="chip-list">
              <button
                type="button"
                role="radio"
                className="pill"
                aria-checked={storageKind === "linked"}
                aria-pressed={storageKind === "linked"}
                onClick={() => setStorageKind("linked")}
              >
                Link in-place
              </button>
              <button
                type="button"
                role="radio"
                className="pill"
                aria-checked={storageKind === "managed"}
                aria-pressed={storageKind === "managed"}
                onClick={() => setStorageKind("managed")}
              >
                Copy to Archive
              </button>
            </div>
            <span className="field-label">
              {storageKind === "linked"
                ? "Keeps file at its original path and exempts it from automatic Retention Policies"
                : "Copies media into the managed Voice Harness archive directory"}
            </span>
          </div>

          {isMultiTrack && probe && (
            <div
              className="field-stack"
              role="group"
              aria-label="Track role mapping"
            >
              <span className="field-label">
                Multi-track role picker (map streams to Mic vs App / Speakers)
              </span>
              {probe.audioTracks.map((track, idx) => (
                <div key={track.streamIndex} className="quiet-header-row">
                  <span className="mono field-label">
                    Track {idx + 1} · {track.codec} · {track.sampleRateHz} Hz
                  </span>
                  <label
                    className="sr-only"
                    htmlFor={`vh-track-role-${track.streamIndex}`}
                  >
                    Role for Track {idx + 1}
                  </label>
                  <select
                    id={`vh-track-role-${track.streamIndex}`}
                    aria-label={`Role for Track ${idx + 1}`}
                    className="select-control"
                    value={trackRoles[track.streamIndex] ?? track.suggestedRole}
                    onChange={(e) =>
                      setTrackRoles((prev) => ({
                        ...prev,
                        [track.streamIndex]: e.target.value as AudioTrackRole,
                      }))
                    }
                  >
                    {TRACK_ROLE_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>
              ))}
            </div>
          )}

          <div className="quiet-header-row">
            <div className="field-stack input-grow">
              <label className="field-label" htmlFor="vh-import-title-input">
                Capture title
              </label>
              <input
                id="vh-import-title-input"
                className="text-input"
                type="text"
                placeholder="Optional title (defaults to file name)"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
              />
            </div>

            <div className="field-stack">
              <label className="field-label" htmlFor="vh-import-area-select">
                Destination Area
              </label>
              <select
                id="vh-import-area-select"
                className="select-control"
                value={area}
                onChange={(e) => setArea(e.target.value as Area)}
              >
                <option value="Unsorted">Unsorted</option>
                {PRIMARY_AREAS.map((a) => (
                  <option key={a} value={a}>
                    {a}
                  </option>
                ))}
              </select>
            </div>

            <div className="field-stack">
              <label className="field-label" htmlFor="vh-import-kind-select">
                Capture Kind
              </label>
              <select
                id="vh-import-kind-select"
                className="select-control"
                value={captureKindOverride}
                onChange={(e) =>
                  setCaptureKindOverride(e.target.value as "" | CaptureKind)
                }
              >
                <option value="">Auto (from Area / tracks)</option>
                <option value="Capture-Single">Capture-Single</option>
                <option value="Capture-Meeting">Capture-Meeting</option>
              </select>
            </div>

            {area === "Meetings" && (
              <div className="field-stack">
                <label className="field-label" htmlFor="vh-import-subarea-select">
                  Sub-area
                </label>
                <select
                  id="vh-import-subarea-select"
                  className="select-control"
                  value={subArea}
                  onChange={(e) => setSubArea(e.target.value)}
                >
                  {MEETINGS_SUB_AREAS.map((sub) => (
                    <option key={sub} value={sub}>
                      {sub}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </div>

          <div className="quiet-header-row">
            <button type="button" className="btn" onClick={onClose}>
              Cancel
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={!filePath.trim() || isImporting}
            >
              {isImporting ? "Importing…" : "Import Capture"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
