import React, { useEffect, useState } from "react";
import type { VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  ExportedCaptureFiles,
  WorkspaceExportReport,
  WorkspaceSummary,
} from "../types";

export interface ExportModalProps {
  isOpen: boolean;
  activeCapture: CaptureDetail | null;
  activeWorkspace: WorkspaceSummary | null;
  client: VhIpcClient;
  onClose: () => void;
}

export function ExportModal({
  isOpen,
  activeCapture,
  activeWorkspace,
  client,
  onClose,
}: ExportModalProps): React.ReactElement | null {
  const [scope, setScope] = useState<"capture" | "workspace">(
    activeCapture ? "capture" : "workspace"
  );
  const [destDir, setDestDir] = useState<string>("~/Exports/voice-harness");
  const [includeAudio, setIncludeAudio] = useState<boolean>(false);
  const [isExporting, setIsExporting] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [captureResult, setCaptureResult] =
    useState<ExportedCaptureFiles | null>(null);
  const [workspaceResult, setWorkspaceResult] =
    useState<WorkspaceExportReport | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setScope(activeCapture ? "capture" : "workspace");
    setErrorMsg(null);
    setCaptureResult(null);
    setWorkspaceResult(null);
  }, [isOpen, activeCapture]);

  if (!isOpen) return null;

  async function handleExportSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    setErrorMsg(null);
    setIsExporting(true);
    try {
      const targetDir = destDir.trim() || null;
      if (scope === "capture" && activeCapture) {
        const res = await client.exportCapture(
          activeCapture.id,
          targetDir,
          includeAudio
        );
        setCaptureResult(res);
        setWorkspaceResult(null);
      } else if (activeWorkspace) {
        const res = await client.exportWorkspace(
          activeWorkspace.id,
          targetDir,
          includeAudio
        );
        setWorkspaceResult(res);
        setCaptureResult(null);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsExporting(false);
    }
  }

  return (
    <div
      className="vh-modal-backdrop"
      onClick={onClose}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
    >
      <div
        className="vh-modal-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Export archive"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="quiet-header-row">
          <h2 className="vh-modal-title">Export archive</h2>
          <button type="button" className="quiet-tab" onClick={onClose}>
            Close
          </button>
        </div>

        <form className="vh-modal-form" onSubmit={(e) => void handleExportSubmit(e)}>
          <div
            className="field-inline"
            role="group"
            aria-label="Export scope"
          >
            <button
              type="button"
              className="pill"
              aria-pressed={scope === "capture"}
              disabled={!activeCapture}
              onClick={() => {
                setScope("capture");
                setCaptureResult(null);
                setWorkspaceResult(null);
              }}
            >
              Current Capture
            </button>
            <button
              type="button"
              className="pill"
              aria-pressed={scope === "workspace"}
              disabled={!activeWorkspace}
              onClick={() => {
                setScope("workspace");
                setCaptureResult(null);
                setWorkspaceResult(null);
              }}
            >
              Current Workspace
            </button>
          </div>

          <p className="field-label">
            {scope === "capture" && activeCapture
              ? `Capture: ${activeCapture.title}`
              : activeWorkspace
                ? `Workspace: ${activeWorkspace.name}`
                : "Select an export target"}
          </p>

          <div className="field-stack">
            <label className="field-label" htmlFor="vh-export-dest-input">
              Destination folder
            </label>
            <div className="field-inline">
              <input
                id="vh-export-dest-input"
                className="text-input input-grow"
                type="text"
                value={destDir}
                onChange={(e) => setDestDir(e.target.value)}
              />
              <button
                type="button"
                className="btn"
                onClick={() => {
                  void client.pickFilesystemPath("directory").then((chosen) => {
                    if (chosen) setDestDir(chosen);
                  });
                }}
              >
                Browse
              </button>
            </div>
          </div>

          <label className="field-inline export-checkbox-label">
            <input
              type="checkbox"
              className="todo-check"
              checked={includeAudio}
              onChange={(e) => setIncludeAudio(e.target.checked)}
            />
            <span>Include audio file</span>
          </label>

          <div className="quiet-header-row">
            <span className="field-label">
              Writes Markdown, JSON metadata, and optional audio bundle
            </span>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={isExporting}
            >
              {isExporting ? "Exporting…" : "Run export"}
            </button>
          </div>
        </form>

        {errorMsg && <p className="retention-notice">{errorMsg}</p>}

        {captureResult && (
          <div
            className="export-summary-box"
            role="status"
            aria-label="Export summary"
          >
            <span className="field-label">Capture export completed</span>
            <div className="field-stack mono export-path-list">
              <span>Markdown: {captureResult.markdownPath}</span>
              <span>Metadata: {captureResult.metaJsonPath}</span>
              {captureResult.audioPath && (
                <span>Audio: {captureResult.audioPath}</span>
              )}
            </div>
            <pre className="export-preview mono">
              {captureResult.markdownPreview}
            </pre>
          </div>
        )}

        {workspaceResult && (
          <div
            className="export-summary-box"
            role="status"
            aria-label="Export summary"
          >
            <span className="field-label mono">
              {workspaceResult.captures.length} Captures exported
            </span>
            <div className="field-stack mono export-path-list">
              <span>Index: {workspaceResult.workspaceIndexPath}</span>
              {workspaceResult.captures.map((item) => (
                <span key={item.captureId}>
                  {item.markdownPath}
                  {item.audioPath ? ` (+ ${item.audioPath})` : ""}
                </span>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
