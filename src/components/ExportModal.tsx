import React, { useEffect, useState } from "react";
import type { VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  ExportedCaptureFiles,
  NotionReadyExport,
  WorkspaceExportReport,
  WorkspaceSummary,
} from "../types";
import { IconClose, IconCopy, IconDownload, IconLock } from "./Icons";

export interface ExportModalProps {
  isOpen: boolean;
  activeCapture: CaptureDetail | null;
  activeWorkspace: WorkspaceSummary | null;
  client: VhIpcClient;
  onClose: () => void;
  onExportNotionReady?: (captureId: string) => Promise<NotionReadyExport>;
  onToast?: (msg: string) => void;
}

async function copyTextWithFallback(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to execCommand fallback.
  }
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.className = "sr-only";
    document.body.appendChild(ta);
    ta.select();
    const ok = typeof document.execCommand === "function" && document.execCommand("copy");
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

export function ExportModal({
  isOpen,
  activeCapture,
  activeWorkspace,
  client,
  onClose,
  onExportNotionReady,
  onToast,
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
  const [notionBusy, setNotionBusy] = useState<boolean>(false);
  const [notionResult, setNotionResult] = useState<NotionReadyExport | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setScope(activeCapture ? "capture" : "workspace");
    setErrorMsg(null);
    setCaptureResult(null);
    setWorkspaceResult(null);
    setNotionResult(null);
    setNotionBusy(false);
  }, [isOpen, activeCapture]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  async function handleCopyAndOpenNotion(): Promise<void> {
    if (!onExportNotionReady || !activeCapture) return;
    setErrorMsg(null);
    setNotionBusy(true);
    try {
      const res = await onExportNotionReady(activeCapture.id);
      setNotionResult(res);
      await copyTextWithFallback(res.markdown);
      if (res.notionNewPageUrl) {
        try {
          window.open(res.notionNewPageUrl, "_blank", "noopener,noreferrer");
        } catch {
          // Ignore popup/window.open restrictions in headless environments.
        }
      }
      onToast?.("Notion-ready Markdown copied — paste directly into Notion.");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setNotionBusy(false);
    }
  }

  async function handleDownloadNotionMd(): Promise<void> {
    if (!onExportNotionReady || !activeCapture) return;
    setErrorMsg(null);
    setNotionBusy(true);
    try {
      const res = await onExportNotionReady(activeCapture.id);
      setNotionResult(res);
      const blob = new Blob([res.markdown], {
        type: "text/markdown;charset=utf-8",
      });
      if (typeof URL.createObjectURL === "function") {
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = res.filename || "notion-export.md";
        document.body.appendChild(link);
        link.click();
        document.body.removeChild(link);
        URL.revokeObjectURL(url);
      }
      onToast?.(`Downloaded ${res.filename} for Notion Import.`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setNotionBusy(false);
    }
  }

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
      role="presentation"
      onClick={onClose}
    >
      <div
        className="vh-modal-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Export archive"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="vh-settings-header">
          <h2 className="vh-modal-title">Export archive</h2>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close export"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </div>

        {onExportNotionReady && (
          <section
            className="vh-setting-card"
            aria-label="Notion-Ready Export"
          >
            <div className="vh-setting-copy">
              <h3 className="vh-setting-heading">Notion-Ready Export</h3>
              <p className="vh-muted-copy">
                {activeCapture
                  ? `Formatted summary, commitments, and transcript for "${activeCapture.title}" — zero API token required.`
                  : "Select a capture to generate Notion-ready Markdown."}
              </p>
            </div>
            <div className="vh-inline-actions">
              <button
                type="button"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={!activeCapture || notionBusy}
                onClick={() => void handleCopyAndOpenNotion()}
              >
                <IconCopy size={14} />
                <span>
                  {notionBusy
                    ? "Preparing…"
                    : "Copy Notion-Ready Markdown & Open Notion"}
                </span>
              </button>
              <button
                type="button"
                className="vh-pill-btn"
                disabled={!activeCapture || notionBusy}
                onClick={() => void handleDownloadNotionMd()}
              >
                <IconDownload size={14} />
                <span>Download .md for Notion Import</span>
              </button>
            </div>

            {notionResult && (
              <div
                className="export-summary-box"
                role="status"
                aria-label="Notion export preview"
              >
                {notionResult.excludedPrivateNotes && (
                  <div className="vh-firewall-banner">
                    <IconLock size={14} />
                    <span>
                      <strong>Private Notes Excluded</strong> — Scratchpad notes stay local and were omitted from this export.
                    </span>
                  </div>
                )}
                <span className="field-label mono">{notionResult.filename}</span>
                <pre className="export-preview mono">
                  {notionResult.markdown}
                </pre>
              </div>
            )}
          </section>
        )}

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
            <input
              id="vh-export-dest-input"
              className="text-input"
              type="text"
              value={destDir}
              onChange={(e) => setDestDir(e.target.value)}
            />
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
