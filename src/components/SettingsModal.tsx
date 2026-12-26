import React, { useEffect, useRef, useState } from "react";
import type {
  AccentKey,
  AppearanceState,
  Area,
  AreaRetentionPolicy,
  AudioInputDevice,
  CaptureWorkbenchPrefs,
  ListenerConfig,
  ListenerMode,
  LlmSettingsSnapshot,
  LocalLlmConfig,
  LocalLlmStatusSnapshot,
  McpConnectorStatus,
  NotionConnectionTestResult,
  NotionConnectorConfig,
  NotionParentKind,
  RetentionSweepReport,
  ThemeKey,
  TranscriptionEngineSnapshot,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "../types";
import { formatBytesLabel } from "../lib/ipc";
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
  audioInputDevices: AudioInputDevice[];
  onRefreshAudioDevices: () => Promise<void>;
  retentionPolicies: AreaRetentionPolicy[];
  onUpdateRetentionPolicy: (
    area: Area,
    retainDays: number | null,
    enabled: boolean
  ) => Promise<void>;
  onRunRetentionSweep: () => Promise<RetentionSweepReport>;
  transcription: TranscriptionEngineSnapshot | null;
  onSelectLocalModel: (
    modelId: string,
    useVulkan: boolean,
    languageHint: string | null
  ) => Promise<void>;
  onDownloadModel: (modelId: string) => Promise<void>;
  onInstallRuntime: () => Promise<void>;
  onWarmupModel: () => Promise<void>;
  localLlmStatus?: LocalLlmStatusSnapshot | null;
  onUpdateLocalLlmConfig?: (config: LocalLlmConfig) => Promise<void>;
  listenerConfig?: ListenerConfig | null;
  onUpdateListenerConfig?: (config: ListenerConfig) => Promise<void>;
  calendar: UpcomingCalendarSnapshot | null;
  onAddIcsUrl: (label: string, url: string) => Promise<void>;
  onConnectGoogleCalendar: (token: string, label?: string) => Promise<void>;
  onClearGoogleCalendar: () => Promise<void>;
  onConnectOutlookCalendar: (token: string, label?: string) => Promise<void>;
  onClearOutlookCalendar: () => Promise<void>;
  onImportIcsText: (label: string, rawIcs: string) => Promise<void>;
  onRemoveCalendarSource: (sourceId: string) => Promise<void>;
  notionConfig: NotionConnectorConfig | null;
  onSaveNotionConfig: (
    parentKind: NotionParentKind,
    parentId: string,
    apiKey: string,
    titleProperty?: string,
    includeTranscript?: boolean
  ) => Promise<void>;
  onClearNotionKey: () => Promise<void>;
  onTestNotionConnection: () => Promise<NotionConnectionTestResult>;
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

const RETENTION_WINDOW_OPTIONS: ReadonlyArray<{
  value: string;
  label: string;
}> = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "60", label: "60 days" },
  { value: "90", label: "90 days" },
  { value: "180", label: "180 days" },
  { value: "365", label: "365 days" },
  { value: "forever", label: "Keep forever" },
];

