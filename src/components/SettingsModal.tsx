import React, { useState } from "react";
import type {
  AccentKey,
  AppearanceState,
  CaptureWorkbenchPrefs,
  LlmSettingsSnapshot,
  McpConnectorStatus,
  NotionConnectorConfig,
  NotionParentKind,
  ThemeKey,
  TranscriptionEngineSnapshot,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  WorkspaceTrackingSnapshot,
} from "../types";

export type SettingsTab = "models" | "calendar" | "connectors" | "appearance";

export interface SettingsModalProps {
  open: boolean;
  initialTab: SettingsTab;
  onClose: () => void;
  appearance: AppearanceState;
  onUpdateAppearance: (input: UpdateAppearanceInput) => Promise<void>;
  chimeEnabled: boolean;
  onToggleChime: (enabled: boolean) => void;
  capturePrefs: CaptureWorkbenchPrefs;
  onUpdateCapturePrefs: (prefs: CaptureWorkbenchPrefs) => Promise<void>;
  transcription: TranscriptionEngineSnapshot | null;
  onSelectLocalModel: (modelId: string, useVulkan: boolean, languageHint: string | null) => Promise<void>;
  onDownloadModel: (modelId: string) => Promise<void>;
  onInstallRuntime: () => Promise<void>;
  onWarmupModel: () => Promise<void>;
  calendar: UpcomingCalendarSnapshot | null;
  onAddIcsUrl: (label: string, url: string) => Promise<void>;
  onImportIcsText: (label: string, rawIcs: string) => Promise<void>;
  onRemoveCalendarSource: (sourceId: string) => Promise<void>;
  notionConfig: NotionConnectorConfig | null;
  onSaveNotionConfig: (
    parentKind: NotionParentKind,
    parentId: string,
    apiKey: string
  ) => Promise<void>;
  onClearNotionKey: () => Promise<void>;
  mcpStatus: McpConnectorStatus | null;
  onInstallMcp: () => Promise<void>;
  llmSettings: LlmSettingsSnapshot | null;
  onSetLlmKey: (providerId: string, apiKey: string) => Promise<void>;
  tracking: WorkspaceTrackingSnapshot | null;
  onToggleTracking: (enabled: boolean, autoAnalyze: boolean) => Promise<void>;
}

const LANGUAGE_OPTIONS = [
  { code: "auto", label: "Auto-detect (Multilingual)" },
  { code: "de", label: "Deutsch (German)" },
  { code: "en", label: "English" },
  { code: "fr", label: "Français" },
  { code: "es", label: "Español" },
  { code: "it", label: "Italiano" },
];

