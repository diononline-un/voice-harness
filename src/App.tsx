import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ExportModal } from "./components/ExportModal";
import {
  IconCalendar,
  IconColumns,
  IconCopy,
  IconMic,
  IconMore,
  IconNote,
  IconPanelLeft,
  IconSettings,
  IconSunMoon,
  IconTrash,
  VoiceHarnessLogo,
} from "./components/Icons";
import { ImportMediaModal } from "./components/ImportMediaModal";
import { MinimalCalendarView } from "./components/MinimalCalendarView";
import { MinimalSidebar } from "./components/MinimalSidebar";
import { PlayerWaveform } from "./components/PlayerWaveform";
import { SearchModal } from "./components/SearchModal";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";
import { SpeakerBar } from "./components/SpeakerBar";
import { TranscriptSurface } from "./components/TranscriptSurface";
import { playRecordStartChime, playRecordStopChime } from "./lib/chime";
import { formatBytesLabel, formatDurationMs, vhIpc, type VhIpcClient } from "./lib/ipc";
import { attachMagneticHover } from "./lib/magnetic";
import type {
  AppearanceState,
  Area,
  AreaRetentionPolicy,
  AudioInputDevice,
  CaptureDetail,
  CaptureKind,
  CaptureSortRule,
  CaptureSummary,
  CaptureWorkbenchPrefs,
  GroupedArchiveView,
  IngestMediaRequest,
  LlmSettingsSnapshot,
  McpConnectorStatus,
  NotionConnectorConfig,
  NotionParentKind,
  RecordingSessionStatus,
  SearchHit,
  TranscriptionEngineSnapshot,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  WorkspaceSummary,
  WorkspaceTrackingSnapshot,
} from "./types";

export interface AppProps {
  client?: VhIpcClient;
  initialView?: AppMode;
}

