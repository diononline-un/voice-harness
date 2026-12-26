import React, { useEffect, useRef, useState } from "react";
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
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "../types";
import { GlassSelect } from "./GlassSelect";

export type SettingsTab = "models" | "calendar" | "connectors" | "appearance";

export interface SettingsModalProps {
  open: boolean;
  initialTab: SettingsTab;
  onClose: () => void;
  workspaces: WorkspaceSummary[];
  activeWorkspaceId: string;
  onSelectWorkspace: (workspaceId: string) => Promise<void>;
  onCreateWorkspace: (name: string) => Promise<void>;
  appearance: AppearanceState;
  onUpdateAppearance: (input: UpdateAppearanceInput) => Promise<void>;
  chimeEnabled: boolean;
  onToggleChime: (enabled: boolean) => void;
  capturePrefs: CaptureWorkbenchPrefs;
  onUpdateCapturePrefs: (prefs: CaptureWorkbenchPrefs) => Promise<void>;
  transcription: TranscriptionEngineSnapshot | null;
  onSelectLocalModel: (
    modelId: string,
    useVulkan: boolean,
    languageHint: string | null
  ) => Promise<void>;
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
  onClearLlmKey: (providerId: string) => Promise<void>;
  tracking: WorkspaceTrackingSnapshot | null;
  onToggleTracking: (enabled: boolean, autoAnalyze: boolean) => Promise<void>;
}

const LANGUAGE_OPTIONS = [
  { value: "auto", label: "Auto-detect (Multilingual)" },
  { value: "de", label: "Deutsch (German)" },
  { value: "en", label: "English" },
  { value: "fr", label: "Français" },
  { value: "es", label: "Español" },
  { value: "it", label: "Italiano" },
];

const NOTION_TARGET_OPTIONS: ReadonlyArray<{
  value: NotionParentKind;
  label: string;
}> = [
  { value: "page", label: "Target Page" },
  { value: "database", label: "Target Database" },
];

