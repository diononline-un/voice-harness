import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ClientRecapModal } from "./components/ClientRecapModal";
import { DailyScrubView } from "./components/DailyScrubView";
import { ExportModal } from "./components/ExportModal";
import { HubDetailPanel } from "./components/HubDetailPanel";
import {
  IconBarChart,
  IconBell,
  IconBrief,
  IconCalendar,
  IconColumns,
  IconCopy,
  IconLock,
  IconMic,
  IconMore,
  IconNote,
  IconPanelLeft,
  IconRadio,
  IconSend,
  IconSettings,
  IconSunMoon,
  IconTrash,
  VoiceHarnessLogo,
} from "./components/Icons";
import { ImportMediaModal } from "./components/ImportMediaModal";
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
import { formatBytesLabel, formatDurationMs, vhIpc, type VhIpcClient } from "./lib/ipc";
import { attachMagneticHover } from "./lib/magnetic";
import type {
  AppUpdateInfo,
  AppearanceState,
  Area,
  AreaRetentionPolicy,
  AudioInputDevice,
  CallDetectionProposal,
  CaptureDetail,
  CaptureKind,
  CaptureSortRule,
  CaptureSummary,
  CaptureWorkbenchPrefs,
  ClientRecapDraft,
  CloudSttProvider,
  GitHubContextSnapshot,
  GroupedArchiveView,
  IngestMediaRequest,
  ListenerConfig,
  LiveContextCard,
  LlmSettingsSnapshot,
  LocalLlmStatusSnapshot,
  McpConnectorStatus,
  NotionConnectorConfig,
  NotionParentKind,
  PrivateNoteRecord,
  PseudonymizeResult,
  RecordingSessionStatus,
  RitualEntryRecord,
  RitualKind,
  SearchHit,
  SetupProfileMode,
  TranscriptionEngineSnapshot,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  VoiceyCompanionPrefs,
  WeeklyReviewSnapshot,
  WorkspaceHubSnapshot,
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "./types";

export interface AppProps {
  client?: VhIpcClient;
  initialView?: AppMode;
}

export type AppMode = "home" | "scrub" | "review" | "notes" | "calendar" | "split";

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
};