export type AppMode = "home" | "notes" | "calendar" | "split";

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
  const [recordMode, setRecordMode] = useState<CaptureKind>("Capture-Single");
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
      const next = Math.max(320, Math.min(560, Math.round(startW + (ev.clientX - startX))));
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
      setKnownSpeakersByCapture((prev) => ({
        ...prev,
        [detail.id]: detail.speakers.filter((s) => !s.isSelf).map((s) => s.name),
      }));
      const url = await client.getMediaStreamUrl(captureId).catch(() => null);
      setMediaStreamUrl(url);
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

  const refreshAuxiliary = useCallback(
    async (wsId: string, capId?: string | null) => {
      const [tr, cal, notion, mcp, llm, trk, prefs, devices, policies] =
        await Promise.all([
          client.getTranscriptionEngineSnapshot(wsId, capId).catch(() => null),
          client.listCalendarView(wsId, 7, false).catch(() => null),
          client.getNotionConfig().catch(() => null),
          client.getMcpConnectorStatus().catch(() => null),
          client.listLlmProviders().catch(() => null),
          client.getTrackingSnapshot(wsId, capId).catch(() => null),
          client.getCaptureWorkbenchPrefs().catch(() => DEFAULT_PREFS),
          client.listAudioInputDevices().catch(() => []),
          client.listRetentionPolicies(wsId).catch(() => []),
        ]);
      if (tr) setTranscription(tr);
      if (cal) setCalendar(cal);
      if (notion) setNotionConfig(notion);
      if (mcp) setMcpStatus(mcp);
      if (llm) setLlmSettings(llm);
      if (trk) setTracking(trk);
      setCapturePrefs(prefs);
      setAudioInputDevices(devices);
      setRetentionPolicies(policies);
      return tr;
    },
    [client]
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
          const url = await client
            .getMediaStreamUrl(boot.activeCapture.id)
            .catch(() => null);
          if (!cancelled) setMediaStreamUrl(url);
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
              setModelWarmStatus(
                warmed.loadedBackend
                  ? `${readyAsr.displayName} ready · ${warmed.loadedBackend}${
                      warmed.lastLoadMs ? ` (${warmed.lastLoadMs}ms)` : ""
                    }`
                  : `${readyAsr.displayName} ready`
              );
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

  const handleInstantRecordToggle = useCallback(async () => {
    if (!activeWorkspaceId) return;
    if (recordingStatus.state === "recording" || recordingStatus.state === "paused") {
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
      return;
    }

    await startRecordingNow(recordMode);
  }, [
    activeWorkspaceId,
    capturePrefs.copyDictationToClipboard,
    chimeEnabled,
    client,
    openCapture,
    recordMode,
    recordingStatus.state,
    refreshArchive,
    showToast,
    startRecordingNow,
  ]);

  // Global in-app shortcuts: Ctrl+Shift+D (Record), Ctrl+K (Search), Ctrl+\ (Toggle sidebar)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "d") {
        e.preventDefault();
        void handleInstantRecordToggle();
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
  const activeWorkspace = useMemo(
    () => workspaces.find((w) => w.id === activeWorkspaceId) ?? null,
    [workspaces, activeWorkspaceId]
  );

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
            className="vh-icon-pill vh-magnetic"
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
            className="vh-icon-pill vh-magnetic"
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
                className="vh-icon-pill vh-magnetic"
                onClick={() => setSidebarCollapsed(false)}
                aria-label="Show sidebar"
                title="Show sidebar (Ctrl+\)"
              >
                <IconPanelLeft size={15} />
              </button>
            )}
            <button
              type="button"
              className="vh-brand-pill vh-magnetic"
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
          <div className="vh-record-cluster">
            <button
              type="button"
              className={`vh-hero-pill vh-hero-pill-record vh-magnetic ${
                isRecording ? "is-recording" : ""
              }`}
              onClick={() => void handleInstantRecordToggle()}
              aria-pressed={isRecording}
            >
              <IconMic size={16} />
              <span>
                {isRecording
                  ? `Stop · ${formatElapsed(recordingStatus.elapsedMs)}`
                  : recordMode === "Capture-Meeting"
                    ? "Record Meeting"
                    : "Instant Record"}
              </span>
            </button>
            {!isRecording && (
              <div
                className="vh-record-mode-mini"
                role="group"
                aria-label="Recording mode"
              >
                <button
                  type="button"
                  className={`vh-mini-mode-btn ${
                    recordMode === "Capture-Single" ? "is-active" : ""
                  }`}
                  onClick={() => setRecordMode("Capture-Single")}
                  title="Dictate (Microphone only)"
                >
                  Mic
                </button>
                <button
                  type="button"
                  className={`vh-mini-mode-btn ${
                    recordMode === "Capture-Meeting" ? "is-active" : ""
                  }`}
                  onClick={() => setRecordMode("Capture-Meeting")}
                  title="Meeting (Mic + System audio)"
                >
                  Meeting
                </button>
              </div>
            )}
          </div>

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
        </nav>

        {!isHome && (
          <div className="vh-dock-right">
            <button
              type="button"
              className="vh-icon-pill vh-magnetic"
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
              className="vh-icon-pill vh-magnetic"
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
              className="vh-pill-btn vh-magnetic"
              onClick={() => void handleInstantRecordToggle()}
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
            className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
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
        </div>
      )}

      {/* Clean 2-Column Workspace (Resizable Left Sidebar + Calm Center Focus; Right Open & Transparent) */}
      {!isHome && (
        <div className="vh-workspace-flex">
          {!sidebarCollapsed && (
            <MinimalSidebar
              archive={archive}
              activeCaptureId={activeCapture?.id ?? null}
              activeCapture={activeCapture}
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
            className={`vh-focus-canvas ${mode === "split" ? "is-split" : ""}`}
            aria-label="Workspace content"
          >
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
                    await openCapture(created.id);
                    if (mode !== "split") setMode("notes");
                    if (startRec) {
                      setRecordMode("Capture-Meeting");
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

            {mode === "split" && (
              <div
                className={`vh-split-resizer ${splitDragging ? "is-dragging" : ""}`}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize calendar and notes split"
                onPointerDown={handleSplitResizePointerDown}
              />
            )}

            {(mode === "notes" || mode === "split") && (
              <div className={mode === "split" ? "vh-split-note-pane" : "vh-note-full-pane"}>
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
                        className="vh-pill-btn vh-magnetic"
                        onClick={() => void handleCopyTranscript()}
                      >
                        <IconCopy size={14} />
                        <span>Copy</span>
                      </button>
                      <button
                        type="button"
                        className="vh-pill-btn vh-magnetic"
                        disabled={busyAction === "summarize"}
                        onClick={() => void handleSummarizeCapture()}
                      >
                        {busyAction === "summarize" ? "Summarizing…" : "Summarize"}
                      </button>
                      <button
                        type="button"
                        className="vh-pill-btn vh-magnetic"
                        disabled={busyAction === "notion"}
                        onClick={() => void handleSendToNotion()}
                      >
                        {busyAction === "notion" ? "Sending…" : "Send to Notion"}
                      </button>

                      {/* Clean Glass Overflow Menu for Re-transcribe, Export, Delete Audio, Delete Note */}
                      <div ref={noteMenuRef} className="vh-note-menu-wrap">
                        <button
                          type="button"
                          className="vh-icon-pill vh-magnetic"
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
                          {activeCapture.polishOutputs[0].profileName}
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
                    }}
                    onMergeSpeakers={async (src, dst) => {
                      const updated = await client.mergeSpeakers(
                        activeCapture.id,
                        src,
                        dst
                      );
                      setActiveCapture(updated);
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
                  Your local transcripts, speakers, and summaries live here.
                </p>
                <button
                  type="button"
                  className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                  onClick={() => void handleInstantRecordToggle()}
                >
                  Instant Record
                </button>
              </div>
                )}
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