function GlassSwitch({
  checked,
  label,
  onChange,
}: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
}): React.ReactElement {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className={`vh-switch ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="vh-switch-thumb" />
    </button>
  );
}

export function SettingsModal({
  open,
  initialTab,
  onClose,
  workspaces,
  activeWorkspaceId,
  onSelectWorkspace,
  onCreateWorkspace,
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
  onClearLlmKey,
  tracking,
  onToggleTracking,
}: SettingsModalProps): React.ReactElement | null {
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [icsLabel, setIcsLabel] = useState("");
  const [icsUrl, setIcsUrl] = useState("");
  const [rawIcs, setRawIcs] = useState("");
  const icsFileRef = useRef<HTMLInputElement | null>(null);

  const [notionKind, setNotionKind] = useState<NotionParentKind>(
    notionConfig?.parentKind ?? "page"
  );
  const [notionParentId, setNotionParentId] = useState(
    notionConfig?.parentId ?? ""
  );
  const [notionApiKey, setNotionApiKey] = useState("");

  const [selectedProviderId, setSelectedProviderId] = useState(
    llmSettings?.providers[0]?.id ?? "openai"
  );
  const [llmKeyInput, setLlmKeyInput] = useState("");
  const [newWsName, setNewWsName] = useState("");

  useEffect(() => {
    if (open) setTab(initialTab);
  }, [open, initialTab]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  useEffect(() => {
    if (notionConfig) {
      setNotionKind(notionConfig.parentKind);
      setNotionParentId(notionConfig.parentId);
    }
  }, [notionConfig]);

  if (!open) return null;

  const detectedLocale = transcription?.detectedLocale ?? "de";
  const currentLang = transcription?.workspaceDefault.languageHint ?? detectedLocale;
  const currentModelId =
    transcription?.workspaceDefault.localModelId ?? "parakeet-ultra-Q8_0";
  const useVulkan =
    transcription?.workspaceDefault.computeTarget === "vulkan" ||
    Boolean(transcription?.runtime?.loadedBackend?.toLowerCase().includes("vulkan"));
  const runtimeInstalled = transcription?.runtime?.installed ?? false;

  const llmOptions = (llmSettings?.providers ?? []).map((p) => ({
    value: p.id,
    label: p.label,
    hint: p.hasApiKey ? "Connected" : undefined,
  }));
  const selectedProvider = llmSettings?.providers.find(
    (p) => p.id === selectedProviderId
  );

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
              Speech models, ICS calendar, Notion &amp; MCP connectors, and glass appearance.
            </p>
          </div>
          <button
            type="button"
            className="vh-pill-btn vh-magnetic"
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
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Native Local Engine</h3>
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
                      className="vh-pill-btn vh-magnetic"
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
                      className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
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
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Primary Speech Language</h3>
                    <p className="vh-muted-copy">
                      System locale: <strong>{detectedLocale.toUpperCase()}</strong>.
                      Recommended:{" "}
                      <strong>
                        {detectedLocale === "de"
                          ? "Parakeet Ultra / Primeline (DE+)"
                          : "Parakeet Ultra"}
                      </strong>
                    </p>
                  </div>
                  <GlassSelect
                    value={currentLang || "auto"}
                    options={LANGUAGE_OPTIONS}
                    ariaLabel="Primary speech language"
                    align="right"
                    className="vh-setting-select"
                    onChange={(val) => {
                      const nextLang = val === "auto" ? null : val;
                      void runAction(
                        "lang",
                        () => onSelectLocalModel(currentModelId, useVulkan, nextLang),
                        "Language updated."
                      );
                    }}
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Compute Backend</h3>
                    <p className="vh-muted-copy">
                      {transcription?.hardware.headline ?? "Local CPU / Vulkan"}
                    </p>
                  </div>
                  <div className="vh-seg-group" role="group" aria-label="Compute target">
                    <button
                      type="button"
                      className={`vh-seg-pill ${!useVulkan ? "is-active" : ""}`}
                      onClick={() =>
                        void runAction(
                          "accel-cpu",
                          () =>
                            onSelectLocalModel(
                              currentModelId,
                              false,
                              currentLang === "auto" ? null : currentLang
                            ),
                          "Switched to CPU mode."
                        )
                      }
                    >
                      CPU
                    </button>
                    <button
                      type="button"
                      className={`vh-seg-pill ${useVulkan ? "is-active" : ""}`}
                      onClick={() =>
                        void runAction(
                          "accel-vk",
                          () =>
                            onSelectLocalModel(
                              currentModelId,
                              true,
                              currentLang === "auto" ? null : currentLang
                            ),
                          "Vulkan GPU acceleration enabled."
                        )
                      }
                    >
                      Vulkan GPU
                    </button>
                  </div>
                </div>
              </div>

              <div className="vh-setting-card">
                <h3 className="vh-setting-heading">Speech &amp; Diarization Models</h3>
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
                              {Math.round(m.sizeMib)} MiB · {m.quantization} ·{" "}
                              {m.availabilityLabel}
                            </span>
                          </div>
                          <div className="vh-model-actions">
                            {ready ? (
                              m.role === "asr" ? (
                                <button
                                  type="button"
                                  className={`vh-pill-btn vh-magnetic ${
                                    isSelected ? "vh-pill-btn-primary" : ""
                                  }`}
                                  onClick={() =>
                                    void runAction(
                                      `sel-${m.id}`,
                                      () =>
                                        onSelectLocalModel(
                                          m.id,
                                          useVulkan,
                                          currentLang === "auto"
                                            ? null
                                            : currentLang
                                        ),
                                      `Selected ${m.displayName}.`
                                    )
                                  }
                                >
                                  {isSelected ? "Active" : "Use"}
                                </button>
                              ) : (
                                <span className="vh-ready-pill">Installed</span>
                              )
                            ) : (
                              <button
                                type="button"
                                className="vh-pill-btn vh-magnetic"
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
                <h3 className="vh-setting-heading">Subscribe to an ICS Feed</h3>
                <p className="vh-muted-copy">
                  Works with Google Calendar, iCloud, Outlook, Nextcloud, or any{" "}
                  <code>webcal://</code> / <code>.ics</code> URL.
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
                    className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                    disabled={busyId === "add-ics" || !icsUrl.trim()}
                  >
                    Add Feed
                  </button>
                </form>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Import .ics File</h3>
                    <p className="vh-muted-copy">
                      Choose a local <code>.ics</code> export or paste raw VCALENDAR text below.
                    </p>
                  </div>
                  <input
                    ref={icsFileRef}
                    type="file"
                    accept=".ics,text/calendar"
                    className="sr-only"
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      if (!f) return;
                      void runAction(
                        "file-ics",
                        async () => {
                          const content = await f.text();
                          await onImportIcsText(f.name.replace(/\.ics$/i, ""), content);
                        },
                        `Imported ${f.name}.`
                      );
                      e.target.value = "";
                    }}
                  />
                  <button
                    type="button"
                    className="vh-pill-btn vh-magnetic"
                    onClick={() => icsFileRef.current?.click()}
                  >
                    Choose .ics File
                  </button>
                </div>
                <textarea
                  className="vh-textarea"
                  rows={3}
                  placeholder="Or paste BEGIN:VCALENDAR … END:VCALENDAR"
                  value={rawIcs}
                  onChange={(e) => setRawIcs(e.target.value)}
                />
                <button
                  type="button"
                  className="vh-pill-btn vh-magnetic"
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
                  Import Pasted ICS
                </button>
              </div>

              {(calendar?.sources.length ?? 0) > 0 && (
                <div className="vh-setting-card">
                  <h3 className="vh-setting-heading">Connected Feeds</h3>
                  {calendar!.sources.map((src) => (
                    <div key={src.id} className="vh-setting-row">
                      <div className="vh-setting-copy">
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
                <h3 className="vh-setting-heading">Notion Export Connector</h3>
                <p className="vh-muted-copy">
                  Paste your Notion internal integration token and target Page or Database URL/ID to export meetings with summaries &amp; tasks.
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
                  <GlassSelect
                    value={notionKind}
                    options={NOTION_TARGET_OPTIONS}
                    ariaLabel="Notion target type"
                    onChange={setNotionKind}
                  />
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
                      className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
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
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Claude Desktop Connector (MCP)</h3>
                    <p className="vh-muted-copy">
                      {mcpStatus?.isInstalled
                        ? `Installed · ${mcpStatus.tools.length} tools exposed`
                        : "Exposes your local transcript archive & summaries to Claude Desktop."}
                    </p>
                  </div>
                  <button
                    type="button"
                    className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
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
                <h3 className="vh-setting-heading">Agent Worker LLM APIs</h3>
                <p className="vh-muted-copy">
                  Configure external LLM providers for summaries, action items, and optional project tracking.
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
                  {llmOptions.length > 0 && (
                    <GlassSelect
                      value={selectedProviderId}
                      options={llmOptions}
                      ariaLabel="LLM provider"
                      onChange={setSelectedProviderId}
                    />
                  )}
                  <input
                    type="password"
                    className="vh-pill-input"
                    placeholder={
                      selectedProvider?.hasApiKey
                        ? "API key saved (paste new to update)"
                        : "Provider API key"
                    }
                    value={llmKeyInput}
                    onChange={(e) => setLlmKeyInput(e.target.value)}
                    aria-label="LLM API key"
                  />
                  <div className="vh-inline-actions">
                    <button
                      type="submit"
                      className="vh-pill-btn vh-magnetic"
                      disabled={!llmKeyInput.trim()}
                    >
                      Save Key
                    </button>
                    {selectedProvider?.hasApiKey && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            "llm-clear",
                            () => onClearLlmKey(selectedProviderId),
                            "Provider API key removed."
                          )
                        }
                      >
                        Remove Key
                      </button>
                    )}
                  </div>
                </form>
              </div>

              {tracking && (
                <div className="vh-setting-card">
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Optional Transcript Project Tracking
                      </h3>
                      <p className="vh-muted-copy">
                        Extract outcomes, decisions, and project progress automatically when enabled.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={tracking.settings.enabled}
                      label="Toggle transcript project tracking"
                      onChange={(next) =>
                        void runAction(
                          "track",
                          () => onToggleTracking(next, next),
                          next
                            ? "Transcript tracking enabled."
                            : "Transcript tracking disabled."
                        )
                      }
                    />
                  </div>
                </div>
              )}
            </div>
          )}

          {tab === "appearance" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <h3 className="vh-setting-heading">Glass Look</h3>
                <div className="vh-theme-pills">
                  {(
                    [
                      ["smoke-glass", "Smoky Glassy"],
                      ["white-glass", "Light Glassy"],
                      ["carbon", "Carbon Solid"],
                      ["paper", "Warm Paper"],
                    ] as [ThemeKey, string][]
                  ).map(([themeKey, label]) => (
                    <button
                      key={themeKey}
                      type="button"
                      className={`vh-pill-btn vh-magnetic ${
                        appearance.theme === themeKey ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() => void onUpdateAppearance({ theme: themeKey })}
                    >
                      {label}
                    </button>
                  ))}
                </div>

                <h3 className="vh-setting-heading">Accent</h3>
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
                      className={`vh-pill-btn vh-magnetic ${
                        appearance.accent === acc ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() => void onUpdateAppearance({ accent: acc })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Recording Sound Cue</h3>
                    <p className="vh-muted-copy">
                      Play a soft synthesized elevator chime when starting and stopping dictation.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={chimeEnabled}
                    label="Recording sound cue"
                    onChange={onToggleChime}
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Copy Dictation to Clipboard</h3>
                    <p className="vh-muted-copy">
                      Automatically copy fresh dictation text once transcribed.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.copyDictationToClipboard}
                    label="Copy dictation to clipboard"
                    onChange={(next) =>
                      void onUpdateCapturePrefs({
                        ...capturePrefs,
                        copyDictationToClipboard: next,
                      })
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Auto-detect Meeting Audio</h3>
                    <p className="vh-muted-copy">
                      Monitor PipeWire call streams for automatic meeting transcription.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.autoMeetingMonitor}
                    label="Auto-detect meeting audio"
                    onChange={(next) =>
                      void onUpdateCapturePrefs({
                        ...capturePrefs,
                        autoMeetingMonitor: next,
                      })
                    }
                  />
                </div>
              </div>

              {workspaces.length > 0 && (
                <div className="vh-setting-card">
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">Archive Workspace</h3>
                      <p className="vh-muted-copy">
                        Switch or create separate archive vaults.
                      </p>
                    </div>
                    <GlassSelect
                      value={activeWorkspaceId}
                      options={workspaces.map((ws) => ({
                        value: ws.id,
                        label: ws.name,
                      }))}
                      ariaLabel="Archive workspace"
                      align="right"
                      className="vh-setting-select"
                      onChange={(id) => void onSelectWorkspace(id)}
                    />
                  </div>
                  <form
                    className="vh-inline-add"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (!newWsName.trim()) return;
                      void runAction(
                        "new-ws",
                        async () => {
                          await onCreateWorkspace(newWsName.trim());
                          setNewWsName("");
                        },
                        "Workspace created."
                      );
                    }}
                  >
                    <input
                      type="text"
                      className="vh-pill-input"
                      placeholder="New workspace name…"
                      value={newWsName}
                      onChange={(e) => setNewWsName(e.target.value)}
                    />
                    <button
                      type="submit"
                      className="vh-pill-btn vh-magnetic"
                      disabled={!newWsName.trim()}
                    >
                      Create
                    </button>
                  </form>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