export function SettingsModal({
  open,
  initialTab,
  onClose,
  appearance,
  onUpdateAppearance,
  chimeEnabled,
  onToggleChime,
  capturePrefs,
  onUpdateCapturePrefs,
  transcription,
  onSelectLocalModel,
  onDownloadModel,
  onInstallRuntime,
  onWarmupModel,
  calendar,
  onAddIcsUrl,
  onImportIcsText,
  onRemoveCalendarSource,
  notionConfig,
  onSaveNotionConfig,
  onClearNotionKey,
  mcpStatus,
  onInstallMcp,
  llmSettings,
  onSetLlmKey,
  tracking,
  onToggleTracking,
}: SettingsModalProps): React.ReactElement | null {
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Calendar inputs
  const [icsLabel, setIcsLabel] = useState("");
  const [icsUrl, setIcsUrl] = useState("");
  const [rawIcs, setRawIcs] = useState("");

  // Notion inputs
  const [notionKind, setNotionKind] = useState<NotionParentKind>(
    notionConfig?.parentKind ?? "page"
  );
  const [notionParentId, setNotionParentId] = useState(
    notionConfig?.parentId ?? ""
  );
  const [notionApiKey, setNotionApiKey] = useState("");

  // LLM API key quick form
  const [selectedProviderId, setSelectedProviderId] = useState(
    llmSettings?.providers[0]?.id ?? "openai"
  );
  const [llmKeyInput, setLlmKeyInput] = useState("");

  React.useEffect(() => {
    if (open) setTab(initialTab);
  }, [open, initialTab]);

  React.useEffect(() => {
    if (notionConfig) {
      setNotionKind(notionConfig.parentKind);
      setNotionParentId(notionConfig.parentId);
    }
  }, [notionConfig]);

  if (!open) return null;

  const detectedLocale = transcription?.detectedLocale ?? "de";
  const currentLang = transcription?.workspaceDefault.languageHint ?? detectedLocale;
  const currentModelId = transcription?.workspaceDefault.localModelId ?? "parakeet-ultra-Q8_0";
  const useVulkan = transcription?.workspaceDefault.computeTarget === "vulkan";
  const runtimeInstalled = transcription?.runtime?.installed ?? false;

  const runAction = async (id: string, fn: () => Promise<void>, okMsg: string) => {
    setBusyId(id);
    setNotice(null);
    try {
      await fn();
      setNotice(okMsg);
    } catch (err) {
      setNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div
      className="vh-modal-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="vh-settings-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Settings"
      >
        <header className="vh-settings-header">
          <div>
            <h2>Settings</h2>
            <p className="vh-muted-copy">
              Models, calendar subscriptions, connectors, and visual style.
            </p>
          </div>
          <button
            type="button"
            className="vh-pill-btn"
            onClick={onClose}
            aria-label="Close settings"
          >
            Done
          </button>
        </header>

        <nav className="vh-settings-tabs" aria-label="Settings sections">
          {(
            [
              ["models", "Models & Language"],
              ["calendar", "Calendar (ICS)"],
              ["connectors", "Notion & Connectors"],
              ["appearance", "Appearance & Audio"],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={`vh-seg-pill ${tab === id ? "is-active" : ""}`}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </nav>

        {notice && (
          <div className="vh-settings-notice" role="status">
            {notice}
          </div>
        )}

        <div className="vh-settings-body">
          {tab === "models" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div>
                    <h3>Native Local Engine</h3>
                    <p className="vh-muted-copy">
                      {runtimeInstalled
                        ? `transcribe.cpp v${transcription?.runtime?.version ?? "0.6.0"} ready${
                            transcription?.runtime?.loadedBackend
                              ? ` · ${transcription.runtime.loadedBackend}`
                              : ""
                          }`
                        : "Download the ~22 MB native CPU+Vulkan runtime to transcribe locally."}
                    </p>
                  </div>
                  {runtimeInstalled ? (
                    <button
                      type="button"
                      className="vh-pill-btn"
                      disabled={busyId === "warmup"}
                      onClick={() =>
                        void runAction(
                          "warmup",
                          onWarmupModel,
                          "Model loaded into RAM/VRAM."
                        )
                      }
                    >
                      {busyId === "warmup" ? "Loading…" : "Warm Model"}
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyId === "runtime"}
                      onClick={() =>
                        void runAction(
                          "runtime",
                          onInstallRuntime,
                          "Native transcription runtime installed."
                        )
                      }
                    >
                      {busyId === "runtime" ? "Installing…" : "Install Runtime"}
                    </button>
                  )}
                </div>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div>
                    <h3>Primary Speech Language</h3>
                    <p className="vh-muted-copy">
                      Detected system locale: <strong>{detectedLocale.toUpperCase()}</strong>. Recommended:{" "}
                      <strong>
                        {detectedLocale === "de"
                          ? "Parakeet Ultra or Parakeet Primeline (DE+)"
                          : "Parakeet Ultra"}
                      </strong>
                    </p>
                  </div>
                  <select
                    className="vh-pill-select"
                    aria-label="Primary speech language"
                    value={currentLang || "auto"}
                    onChange={(e) => {
                      const val = e.target.value === "auto" ? null : e.target.value;
                      void runAction(
                        "lang",
                        () => onSelectLocalModel(currentModelId, useVulkan, val),
                        "Language updated."
                      );
                    }}
                  >
                    {LANGUAGE_OPTIONS.map((opt) => (
                      <option key={opt.code} value={opt.code}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="vh-setting-row">
                  <div>
                    <h3>Hardware Acceleration</h3>
                    <p className="vh-muted-copy">
                      {transcription?.hardware.headline ?? "Local CPU / Vulkan"}
                    </p>
                  </div>
                  <button
                    type="button"
                    className={`vh-pill-btn ${useVulkan ? "vh-pill-btn-primary" : ""}`}
                    onClick={() =>
                      void runAction(
                        "accel",
                        () =>
                          onSelectLocalModel(
                            currentModelId,
                            !useVulkan,
                            currentLang === "auto" ? null : currentLang
                          ),
                        !useVulkan ? "Vulkan GPU enabled." : "Switched to CPU mode."
                      )
                    }
                  >
                    {useVulkan ? "Vulkan GPU On" : "CPU Mode"}
                  </button>
                </div>
              </div>

              <div className="vh-setting-card">
                <h3>Speech &amp; Diarization Models</h3>
                <div className="vh-model-table">
                  {(transcription?.models ?? [])
                    .filter((m) => m.role !== "vad")
                    .map((m) => {
                      const isSelected = m.id === currentModelId;
                      const ready = m.availability !== "downloadable";
                      return (
                        <div key={m.id} className="vh-model-row">
                          <div className="vh-model-meta">
                            <span className="vh-model-name">
                              {m.displayName}
                              {m.id === "parakeet-ultra-Q8_0" && (
                                <span className="vh-rec-badge">Recommended</span>
                              )}
                              {m.role === "diarize" && (
                                <span className="vh-role-badge">Diarizer</span>
                              )}
                            </span>
                            <span className="vh-muted-copy num">
                              {Math.round(m.sizeMib)} MiB · {m.quantization} · {m.availabilityLabel}
                            </span>
                          </div>
                          <div className="vh-model-actions">
                            {ready ? (
                              m.role === "asr" ? (
                                <button
                                  type="button"
                                  className={`vh-pill-btn ${
                                    isSelected ? "vh-pill-btn-primary" : ""
                                  }`}
                                  onClick={() =>
                                    void runAction(
                                      `sel-${m.id}`,
                                      () =>
                                        onSelectLocalModel(
                                          m.id,
                                          useVulkan,
                                          currentLang === "auto" ? null : currentLang
                                        ),
                                      `Selected ${m.displayName}.`
                                    )
                                  }
                                >
                                  {isSelected ? "Active" : "Use"}
                                </button>
                              ) : (
                                <span className="vh-ready-pill">Ready</span>
                              )
                            ) : (
                              <button
                                type="button"
                                className="vh-pill-btn"
                                disabled={busyId === `dl-${m.id}`}
                                onClick={() =>
                                  void runAction(
                                    `dl-${m.id}`,
                                    () => onDownloadModel(m.id),
                                    `Downloaded ${m.displayName}.`
                                  )
                                }
                              >
                                {busyId === `dl-${m.id}` ? "Downloading…" : "Download"}
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                </div>
              </div>
            </div>
          )}

          {tab === "calendar" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <h3>Subscribe to an ICS Feed</h3>
                <p className="vh-muted-copy">
                  Works with Google Calendar, iCloud, Outlook, Nextcloud, or any <code>webcal://</code> / <code>.ics</code> URL.
                </p>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!icsUrl.trim()) return;
                    void runAction(
                      "add-ics",
                      async () => {
                        await onAddIcsUrl(icsLabel.trim() || "Calendar", icsUrl.trim());
                        setIcsLabel("");
                        setIcsUrl("");
                      },
                      "ICS calendar subscription saved."
                    );
                  }}
                >
                  <input
                    type="text"
                    className="vh-pill-input"
                    placeholder="Label (e.g. Work)"
                    value={icsLabel}
                    onChange={(e) => setIcsLabel(e.target.value)}
                  />
                  <input
                    type="url"
                    className="vh-pill-input"
                    placeholder="https://… or webcal://…"
                    value={icsUrl}
                    onChange={(e) => setIcsUrl(e.target.value)}
                    aria-label="Subscription URL"
                  />
                  <button
                    type="submit"
                    className="vh-pill-btn vh-pill-btn-primary"
                    disabled={busyId === "add-ics" || !icsUrl.trim()}
                  >
                    Add Feed
                  </button>
                </form>
              </div>

              <div className="vh-setting-card">
                <h3>Import Raw .ics Content</h3>
                <textarea
                  className="vh-textarea"
                  rows={4}
                  placeholder="Paste BEGIN:VCALENDAR … END:VCALENDAR"
                  value={rawIcs}
                  onChange={(e) => setRawIcs(e.target.value)}
                />
                <button
                  type="button"
                  className="vh-pill-btn"
                  disabled={busyId === "imp-ics" || !rawIcs.trim()}
                  onClick={() =>
                    void runAction(
                      "imp-ics",
                      async () => {
                        await onImportIcsText("Imported .ics", rawIcs);
                        setRawIcs("");
                      },
                      "ICS events imported."
                    )
                  }
                >
                  Import ICS
                </button>
              </div>

              {(calendar?.sources.length ?? 0) > 0 && (
                <div className="vh-setting-card">
                  <h3>Connected Feeds</h3>
                  {calendar!.sources.map((src) => (
                    <div key={src.id} className="vh-setting-row">
                      <div>
                        <strong>{src.label}</strong>
                        <p className="vh-muted-copy">{src.endpointOrPath}</p>
                      </div>
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            `rm-${src.id}`,
                            () => onRemoveCalendarSource(src.id),
                            `Removed ${src.label}.`
                          )
                        }
                      >
                        Remove
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {tab === "connectors" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <h3>Notion Export Connector</h3>
                <p className="vh-muted-copy">
                  Paste your Notion internal integration token and target Page or Database URL/ID to send meetings directly to Notion.
                </p>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void runAction(
                      "notion-save",
                      async () => {
                        await onSaveNotionConfig(notionKind, notionParentId, notionApiKey);
                        setNotionApiKey("");
                      },
                      "Notion connector saved."
                    );
                  }}
                >
                  <select
                    className="vh-pill-select"
                    value={notionKind}
                    onChange={(e) => setNotionKind(e.target.value as NotionParentKind)}
                    aria-label="Notion target type"
                  >
                    <option value="page">Target Page</option>
                    <option value="database">Target Database</option>
                  </select>
                  <input
                    type="text"
                    className="vh-pill-input"
                    placeholder="Notion Page/Database URL or ID"
                    value={notionParentId}
                    onChange={(e) => setNotionParentId(e.target.value)}
                    aria-label="Notion target ID"
                  />
                  <input
                    type="password"
                    className="vh-pill-input"
                    placeholder={
                      notionConfig?.hasApiKey
                        ? "Token saved (paste new to replace)"
                        : "ntn_… or secret_… integration token"
                    }
                    value={notionApiKey}
                    onChange={(e) => setNotionApiKey(e.target.value)}
                    aria-label="Notion API token"
                  />
                  <div className="vh-inline-actions">
                    <button
                      type="submit"
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyId === "notion-save"}
                    >
                      Save Notion
                    </button>
                    {notionConfig?.hasApiKey && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            "notion-clear",
                            onClearNotionKey,
                            "Notion token cleared."
                          )
                        }
                      >
                        Clear Token
                      </button>
                    )}
                  </div>
                </form>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div>
                    <h3>Claude Desktop Connector (MCP)</h3>
                    <p className="vh-muted-copy">
                      {mcpStatus?.isInstalled
                        ? `Installed · ${mcpStatus.tools.length} tools exposed`
                        : "Exposes your local transcript archive & summaries to Claude Desktop."}
                    </p>
                  </div>
                  <button
                    type="button"
                    className="vh-pill-btn vh-pill-btn-primary"
                    disabled={busyId === "mcp"}
                    onClick={() =>
                      void runAction(
                        "mcp",
                        onInstallMcp,
                        "Claude Desktop MCP connector installed."
                      )
                    }
                  >
                    {mcpStatus?.isInstalled ? "Re-install MCP" : "Install MCP"}
                  </button>
                </div>
              </div>

              <div className="vh-setting-card">
                <h3>Agent Worker LLM APIs</h3>
                <p className="vh-muted-copy">
                  Optional external LLM provider for summaries, action items, and project tracking.
                </p>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!llmKeyInput.trim()) return;
                    void runAction(
                      "llm-key",
                      async () => {
                        await onSetLlmKey(selectedProviderId, llmKeyInput.trim());
                        setLlmKeyInput("");
                      },
                      "Provider API key saved."
                    );
                  }}
                >
                  <select
                    className="vh-pill-select"
                    value={selectedProviderId}
                    onChange={(e) => setSelectedProviderId(e.target.value)}
                    aria-label="LLM provider"
                  >
                    {(llmSettings?.providers ?? []).map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.label} {p.hasApiKey ? "✓" : ""}
                      </option>
                    ))}
                  </select>
                  <input
                    type="password"
                    className="vh-pill-input"
                    placeholder="Provider API key"
                    value={llmKeyInput}
                    onChange={(e) => setLlmKeyInput(e.target.value)}
                    aria-label="LLM API key"
                  />
                  <button
                    type="submit"
                    className="vh-pill-btn"
                    disabled={!llmKeyInput.trim()}
                  >
                    Save Key
                  </button>
                </form>
              </div>

              {tracking && (
                <div className="vh-setting-card">
                  <div className="vh-setting-row">
                    <div>
                      <h3>Optional Transcript Project Tracking</h3>
                      <p className="vh-muted-copy">
                        Extract outcomes, decisions, and project progress automatically when enabled.
                      </p>
                    </div>
                    <button
                      type="button"
                      className={`vh-pill-btn ${
                        tracking.settings.enabled ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() =>
                        void runAction(
                          "track",
                          () =>
                            onToggleTracking(
                              !tracking.settings.enabled,
                              !tracking.settings.enabled
                            ),
                          !tracking.settings.enabled
                            ? "Transcript tracking enabled."
                            : "Transcript tracking disabled."
                        )
                      }
                    >
                      {tracking.settings.enabled ? "Enabled" : "Off"}
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}

          {tab === "appearance" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <h3>Glass Look</h3>
                <div className="vh-theme-pills">
                  {(
                    [
                      ["white-glass", "Light Glassy"],
                      ["smoke-glass", "Smoky Glassy"],
                      ["carbon", "Carbon Dark"],
                      ["paper", "Warm Paper"],
                    ] as [ThemeKey, string][]
                  ).map(([themeKey, label]) => (
                    <button
                      key={themeKey}
                      type="button"
                      className={`vh-pill-btn ${
                        appearance.theme === themeKey ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() =>
                        void onUpdateAppearance({ theme: themeKey })
                      }
                    >
                      {label}
                    </button>
                  ))}
                </div>

                <h3>Accent</h3>
                <div className="vh-theme-pills">
                  {(
                    [
                      ["cobalt", "Cobalt"],
                      ["teal", "Teal"],
                      ["copper", "Copper"],
                    ] as [AccentKey, string][]
                  ).map(([acc, label]) => (
                    <button
                      key={acc}
                      type="button"
                      className={`vh-pill-btn ${
                        appearance.accent === acc ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() =>
                        void onUpdateAppearance({ accent: acc })
                      }
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div>
                    <h3>Recording Sound Cue</h3>
                    <p className="vh-muted-copy">
                      Play a soft synthesized elevator chime when starting and stopping dictation.
                    </p>
                  </div>
                  <button
                    type="button"
                    className={`vh-pill-btn ${chimeEnabled ? "vh-pill-btn-primary" : ""}`}
                    onClick={() => onToggleChime(!chimeEnabled)}
                  >
                    {chimeEnabled ? "Chime On" : "Muted"}
                  </button>
                </div>

                <div className="vh-setting-row">
                  <div>
                    <h3>Copy Dictation to Clipboard</h3>
                    <p className="vh-muted-copy">
                      Automatically copy fresh dictation text once transcribed.
                    </p>
                  </div>
                  <button
                    type="button"
                    className={`vh-pill-btn ${
                      capturePrefs.copyDictationToClipboard ? "vh-pill-btn-primary" : ""
                    }`}
                    onClick={() =>
                      void onUpdateCapturePrefs({
                        ...capturePrefs,
                        copyDictationToClipboard:
                          !capturePrefs.copyDictationToClipboard,
                      })
                    }
                  >
                    {capturePrefs.copyDictationToClipboard ? "On" : "Off"}
                  </button>
                </div>

                <div className="vh-setting-row">
                  <div>
                    <h3>Auto-detect Meeting Audio</h3>
                    <p className="vh-muted-copy">
                      Monitor PipeWire call streams for automatic meeting transcription.
                    </p>
                  </div>
                  <button
                    type="button"
                    className={`vh-pill-btn ${
                      capturePrefs.autoMeetingMonitor ? "vh-pill-btn-primary" : ""
                    }`}
                    onClick={() =>
                      void onUpdateCapturePrefs({
                        ...capturePrefs,
                        autoMeetingMonitor: !capturePrefs.autoMeetingMonitor,
                      })
                    }
                  >
                    {capturePrefs.autoMeetingMonitor ? "On" : "Off"}
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
