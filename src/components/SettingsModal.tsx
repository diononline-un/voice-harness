import React, { useEffect, useRef, useState } from "react";
import type {
  AccentKey,
  AddWorkspaceContextSourceInput,
  AppUpdateInfo,
  AppearanceState,
  ApplyUpdateOutcome,
  Area,
  AreaRetentionPolicy,
  AudioInputDevice,
  AudioOutputDevice,
  CaptureWorkbenchPrefs,
  CloudSttProvider,
  ConfirmMemoryCardInput,
  ConfirmMemoryCardResult,
  DownloadedUpdateBundle,
  GitHubContextSnapshot,
  HarnessMemorySnapshot,
  HarnessSkill,
  HarnessSkillsSnapshot,
  HarnessVocabEntry,
  ListenerConfig,
  ListenerMode,
  LlmSettingsSnapshot,
  LocalLlmConfig,
  LocalLlmDownloadProgress,
  LocalLlmStatusSnapshot,
  MatchedSkill,
  McpConnectorStatus,
  ModelDownloadProgress,
  NotionConnectionTestResult,
  NotionConnectorConfig,
  NotionParentKind,
  RetentionSweepReport,
  SelfHealReport,
  SetupProfileMode,
  SkillCompactionReport,
  SkillMiningReport,
  SkillStatus,
  SkillsPrefs,
  SyncRunReport,
  SyncStatusSnapshot,
  ConfigureSyncInput,
  ThemeKey,
  TranscriptionEngineSnapshot,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  UpdateDownloadProgress,
  UpsertHarnessSkillInput,
  UpsertHarnessVocabInput,
  VirtualOutputConfig,
  VirtualOutputStatus,
  VoiceyCompanionPrefs,
  WaylandKeybindSnippets,
  WorkspaceContextSource,
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "../types";
import { formatBytesLabel } from "../lib/ipc";
import { GlassSelect } from "./GlassSelect";
import { IconClose } from "./Icons";
import { MemorySection } from "./MemorySection";
import { SkillsSection } from "./SkillsSection";
import { SyncSettingsSection } from "./SyncSettingsSection";

export type SettingsTab =
  | "models"
  | "skills"
  | "calendar"
  | "connectors"
  | "sync"
  | "appearance";

export interface SettingsModalProps {
  open: boolean;
  inline?: boolean;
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
  audioOutputDevices?: AudioOutputDevice[];
  virtualOutputStatus?: VirtualOutputStatus | null;
  onUpdateVirtualOutputConfig?: (config: VirtualOutputConfig) => Promise<void>;
  syncStatus?: SyncStatusSnapshot | null;
  onConfigureSync?: (input: ConfigureSyncInput) => Promise<SyncStatusSnapshot>;
  onRunSyncNow?: () => Promise<SyncRunReport>;
  onClearSyncKey?: () => Promise<SyncStatusSnapshot>;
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
  onApplySetupProfile?: (profile: SetupProfileMode) => Promise<void>;
  onInstallLocalLlmRuntime?: () => Promise<void>;
  onDownloadLocalLlmModel?: (modelId: string) => Promise<void>;
  onSelectCloudSttProvider?: (provider: CloudSttProvider) => Promise<void>;
  onSetCloudSttKey?: (provider: CloudSttProvider, apiKey: string) => Promise<void>;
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
  githubContext?: GitHubContextSnapshot | null;
  onSetGithubToken?: (token: string) => Promise<void>;
  onClearGithubToken?: () => Promise<void>;
  onLinkGithubRepo?: (ownerRepo: string) => Promise<void>;
  onUnlinkGithubRepo?: (repoId: string) => Promise<void>;
  onSyncGithubRepo?: (repoId: string) => Promise<number>;
  voiceyPrefs?: VoiceyCompanionPrefs | null;
  onUpdateVoiceyPrefs?: (prefs: VoiceyCompanionPrefs) => Promise<void>;
  appUpdateInfo?: AppUpdateInfo | null;
  onCheckForUpdates?: () => Promise<AppUpdateInfo>;
  onDownloadUpdate?: (info: AppUpdateInfo) => Promise<DownloadedUpdateBundle>;
  activeCaptureId?: string | null;
  updateDownloadProgress?: UpdateDownloadProgress | null;
  localLlmDownloadProgress?: LocalLlmDownloadProgress | null;
  asrDownloadProgress?: ModelDownloadProgress | null;
  onApplyAndRelaunchUpdate?: (info: AppUpdateInfo) => Promise<ApplyUpdateOutcome>;
  waylandKeybindSnippets?: WaylandKeybindSnippets | null;
  skillsSnapshot?: HarnessSkillsSnapshot | null;
  onMineSkills?: () => Promise<SkillMiningReport>;
  onCompactSkills?: () => Promise<SkillCompactionReport>;
  onUpsertSkill?: (input: UpsertHarnessSkillInput) => Promise<HarnessSkill>;
  onSetSkillStatus?: (
    skillId: string,
    status: SkillStatus,
    pinned?: boolean | null
  ) => Promise<HarnessSkill>;
  onDeleteSkill?: (skillId: string) => Promise<void>;
  onRollbackSkill?: (skillId: string) => Promise<HarnessSkill>;
  onRefineSkillLlm?: (skillId: string) => Promise<HarnessSkill>;
  onUpdateSkillsPrefs?: (prefs: SkillsPrefs) => Promise<SkillsPrefs>;
  onTestMatchSkills?: (captureId: string) => Promise<MatchedSkill[]>;
  onExportSkillMarkdown?: (skillId: string) => Promise<string>;
  onImportSkillMarkdown?: (rawMd: string) => Promise<HarnessSkill>;
  harnessMemory?: HarnessMemorySnapshot | null;
  onConfirmMemoryCard?: (
    input: ConfirmMemoryCardInput
  ) => Promise<ConfirmMemoryCardResult>;
  onIgnoreMemoryCard?: (cardId: string) => Promise<HarnessVocabEntry>;
  onUpsertHarnessVocab?: (
    input: UpsertHarnessVocabInput
  ) => Promise<HarnessVocabEntry>;
  onDeleteHarnessVocab?: (vocabId: string) => Promise<void>;
  onSelfHealVocab?: (vocabId: string) => Promise<SelfHealReport>;
  onAddContextSource?: (
    input: AddWorkspaceContextSourceInput
  ) => Promise<WorkspaceContextSource>;
  onToggleContextSource?: (
    sourceId: string,
    enabled: boolean
  ) => Promise<WorkspaceContextSource>;
  onRemoveContextSource?: (sourceId: string) => Promise<void>;
}

const SETTINGS_TABS: ReadonlyArray<readonly [SettingsTab, string]> = [
  ["models", "Models"],
  ["skills", "Skills & Memory"],
  ["calendar", "Calendars"],
  ["connectors", "Connectors"],
  ["sync", "Sync"],
  ["appearance", "Audio & Look"],
];

const PASTE_SHORTCUT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: "ctrl_v", label: "Ctrl+V" },
  { value: "ctrl_shift_v", label: "Ctrl+Shift+V (Terminals)" },
  { value: "shift_insert", label: "Shift+Insert" },
];