function applyAppearanceToDom(appearance: AppearanceState): void {
  const root = document.documentElement;
  root.dataset.theme = appearance.theme;
  root.dataset.accent = appearance.accent;
  root.style.setProperty("--tile-opacity", String(appearance.tileOpacity));
  root.style.setProperty("--glass-blur", `${appearance.glassBlur}px`);

  let styleEl = document.getElementById(
    "vh-user-theme-css"
  ) as HTMLStyleElement | null;
  if (!styleEl) {
    styleEl = document.createElement("style");
    styleEl.id = "vh-user-theme-css";
    document.head.appendChild(styleEl);
  }
  styleEl.textContent = appearance.customCss;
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
  const [retentionPolicies, setRetentionPolicies] = useState<AreaRetentionPolicy[]>([]);
  const [chimeEnabled, setChimeEnabled] = useState<boolean>(true);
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

  // Modals
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("models");
  const [searchOpen, setSearchOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);

  const toastTimerRef = useRef<number | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  // Attach global magnetic hover effect once
  useEffect(() => attachMagneticHover(document), []);

  // Reset main scroll container when switching primary workspace views
  useEffect(() => {
    if (focusCanvasRef.current) {
      focusCanvasRef.current.scrollTop = 0;
    }
  }, [mode]);

  // Close Note overflow menu on click-outside / Escape
  useEffect(() => {
    if (!noteMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (noteMenuRef.current && !noteMenuRef.current.contains(e.target as Node)) {
        setNoteMenuOpen(false);
        setConfirmDeleteNote(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setNoteMenuOpen(false);
        setConfirmDeleteNote(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [noteMenuOpen]);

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

  const openCapture = useCallback(
    async (captureId: string, jumpMs = 0) => {
      const detail = await client.getCaptureDetail(captureId);
      setActiveCapture(detail);
      setCurrentTimeMs(jumpMs);
      setIsPlaying(false);
      setSpeakerFilterId(null);
      setEditingTitle(false);
      setNoteMenuOpen(false);
      setConfirmDeleteNote(false);
      setPrivateNoteRevealed(false);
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
      setMediaStreamUrl(url);
      setPrivateNote(pNote);
      setPrivateNoteDraft(pNote.contentMd);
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
      setRitualEntries(ritList);
      setCapturePrefs(prefs);
      setAudioInputDevices(devices);
      setRetentionPolicies(policies);
      return tr;
    },
    [client, reviewPeriodDays]
  );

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
    const attendees = activeCapture.speakers
      .filter((s) => !s.isSelf)
      .map((s) => s.name);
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
  }, [activeWorkspaceId, activeCapture, githubContext, voiceyPrefs?.enabled, client]);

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
        // Default to crisp Smoky Glassy + Cobalt accent unless user picked Light Glassy
        const initialApp: AppearanceState =
          boot.appearance.theme === "carbon"
            ? { ...boot.appearance, theme: "smoke-glass", accent: "cobalt" }
            : boot.appearance;
        setAppearance(initialApp);
        applyAppearanceToDom(initialApp);
        if (boot.activeCapture) {
          setActiveCapture(boot.activeCapture);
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
              const accel = warmed.loadedBackend
                ? warmed.loadedBackend.toLowerCase().includes("vulkan")
                  ? "Local GPU ready"
                  : "Local CPU ready"
                : "Ready locally";
              setModelWarmStatus(`${readyAsr.displayName} · ${accel}`);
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
  }, [client, refreshAuxiliary, showToast]);

  // Poll live recording elapsed timer
  useEffect(() => {
    if (recordingStatus.state !== "recording" && recordingStatus.state !== "paused") {
      return;
    }
    const id = window.setInterval(async () => {
      const st = await client.getRecordingStatus().catch(() => null);
      if (st) setRecordingStatus(st);
    }, 350);
    return () => window.clearInterval(id);
  }, [client, recordingStatus.state]);

  const startRecordingNow = useCallback(
    async (kind: CaptureKind, titleOverride?: string) => {
      if (!activeWorkspaceId) return;
      setCallProposal(null);
      setCallCountdown(0);
      if (chimeEnabled) playRecordStartChime();
      try {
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
        });
        setRecordingStatus(started);
        if (mode === "home") setMode("notes");
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Could not start recording");
      }
    },
    [
      activeWorkspaceId,
      capturePrefs.preferredMicDeviceId,
      chimeEnabled,
      client,
      mode,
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
    if (!activeWorkspaceId) return;
    if (chimeEnabled) playRecordStopChime();
    setIsTranscribing(true);
    try {
      const stopped = await client.stopRecordingSession();
      setRecordingStatus(DEFAULT_RECORDING);
      setMode("notes");
      let finalCapture = stopped.capture;
      try {
        const outcome = await client.processNextTranscriptionJob();
        if (outcome.outcome === "processed") {
          finalCapture = outcome.capture;
        }
      } catch (transcribeErr) {
        showToast(
          transcribeErr instanceof Error
            ? transcribeErr.message
            : "Transcription failed — check Settings → Models"
        );
      }
      await refreshArchive(activeWorkspaceId);
      await openCapture(finalCapture.id);
      await refreshHub(activeWorkspaceId);
      if (capturePrefs.copyDictationToClipboard && finalCapture.blocks.length > 0) {
        const plain = finalCapture.blocks.map((b) => b.text).join("\n").trim();
        if (plain && navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(plain).catch(() => {});
          showToast("Transcribed & copied to clipboard.");
        }
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to stop recording");
    } finally {
      setIsTranscribing(false);
    }
  }, [
    activeWorkspaceId,
    capturePrefs.copyDictationToClipboard,
    chimeEnabled,
    client,
    openCapture,
    refreshArchive,
    refreshHub,
    showToast,
  ]);

  const handleInstantRecordToggle = useCallback(
    async (kind: CaptureKind = "Capture-Single") => {
      if (!activeWorkspaceId) return;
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
      recordingStatus.state,
      startRecordingNow,
    ]
  );

  // Global in-app shortcuts: Ctrl+Shift+D (Dictate), Ctrl+K (Search), Ctrl+\ (Toggle sidebar)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "d") {
        e.preventDefault();
        void handleInstantRecordToggle("Capture-Single");
      } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearchOpen(true);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "\\") {
        e.preventDefault();
        setSidebarCollapsed((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleInstantRecordToggle]);

  const handleMarkCommitmentDone = useCallback(
    async (commitmentId: string) => {
      await client.updateCommitmentStatus(commitmentId, "done");
      if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
      showToast("Commitment marked done.");
    },
    [activeWorkspaceId, client, refreshHub, showToast]
  );

  const handleDeferCommitment = useCallback(
    async (commitmentId: string) => {
      const nextDue = new Date(Date.now() + 2 * 86_400_000).toISOString();
      await client.updateCommitmentStatus(commitmentId, "deferred", nextDue);
      if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
      showToast("Commitment deferred (+2 days) & tracked.");
    },
    [activeWorkspaceId, client, refreshHub, showToast]
  );

  const handleSavePrivateNote = useCallback(async () => {
    if (!activeCapture) return;
    const saved = await client.upsertPrivateNote(
      activeCapture.id,
      privateNoteDraft
    );
    setPrivateNote(saved);
    showToast("Private notes saved locally (excluded from Client Recap).");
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
    const nextTheme =
      appearance.theme === "white-glass" ? "smoke-glass" : "white-glass";
    const updated = await client.updateAppearance({
      theme: nextTheme,
      accent: appearance.accent,
    });
    setAppearance(updated);
    applyAppearanceToDom(updated);
  };

  const handleCopyTranscript = async () => {
    if (!activeCapture) return;
    const text = activeCapture.blocks
      .map((b) => b.text.trim())
      .filter(Boolean)
      .join("\n\n");
    if (!text) {
      showToast("No transcript text to copy yet.");
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      showToast("Transcript copied to clipboard.");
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

  const handleDeleteEntireNote = async () => {
    if (!activeCapture) return;
    const deletedId = activeCapture.id;
    const deletedTitle = activeCapture.title;
    setBusyAction("delete-note");
    try {
      await client.deleteCapture(deletedId);
      setNoteMenuOpen(false);
      setConfirmDeleteNote(false);
      const nextArchive = await refreshArchive(activeWorkspaceId);
      const remaining = flattenArchive(nextArchive);
      if (remaining.length > 0) {
        await openCapture(remaining[0].id);
      } else {
        setActiveCapture(null);
        setMediaStreamUrl(null);
      }
      showToast(`Deleted "${deletedTitle}".`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not delete note");
    } finally {
      setBusyAction(null);
    }
  };

  const handleSendToNotion = async () => {
    if (!activeCapture) return;
    if (!notionConfig?.hasApiKey || !notionConfig.parentId) {
      setSettingsTab("connectors");
      setSettingsOpen(true);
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

  const handleSummarizeCapture = async () => {
    if (!activeCapture) return;
    setBusyAction("summarize");
    try {
      const profiles = await client.listPolishProfiles(activeWorkspaceId);
      const profile = profiles[0];
      if (profile) {
        await client.runPolishProfile({
          captureId: activeCapture.id,
          profileId: profile.id,
        });
      } else {
        await client.runStarterPolish(activeCapture.id, "starter-meeting-brief");
      }
      await openCapture(activeCapture.id, currentTimeMs);
      showToast("Summary & action items generated.");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Summary failed");
    } finally {
      setBusyAction(null);
    }
  };

  const handleRetranscribe = async () => {
    if (!activeCapture) return;
    setIsTranscribing(true);
    try {
      const outcome = await client.enqueueAndRunTranscription({
        captureId: activeCapture.id,
      });
      if (outcome.outcome === "processed") {
        await openCapture(outcome.capture.id);
        await refreshArchive(activeWorkspaceId);
        showToast("Transcript updated.");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Transcription failed");
    } finally {
      setIsTranscribing(false);
    }
  };

  const recentCaptures = useMemo(() => flattenArchive(archive), [archive]);
  const capturesById = useMemo(() => {
    const map: Record<string, CaptureSummary> = {};
    for (const c of recentCaptures) map[c.id] = c;
    return map;
  }, [recentCaptures]);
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

  const isRecording =
    recordingStatus.state === "recording" || recordingStatus.state === "paused";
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
            onClick={() => {
              setSettingsTab("models");
              setSettingsOpen(true);
            }}
            aria-label="Open Settings"
            title="Settings"
          >
            <IconSettings size={16} />
          </button>
        </div>
      )}

      {/* Action Pill Dock — centered sculptural glass on Home, slides to sleek top-center in Workspace */}
      <header className={`vh-action-dock ${isHome ? "is-launcher" : "is-docked"}`}>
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
              onClick={() => setMode("home")}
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
                onClick={() => void startRecordingNow("Capture-Meeting")}
                title="Start Meeting capture (Mic + System audio + Diarization)"
              >
                <IconRadio size={16} />
                <span>Record Meeting</span>
              </button>
              <button
                type="button"
                className="vh-hero-pill vh-magnetic"
                onClick={() => void startRecordingNow("Capture-Single")}
                title="Quick voice dictation (Microphone only · Ctrl+Shift+D)"
              >
                <IconMic size={16} />
                <span>Dictate</span>
              </button>
            </>
          )}

          {!isHome && (
            <>
              <span className="vh-dock-divider" aria-hidden="true" />
              <button
                type="button"
                className={`vh-hero-pill vh-magnetic ${
                  mode === "scrub" ? "is-active" : ""
                }`}
                onClick={() => setMode("scrub")}
                title="Daily Scrub · Morning Brief & Pre-Call Prep"
              >
                <IconBrief size={15} />
                <span>Daily Scrub</span>
                {dueTodayCount > 0 && (
                  <span className="vh-pill-badge num">{dueTodayCount}</span>
                )}
              </button>
            </>
          )}

          <button
            type="button"
            className={`vh-hero-pill vh-magnetic ${
              mode === "calendar" ? "is-active" : ""
            }`}
            onClick={() => setMode("calendar")}
          >
            <IconCalendar size={16} />
            <span>Calendar</span>
          </button>

          {!isHome && (
            <button
              type="button"
              className={`vh-hero-pill vh-magnetic ${
                mode === "split" ? "is-active" : ""
              }`}
              onClick={() => setMode((m) => (m === "split" ? "notes" : "split"))}
              title="Calendar & Notes Split View"
            >
              <IconColumns size={15} />
              <span>Split</span>
            </button>
          )}

          <button
            type="button"
            className={`vh-hero-pill vh-magnetic ${
              mode === "notes" ? "is-active" : ""
            }`}
            onClick={() => setMode("notes")}
          >
            <IconNote size={16} />
            <span>Notes</span>
          </button>

          {!isHome && (
            <button
              type="button"
              className={`vh-hero-pill vh-magnetic ${
                mode === "review" ? "is-active" : ""
              }`}
              onClick={() => {
                setMode("review");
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
              onClick={() => {
                setSettingsTab("models");
                setSettingsOpen(true);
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

      {/* Subtle in-app recording / transcribing banner */}
      {(isRecording || isTranscribing) && (
        <div className="vh-live-banner" role="status" aria-live="polite">
          <span className="vh-live-dot" />
          <span>
            {isTranscribing
              ? "Transcribing locally…"
              : `Recording ${
                  recordingStatus.captureKind === "Capture-Meeting"
                    ? "Meeting (Mic + System)"
                    : "Dictation"
                } · ${formatElapsed(recordingStatus.elapsedMs)}`}
          </span>
          {isRecording && (
            <button
              type="button"
              className="vh-pill-btn"
              onClick={() => void handleStopRecording()}
            >
              Finish &amp; Transcribe
            </button>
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
            onClick={() => {
              setSettingsTab("models");
              setSettingsOpen(true);
            }}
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
              archive={archive}
              hub={hub}
              activeCaptureId={activeCapture?.id ?? null}
              activeCapture={activeCapture}
              selectedProjectId={selectedProjectId}
              selectedPersonId={selectedPersonId}
              knownSpeakersByCapture={knownSpeakersByCapture}
              customFolders={customFolders}
              sortRules={sortRules}
              widthPx={sidebarWidth}
              onResizeWidth={handleResizeSidebar}
              onCollapse={() => setSidebarCollapsed(true)}
              onSelectCapture={(id) => {
                if (mode !== "split") setMode("notes");
                void openCapture(id);
              }}
              onSelectProject={(proj) => {
                setSelectedProjectId((prev) =>
                  prev === proj.id ? null : proj.id
                );
                setSelectedPersonId(null);
                if (mode !== "split") setMode("notes");
              }}
              onSelectPerson={(person) => {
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
              onOpenSearch={() => setSearchOpen(true)}
              onOpenImport={() => setImportOpen(true)}
            />
          )}

          <main
            ref={focusCanvasRef}
            className={`vh-focus-canvas ${mode === "split" ? "is-split" : ""}`}
            aria-label="Workspace content"
          >
            {mode === "scrub" && (
              <DailyScrubView
                scrub={hub?.dailyScrub ?? null}
                allCommitments={hub?.commitments ?? []}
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
                  />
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
                          const updated = await client.updateCaptureTitle(
                            activeCapture.id,
                            titleDraft.trim()
                          );
                          setActiveCapture(updated);
                          await refreshArchive(activeWorkspaceId);
                          setEditingTitle(false);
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
                      <button
                        type="button"
                        className="vh-pill-btn"
                        onClick={() => void handleCopyTranscript()}
                      >
                        <IconCopy size={14} />
                        <span>Copy</span>
                      </button>
                      <button
                        type="button"
                        className="vh-pill-btn"
                        disabled={busyAction === "summarize"}
                        onClick={() => void handleSummarizeCapture()}
                      >
                        {busyAction === "summarize" ? "Summarizing…" : "Summarize"}
                      </button>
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
                          await client.detachTag(activeCapture.id, t);
                          await openCapture(activeCapture.id, currentTimeMs);
                          await refreshArchive(activeWorkspaceId);
                        }}
                      >
                        #{t} ×
                      </button>
                    ))}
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
                  </div>
                </header>

                {editingFolder && (
                  <div className="vh-org-bar">
                    <form
                      className="vh-inline-add"
                      onSubmit={async (e) => {
                        e.preventDefault();
                        const updated = await client.updateCaptureOrganization(
                          activeCapture.id,
                          activeCapture.area,
                          activeCapture.subArea,
                          folderDraft.trim() || null
                        );
                        setActiveCapture(updated);
                        await refreshArchive(activeWorkspaceId);
                        setEditingFolder(false);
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
                        if (!tagDraft.trim()) return;
                        await client.attachTag(activeCapture.id, tagDraft.trim());
                        setTagDraft("");
                        await openCapture(activeCapture.id, currentTimeMs);
                        await refreshArchive(activeWorkspaceId);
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
                      const nextPinned = await client.setCapturePinned(
                        activeCapture.id,
                        !activeCapture.pinned
                      );
                      setActiveCapture({ ...activeCapture, pinned: nextPinned });
                      await refreshArchive(activeWorkspaceId);
                    }}
                    speakerFilterId={speakerFilterId}
                    onToggleSpeakerFilter={(id) =>
                      setSpeakerFilterId((prev) => (prev === id ? null : id))
                    }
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
                    onToggleSpeakerFilter={(id) =>
                      setSpeakerFilterId((prev) => (prev === id ? null : id))
                    }
                    onSeekMs={(ms) => setCurrentTimeMs(ms)}
                    onRenameSpeaker={async (speakerId, newName) => {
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
                      showToast(`Assigned speaker to ${newName}.`);
                    }}
                  />
                </div>

                {/* Summary & Action Items Card */}
                {(activeCapture.polishOutputs.length > 0 ||
                  activeCapture.tasks.length > 0) && (
                  <section className="vh-summary-card" aria-label="Summary and tasks">
                    {activeCapture.polishOutputs[0] && (
                      <div className="vh-summary-body">
                        <span className="vh-micro-label">
                          {activeCapture.polishOutputs[0].profileName ===
                          "Meeting Distill & Tasks"
                            ? "Summary"
                            : activeCapture.polishOutputs[0].profileName}
                        </span>
                        <p className="vh-summary-text">
                          {activeCapture.polishOutputs[0].summary ||
                            activeCapture.polishOutputs[0].contentMd}
                        </p>
                      </div>
                    )}
                    {activeCapture.tasks.length > 0 && (
                      <div className="vh-tasks-strip">
                        <span className="vh-micro-label">Action Items</span>
                        {activeCapture.tasks.map((task) => (
                          <label key={task.id} className="vh-task-row">
                            <input
                              type="checkbox"
                              className="vh-checkbox"
                              checked={task.done}
                              onChange={async (e) => {
                                await client.toggleTask(task.id, e.target.checked);
                                await openCapture(activeCapture.id, currentTimeMs);
                              }}
                            />
                            <span className={task.done ? "is-done" : ""}>
                              {task.text}
                            </span>
                          </label>
                        ))}
                      </div>
                    )}
                  </section>
                )}

                {/* Bidirectional Commitments Strip (I owe / They owe + Local Anti-Gemini-Bug Extraction) */}
                <section
                  className="vh-commitments-card"
                  aria-label="Note commitments"
                >
                  <div className="vh-card-head-row">
                    <div>
                      <span className="vh-micro-label">
                        Commitments ({activeCaptureCommitments.length})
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
                  ) : (
                    <p className="vh-muted-copy">
                      No open commitments extracted for this note yet. Run local analysis to detect unresolved promises and deadlines.
                    </p>
                  )}
                </section>

                {/* Fellow-style Private Notes Scratchpad (Blurred by default & strictly firewalled from Client Recap) */}
                <section
                  className="vh-private-note-card"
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
                    rows={2}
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

                {/* Calm, borderless Transcript Reading Flow (Granola / Obsidian feel) */}
                <div className="vh-transcript-flow">
                  <TranscriptSurface
                    capture={activeCapture}
                    currentTimeMs={currentTimeMs}
                    speakerFilterId={speakerFilterId}
                    onSeekMs={(ms) => setCurrentTimeMs(ms)}
                    onUpdateBlockText={async (blockId, nextText) => {
                      await client.updateTranscriptBlockText(blockId, nextText);
                      await openCapture(activeCapture.id, currentTimeMs);
                    }}
                    onSplitBlock={async (blockId, charOffset) => {
                      const res = await client.splitTranscriptBlock(
                        blockId,
                        charOffset
                      );
                      await openCapture(activeCapture.id, currentTimeMs);
                      return res.second.id;
                    }}
                    onMergeBlocks={async (a, b) => {
                      await client.mergeTranscriptBlocks(a, b);
                      await openCapture(activeCapture.id, currentTimeMs);
                    }}
                    onRenameSpeaker={async (speakerId, newName) => {
                      const updated = await client.renameSpeaker(
                        activeCapture.id,
                        speakerId,
                        newName
                      );
                      setActiveCapture(updated);
                      if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
                    }}
                    onMergeSpeakers={async (src, dst) => {
                      const updated = await client.mergeSpeakers(
                        activeCapture.id,
                        src,
                        dst
                      );
                      setActiveCapture(updated);
                      if (activeWorkspaceId) await refreshHub(activeWorkspaceId);
                    }}
                    onUpsertEditorNote={async (blockId, text) => {
                      await client.upsertEditorNote(blockId, text);
                      await openCapture(activeCapture.id, currentTimeMs);
                    }}
                    onDeleteEditorNote={async (blockId) => {
                      await client.deleteEditorNote(blockId);
                      await openCapture(activeCapture.id, currentTimeMs);
                    }}
                  />
                </div>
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
                      await startRecordingNow("Capture-Meeting", ev.title);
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
                  onOpenCalendarSettings={() => {
                    setSettingsTab("calendar");
                    setSettingsOpen(true);
                  }}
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
          </main>
        </div>
      )}

      {/* Floating Glass Toast */}
      {toast && (
        <div className="vh-toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}

      {/* Unified Settings Sheet */}
      <SettingsModal
        open={settingsOpen}
        initialTab={settingsTab}
        onClose={() => setSettingsOpen(false)}
        workspaces={workspaces}
        activeWorkspaceId={activeWorkspaceId}
        onSelectWorkspace={async (wsId) => {
          const boot = await client.setActiveWorkspace(wsId);
          setActiveWorkspaceId(boot.activeWorkspaceId);
          setArchive(boot.archive);
          if (boot.activeCapture) {
            await openCapture(boot.activeCapture.id);
          } else {
            setActiveCapture(null);
          }
          await refreshAuxiliary(boot.activeWorkspaceId, boot.activeCapture?.id);
        }}
        onCreateWorkspace={async (name) => {
          const ws = await client.createWorkspace(name);
          const boot = await client.setActiveWorkspace(ws.id);
          setWorkspaces(boot.workspaces);
          setActiveWorkspaceId(boot.activeWorkspaceId);
          setArchive(boot.archive);
          setActiveCapture(boot.activeCapture);
        }}
        appearance={appearance}
        onUpdateAppearance={async (input: UpdateAppearanceInput) => {
          const updated = await client.updateAppearance(input);
          setAppearance(updated);
          applyAppearanceToDom(updated);
        }}
        chimeEnabled={chimeEnabled}
        onToggleChime={setChimeEnabled}
        capturePrefs={capturePrefs}
        onUpdateCapturePrefs={async (prefs) => {
          const updated = await client.updateCaptureWorkbenchPrefs(prefs);
          setCapturePrefs(updated);
        }}
        audioInputDevices={audioInputDevices}
        onRefreshAudioDevices={async () => {
          const devices = await client.listAudioInputDevices();
          setAudioInputDevices(devices);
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
          await client.setWorkspaceTranscriptionSelection(activeWorkspaceId, {
            backendMode: "local_gguf",
            localModelId: modelId,
            computeTarget: useVulkan ? "vulkan" : "cpu_only",
            cloudProvider:
              transcription?.workspaceDefault.cloudProvider ?? "groq_whisper",
            cloudModel:
              transcription?.workspaceDefault.cloudModel ??
              "whisper-large-v3-turbo",
            languageHint,
          });
          await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
        }}
        onDownloadModel={async (modelId) => {
          await client.downloadSpeechModel(modelId);
          await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
        }}
        onInstallRuntime={async () => {
          await client.installNativeRuntime();
          await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
        }}
        onWarmupModel={async () => {
          const warmed = await client.warmupTranscriptionModel(activeWorkspaceId);
          setModelWarmStatus(
            warmed.loadedBackend
              ? `Model ready · ${warmed.loadedBackend}`
              : "Model ready"
          );
          await refreshAuxiliary(activeWorkspaceId, activeCapture?.id);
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
          const updated = await client.installLocalLlmRuntime();
          setLocalLlmStatus(updated);
        }}
        onDownloadLocalLlmModel={async (modelId: string) => {
          const updated = await client.downloadLocalLlmModel(modelId);
          setLocalLlmStatus(updated);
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
        onDownloadUpdate={async (info) => client.downloadAppUpdateAsset(info)}
      />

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
        suppressAutoExpand={
          settingsOpen ||
          searchOpen ||
          exportOpen ||
          importOpen ||
          recapModalOpen ||
          ritualModalKind !== null
        }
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
          if (!activeWorkspaceId) return;
          const scanText = activeCapture
            ? `${activeCapture.title} ${activeCapture.blocks
                .map((b) => b.text)
                .join(" ")} PR 555`
            : "Heroflow Skills PR 555 PipeWire routing";
          const cards = await client.matchLiveContextForText(
            activeWorkspaceId,
            scanText,
            activeCapture
              ? activeCapture.speakers
                  .filter((s) => !s.isSelf)
                  .map((s) => s.name)
              : ["Bob", "Lea Weber"],
            "dion",
            activeCapture?.id ?? null
          );
          setLiveContextCards(cards);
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
        onClose={() => setExportOpen(false)}
      />
    </div>
  );
}

export default App;