function providerBadgeLabel(provider: string): string {
  switch (provider) {
    case "google_calendar":
      return "Google API";
    case "maton_google":
      return "Google (Maton)";
    case "outlook_calendar":
      return "Outlook / M365";
    case "ics_file":
      return "Local .ics";
    default:
      return "ICS Feed";
  }
}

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
  audioInputDevices,
  onRefreshAudioDevices,
  retentionPolicies,
  onUpdateRetentionPolicy,
  onRunRetentionSweep,
  transcription,
  onSelectLocalModel,
  onDownloadModel,
  onInstallRuntime,
  onWarmupModel,
  localLlmStatus = null,
  onUpdateLocalLlmConfig,
  listenerConfig = null,
  onUpdateListenerConfig,
  calendar,
  onAddIcsUrl,
  onConnectGoogleCalendar,
  onClearGoogleCalendar,
  onConnectOutlookCalendar,
  onClearOutlookCalendar,
  onImportIcsText,
  onRemoveCalendarSource,
  notionConfig,
  onSaveNotionConfig,
  onClearNotionKey,
  onTestNotionConnection,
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

  const [googleMode, setGoogleMode] = useState<"ics" | "api">("ics");
  const [googleInput, setGoogleInput] = useState("");
  const [outlookMode, setOutlookMode] = useState<"ics" | "api">("ics");
  const [outlookInput, setOutlookInput] = useState("");

  const [notionKind, setNotionKind] = useState<NotionParentKind>(
    notionConfig?.parentKind ?? "page"
  );
  const [notionParentId, setNotionParentId] = useState(
    notionConfig?.parentId ?? ""
  );
  const [notionTitleProp, setNotionTitleProp] = useState(
    notionConfig?.titleProperty ?? "Name"
  );
  const [notionIncludeTranscript, setNotionIncludeTranscript] = useState(
    notionConfig?.includeTranscript ?? true
  );
  const [notionApiKey, setNotionApiKey] = useState("");
  const [notionTestResult, setNotionTestResult] =
    useState<NotionConnectionTestResult | null>(null);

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
      setNotionTitleProp(notionConfig.titleProperty ?? "Name");
      setNotionIncludeTranscript(notionConfig.includeTranscript ?? true);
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

  const deviceOptions = (
    audioInputDevices.length > 0
      ? audioInputDevices
      : [
          {
            id: "default",
            name: "System Default",
            description: "Follows active desktop microphone",
            isDefault: true,
          },
        ]
  ).map((d) => ({
    value: d.id,
    label: d.name,
    hint: d.isDefault ? "Default" : undefined,
  }));
  const activeMicId = capturePrefs.preferredMicDeviceId || "default";

  const runAction = async (
    id: string,
    fn: () => Promise<string | void>,
    okMsg: string
  ) => {
    setBusyId(id);
    setNotice(null);
    try {
      const customMsg = await fn();
      setNotice(typeof customMsg === "string" && customMsg ? customMsg : okMsg);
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
              Speech models, Google/Outlook/ICS calendars, Notion &amp; MCP connectors, audio devices, and retention.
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
              ["calendar", "Calendars"],
              ["connectors", "Notion & Connectors"],
              ["appearance", "Audio, Storage & Look"],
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
                              {(m.id === "parakeet-ultra-Q8_0" ||
                                m.id === "Nemotron-3-Diarization") && (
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

              {localLlmStatus && onUpdateLocalLlmConfig && (
                <div
                  className="vh-setting-card"
                  aria-label="Local polishing LLM engine"
                >
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Local Polishing &amp; Analyzing LLM (llama-server)
                      </h3>
                      <p className="vh-muted-copy">
                        {localLlmStatus.sidecarInstalled
                          ? `llama-server detected · ${
                              localLlmStatus.sidecarRunning
                                ? "Running on 127.0.0.1"
                                : "Starts on demand"
                            }`
                          : "Place llama-server on PATH or connect Ollama/LM Studio for offline summaries and commitment checks."}
                      </p>
                    </div>
                    <GlassSwitch
                      checked={localLlmStatus.config.enabled}
                      label="Enable local polishing LLM"
                      onChange={(enabled) =>
                        void runAction(
                          "local-llm-en",
                          () =>
                            onUpdateLocalLlmConfig({
                              ...localLlmStatus.config,
                              enabled,
                            }),
                          enabled
                            ? "Local polishing LLM enabled."
                            : "Local polishing LLM paused."
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <span className="vh-muted-copy">
                        Curated Apache-2.0 DE+EN GGUF preset (recommended for this device:{" "}
                        <strong>{localLlmStatus.recommendedModelId}</strong>)
                      </span>
                    </div>
                    <GlassSelect
                      value={localLlmStatus.config.selectedModelId}
                      options={localLlmStatus.models
                        .filter((m) => m.role === "chat")
                        .map((m) => ({
                          value: m.id,
                          label: `${m.displayName} (${Math.round(m.sizeMib / 1024 * 10) / 10} GB)`,
                          hint: m.installed
                            ? "Installed"
                            : `${m.recommendedRamGb} GB RAM`,
                        }))}
                      ariaLabel="Local polishing LLM preset"
                      align="right"
                      className="vh-setting-select"
                      onChange={(selectedModelId) =>
                        void runAction(
                          "local-llm-model",
                          () =>
                            onUpdateLocalLlmConfig({
                              ...localLlmStatus.config,
                              selectedModelId,
                            }),
                          "Local polishing model preset updated."
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">GPU / Vulkan Offload</h3>
                      <p className="vh-muted-copy">
                        Offload transformer layers to Vulkan/Metal with quantized Q8_0 KV cache.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={localLlmStatus.config.preferGpuVulkan}
                      label="Local LLM Vulkan GPU offload"
                      onChange={(preferGpuVulkan) =>
                        void runAction(
                          "local-llm-gpu",
                          () =>
                            onUpdateLocalLlmConfig({
                              ...localLlmStatus.config,
                              preferGpuVulkan,
                            }),
                          preferGpuVulkan
                            ? "Local LLM GPU offload enabled."
                            : "Local LLM switched to CPU-only."
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Pseudonymize External Claude / MCP Handoff
                      </h3>
                      <p className="vh-muted-copy">
                        Replace emails, IBANs, phone numbers, and client names with local placeholders before external handoff.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={localLlmStatus.config.pseudonymizeExternalHandoff}
                      label="Pseudonymize external AI handoff"
                      onChange={(pseudonymizeExternalHandoff) =>
                        void runAction(
                          "local-llm-pii",
                          () =>
                            onUpdateLocalLlmConfig({
                              ...localLlmStatus.config,
                              pseudonymizeExternalHandoff,
                            }),
                          pseudonymizeExternalHandoff
                            ? "External handoff PII pseudonymizer enabled."
                            : "External handoff PII pseudonymizer disabled."
                        )
                      }
                    />
                  </div>
                </div>
              )}
            </div>
          )}

          {tab === "calendar" && (
            <div className="vh-settings-stack">
              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Google Calendar</h3>
                    <p className="vh-muted-copy">
                      Connect via Google&apos;s secret <code>.ics</code> address (no OAuth setup) or a Google Calendar API OAuth Bearer token.
                    </p>
                  </div>
                  <div className="vh-seg-group" role="group" aria-label="Google Calendar connection mode">
                    <button
                      type="button"
                      className={`vh-seg-pill ${googleMode === "ics" ? "is-active" : ""}`}
                      onClick={() => setGoogleMode("ics")}
                    >
                      Secret ICS
                    </button>
                    <button
                      type="button"
                      className={`vh-seg-pill ${googleMode === "api" ? "is-active" : ""}`}
                      onClick={() => setGoogleMode("api")}
                    >
                      OAuth API
                    </button>
                  </div>
                </div>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!googleInput.trim()) return;
                    if (googleMode === "ics") {
                      void runAction(
                        "gcal-ics",
                        async () => {
                          await onAddIcsUrl("Google Calendar", googleInput.trim());
                          setGoogleInput("");
                        },
                        "Google Calendar ICS feed connected."
                      );
                    } else {
                      void runAction(
                        "gcal-api",
                        async () => {
                          await onConnectGoogleCalendar(googleInput.trim(), "Google Calendar");
                          setGoogleInput("");
                        },
                        "Google Calendar API connected."
                      );
                    }
                  }}
                >
                  <input
                    type={googleMode === "api" ? "password" : "url"}
                    className="vh-pill-input"
                    placeholder={
                      googleMode === "ics"
                        ? "https://calendar.google.com/calendar/ical/…/basic.ics"
                        : calendar?.hasGoogleCalendarToken
                          ? "Google OAuth token saved (paste new to update)"
                          : "ya29.… Google Calendar OAuth Bearer token"
                    }
                    value={googleInput}
                    onChange={(e) => setGoogleInput(e.target.value)}
                    aria-label="Google Calendar credentials or ICS URL"
                  />
                  <div className="vh-inline-actions">
                    <button
                      type="submit"
                      className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                      disabled={busyId === "gcal-ics" || busyId === "gcal-api" || !googleInput.trim()}
                    >
                      Connect Google
                    </button>
                    {calendar?.hasGoogleCalendarToken && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            "gcal-clear",
                            onClearGoogleCalendar,
                            "Google Calendar token cleared."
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
                    <h3 className="vh-setting-heading">Outlook / Microsoft 365 Calendar</h3>
                    <p className="vh-muted-copy">
                      Paste an Outlook published <code>.ics</code> link (works without M365 admin consent) or a Microsoft Graph Bearer token.
                    </p>
                  </div>
                  <div className="vh-seg-group" role="group" aria-label="Outlook Calendar connection mode">
                    <button
                      type="button"
                      className={`vh-seg-pill ${outlookMode === "ics" ? "is-active" : ""}`}
                      onClick={() => setOutlookMode("ics")}
                    >
                      Published ICS
                    </button>
                    <button
                      type="button"
                      className={`vh-seg-pill ${outlookMode === "api" ? "is-active" : ""}`}
                      onClick={() => setOutlookMode("api")}
                    >
                      Graph API
                    </button>
                  </div>
                </div>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!outlookInput.trim()) return;
                    if (outlookMode === "ics") {
                      void runAction(
                        "outlook-ics",
                        async () => {
                          await onAddIcsUrl("Outlook Calendar", outlookInput.trim());
                          setOutlookInput("");
                        },
                        "Outlook Calendar ICS feed connected."
                      );
                    } else {
                      void runAction(
                        "outlook-api",
                        async () => {
                          await onConnectOutlookCalendar(outlookInput.trim(), "Outlook Calendar");
                          setOutlookInput("");
                        },
                        "Outlook Calendar Graph API connected."
                      );
                    }
                  }}
                >
                  <input
                    type={outlookMode === "api" ? "password" : "url"}
                    className="vh-pill-input"
                    placeholder={
                      outlookMode === "ics"
                        ? "https://outlook.office365.com/owa/calendar/…/calendar.ics"
                        : calendar?.hasOutlookCalendarToken
                          ? "Outlook Graph token saved (paste new to update)"
                          : "Microsoft Graph Calendar Bearer token"
                    }
                    value={outlookInput}
                    onChange={(e) => setOutlookInput(e.target.value)}
                    aria-label="Outlook Calendar credentials or ICS URL"
                  />
                  <div className="vh-inline-actions">
                    <button
                      type="submit"
                      className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                      disabled={
                        busyId === "outlook-ics" ||
                        busyId === "outlook-api" ||
                        !outlookInput.trim()
                      }
                    >
                      Connect Outlook
                    </button>
                    {calendar?.hasOutlookCalendarToken && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            "outlook-clear",
                            onClearOutlookCalendar,
                            "Outlook Calendar token cleared."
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
                <h3 className="vh-setting-heading">Other ICS / CalDAV Feed</h3>
                <p className="vh-muted-copy">
                  Works with iCloud, Nextcloud, Proton, Fastmail, or any{" "}
                  <code>webcal://</code> / <code>.ics</code> subscription URL.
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
                    className="vh-pill-btn vh-magnetic"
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
                  <h3 className="vh-setting-heading">Connected Calendars</h3>
                  {calendar!.sources.map((src) => (
                    <div key={src.id} className="vh-setting-row">
                      <div className="vh-setting-copy">
                        <div className="vh-inline-actions">
                          <strong>{src.label}</strong>
                          <span className="vh-role-badge">
                            {providerBadgeLabel(src.provider)}
                          </span>
                        </div>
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
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Notion Export Connector</h3>
                    <p className="vh-muted-copy">
                      Export summaries, action items, speakers, and timestamped transcripts to a Notion Page or Database.
                    </p>
                  </div>
                  {notionConfig?.hasApiKey && (
                    <span className="vh-ready-pill">Token saved</span>
                  )}
                </div>
                <form
                  className="vh-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void runAction(
                      "notion-save",
                      async () => {
                        await onSaveNotionConfig(
                          notionKind,
                          notionParentId,
                          notionApiKey,
                          notionTitleProp,
                          notionIncludeTranscript
                        );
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
                  {notionKind === "database" && (
                    <input
                      type="text"
                      className="vh-pill-input"
                      placeholder="Database Title column name (default: Name)"
                      value={notionTitleProp}
                      onChange={(e) => setNotionTitleProp(e.target.value)}
                      aria-label="Notion database title property"
                    />
                  )}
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
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <span className="vh-muted-copy">
                        Include full timestamped transcript below summary &amp; tasks
                      </span>
                    </div>
                    <GlassSwitch
                      checked={notionIncludeTranscript}
                      label="Include transcript in Notion export"
                      onChange={setNotionIncludeTranscript}
                    />
                  </div>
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
                        className="vh-pill-btn vh-magnetic"
                        disabled={busyId === "notion-test"}
                        onClick={() =>
                          void runAction(
                            "notion-test",
                            async () => {
                              const res = await onTestNotionConnection();
                              setNotionTestResult(res);
                              if (!res.ok) throw new Error(res.message);
                            },
                            "Notion connection verified."
                          )
                        }
                      >
                        {busyId === "notion-test" ? "Testing…" : "Test Connection"}
                      </button>
                    )}
                    {notionConfig?.hasApiKey && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() =>
                          void runAction(
                            "notion-clear",
                            async () => {
                              await onClearNotionKey();
                              setNotionTestResult(null);
                            },
                            "Notion token cleared."
                          )
                        }
                      >
                        Clear Token
                      </button>
                    )}
                  </div>
                  {notionTestResult && (
                    <p
                      className={
                        notionTestResult.ok ? "vh-muted-copy vh-status-ok" : "vh-muted-copy"
                      }
                      role="status"
                    >
                      {notionTestResult.message}
                    </p>
                  )}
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
                    <h3 className="vh-setting-heading">Microphone Input</h3>
                    <p className="vh-muted-copy">
                      Choose which PipeWire microphone captures dictation and your side of meetings.
                    </p>
                  </div>
                  <div className="vh-inline-actions">
                    <GlassSelect
                      value={activeMicId}
                      options={deviceOptions}
                      ariaLabel="Microphone input device"
                      align="right"
                      className="vh-setting-select"
                      onChange={(nextId) =>
                        void runAction(
                          "mic-dev",
                          () =>
                            onUpdateCapturePrefs({
                              ...capturePrefs,
                              preferredMicDeviceId: nextId === "default" ? null : nextId,
                            }),
                          "Microphone input updated."
                        )
                      }
                    />
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      disabled={busyId === "mic-refresh"}
                      onClick={() =>
                        void runAction(
                          "mic-refresh",
                          onRefreshAudioDevices,
                          "Audio devices refreshed."
                        )
                      }
                    >
                      Refresh
                    </button>
                  </div>
                </div>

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

              {listenerConfig && onUpdateListenerConfig && (
                <div
                  className="vh-setting-card"
                  aria-label="Always-on call listener"
                >
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Always-On Call Listener
                      </h3>
                      <p className="vh-muted-copy">
                        Detect active calls via PipeWire duplex audio or camera activity and reverse-match your calendar within 15 minutes.
                      </p>
                    </div>
                    <div
                      className="vh-seg-group"
                      role="group"
                      aria-label="Call listener mode"
                    >
                      {(
                        [
                          ["off", "Off"],
                          ["notify", "Notify"],
                          ["auto_record", "Auto-Record"],
                        ] as [ListenerMode, string][]
                      ).map(([modeVal, label]) => (
                        <button
                          key={modeVal}
                          type="button"
                          className={`vh-seg-pill ${
                            listenerConfig.mode === modeVal ? "is-active" : ""
                          }`}
                          onClick={() =>
                            void runAction(
                              `lst-${modeVal}`,
                              () =>
                                onUpdateListenerConfig({
                                  ...listenerConfig,
                                  mode: modeVal,
                                }),
                              `Call listener set to ${label}.`
                            )
                          }
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Monitor Camera Activity (Linux V4L2)
                      </h3>
                      <p className="vh-muted-copy">
                        Detect active webcam calls via <code>/dev/video*</code> alongside microphone usage.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={listenerConfig.monitorCameraV4l2}
                      label="Monitor V4L2 camera activity"
                      onChange={(monitorCameraV4l2) =>
                        void runAction(
                          "lst-cam",
                          () =>
                            onUpdateListenerConfig({
                              ...listenerConfig,
                              monitorCameraV4l2,
                            }),
                          monitorCameraV4l2
                            ? "Camera call detection enabled."
                            : "Camera call detection paused."
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        Desktop Notifications
                      </h3>
                      <p className="vh-muted-copy">
                        Show native desktop notifications for detected calls and overdue commitment reminders.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={listenerConfig.desktopNotificationsEnabled}
                      label="Desktop notifications"
                      onChange={(desktopNotificationsEnabled) =>
                        void runAction(
                          "lst-notif",
                          () =>
                            onUpdateListenerConfig({
                              ...listenerConfig,
                              desktopNotificationsEnabled,
                            }),
                          desktopNotificationsEnabled
                            ? "Desktop notifications enabled."
                            : "Desktop notifications muted."
                        )
                      }
                    />
                  </div>
                </div>
              )}

              <div className="vh-setting-card" aria-label="Audio retention policies">
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Audio Retention Policy</h3>
                    <p className="vh-muted-copy">
                      Automatically clean up managed audio files after a retention window. Transcripts, summaries, pinned notes, and linked files are preserved.
                    </p>
                  </div>
                  <button
                    type="button"
                    className="vh-pill-btn vh-magnetic"
                    disabled={busyId === "ret-sweep"}
                    onClick={() =>
                      void runAction(
                        "ret-sweep",
                        async () => {
                          const rep = await onRunRetentionSweep();
                          const count = rep.cleanedCaptureIds.length;
                          return count > 0
                            ? `Cleaned ${count} audio file${count === 1 ? "" : "s"} (${formatBytesLabel(rep.bytesReclaimed)} reclaimed).`
                            : "No expired audio files to clean up.";
                        },
                        "Retention sweep completed."
                      )
                    }
                  >
                    {busyId === "ret-sweep" ? "Sweeping…" : "Run Cleanup Sweep"}
                  </button>
                </div>

                <div className="vh-retention-list">
                  {retentionPolicies.map((pol) => {
                    const currentVal =
                      pol.retainDays === null ? "forever" : String(pol.retainDays);
                    return (
                      <div key={pol.area} className="vh-retention-row">
                        <div className="vh-setting-copy">
                          <strong>{pol.area}</strong>
                          <p className="vh-muted-copy">
                            {!pol.enabled
                              ? "Auto-cleanup paused"
                              : pol.retainDays === null
                                ? "Keep managed audio forever"
                                : `Delete managed audio after ${pol.retainDays} days`}
                          </p>
                        </div>
                        <div className="vh-inline-actions">
                          <GlassSelect
                            value={currentVal}
                            options={RETENTION_WINDOW_OPTIONS}
                            ariaLabel={`Retention window for ${pol.area}`}
                            align="right"
                            className="vh-retention-select"
                            onChange={(val) => {
                              const days = val === "forever" ? null : Number(val);
                              void runAction(
                                `ret-${pol.area}`,
                                () => onUpdateRetentionPolicy(pol.area, days, pol.enabled),
                                `${pol.area} retention updated.`
                              );
                            }}
                          />
                          <GlassSwitch
                            checked={pol.enabled}
                            label={`Enable retention cleanup for ${pol.area}`}
                            onChange={(nextEnabled) =>
                              void runAction(
                                `ret-tog-${pol.area}`,
                                () =>
                                  onUpdateRetentionPolicy(
                                    pol.area,
                                    pol.retainDays,
                                    nextEnabled
                                  ),
                                `${pol.area} auto-cleanup ${
                                  nextEnabled ? "enabled" : "paused"
                                }.`
                              )
                            }
                          />
                        </div>
                      </div>
                    );
                  })}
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