const CLOUD_STT_OPTIONS: ReadonlyArray<{
  value: CloudSttProvider;
  label: string;
}> = [
  { value: "groq_whisper", label: "Groq Whisper (Zero-Retention option)" },
  { value: "openai_audio", label: "OpenAI Audio API (Zero-Retention)" },
  { value: "deepgram", label: "Deepgram Nova-3" },
];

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

function formatSpeedLabel(bytesPerSec: number): string {
  if (!bytesPerSec || bytesPerSec <= 0) return "";
  return `${(bytesPerSec / (1024 * 1024)).toFixed(1)} MB/s`;
}

function DownloadProgressStrip({
  label,
  percent,
  downloadedBytes,
  totalBytes,
  bytesPerSec = 0,
  phase,
}: {
  label?: string;
  percent: number;
  downloadedBytes: number;
  totalBytes: number | null;
  bytesPerSec?: number;
  phase?: string;
}): React.ReactElement {
  const clamped = Math.max(0, Math.min(100, Math.round(percent)));
  const speed = formatSpeedLabel(bytesPerSec);
  const bytesText = totalBytes
    ? `${formatBytesLabel(downloadedBytes)} / ${formatBytesLabel(totalBytes)}`
    : formatBytesLabel(downloadedBytes);
  const parts = [
    label,
    `${clamped}%`,
    bytesText,
    speed || undefined,
    phase || undefined,
  ].filter(Boolean);
  return (
    <div className="vh-update-box" role="status" aria-label="Download progress">
      <div className="vh-muted-copy num">{parts.join(" · ")}</div>
      <div
        className="vh-progress-bar"
        role="progressbar"
        aria-valuenow={clamped}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div className="vh-progress-fill" style={{ width: `${clamped}%` }} />
      </div>
    </div>
  );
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
  inline = false,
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
  audioOutputDevices = [],
  virtualOutputStatus = null,
  onUpdateVirtualOutputConfig,
  syncStatus = null,
  onConfigureSync,
  onRunSyncNow,
  onClearSyncKey,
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
  onApplySetupProfile,
  onInstallLocalLlmRuntime,
  onDownloadLocalLlmModel,
  onSelectCloudSttProvider,
  onSetCloudSttKey,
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
  githubContext = null,
  onSetGithubToken,
  onClearGithubToken,
  onLinkGithubRepo,
  onUnlinkGithubRepo,
  onSyncGithubRepo,
  voiceyPrefs = null,
  onUpdateVoiceyPrefs,
  appUpdateInfo = null,
  onCheckForUpdates,
  onDownloadUpdate,
  activeCaptureId = null,
  updateDownloadProgress = null,
  localLlmDownloadProgress = null,
  asrDownloadProgress = null,
  onApplyAndRelaunchUpdate,
  waylandKeybindSnippets = null,
  skillsSnapshot = null,
  onMineSkills,
  onCompactSkills,
  onUpsertSkill,
  onSetSkillStatus,
  onDeleteSkill,
  onRollbackSkill,
  onRefineSkillLlm,
  onUpdateSkillsPrefs,
  onTestMatchSkills,
  onExportSkillMarkdown,
  onImportSkillMarkdown,
  harnessMemory = null,
  onConfirmMemoryCard,
  onIgnoreMemoryCard,
  onUpsertHarnessVocab,
  onDeleteHarnessVocab,
  onSelfHealVocab,
  onAddContextSource,
  onToggleContextSource,
  onRemoveContextSource,
}: SettingsModalProps): React.ReactElement | null {
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [skillsSubTab, setSkillsSubTab] = useState<"skills" | "memory">("skills");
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
  const [cloudSttKeyInput, setCloudSttKeyInput] = useState("");
  const [githubRepoInput, setGithubRepoInput] = useState("");
  const [githubTokenInput, setGithubTokenInput] = useState("");
  const [voiceyNameDraft, setVoiceyNameDraft] = useState(
    voiceyPrefs?.companionName ?? "Voicey"
  );
  const [localUpdateInfo, setLocalUpdateInfo] = useState<AppUpdateInfo | null>(
    appUpdateInfo
  );
  const [downloadedBundle, setDownloadedBundle] =
    useState<DownloadedUpdateBundle | null>(null);
  const [applyOutcome, setApplyOutcome] = useState<ApplyUpdateOutcome | null>(
    null
  );
  const [showKeybindSnippets, setShowKeybindSnippets] = useState(false);
  const [newWsName, setNewWsName] = useState("");

  useEffect(() => {
    if (voiceyPrefs?.companionName) {
      setVoiceyNameDraft(voiceyPrefs.companionName);
    }
  }, [voiceyPrefs?.companionName]);

  useEffect(() => {
    if (appUpdateInfo) setLocalUpdateInfo(appUpdateInfo);
  }, [appUpdateInfo]);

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
  const currentLang = transcription?.workspaceDefault.languageHint ?? "auto";
  const currentModelId =
    transcription?.workspaceDefault.localModelId ?? "parakeet-ultra-Q8_0";
  const useVulkan = transcription?.workspaceDefault.computeTarget === "vulkan";
  const runtimeInstalled = transcription?.runtime?.installed ?? false;
  const pendingMemoryCardsCount = harnessMemory?.memoryCards.length ?? 0;
  const pendingSkillDraftsCount = skillsSnapshot?.pendingDraftCount ?? 0;
  const combinedSkillsPendingCount =
    pendingSkillDraftsCount + pendingMemoryCardsCount;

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

  const renderTabs = () => (
    <nav
      className={inline ? "vh-settings-tabs vh-settings-rail" : "vh-settings-tabs"}
      aria-label="Settings sections"
    >
      {SETTINGS_TABS.map(([id, label]) => (
        <button
          key={id}
          type="button"
          className={`vh-seg-pill ${tab === id ? "is-active" : ""}`}
          onClick={() => setTab(id)}
        >
          <span>{label}</span>
          {id === "skills" && combinedSkillsPendingCount > 0 && (
            <span className="vh-rec-badge num">
              {combinedSkillsPendingCount}
            </span>
          )}
        </button>
      ))}
    </nav>
  );

  const settingsContent = (
    <>
          {tab === "models" && (
            <div className="vh-settings-stack">
              {localLlmStatus && onApplySetupProfile && (
                <div
                  className="vh-setting-card"
                  aria-label="Processing mode profile"
                >
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Setup Mode</h3>
                  </div>
                  <div
                    className="vh-profile-grid"
                    role="group"
                    aria-label="Processing setup profile"
                  >
                    {(
                      [
                        {
                          id: "local_only" as SetupProfileMode,
                          title: "100% Local",
                          subtitle: "On-device speech & AI. Zero cloud.",
                        },
                        {
                          id: "hybrid" as SetupProfileMode,
                          title: "Hybrid",
                          subtitle: "Local audio · Zero-Retention API polish.",
                        },
                        {
                          id: "cloud_api" as SetupProfileMode,
                          title: "Cloud API",
                          subtitle: "Low-RAM · Cloud STT + API polish.",
                        },
                      ] as const
                    ).map((opt) => {
                      const activeProfile =
                        localLlmStatus.config.setupProfile ?? "local_only";
                      const isSelected = activeProfile === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          className={`vh-profile-card ${isSelected ? "is-active" : ""}`}
                          disabled={busyId === `prof-${opt.id}`}
                          onClick={() =>
                            void runAction(
                              `prof-${opt.id}`,
                              () => onApplySetupProfile(opt.id),
                              `Switched setup mode to ${opt.title}.`
                            )
                          }
                        >
                          <strong className="vh-profile-card-title">
                            {opt.title}
                          </strong>
                          <span className="vh-muted-copy">{opt.subtitle}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {localLlmStatus?.config.setupProfile === "cloud_api" &&
                onSelectCloudSttProvider &&
                onSetCloudSttKey && (
                  <div
                    className="vh-setting-card"
                    aria-label="Cloud speech-to-text configuration"
                  >
                    <div className="vh-setting-row">
                      <div className="vh-setting-copy">
                        <h3 className="vh-setting-heading">
                          Cloud Speech-to-Text
                        </h3>
                        <p className="vh-muted-copy">
                          Zero-RAM fallback using your own provider key.
                        </p>
                      </div>
                      <GlassSelect
                        value={
                          transcription?.workspaceDefault.cloudProvider ??
                          "groq_whisper"
                        }
                        options={CLOUD_STT_OPTIONS}
                        ariaLabel="Cloud speech provider"
                        align="right"
                        className="vh-setting-select"
                        onChange={(val) =>
                          void runAction(
                            "cloud-stt-prov",
                            () =>
                              onSelectCloudSttProvider(val as CloudSttProvider),
                            "Cloud speech provider updated."
                          )
                        }
                      />
                    </div>
                    <form
                      className="vh-inline-add"
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (!cloudSttKeyInput.trim()) return;
                        const prov =
                          transcription?.workspaceDefault.cloudProvider ??
                          "groq_whisper";
                        void runAction(
                          "cloud-stt-key",
                          async () => {
                            await onSetCloudSttKey(prov, cloudSttKeyInput.trim());
                            setCloudSttKeyInput("");
                          },
                          "Cloud STT API key saved."
                        );
                      }}
                    >
                      <input
                        type="password"
                        className="vh-pill-input"
                        placeholder="Cloud STT API key (stored in local keychain)…"
                        value={cloudSttKeyInput}
                        onChange={(e) => setCloudSttKeyInput(e.target.value)}
                        aria-label="Cloud STT API key"
                      />
                      <button
                        type="submit"
                        className="vh-pill-btn vh-pill-btn-primary"
                        disabled={
                          !cloudSttKeyInput.trim() || busyId === "cloud-stt-key"
                        }
                      >
                        Save Key
                      </button>
                    </form>
                  </div>
                )}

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
                        : "Install the ~22 MB CPU+Vulkan speech runtime."}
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
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Speech Language</h3>
                    <p className="vh-muted-copy">
                      Locale: <strong>{detectedLocale.toUpperCase()}</strong>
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
                      {transcription?.runtime?.loadedBackend
                        ? ` · Loaded: ${transcription.runtime.loadedBackend}`
                        : ""}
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
                {asrDownloadProgress && (
                  <DownloadProgressStrip
                    label={asrDownloadProgress.modelId}
                    percent={asrDownloadProgress.percent}
                    downloadedBytes={asrDownloadProgress.downloadedBytes}
                    totalBytes={asrDownloadProgress.totalBytes}
                  />
                )}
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
                      <h3 className="vh-setting-heading">Local AI Engine</h3>
                      <p className="vh-muted-copy">
                        {localLlmStatus.sidecarInstalled
                          ? `llama-server ready · ${
                              localLlmStatus.sidecarRunning
                                ? "Running locally"
                                : "On-demand"
                            }`
                          : "Bundled llama-server — no Ollama needed."}
                      </p>
                    </div>
                    <div className="vh-inline-actions">
                      {!localLlmStatus.sidecarInstalled &&
                        onInstallLocalLlmRuntime && (
                          <button
                            type="button"
                            className="vh-pill-btn vh-pill-btn-primary"
                            disabled={busyId === "install-local-llm-rt"}
                            onClick={() =>
                              void runAction(
                                "install-local-llm-rt",
                                onInstallLocalLlmRuntime,
                                "Local AI engine (llama-server) installed."
                              )
                            }
                          >
                            {busyId === "install-local-llm-rt"
                              ? "Installing…"
                              : "Install Engine"}
                          </button>
                        )}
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
                  </div>

                  {localLlmDownloadProgress && (
                    <DownloadProgressStrip
                      label={localLlmDownloadProgress.label}
                      percent={localLlmDownloadProgress.percent}
                      downloadedBytes={localLlmDownloadProgress.bytesDownloaded}
                      totalBytes={localLlmDownloadProgress.totalBytes}
                      bytesPerSec={localLlmDownloadProgress.bytesPerSec}
                      phase={localLlmDownloadProgress.phase}
                    />
                  )}

                  <div className="vh-model-table">
                    {localLlmStatus.models
                      .filter((m) => m.role === "chat")
                      .map((m) => {
                        const isSelected =
                          m.id === localLlmStatus.config.selectedModelId;
                        const isRec = m.id === localLlmStatus.recommendedModelId;
                        return (
                          <div key={m.id} className="vh-model-row">
                            <div className="vh-model-meta">
                              <span className="vh-model-name">
                                {m.displayName}
                                {isRec && (
                                  <span className="vh-rec-badge">Recommended</span>
                                )}
                                {m.id === "muse-glimmer-1.5-30b-q4" && (
                                  <span className="vh-role-badge">1M Agentic</span>
                                )}
                                {m.id === "gemma-4-e4b-it-q4km" && (
                                  <span className="vh-role-badge">Low-RAM</span>
                                )}
                              </span>
                              <span className="vh-muted-copy num">
                                {(m.sizeMib / 1024).toFixed(1)} GB ·{" "}
                                {m.quantization} · {m.recommendedRamGb} GB RAM ·{" "}
                                {m.germanQualityNote}
                              </span>
                            </div>
                            <div className="vh-model-actions">
                              {m.installed ? (
                                <button
                                  type="button"
                                  className={`vh-pill-btn ${
                                    isSelected ? "vh-pill-btn-primary" : ""
                                  }`}
                                  onClick={() =>
                                    void runAction(
                                      `local-llm-sel-${m.id}`,
                                      () =>
                                        onUpdateLocalLlmConfig({
                                          ...localLlmStatus.config,
                                          selectedModelId: m.id,
                                        }),
                                      `Selected ${m.displayName}.`
                                    )
                                  }
                                >
                                  {isSelected ? "Active" : "Use"}
                                </button>
                              ) : onDownloadLocalLlmModel ? (
                                <button
                                  type="button"
                                  className="vh-pill-btn"
                                  disabled={busyId === `dl-llm-${m.id}`}
                                  onClick={() =>
                                    void runAction(
                                      `dl-llm-${m.id}`,
                                      () => onDownloadLocalLlmModel(m.id),
                                      `Downloaded ${m.displayName}.`
                                    )
                                  }
                                >
                                  {busyId === `dl-llm-${m.id}`
                                    ? "Downloading…"
                                    : "Download"}
                                </button>
                              ) : (
                                <span className="vh-muted-copy">Not installed</span>
                              )}
                            </div>
                          </div>
                        );
                      })}
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">GPU / Vulkan Offload</h3>
                      <p className="vh-muted-copy">
                        Run layers on Vulkan/Metal with Q8_0 KV cache.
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
                        Pseudonymize External Handoff
                      </h3>
                      <p className="vh-muted-copy">
                        Mask emails, IBANs, phones, and names before external AI handoff.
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

          {tab === "skills" && (
            <div className="vh-settings-stack">
              <div
                className="vh-seg-group"
                role="tablist"
                aria-label="Skills and Memory views"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={skillsSubTab === "skills"}
                  className={`vh-seg-pill ${skillsSubTab === "skills" ? "is-active" : ""}`}
                  onClick={() => setSkillsSubTab("skills")}
                >
                  <span>Skills</span>
                  {pendingSkillDraftsCount > 0 && (
                    <span className="vh-rec-badge num">
                      {pendingSkillDraftsCount}
                    </span>
                  )}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={skillsSubTab === "memory"}
                  className={`vh-seg-pill ${skillsSubTab === "memory" ? "is-active" : ""}`}
                  onClick={() => setSkillsSubTab("memory")}
                >
                  <span>Memory</span>
                  {pendingMemoryCardsCount > 0 && (
                    <span className="vh-rec-badge num">
                      {pendingMemoryCardsCount}
                    </span>
                  )}
                </button>
              </div>

              {skillsSubTab === "skills" ? (
                <SkillsSection
                  skillsSnapshot={skillsSnapshot}
                  activeWorkspaceId={activeWorkspaceId}
                  activeCaptureId={activeCaptureId}
                  onMineSkills={onMineSkills}
                  onCompactSkills={onCompactSkills}
                  onUpsertSkill={onUpsertSkill}
                  onSetSkillStatus={onSetSkillStatus}
                  onDeleteSkill={onDeleteSkill}
                  onRollbackSkill={onRollbackSkill}
                  onRefineSkillLlm={onRefineSkillLlm}
                  onUpdateSkillsPrefs={onUpdateSkillsPrefs}
                  onTestMatchSkills={onTestMatchSkills}
                  onExportSkillMarkdown={onExportSkillMarkdown}
                  onImportSkillMarkdown={onImportSkillMarkdown}
                />
              ) : (
                <MemorySection
                  harnessMemory={harnessMemory}
                  activeWorkspaceId={activeWorkspaceId}
                  onConfirmMemoryCard={onConfirmMemoryCard}
                  onIgnoreMemoryCard={onIgnoreMemoryCard}
                  onUpsertHarnessVocab={onUpsertHarnessVocab}
                  onDeleteHarnessVocab={onDeleteHarnessVocab}
                  onSelfHealVocab={onSelfHealVocab}
                  onAddContextSource={onAddContextSource}
                  onToggleContextSource={onToggleContextSource}
                  onRemoveContextSource={onRemoveContextSource}
                />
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
                      className="vh-pill-btn vh-pill-btn-primary"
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
                      className="vh-pill-btn vh-pill-btn-primary"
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
                    className="vh-pill-btn"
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
                    className="vh-pill-btn"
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
                    <h3 className="vh-setting-heading">Notion</h3>
                    <p className="vh-muted-copy">
                      Export summaries, tasks, and transcripts to a Page or Database.
                    </p>
                  </div>
                  {notionConfig?.hasApiKey && (
                    <span className="vh-ready-pill">Connected</span>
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
                        Include full transcript below summary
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
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyId === "notion-save"}
                    >
                      Save Notion
                    </button>
                    {notionConfig?.hasApiKey && (
                      <button
                        type="button"
                        className="vh-pill-btn"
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
                    <h3 className="vh-setting-heading">Claude Desktop (MCP)</h3>
                    <p className="vh-muted-copy">
                      {mcpStatus?.isInstalled
                        ? `Installed · ${mcpStatus.tools.length} tools`
                        : "Expose local transcripts and summaries via MCP."}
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
                <h3 className="vh-setting-heading">LLM APIs</h3>
                <p className="vh-muted-copy">
                  Optional external providers for summaries and tracking.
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
                      className="vh-pill-btn"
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
                        Project Tracking
                      </h3>
                      <p className="vh-muted-copy">
                        Auto-extract outcomes and project progress.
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

              {githubContext && onLinkGithubRepo && (
                <div
                  className="vh-setting-card"
                  aria-label="GitHub repository context"
                >
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">
                        GitHub Context
                      </h3>
                      <p className="vh-muted-copy">
                        Surface mentioned PRs and issues locally.
                      </p>
                    </div>
                    <span className="vh-meta-pill num">
                      {githubContext.repos.length} repo
                      {githubContext.repos.length === 1 ? "" : "s"} ·{" "}
                      {githubContext.items.length} cached
                    </span>
                  </div>

                  <form
                    className="vh-inline-add"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (!githubRepoInput.trim()) return;
                      void runAction(
                        "gh-link",
                        async () => {
                          await onLinkGithubRepo(githubRepoInput.trim());
                          setGithubRepoInput("");
                        },
                        "GitHub repository linked."
                      );
                    }}
                  >
                    <input
                      type="text"
                      className="vh-pill-input"
                      placeholder="owner/repo or https://github.com/owner/repo"
                      value={githubRepoInput}
                      onChange={(e) => setGithubRepoInput(e.target.value)}
                      aria-label="GitHub repository slug"
                    />
                    <button
                      type="submit"
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={!githubRepoInput.trim() || busyId === "gh-link"}
                    >
                      {busyId === "gh-link" ? "Linking…" : "Link Repo"}
                    </button>
                  </form>

                  {githubContext.repos.length > 0 && (
                    <div className="vh-model-table">
                      {githubContext.repos.map((repo) => (
                        <div key={repo.id} className="vh-model-row">
                          <div className="vh-model-meta">
                            <span className="vh-model-name">
                              {repo.ownerRepo}
                            </span>
                            <span className="vh-muted-copy num">
                              {repo.cachedItemCount} open issues &amp; PRs cached
                              {repo.lastSyncedAt
                                ? ` · Synced ${new Date(
                                    repo.lastSyncedAt
                                  ).toLocaleTimeString([], {
                                    hour: "2-digit",
                                    minute: "2-digit",
                                  })}`
                                : ""}
                            </span>
                          </div>
                          <div className="vh-model-actions">
                            {onSyncGithubRepo && (
                              <button
                                type="button"
                                className="vh-pill-btn"
                                disabled={busyId === `gh-sync-${repo.id}`}
                                onClick={() =>
                                  void runAction(
                                    `gh-sync-${repo.id}`,
                                    async () => {
                                      const count = await onSyncGithubRepo(
                                        repo.id
                                      );
                                      return `Synced ${count} open issues/PRs from ${repo.ownerRepo}.`;
                                    },
                                    `Synced ${repo.ownerRepo}.`
                                  )
                                }
                              >
                                {busyId === `gh-sync-${repo.id}`
                                  ? "Syncing…"
                                  : "Sync"}
                              </button>
                            )}
                            {onUnlinkGithubRepo && (
                              <button
                                type="button"
                                className="vh-ghost-pill"
                                onClick={() =>
                                  void runAction(
                                    `gh-del-${repo.id}`,
                                    () => onUnlinkGithubRepo(repo.id),
                                    `Removed ${repo.ownerRepo}.`
                                  )
                                }
                              >
                                Remove
                              </button>
                            )}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}

                  {onSetGithubToken && (
                    <form
                      className="vh-inline-add"
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (!githubTokenInput.trim()) return;
                        void runAction(
                          "gh-tok",
                          async () => {
                            await onSetGithubToken(githubTokenInput.trim());
                            setGithubTokenInput("");
                          },
                          "GitHub Personal Access Token saved."
                        );
                      }}
                    >
                      <input
                        type="password"
                        className="vh-pill-input"
                        placeholder={
                          githubContext.hasToken
                            ? "GitHub token saved (paste new to update)"
                            : "Optional GitHub PAT for private repos (ghp_…)"
                        }
                        value={githubTokenInput}
                        onChange={(e) => setGithubTokenInput(e.target.value)}
                        aria-label="GitHub access token"
                      />
                      <button
                        type="submit"
                        className="vh-pill-btn"
                        disabled={!githubTokenInput.trim() || busyId === "gh-tok"}
                      >
                        Save Token
                      </button>
                      {githubContext.hasToken && onClearGithubToken && (
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() =>
                            void runAction(
                              "gh-tok-clr",
                              onClearGithubToken,
                              "GitHub token cleared."
                            )
                          }
                        >
                          Clear
                        </button>
                      )}
                    </form>
                  )}
                </div>
              )}
            </div>
          )}

          {tab === "sync" && onConfigureSync && onRunSyncNow && onClearSyncKey && (
            <SyncSettingsSection
              workspaceId={activeWorkspaceId}
              status={syncStatus}
              onConfigureSync={onConfigureSync}
              onRunSyncNow={onRunSyncNow}
              onClearSyncKey={onClearSyncKey}
              onNotice={(msg) => setNotice(msg)}
            />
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
                      className={`vh-pill-btn ${
                        appearance.theme === themeKey ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() =>
                        void runAction(
                          `theme-${themeKey}`,
                          () => onUpdateAppearance({ theme: themeKey }),
                          `Theme set to ${label}.`
                        )
                      }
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
                      className={`vh-pill-btn ${
                        appearance.accent === acc ? "vh-pill-btn-primary" : ""
                      }`}
                      onClick={() =>
                        void runAction(
                          `accent-${acc}`,
                          () => onUpdateAppearance({ accent: acc }),
                          `Accent set to ${label}.`
                        )
                      }
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="vh-setting-card">
                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Microphone</h3>
                    <p className="vh-muted-copy">
                      PipeWire input for dictation and calls.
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

                {virtualOutputStatus && onUpdateVirtualOutputConfig && (
                  <div
                    className="vh-field-stack"
                    aria-label="Virtual audio output routing"
                  >
                    <div className="vh-setting-row">
                      <div className="vh-setting-copy">
                        <h3 className="vh-setting-heading">
                          Enable &ldquo;Voice Harness Output&rdquo; Virtual Device
                        </h3>
                        <p className="vh-muted-copy">
                          {virtualOutputStatus.platformNote}
                        </p>
                      </div>
                      <GlassSwitch
                        checked={virtualOutputStatus.enabled}
                        label="Enable Voice Harness Output virtual device"
                        onChange={(enabled) =>
                          void runAction(
                            "vo-toggle",
                            () =>
                              onUpdateVirtualOutputConfig({
                                enabled,
                                passthroughSinkId:
                                  virtualOutputStatus.passthroughSinkId,
                                autoTapOnRecord:
                                  virtualOutputStatus.autoTapOnRecord,
                              }),
                            enabled
                              ? "Voice Harness Output enabled."
                              : "Voice Harness Output disabled."
                          )
                        }
                      />
                    </div>

                    <div className="vh-setting-row">
                      <div className="vh-setting-copy">
                        <h3 className="vh-setting-heading">
                          Passthrough Hardware Output
                        </h3>
                        <p className="vh-muted-copy num">
                          {virtualOutputStatus.active
                            ? `Active · ~${virtualOutputStatus.estimatedLatencyMs.toFixed(1)} ms quantum · ${
                                virtualOutputStatus.hasActiveSignal
                                  ? "Signal detected"
                                  : "Idle"
                              }`
                            : virtualOutputStatus.enabled
                              ? `Armed for ${virtualOutputStatus.effectivePassthroughLabel} · ~${virtualOutputStatus.estimatedLatencyMs.toFixed(1)} ms`
                              : "Select your real speakers or headphones (never self-routed)."}
                        </p>
                      </div>
                      <GlassSelect
                        value={virtualOutputStatus.effectivePassthroughId || "default"}
                        options={(audioOutputDevices.length > 0
                          ? audioOutputDevices
                          : [
                              {
                                id: "default",
                                name: "Follow System Default",
                                description:
                                  "Routes passthrough to active desktop speakers or headphones",
                                isDefault: true,
                                isVirtual: false,
                              },
                            ]
                        )
                          .filter((d) => !d.isVirtual)
                          .map((d) => ({
                            value: d.id,
                            label: d.name,
                            hint: d.isDefault ? "Default" : undefined,
                          }))}
                        ariaLabel="Passthrough hardware output"
                        align="right"
                        className="vh-setting-select"
                        onChange={(nextSinkId) =>
                          void runAction(
                            "vo-sink",
                            () =>
                              onUpdateVirtualOutputConfig({
                                enabled: virtualOutputStatus.enabled,
                                passthroughSinkId:
                                  nextSinkId === "default" ? null : nextSinkId,
                                autoTapOnRecord:
                                  virtualOutputStatus.autoTapOnRecord,
                              }),
                            "Passthrough hardware output updated."
                          )
                        }
                      />
                    </div>

                    <div className="vh-setting-row">
                      <div className="vh-setting-copy">
                        <h3 className="vh-setting-heading">
                          Auto-tap Virtual Output on Record Meeting
                        </h3>
                        <p className="vh-muted-copy">
                          Capture Track 1 directly from Voice Harness Output monitor ports.
                        </p>
                      </div>
                      <GlassSwitch
                        checked={virtualOutputStatus.autoTapOnRecord}
                        label="Auto-tap Voice Harness Output on Record Meeting"
                        onChange={(autoTapOnRecord) =>
                          void runAction(
                            "vo-autotap",
                            () =>
                              onUpdateVirtualOutputConfig({
                                enabled: virtualOutputStatus.enabled,
                                passthroughSinkId:
                                  virtualOutputStatus.passthroughSinkId,
                                autoTapOnRecord,
                              }),
                            autoTapOnRecord
                              ? "Auto-tap enabled for meetings."
                              : "Auto-tap disabled."
                          )
                        }
                      />
                    </div>

                    {virtualOutputStatus.failoverNotice && (
                      <p className="vh-muted-copy" role="status">
                        {virtualOutputStatus.failoverNotice}
                      </p>
                    )}
                  </div>
                )}

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Recording Sound Cue</h3>
                    <p className="vh-muted-copy">
                      Soft chime on dictation start and stop.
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
                    <h3 className="vh-setting-heading">Copy Dictation</h3>
                    <p className="vh-muted-copy">
                      Auto-copy new dictation text to clipboard.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.copyDictationToClipboard}
                    label="Copy dictation to clipboard"
                    onChange={(next) =>
                      void runAction(
                        "pref-copy-dict",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            copyDictationToClipboard: next,
                          }),
                        next
                          ? "Auto-copy dictation enabled."
                          : "Auto-copy dictation disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Auto-paste dictation into active Wayland window
                    </h3>
                    <p className="vh-muted-copy">
                      Paste via clipboard-preserving Wayland helper after dictation stops.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={Boolean(capturePrefs.autoPasteDictation)}
                    label="Auto-paste dictation into active Wayland window"
                    onChange={(next) =>
                      void runAction(
                        "pref-auto-paste",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            autoPasteDictation: next,
                          }),
                        next
                          ? "Wayland auto-paste enabled."
                          : "Wayland auto-paste disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Paste Shortcut</h3>
                    <p className="vh-muted-copy">
                      Key chord emitted when auto-pasting dictation on Wayland.
                    </p>
                  </div>
                  <GlassSelect
                    value={capturePrefs.pasteShortcutStyle ?? "ctrl_v"}
                    options={PASTE_SHORTCUT_OPTIONS}
                    ariaLabel="Dictation paste shortcut"
                    align="right"
                    className="vh-setting-select"
                    onChange={(pasteShortcutStyle) =>
                      void runAction(
                        "pref-paste-shortcut",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            pasteShortcutStyle,
                          }),
                        "Paste shortcut updated."
                      )
                    }
                  />
                </div>

                {waylandKeybindSnippets && (
                  <div className="vh-field-stack">
                    <button
                      type="button"
                      className="vh-pill-btn"
                      aria-expanded={showKeybindSnippets}
                      onClick={() => setShowKeybindSnippets((v) => !v)}
                    >
                      {showKeybindSnippets
                        ? "Hide Wayland Keybind Snippets (SIGUSR2) ▴"
                        : "Wayland Keybind Snippets (Hyprland / niri / Sway · SIGUSR2) ▾"}
                    </button>
                    {showKeybindSnippets && (
                      <div
                        className="vh-update-box"
                        aria-label="Wayland compositor keybind snippets"
                      >
                        <p className="vh-muted-copy">
                          {waylandKeybindSnippets.signalNote}
                        </p>
                        <p className="vh-muted-copy">
                          CLI flags: <code>--toggle-dictate</code> to start or stop dictation,{" "}
                          <code>--cancel</code> to discard an active capture, and{" "}
                          <code>--start-hidden</code> to launch in the background system tray.
                        </p>
                        {(
                          [
                            ["Hyprland", waylandKeybindSnippets.hyprland],
                            ["niri", waylandKeybindSnippets.niri],
                            ["Sway", waylandKeybindSnippets.sway],
                          ] as const
                        ).map(([compositor, snippet]) => (
                          <div key={compositor} className="vh-field-stack">
                            <div className="vh-setting-row">
                              <span className="vh-micro-label">{compositor}</span>
                              <button
                                type="button"
                                className="vh-ghost-pill"
                                onClick={() => {
                                  void navigator.clipboard
                                    ?.writeText(snippet)
                                    .then(() =>
                                      setNotice(`${compositor} keybind copied.`)
                                    )
                                    .catch(() =>
                                      setNotice(`${compositor} keybind ready.`)
                                    );
                                }}
                              >
                                Copy
                              </button>
                            </div>
                            <pre className="vh-code-snippet">{snippet}</pre>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">Auto-detect Meeting Audio</h3>
                    <p className="vh-muted-copy">
                      Watch PipeWire call streams automatically.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.autoMeetingMonitor}
                    label="Auto-detect meeting audio"
                    onChange={(next) =>
                      void runAction(
                        "pref-auto-monitor",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            autoMeetingMonitor: next,
                          }),
                        next
                          ? "Auto-detect meeting audio enabled."
                          : "Auto-detect meeting audio paused."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Auto-wrap meetings on Stop
                    </h3>
                    <p className="vh-muted-copy">
                      Automatically polish and extract commitments in one pass after a meeting stops.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.autoWrapMeetings ?? true}
                    label="Auto-wrap meetings on Stop"
                    onChange={(next) =>
                      void runAction(
                        "pref-auto-wrap-meetings",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            autoWrapMeetings: next,
                          }),
                        next
                          ? "Auto-wrap meetings on Stop enabled."
                          : "Auto-wrap meetings on Stop disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Minimize to system tray on close
                    </h3>
                    <p className="vh-muted-copy">
                      Keep Voice Harness running quietly in the tray when you close the window.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.minimizeToTrayOnClose ?? true}
                    label="Minimize to system tray on close"
                    onChange={(next) =>
                      void runAction(
                        "pref-minimize-tray",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            minimizeToTrayOnClose: next,
                          }),
                        next
                          ? "Minimize to system tray on close enabled."
                          : "Minimize to system tray on close disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Launch Voice Harness at login
                    </h3>
                    <p className="vh-muted-copy">
                      Start minimized to tray automatically when you log in (<code>--start-hidden</code>).
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.launchAtLogin ?? false}
                    label="Launch Voice Harness at login"
                    onChange={(next) =>
                      void runAction(
                        "pref-launch-login",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            launchAtLogin: next,
                          }),
                        next
                          ? "Launch Voice Harness at login enabled."
                          : "Launch Voice Harness at login disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Floating Companion Pill during capture
                    </h3>
                    <p className="vh-muted-copy">
                      Show a compact always-on-top status pill while recording, dictating, or confirming a detected call.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.companionPillEnabled ?? true}
                    label="Floating Companion Pill during capture"
                    onChange={(next) =>
                      void runAction(
                        "pref-companion-pill",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            companionPillEnabled: next,
                          }),
                        next
                          ? "Floating Companion Pill enabled."
                          : "Floating Companion Pill disabled."
                      )
                    }
                  />
                </div>

                <div className="vh-setting-row">
                  <div className="vh-setting-copy">
                    <h3 className="vh-setting-heading">
                      Auto-tag &amp; auto-classify after transcription
                    </h3>
                    <p className="vh-muted-copy">
                      Automatically assign topic tags, match projects, and sort Unsorted recordings.
                    </p>
                  </div>
                  <GlassSwitch
                    checked={capturePrefs.autoTagOnTranscribe ?? true}
                    label="Auto-tag & auto-classify after transcription"
                    onChange={(next) =>
                      void runAction(
                        "pref-auto-tag",
                        () =>
                          onUpdateCapturePrefs({
                            ...capturePrefs,
                            autoTagOnTranscribe: next,
                          }),
                        next
                          ? "Auto-tag & auto-classify after transcription enabled."
                          : "Auto-tag & auto-classify after transcription disabled."
                      )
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
                      <h3 className="vh-setting-heading">Call Listener</h3>
                      <p className="vh-muted-copy">
                        Detect calls via PipeWire or camera and match your calendar.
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
                      <h3 className="vh-setting-heading">Camera Activity (V4L2)</h3>
                      <p className="vh-muted-copy">
                        Also detect webcam calls via <code>/dev/video*</code>.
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
                      <h3 className="vh-setting-heading">Desktop Notifications</h3>
                      <p className="vh-muted-copy">
                        Alerts for detected calls and overdue commitments.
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
                    <h3 className="vh-setting-heading">Audio Retention</h3>
                    <p className="vh-muted-copy">
                      Auto-delete old audio files while keeping notes and transcripts.
                    </p>
                  </div>
                  <button
                    type="button"
                    className="vh-pill-btn"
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

              {voiceyPrefs && onUpdateVoiceyPrefs && (
                <div
                  className="vh-setting-card"
                  aria-label="Voicey floating companion"
                >
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">Voicey Companion</h3>
                      <p className="vh-muted-copy">
                        Floating bubble for live GitHub PRs, issues, and commitments.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={voiceyPrefs.enabled}
                      label="Enable Voicey floating companion"
                      onChange={(enabled) =>
                        void runAction(
                          "voicey-en",
                          () => onUpdateVoiceyPrefs({ ...voiceyPrefs, enabled }),
                          enabled
                            ? `${voiceyPrefs.companionName} companion enabled.`
                            : `${voiceyPrefs.companionName} companion hidden.`
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">Live Context Popups</h3>
                      <p className="vh-muted-copy">
                        Auto-expand matching links during calls.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={voiceyPrefs.liveContextPopups}
                      label="Enable Voicey live context popups"
                      onChange={(liveContextPopups) =>
                        void runAction(
                          "voicey-pop",
                          () =>
                            onUpdateVoiceyPrefs({
                              ...voiceyPrefs,
                              liveContextPopups,
                            }),
                          liveContextPopups
                            ? "Live context popups enabled."
                            : "Live context popups paused."
                        )
                      }
                    />
                  </div>

                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">React to Cursor</h3>
                      <p className="vh-muted-copy">
                        Track pointer proximity gently.
                      </p>
                    </div>
                    <GlassSwitch
                      checked={voiceyPrefs.reactToCursor}
                      label="Voicey react to cursor"
                      onChange={(reactToCursor) =>
                        void runAction(
                          "voicey-cur",
                          () =>
                            onUpdateVoiceyPrefs({
                              ...voiceyPrefs,
                              reactToCursor,
                            }),
                          "Companion motion updated."
                        )
                      }
                    />
                  </div>

                  <form
                    className="vh-inline-add"
                    onSubmit={(e) => {
                      e.preventDefault();
                      const clean = voiceyNameDraft.trim() || "Voicey";
                      void runAction(
                        "voicey-name",
                        () =>
                          onUpdateVoiceyPrefs({
                            ...voiceyPrefs,
                            companionName: clean,
                          }),
                        `Companion renamed to ${clean}.`
                      );
                    }}
                  >
                    <input
                      type="text"
                      className="vh-pill-input"
                      placeholder="Companion name (e.g. Voicey)…"
                      value={voiceyNameDraft}
                      onChange={(e) => setVoiceyNameDraft(e.target.value)}
                      aria-label="Voicey companion name"
                    />
                    <button type="submit" className="vh-pill-btn">
                      Save Name
                    </button>
                  </form>

                  <div className="vh-update-box">
                    <span className="vh-micro-label">
                      Wayland / niri floating window rule (optional)
                    </span>
                    <pre className="vh-code-snippet">
                      {voiceyPrefs.niriWindowRuleSnippet}
                    </pre>
                  </div>
                </div>
              )}

              {onCheckForUpdates && (
                <div
                  className="vh-setting-card"
                  aria-label="App updates and GitHub releases"
                >
                  <div className="vh-setting-row">
                    <div className="vh-setting-copy">
                      <h3 className="vh-setting-heading">App Updates</h3>
                      <p className="vh-muted-copy">
                        <strong className="num">v{localUpdateInfo?.currentVersion ?? "2.1.0"}</strong>
                        {localUpdateInfo
                          ? ` · ${localUpdateInfo.installChannel} · Latest v${localUpdateInfo.latestVersion}`
                          : " · GitHub Releases"}
                      </p>
                    </div>
                    <button
                      type="button"
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyId === "check-upd"}
                      onClick={() =>
                        void runAction(
                          "check-upd",
                          async () => {
                            const info = await onCheckForUpdates();
                            setLocalUpdateInfo(info);
                            return info.updateAvailable
                              ? `Update available: v${info.latestVersion}.`
                              : `Up to date on v${info.currentVersion}.`;
                          },
                          "Update check finished."
                        )
                      }
                    >
                      {busyId === "check-upd"
                        ? "Checking…"
                        : "Check for Updates"}
                    </button>
                  </div>

                  {updateDownloadProgress && (
                    <DownloadProgressStrip
                      label={`v${updateDownloadProgress.version}`}
                      percent={updateDownloadProgress.percent}
                      downloadedBytes={updateDownloadProgress.bytesDownloaded}
                      totalBytes={updateDownloadProgress.totalBytes}
                      bytesPerSec={updateDownloadProgress.bytesPerSec}
                      phase={updateDownloadProgress.phase}
                    />
                  )}

                  {localUpdateInfo && (
                    <div className="vh-update-box">
                      <div className="vh-setting-row">
                        <div className="vh-setting-copy">
                          <strong>{localUpdateInfo.releaseName}</strong>
                          <p className="vh-muted-copy">
                            {localUpdateInfo.releaseNotes}
                          </p>
                        </div>
                        <div className="vh-inline-actions">
                          {localUpdateInfo.updateAvailable &&
                            onApplyAndRelaunchUpdate && (
                              <button
                                type="button"
                                className="vh-pill-btn vh-pill-btn-primary"
                                disabled={busyId === "apply-upd"}
                                onClick={() =>
                                  void runAction(
                                    "apply-upd",
                                    async () => {
                                      const outcome =
                                        await onApplyAndRelaunchUpdate(
                                          localUpdateInfo
                                        );
                                      setApplyOutcome(outcome);
                                      return outcome.message;
                                    },
                                    "Update applied."
                                  )
                                }
                              >
                                {busyId === "apply-upd"
                                  ? "Updating…"
                                  : "Update & Relaunch"}
                              </button>
                            )}
                          {onDownloadUpdate && localUpdateInfo.assetDownloadUrl && (
                            <button
                              type="button"
                              className="vh-pill-btn"
                              disabled={busyId === "dl-upd"}
                              onClick={() =>
                                void runAction(
                                  "dl-upd",
                                  async () => {
                                    const bundle =
                                      await onDownloadUpdate(localUpdateInfo);
                                    setDownloadedBundle(bundle);
                                    return bundle.nextStepMessage;
                                  },
                                  "Update downloaded."
                                )
                              }
                            >
                              {busyId === "dl-upd"
                                ? "Downloading…"
                                : localUpdateInfo.updateAvailable
                                  ? `Download v${localUpdateInfo.latestVersion}`
                                  : "Download Bundle"}
                            </button>
                          )}
                        </div>
                      </div>
                      {applyOutcome && (
                        <div className="vh-field-stack" role="status">
                          <p className="vh-muted-copy">{applyOutcome.message}</p>
                          {applyOutcome.fallbackCommand && (
                            <div className="vh-field-stack">
                              <div className="vh-setting-row">
                                <span className="vh-micro-label">
                                  Fallback install command
                                </span>
                                <button
                                  type="button"
                                  className="vh-ghost-pill"
                                  onClick={() => {
                                    void navigator.clipboard
                                      ?.writeText(applyOutcome.fallbackCommand!)
                                      .then(() =>
                                        setNotice("Install command copied.")
                                      )
                                      .catch(() =>
                                        setNotice("Install command ready.")
                                      );
                                  }}
                                >
                                  Copy Command
                                </button>
                              </div>
                              <pre className="vh-code-snippet">
                                {applyOutcome.fallbackCommand}
                              </pre>
                            </div>
                          )}
                        </div>
                      )}
                      {localUpdateInfo.linuxUpdateCommand && (
                        <div className="vh-field-stack">
                          <span className="vh-micro-label">
                            Linux update command
                          </span>
                          <pre className="vh-code-snippet">
                            {localUpdateInfo.linuxUpdateCommand}
                          </pre>
                        </div>
                      )}
                      {downloadedBundle && (
                        <p className="vh-muted-copy">
                          Saved to <code>{downloadedBundle.filePath}</code> —{" "}
                          {downloadedBundle.nextStepMessage}
                        </p>
                      )}
                    </div>
                  )}
                </div>
              )}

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
                      onChange={(id) =>
                        void runAction(
                          "sel-ws",
                          () => onSelectWorkspace(id),
                          "Workspace switched."
                        )
                      }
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
                      className="vh-pill-btn"
                      disabled={!newWsName.trim() || busyId === "new-ws"}
                    >
                      Create
                    </button>
                  </form>
                </div>
              )}
            </div>
          )}
    </>
  );

  if (inline) {
    return (
      <section
        className="vh-settings-mainframe"
        role="dialog"
        aria-label="Settings"
      >
        <header className="vh-settings-header">
          <div>
            <h2>Settings</h2>
            <p className="vh-muted-copy">
              Models, skills, calendars, connectors, and desktop behavior.
            </p>
          </div>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close settings"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </header>

        <div className="vh-settings-mainframe-layout">
          {renderTabs()}
          <div className="vh-settings-body vh-settings-main">
            {notice && (
              <div className="vh-settings-notice" role="status">
                {notice}
              </div>
            )}
            {settingsContent}
          </div>
        </div>
      </section>
    );
  }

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
          <h2>Settings</h2>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close settings"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </header>

        {renderTabs()}

        {notice && (
          <div className="vh-settings-notice" role="status">
            {notice}
          </div>
        )}

        <div className="vh-settings-body">{settingsContent}</div>
      </div>
    </div>
  );
}
