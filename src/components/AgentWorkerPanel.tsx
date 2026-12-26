import React, { useEffect, useState } from "react";
import { vhIpc, type VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  LlmSettingsSnapshot,
  McpConnectorStatus,
  PolishProfileSummary,
} from "../types";

export type AgentWorkerTab = "provider" | "mcp";

export interface AgentWorkerPanelProps {
  client?: VhIpcClient;
  activeCapture?: CaptureDetail | null;
  llmSettings?: LlmSettingsSnapshot | null;
  polishProfiles?: PolishProfileSummary[];
  isPolishing?: boolean;
  polishError?: string | null;
  onRunPolish?: (
    profileId: string,
    providerOverride?: string | null,
    modelOverride?: string | null
  ) => Promise<void> | void;
  onCaptureUpdated?: () => Promise<void> | void;
  onOpenProvidersModal?: () => void;
  mcpStatus?: McpConnectorStatus | null;
  onMcpStatusChange?: (status: McpConnectorStatus) => void;
}

export function AgentWorkerPanel({
  client = vhIpc,
  activeCapture = null,
  llmSettings: externalLlmSettings = null,
  polishProfiles: externalProfiles,
  isPolishing = false,
  polishError = null,
  onRunPolish,
  onCaptureUpdated,
  onOpenProvidersModal,
  mcpStatus: externalMcpStatus = null,
  onMcpStatusChange,
}: AgentWorkerPanelProps): React.ReactElement {
  const [activeTab, setActiveTab] = useState<AgentWorkerTab>("provider");
  const [loadedLlmSettings, setLoadedLlmSettings] =
    useState<LlmSettingsSnapshot | null>(null);
  const [loadedProfiles, setLoadedProfiles] = useState<PolishProfileSummary[]>(
    []
  );
  const [selectedProviderId, setSelectedProviderId] = useState<string>("");
  const [selectedProfileId, setSelectedProfileId] = useState<string>(
    "prof-meeting-distill"
  );
  const [modelOverride, setModelOverride] = useState<string>("");
  const [isRunning, setIsRunning] = useState<boolean>(false);
  const [workerNotice, setWorkerNotice] = useState<string | null>(null);
  const [workerError, setWorkerError] = useState<string | null>(null);

  const [loadedMcpStatus, setLoadedMcpStatus] =
    useState<McpConnectorStatus | null>(null);
  const [mcpBusy, setMcpBusy] = useState<boolean>(false);
  const [mcpNotice, setMcpNotice] = useState<string | null>(null);
  const [mcpError, setMcpError] = useState<string | null>(null);

  const llmSettings = externalLlmSettings ?? loadedLlmSettings;
  const profiles =
    externalProfiles && externalProfiles.length > 0
      ? externalProfiles
      : loadedProfiles;
  const mcpStatus = externalMcpStatus ?? loadedMcpStatus;

  useEffect(() => {
    if (externalLlmSettings) return;
    let cancelled = false;
    void client
      .listLlmProviders()
      .then((snap) => {
        if (!cancelled) setLoadedLlmSettings(snap);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [client, externalLlmSettings]);

  useEffect(() => {
    if (externalProfiles && externalProfiles.length > 0) return;
    let cancelled = false;
    void client
      .listPolishProfiles(activeCapture?.workspaceId ?? null)
      .then((list) => {
        if (!cancelled) setLoadedProfiles(list);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [client, externalProfiles, activeCapture?.workspaceId]);

  useEffect(() => {
    if (profiles.length === 0) return;
    if (!profiles.some((p) => p.id === selectedProfileId)) {
      const preferred =
        profiles.find((p) => p.id === "prof-meeting-distill") ?? profiles[0];
      if (preferred) {
        setSelectedProfileId(preferred.id);
      }
    }
  }, [profiles, selectedProfileId]);

  useEffect(() => {
    if (externalMcpStatus) return;
    let cancelled = false;
    void client
      .getMcpConnectorStatus()
      .then((status) => {
        if (!cancelled) setLoadedMcpStatus(status);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [client, externalMcpStatus]);

  function handleProviderChange(nextProviderId: string): void {
    setSelectedProviderId(nextProviderId);
    setWorkerError(null);
    if (!nextProviderId) {
      setModelOverride("");
      return;
    }
    const found = llmSettings?.providers.find((p) => p.id === nextProviderId);
    if (found) {
      setModelOverride(found.selectedModel);
    }
  }

  async function handleGenerateSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    if (!activeCapture || isRunning || isPolishing) return;

    setIsRunning(true);
    setWorkerNotice(null);
    setWorkerError(null);

    const providerArg = selectedProviderId.trim() || null;
    const modelArg = modelOverride.trim() || null;
    const profileArg =
      selectedProfileId || profiles[0]?.id || "prof-meeting-distill";

    try {
      if (onRunPolish) {
        await onRunPolish(profileArg, providerArg, modelArg);
        setWorkerNotice("Updated Polish Output and action items.");
      } else {
        const res = await client.runPolishProfile({
          captureId: activeCapture.id,
          profileId: profileArg,
          providerOverride: providerArg,
          modelOverride: modelArg,
        });
        setWorkerNotice(
          `Saved ${res.output.profileName} · v${res.output.versionNum} (${res.addedTasks.length} action item(s))`
        );
        if (onCaptureUpdated) {
          await onCaptureUpdated();
        }
      }
    } catch (err) {
      setWorkerError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsRunning(false);
    }
  }

  async function handleCopyMcpConfig(): Promise<void> {
    if (!mcpStatus) return;
    setMcpError(null);
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(mcpStatus.configSnippetJson);
      }
      setMcpNotice("Copied MCP config JSON");
    } catch {
      setMcpNotice("Config snippet ready to copy below");
    }
  }

  async function handleInstallMcp(): Promise<void> {
    if (mcpBusy) return;
    setMcpBusy(true);
    setMcpError(null);
    setMcpNotice(null);
    try {
      const updated = await client.installClaudeDesktopMcp();
      setLoadedMcpStatus(updated);
      onMcpStatusChange?.(updated);
      setMcpNotice(`Installed "${updated.serverName}" to Claude Desktop`);
    } catch (err) {
      setMcpError(err instanceof Error ? err.message : String(err));
    } finally {
      setMcpBusy(false);
    }
  }

  const effectiveError = polishError ?? workerError;
  const providers = llmSettings?.providers ?? [];

  return (
    <section className="agent-worker-panel" aria-label="Agent Worker">
      <div className="quiet-header-row">
        <span className="quiet-group-label">Agent Worker</span>
        {onOpenProvidersModal && (
          <button
            type="button"
            className="quiet-link-btn"
            onClick={onOpenProvidersModal}
          >
            Providers &amp; keys
          </button>
        )}
      </div>

      <div
        className="agent-worker-tabs"
        role="tablist"
        aria-label="Agent Worker mode"
      >
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "provider"}
          className="agent-tab-btn"
          onClick={() => setActiveTab("provider")}
        >
          Provider API
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "mcp"}
          className="agent-tab-btn"
          onClick={() => setActiveTab("mcp")}
        >
          Claude Desktop (MCP)
        </button>
      </div>

      {activeTab === "provider" && (
        <form
          className="provider-worker-form"
          onSubmit={(e) => void handleGenerateSubmit(e)}
        >
          <div className="field-stack">
            <label className="field-label" htmlFor="vh-agent-provider-select">
              Provider
            </label>
            <select
              id="vh-agent-provider-select"
              aria-label="Agent provider"
              className="select-control"
              value={selectedProviderId}
              onChange={(e) => handleProviderChange(e.target.value)}
            >
              <option value="">Active default / Offline synthesizer</option>
              {providers.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label} (
                  {!p.requiresApiKey
                    ? "local"
                    : p.hasApiKey
                      ? "key saved"
                      : "key needed"}
                  )
                </option>
              ))}
            </select>
          </div>

          <div className="field-stack">
            <label className="field-label" htmlFor="vh-agent-profile-select">
              Polish Profile
            </label>
            <select
              id="vh-agent-profile-select"
              aria-label="Agent profile"
              className="select-control"
              value={selectedProfileId}
              onChange={(e) => setSelectedProfileId(e.target.value)}
            >
              {profiles.length > 0 ? (
                profiles.map((prof) => (
                  <option key={prof.id} value={prof.id}>
                    {prof.name}
                  </option>
                ))
              ) : (
                <option value="prof-meeting-distill">
                  Meeting Distill &amp; Tasks
                </option>
              )}
            </select>
          </div>

          <div className="field-stack">
            <label className="field-label" htmlFor="vh-agent-model-override">
              Model override
            </label>
            <input
              id="vh-agent-model-override"
              aria-label="Model override"
              className="text-input"
              type="text"
              placeholder="Optional model override"
              value={modelOverride}
              onChange={(e) => setModelOverride(e.target.value)}
            />
          </div>

          <button
            type="submit"
            className="btn btn-primary"
            disabled={!activeCapture || isRunning || isPolishing}
          >
            {isRunning || isPolishing
              ? "Generating..."
              : "Generate Summary & Action Items"}
          </button>

          {!activeCapture && (
            <span className="field-label">
              Select a Capture to generate summary and action items.
            </span>
          )}

          {workerNotice && !effectiveError && (
            <span className="field-label">{workerNotice}</span>
          )}

          {effectiveError && (
            <div className="retention-notice" role="alert">
              <span>{effectiveError}</span>
            </div>
          )}
        </form>
      )}

      {activeTab === "mcp" && (
        <div className="mcp-status-card" aria-label="Claude Desktop MCP connector">
          {mcpStatus ? (
            <>
              <div className="quiet-header-row">
                <span className="meeting-title mono">
                  {mcpStatus.serverName}
                </span>
                <span
                  className={`mcp-status-badge${mcpStatus.isInstalled ? " is-installed" : ""}`}
                >
                  {mcpStatus.isInstalled ? "Installed" : "Not installed"}
                </span>
              </div>

              <div className="field-stack">
                <span className="field-label">
                  Binary:{" "}
                  <code className="mono mcp-path-value">
                    {mcpStatus.binaryPath}
                  </code>
                </span>
                <span className="field-label">
                  Config:{" "}
                  <code className="mono mcp-path-value">
                    {mcpStatus.claudeConfigPath}
                  </code>
                </span>
              </div>

              <div className="calendar-form-row">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void handleCopyMcpConfig()}
                >
                  Copy MCP Config
                </button>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={mcpBusy}
                  onClick={() => void handleInstallMcp()}
                >
                  {mcpBusy ? "Installing..." : "Install to Claude Desktop"}
                </button>
              </div>

              {mcpNotice && <span className="field-label">{mcpNotice}</span>}
              {mcpError && (
                <div className="retention-notice" role="alert">
                  <span>{mcpError}</span>
                </div>
              )}

              <div className="field-stack">
                <span className="field-label">
                  MCP Tools ({mcpStatus.tools.length})
                </span>
                <ul className="mcp-tool-list" aria-label="MCP tools">
                  {mcpStatus.tools.map((tool) => (
                    <li key={tool.name} className="mcp-tool-row">
                      <span className="mono">{tool.name}</span>
                      <span className="field-label">{tool.description}</span>
                    </li>
                  ))}
                </ul>
              </div>

              <div className="field-stack">
                <span className="field-label">
                  MCP Resources ({mcpStatus.resources.length})
                </span>
                <ul className="mcp-tool-list" aria-label="MCP resources">
                  {mcpStatus.resources.map((uri) => (
                    <li key={uri} className="mcp-tool-row mono mcp-path-value">
                      {uri}
                    </li>
                  ))}
                </ul>
              </div>

              <pre
                className="mcp-snippet-pre"
                aria-label="Claude Desktop MCP config snippet"
              >
                {mcpStatus.configSnippetJson}
              </pre>
            </>
          ) : (
            <span className="field-label">Loading MCP connector status...</span>
          )}
        </div>
      )}
    </section>
  );
}
