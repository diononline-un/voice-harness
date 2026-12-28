import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ClientRecapModal } from "./components/ClientRecapModal";
import { CompanionPill } from "./components/CompanionPill";
import { DailyScrubView } from "./components/DailyScrubView";
import { ExportModal } from "./components/ExportModal";
import { GlassSelect } from "./components/GlassSelect";
import { HubDetailPanel } from "./components/HubDetailPanel";
import {
  IconBarChart,
  IconBell,
  IconBookmark,
  IconBrief,
  IconCalendar,
  IconChevronDown,
  IconClose,
  IconColumns,
  IconCopy,
  IconDownload,
  IconLock,
  IconMic,
  IconMore,
  IconNote,
  IconPanelLeft,
  IconPopOut,
  IconRadio,
  IconSearch,
  IconSend,
  IconSettings,
  IconSunMoon,
  IconTrash,
  VoiceHarnessLogo,
} from "./components/Icons";
import { ImportMediaModal } from "./components/ImportMediaModal";
import { LiveScratchpad } from "./components/LiveScratchpad";
import { MinimalCalendarView } from "./components/MinimalCalendarView";
import { MinimalSidebar } from "./components/MinimalSidebar";
import { PlayerWaveform } from "./components/PlayerWaveform";
import { ReviewView } from "./components/ReviewView";
import { RitualModal } from "./components/RitualModal";
import { SearchModal } from "./components/SearchModal";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";
import { SpeakerBar } from "./components/SpeakerBar";
import { TranscriptSurface } from "./components/TranscriptSurface";
import { VoiceyOverlay } from "./components/VoiceyOverlay";
import { playRecordStartChime, playRecordStopChime } from "./lib/chime";
import {
  appendTimestampMarkerToNotes,
  formatMarkerTimestamp,
  mergeLiveNotesAndMarkersForCapture,
  type CompanionActionPayload,
  type CompanionStatePayload,
  type LiveSessionMarker,
} from "./lib/companion";
import {
  formatBytesLabel,
  formatDurationMs,
  isTauriRuntime,
  vhIpc,
  type VhIpcClient,
} from "./lib/ipc";
import { attachMagneticHover } from "./lib/magnetic";
import type {
  AddWorkspaceContextSourceInput,
  AppUpdateInfo,
  AppearanceState,
  Area,
  AreaRetentionPolicy,
  AudioInputDevice,
  AudioOutputDevice,
  CallDetectionProposal,
  CaptureDetail,
  CaptureKind,
  CaptureSortRule,
  CaptureSummary,
  CaptureWorkbenchPrefs,
  ClientRecapDraft,
  CloudSttProvider,
  ConfirmMemoryCardInput,
  GitHubContextSnapshot,
  GroupedArchiveView,
  HarnessMemorySnapshot,
  HarnessSkillsSnapshot,
  IngestMediaRequest,
  ListenerConfig,
  LiveContextCard,
  LlmSettingsSnapshot,
  LocalLlmDownloadProgress,
  LocalLlmStatusSnapshot,
  McpConnectorStatus,
  ModelDownloadProgress,
  NativeRuntimeStatus,
  NotionConnectorConfig,
  NotionParentKind,
  PolishProfileSummary,
  PrivateNoteRecord,
  PseudonymizeResult,
  RecordingSessionStatus,
  RitualEntryRecord,
  RitualKind,
  SearchHit,
  SetupProfileMode,
  SkillStatus,
  SkillsPrefs,
  SyncStatusSnapshot,
  TranscriptionEngineSnapshot,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  UpdateDownloadProgress,
  UpsertHarnessSkillInput,
  UpsertHarnessVocabInput,
  UpsertPersonInput,
  UpsertProjectInput,
  VirtualOutputStatus,
  VoiceyCompanionPrefs,
  WaylandKeybindSnippets,
  WeeklyReviewSnapshot,
  WorkbenchBootstrap,
  WorkspaceHubSnapshot,
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "./types";

export interface AppProps {
  client?: VhIpcClient;
  initialView?: AppMode;
}

export type AppMode = "home" | "scrub" | "review" | "notes" | "calendar" | "split";
type NoteLens = "notes" | "transcript" | "private";

function defaultLensForCapture(detail: CaptureDetail): NoteLens {
  const hasNotes = (detail.meetingNotesMd ?? "").trim().length > 0;
  const hasPolish = detail.polishOutputs.length > 0;
  return hasNotes || hasPolish ? "notes" : "transcript";
}

function extractUserNotePhrases(notesMd: string): string[] {
  return notesMd
    .split("\n")
    .map((line) => line.replace(/^\s*([-*•]|\d+\.|#+)\s*/, "").trim().toLowerCase())
    .filter((line) => line.length >= 4);
}

function isUserAuthoredLine(lineText: string, userPhrases: string[]): boolean {
  if (userPhrases.length === 0) return false;
  const clean = lineText.replace(/\*\*/g, "").trim().toLowerCase();
  if (clean.length < 4) return false;
  for (const phrase of userPhrases) {
    if (clean.includes(phrase) || phrase.includes(clean)) return true;
    const words = phrase.split(/\s+/).filter((w) => w.length >= 4);
    if (words.length >= 2) {
      const hits = words.filter((w) => clean.includes(w)).length;
      if (hits / words.length >= 0.6) return true;
    }
  }
  return false;
}

function renderInlineBold(text: string): React.ReactNode {
  const parts = text.split(/(\*\*[^*]+\*\*)/g);
  if (parts.length === 1) return text;
  return parts.map((part, idx) => {
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return <strong key={idx}>{part.slice(2, -2)}</strong>;
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

function renderEnhancedMarkdown(
  contentMd: string,
  userNotesMd: string
): React.ReactNode {
  const userPhrases = extractUserNotePhrases(userNotesMd);
  const lines = contentMd.split("\n");
  const nodes: React.ReactNode[] = [];
  lines.forEach((rawLine, idx) => {
    const trimmed = rawLine.trim();
    if (!trimmed) return;
    if (/^#{1,3}\s+/.test(trimmed)) {
      const heading = trimmed.replace(/^#{1,3}\s+/, "");
      nodes.push(
        <h4 key={idx} className="vh-enhanced-heading">
          {renderInlineBold(heading)}
        </h4>
      );
      return;
    }
    const isBullet = /^([-*•]|\d+\.)\s+/.test(trimmed);
    const body = isBullet ? trimmed.replace(/^([-*•]|\d+\.)\s+/, "") : trimmed;
    const authoredByUser = isUserAuthoredLine(body, userPhrases);
    const toneClass = authoredByUser
      ? "vh-enhanced-line-user"
      : "vh-enhanced-line-ai";
    nodes.push(
      <p
        key={idx}
        className={isBullet ? `vh-enhanced-bullet ${toneClass}` : toneClass}
        data-provenance={authoredByUser ? "user" : "ai"}
      >
        {renderInlineBold(body)}
      </p>
    );
  });
  return nodes;
}

const DEFAULT_APPEARANCE: AppearanceState = {
  theme: "smoke-glass",
  accent: "cobalt",
  tileOpacity: 0.72,
  glassBlur: 22,
  customCss: "",
  themeCssPath: "~/.config/voice-harness/theme.css",
};

const DEFAULT_RECORDING: RecordingSessionStatus = {
  state: "idle",
  sessionId: null,
  workspaceId: null,
  title: null,
  elapsedMs: 0,
  micLevel: 0,
  appLevel: 0,
  micSilentSecs: 0,
  appSilentSecs: 0,
  captureKind: "Capture-Single",
  selectedStreams: [],
  targetArea: "Unsorted",
  targetSubArea: null,
  matchedRuleLabel: null,
};

const DEFAULT_PREFS: CaptureWorkbenchPrefs = {
  autoMeetingMonitor: false,
  autoStartOnRuleMatch: false,
  copyDictationToClipboard: false,
  preferredMicDeviceId: null,
  autoWrapMeetings: true,
  minimizeToTrayOnClose: true,
  launchAtLogin: false,
  autoTagOnTranscribe: true,
};

function applyCustomCssToDom(customCss: string): void {
  let styleEl = document.getElementById(
    "vh-user-theme-css"
  ) as HTMLStyleElement | null;
  if (!styleEl) {
    styleEl = document.createElement("style");
    styleEl.id = "vh-user-theme-css";
    document.head.appendChild(styleEl);
  }
  styleEl.textContent = customCss;
}

function applyAppearanceToDom(appearance: AppearanceState): void {
  const root = document.documentElement;
  root.dataset.theme = appearance.theme;
  root.dataset.accent = appearance.accent;
  root.style.setProperty("--tile-opacity", String(appearance.tileOpacity));
  root.style.setProperty("--glass-blur", `${appearance.glassBlur}px`);
  applyCustomCssToDom(appearance.customCss);
}

function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatRecordedDateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, {
    day: "2-digit",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function flattenArchive(archive: GroupedArchiveView | null): CaptureSummary[] {
  if (!archive) return [];
  if (archive.sortedCaptures && archive.sortedCaptures.length > 0) {
    return archive.sortedCaptures;
  }
  const seen = new Set<string>();
  const out: CaptureSummary[] = [];
  const add = (items: CaptureSummary[]) => {
    for (const c of items) {
      if (!seen.has(c.id)) {
        seen.add(c.id);
        out.push(c);
      }
    }
  };
  add(archive.pinned);
  for (const g of archive.historyGroups) add(g.captures);
  for (const f of archive.folders) add(f.captures);
  return out;
}

export function App({
  client = vhIpc,
  initialView = "home",
}: AppProps): React.ReactElement {
  const [mode, setMode] = useState<AppMode>(initialView);
  const [loading, setLoading] = useState(true);
  const [modelWarmStatus, setModelWarmStatus] = useState<string>("Checking local model…");

  const [workspaces, setWorkspaces] = useState<WorkspaceSummary[]>([]);
  const [activeWorkspaceId, setActiveWorkspaceId] = useState<string>("");
  const [archive, setArchive] = useState<GroupedArchiveView | null>(null);
  const [activeCapture, setActiveCapture] = useState<CaptureDetail | null>(null);
  const [mediaStreamUrl, setMediaStreamUrl] = useState<string | null>(null);
  const [appearance, setAppearance] = useState<AppearanceState>(DEFAULT_APPEARANCE);

  const [recordingStatus, setRecordingStatus] =
    useState<RecordingSessionStatus>(DEFAULT_RECORDING);
  const [capturePrefs, setCapturePrefs] =
    useState<CaptureWorkbenchPrefs>(DEFAULT_PREFS);
  const [audioInputDevices, setAudioInputDevices] = useState<AudioInputDevice[]>([]);
  const [audioOutputDevices, setAudioOutputDevices] = useState<AudioOutputDevice[]>([]);
  const [virtualOutputStatus, setVirtualOutputStatus] =
    useState<VirtualOutputStatus | null>(null);
  const [syncStatus, setSyncStatus] = useState<SyncStatusSnapshot | null>(null);
  const [retentionPolicies, setRetentionPolicies] = useState<AreaRetentionPolicy[]>([]);
  const [chimeEnabled, setChimeEnabled] = useState<boolean>(() => {
    try {
      const saved = window.localStorage.getItem("vh-chime-enabled");
      return saved === null ? true : saved !== "false";
    } catch {
      return true;
    }
  });
  const [isTranscribing, setIsTranscribing] = useState(false);

  const [transcription, setTranscription] =
    useState<TranscriptionEngineSnapshot | null>(null);
  const [calendar, setCalendar] = useState<UpcomingCalendarSnapshot | null>(null);
  const [notionConfig, setNotionConfig] = useState<NotionConnectorConfig | null>(null);
  const [mcpStatus, setMcpStatus] = useState<McpConnectorStatus | null>(null);
  const [llmSettings, setLlmSettings] = useState<LlmSettingsSnapshot | null>(null);
  const [tracking, setTracking] = useState<WorkspaceTrackingSnapshot | null>(null);
  const [hub, setHub] = useState<WorkspaceHubSnapshot | null>(null);
  const [listenerConfig, setListenerConfig] = useState<ListenerConfig | null>(null);
  const [localLlmStatus, setLocalLlmStatus] =
    useState<LocalLlmStatusSnapshot | null>(null);

  // v1.6: Review Mode, Rituals, GitHub Context, Voicey Companion & Updater
  const [weeklyReview, setWeeklyReview] = useState<WeeklyReviewSnapshot | null>(
    null
  );
  const [reviewPeriodDays, setReviewPeriodDays] = useState<number>(7);
  const [ritualModalKind, setRitualModalKind] = useState<RitualKind | null>(null);
  const [ritualEntries, setRitualEntries] = useState<RitualEntryRecord[]>([]);
  const [githubContext, setGithubContext] =
    useState<GitHubContextSnapshot | null>(null);
  const [voiceyPrefs, setVoiceyPrefs] = useState<VoiceyCompanionPrefs | null>(
    null
  );
  const [liveContextCards, setLiveContextCards] = useState<LiveContextCard[]>([]);
  const [appUpdateInfo, setAppUpdateInfo] = useState<AppUpdateInfo | null>(null);

  // v1.7: Download progress streams, Self-Improving Skills, Wayland snippets & Hybrid Notes
  const [updateDownloadProgress, setUpdateDownloadProgress] =
    useState<UpdateDownloadProgress | null>(null);
  const [localLlmDownloadProgress, setLocalLlmDownloadProgress] =
    useState<LocalLlmDownloadProgress | null>(null);
  const [asrDownloadProgress, setAsrDownloadProgress] =
    useState<ModelDownloadProgress | null>(null);
  const [skillsSnapshot, setSkillsSnapshot] =
    useState<HarnessSkillsSnapshot | null>(null);
  const [harnessMemory, setHarnessMemory] =
    useState<HarnessMemorySnapshot | null>(null);
  const [waylandKeybindSnippets, setWaylandKeybindSnippets] =
    useState<WaylandKeybindSnippets | null>(null);
  const [polishProfiles, setPolishProfiles] = useState<PolishProfileSummary[]>([]);
  const [selectedPolishProfileId, setSelectedPolishProfileId] = useState<string>("");
  const [activePolishOutputId, setActivePolishOutputId] = useState<string | null>(null);
  const [noteLens, setNoteLens] = useState<NoteLens>("transcript");
  const [meetingNotesDraft, setMeetingNotesDraft] = useState("");
  const [meetingNotesSaving, setMeetingNotesSaving] = useState(false);
  const meetingNotesTimerRef = useRef<number | null>(null);
  const dirtyMeetingNotesRef = useRef<{ captureId: string; draft: string } | null>(
    null
  );
  const pendingBlockEditsRef = useRef<
    Map<string, { captureId: string; text: string; timer: number }>
  >(new Map());
  const openReqSeqRef = useRef(0);
  const stoppingRef = useRef(false);
  const togglingGlassRef = useRef(false);
  const activeCaptureIdRef = useRef<string | null>(null);
  const activeWorkspaceIdRef = useRef<string>("");
  activeWorkspaceIdRef.current = activeWorkspaceId;

  // v1.8: Live quick mic switch, Pre-Call Brief strip, Retroactive Calendar chip & 6s Undo delete
  const [quickMicOpen, setQuickMicOpen] = useState(false);
  const [preCallExpanded, setPreCallExpanded] = useState(false);
  const [dismissedRetroCalIds, setDismissedRetroCalIds] = useState<
    Record<string, boolean>
  >({});
  const [eventAttendeesByCapture, setEventAttendeesByCapture] = useState<
    Record<string, string[]>
  >({});
  const pendingDeleteRef = useRef<{
    id: string;
    title: string;
    timer: number;
  } | null>(null);
  const [pendingDeletedIds, setPendingDeletedIds] = useState<Set<string>>(
    () => new Set()
  );
  const [undoDeleteBanner, setUndoDeleteBanner] = useState<{
    id: string;
    title: string;
  } | null>(null);

  // In-note Ctrl+F transcript find state
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findMatchIndex, setFindMatchIndex] = useState(0);
  const findInputRef = useRef<HTMLInputElement | null>(null);

  // Smart Copy popover
  const [copyMenuOpen, setCopyMenuOpen] = useState(false);
  const copyMenuRef = useRef<HTMLDivElement | null>(null);

  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);
  const [selectedPersonId, setSelectedPersonId] = useState<string | null>(null);

  // Fellow-style blurred Private Notes & Firewalled Client Recap
  const [privateNote, setPrivateNote] = useState<PrivateNoteRecord | null>(null);
  const [privateNoteDraft, setPrivateNoteDraft] = useState("");
  const [privateNoteRevealed, setPrivateNoteRevealed] = useState(false);
  const [recapModalOpen, setRecapModalOpen] = useState(false);
  const [recapDraft, setRecapDraft] = useState<ClientRecapDraft | null>(null);
  const [pseudonymizedDraft, setPseudonymizedDraft] =
    useState<PseudonymizeResult | null>(null);
  const [recapLoading, setRecapLoading] = useState(false);

  // Always-On Call Listener Banner
  const [callProposal, setCallProposal] = useState<CallDetectionProposal | null>(
    null
  );
  const [callCountdown, setCallCountdown] = useState<number>(0);
  const dismissedCallKeyRef = useRef<string | null>(null);
  const notifiedCallKeyRef = useRef<string | null>(null);

  // Contextual Companion Pill, Detachable Live Scratchpad & Live Timestamp Markers (v2.1)
  const [liveScratchpadOpen, setLiveScratchpadOpen] = useState(false);
  const [companionPillDismissed, setCompanionPillDismissed] = useState(false);
  const [liveSessionNotes, setLiveSessionNotes] = useState("");
  const [liveSessionPrivateNote, setLiveSessionPrivateNote] = useState("");
  const [liveSessionMarkers, setLiveSessionMarkers] = useState<LiveSessionMarker[]>([]);
  const activeSessionPreparedCaptureIdRef = useRef<string | null>(null);
  const liveSessionNotesRef = useRef("");
  const liveSessionPrivateNoteRef = useRef("");
  const liveSessionMarkersRef = useRef<LiveSessionMarker[]>([]);
  liveSessionNotesRef.current = liveSessionNotes;
  liveSessionPrivateNoteRef.current = liveSessionPrivateNote;
  liveSessionMarkersRef.current = liveSessionMarkers;

  const [sortRules, setSortRules] = useState<CaptureSortRule[]>([]);
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    try {
      const v = Number(window.localStorage.getItem("vh-sidebar-width"));
      return Number.isFinite(v) && v >= 220 && v <= 460 ? v : 300;
    } catch {
      return 300;
    }
  });
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [splitCalendarWidth, setSplitCalendarWidth] = useState<number>(() => {
    try {
      const v = Number(window.localStorage.getItem("vh-split-cal-width"));
      return Number.isFinite(v) && v >= 320 && v <= 560 ? v : 400;
    } catch {
      return 400;
    }
  });
  const [splitDragging, setSplitDragging] = useState(false);

  const [customFolders, setCustomFolders] = useState<string[]>(() => {
    try {
      const saved = window.localStorage.getItem("vh-custom-folders");
      return saved ? (JSON.parse(saved) as string[]) : [];
    } catch {
      return [];
    }
  });
  const [knownSpeakersByCapture, setKnownSpeakersByCapture] = useState<
    Record<string, string[]>
  >({});

  // Playback & note actions state
  const [currentTimeMs, setCurrentTimeMs] = useState(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [speakerFilterId, setSpeakerFilterId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [editingFolder, setEditingFolder] = useState(false);
  const [folderDraft, setFolderDraft] = useState("");
  const [tagDraft, setTagDraft] = useState("");
  const [editingTitle, setEditingTitle] = useState(false);
  const [titleDraft, setTitleDraft] = useState("");
  const [noteMenuOpen, setNoteMenuOpen] = useState(false);
  const [confirmDeleteNote, setConfirmDeleteNote] = useState(false);
  const noteMenuRef = useRef<HTMLDivElement | null>(null);
  const focusCanvasRef = useRef<HTMLElement | null>(null);

  // Modals & inline mainframe settings
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsReturnToHome, setSettingsReturnToHome] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("models");
  const [searchOpen, setSearchOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);

  const openSettings = useCallback(
    (tab: SettingsTab = "models") => {
      setSettingsTab(tab);
      if (mode === "home") {
        setSettingsReturnToHome(true);
        setMode("notes");
      } else {
        setSettingsReturnToHome(false);
      }
      setSettingsOpen(true);
    },
    [mode]
  );

  const closeSettings = useCallback(() => {
    setSettingsOpen(false);
    if (settingsReturnToHome) {
      setSettingsReturnToHome(false);
      setMode("home");
    }
  }, [settingsReturnToHome]);

  const navigateToMode = useCallback((nextMode: AppMode) => {
    setSettingsOpen(false);
    setSettingsReturnToHome(false);
    setMode(nextMode);
  }, []);

  const toastTimerRef = useRef<number | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  const handleToggleChime = useCallback((enabled: boolean) => {
    setChimeEnabled(enabled);
    try {
      window.localStorage.setItem("vh-chime-enabled", String(enabled));
    } catch {
      // ignore storage errors
    }
  }, []);

  const updateModelWarmStatusFromSnap = useCallback(
    (
      trSnap: TranscriptionEngineSnapshot | null,
      warmed?: NativeRuntimeStatus | null
    ) => {
      const hasRuntime = trSnap?.runtime?.installed ?? false;
      const readyAsr = trSnap?.models.find(
        (m) => m.role === "asr" && m.availability !== "downloadable"
      );
      if (!hasRuntime || !readyAsr) {
        setModelWarmStatus("Setup needed · Choose speech model");
        return;
      }
      const selectedModel =
        trSnap?.models.find(
          (m) =>
            m.id === trSnap.workspaceDefault.localModelId &&
            m.availability !== "downloadable"
        ) ?? readyAsr;
      const loadedBackend =
        warmed?.loadedBackend ?? trSnap?.runtime?.loadedBackend ?? null;
      if (loadedBackend) {
        const accel = loadedBackend.toLowerCase().includes("vulkan")
          ? "Local GPU ready"
          : "Local CPU ready";
        setModelWarmStatus(`${selectedModel.displayName} · ${accel}`);
      } else {
        setModelWarmStatus(`${selectedModel.displayName} ready`);
      }
    },
    []
  );

  // Attach global magnetic hover effect once
  useEffect(() => attachMagneticHover(document), []);

  // Suppress WebKitGTK raw right-click ("Reload") everywhere except editable fields
  useEffect(() => {
    const onContextMenu = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable ||
          Boolean(target.closest?.('input, textarea, [contenteditable="true"]')))
      ) {
        return;
      }
      e.preventDefault();
    };
    window.addEventListener("contextmenu", onContextMenu);
    return () => window.removeEventListener("contextmenu", onContextMenu);
  }, []);

  // Live-reload custom ~/.config/voice-harness/theme.css into DOM
  useEffect(() => {
    let active = true;
    let unsub: (() => void) | null = null;
    void client
      .subscribeThemeCss((newCss) => {
        if (!active) return;
        applyCustomCssToDom(newCss);
        setAppearance((prev) => ({ ...prev, customCss: newCss }));
      })
      .then((fn) => {
        if (active) {
          unsub = fn;
        } else {
          fn();
        }
      })
      .catch(() => {
        // non-Tauri preview or unsupported event bridge
      });
    return () => {
      active = false;
      if (unsub) unsub();
    };
  }, [client]);

  // Clear pending debounce timers and commit any pending note deletion on unmount
  useEffect(() => {
    return () => {
      if (meetingNotesTimerRef.current) {
        window.clearTimeout(meetingNotesTimerRef.current);
        meetingNotesTimerRef.current = null;
      }
      for (const pending of pendingBlockEditsRef.current.values()) {
        window.clearTimeout(pending.timer);
      }
      pendingBlockEditsRef.current.clear();
      const pendingDel = pendingDeleteRef.current;
      if (pendingDel) {
        window.clearTimeout(pendingDel.timer);
        pendingDeleteRef.current = null;
        void client.deleteCapture(pendingDel.id).catch(() => {});
      }
    };
  }, [client]);

  // Reset main scroll container when switching primary workspace views or inline settings
  useEffect(() => {
    if (focusCanvasRef.current) {
      focusCanvasRef.current.scrollTop = 0;
    }
  }, [mode, settingsOpen]);

  // Close Note overflow menu & Smart Copy menu on click-outside / Escape
  useEffect(() => {
    if (!noteMenuOpen && !copyMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (
        noteMenuOpen &&
        noteMenuRef.current &&
        !noteMenuRef.current.contains(e.target as Node)
      ) {
        setNoteMenuOpen(false);
        setConfirmDeleteNote(false);
      }
      if (
        copyMenuOpen &&
        copyMenuRef.current &&
        !copyMenuRef.current.contains(e.target as Node)
      ) {
        setCopyMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setNoteMenuOpen(false);
        setConfirmDeleteNote(false);
        setCopyMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [noteMenuOpen, copyMenuOpen]);

  // Quiet startup auto-update check (non-blocking, swallows offline errors)
  useEffect(() => {
    let cancelled = false;
    void client
      .checkForAppUpdate()
      .then((info) => {
        if (!cancelled) setAppUpdateInfo(info);
      })
      .catch(() => {
        // offline or network error: stay silent
      });
    return () => {
      cancelled = true;
    };
  }, [client]);

  // Subscribe to Tauri download progress events when running in desktop shell
  useEffect(() => {
    const isTauri =
      typeof window !== "undefined" &&
      ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);
    if (!isTauri) return;
    let active = true;
    const unsubs: Array<() => void> = [];
    void import("@tauri-apps/api/event")
      .then(async ({ listen }) => {
        if (!active) return;
        const u1 = await listen<UpdateDownloadProgress>(
          "vh://update-download-progress",
          (ev) => {
            if (active) setUpdateDownloadProgress(ev.payload);
          }
        );
        const u2 = await listen<LocalLlmDownloadProgress>(
          "vh://local-llm-download-progress",
          (ev) => {
            if (active) setLocalLlmDownloadProgress(ev.payload);
          }
        );
        const u3 = await listen<ModelDownloadProgress>(
          "vh://model-download-progress",
          (ev) => {
            if (active) setAsrDownloadProgress(ev.payload);
          }
        );
        if (!active) {
          u1();
          u2();
          u3();
        } else {
          unsubs.push(u1, u2, u3);
        }
      })
      .catch(() => {
        // non-Tauri preview
      });
    return () => {
      active = false;
      for (const un of unsubs) un();
    };
  }, []);

  const handleResizeSidebar = useCallback((nextPx: number) => {
    setSidebarWidth(nextPx);
    try {
      window.localStorage.setItem("vh-sidebar-width", String(nextPx));
    } catch {
      // ignore storage errors
    }
  }, []);

  const handleSplitResizePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = splitCalendarWidth;
    setSplitDragging(true);
    const onMove = (ev: PointerEvent) => {
      const next = Math.max(320, Math.min(560, Math.round(startW - (ev.clientX - startX))));
      setSplitCalendarWidth(next);
      try {
        window.localStorage.setItem("vh-split-cal-width", String(next));
      } catch {
        // ignore storage errors
      }
    };
    const onUp = () => {
      setSplitDragging(false);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const flushBlockTextEdit = useCallback(
    async (blockId: string) => {
      const pending = pendingBlockEditsRef.current.get(blockId);
      if (!pending) return;
      window.clearTimeout(pending.timer);
      pendingBlockEditsRef.current.delete(blockId);
      try {
        const saved = await client.updateTranscriptBlockText(
          blockId,
          pending.text
        );
        setActiveCapture((prev) =>
          prev && prev.id === pending.captureId
            ? {
                ...prev,
                blocks: prev.blocks.map((b) =>
                  b.id === saved.id
                    ? {
                        ...saved,
                        text: pendingBlockEditsRef.current.has(blockId)
                          ? b.text
                          : saved.text,
                      }
                    : b
                ),
              }
            : prev
        );
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not save transcript edit"
        );
      }
    },
    [client, showToast]
  );

  const flushAllPendingBlockEdits = useCallback(async () => {
    const ids = Array.from(pendingBlockEditsRef.current.keys());
    if (ids.length === 0) return;
    await Promise.all(ids.map((id) => flushBlockTextEdit(id)));
  }, [flushBlockTextEdit]);

  const handleUpdateBlockText = useCallback(
    (blockId: string, nextText: string) => {
      const captureId = activeCaptureIdRef.current;
      if (!captureId) return;
      setActiveCapture((prev) =>
        prev && prev.id === captureId
          ? {
              ...prev,
              blocks: prev.blocks.map((b) =>
                b.id === blockId ? { ...b, text: nextText } : b
              ),
            }
          : prev
      );
      const existing = pendingBlockEditsRef.current.get(blockId);
      if (existing) {
        window.clearTimeout(existing.timer);
      }
      const timer = window.setTimeout(() => {
        void flushBlockTextEdit(blockId);
      }, 400);
      pendingBlockEditsRef.current.set(blockId, {
        captureId,
        text: nextText,
        timer,
      });
    },
    [flushBlockTextEdit]
  );

  const openCapture = useCallback(
    async (captureId: string, jumpMs = 0, lensOverride?: NoteLens) => {
      const reqSeq = ++openReqSeqRef.current;
      const isSameCapture = activeCaptureIdRef.current === captureId;
      if (meetingNotesTimerRef.current) {
        window.clearTimeout(meetingNotesTimerRef.current);
        meetingNotesTimerRef.current = null;
      }
      const dirtyNotes = dirtyMeetingNotesRef.current;
      if (dirtyNotes) {
        dirtyMeetingNotesRef.current = null;
        await client
          .updateCaptureMeetingNotes(dirtyNotes.captureId, dirtyNotes.draft)
          .catch(() => {});
      }
      await flushAllPendingBlockEdits();
      if (openReqSeqRef.current !== reqSeq) return;

      const detail = await client.getCaptureDetail(captureId);
      if (openReqSeqRef.current !== reqSeq) return;

      activeCaptureIdRef.current = detail.id;
      setActiveCapture(detail);
      setCurrentTimeMs(jumpMs);
      setIsPlaying(false);
      setSpeakerFilterId(null);
      setEditingTitle(false);
      setNoteMenuOpen(false);
      setCopyMenuOpen(false);
      setConfirmDeleteNote(false);
      setPrivateNoteRevealed(false);
      setPreCallExpanded(false);
      setMeetingNotesDraft(detail.meetingNotesMd ?? "");
      setMeetingNotesSaving(false);
      setActivePolishOutputId(detail.polishOutputs[0]?.id ?? null);
      if (detail.polishOutputs[0]?.profileId) {
        setSelectedPolishProfileId(detail.polishOutputs[0].profileId);
      }
      if (lensOverride) {
        setNoteLens(lensOverride);
      } else if (!isSameCapture) {
        setNoteLens(defaultLensForCapture(detail));
        setFindOpen(false);
        setFindQuery("");
        setFindMatchIndex(0);
      }
      setKnownSpeakersByCapture((prev) => ({
        ...prev,
        [detail.id]: detail.speakers.filter((s) => !s.isSelf).map((s) => s.name),
      }));
      const [url, pNote] = await Promise.all([
        client.getMediaStreamUrl(captureId).catch(() => null),
        client.getPrivateNote(captureId).catch(() => ({
          captureId,
          contentMd: "",
          updatedAt: null,
        })),
      ]);
      if (openReqSeqRef.current !== reqSeq) return;
      setMediaStreamUrl(url);
      setPrivateNote(pNote);
      setPrivateNoteDraft(pNote.contentMd);
    },
    [client, flushAllPendingBlockEdits]
  );

  const refreshSkills = useCallback(
    async (wsId: string) => {
      const snap = await client.listHarnessSkills(wsId).catch(() => null);
      if (snap) setSkillsSnapshot(snap);
      return snap;
    },
    [client]
  );

  const refreshHarnessMemory = useCallback(
    async (wsId: string) => {
      const snap = await client.getHarnessMemorySnapshot(wsId).catch(() => null);
      if (snap) setHarnessMemory(snap);
      return snap;
    },
    [client]
  );

  const refreshActiveCaptureIfHealed = useCallback(
    async (healedCaptureIds?: string[] | null) => {
      const currentId = activeCaptureIdRef.current;
      if (!currentId || !healedCaptureIds?.includes(currentId)) return;
      const detail = await client.getCaptureDetail(currentId).catch(() => null);
      if (detail && activeCaptureIdRef.current === detail.id) {
        setActiveCapture((prev) =>
          prev && prev.id === detail.id ? detail : prev
        );
      }
    },
    [client]
  );

  const refreshArchive = useCallback(
    async (wsId: string, rules: CaptureSortRule[] = sortRules) => {
      const next = await client.listGroupedArchive({
        workspaceId: wsId,
        sortRules: rules.length > 0 ? rules : undefined,
      });
      setArchive(next);
      return next;
    },
    [client, sortRules]
  );

  const refreshHub = useCallback(
    async (wsId: string) => {
      const next = await client.getWorkspaceHub(wsId).catch(() => null);
      if (next) setHub(next);
      return next;
    },
    [client]
  );

  const refreshWeeklyReview = useCallback(
    async (wsId: string, days: number = reviewPeriodDays) => {
      const snap = await client.getWeeklyReview(wsId, days).catch(() => null);
      if (snap) setWeeklyReview(snap);
      return snap;
    },
    [client, reviewPeriodDays]
  );

  const refreshAuxiliary = useCallback(
    async (wsId: string, capId?: string | null) => {
      const [
        tr,
        cal,
        notion,
        mcp,
        llm,
        trk,
        prefs,
        devices,
        policies,
        hubSnap,
        lstCfg,
        localLlm,
        ghSnap,
        vPrefs,
        revSnap,
        ritList,
        skillsSnap,
        memSnap,
        waylandSnips,
        profiles,
        outDevices,
        voStatus,
        syncSnap,
      ] = await Promise.all([
        client.getTranscriptionEngineSnapshot(wsId, capId).catch(() => null),
        client.listCalendarView(wsId, 7, false).catch(() => null),
        client.getNotionConfig().catch(() => null),
        client.getMcpConnectorStatus().catch(() => null),
        client.listLlmProviders().catch(() => null),
        client.getTrackingSnapshot(wsId, capId).catch(() => null),
        client.getCaptureWorkbenchPrefs().catch(() => DEFAULT_PREFS),
        client.listAudioInputDevices().catch(() => []),
        client.listRetentionPolicies(wsId).catch(() => []),
        client.getWorkspaceHub(wsId).catch(() => null),
        client.getListenerConfig().catch(() => null),
        client.getLocalLlmStatus().catch(() => null),
        client.getGithubContextSnapshot(wsId).catch(() => null),
        client.getVoiceyPrefs().catch(() => null),
        client.getWeeklyReview(wsId, reviewPeriodDays).catch(() => null),
        client.listRitualEntries(wsId, 15).catch(() => []),
        client.listHarnessSkills(wsId).catch(() => null),
        client.getHarnessMemorySnapshot(wsId).catch(() => null),
        client.getWaylandDictateKeybindSnippets().catch(() => null),
        client.listPolishProfiles(wsId).catch(() => []),
        client.listAudioOutputDevices().catch(() => []),
        client.getVirtualOutputStatus().catch(() => null),
        client.getSyncStatus(wsId).catch(() => null),
      ]);
      if (tr) setTranscription(tr);
      if (cal) setCalendar(cal);
      if (notion) setNotionConfig(notion);
      if (mcp) setMcpStatus(mcp);
      if (llm) setLlmSettings(llm);
      if (trk) setTracking(trk);
      if (hubSnap) setHub(hubSnap);
      if (lstCfg) setListenerConfig(lstCfg);
      if (localLlm) setLocalLlmStatus(localLlm);
      if (ghSnap) setGithubContext(ghSnap);
      if (vPrefs) setVoiceyPrefs(vPrefs);
      if (revSnap) setWeeklyReview(revSnap);
      if (skillsSnap) setSkillsSnapshot(skillsSnap);
      if (memSnap) setHarnessMemory(memSnap);
      if (waylandSnips) setWaylandKeybindSnippets(waylandSnips);
      if (profiles.length > 0) {
        setPolishProfiles(profiles);
        setSelectedPolishProfileId((prev) => prev || profiles[0].id);
      }
      setRitualEntries(ritList);
      setCapturePrefs(prefs);
      setAudioInputDevices(devices);
      setAudioOutputDevices(outDevices);
      if (voStatus) setVirtualOutputStatus(voStatus);
      if (syncSnap) setSyncStatus(syncSnap);
      setRetentionPolicies(policies);
      return tr;
    },
    [client, reviewPeriodDays]
  );

  const applyWorkspaceSwitch = useCallback(
    async (boot: WorkbenchBootstrap) => {
      await flushAllPendingBlockEdits();
      if (meetingNotesTimerRef.current) {
        window.clearTimeout(meetingNotesTimerRef.current);
        meetingNotesTimerRef.current = null;
      }
      const dirtyNotes = dirtyMeetingNotesRef.current;
      if (dirtyNotes) {
        dirtyMeetingNotesRef.current = null;
        await client
          .updateCaptureMeetingNotes(dirtyNotes.captureId, dirtyNotes.draft)
          .catch(() => {});
      }
      setWorkspaces(boot.workspaces);
      setActiveWorkspaceId(boot.activeWorkspaceId);
      setArchive(boot.archive);
      setSelectedProjectId(null);
      setSelectedPersonId(null);
      setSpeakerFilterId(null);
      setFindOpen(false);
      setFindQuery("");
      setFindMatchIndex(0);
      setEditingTitle(false);
      setEditingFolder(false);
      setNoteMenuOpen(false);
      setCopyMenuOpen(false);
      setConfirmDeleteNote(false);
      if (boot.polishProfiles && boot.polishProfiles.length > 0) {
        setPolishProfiles(boot.polishProfiles);
        setSelectedPolishProfileId(boot.polishProfiles[0].id);
      }
      if (boot.activeCapture) {
        await openCapture(boot.activeCapture.id);
      } else {
        openReqSeqRef.current += 1;
        activeCaptureIdRef.current = null;
        setActiveCapture(null);
        setMediaStreamUrl(null);
        setPrivateNote(null);
        setPrivateNoteDraft("");
        setPrivateNoteRevealed(false);
        setMeetingNotesDraft("");
        setMeetingNotesSaving(false);
        setActivePolishOutputId(null);
        setCurrentTimeMs(0);
        setIsPlaying(false);
      }
      const trSnap = await refreshAuxiliary(
        boot.activeWorkspaceId,
        boot.activeCapture?.id
      );
      if (trSnap) updateModelWarmStatusFromSnap(trSnap);
    },
    [
      client,
      flushAllPendingBlockEdits,
      openCapture,
      refreshAuxiliary,
      updateModelWarmStatusFromSnap,
    ]
  );

  // Refresh archive, hub, and sync status when remote encrypted sync segments arrive
  useEffect(() => {
    if (!activeWorkspaceId) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    void client
      .subscribeSyncUpdated(() => {
        if (!active) return;
        void refreshArchive(activeWorkspaceId);
        void refreshHub(activeWorkspaceId);
        void client
          .getSyncStatus(activeWorkspaceId)
          .then((snap) => {
            if (active && snap) setSyncStatus(snap);
          })
          .catch(() => {});
      })
      .then((fn) => {
        if (!active) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, [activeWorkspaceId, client, refreshArchive, refreshHub]);

  // Sub-5ms local live context scan for Voicey Companion
  useEffect(() => {
    if (!activeWorkspaceId || !voiceyPrefs?.enabled) {
      setLiveContextCards([]);
      return;
    }
    if (!activeCapture) return;
    let cancelled = false;
    const text = [
      activeCapture.title,
      ...activeCapture.blocks.map((b) => b.text),
    ].join(" ");
    const attendees = Array.from(
      new Set([
        ...activeCapture.speakers.filter((s) => !s.isSelf).map((s) => s.name),
        ...(eventAttendeesByCapture[activeCapture.id] ?? []),
      ])
    );
    void client
      .matchLiveContextForText(
        activeWorkspaceId,
        text,
        attendees,
        null,
        activeCapture.id
      )
      .then((cards) => {
        if (!cancelled) setLiveContextCards(cards);
      })
      .catch(() => {
        // ignore live match errors
      });
    return () => {
      cancelled = true;
    };
  }, [
    activeWorkspaceId,
    activeCapture,
    eventAttendeesByCapture,
    githubContext,
    voiceyPrefs?.enabled,
    client,
  ]);

  const handlePushCommitmentToCalendar = useCallback(
    async (commitmentId: string) => {
      const res = await client.pushCommitmentToCalendar(commitmentId);
      if (
        res.icsContent &&
        typeof URL !== "undefined" &&
        typeof Blob !== "undefined"
      ) {
        try {
          const blob = new Blob([res.icsContent], { type: "text/calendar" });
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = `voice-harness-reminder-${commitmentId}.ics`;
          document.body.appendChild(a);
          a.click();
          a.remove();
          URL.revokeObjectURL(url);
        } catch {
          // ignore download errors in headless test environments
        }
      }
      showToast(res.message);
      return res;
    },
    [client, showToast]
  );

  // Initial bootstrap + background model warmup
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const boot = await client.bootstrapWorkbench();
        if (cancelled) return;
        setWorkspaces(boot.workspaces);
        setActiveWorkspaceId(boot.activeWorkspaceId);
        setArchive(boot.archive);
        setAppearance(boot.appearance);
        applyAppearanceToDom(boot.appearance);
        if (boot.polishProfiles && boot.polishProfiles.length > 0) {
          setPolishProfiles(boot.polishProfiles);
          setSelectedPolishProfileId((prev) => prev || boot.polishProfiles[0].id);
        }
        if (boot.activeCapture) {
          activeCaptureIdRef.current = boot.activeCapture.id;
          setActiveCapture(boot.activeCapture);
          setMeetingNotesDraft(boot.activeCapture.meetingNotesMd ?? "");
          setActivePolishOutputId(boot.activeCapture.polishOutputs[0]?.id ?? null);
          setNoteLens(defaultLensForCapture(boot.activeCapture));
          setKnownSpeakersByCapture((prev) => ({
            ...prev,
            [boot.activeCapture!.id]: boot.activeCapture!.speakers
              .filter((s) => !s.isSelf)
              .map((s) => s.name),
          }));
          const [url, pNote] = await Promise.all([
            client.getMediaStreamUrl(boot.activeCapture.id).catch(() => null),
            client.getPrivateNote(boot.activeCapture.id).catch(() => ({
              captureId: boot.activeCapture!.id,
              contentMd: "",
              updatedAt: null,
            })),
          ]);
          if (!cancelled) {
            setMediaStreamUrl(url);
            setPrivateNote(pNote);
            setPrivateNoteDraft(pNote.contentMd);
          }
        }
        setLoading(false);

        const trSnap = await refreshAuxiliary(
          boot.activeWorkspaceId,
          boot.activeCapture?.id
        );
        if (cancelled) return;

        const hasRuntime = trSnap?.runtime?.installed ?? false;
        const readyAsr = trSnap?.models.find(
          (m) => m.role === "asr" && m.availability !== "downloadable"
        );
        if (!hasRuntime || !readyAsr) {
          setModelWarmStatus("Setup needed · Choose speech model");
        } else {
          setModelWarmStatus(`Loading ${readyAsr.displayName} into RAM…`);
          try {
            const warmed = await client.warmupTranscriptionModel(
              boot.activeWorkspaceId
            );
            if (!cancelled) {
              updateModelWarmStatusFromSnap(trSnap, warmed);
              const refreshed = await client
                .getTranscriptionEngineSnapshot(
                  boot.activeWorkspaceId,
                  boot.activeCapture?.id
                )
                .catch(() => null);
              if (refreshed && !cancelled) setTranscription(refreshed);
            }
          } catch {
            if (!cancelled) setModelWarmStatus(`${readyAsr.displayName} ready`);
          }
        }
      } catch (err) {
        if (!cancelled) {
          setLoading(false);
          showToast(err instanceof Error ? err.message : "Failed to bootstrap");
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [client, refreshAuxiliary, showToast, updateModelWarmStatusFromSnap]);

  // Poll live recording elapsed timer (only while actively recording)
  useEffect(() => {
    if (recordingStatus.state !== "recording") {
      return;
    }
    let cancelled = false;
    const id = window.setInterval(async () => {
      const st = await client.getRecordingStatus().catch(() => null);
      if (cancelled || !st) return;
      setRecordingStatus(st);
    }, 350);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [client, recordingStatus.state]);

  const flushMeetingNotesSave = useCallback(
    async (captureIdOverride?: string, draftOverride?: string) => {
      const dirty = dirtyMeetingNotesRef.current;
      const targetId = captureIdOverride ?? dirty?.captureId ?? activeCapture?.id;
      const content =
        draftOverride !== undefined
          ? draftOverride
          : captureIdOverride !== undefined
            ? meetingNotesDraft
            : dirty?.draft ?? meetingNotesDraft;
      if (!targetId) return;
      if (meetingNotesTimerRef.current) {
        window.clearTimeout(meetingNotesTimerRef.current);
        meetingNotesTimerRef.current = null;
      }
      if (
        dirtyMeetingNotesRef.current?.captureId === targetId &&
        dirtyMeetingNotesRef.current?.draft === content
      ) {
        dirtyMeetingNotesRef.current = null;
      }
      setMeetingNotesSaving(true);
      try {
        const updated = await client.updateCaptureMeetingNotes(targetId, content);
        setActiveCapture((prev) =>
          prev && prev.id === updated.id
            ? { ...prev, meetingNotesMd: updated.meetingNotesMd }
            : prev
        );
      } catch {
        // ignore save error silently unless explicit
      } finally {
        setMeetingNotesSaving(false);
      }
    },
    [activeCapture?.id, client, meetingNotesDraft]
  );

  const handleMeetingNotesChange = useCallback(
    (nextMd: string) => {
      setMeetingNotesDraft(nextMd);
      if (!activeCapture) return;
      const captureId = activeCapture.id;
      dirtyMeetingNotesRef.current = { captureId, draft: nextMd };
      if (meetingNotesTimerRef.current) {
        window.clearTimeout(meetingNotesTimerRef.current);
      }
      setMeetingNotesSaving(true);
      meetingNotesTimerRef.current = window.setTimeout(() => {
        meetingNotesTimerRef.current = null;
        if (
          dirtyMeetingNotesRef.current?.captureId === captureId &&
          dirtyMeetingNotesRef.current?.draft === nextMd
        ) {
          dirtyMeetingNotesRef.current = null;
        }
        void client
          .updateCaptureMeetingNotes(captureId, nextMd)
          .then((updated) => {
            setActiveCapture((prev) =>
              prev && prev.id === updated.id
                ? { ...prev, meetingNotesMd: updated.meetingNotesMd }
                : prev
            );
          })
          .catch(() => {})
          .finally(() => setMeetingNotesSaving(false));
      }, 500);
    },
    [activeCapture, client]
  );

  const handlePauseResumeRecording = useCallback(async () => {
    try {
      if (recordingStatus.state === "paused") {
        const resumed = await client.resumeRecordingSession();
        setRecordingStatus(resumed);
        showToast("Recording resumed.");
      } else if (recordingStatus.state === "recording") {
        const paused = await client.pauseRecordingSession();
        setRecordingStatus(paused);
        showToast("Recording paused.");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not toggle pause");
    }
  }, [client, recordingStatus.state, showToast]);

  const startRecordingNow = useCallback(
    async (
      kind: CaptureKind,
      titleOverride?: string,
      preparedCaptureIdOverride?: string | null
    ) => {
      if (!activeWorkspaceId) return;
      setCallProposal(null);
      setCallCountdown(0);
      if (chimeEnabled) playRecordStartChime();
      try {
        const isPreparedPlaceholder = Boolean(
          activeCapture &&
            activeCapture.durationMs === 0 &&
            !activeCapture.mediaPath &&
            activeCapture.blocks.every((b) => b.text.trim().length === 0)
        );
        const preparedCaptureId =
          preparedCaptureIdOverride ??
          (isPreparedPlaceholder ? activeCapture!.id : null);

        if (activeCapture && meetingNotesDraft.trim().length > 0) {
          await flushMeetingNotesSave(activeCapture.id, meetingNotesDraft);
          if (preparedCaptureId === activeCapture.id) {
            await client.snapshotPreMeetingNotes(activeCapture.id).catch(() => {});
          }
        }
        const streams = await client.listCaptureStreams().catch(() => []);
        const activeAppStream =
          kind === "Capture-Meeting"
            ? streams.find((s) => s.hasActiveOutput) ?? streams[0]
            : undefined;
        const started = await client.startRecordingSession({
          workspaceId: activeWorkspaceId,
          title: titleOverride ?? null,
          captureKind: kind,
          micDeviceId: capturePrefs.preferredMicDeviceId ?? null,
          selectedStreamNodeIds: activeAppStream ? [activeAppStream.nodeId] : [],
          targetArea: kind === "Capture-Meeting" ? "Meetings" : "Unsorted",
          targetSubArea: kind === "Capture-Meeting" ? "Work" : null,
          preparedCaptureId,
        });
        activeSessionPreparedCaptureIdRef.current = preparedCaptureId;
        setCompanionPillDismissed(false);
        setLiveSessionMarkers([]);
        if (preparedCaptureId) {
          setLiveSessionNotes(meetingNotesDraft);
          setLiveSessionPrivateNote(privateNoteDraft);
        } else {
          setLiveSessionNotes("");
          setLiveSessionPrivateNote("");
        }
        setRecordingStatus(started);
        setPreCallExpanded(false);
        setQuickMicOpen(false);
        if (mode === "home") setMode("notes");
        if (kind === "Capture-Meeting") setNoteLens("notes");
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not start recording");
      }
    },
    [
      activeCapture,
      activeWorkspaceId,
      capturePrefs.preferredMicDeviceId,
      chimeEnabled,
      client,
      flushMeetingNotesSave,
      meetingNotesDraft,
      mode,
      privateNoteDraft,
      showToast,
    ]
  );

  // Always-On Call Listener polling (PipeWire duplex + Linux V4L2 camera + 15m calendar match)
  useEffect(() => {
    if (
      !activeWorkspaceId ||
      !listenerConfig ||
      listenerConfig.mode === "off" ||
      recordingStatus.state !== "idle"
    ) {
      return;
    }
    let cancelled = false;
    const poll = async () => {
      const prop = await client
        .pollCallListener(activeWorkspaceId)
        .catch(() => null);
      if (cancelled) return;
      if (!prop || prop.detectionKey === dismissedCallKeyRef.current) {
        return;
      }
      setCallProposal((prev) => {
        if (prev?.detectionKey === prop.detectionKey) return prev;
        setCallCountdown(prop.mode === "auto_record" ? prop.countdownSecs : 0);
        return prop;
      });
      if (
        listenerConfig.desktopNotificationsEnabled &&
        notifiedCallKeyRef.current !== prop.detectionKey
      ) {
        notifiedCallKeyRef.current = prop.detectionKey;
        void client
          .sendDesktopNotification(
            prop.matchedCalendarTitle
              ? `Meeting detected: ${prop.matchedCalendarTitle}`
              : `Active call in ${prop.appDisplayName}`,
            prop.mode === "auto_record"
              ? `Auto-recording starts in ${prop.countdownSecs}s — open Voice Harness to cancel.`
              : "Click Record Meeting in Voice Harness to transcribe locally."
          )
          .catch(() => {});
      }
    };
    const timer = window.setInterval(() => void poll(), 12_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [activeWorkspaceId, client, listenerConfig, recordingStatus.state]);

  // Cancellable 5s countdown when Always-On Listener is in Auto-Record mode
  useEffect(() => {
    if (!callProposal || callProposal.mode !== "auto_record" || callCountdown <= 0) {
      return;
    }
    const id = window.setTimeout(() => {
      if (callCountdown <= 1) {
        void startRecordingNow("Capture-Meeting", callProposal.suggestedTitle);
      } else {
        setCallCountdown((c) => c - 1);
      }
    }, 1000);
    return () => window.clearTimeout(id);
  }, [callProposal, callCountdown, startRecordingNow]);

  const handleStopRecording = useCallback(async () => {
    if (!activeWorkspaceId || stoppingRef.current) return;
    stoppingRef.current = true;
    const wasDictate = recordingStatus.captureKind === "Capture-Single";
    if (chimeEnabled) playRecordStopChime();
    setIsTranscribing(true);
    try {
      if (dirtyMeetingNotesRef.current) {
        await flushMeetingNotesSave();
      }
      const liveNotesToSave = liveSessionNotesRef.current;
      const livePrivateToSave = liveSessionPrivateNoteRef.current;
      const markersToSave = liveSessionMarkersRef.current;
      const wasSpontaneous = !activeSessionPreparedCaptureIdRef.current;

      const stopped = await client.stopRecordingSession();
      activeSessionPreparedCaptureIdRef.current = null;
      setLiveSessionMarkers([]);
      setLiveSessionNotes("");
      setLiveSessionPrivateNote("");
      setCompanionPillDismissed(false);
      setRecordingStatus(DEFAULT_RECORDING);
      setQuickMicOpen(false);
      setMode("notes");
      let finalCapture = stopped.capture;

      const existingStoppedNotes = stopped.capture.meetingNotesMd ?? "";
      const mergedNotes = mergeLiveNotesAndMarkersForCapture(
        existingStoppedNotes,
        wasSpontaneous ? liveNotesToSave : "",
        markersToSave
      );
      if (mergedNotes.length > 0 && mergedNotes !== existingStoppedNotes.trim()) {
        const updatedNotesCap = await client
          .updateCaptureMeetingNotes(stopped.capture.id, mergedNotes)
          .catch(() => null);
        if (updatedNotesCap) {
          finalCapture = updatedNotesCap;
        }
      }
      if (livePrivateToSave.trim().length > 0) {
        await client
          .upsertPrivateNote(stopped.capture.id, livePrivateToSave)
          .catch(() => null);
      }
      let transcriptionFailed = false;
      try {
        for (let attempt = 0; attempt < 3; attempt += 1) {
          const outcome = await client.processNextTranscriptionJob();
          if (outcome.outcome === "emptyQueue") {
            break;
          }
          if (outcome.outcome === "yieldedToRecording") {
            showToast("Recording in progress — transcription queued.");
            break;
          }
          if (outcome.outcome === "processed") {
            if (outcome.job.status === "failed") {
              if (outcome.capture.id === stopped.capture.id) {
                finalCapture = outcome.capture;
                transcriptionFailed = true;
              }
              showToast(
                outcome.job.errorMessage ||
                  "Transcription failed — check Settings → Models"
              );
              if (outcome.capture.id === stopped.capture.id) break;
            } else if (outcome.capture.id === stopped.capture.id) {
              finalCapture = outcome.capture;
              break;
            }
          }
        }
      } catch (transcribeErr) {
        transcriptionFailed = true;
        showToast(
          transcribeErr instanceof Error
            ? transcribeErr.message
            : "Transcription failed — check Settings → Models"
        );
      }
      if (!transcriptionFailed && capturePrefs.autoTagOnTranscribe !== false) {
        await client
          .autoTagAndClassifyCapture(finalCapture.id)
          .catch(() => null);
      }
      let autoWrapped = false;
      if (
        !transcriptionFailed &&
        finalCapture.captureKind === "Capture-Meeting" &&
        finalCapture.blocks.length > 0 &&
        capturePrefs.autoWrapMeetings !== false
      ) {
        try {
          const profiles =
            polishProfiles.length > 0
              ? polishProfiles
              : await client
                  .listPolishProfiles(activeWorkspaceId)
                  .catch(() => []);
          const defaultProfileId = profiles[0]?.id;
          if (defaultProfileId) {
            await client.runPolishProfile({
              captureId: finalCapture.id,
              profileId: defaultProfileId,
            });
          } else {
            await client.runStarterPolish(
              finalCapture.id,
              "starter-meeting-brief"
            );
          }
          await client.extractCommitmentsLocallyForCapture(finalCapture.id);
          autoWrapped = true;
        } catch {
          // Auto-wrap is best-effort; never block opening the transcribed capture
        }
      }
      await refreshArchive(activeWorkspaceId);
      if (autoWrapped) {
        await openCapture(finalCapture.id, 0, "notes");
        await refreshHub(activeWorkspaceId);
        setNoteLens("notes");
        showToast("Meeting wrapped — summary & commitments ready.");
      } else {
        await openCapture(finalCapture.id);
        await refreshHub(activeWorkspaceId);
      }
      const plain = finalCapture.blocks.map((b) => b.text).join("\n").trim();
      if (!autoWrapped && !transcriptionFailed && wasDictate && capturePrefs.autoPasteDictation && plain) {
        try {
          const pasteRes = await client.pasteDictatedText(
            plain,
            capturePrefs.pasteShortcutStyle ?? "ctrl_v"
          );
          showToast(pasteRes.message);
        } catch (pasteErr) {
          showToast(
            pasteErr instanceof Error
              ? pasteErr.message
              : "Auto-paste unavailable; transcript saved locally."
          );
        }
      } else if (!autoWrapped && !transcriptionFailed && capturePrefs.copyDictationToClipboard && plain) {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(plain).catch(() => {});
          showToast("Transcribed & copied to clipboard.");
        }
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to stop recording");
    } finally {
      stoppingRef.current = false;
      setIsTranscribing(false);
    }
  }, [
    activeWorkspaceId,
    capturePrefs.autoPasteDictation,
    capturePrefs.autoTagOnTranscribe,
    capturePrefs.autoWrapMeetings,
    capturePrefs.copyDictationToClipboard,
    capturePrefs.pasteShortcutStyle,
    chimeEnabled,
    client,
    flushMeetingNotesSave,
    openCapture,
    polishProfiles,
    recordingStatus.captureKind,
    refreshArchive,
    refreshHub,
    showToast,
  ]);

  const handleInstantRecordToggle = useCallback(
    async (kind: CaptureKind = "Capture-Single") => {
      if (!activeWorkspaceId || stoppingRef.current || isTranscribing) return;
      if (
        recordingStatus.state === "recording" ||
        recordingStatus.state === "paused"
      ) {
        await handleStopRecording();
        return;
      }
      await startRecordingNow(kind);
    },
    [
      activeWorkspaceId,
      handleStopRecording,
      isTranscribing,
      recordingStatus.state,
      startRecordingNow,
    ]
  );

  // Global Wayland Trigger subscription (refs keep handlers fresh without re-subscribing)
  const globalTriggerHandlersRef = useRef({
    onToggleDictate: () => {},
    onToggleRecording: () => {},
    onCancel: () => {},
  });
  globalTriggerHandlersRef.current = {
    onToggleDictate: () => {
      void handleInstantRecordToggle("Capture-Single");
    },
    onToggleRecording: () => {
      void handleInstantRecordToggle("Capture-Meeting");
    },
    onCancel: () => {
      if (
        recordingStatus.state === "recording" ||
        recordingStatus.state === "paused"
      ) {
        void handleStopRecording();
      }
    },
  };

  useEffect(() => {
    let active = true;
    let unsub: (() => void) | null = null;
    void client
      .subscribeGlobalTriggers({
        onToggleDictate: () => globalTriggerHandlersRef.current.onToggleDictate(),
        onToggleRecording: () =>
          globalTriggerHandlersRef.current.onToggleRecording(),
        onCancel: () => globalTriggerHandlersRef.current.onCancel(),
      })
      .then((fn) => {
        if (active) {
          unsub = fn;
        } else {
          fn();
        }
      })
      .catch(() => {
        // non-Tauri preview or unsupported event bridge
      });
    return () => {
      active = false;
      if (unsub) unsub();
    };
  }, [client]);

  // Keep Linux system tray status icon synchronized with recording / transcribing state
  useEffect(() => {
    void client
      .setTrayRecordingState(
        isTranscribing ? "transcribing" : recordingStatus.state
      )
      .catch(() => {});
  }, [client, isTranscribing, recordingStatus.state]);

  const anyModalOpen =
    settingsOpen ||
    searchOpen ||
    importOpen ||
    exportOpen ||
    recapModalOpen ||
    ritualModalKind !== null;

  // Global in-app shortcuts: Ctrl+Shift+D (Dictate), Ctrl+K (Search), Ctrl+F (In-note Find), Ctrl+\ (Toggle sidebar), Escape (Close Find)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "d") {
        e.preventDefault();
        void handleInstantRecordToggle("Capture-Single");
      } else if (
        (e.ctrlKey || e.metaKey) &&
        !e.shiftKey &&
        e.key.toLowerCase() === "k" &&
        !anyModalOpen
      ) {
        e.preventDefault();
        setSearchOpen(true);
      } else if (
        (e.ctrlKey || e.metaKey) &&
        !e.shiftKey &&
        e.key.toLowerCase() === "f" &&
        !anyModalOpen &&
        (mode === "notes" || mode === "split") &&
        activeCapture
      ) {
        e.preventDefault();
        setNoteLens("transcript");
        setFindOpen(true);
        window.setTimeout(() => {
          findInputRef.current?.focus();
          findInputRef.current?.select();
        }, 0);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "\\") {
        e.preventDefault();
        setSidebarCollapsed((v) => !v);
      } else if (e.key === "Escape" && !anyModalOpen && findOpen) {
        e.preventDefault();
        setFindOpen(false);
        setFindQuery("");
        setFindMatchIndex(0);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeCapture, anyModalOpen, findOpen, handleInstantRecordToggle, mode]);

  const handleMarkCommitmentDone = useCallback(
    async (commitmentId: string) => {
      try {
        await client.updateCommitmentStatus(commitmentId, "done");
        if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
        showToast("Commitment marked done.");
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not update commitment"
        );
      }
    },
    [activeWorkspaceId, client, refreshHub, showToast]
  );

  const handleDeferCommitment = useCallback(
    async (commitmentId: string) => {
      try {
        const nextDue = new Date(Date.now() + 2 * 86_400_000).toISOString();
        await client.updateCommitmentStatus(commitmentId, "deferred", nextDue);
        if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
        showToast("Commitment deferred (+2 days) & tracked.");
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not defer commitment"
        );
      }
    },
    [activeWorkspaceId, client, refreshHub, showToast]
  );

  const handleSavePrivateNote = useCallback(async () => {
    if (!activeCapture) return;
    try {
      const saved = await client.upsertPrivateNote(
        activeCapture.id,
        privateNoteDraft
      );
      setPrivateNote(saved);
      showToast("Private notes saved locally (excluded from Client Recap).");
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : "Could not save private note"
      );
    }
  }, [activeCapture, client, privateNoteDraft, showToast]);

  const handleOpenClientRecap = useCallback(async () => {
    if (!activeCapture) return;
    setRecapModalOpen(true);
    setRecapLoading(true);
    setPseudonymizedDraft(null);
    try {
      const draft = await client.generateClientRecap(activeCapture.id);
      setRecapDraft(draft);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not generate recap");
      setRecapModalOpen(false);
    } finally {
      setRecapLoading(false);
    }
  }, [activeCapture, client, showToast]);

  const handleExtractCommitmentsLocally = useCallback(async () => {
    if (!activeCapture) return;
    setBusyAction("extract-commitments");
    try {
      const items = await client.extractCommitmentsLocallyForCapture(
        activeCapture.id
      );
      if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
      showToast(
        items.length > 0
          ? `Extracted ${items.length} verified commitment${items.length === 1 ? "" : "s"} locally.`
          : "No unresolved commitments found in transcript."
      );
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : "Local commitment check failed"
      );
    } finally {
      setBusyAction(null);
    }
  }, [activeCapture, activeWorkspaceId, client, refreshHub, showToast]);

  const handleToggleGlassLook = async () => {
    if (togglingGlassRef.current) return;
    togglingGlassRef.current = true;
    try {
      const nextTheme =
        appearance.theme === "white-glass" ? "smoke-glass" : "white-glass";
      const updated = await client.updateAppearance({
        theme: nextTheme,
        accent: appearance.accent,
      });
      setAppearance(updated);
      applyAppearanceToDom(updated);
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : "Could not update appearance"
      );
    } finally {
      togglingGlassRef.current = false;
    }
  };

  const handleRenameSpeaker = useCallback(
    async (speakerId: string, newName: string) => {
      if (!activeCapture) return;
      try {
        const updated = await client.renameSpeaker(
          activeCapture.id,
          speakerId,
          newName
        );
        setActiveCapture(updated);
        setKnownSpeakersByCapture((prev) => ({
          ...prev,
          [updated.id]: updated.speakers
            .filter((s) => !s.isSelf)
            .map((s) => s.name),
        }));
        if (activeWorkspaceId) {
          await refreshHub(activeWorkspaceId);
        }
        showToast(`Assigned speaker to ${newName}.`);
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not rename speaker"
        );
      }
    },
    [activeCapture, activeWorkspaceId, client, refreshHub, showToast]
  );

  const handleToggleSpeakerFilter = useCallback(
    (id: string) => {
      const next = speakerFilterId === id ? null : id;
      setSpeakerFilterId(next);
      if (next) setNoteLens("transcript");
    },
    [speakerFilterId]
  );

  const activePolishOutput = useMemo(() => {
    if (!activeCapture || activeCapture.polishOutputs.length === 0) return null;
    if (activePolishOutputId) {
      const found = activeCapture.polishOutputs.find(
        (o) => o.id === activePolishOutputId
      );
      if (found) return found;
    }
    return activeCapture.polishOutputs[0];
  }, [activeCapture, activePolishOutputId]);

  const handleCopySmart = async (
    target: "active" | "notes" | "transcript" | "all" = "active"
  ) => {
    if (!activeCapture) return;
    setCopyMenuOpen(false);
    const transcriptText = activeCapture.blocks
      .map((b) => b.text.trim())
      .filter(Boolean)
      .join("\n\n");
    const notesParts: string[] = [];
    if (activePolishOutput?.contentMd?.trim()) {
      notesParts.push(activePolishOutput.contentMd.trim());
    } else if (activePolishOutput?.summary?.trim()) {
      notesParts.push(activePolishOutput.summary.trim());
    }
    if (meetingNotesDraft.trim()) {
      if (notesParts.length === 0) {
        notesParts.push(meetingNotesDraft.trim());
      } else if (!notesParts[0].includes(meetingNotesDraft.trim())) {
        notesParts.push(`## My Notes\n${meetingNotesDraft.trim()}`);
      }
    }
    const notesText = notesParts.join("\n\n");

    let resolvedTarget: "notes" | "transcript" | "all" =
      target === "active"
        ? noteLens === "notes" && notesText
          ? "notes"
          : "transcript"
        : target;

    let payload = "";
    let label = "Transcript";
    if (resolvedTarget === "notes") {
      payload = notesText || transcriptText;
      label = notesText ? "Notes" : "Transcript";
    } else if (resolvedTarget === "all") {
      const sections = [`# ${activeCapture.title}`];
      if (notesText) sections.push(notesText);
      if (transcriptText) sections.push(`## Transcript\n\n${transcriptText}`);
      payload = sections.join("\n\n");
      label = "Notes & Transcript";
    } else {
      payload = transcriptText;
      label = "Transcript";
    }

    if (!payload) {
      showToast("No text to copy yet.");
      return;
    }
    try {
      await navigator.clipboard.writeText(payload);
      showToast(`${label} copied to clipboard.`);
    } catch {
      showToast("Clipboard unavailable in headless preview.");
    }
  };

  const handleDeleteAudioOnly = async () => {
    if (!activeCapture) return;
    const prevSize = activeCapture.mediaSizeBytes ?? 0;
    setBusyAction("cleanup-audio");
    try {
      const res = await client.manualCleanupCapture(
        activeCapture.id,
        "keep_transcript_and_polish_only"
      );
      setNoteMenuOpen(false);
      await openCapture(activeCapture.id, 0);
      await refreshArchive(activeWorkspaceId);
      showToast(
        res.deletedManagedMediaFile && prevSize > 0
          ? `Audio deleted (${formatBytesLabel(prevSize)} freed) · Transcript kept.`
          : "Audio removed · Transcript & summary kept."
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not delete audio");
    } finally {
      setBusyAction(null);
    }
  };

  const commitPendingDelete = useCallback(
    async (pending: { id: string; title: string; timer: number }) => {
      window.clearTimeout(pending.timer);
      if (pendingDeleteRef.current?.id === pending.id) {
        pendingDeleteRef.current = null;
      }
      setUndoDeleteBanner((prev) => (prev?.id === pending.id ? null : prev));
      try {
        await client.deleteCapture(pending.id);
        const wsId = activeWorkspaceIdRef.current;
        if (wsId) {
          await refreshArchive(wsId);
          await refreshHub(wsId);
        }
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not delete note");
      } finally {
        setPendingDeletedIds((prev) => {
          if (!prev.has(pending.id)) return prev;
          const next = new Set(prev);
          next.delete(pending.id);
          return next;
        });
      }
    },
    [client, refreshArchive, refreshHub, showToast]
  );

  const handleUndoDelete = useCallback(async () => {
    const pending = pendingDeleteRef.current;
    if (!pending) return;
    window.clearTimeout(pending.timer);
    pendingDeleteRef.current = null;
    setUndoDeleteBanner(null);
    setPendingDeletedIds((prev) => {
      if (!prev.has(pending.id)) return prev;
      const next = new Set(prev);
      next.delete(pending.id);
      return next;
    });
    await openCapture(pending.id);
    showToast("Restored note.");
  }, [openCapture, showToast]);

  const deleteCaptureWithUndo = useCallback(
    async (deletedId: string, deletedTitle: string) => {
      setBusyAction("delete-note");
      try {
        const prevPending = pendingDeleteRef.current;
        if (prevPending) {
          await commitPendingDelete(prevPending);
        }
        setNoteMenuOpen(false);
        setConfirmDeleteNote(false);
        setPendingDeletedIds((prev) => {
          const next = new Set(prev);
          next.add(deletedId);
          return next;
        });

        if (activeCaptureIdRef.current === deletedId) {
          const remaining = flattenArchive(archive).filter(
            (c) =>
              c.id !== deletedId &&
              c.id !== prevPending?.id &&
              !pendingDeletedIds.has(c.id)
          );
          if (remaining.length > 0) {
            await openCapture(remaining[0].id);
          } else {
            activeCaptureIdRef.current = null;
            setActiveCapture(null);
            setMediaStreamUrl(null);
          }
        }

        const pendingObj = {
          id: deletedId,
          title: deletedTitle,
          timer: 0,
        };
        pendingObj.timer = window.setTimeout(() => {
          void commitPendingDelete(pendingObj);
        }, 6000);
        pendingDeleteRef.current = pendingObj;
        if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
        setToast(null);
        setUndoDeleteBanner({ id: deletedId, title: deletedTitle });
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not delete note");
      } finally {
        setBusyAction(null);
      }
    },
    [archive, commitPendingDelete, openCapture, pendingDeletedIds, showToast]
  );

  const handleDeleteEntireNote = async () => {
    if (!activeCapture) return;
    await deleteCaptureWithUndo(activeCapture.id, activeCapture.title);
  };

  const handleAutoTagCapture = useCallback(
    async (captureId: string) => {
      if (!activeWorkspaceId) return;
      setBusyAction("auto-tag");
      try {
        await client.autoTagAndClassifyCapture(captureId);
        await refreshArchive(activeWorkspaceId);
        await refreshHub(activeWorkspaceId);
        if (activeCaptureIdRef.current === captureId) {
          const detail = await client.getCaptureDetail(captureId).catch(() => null);
          if (detail && activeCaptureIdRef.current === detail.id) {
            setActiveCapture(detail);
          }
        }
        showToast("Tagged & organized note.");
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not auto-tag note"
        );
      } finally {
        setBusyAction(null);
      }
    },
    [activeWorkspaceId, client, refreshArchive, refreshHub, showToast]
  );

  const handleQuickAttachTag = useCallback(
    async (captureId: string, rawTag: string) => {
      const clean = rawTag.replace(/^#+/, "").trim();
      if (!clean) return;
      try {
        const tags = await client.attachTag(captureId, clean);
        setActiveCapture((prev) =>
          prev && prev.id === captureId ? { ...prev, tags } : prev
        );
        if (activeWorkspaceId) {
          await refreshArchive(activeWorkspaceId);
        }
        showToast(`Tagged #${clean}.`);
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not add tag");
      }
    },
    [activeWorkspaceId, client, refreshArchive, showToast]
  );

  const handleQuickLinkProject = useCallback(
    async (captureId: string, projectId: string) => {
      if (!projectId) return;
      try {
        await client.linkCaptureToProject(captureId, projectId);
        if (activeWorkspaceId) {
          await refreshHub(activeWorkspaceId);
        }
        const projName =
          hub?.projects.find((p) => p.id === projectId)?.name ?? "project";
        showToast(`Linked note to "${projName}".`);
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not link note to project"
        );
      }
    },
    [activeWorkspaceId, client, hub, refreshHub, showToast]
  );

  const handleSendToNotion = async () => {
    if (!activeCapture) return;
    if (!notionConfig?.hasApiKey || !notionConfig.parentId) {
      openSettings("connectors");
      showToast("Add your Notion token & target Page/Database ID in Connectors.");
      return;
    }
    setBusyAction("notion");
    try {
      const res = await client.exportCaptureToNotion(activeCapture.id);
      showToast(`Sent "${res.title}" to Notion (${res.blocksSent} blocks).`);
      if (res.url && typeof window !== "undefined") {
        window.open(res.url, "_blank", "noopener,noreferrer");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Notion export failed");
    } finally {
      setBusyAction(null);
    }
  };

  const handleSummarizeCapture = async (profileIdOverride?: string) => {
    if (!activeCapture) return;
    setBusyAction("summarize");
    try {
      if (meetingNotesDraft !== (activeCapture.meetingNotesMd ?? "")) {
        await flushMeetingNotesSave(activeCapture.id, meetingNotesDraft);
      }
      const profiles =
        polishProfiles.length > 0
          ? polishProfiles
          : await client.listPolishProfiles(activeWorkspaceId);
      if (profiles.length > 0 && polishProfiles.length === 0) {
        setPolishProfiles(profiles);
      }
      const chosenId =
        profileIdOverride || selectedPolishProfileId || profiles[0]?.id;
      const profile =
        profiles.find((p) => p.id === chosenId) ?? profiles[0];
      let createdOutputId: string | null = null;
      if (profile) {
        const res = await client.runPolishProfile({
          captureId: activeCapture.id,
          profileId: profile.id,
        });
        createdOutputId = res.output.id;
      } else {
        const out = await client.runStarterPolish(
          activeCapture.id,
          "starter-meeting-brief"
        );
        createdOutputId = out.id;
      }
      await openCapture(activeCapture.id, currentTimeMs, "notes");
      if (createdOutputId) setActivePolishOutputId(createdOutputId);
      if (activeWorkspaceId) {
        await refreshHub(activeWorkspaceId);
        await refreshSkills(activeWorkspaceId);
      }
      showToast(
        profile
          ? `Enhanced with ${profile.name}.`
          : "Summary & action items generated."
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Enhance failed");
    } finally {
      setBusyAction(null);
    }
  };

  const handleApplySkillGlossary = async () => {
    if (!activeCapture) return;
    const captureId = activeCapture.id;
    setBusyAction("heal-glossary");
    try {
      await flushAllPendingBlockEdits();
      const report = await client.applySkillGlossaryToCapture(captureId);
      const detail = await client.getCaptureDetail(captureId);
      setActiveCapture((prev) =>
        prev && prev.id === detail.id ? detail : prev
      );
      if (activeWorkspaceId) await refreshSkills(activeWorkspaceId);
      showToast(
        report.totalReplacements > 0
          ? `Healed ${report.totalReplacements} term${
              report.totalReplacements === 1 ? "" : "s"
            } across ${report.blocksHealed} block${
              report.blocksHealed === 1 ? "" : "s"
            }.`
          : "Glossary already up to date on this transcript."
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Glossary heal failed");
    } finally {
      setBusyAction(null);
    }
  };

  const handleSkillFeedback = useCallback(
    async (
      skillId: string,
      captureId: string,
      stage: string,
      feedback: number
    ): Promise<boolean> => {
      try {
        await client.recordSkillFeedback(skillId, captureId, stage, feedback);
        setActiveCapture((prev) =>
          prev && prev.id === captureId
            ? {
                ...prev,
                appliedSkills: (prev.appliedSkills ?? []).map((s) =>
                  s.skillId === skillId && s.stage === stage
                    ? { ...s, feedback }
                    : s
                ),
              }
            : prev
        );
        if (activeWorkspaceId) await refreshSkills(activeWorkspaceId);
        showToast(feedback > 0 ? "Skill rated helpful." : "Skill feedback noted.");
        return true;
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not record feedback");
        return false;
      }
    },
    [activeWorkspaceId, client, refreshSkills, showToast]
  );

  const handleRetranscribe = async () => {
    if (!activeCapture) return;
    setIsTranscribing(true);
    try {
      const outcome = await client.enqueueAndRunTranscription({
        captureId: activeCapture.id,
      });
      if (outcome.outcome === "yieldedToRecording") {
        showToast("Recording in progress — transcription queued.");
      } else if (outcome.outcome === "processed") {
        if (outcome.job.status === "failed") {
          showToast(outcome.job.errorMessage || "Transcription failed.");
        } else {
          await openCapture(outcome.capture.id);
          await refreshArchive(activeWorkspaceId);
          showToast("Transcript updated.");
        }
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Transcription failed");
    } finally {
      setIsTranscribing(false);
    }
  };

  const visibleArchive = useMemo<GroupedArchiveView | null>(() => {
    if (!archive) return null;
    if (pendingDeletedIds.size === 0) return archive;
    const keep = (c: CaptureSummary) => !pendingDeletedIds.has(c.id);
    return {
      pinned: archive.pinned.filter(keep),
      folders: archive.folders
        .map((f) => ({ ...f, captures: f.captures.filter(keep) }))
        .filter((f) => f.captures.length > 0),
      historyGroups: archive.historyGroups
        .map((g) => ({ ...g, captures: g.captures.filter(keep) }))
        .filter((g) => g.captures.length > 0),
      sortedCaptures: archive.sortedCaptures
        ? archive.sortedCaptures.filter(keep)
        : undefined,
    };
  }, [archive, pendingDeletedIds]);

  const recentCaptures = useMemo(
    () => flattenArchive(visibleArchive),
    [visibleArchive]
  );
  const capturesById = useMemo(() => {
    const map: Record<string, CaptureSummary> = {};
    for (const c of recentCaptures) map[c.id] = c;
    return map;
  }, [recentCaptures]);
  const workspaceTags = useMemo(() => {
    const tagSet = new Set<string>();
    for (const c of recentCaptures) {
      for (const t of c.tags) {
        const clean = t.trim();
        if (clean) tagSet.add(clean);
      }
    }
    if (activeCapture) {
      for (const t of activeCapture.tags) {
        const clean = t.trim();
        if (clean) tagSet.add(clean);
      }
    }
    return Array.from(tagSet).sort((a, b) => a.localeCompare(b));
  }, [recentCaptures, activeCapture]);

  const handleQuickMoveToFolder = useCallback(
    async (captureId: string, folder: string | null) => {
      if (!activeWorkspaceId) return;
      const summary = capturesById[captureId];
      const cleanFolder = folder?.trim() || null;
      const isUnsortedTarget = cleanFolder?.toLowerCase() === "unsorted";
      const nextArea: Area = isUnsortedTarget
        ? "Unsorted"
        : summary?.area && summary.area !== "Unsorted"
          ? summary.area
          : "Meetings";
      const nextSubArea = isUnsortedTarget ? null : (summary?.subArea ?? null);
      const nextFolder = isUnsortedTarget ? null : cleanFolder;
      try {
        const updated = await client.updateCaptureOrganization(
          captureId,
          nextArea,
          nextSubArea,
          nextFolder
        );
        if (activeCaptureIdRef.current === captureId) {
          setActiveCapture(updated);
        }
        await refreshArchive(activeWorkspaceId);
        showToast(
          nextFolder
            ? `Moved note to "${nextFolder}".`
            : "Moved note to Unsorted."
        );
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not move note"
        );
      }
    },
    [activeWorkspaceId, capturesById, client, refreshArchive, showToast]
  );

  const handleQuickTogglePin = useCallback(
    async (captureId: string, pinned?: boolean) => {
      const currentPinned =
        capturesById[captureId]?.pinned ??
        (activeCapture?.id === captureId ? activeCapture.pinned : false);
      const nextValue = pinned !== undefined ? pinned : !currentPinned;
      try {
        const savedPinned = await client.setCapturePinned(captureId, nextValue);
        setActiveCapture((prev) =>
          prev && prev.id === captureId ? { ...prev, pinned: savedPinned } : prev
        );
        if (activeWorkspaceId) {
          await refreshArchive(activeWorkspaceId);
        }
        showToast(savedPinned ? "Note pinned." : "Note unpinned.");
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : "Could not update pin"
        );
      }
    },
    [activeCapture, activeWorkspaceId, capturesById, client, refreshArchive, showToast]
  );

  const handleQuickDeleteCapture = useCallback(
    async (captureId: string) => {
      const title =
        capturesById[captureId]?.title ??
        (activeCapture?.id === captureId ? activeCapture.title : "Note");
      await deleteCaptureWithUndo(captureId, title);
    },
    [activeCapture, capturesById, deleteCaptureWithUndo]
  );
  const linkedProjectId = useMemo(() => {
    if (!activeCapture || !hub) return "";
    return (
      hub.projects.find((p) => p.captureIds.includes(activeCapture.id))?.id ?? ""
    );
  }, [activeCapture, hub]);
  const matchingPreCallBrief = useMemo(() => {
    if (!activeCapture || !hub?.dailyScrub.preCallBriefs.length) return null;
    const capTitle = activeCapture.title.trim().toLowerCase();
    const capSpeakers = activeCapture.speakers
      .filter((s) => !s.isSelf)
      .map((s) => s.name.trim().toLowerCase())
      .filter((n) => n.length >= 2);
    return (
      hub.dailyScrub.preCallBriefs.find((brief) => {
        const evTitle = brief.eventTitle.trim().toLowerCase();
        if (
          capTitle.length >= 3 &&
          evTitle.length >= 3 &&
          (capTitle === evTitle ||
            capTitle.includes(evTitle) ||
            evTitle.includes(capTitle))
        ) {
          return true;
        }
        if (capSpeakers.length > 0 && brief.attendees.length > 0) {
          const briefAtts = brief.attendees.map((a) =>
            a.replace(/<[^>]+>/g, "").trim().toLowerCase()
          );
          return capSpeakers.some((sp) =>
            briefAtts.some((att) => att.includes(sp) || sp.includes(att))
          );
        }
        return false;
      }) ?? null
    );
  }, [activeCapture, hub]);
  const matchingUnlinkedEvent = useMemo(() => {
    if (!activeCapture || dismissedRetroCalIds[activeCapture.id]) return null;
    const recordedMs = Date.parse(activeCapture.recordedAt);
    if (Number.isNaN(recordedMs)) return null;
    const capTitle = activeCapture.title.trim().toLowerCase();
    return (
      (calendar?.events ?? []).find((ev) => {
        const startsMs = Date.parse(ev.startsAt);
        if (Number.isNaN(startsMs)) return false;
        return (
          Math.abs(startsMs - recordedMs) <= 25 * 60_000 &&
          ev.title.trim().toLowerCase() !== capTitle
        );
      }) ?? null
    );
  }, [activeCapture, calendar, dismissedRetroCalIds]);
  const activeWorkspace = useMemo(
    () => workspaces.find((w) => w.id === activeWorkspaceId) ?? null,
    [workspaces, activeWorkspaceId]
  );
  const selectedProject = useMemo(
    () => hub?.projects.find((p) => p.id === selectedProjectId) ?? null,
    [hub, selectedProjectId]
  );
  const selectedPerson = useMemo(
    () => hub?.persons.find((p) => p.id === selectedPersonId) ?? null,
    [hub, selectedPersonId]
  );
  const activeCaptureCommitments = useMemo(
    () =>
      (hub?.commitments ?? []).filter(
        (c) =>
          activeCapture &&
          c.captureId === activeCapture.id &&
          c.status === "open"
      ),
    [hub, activeCapture]
  );
  const dueTodayCount = hub?.dailyScrub.dueTodayOrOverdue.length ?? 0;

  const findMatchedBlockIds = useMemo(() => {
    if (!activeCapture) return [];
    const q = findQuery.trim().toLowerCase();
    if (!q) return [];
    const visibleBlocks =
      activeCapture.captureKind === "Capture-Meeting" && speakerFilterId
        ? activeCapture.blocks.filter(
            (b) => !b.speakerId || b.speakerId === speakerFilterId
          )
        : activeCapture.blocks;
    return visibleBlocks
      .filter(
        (b) =>
          b.text.toLowerCase().includes(q) ||
          (b.editorNote ?? "").toLowerCase().includes(q)
      )
      .map((b) => b.id);
  }, [activeCapture, findQuery, speakerFilterId]);

  const safeFindMatchIndex =
    findMatchedBlockIds.length > 0
      ? ((findMatchIndex % findMatchedBlockIds.length) +
          findMatchedBlockIds.length) %
        findMatchedBlockIds.length
      : 0;
  const activeMatchBlockId =
    findOpen && findMatchedBlockIds.length > 0
      ? findMatchedBlockIds[safeFindMatchIndex]
      : null;

  const isRecording =
    recordingStatus.state === "recording" || recordingStatus.state === "paused";
  const isPaused = recordingStatus.state === "paused";

  const handleFlagMoment = useCallback(
    (label?: string) => {
      const elapsedMs = Math.max(0, recordingStatus.elapsedMs);
      const formattedTime = formatMarkerTimestamp(elapsedMs);
      const marker: LiveSessionMarker = {
        id: `m-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        elapsedMs,
        formattedTime,
        label: label?.trim() || "Flagged moment",
        createdAt: new Date().toISOString(),
      };
      setLiveSessionMarkers((prev) => [...prev, marker]);
      const hasPreparedSession = Boolean(activeSessionPreparedCaptureIdRef.current);
      if (isRecording && !hasPreparedSession) {
        setLiveSessionNotes((prev) => appendTimestampMarkerToNotes(prev, marker));
      } else if (activeCapture) {
        handleMeetingNotesChange(
          appendTimestampMarkerToNotes(meetingNotesDraft, marker)
        );
      } else {
        setLiveSessionNotes((prev) => appendTimestampMarkerToNotes(prev, marker));
      }
      showToast(`Flagged moment at ${formattedTime}`);
    },
    [
      activeCapture,
      handleMeetingNotesChange,
      isRecording,
      meetingNotesDraft,
      recordingStatus.elapsedMs,
      showToast,
    ]
  );

  const handleOpenLiveScratchpad = useCallback(() => {
    setLiveScratchpadOpen(true);
    if (isTauriRuntime()) {
      void client.openLiveScratchpad().catch(() => {});
    }
  }, [client]);

  const handleHideLiveScratchpad = useCallback(() => {
    setLiveScratchpadOpen(false);
    if (isTauriRuntime()) {
      void client.hideLiveScratchpad().catch(() => {});
    }
  }, [client]);

  const shouldShowCompanionPill =
    (capturePrefs.companionPillEnabled ?? true) &&
    !companionPillDismissed &&
    (isRecording || isTranscribing || callProposal !== null);

  const isSpontaneousLiveSession =
    isRecording && !activeSessionPreparedCaptureIdRef.current;

  const companionStatePayload = useMemo<CompanionStatePayload>(() => {
    const notesContextLabel = isSpontaneousLiveSession
      ? recordingStatus.captureKind === "Capture-Meeting"
        ? "Active meeting — attaches on stop"
        : "Active dictation — attaches on stop"
      : activeCapture?.title || "Active capture";
    const lastSavedLabel = isSpontaneousLiveSession
      ? "Attaches on Stop"
      : meetingNotesSaving
        ? "Saving…"
        : "Saved locally";

    return {
      theme: appearance.theme,
      accent: appearance.accent,
      tileOpacity: appearance.tileOpacity,
      glassBlurPx: appearance.glassBlur,
      customCss: appearance.customCss,
      recordingState: recordingStatus.state,
      captureKind: recordingStatus.captureKind,
      isTranscribing,
      elapsedMs: recordingStatus.elapsedMs,
      micLevel: recordingStatus.micLevel,
      appLevel: recordingStatus.appLevel,
      micSilentSecs: recordingStatus.micSilentSecs ?? 0,
      appSilentSecs: recordingStatus.appSilentSecs ?? 0,
      virtualOutputActive: Boolean(virtualOutputStatus?.active),
      callProposal: callProposal
        ? {
            title: callProposal.suggestedTitle,
            appName: callProposal.appDisplayName,
            mode:
              callProposal.mode === "auto_record"
                ? "auto_record"
                : "notify_only",
            countdownSecs: callCountdown,
          }
        : null,
      notesContextLabel,
      meetingNotesMd: isSpontaneousLiveSession
        ? liveSessionNotes
        : meetingNotesDraft,
      privateNoteMd: isSpontaneousLiveSession
        ? liveSessionPrivateNote
        : privateNoteDraft,
      privateNoteRevealed,
      markers: liveSessionMarkers,
      lastSavedLabel,
    };
  }, [
    activeCapture?.title,
    appearance.accent,
    appearance.customCss,
    appearance.glassBlur,
    appearance.theme,
    appearance.tileOpacity,
    callCountdown,
    callProposal,
    isSpontaneousLiveSession,
    isTranscribing,
    liveSessionMarkers,
    liveSessionNotes,
    liveSessionPrivateNote,
    meetingNotesDraft,
    meetingNotesSaving,
    privateNoteDraft,
    privateNoteRevealed,
    recordingStatus.appLevel,
    recordingStatus.appSilentSecs,
    recordingStatus.captureKind,
    recordingStatus.elapsedMs,
    recordingStatus.micLevel,
    recordingStatus.micSilentSecs,
    recordingStatus.state,
    virtualOutputStatus?.active,
  ]);

  const handleCompanionAction = useCallback(
    (action: CompanionActionPayload) => {
      switch (action.type) {
        case "toggle_pause":
          void handlePauseResumeRecording();
          break;
        case "stop_recording":
          void handleStopRecording();
          break;
        case "flag_moment":
          handleFlagMoment(action.label);
          break;
        case "open_scratchpad":
          handleOpenLiveScratchpad();
          break;
        case "hide_scratchpad":
          handleHideLiveScratchpad();
          break;
        case "hide_pill":
          setCompanionPillDismissed(true);
          if (isTauriRuntime()) {
            void client.syncCompanionPill(false).catch(() => {});
          }
          break;
        case "show_main":
          if (isTauriRuntime()) {
            void client.dispatchCompanionAction({ type: "show_main" }).catch(() => {});
          }
          break;
        case "update_meeting_notes":
          if (isRecording && !activeSessionPreparedCaptureIdRef.current) {
            setLiveSessionNotes(action.contentMd);
          } else {
            handleMeetingNotesChange(action.contentMd);
          }
          break;
        case "update_private_note":
          if (isRecording && !activeSessionPreparedCaptureIdRef.current) {
            setLiveSessionPrivateNote(action.contentMd);
          } else {
            setPrivateNoteDraft(action.contentMd);
            setLiveSessionPrivateNote(action.contentMd);
            if (activeCapture) {
              void client
                .upsertPrivateNote(activeCapture.id, action.contentMd)
                .then((saved) => setPrivateNote(saved))
                .catch(() => {});
            }
          }
          break;
        case "toggle_private_reveal":
          setPrivateNoteRevealed((prev) => !prev);
          break;
        case "remove_marker":
          setLiveSessionMarkers((prev) =>
            prev.filter((m) => m.id !== action.markerId)
          );
          break;
        case "start_call_now":
          if (callProposal) {
            void startRecordingNow(
              "Capture-Meeting",
              callProposal.suggestedTitle
            );
          }
          break;
        case "cancel_call_proposal":
          if (callProposal) {
            dismissedCallKeyRef.current = callProposal.detectionKey;
          }
          setCallProposal(null);
          setCallCountdown(0);
          break;
      }
    },
    [
      activeCapture,
      callProposal,
      client,
      handleFlagMoment,
      handleHideLiveScratchpad,
      handleMeetingNotesChange,
      handleOpenLiveScratchpad,
      handlePauseResumeRecording,
      handleStopRecording,
      isRecording,
      startRecordingNow,
    ]
  );

  const companionActionHandlerRef = useRef(handleCompanionAction);
  companionActionHandlerRef.current = handleCompanionAction;

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    let unsub: (() => void) | null = null;
    void client
      .subscribeCompanionActions((action) => {
        companionActionHandlerRef.current(action);
      })
      .then((fn) => {
        if (active) {
          unsub = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      active = false;
      if (unsub) unsub();
    };
  }, [client]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void client.syncCompanionPill(shouldShowCompanionPill).catch(() => {});
  }, [client, shouldShowCompanionPill]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    if (!shouldShowCompanionPill && !liveScratchpadOpen) return;
    void client.publishCompanionState(companionStatePayload).catch(() => {});
  }, [
    client,
    companionStatePayload,
    liveScratchpadOpen,
    shouldShowCompanionPill,
  ]);

  const needsSetup =
    transcription !== null &&
    (!(transcription.runtime?.installed ?? false) ||
      !transcription.models.some(
        (m) => m.role === "asr" && m.availability !== "downloadable"
      ));
  const isHome = mode === "home";

  return (
    <div
      className={`vh-v11-root ${isHome ? "is-home" : "is-workspace"}`}
      data-glass-mode={appearance.theme}
    >
      {/* Top-right viewport controls when on Home (keeps center launcher sculptural & pure) */}
      {isHome && (
        <div className="vh-home-corner-controls">
          {appUpdateInfo?.updateAvailable && (
            <button
              type="button"
              className="vh-update-dock-badge"
              onClick={() => openSettings("appearance")}
              aria-label={`Update v${appUpdateInfo.latestVersion} available`}
            >
              <IconDownload size={13} />
              <span>Update v{appUpdateInfo.latestVersion}</span>
            </button>
          )}
          <button
            type="button"
            className="vh-icon-pill"
            onClick={() => void handleToggleGlassLook()}
            aria-label="Toggle Light Glassy and Smoky Glassy"
            title={
              appearance.theme === "white-glass"
                ? "Switch to Smoky Glassy"
                : "Switch to Light Glassy"
            }
          >
            <IconSunMoon size={16} />
          </button>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={() => openSettings("models")}
            aria-label="Open Settings"
            title="Settings"
          >
            <IconSettings size={16} />
          </button>
        </div>
      )}

      {/* Action Pill Dock — centered sculptural glass on Home, floating topbar in Workspace */}
      <header className={`vh-action-dock ${isHome ? "is-launcher" : "is-docked vh-topbar"}`}>
        {!isHome && (
          <div className="vh-brand-group">
            {sidebarCollapsed && (
              <button
                type="button"
                className="vh-icon-pill"
                onClick={() => setSidebarCollapsed(false)}
                aria-label="Show sidebar"
                title="Show sidebar (Ctrl+\)"
              >
                <IconPanelLeft size={15} />
              </button>
            )}
            <button
              type="button"
              className="vh-brand-pill"
              onClick={() => navigateToMode("home")}
              title="Return to Home"
            >
              <VoiceHarnessLogo size={22} />
              <span>Voice Harness</span>
            </button>
          </div>
        )}

        {isHome && (
          <div className="vh-home-hero">
            <div className="vh-home-brand-row">
              <VoiceHarnessLogo size={32} />
              <h1 className="vh-home-title">Voice Harness</h1>
            </div>
            <p className="vh-home-status" role="status">
              <span
                className={`vh-status-dot ${
                  needsSetup ? "is-warn" : isRecording ? "is-rec" : "is-ready"
                }`}
              />
              <span>{modelWarmStatus}</span>
            </p>
          </div>
        )}

        <nav className="vh-primary-pills" aria-label="Primary actions">
          {isRecording ? (
            <button
              type="button"
              className="vh-hero-pill vh-hero-pill-record vh-magnetic is-recording"
              disabled={isTranscribing}
              onClick={() => void handleStopRecording()}
              aria-pressed={true}
            >
              <IconMic size={16} />
              <span>Stop · {formatElapsed(recordingStatus.elapsedMs)}</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                className="vh-hero-pill vh-hero-pill-record vh-magnetic"
                onClick={() => {
                  setSettingsOpen(false);
                  setSettingsReturnToHome(false);
                  void startRecordingNow("Capture-Meeting");
                }}
                title="Start Meeting capture (Mic + System audio + Diarization)"
              >
                <IconRadio size={16} />
                <span>Record Meeting</span>
              </button>
              <button
                type="button"
                className="vh-hero-pill vh-magnetic"
                onClick={() => {
                  setSettingsOpen(false);
                  setSettingsReturnToHome(false);
                  void startRecordingNow("Capture-Single");
                }}
                title="Quick voice dictation (Microphone only · Ctrl+Shift+D)"
              >
                <IconMic size={16} />
                <span>Dictate</span>
              </button>
            </>
          )}

          {!isHome && (
            <button
              type="button"
              className={`vh-hero-pill vh-magnetic ${
                !settingsOpen && mode === "scrub" ? "is-active" : ""
              }`}
              onClick={() => navigateToMode("scrub")}
              title="Daily Scrub · Morning Brief & Pre-Call Prep"
            >
              <IconBrief size={15} />
              <span>Daily Scrub</span>
              {dueTodayCount > 0 && (
                <span className="vh-pill-badge num">{dueTodayCount}</span>
              )}
            </button>
          )}

          <button
            type="button"
            className={`vh-hero-pill vh-magnetic ${
              !settingsOpen && mode === "calendar" ? "is-active" : ""
            }`}
            onClick={() => navigateToMode("calendar")}
          >
            <IconCalendar size={16} />
            <span>Calendar</span>
          </button>

          {!isHome && (
            <button
              type="button"
              className={`vh-hero-pill vh-magnetic ${
                !settingsOpen && mode === "split" ? "is-active" : ""
              }`}
              onClick={() => {
                setSettingsOpen(false);
                setSettingsReturnToHome(false);
                setMode((m) => (m === "split" ? "notes" : "split"));
              }}
              title="Calendar & Notes Split View"
            >
              <IconColumns size={15} />
              <span>Split</span>
            </button>
          )}

          <button
            type="button"
            className={`vh-hero-pill vh-magnetic ${
              !settingsOpen && mode === "notes" ? "is-active" : ""
            }`}
            onClick={() => navigateToMode("notes")}
          >
            <IconNote size={16} />
            <span>Notes</span>
          </button>

          {!isHome && (
            <button
              type="button"
              className={`vh-hero-pill vh-magnetic ${
                !settingsOpen && mode === "review" ? "is-active" : ""
              }`}
              onClick={() => {
                navigateToMode("review");
                if (activeWorkspaceId) {
                  void refreshWeeklyReview(activeWorkspaceId, reviewPeriodDays);
                }
              }}
              title="Mon/Fri Personal Review & Private Coaching"
            >
              <IconBarChart size={15} />
              <span>Review</span>
            </button>
          )}
        </nav>

        {!isHome && (
          <div className="vh-dock-right">
            {appUpdateInfo?.updateAvailable && (
              <button
                type="button"
                className="vh-update-dock-badge"
                onClick={() => openSettings("appearance")}
                aria-label={`Update v${appUpdateInfo.latestVersion} available`}
              >
                <IconDownload size={13} />
                <span>Update v{appUpdateInfo.latestVersion}</span>
              </button>
            )}
            <button
              type="button"
              className="vh-icon-pill"
              onClick={() => void handleToggleGlassLook()}
              aria-label="Toggle Light Glassy and Smoky Glassy"
              title={
                appearance.theme === "white-glass"
                  ? "Switch to Smoky Glassy"
                  : "Switch to Light Glassy"
              }
            >
              <IconSunMoon size={16} />
            </button>
            <button
              type="button"
              className={`vh-icon-pill ${settingsOpen ? "is-active" : ""}`}
              aria-pressed={settingsOpen}
              onClick={() => {
                if (settingsOpen) {
                  closeSettings();
                } else {
                  openSettings("models");
                }
              }}
              aria-label="Open Settings"
              title="Settings"
            >
              <IconSettings size={16} />
            </button>
          </div>
        )}
      </header>

      {/* Non-focus-stealing Floating Call Listener Banner */}
      {callProposal && !isRecording && (
        <div
          className="vh-call-listener-banner"
          role="status"
          aria-live="polite"
          aria-label="Detected active call"
        >
          <IconBell size={15} />
          <div className="vh-call-listener-copy">
            <strong>
              {callProposal.matchedCalendarTitle
                ? `Call detected: ${callProposal.matchedCalendarTitle}`
                : `Active call in ${callProposal.appDisplayName}`}
            </strong>
            <span className="vh-muted-copy">
              {callProposal.mode === "auto_record" && callCountdown > 0
                ? `Auto-recording starts in ${callCountdown}s…`
                : callProposal.triggerReason}
            </span>
          </div>
          <div className="vh-inline-actions">
            <button
              type="button"
              className="vh-pill-btn vh-pill-btn-primary"
              onClick={() =>
                void startRecordingNow(
                  "Capture-Meeting",
                  callProposal.suggestedTitle
                )
              }
            >
              Record Meeting
            </button>
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => {
                dismissedCallKeyRef.current = callProposal.detectionKey;
                setCallProposal(null);
                setCallCountdown(0);
              }}
            >
              {callProposal.mode === "auto_record" ? "Cancel" : "Dismiss"}
            </button>
          </div>
        </div>
      )}

      {/* Subtle in-app recording / transcribing banner with live Mic/Sys meters, silence warning, quick mic & Pause/Resume */}
      {(isRecording || isTranscribing) && (
        <div className="vh-live-banner" role="status" aria-live="polite">
          <span className={`vh-live-dot ${isPaused ? "is-paused" : ""}`} />
          <span className="num">
            {isTranscribing
              ? "Transcribing locally…"
              : `${isPaused ? "Paused" : "Recording"} ${
                  recordingStatus.captureKind === "Capture-Meeting"
                    ? "Meeting (Mic + System)"
                    : "Dictation"
                } · ${formatElapsed(recordingStatus.elapsedMs)}`}
          </span>
          {isRecording && (
            <>
              <div className="vh-live-meters" aria-label="Live audio input levels">
                <div className="vh-meter-item">
                  <span className="vh-meter-label">Mic</span>
                  <div className="vh-meter-track" aria-hidden="true">
                    <div
                      className="vh-meter-fill"
                      style={{
                        width: `${Math.round(
                          Math.min(1, Math.max(0.06, recordingStatus.micLevel)) *
                            100
                        )}%`,
                      }}
                    />
                  </div>
                </div>
                {recordingStatus.captureKind === "Capture-Meeting" && (
                  <div className="vh-meter-item">
                    <span className="vh-meter-label">Sys</span>
                    <div className="vh-meter-track" aria-hidden="true">
                      <div
                        className="vh-meter-fill is-sys"
                        style={{
                          width: `${Math.round(
                            Math.min(
                              1,
                              Math.max(0.06, recordingStatus.appLevel)
                            ) * 100
                          )}%`,
                        }}
                      />
                    </div>
                  </div>
                )}
              </div>

              {(recordingStatus.micSilentSecs ?? 0) >= 12 && (
                <span className="vh-silence-warn" role="alert">
                  No mic audio detected
                </span>
              )}
              {recordingStatus.captureKind === "Capture-Meeting" &&
                (recordingStatus.appSilentSecs ?? 0) >= 12 && (
                  <span className="vh-silence-warn" role="alert">
                    No system audio — check PipeWire output
                  </span>
                )}

              {audioInputDevices.length > 0 && (
                <div className="vh-quick-mic-wrap">
                  <button
                    type="button"
                    className={`vh-ghost-pill ${quickMicOpen ? "is-active" : ""}`}
                    aria-label="Quick switch microphone"
                    aria-expanded={quickMicOpen}
                    onClick={() => setQuickMicOpen((v) => !v)}
                  >
                    <IconMic size={13} />
                    <span>Mic</span>
                  </button>
                  {quickMicOpen && (
                    <GlassSelect
                      value={capturePrefs.preferredMicDeviceId ?? "default"}
                      options={[
                        { value: "default", label: "System default mic" },
                        ...audioInputDevices.map((d) => ({
                          value: d.id,
                          label: d.description || d.name,
                        })),
                      ]}
                      ariaLabel="Quick microphone device"
                      align="right"
                      onChange={async (nextId) => {
                        const nextMic = nextId === "default" ? null : nextId;
                        try {
                          const updated =
                            await client.updateCaptureWorkbenchPrefs({
                              ...capturePrefs,
                              preferredMicDeviceId: nextMic,
                            });
                          setCapturePrefs(updated);
                          setQuickMicOpen(false);
                          showToast("Microphone input updated.");
                        } catch (err) {
                          showToast(
                            err instanceof Error
                              ? err.message
                              : "Could not switch microphone"
                          );
                        }
                      }}
                    />
                  )}
                </div>
              )}

              <div className="vh-inline-actions">
                <button
                  type="button"
                  className="vh-ghost-pill"
                  aria-label="Flag moment"
                  title="Flag timestamp marker"
                  onClick={() => handleFlagMoment()}
                >
                  <IconBookmark size={13} />
                  <span>Flag</span>
                </button>
                <button
                  type="button"
                  className={`vh-ghost-pill ${liveScratchpadOpen ? "is-active" : ""}`}
                  aria-label="Pop out Live Scratchpad"
                  title="Open detachable Live Scratchpad"
                  onClick={() => handleOpenLiveScratchpad()}
                >
                  <IconPopOut size={13} />
                  <span>Scratchpad</span>
                </button>
                <button
                  type="button"
                  className={`vh-live-pause-btn ${isPaused ? "is-paused" : ""}`}
                  aria-pressed={isPaused}
                  onClick={() => void handlePauseResumeRecording()}
                >
                  {isPaused ? "Resume" : "Pause"}
                </button>
                <button
                  type="button"
                  className="vh-pill-btn"
                  disabled={isTranscribing}
                  onClick={() => void handleStopRecording()}
                >
                  Finish &amp; Transcribe
                </button>
              </div>
            </>
          )}
        </div>
      )}

      {/* First-run / missing-model gentle Setup card on Home */}
      {isHome && needsSetup && (
        <section className="vh-setup-banner" aria-label="First-run speech setup">
          <div>
            <h2>Choose your local speech model</h2>
            <p className="vh-muted-copy">
              System language detected:{" "}
              <strong>{(transcription?.detectedLocale ?? "de").toUpperCase()}</strong>.
              Recommended: <strong>Parakeet Ultra (Q8_0)</strong> + native engine (~22 MB).
            </p>
          </div>
          <button
            type="button"
            className="vh-pill-btn vh-pill-btn-primary"
            onClick={() => openSettings("models")}
          >
            Open Setup
          </button>
        </section>
      )}

      {/* Calm Home Shortcut Hints */}
      {isHome && !loading && (
        <div className="vh-home-footer-hints">
          <span>
            Press <kbd>Ctrl+Shift+D</kbd> to dictate
          </span>
          <span>·</span>
          <span>
            <kbd>Ctrl+K</kbd> to search
          </span>
          {dueTodayCount > 0 && (
            <>
              <span>·</span>
              <button
                type="button"
                className="vh-inline-link"
                onClick={() => setMode("scrub")}
              >
                Daily Scrub ({dueTodayCount} due)
              </button>
            </>
          )}
        </div>
      )}

      {/* Clean 2-Column Workspace (Resizable Left Sidebar + Calm Center Focus; Right Open & Transparent) */}
      {!isHome && (
        <div className="vh-workspace-flex">
          {!sidebarCollapsed && (
            <MinimalSidebar
              archive={visibleArchive}
              hub={hub}
              activeCaptureId={activeCapture?.id ?? null}
              activeCapture={activeCapture}
              selectedProjectId={selectedProjectId}
              selectedPersonId={selectedPersonId}
              knownSpeakersByCapture={knownSpeakersByCapture}
              customFolders={customFolders}
              workspaceTags={workspaceTags}
              sortRules={sortRules}
              widthPx={sidebarWidth}
              onResizeWidth={handleResizeSidebar}
              onCollapse={() => setSidebarCollapsed(true)}
              onSelectCapture={(id) => {
                setSettingsOpen(false);
                setSettingsReturnToHome(false);
                if (mode !== "split") setMode("notes");
                void openCapture(id);
              }}
              onSelectProject={(proj) => {
                setSettingsOpen(false);
                setSettingsReturnToHome(false);
                setSelectedProjectId((prev) =>
                  prev === proj.id ? null : proj.id
                );
                setSelectedPersonId(null);
                if (mode !== "split") setMode("notes");
              }}
              onSelectPerson={(person) => {
                setSettingsOpen(false);
                setSettingsReturnToHome(false);
                setSelectedPersonId((prev) =>
                  prev === person.id ? null : person.id
                );
                setSelectedProjectId(null);
                if (mode !== "split") setMode("notes");
              }}
              onCreateProject={async (name) => {
                if (!activeWorkspaceId) return;
                const created = await client.upsertProject({
                  workspaceId: activeWorkspaceId,
                  name,
                });
                await refreshHub(activeWorkspaceId);
                setSelectedProjectId(created.id);
                setSelectedPersonId(null);
                showToast(`Project "${created.name}" created.`);
              }}
              onQuickCreateProject={async (name) => {
                if (!activeWorkspaceId) return;
                const created = await client.upsertProject({
                  workspaceId: activeWorkspaceId,
                  name,
                });
                await refreshHub(activeWorkspaceId);
                setSelectedProjectId(created.id);
                setSelectedPersonId(null);
                if (mode !== "split") setMode("notes");
                showToast(`Project "${created.name}" created.`);
              }}
              onQuickCreatePerson={async (name) => {
                if (!activeWorkspaceId) return;
                const created = await client.upsertPerson({
                  workspaceId: activeWorkspaceId,
                  name,
                });
                await refreshHub(activeWorkspaceId);
                setSelectedPersonId(created.id);
                setSelectedProjectId(null);
                if (mode !== "split") setMode("notes");
                showToast(`Person "${created.name}" created.`);
              }}
              onCreateCustomFolder={(folderPath) => {
                setCustomFolders((prev) => {
                  if (prev.includes(folderPath)) return prev;
                  const next = [...prev, folderPath];
                  try {
                    window.localStorage.setItem(
                      "vh-custom-folders",
                      JSON.stringify(next)
                    );
                  } catch {
                    // ignore storage errors
                  }
                  return next;
                });
                showToast(`Folder "${folderPath}" added.`);
              }}
              onChangeSortRules={(rules) => {
                setSortRules(rules);
                if (activeWorkspaceId) void refreshArchive(activeWorkspaceId, rules);
              }}
              onQuickAttachTag={handleQuickAttachTag}
              onQuickLinkProject={handleQuickLinkProject}
              onQuickMoveToFolder={handleQuickMoveToFolder}
              onQuickTogglePin={handleQuickTogglePin}
              onQuickDeleteCapture={handleQuickDeleteCapture}
              onQuickAutoTag={handleAutoTagCapture}
              onOpenSearch={() => setSearchOpen(true)}
              onOpenImport={() => setImportOpen(true)}
            />
          )}

          <main
            ref={focusCanvasRef}
            className={`vh-focus-canvas vh-workspace-main ${
              settingsOpen
                ? "is-settings"
                : mode === "split"
                  ? "is-split"
                  : ""
            }`}
            aria-label="Workspace content"
          >
            {settingsOpen ? (
              <SettingsModal
                inline={true}
                open={settingsOpen}
                initialTab={settingsTab}
                onClose={closeSettings}
                workspaces={workspaces}
                activeWorkspaceId={activeWorkspaceId}
                onSelectWorkspace={async (wsId) => {
                  const boot = await client.setActiveWorkspace(wsId);
                  await applyWorkspaceSwitch(boot);
                }}
                onCreateWorkspace={async (name) => {
                  const ws = await client.createWorkspace(name);
                  const boot = await client.setActiveWorkspace(ws.id);
                  await applyWorkspaceSwitch(boot);
                }}
                appearance={appearance}
                onUpdateAppearance={async (input: UpdateAppearanceInput) => {
                  const updated = await client.updateAppearance(input);
                  setAppearance(updated);
                  applyAppearanceToDom(updated);
                }}
                chimeEnabled={chimeEnabled}
                onToggleChime={handleToggleChime}
                capturePrefs={capturePrefs}
                onUpdateCapturePrefs={async (prefs) => {
                  const updated = await client.updateCaptureWorkbenchPrefs(prefs);
                  setCapturePrefs(updated);
                }}
                audioInputDevices={audioInputDevices}
                onRefreshAudioDevices={async () => {
                  const [devices, outDevices, voStatus] = await Promise.all([
                    client.listAudioInputDevices(),
                    client.listAudioOutputDevices().catch(() => []),
                    client.getVirtualOutputStatus().catch(() => null),
                  ]);
                  setAudioInputDevices(devices);
                  setAudioOutputDevices(outDevices);
                  if (voStatus) setVirtualOutputStatus(voStatus);
                }}
                audioOutputDevices={audioOutputDevices}
                virtualOutputStatus={virtualOutputStatus}
                onUpdateVirtualOutputConfig={async (cfg) => {
                  const nextStatus = await client.updateVirtualOutputConfig(cfg);
                  setVirtualOutputStatus(nextStatus);
                }}
                syncStatus={syncStatus}
                onConfigureSync={async (input) => {
                  const nextStatus = await client.configureSync(input);
                  setSyncStatus(nextStatus);
                  return nextStatus;
                }}
                onRunSyncNow={async () => {
                  const report = await client.runSyncNow(activeWorkspaceId);
                  await Promise.all([
                    refreshArchive(activeWorkspaceId),
                    refreshHub(activeWorkspaceId),
                    client
                      .getSyncStatus(activeWorkspaceId)
                      .then((snap) => {
                        if (snap) setSyncStatus(snap);
                      })
                      .catch(() => {}),
                  ]);
                  return report;
                }}
                onClearSyncKey={async () => {
                  const nextStatus = await client.clearSyncKey(activeWorkspaceId);
                  setSyncStatus(nextStatus);
                  return nextStatus;
                }}
                retentionPolicies={retentionPolicies}
                onUpdateRetentionPolicy={async (
                  area: Area,
                  retainDays: number | null,
                  enabled: boolean
                ) => {
                  await client.updateRetentionPolicy(
                    activeWorkspaceId,
                    area,
                    retainDays,
                    enabled
                  );
                  const updated = await client.listRetentionPolicies(activeWorkspaceId);
                  setRetentionPolicies(updated);
                }}
                onRunRetentionSweep={async () => {
                  const report = await client.runRetentionSweep(activeWorkspaceId);
                  await refreshArchive(activeWorkspaceId);
                  if (activeCapture) {
                    await openCapture(activeCapture.id, currentTimeMs);
                  }
                  return report;
                }}
                transcription={transcription}
                onSelectLocalModel={async (modelId, useVulkan, languageHint) => {
                  const prevDefault = transcription?.workspaceDefault;
                  const backendMode = prevDefault?.backendMode ?? "local_gguf";
                  const nextComputeTarget = useVulkan ? "vulkan" : "cpu_only";
                  const needsReload =
                    backendMode === "local_gguf" &&
                    (prevDefault?.computeTarget !== nextComputeTarget ||
                      prevDefault?.localModelId !== modelId);
                  await client.setWorkspaceTranscriptionSelection(activeWorkspaceId, {
                    backendMode,
                    localModelId: modelId,
                    computeTarget: nextComputeTarget,
                    cloudProvider: prevDefault?.cloudProvider ?? "groq_whisper",
                    cloudModel: prevDefault?.cloudModel ?? "whisper-large-v3-turbo",
                    languageHint,
                  });
                  const warmed = needsReload
                    ? await client
                        .warmupTranscriptionModel(activeWorkspaceId)
                        .catch(() => null)
                    : null;
                  const trSnap = await refreshAuxiliary(
                    activeWorkspaceId,
                    activeCapture?.id
                  );
                  if (trSnap) updateModelWarmStatusFromSnap(trSnap, warmed);
                }}
                onDownloadModel={async (modelId) => {
                  try {
                    await client.downloadSpeechModel(modelId, (progress) =>
                      setAsrDownloadProgress(progress)
                    );
                    const trSnap = await refreshAuxiliary(
                      activeWorkspaceId,
                      activeCapture?.id
                    );
                    if (trSnap) updateModelWarmStatusFromSnap(trSnap);
                  } finally {
                    setAsrDownloadProgress(null);
                  }
                }}
                onInstallRuntime={async () => {
                  await client.installNativeRuntime();
                  const trSnap = await refreshAuxiliary(
                    activeWorkspaceId,
                    activeCapture?.id
                  );
                  if (trSnap) updateModelWarmStatusFromSnap(trSnap);
                }}
                onWarmupModel={async () => {
                  const warmed = await client.warmupTranscriptionModel(activeWorkspaceId);
                  const trSnap = await refreshAuxiliary(
                    activeWorkspaceId,
                    activeCapture?.id
                  );
                  if (trSnap) {
                    updateModelWarmStatusFromSnap(trSnap, warmed);
                  } else {
                    setModelWarmStatus(
                      warmed.loadedBackend
                        ? `Model ready · ${warmed.loadedBackend}`
                        : "Model ready"
                    );
                  }
                }}
                calendar={calendar}
                onAddIcsUrl={async (label, url) => {
                  await client.upsertCalendarSource({
                    workspaceId: activeWorkspaceId,
                    provider: "ics_url",
                    label,
                    endpointOrPath: url,
                    enabled: true,
                  });
                  const next = await client.listCalendarView(activeWorkspaceId, 7, true);
                  setCalendar(next);
                }}
                onConnectGoogleCalendar={async (token, label) => {
                  await client.setGoogleCalendarToken(token);
                  await client.upsertCalendarSource({
                    workspaceId: activeWorkspaceId,
                    provider: "google_calendar",
                    label: label || "Google Calendar",
                    enabled: true,
                  });
                  const next = await client.listCalendarView(activeWorkspaceId, 7, true);
                  setCalendar(next);
                }}
                onClearGoogleCalendar={async () => {
                  await client.clearGoogleCalendarToken();
                  const next = await client.listCalendarView(activeWorkspaceId, 7, false);
                  setCalendar(next);
                }}
                onConnectOutlookCalendar={async (token, label) => {
                  await client.setOutlookCalendarToken(token);
                  await client.upsertCalendarSource({
                    workspaceId: activeWorkspaceId,
                    provider: "outlook_calendar",
                    label: label || "Outlook Calendar",
                    enabled: true,
                  });
                  const next = await client.listCalendarView(activeWorkspaceId, 7, true);
                  setCalendar(next);
                }}
                onClearOutlookCalendar={async () => {
                  await client.clearOutlookCalendarToken();
                  const next = await client.listCalendarView(activeWorkspaceId, 7, false);
                  setCalendar(next);
                }}
                onImportIcsText={async (label, raw) => {
                  await client.importIcsContent(activeWorkspaceId, label, raw);
                  const next = await client.listCalendarView(activeWorkspaceId, 7, true);
                  setCalendar(next);
                }}
                onRemoveCalendarSource={async (sourceId) => {
                  await client.removeCalendarSource(sourceId);
                  const next = await client.listCalendarView(activeWorkspaceId, 7, true);
                  setCalendar(next);
                }}
                notionConfig={notionConfig}
                onSaveNotionConfig={async (
                  parentKind: NotionParentKind,
                  parentId: string,
                  apiKey: string,
                  titleProperty?: string,
                  includeTranscript?: boolean
                ) => {
                  if (apiKey.trim()) {
                    await client.setNotionApiKey(apiKey.trim());
                  }
                  const updated = await client.updateNotionConfig({
                    parentKind,
                    parentId,
                    titleProperty,
                    includeTranscript,
                  });
                  setNotionConfig(updated);
                }}
                onClearNotionKey={async () => {
                  const updated = await client.clearNotionApiKey();
                  setNotionConfig(updated);
                }}
                onTestNotionConnection={async () => client.testNotionConnection()}
                mcpStatus={mcpStatus}
                onInstallMcp={async () => {
                  const updated = await client.installClaudeDesktopMcp();
                  setMcpStatus(updated);
                }}
                llmSettings={llmSettings}
                onSetLlmKey={async (providerId, apiKey) => {
                  await client.setLlmProviderApiKey(providerId, apiKey);
                  const next = await client.listLlmProviders();
                  setLlmSettings(next);
                }}
                onClearLlmKey={async (providerId) => {
                  await client.clearLlmProviderApiKey(providerId);
                  const next = await client.listLlmProviders();
                  setLlmSettings(next);
                }}
                localLlmStatus={localLlmStatus}
                onUpdateLocalLlmConfig={async (cfg) => {
                  const updated = await client.updateLocalLlmConfig(cfg);
                  setLocalLlmStatus(updated);
                }}
                onApplySetupProfile={async (profile: SetupProfileMode) => {
                  if (!activeWorkspaceId) return;
                  const updated = await client.applySetupProfile(
                    activeWorkspaceId,
                    profile
                  );
                  setLocalLlmStatus(updated);
                  await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
                }}
                onInstallLocalLlmRuntime={async () => {
                  try {
                    const updated = await client.installLocalLlmRuntime((progress) =>
                      setLocalLlmDownloadProgress(progress)
                    );
                    setLocalLlmStatus(updated);
                  } finally {
                    setLocalLlmDownloadProgress(null);
                  }
                }}
                onDownloadLocalLlmModel={async (modelId: string) => {
                  try {
                    const updated = await client.downloadLocalLlmModel(
                      modelId,
                      (progress) => setLocalLlmDownloadProgress(progress)
                    );
                    setLocalLlmStatus(updated);
                  } finally {
                    setLocalLlmDownloadProgress(null);
                  }
                }}
                onSelectCloudSttProvider={async (provider: CloudSttProvider) => {
                  if (!activeWorkspaceId) return;
                  const cur = transcription?.workspaceDefault;
                  await client.setWorkspaceTranscriptionSelection(activeWorkspaceId, {
                    backendMode: "cloud_stt",
                    localModelId: cur?.localModelId ?? "parakeet-ultra-Q8_0",
                    computeTarget: cur?.computeTarget ?? "cpu_only",
                    cloudProvider: provider,
                    cloudModel:
                      provider === "deepgram"
                        ? "nova-3"
                        : provider === "openai_audio"
                          ? "whisper-1"
                          : "whisper-large-v3-turbo",
                    languageHint: cur?.languageHint ?? null,
                  });
                  await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
                }}
                onSetCloudSttKey={async (provider: CloudSttProvider, apiKey: string) => {
                  await client.setCloudSttApiKey(provider, apiKey);
                  if (activeWorkspaceId) {
                    await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
                  }
                }}
                listenerConfig={listenerConfig}
                onUpdateListenerConfig={async (cfg) => {
                  const updated = await client.updateListenerConfig(cfg);
                  setListenerConfig(updated);
                }}
                tracking={tracking}
                onToggleTracking={async (enabled, autoAnalyze) => {
                  await client.updateTrackingSettings({
                    workspaceId: activeWorkspaceId,
                    enabled,
                    autoAnalyzeOnTranscribe: autoAnalyze,
                  });
                  const next = await client.getTrackingSnapshot(
                    activeWorkspaceId,
                    activeCapture?.id
                  );
                  setTracking(next);
                }}
                githubContext={githubContext}
                onSetGithubToken={async (token) => {
                  await client.setGithubContextToken(token);
                  if (activeWorkspaceId) {
                    const snap = await client.getGithubContextSnapshot(activeWorkspaceId);
                    setGithubContext(snap);
                  }
                }}
                onClearGithubToken={async () => {
                  await client.clearGithubContextToken();
                  if (activeWorkspaceId) {
                    const snap = await client.getGithubContextSnapshot(activeWorkspaceId);
                    setGithubContext(snap);
                  }
                }}
                onLinkGithubRepo={async (ownerRepo) => {
                  if (!activeWorkspaceId) return;
                  await client.linkGithubRepo(activeWorkspaceId, ownerRepo);
                  const snap = await client.getGithubContextSnapshot(activeWorkspaceId);
                  setGithubContext(snap);
                }}
                onUnlinkGithubRepo={async (repoId) => {
                  await client.unlinkGithubRepo(repoId);
                  if (activeWorkspaceId) {
                    const snap = await client.getGithubContextSnapshot(activeWorkspaceId);
                    setGithubContext(snap);
                  }
                }}
                onSyncGithubRepo={async (repoId) => {
                  if (!activeWorkspaceId) return 0;
                  const items = await client.syncGithubRepo(activeWorkspaceId, repoId);
                  const snap = await client.getGithubContextSnapshot(activeWorkspaceId);
                  setGithubContext(snap);
                  return items.length;
                }}
                voiceyPrefs={voiceyPrefs}
                onUpdateVoiceyPrefs={async (prefs) => {
                  const updated = await client.updateVoiceyPrefs(prefs);
                  setVoiceyPrefs(updated);
                }}
                appUpdateInfo={appUpdateInfo}
                onCheckForUpdates={async () => {
                  const info = await client.checkForAppUpdate();
                  setAppUpdateInfo(info);
                  return info;
                }}
                onDownloadUpdate={async (info) => {
                  try {
                    return await client.downloadAppUpdateAsset(info, (progress) =>
                      setUpdateDownloadProgress(progress)
                    );
                  } finally {
                    setUpdateDownloadProgress(null);
                  }
                }}
                activeCaptureId={activeCapture?.id ?? null}
                updateDownloadProgress={updateDownloadProgress}
                localLlmDownloadProgress={localLlmDownloadProgress}
                asrDownloadProgress={asrDownloadProgress}
                onApplyAndRelaunchUpdate={async (info) => {
                  try {
                    const outcome = await client.applyAndRelaunchAppUpdate(
                      info,
                      (progress) => setUpdateDownloadProgress(progress)
                    );
                    showToast(outcome.message);
                    return outcome;
                  } finally {
                    setUpdateDownloadProgress((prev) =>
                      prev?.phase === "relaunching" ? prev : null
                    );
                  }
                }}
                waylandKeybindSnippets={waylandKeybindSnippets}
                skillsSnapshot={skillsSnapshot}
                onMineSkills={async () => {
                  const report = await client.mineHarnessSkills(activeWorkspaceId);
                  await refreshSkills(activeWorkspaceId);
                  return report;
                }}
                onCompactSkills={async () => {
                  const report = await client.compactHarnessSkills(activeWorkspaceId);
                  await refreshSkills(activeWorkspaceId);
                  return report;
                }}
                onUpsertSkill={async (input: UpsertHarnessSkillInput) => {
                  const saved = await client.upsertHarnessSkill(input);
                  await refreshSkills(activeWorkspaceId);
                  return saved;
                }}
                onSetSkillStatus={async (
                  skillId: string,
                  status: SkillStatus,
                  pinned?: boolean | null
                ) => {
                  const updated = await client.setHarnessSkillStatus(
                    skillId,
                    status,
                    pinned
                  );
                  await refreshSkills(activeWorkspaceId);
                  return updated;
                }}
                onDeleteSkill={async (skillId: string) => {
                  await client.deleteHarnessSkill(skillId);
                  await refreshSkills(activeWorkspaceId);
                }}
                onRollbackSkill={async (skillId: string) => {
                  const restored = await client.rollbackHarnessSkill(skillId);
                  await refreshSkills(activeWorkspaceId);
                  return restored;
                }}
                onRefineSkillLlm={async (skillId: string) => {
                  const refined = await client.refineHarnessSkillLlm(skillId);
                  await refreshSkills(activeWorkspaceId);
                  return refined;
                }}
                onUpdateSkillsPrefs={async (prefs: SkillsPrefs) => {
                  const updated = await client.updateSkillsPrefs(prefs);
                  await refreshSkills(activeWorkspaceId);
                  return updated;
                }}
                onTestMatchSkills={async (captureId: string) =>
                  client.testMatchSkillsForCapture(captureId)
                }
                onExportSkillMarkdown={async (skillId: string) =>
                  client.exportSkillMarkdown(skillId)
                }
                onImportSkillMarkdown={async (rawMd: string) => {
                  const imported = await client.importSkillMarkdown(
                    activeWorkspaceId,
                    rawMd
                  );
                  await refreshSkills(activeWorkspaceId);
                  return imported;
                }}
                harnessMemory={harnessMemory}
                onConfirmMemoryCard={async (input: ConfirmMemoryCardInput) => {
                  const res = await client.confirmMemoryCard(input);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  await refreshActiveCaptureIfHealed(res.healReport?.healedCaptureIds);
                  return res;
                }}
                onIgnoreMemoryCard={async (cardId: string) => {
                  const res = await client.ignoreMemoryCard(cardId);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  return res;
                }}
                onUpsertHarnessVocab={async (input: UpsertHarnessVocabInput) => {
                  const res = await client.upsertHarnessVocab(input);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  return res;
                }}
                onDeleteHarnessVocab={async (vocabId: string) => {
                  await client.deleteHarnessVocab(vocabId);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                }}
                onSelfHealVocab={async (vocabId: string) => {
                  const rep = await client.selfHealWorkspaceVocab(vocabId);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  await refreshActiveCaptureIfHealed(rep.healedCaptureIds);
                  return rep;
                }}
                onAddContextSource={async (input: AddWorkspaceContextSourceInput) => {
                  const res = await client.addWorkspaceContextSource(input);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  return res;
                }}
                onToggleContextSource={async (sourceId: string, enabled: boolean) => {
                  const res = await client.toggleWorkspaceContextSource(
                    sourceId,
                    enabled
                  );
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                  return res;
                }}
                onRemoveContextSource={async (sourceId: string) => {
                  await client.removeWorkspaceContextSource(sourceId);
                  if (activeWorkspaceId) await refreshHarnessMemory(activeWorkspaceId);
                }}
              />
            ) : (
              <>
            {mode === "scrub" && (
              <DailyScrubView
                scrub={hub?.dailyScrub ?? null}
                allCommitments={hub?.commitments ?? []}
                recentCaptures={recentCaptures}
                upcomingEvents={calendar?.events ?? []}
                onOpenCapture={(captureId, jumpMs = 0) => {
                  setMode("notes");
                  void openCapture(captureId, jumpMs);
                }}
                onStartMeetingForEvent={(title) => {
                  void startRecordingNow("Capture-Meeting", title);
                }}
                onMarkCommitmentDone={handleMarkCommitmentDone}
                onDeferCommitment={handleDeferCommitment}
                onPushCommitmentToCalendar={async (commitmentId) => {
                  await handlePushCommitmentToCalendar(commitmentId);
                }}
                onOpenRitual={(kind) => setRitualModalKind(kind)}
                onRefresh={async () => {
                  if (activeWorkspaceId) {
                    await refreshHub(activeWorkspaceId);
                    showToast("Daily Scrub refreshed.");
                  }
                }}
              />
            )}

            {mode === "review" && (
              <ReviewView
                review={weeklyReview}
                periodDays={reviewPeriodDays}
                loading={busyAction === "review"}
                onChangePeriod={async (days) => {
                  setReviewPeriodDays(days);
                  if (activeWorkspaceId) {
                    setBusyAction("review");
                    try {
                      await refreshWeeklyReview(activeWorkspaceId, days);
                    } finally {
                      setBusyAction(null);
                    }
                  }
                }}
                onOpenCapture={(captureId, jumpMs = 0) => {
                  setMode("notes");
                  void openCapture(captureId, jumpMs);
                }}
                onOpenRitual={(kind) => setRitualModalKind(kind)}
              />
            )}

            {(mode === "notes" || mode === "split") && (
              <div className={mode === "split" ? "vh-split-note-pane" : "vh-note-full-pane"}>
                {(selectedProject || selectedPerson) && (
                  <div className="vh-hub-workspace">
                  <HubDetailPanel
                    project={selectedProject}
                    person={selectedPerson}
                    commitments={hub?.commitments ?? []}
                    capturesById={capturesById}
                    onClose={() => {
                      setSelectedProjectId(null);
                      setSelectedPersonId(null);
                    }}
                    onOpenCapture={(cid, jumpMs = 0) => {
                      void openCapture(cid, jumpMs);
                    }}
                    onMarkCommitmentDone={handleMarkCommitmentDone}
                    onDeferCommitment={handleDeferCommitment}
                    onAddCommitment={async (params) => {
                      if (!activeWorkspaceId) return;
                      await client.upsertCommitment({
                        workspaceId: activeWorkspaceId,
                        captureId: activeCapture?.id ?? null,
                        projectId: params.projectId ?? null,
                        personId: params.personId ?? null,
                        direction: params.direction,
                        text: params.text,
                        ownerName: params.ownerName ?? null,
                        dueHint: params.dueHint || null,
                      });
                      await refreshHub(activeWorkspaceId);
                      showToast("Commitment added.");
                    }}
                    onUpdatePerson={async (input: UpsertPersonInput) => {
                      const wsId = input.workspaceId || activeWorkspaceId;
                      if (!wsId) return;
                      const updated = await client.upsertPerson({
                        ...input,
                        workspaceId: wsId,
                      });
                      await refreshHub(wsId);
                      setSelectedPersonId(updated.id);
                      showToast(`Saved "${updated.name}".`);
                    }}
                    onUpdateProject={async (input: UpsertProjectInput) => {
                      const wsId = input.workspaceId || activeWorkspaceId;
                      if (!wsId) return;
                      const updated = await client.upsertProject({
                        ...input,
                        workspaceId: wsId,
                      });
                      await refreshHub(wsId);
                      setSelectedProjectId(updated.id);
                      showToast(`Saved "${updated.name}".`);
                    }}
                    onRefreshProjectBrief={async (projectId: string) => {
                      const updated =
                        await client.refreshProjectRollingBrief(projectId);
                      if (activeWorkspaceId) {
                        await refreshHub(activeWorkspaceId);
                      }
                      setSelectedProjectId(updated.id);
                      showToast(
                        `Refreshed rolling brief for "${updated.name}".`
                      );
                    }}
                  />
                  </div>
                )}
                {activeCapture ? (
              <div className="vh-note-surface">
                <header className="vh-note-header">
                  <div className="vh-note-title-row">
                    {editingTitle ? (
                      <form
                        className="vh-inline-add vh-title-form"
                        onSubmit={async (e) => {
                          e.preventDefault();
                          if (!titleDraft.trim()) return;
                          try {
                            const updated = await client.updateCaptureTitle(
                              activeCapture.id,
                              titleDraft.trim()
                            );
                            setActiveCapture(updated);
                            await refreshArchive(activeWorkspaceId);
                            setEditingTitle(false);
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not rename note"
                            );
                          }
                        }}
                      >
                        <input
                          type="text"
                          className="vh-pill-input vh-title-input"
                          value={titleDraft}
                          onChange={(e) => setTitleDraft(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Escape") setEditingTitle(false);
                          }}
                          aria-label="Note title"
                          autoFocus
                        />
                        <button type="submit" className="vh-pill-btn vh-pill-btn-primary">
                          Save
                        </button>
                      </form>
                    ) : (
                      <h2
                        className="vh-note-title"
                        onClick={() => {
                          setTitleDraft(activeCapture.title);
                          setEditingTitle(true);
                        }}
                        title="Click to rename note"
                      >
                        {activeCapture.title}
                      </h2>
                    )}

                    <div className="vh-note-actions">
                      {/* Smart Copy Split Button + Glass Menu (copies active lens cleanly) */}
                      <div ref={copyMenuRef} className="vh-copy-menu-wrap">
                        <div className="vh-copy-split-group">
                          <button
                            type="button"
                            className="vh-copy-split-main"
                            onClick={() => void handleCopySmart("active")}
                            title={
                              noteLens === "notes"
                                ? "Copy Enhanced / My Notes"
                                : "Copy Verbatim Transcript"
                            }
                          >
                            <IconCopy size={14} />
                            <span>Copy</span>
                          </button>
                          <button
                            type="button"
                            className="vh-copy-split-caret"
                            aria-label="Copy format options"
                            aria-expanded={copyMenuOpen}
                            onClick={() => setCopyMenuOpen((v) => !v)}
                          >
                            <IconChevronDown size={13} />
                          </button>
                        </div>

                        {copyMenuOpen && (
                          <div
                            className="vh-copy-menu-popover"
                            role="menu"
                            aria-label="Copy format menu"
                          >
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              onClick={() => void handleCopySmart("notes")}
                            >
                              <span>Copy Notes</span>
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              onClick={() => void handleCopySmart("transcript")}
                            >
                              <span>Copy Transcript</span>
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              onClick={() => void handleCopySmart("all")}
                            >
                              <span>Copy All</span>
                            </button>
                          </div>
                        )}
                      </div>

                      <button
                        type="button"
                        className="vh-pill-btn"
                        onClick={() => void handleOpenClientRecap()}
                        title="Generate audience-safe Client Recap (excludes private notes)"
                      >
                        <IconSend size={13} />
                        <span>Client Recap</span>
                      </button>
                      <button
                        type="button"
                        className="vh-pill-btn"
                        disabled={busyAction === "notion"}
                        onClick={() => void handleSendToNotion()}
                      >
                        {busyAction === "notion" ? "Sending…" : "Send to Notion"}
                      </button>

                      {/* Clean Glass Overflow Menu for Re-transcribe, Export, Delete Audio, Delete Note */}
                      <div ref={noteMenuRef} className="vh-note-menu-wrap">
                        <button
                          type="button"
                          className="vh-icon-pill"
                          aria-label="Note actions and deletion"
                          aria-expanded={noteMenuOpen}
                          onClick={() => {
                            setNoteMenuOpen((v) => !v);
                            setConfirmDeleteNote(false);
                          }}
                        >
                          <IconMore size={16} />
                        </button>

                        {noteMenuOpen && (
                          <div
                            className="vh-glass-menu"
                            role="menu"
                            aria-label="Note management actions"
                          >
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              disabled={busyAction === "auto-tag"}
                              onClick={() => {
                                setNoteMenuOpen(false);
                                void handleAutoTagCapture(activeCapture.id);
                              }}
                            >
                              <span>Auto-Tag &amp; Classify</span>
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              onClick={() => {
                                setNoteMenuOpen(false);
                                void handleRetranscribe();
                              }}
                              disabled={isTranscribing}
                            >
                              <span>Re-transcribe locally</span>
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              className="vh-glass-menu-item"
                              onClick={() => {
                                setNoteMenuOpen(false);
                                setExportOpen(true);
                              }}
                            >
                              <span>Export Markdown / Audio…</span>
                            </button>
                            <div className="vh-glass-menu-sep" />
                            {activeCapture.mediaStorageKind !== "removed" && (
                              <button
                                type="button"
                                role="menuitem"
                                className="vh-glass-menu-item"
                                disabled={busyAction === "cleanup-audio"}
                                onClick={() => void handleDeleteAudioOnly()}
                              >
                                <IconTrash size={14} />
                                <span>
                                  Delete audio only (keep note)
                                  {activeCapture.mediaSizeBytes
                                    ? ` · ${formatBytesLabel(activeCapture.mediaSizeBytes)}`
                                    : ""}
                                </span>
                              </button>
                            )}
                            {!confirmDeleteNote ? (
                              <button
                                type="button"
                                role="menuitem"
                                className="vh-glass-menu-item is-danger"
                                onClick={() => setConfirmDeleteNote(true)}
                              >
                                <IconTrash size={14} />
                                <span>Delete note &amp; audio…</span>
                              </button>
                            ) : (
                              <button
                                type="button"
                                role="menuitem"
                                className="vh-glass-menu-item is-danger-confirm"
                                disabled={busyAction === "delete-note"}
                                onClick={() => void handleDeleteEntireNote()}
                              >
                                <IconTrash size={14} />
                                <span>Confirm permanent delete</span>
                              </button>
                            )}
                          </div>
                        )}
                      </div>
                    </div>
                  </div>

                  {/* Essential Metadata Line: Date/Time, Duration, Audio Size & Storage State, Folder/Tags */}
                  <div className="vh-note-meta-line" aria-label="Recording metadata">
                    <span className="vh-meta-fact num">
                      {formatRecordedDateTime(activeCapture.recordedAt)}
                    </span>
                    <span className="vh-meta-sep">·</span>
                    <span className="vh-meta-fact num">
                      {formatDurationMs(activeCapture.durationMs)}
                    </span>
                    <span className="vh-meta-sep">·</span>
                    <span className="vh-meta-fact num">
                      {activeCapture.mediaStorageKind === "removed"
                        ? "Audio deleted · Transcript only"
                        : activeCapture.mediaSizeBytes
                          ? `${formatBytesLabel(activeCapture.mediaSizeBytes)} audio`
                          : activeCapture.sourceLabel}
                    </span>
                    {activeCapture.mediaStorageKind === "removed" &&
                      syncStatus?.configured &&
                      syncStatus.remoteBlobCount > 0 && (
                        <button
                          type="button"
                          className="vh-meta-pill"
                          disabled={busyAction === "fetch-synced-audio"}
                          onClick={async () => {
                            const cid = activeCapture.id;
                            setBusyAction("fetch-synced-audio");
                            try {
                              const res = await client.fetchSyncedAudioBlob(cid);
                              await openCapture(cid, currentTimeMs);
                              showToast(
                                `Restored synced audio (${formatBytesLabel(res.bytesRestored)})`
                              );
                            } catch (err) {
                              showToast(
                                err instanceof Error
                                  ? err.message
                                  : "Synced audio blob not available"
                              );
                            } finally {
                              setBusyAction(null);
                            }
                          }}
                        >
                          {busyAction === "fetch-synced-audio"
                            ? "Fetching Audio…"
                            : "Fetch Synced Audio"}
                        </button>
                      )}
                    <span className="vh-meta-sep">·</span>
                    <span className="vh-meta-pill">
                      {activeCapture.folder || activeCapture.area}
                    </span>
                    {activeCapture.tags.map((t) => (
                      <button
                        key={t}
                        type="button"
                        className="vh-meta-pill"
                        title="Click to remove tag"
                        onClick={async () => {
                          const captureId = activeCapture.id;
                          try {
                            const tags = await client.detachTag(captureId, t);
                            setActiveCapture((prev) =>
                              prev && prev.id === captureId
                                ? { ...prev, tags }
                                : prev
                            );
                            await refreshArchive(activeWorkspaceId);
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not remove tag"
                            );
                          }
                        }}
                      >
                        #{t} ×
                      </button>
                    ))}
                    {hub && hub.projects.length > 0 && (
                      <GlassSelect
                        value={linkedProjectId}
                        options={hub.projects.map((p) => ({
                          value: p.id,
                          label: p.name,
                        }))}
                        placeholder="Project…"
                        ariaLabel="Link note to project"
                        className="vh-note-project-select"
                        onChange={async (projectId) => {
                          if (!projectId) return;
                          try {
                            await client.linkCaptureToProject(
                              activeCapture.id,
                              projectId
                            );
                            if (activeWorkspaceId) {
                              await refreshHub(activeWorkspaceId);
                            }
                            const projName =
                              hub.projects.find((p) => p.id === projectId)
                                ?.name ?? "project";
                            showToast(`Linked note to "${projName}".`);
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not link note to project"
                            );
                          }
                        }}
                      />
                    )}
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      onClick={() => {
                        setFolderDraft(activeCapture.folder ?? "");
                        setEditingFolder((v) => !v);
                      }}
                    >
                      Move / Tag
                    </button>
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      disabled={busyAction === "auto-tag"}
                      onClick={() => void handleAutoTagCapture(activeCapture.id)}
                      title="Auto-tag & classify note locally"
                    >
                      {busyAction === "auto-tag" ? "Tagging…" : "Auto-Tag"}
                    </button>
                  </div>

                  {matchingUnlinkedEvent && (
                    <div className="vh-retro-cal-chip" role="status">
                      <button
                        type="button"
                        className="vh-retro-cal-link-btn"
                        onClick={async () => {
                          const capId = activeCapture.id;
                          const ev = matchingUnlinkedEvent;
                          try {
                            const updated = await client.updateCaptureTitle(
                              capId,
                              ev.title
                            );
                            setActiveCapture(updated);
                            setEventAttendeesByCapture((prev) => ({
                              ...prev,
                              [capId]: ev.attendees,
                            }));
                            setDismissedRetroCalIds((prev) => ({
                              ...prev,
                              [capId]: true,
                            }));
                            await refreshArchive(activeWorkspaceId);
                            await refreshHub(activeWorkspaceId);
                            showToast(`Linked to "${ev.title}".`);
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not link calendar event"
                            );
                          }
                        }}
                      >
                        <IconCalendar size={12} />
                        <span>
                          Link to &ldquo;{matchingUnlinkedEvent.title}&rdquo;
                          {matchingUnlinkedEvent.attendees.length > 0
                            ? ` · ${matchingUnlinkedEvent.attendees.length} ${
                                matchingUnlinkedEvent.attendees.length === 1
                                  ? "attendee"
                                  : "attendees"
                              }`
                            : ""}
                        </span>
                      </button>
                      <button
                        type="button"
                        className="vh-icon-pill vh-icon-pill-sm"
                        aria-label="Dismiss calendar link suggestion"
                        title="Dismiss"
                        onClick={() =>
                          setDismissedRetroCalIds((prev) => ({
                            ...prev,
                            [activeCapture.id]: true,
                          }))
                        }
                      >
                        <IconClose size={12} />
                      </button>
                    </div>
                  )}
                </header>

                {editingFolder && (
                  <div className="vh-org-bar">
                    <form
                      className="vh-inline-add"
                      onSubmit={async (e) => {
                        e.preventDefault();
                        try {
                          const updated = await client.updateCaptureOrganization(
                            activeCapture.id,
                            activeCapture.area,
                            activeCapture.subArea,
                            folderDraft.trim() || null
                          );
                          setActiveCapture(updated);
                          await refreshArchive(activeWorkspaceId);
                          setEditingFolder(false);
                        } catch (err) {
                          showToast(
                            err instanceof Error
                              ? err.message
                              : "Could not move note"
                          );
                        }
                      }}
                    >
                      <input
                        type="text"
                        className="vh-pill-input"
                        placeholder="Folder path (e.g. Selbstständigkeit/Kunde A)"
                        value={folderDraft}
                        onChange={(e) => setFolderDraft(e.target.value)}
                      />
                      <button type="submit" className="vh-pill-btn">
                        Move
                      </button>
                    </form>
                    <form
                      className="vh-inline-add"
                      onSubmit={async (e) => {
                        e.preventDefault();
                        const nextTag = tagDraft.trim();
                        if (!nextTag) return;
                        const captureId = activeCapture.id;
                        try {
                          const tags = await client.attachTag(captureId, nextTag);
                          setTagDraft("");
                          setActiveCapture((prev) =>
                            prev && prev.id === captureId
                              ? { ...prev, tags }
                              : prev
                          );
                          await refreshArchive(activeWorkspaceId);
                        } catch (err) {
                          showToast(
                            err instanceof Error
                              ? err.message
                              : "Could not add tag"
                          );
                        }
                      }}
                    >
                      <input
                        type="text"
                        className="vh-pill-input"
                        placeholder="+ Add #topic tag"
                        value={tagDraft}
                        onChange={(e) => setTagDraft(e.target.value)}
                      />
                      <button type="submit" className="vh-pill-btn">
                        Tag
                      </button>
                    </form>
                  </div>
                )}

                {/* Unified Audio Player + Single Integrated Speaker Talk-Time Bar */}
                <div className="vh-player-card">
                  <PlayerWaveform
                    capture={activeCapture}
                    mediaStreamUrl={mediaStreamUrl}
                    currentTimeMs={currentTimeMs}
                    isPlaying={isPlaying}
                    onTogglePlay={() => setIsPlaying((p) => !p)}
                    onSeekMs={(ms) => setCurrentTimeMs(ms)}
                    onTogglePin={async () => {
                      const captureId = activeCapture.id;
                      try {
                        const nextPinned = await client.setCapturePinned(
                          captureId,
                          !activeCapture.pinned
                        );
                        setActiveCapture((prev) =>
                          prev && prev.id === captureId
                            ? { ...prev, pinned: nextPinned }
                            : prev
                        );
                        await refreshArchive(activeWorkspaceId);
                      } catch (err) {
                        showToast(
                          err instanceof Error
                            ? err.message
                            : "Could not update pin"
                        );
                      }
                    }}
                    speakerFilterId={speakerFilterId}
                    onToggleSpeakerFilter={handleToggleSpeakerFilter}
                    onPlaybackTimeUpdate={(ms) => setCurrentTimeMs(ms)}
                    onPlaybackEnded={() => setIsPlaying(false)}
                    hideSpeakerBar
                  />

                  <SpeakerBar
                    speakers={activeCapture.speakers}
                    timelineSegments={activeCapture.timelineSegments}
                    calendarEvents={calendar?.events ?? []}
                    captureTitle={activeCapture.title}
                    speakerFilterId={speakerFilterId}
                    onToggleSpeakerFilter={handleToggleSpeakerFilter}
                    onSeekMs={(ms) => setCurrentTimeMs(ms)}
                    onRenameSpeaker={handleRenameSpeaker}
                  />
                </div>

                {/* Collapsible Pre-Call Brief Strip */}
                {matchingPreCallBrief && (
                  <section
                    className="vh-precall-strip"
                    aria-label="Pre-Call Brief"
                  >
                    <button
                      type="button"
                      className="vh-precall-toggle"
                      aria-expanded={preCallExpanded}
                      onClick={() => setPreCallExpanded((v) => !v)}
                    >
                      <span>
                        Pre-Call Brief · {matchingPreCallBrief.eventTitle} · I
                        owe {matchingPreCallBrief.iOweItems.length} · They owe{" "}
                        {matchingPreCallBrief.theyOweItems.length}
                      </span>
                      <span className="vh-chevron">
                        {preCallExpanded ? "▾" : "▸"}
                      </span>
                    </button>
                    {preCallExpanded && (
                      <div className="vh-precall-body">
                        {matchingPreCallBrief.lastMeetingSummary && (
                          <div className="vh-brief-history">
                            <span className="vh-micro-label">
                              Last meeting
                              {matchingPreCallBrief.lastMeetingTitle
                                ? ` · ${matchingPreCallBrief.lastMeetingTitle}`
                                : ""}
                            </span>
                            <p className="vh-muted-copy">
                              {matchingPreCallBrief.lastMeetingSummary}
                            </p>
                          </div>
                        )}
                        {(matchingPreCallBrief.iOweItems.length > 0 ||
                          matchingPreCallBrief.theyOweItems.length > 0) && (
                          <div className="vh-brief-ledger">
                            {matchingPreCallBrief.iOweItems.map((item) => (
                              <div
                                key={item.id}
                                className="vh-brief-ledger-line"
                              >
                                <span className="vh-dir-badge is-i-owe">
                                  I owe
                                </span>
                                <span>{item.text}</span>
                              </div>
                            ))}
                            {matchingPreCallBrief.theyOweItems.map((item) => (
                              <div
                                key={item.id}
                                className="vh-brief-ledger-line"
                              >
                                <span className="vh-dir-badge is-they-owe">
                                  They owe
                                </span>
                                <span>{item.text}</span>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    )}
                  </section>
                )}

                {/* Calm Underline Lens Bar (DESIGN.md §5 / §11) */}
                <div
                  className="vh-note-lens-bar"
                  role="tablist"
                  aria-label="Note view lenses"
                >
                  <div className="vh-note-lens-tabs">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={noteLens === "notes"}
                      className={`vh-note-lens-tab ${
                        noteLens === "notes" ? "is-active" : ""
                      }`}
                      onClick={() => setNoteLens("notes")}
                    >
                      <span>Notes</span>
                      {activeCapture.polishOutputs.length > 0 && (
                        <span className="vh-lens-count num">
                          {activeCapture.polishOutputs.length}
                        </span>
                      )}
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={noteLens === "transcript"}
                      className={`vh-note-lens-tab ${
                        noteLens === "transcript" ? "is-active" : ""
                      }`}
                      onClick={() => setNoteLens("transcript")}
                    >
                      <span>Transcript</span>
                      <span className="vh-lens-count num">
                        {activeCapture.blocks.length}
                      </span>
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={noteLens === "private"}
                      className={`vh-note-lens-tab ${
                        noteLens === "private" ? "is-active" : ""
                      }`}
                      onClick={() => setNoteLens("private")}
                    >
                      <IconLock size={13} />
                      <span>Private</span>
                      {privateNoteDraft.trim().length > 0 && (
                        <span
                          className="vh-lens-dot"
                          aria-label="Private notes present"
                        />
                      )}
                    </button>
                  </div>

                  {noteLens === "transcript" && (
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      aria-label="Find in transcript"
                      onClick={() => {
                        setFindOpen((prev) => !prev);
                        window.setTimeout(() => findInputRef.current?.focus(), 0);
                      }}
                    >
                      <IconSearch size={13} />
                      <span>Find</span>
                    </button>
                  )}
                </div>

                {/* Lens 1: Granola-style Hybrid Notes (My Notes + Profile Switcher + Enhanced Output + Commitments) */}
                {noteLens === "notes" && (
                  <section
                    className="vh-hybrid-notes-panel"
                    role="tabpanel"
                    aria-label="Hybrid notes and summary"
                  >
                    <div className="vh-hybrid-toolbar">
                      <div className="vh-hybrid-toolbar-left">
                        {polishProfiles.length > 0 && (
                          <GlassSelect
                            value={selectedPolishProfileId || polishProfiles[0].id}
                            options={polishProfiles.map((p) => ({
                              value: p.id,
                              label: p.name,
                              hint: p.modelFitBadge || undefined,
                            }))}
                            ariaLabel="Polish profile"
                            onChange={(nextId) => setSelectedPolishProfileId(nextId)}
                          />
                        )}
                        <button
                          type="button"
                          className="vh-pill-btn vh-pill-btn-primary"
                          disabled={busyAction === "summarize"}
                          onClick={() =>
                            void handleSummarizeCapture(selectedPolishProfileId)
                          }
                        >
                          {busyAction === "summarize"
                            ? "Enhancing…"
                            : activeCapture.polishOutputs.length > 0
                              ? "Re-enhance"
                              : "Enhance"}
                        </button>
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          disabled={busyAction === "heal-glossary"}
                          onClick={() => void handleApplySkillGlossary()}
                        >
                          {busyAction === "heal-glossary"
                            ? "Healing…"
                            : "Heal Glossary"}
                        </button>
                      </div>

                      {(activeCapture.appliedSkills ?? []).length > 0 && (
                        <div
                          className="vh-hybrid-toolbar-right"
                          aria-label="Applied skills"
                        >
                          {(activeCapture.appliedSkills ?? []).map((sk) => (
                            <span
                              key={`${sk.skillId}-${sk.stage}`}
                              className="vh-skill-pill"
                            >
                              <span>Skill: {sk.skillName}</span>
                              <button
                                type="button"
                                className={`vh-skill-feedback-btn ${
                                  sk.feedback === 1 ? "is-active" : ""
                                }`}
                                aria-label={`Rate skill ${sk.skillName} helpful`}
                                onClick={() =>
                                  void handleSkillFeedback(
                                    sk.skillId,
                                    activeCapture.id,
                                    sk.stage,
                                    1
                                  )
                                }
                              >
                                👍
                              </button>
                              <button
                                type="button"
                                className={`vh-skill-feedback-btn ${
                                  sk.feedback === -1 ? "is-active" : ""
                                }`}
                                aria-label={`Rate skill ${sk.skillName} unhelpful`}
                                onClick={() =>
                                  void handleSkillFeedback(
                                    sk.skillId,
                                    activeCapture.id,
                                    sk.stage,
                                    -1
                                  )
                                }
                              >
                                👎
                              </button>
                            </span>
                          ))}
                        </div>
                      )}
                    </div>

                    {/* Editable My Notes Scratchpad (before, during, and after calls) */}
                    <div className="vh-hybrid-scratchpad">
                      <div className="vh-hybrid-scratchpad-head">
                        <span className="vh-micro-label">My Notes</span>
                        <div className="vh-inline-actions">
                          <span className="vh-muted-copy">
                            {meetingNotesSaving
                              ? "Saving…"
                              : meetingNotesDraft.trim().length > 0
                                ? "Saved locally"
                                : "Editable before, during & after recording"}
                          </span>
                          <button
                            type="button"
                            className="vh-ghost-pill"
                            aria-label="Pop out Live Scratchpad from Notes"
                            title="Open detachable Live Scratchpad"
                            onClick={() => handleOpenLiveScratchpad()}
                          >
                            <IconPopOut size={12} />
                            <span>Pop out</span>
                          </button>
                        </div>
                      </div>
                      <textarea
                        className="vh-hybrid-textarea"
                        rows={3}
                        aria-label="My meeting notes"
                        placeholder="Jot key points during the call — Enhance merges them with the transcript"
                        value={meetingNotesDraft}
                        onChange={(e) => handleMeetingNotesChange(e.target.value)}
                        onBlur={() => {
                          if (
                            meetingNotesDraft !==
                            (activeCapture.meetingNotesMd ?? "")
                          ) {
                            void flushMeetingNotesSave();
                          }
                        }}
                      />
                    </div>

                    {/* Active Polish Output Sheet (full contentMd + primary vs muted ink provenance) */}
                    {activePolishOutput ? (
                      <article
                        className="vh-enhanced-sheet"
                        aria-label="Enhanced notes sheet"
                      >
                        <div className="vh-enhanced-sheet-head">
                          <div className="vh-inline-actions">
                            <span className="vh-micro-label">
                              {activePolishOutput.profileName}
                            </span>
                            {activeCapture.polishOutputs.length > 1 && (
                              <div
                                className="vh-seg-group"
                                role="group"
                                aria-label="Polish output versions"
                              >
                                {activeCapture.polishOutputs.map((out) => (
                                  <button
                                    key={out.id}
                                    type="button"
                                    className={`vh-seg-pill ${
                                      activePolishOutput.id === out.id
                                        ? "is-active"
                                        : ""
                                    }`}
                                    onClick={() => setActivePolishOutputId(out.id)}
                                  >
                                    {out.profileName} v{out.versionNum}
                                  </button>
                                ))}
                              </div>
                            )}
                          </div>
                          {meetingNotesDraft.trim().length > 0 && (
                            <span className="vh-muted-copy">
                              Primary ink = your notes · Muted = AI synthesis
                            </span>
                          )}
                        </div>
                        <div className="vh-enhanced-body">
                          {renderEnhancedMarkdown(
                            activePolishOutput.contentMd ||
                              activePolishOutput.summary,
                            meetingNotesDraft
                          )}
                        </div>
                      </article>
                    ) : (
                      <div className="vh-hybrid-empty-hint">
                        <span>
                          Jot key bullets above or click <strong>Enhance</strong> to
                          synthesize structured notes from the transcript.
                        </span>
                      </div>
                    )}

                    {/* Compact Unified Commitments & Action Items */}
                    <section
                      className="vh-commitments-card"
                      aria-label="Note commitments"
                    >
                      <div className="vh-card-head-row">
                        <div>
                          <span className="vh-micro-label">
                            Commitments &amp; Action Items (
                            {activeCaptureCommitments.length +
                              activeCapture.tasks.length}
                            )
                          </span>
                        </div>
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          disabled={busyAction === "extract-commitments"}
                          onClick={() => void handleExtractCommitmentsLocally()}
                        >
                          {busyAction === "extract-commitments"
                            ? "Analyzing…"
                            : "Analyze Locally"}
                        </button>
                      </div>

                      {activeCapture.tasks.length > 0 && (
                        <div className="vh-tasks-strip">
                          {activeCapture.tasks.map((task) => (
                            <label key={task.id} className="vh-task-row">
                              <input
                                type="checkbox"
                                className="vh-checkbox"
                                checked={task.done}
                                onChange={async (e) => {
                                  const captureId = activeCapture.id;
                                  const nextDone = e.target.checked;
                                  try {
                                    const updated = await client.toggleTask(
                                      task.id,
                                      nextDone
                                    );
                                    setActiveCapture((prev) =>
                                      prev && prev.id === captureId
                                        ? {
                                            ...prev,
                                            tasks: prev.tasks.map((t) =>
                                              t.id === updated.id ? updated : t
                                            ),
                                          }
                                        : prev
                                    );
                                  } catch (err) {
                                    showToast(
                                      err instanceof Error
                                        ? err.message
                                        : "Could not update task"
                                    );
                                  }
                                }}
                              />
                              <span className={task.done ? "is-done" : ""}>
                                {task.text}
                              </span>
                              {task.sourceMs > 0 && (
                                <button
                                  type="button"
                                  className="vh-inline-link num"
                                  onClick={(e) => {
                                    e.preventDefault();
                                    setCurrentTimeMs(task.sourceMs);
                                  }}
                                >
                                  @{formatDurationMs(task.sourceMs)}
                                </button>
                              )}
                            </label>
                          ))}
                        </div>
                      )}

                      {activeCaptureCommitments.length > 0 ? (
                        <div className="vh-commitment-list">
                          {activeCaptureCommitments.map((c) => (
                            <div key={c.id} className="vh-commitment-row">
                              <div className="vh-commitment-main">
                                <div className="vh-commitment-badges">
                                  <span
                                    className={`vh-dir-badge ${
                                      c.direction === "i_owe"
                                        ? "is-i-owe"
                                        : c.direction === "they_owe"
                                          ? "is-they-owe"
                                          : "is-mutual"
                                    }`}
                                  >
                                    {c.direction === "i_owe"
                                      ? "I owe"
                                      : c.direction === "they_owe"
                                        ? "They owe"
                                        : "Mutual"}
                                  </span>
                                  {c.deadlineAt && (
                                    <span className="vh-deadline-pill num">
                                      Due {c.deadlineAt.slice(0, 10)}
                                    </span>
                                  )}
                                  {c.timesDeferred > 0 && (
                                    <span className="vh-deferred-pill num">
                                      Deferred ×{c.timesDeferred}
                                    </span>
                                  )}
                                  {c.sourceMs > 0 && (
                                    <button
                                      type="button"
                                      className="vh-inline-link num"
                                      onClick={() => setCurrentTimeMs(c.sourceMs)}
                                    >
                                      @{formatDurationMs(c.sourceMs)}
                                    </button>
                                  )}
                                </div>
                                <p className="vh-commitment-text">{c.text}</p>
                              </div>
                              <div className="vh-commitment-actions">
                                <button
                                  type="button"
                                  className="vh-pill-btn"
                                  onClick={() => void handleMarkCommitmentDone(c.id)}
                                >
                                  Done
                                </button>
                                <button
                                  type="button"
                                  className="vh-ghost-pill"
                                  onClick={() => void handleDeferCommitment(c.id)}
                                >
                                  Defer
                                </button>
                              </div>
                            </div>
                          ))}
                        </div>
                      ) : activeCapture.tasks.length === 0 ? (
                        <p className="vh-muted-copy">
                          No open commitments extracted yet. Run local analysis to
                          detect unresolved promises and deadlines.
                        </p>
                      ) : null}
                    </section>
                  </section>
                )}

                {/* Lens 2: Verbatim Transcript with floating Ctrl+F Find Pill */}
                {noteLens === "transcript" && (
                  <div
                    className="vh-transcript-lens-wrap"
                    role="tabpanel"
                    aria-label="Verbatim transcript"
                  >
                    {findOpen && (
                      <div
                        className="vh-in-note-find"
                        role="search"
                        aria-label="Find in transcript"
                      >
                        <IconSearch size={13} />
                        <input
                          ref={findInputRef}
                          type="text"
                          className="vh-in-note-find-input"
                          placeholder="Find in transcript…"
                          aria-label="Search transcript text"
                          value={findQuery}
                          onChange={(e) => {
                            setFindQuery(e.target.value);
                            setFindMatchIndex(0);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === "Escape") {
                              setFindOpen(false);
                              setFindQuery("");
                              setFindMatchIndex(0);
                            } else if (
                              e.key === "Enter" &&
                              findMatchedBlockIds.length > 0
                            ) {
                              e.preventDefault();
                              setFindMatchIndex((idx) =>
                                e.shiftKey ? idx - 1 : idx + 1
                              );
                            }
                          }}
                        />
                        <span className="vh-in-note-find-count num">
                          {findMatchedBlockIds.length > 0
                            ? `${safeFindMatchIndex + 1} / ${
                                findMatchedBlockIds.length
                              }`
                            : "0 / 0"}
                        </span>
                        <button
                          type="button"
                          className="vh-icon-pill vh-icon-pill-sm"
                          aria-label="Previous match"
                          disabled={findMatchedBlockIds.length === 0}
                          onClick={() => setFindMatchIndex((idx) => idx - 1)}
                        >
                          ↑
                        </button>
                        <button
                          type="button"
                          className="vh-icon-pill vh-icon-pill-sm"
                          aria-label="Next match"
                          disabled={findMatchedBlockIds.length === 0}
                          onClick={() => setFindMatchIndex((idx) => idx + 1)}
                        >
                          ↓
                        </button>
                        <button
                          type="button"
                          className="vh-icon-pill vh-icon-pill-sm"
                          aria-label="Close transcript find"
                          onClick={() => {
                            setFindOpen(false);
                            setFindQuery("");
                            setFindMatchIndex(0);
                          }}
                        >
                          <IconClose size={13} />
                        </button>
                      </div>
                    )}

                    <div className="vh-transcript-flow">
                      <TranscriptSurface
                        capture={activeCapture}
                        currentTimeMs={currentTimeMs}
                        speakerFilterId={speakerFilterId}
                        findQuery={findOpen ? findQuery : ""}
                        activeMatchBlockId={activeMatchBlockId}
                        onSeekMs={(ms) => setCurrentTimeMs(ms)}
                        onUpdateBlockText={handleUpdateBlockText}
                        onBlurBlockText={(blockId) => {
                          void flushBlockTextEdit(blockId);
                        }}
                        onSplitBlock={async (blockId, charOffset) => {
                          const captureId = activeCapture.id;
                          try {
                            await flushBlockTextEdit(blockId);
                            const res = await client.splitTranscriptBlock(
                              blockId,
                              charOffset
                            );
                            const detail = await client.getCaptureDetail(captureId);
                            setActiveCapture((prev) =>
                              prev && prev.id === detail.id ? detail : prev
                            );
                            return res.second.id;
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not split transcript block"
                            );
                            return null;
                          }
                        }}
                        onMergeBlocks={async (a, b) => {
                          const captureId = activeCapture.id;
                          try {
                            await flushAllPendingBlockEdits();
                            await client.mergeTranscriptBlocks(a, b);
                            const detail = await client.getCaptureDetail(captureId);
                            setActiveCapture((prev) =>
                              prev && prev.id === detail.id ? detail : prev
                            );
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not merge transcript blocks"
                            );
                          }
                        }}
                        onRenameSpeaker={handleRenameSpeaker}
                        onMergeSpeakers={async (src, dst) => {
                          try {
                            const updated = await client.mergeSpeakers(
                              activeCapture.id,
                              src,
                              dst
                            );
                            setActiveCapture(updated);
                            setKnownSpeakersByCapture((prev) => ({
                              ...prev,
                              [updated.id]: updated.speakers
                                .filter((s) => !s.isSelf)
                                .map((s) => s.name),
                            }));
                            if (activeWorkspaceId)
                              await refreshHub(activeWorkspaceId);
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not merge speakers"
                            );
                          }
                        }}
                        onUpsertEditorNote={async (blockId, text) => {
                          const captureId = activeCapture.id;
                          try {
                            const updated = await client.upsertEditorNote(
                              blockId,
                              text
                            );
                            setActiveCapture((prev) =>
                              prev && prev.id === captureId
                                ? {
                                    ...prev,
                                    blocks: prev.blocks.map((b) =>
                                      b.id === updated.id ? updated : b
                                    ),
                                  }
                                : prev
                            );
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not save editor note"
                            );
                          }
                        }}
                        onDeleteEditorNote={async (blockId) => {
                          const captureId = activeCapture.id;
                          try {
                            const updated = await client.deleteEditorNote(blockId);
                            setActiveCapture((prev) =>
                              prev && prev.id === captureId
                                ? {
                                    ...prev,
                                    blocks: prev.blocks.map((b) =>
                                      b.id === updated.id ? updated : b
                                    ),
                                  }
                                : prev
                            );
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not delete editor note"
                            );
                          }
                        }}
                        onRevertBlockHeal={async (blockId, healId) => {
                          const captureId = activeCapture.id;
                          try {
                            const updated = await client.revertTranscriptBlockHeal(
                              blockId,
                              healId
                            );
                            setActiveCapture((prev) =>
                              prev && prev.id === captureId
                                ? {
                                    ...prev,
                                    blocks: prev.blocks.map((b) =>
                                      b.id === updated.id ? updated : b
                                    ),
                                  }
                                : prev
                            );
                            showToast("Reverted self-healed token.");
                          } catch (err) {
                            showToast(
                              err instanceof Error
                                ? err.message
                                : "Could not revert self-heal"
                            );
                          }
                        }}
                      />
                    </div>
                  </div>
                )}

                {/* Lens 3: Fellow-style Blurred Firewalled Private Notes (0 px when viewing Notes or Transcript) */}
                {noteLens === "private" && (
                  <section
                    className="vh-private-note-card"
                    role="tabpanel"
                    aria-label="Private notes"
                  >
                    <div className="vh-card-head-row">
                      <div className="vh-private-note-heading">
                        <IconLock size={13} />
                        <span className="vh-micro-label">
                          Private Notes — excluded from Client Recap &amp; AI export
                        </span>
                      </div>
                      <div className="vh-inline-actions">
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() => setPrivateNoteRevealed((v) => !v)}
                        >
                          {privateNoteRevealed ? "Blur" : "Reveal"}
                        </button>
                        {privateNoteDraft !== (privateNote?.contentMd ?? "") && (
                          <button
                            type="button"
                            className="vh-pill-btn vh-pill-btn-primary"
                            onClick={() => void handleSavePrivateNote()}
                          >
                            Save Private Note
                          </button>
                        )}
                      </div>
                    </div>
                    <textarea
                      className={`vh-textarea vh-private-note-area ${
                        privateNoteRevealed ? "" : "is-blurred"
                      }`}
                      rows={5}
                      placeholder="Personal thoughts, pricing margins, negotiation notes (never shared)…"
                      value={privateNoteDraft}
                      onFocus={() => setPrivateNoteRevealed(true)}
                      onChange={(e) => setPrivateNoteDraft(e.target.value)}
                      onBlur={() => {
                        if (privateNoteDraft !== (privateNote?.contentMd ?? "")) {
                          void handleSavePrivateNote();
                        }
                      }}
                      aria-label="Private scratchpad notes"
                    />
                  </section>
                )}
              </div>
            ) : (
              <div className="vh-empty-canvas">
                <VoiceHarnessLogo size={36} />
                <h2>Select a note or start recording</h2>
                <p className="vh-muted-copy">
                  Your local transcripts, speakers, commitments, and summaries live here.
                </p>
                <div className="vh-inline-actions">
                  <button
                    type="button"
                    className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                    onClick={() => void startRecordingNow("Capture-Meeting")}
                  >
                    Record Meeting
                  </button>
                  <button
                    type="button"
                    className="vh-pill-btn vh-magnetic"
                    onClick={() => void startRecordingNow("Capture-Single")}
                  >
                    Dictate
                  </button>
                </div>
              </div>
                )}
              </div>
            )}

            {mode === "split" && (
              <div
                className={`vh-split-resizer ${splitDragging ? "is-dragging" : ""}`}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize calendar and notes split"
                onPointerDown={handleSplitResizePointerDown}
              />
            )}

            {(mode === "calendar" || mode === "split") && (
              <div
                className={mode === "split" ? "vh-split-cal-pane" : "vh-cal-full-pane"}
                style={
                  mode === "split" ? { width: `${splitCalendarWidth}px` } : undefined
                }
              >
                <MinimalCalendarView
                  snapshot={calendar}
                  recentCaptures={recentCaptures}
                  compact={mode === "split"}
                  activeCaptureId={activeCapture?.id ?? null}
                  onPrepareEvent={async (ev: UpcomingCalendarEvent, startRec = false) => {
                    const created = await client.prepareCaptureFromEvent(
                      activeWorkspaceId,
                      ev.id || ev.title,
                      ev.suggestedSubArea
                    );
                    await refreshArchive(activeWorkspaceId);
                    await refreshHub(activeWorkspaceId);
                    await openCapture(created.id);
                    if (mode !== "split") setMode("notes");
                    if (startRec) {
                      await startRecordingNow(
                        "Capture-Meeting",
                        ev.title,
                        created.id
                      );
                    }
                  }}
                  onSelectCapture={(id) => {
                    if (mode !== "split") setMode("notes");
                    void openCapture(id);
                  }}
                  onRefresh={async (days) => {
                    const next = await client.listCalendarView(
                      activeWorkspaceId,
                      days,
                      true
                    );
                    setCalendar(next);
                  }}
                  onOpenCalendarSettings={() => openSettings("calendar")}
                  onQuickAddIcsUrl={async (url) => {
                    await client.upsertCalendarSource({
                      workspaceId: activeWorkspaceId,
                      provider: "ics_url",
                      label: "ICS Calendar",
                      endpointOrPath: url,
                      enabled: true,
                    });
                    const next = await client.listCalendarView(
                      activeWorkspaceId,
                      7,
                      true
                    );
                    setCalendar(next);
                    showToast("Calendar feed connected.");
                  }}
                  onImportIcsFile={async (label, rawIcs) => {
                    await client.importIcsContent(activeWorkspaceId, label, rawIcs);
                    const next = await client.listCalendarView(
                      activeWorkspaceId,
                      7,
                      true
                    );
                    setCalendar(next);
                    showToast(`Imported "${label}".`);
                  }}
                />
              </div>
            )}
              </>
            )}
          </main>
        </div>
      )}

      {/* Floating Glass Toast (with 6s Undo on note deletion) */}
      {(undoDeleteBanner || toast) && (
        <div className="vh-toast" role="status" aria-live="polite">
          {undoDeleteBanner ? (
            <>
              <span>Deleted &ldquo;{undoDeleteBanner.title}&rdquo;.</span>
              <button
                type="button"
                className="vh-toast-undo-btn"
                onClick={() => void handleUndoDelete()}
              >
                Undo
              </button>
            </>
          ) : (
            toast
          )}
        </div>
      )}

      {/* Morning Braindump & Evening "Speak it down" Ritual Modal */}
      <RitualModal
        open={ritualModalKind !== null}
        initialKind={ritualModalKind ?? "morning_braindump"}
        recentEntries={ritualEntries}
        onClose={() => setRitualModalKind(null)}
        onStartVoiceDump={(kind) => {
          setRitualModalKind(null);
          void startRecordingNow(
            "Capture-Single",
            kind === "morning_braindump"
              ? "Morning Braindump"
              : "Evening Speak it down"
          );
        }}
        onSubmitDump={async (kind, rawText) => {
          if (!activeWorkspaceId) return [];
          const res = await client.submitRitualDump(
            activeWorkspaceId,
            kind,
            rawText
          );
          await refreshHub(activeWorkspaceId);
          const entries = await client
            .listRitualEntries(activeWorkspaceId, 15)
            .catch(() => []);
          setRitualEntries(entries);
          showToast(
            `Saved ${res.createdCommitments.length} commitment${
              res.createdCommitments.length === 1 ? "" : "s"
            } from ritual.`
          );
          return res.createdCommitments;
        }}
        onPushCommitmentToCalendar={handlePushCommitmentToCalendar}
      />

      {/* Floating Glass Audio-Bubble Companion ("Voicey") */}
      <VoiceyOverlay
        prefs={voiceyPrefs}
        cards={liveContextCards}
        isRecording={isRecording}
        suppressAutoExpand={anyModalOpen}
        onOpenCapture={(captureId) => {
          setMode("notes");
          void openCapture(captureId);
        }}
        onDismissCard={(cardKey) =>
          setLiveContextCards((prev) =>
            prev.filter((c) => c.cardKey !== cardKey)
          )
        }
        onSimulateScan={async () => {
          if (!activeWorkspaceId || !activeCapture) return;
          try {
            const scanText = [
              activeCapture.title,
              ...activeCapture.blocks.map((b) => b.text),
            ]
              .join(" ")
              .trim();
            if (!scanText) return;
            const attendees = activeCapture.speakers
              .filter((s) => !s.isSelf)
              .map((s) => s.name);
            const cards = await client.matchLiveContextForText(
              activeWorkspaceId,
              scanText,
              attendees,
              null,
              activeCapture.id
            );
            setLiveContextCards(cards);
          } catch (err) {
            showToast(
              err instanceof Error ? err.message : "Live context scan failed"
            );
          }
        }}
      />

      {/* Firewalled Client-Facing Recap & Local PII Pseudonymizer Modal */}
      <ClientRecapModal
        open={recapModalOpen}
        draft={recapDraft}
        pseudonymized={pseudonymizedDraft}
        loading={recapLoading}
        onClose={() => setRecapModalOpen(false)}
        onRequestPseudonymize={async () => {
          if (!activeCapture) return;
          const res = await client.pseudonymizeCaptureForHandoff(
            activeCapture.id
          );
          setPseudonymizedDraft(res);
        }}
        onCopySuccess={(msg) => showToast(msg)}
        onSkillFeedback={handleSkillFeedback}
      />

      {/* Search, Import & Export Modals */}
      <SearchModal
        isOpen={searchOpen}
        workspaceId={activeWorkspaceId}
        workspaceName={activeWorkspace?.name ?? "Workspace"}
        client={client}
        onClose={() => setSearchOpen(false)}
        onSelectHit={(hit: SearchHit) => {
          setSearchOpen(false);
          setMode("notes");
          void openCapture(hit.captureId, hit.jumpMs);
        }}
      />

      {importOpen && (
        <ImportMediaModal
          workspaceId={activeWorkspaceId}
          onProbeFile={(path) => client.probeMediaFile(path)}
          onSubmitImport={async (req: IngestMediaRequest) => {
            const res = await client.ingestMediaFile(req);
            setImportOpen(false);
            await refreshArchive(activeWorkspaceId);
            await refreshHub(activeWorkspaceId);
            await openCapture(res.capture.id);
            setMode("notes");
            showToast(`Imported "${res.capture.title}".`);
          }}
          onClose={() => setImportOpen(false)}
        />
      )}

      <ExportModal
        isOpen={exportOpen}
        activeCapture={activeCapture}
        activeWorkspace={activeWorkspace}
        client={client}
        onExportNotionReady={(captureId) =>
          client.buildNotionReadyMarkdown(captureId)
        }
        onToast={showToast}
        onClose={() => setExportOpen(false)}
      />

      {!isTauriRuntime() && shouldShowCompanionPill && (
        <CompanionPill
          state={companionStatePayload}
          onAction={handleCompanionAction}
        />
      )}

      {!isTauriRuntime() && liveScratchpadOpen && (
        <LiveScratchpad
          state={companionStatePayload}
          onAction={handleCompanionAction}
        />
      )}
    </div>
  );
}

export default App;
