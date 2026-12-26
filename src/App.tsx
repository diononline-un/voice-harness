import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ExportModal } from "./components/ExportModal";
import {
  IconCalendar,
  IconMic,
  IconNote,
  IconSettings,
  IconSunMoon,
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
import { vhIpc, type VhIpcClient } from "./lib/ipc";
import type {
  AppearanceState,
  CaptureDetail,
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

export type AppMode = "home" | "notes" | "calendar";

const DEFAULT_APPEARANCE: AppearanceState = {
  theme: "smoke-glass",
  accent: "cobalt",
  tileOpacity: 0.78,
  glassBlur: 20,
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

function flattenArchive(archive: GroupedArchiveView | null): CaptureSummary[] {
  if (!archive) return [];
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
  const [customFolders, setCustomFolders] = useState<string[]>(() => {
    try {
      const saved = window.localStorage.getItem("vh-custom-folders");
      return saved ? (JSON.parse(saved) as string[]) : ["Work", "Private", "Selbstständigkeit"];
    } catch {
      return ["Work", "Private", "Selbstständigkeit"];
    }
  });
  const [knownSpeakersByCapture, setKnownSpeakersByCapture] = useState<
    Record<string, string[]>
  >({});

  // Playback & surface state
  const [currentTimeMs, setCurrentTimeMs] = useState(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [speakerFilterId, setSpeakerFilterId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [editingFolder, setEditingFolder] = useState(false);
  const [folderDraft, setFolderDraft] = useState("");
  const [tagDraft, setTagDraft] = useState("");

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

  const openCapture = useCallback(
    async (captureId: string, jumpMs = 0) => {
      const detail = await client.getCaptureDetail(captureId);
      setActiveCapture(detail);
      setCurrentTimeMs(jumpMs);
      setIsPlaying(false);
      setSpeakerFilterId(null);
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
      const [tr, cal, notion, mcp, llm, trk, prefs] = await Promise.all([
        client.getTranscriptionEngineSnapshot(wsId, capId).catch(() => null),
        client.listCalendarView(wsId, 7, false).catch(() => null),
        client.getNotionConfig().catch(() => null),
        client.getMcpConnectorStatus().catch(() => null),
        client.listLlmProviders().catch(() => null),
        client.getTrackingSnapshot(wsId, capId).catch(() => null),
        client.getCaptureWorkbenchPrefs().catch(() => DEFAULT_PREFS),
      ]);
      if (tr) setTranscription(tr);
      if (cal) setCalendar(cal);
      if (notion) setNotionConfig(notion);
      if (mcp) setMcpStatus(mcp);
      if (llm) setLlmSettings(llm);
      if (trk) setTracking(trk);
      setCapturePrefs(prefs);
      return tr;
    },
    [client]
  );

  // Initial bootstrap + background model warmup ("Loading model into RAM…")
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const boot = await client.bootstrapWorkbench();
        if (cancelled) return;
        setWorkspaces(boot.workspaces);
        setActiveWorkspaceId(boot.activeWorkspaceId);
        setArchive(boot.archive);
        const initialApp =
          boot.appearance.theme === "carbon"
            ? { ...boot.appearance, theme: "smoke-glass" as const }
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

  // Poll live recording elapsed timer while recording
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

    // Start instant recording cleanly in-app (no intrusive OS overlay)
    if (chimeEnabled) playRecordStartChime();
    try {
      const streams = await client.listCaptureStreams().catch(() => []);
      const activeAppStream = streams.find((s) => s.hasActiveOutput);
      const isMeeting = Boolean(activeAppStream);
      const started = await client.startRecordingSession({
        workspaceId: activeWorkspaceId,
        captureKind: isMeeting ? "Capture-Meeting" : "Capture-Single",
        selectedStreamNodeIds: activeAppStream ? [activeAppStream.nodeId] : [],
        targetArea: isMeeting ? "Meetings" : "Unsorted",
        targetSubArea: isMeeting ? "Work" : null,
      });
      setRecordingStatus(started);
      if (mode === "home") setMode("notes");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not start recording");
    }
  }, [
    activeWorkspaceId,
    capturePrefs.copyDictationToClipboard,
    chimeEnabled,
    client,
    mode,
    openCapture,
    recordingStatus.state,
    refreshArchive,
    showToast,
  ]);

  // Global in-app shortcuts: Ctrl+Shift+D (Instant Record), Cmd/Ctrl+K (Search)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "d") {
        e.preventDefault();
        void handleInstantRecordToggle();
      } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearchOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleInstantRecordToggle]);

  const handleToggleGlassLook = async () => {
    const nextTheme =
      appearance.theme === "white-glass" ? "smoke-glass" : "white-glass";
    const updated = await client.updateAppearance({ theme: nextTheme });
    setAppearance(updated);
    applyAppearanceToDom(updated);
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
      {/* Top Centered Action Pill Bar — slides cleanly from center on Home to top-center in Workspace */}
      <header className={`vh-action-dock ${isHome ? "is-launcher" : "is-docked"}`}>
        {!isHome && (
          <button
            type="button"
            className="vh-brand-pill"
            onClick={() => setMode("home")}
            title="Return to Home"
          >
            Voice Harness
          </button>
        )}

        {isHome && (
          <div className="vh-home-hero">
            <h1 className="vh-home-title">Voice Harness</h1>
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
          <button
            type="button"
            className={`vh-hero-pill vh-hero-pill-record ${
              isRecording ? "is-recording" : ""
            }`}
            onClick={() => void handleInstantRecordToggle()}
            aria-pressed={isRecording}
          >
            <IconMic size={17} />
            <span>
              {isRecording
                ? `Stop · ${formatElapsed(recordingStatus.elapsedMs)}`
                : "Instant Record"}
            </span>
          </button>

          <button
            type="button"
            className={`vh-hero-pill ${mode === "calendar" ? "is-active" : ""}`}
            onClick={() => setMode("calendar")}
          >
            <IconCalendar size={17} />
            <span>Calendar</span>
          </button>

          <button
            type="button"
            className={`vh-hero-pill ${mode === "notes" ? "is-active" : ""}`}
            onClick={() => setMode("notes")}
          >
            <IconNote size={17} />
            <span>Notes</span>
          </button>
        </nav>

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
      </header>

      {/* Subtle in-app top recording / transcribing banner (no intrusive OS overlay) */}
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
              className="vh-ghost-pill"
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
            Press <kbd>Ctrl+Shift+D</kbd> anywhere in-app to dictate
          </span>
          <span>·</span>
          <span>
            <kbd>Ctrl+K</kbd> to search
          </span>
        </div>
      )}

      {/* Clean 2-Column Workspace (Left Sidebar + Center Focus; Right Clean & Open) */}
      {!isHome && (
        <div className="vh-workspace-grid">
          <MinimalSidebar
            workspaces={workspaces}
            activeWorkspaceId={activeWorkspaceId}
            archive={archive}
            activeCaptureId={activeCapture?.id ?? null}
            activeCapture={activeCapture}
            knownSpeakersByCapture={knownSpeakersByCapture}
            customFolders={customFolders}
            sortRules={sortRules}
            onSelectCapture={(id) => {
              setMode("notes");
              void openCapture(id);
            }}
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

          <main className="vh-focus-canvas" aria-label="Workspace content">
            {mode === "calendar" ? (
              <MinimalCalendarView
                snapshot={calendar}
                recentCaptures={recentCaptures}
                onPrepareEvent={async (ev: UpcomingCalendarEvent) => {
                  const created = await client.prepareCaptureFromEvent(
                    activeWorkspaceId,
                    ev.id || ev.title,
                    ev.suggestedSubArea
                  );
                  await refreshArchive(activeWorkspaceId);
                  await openCapture(created.id);
                  setMode("notes");
                }}
                onSelectCapture={(id) => {
                  setMode("notes");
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
              />
            ) : activeCapture ? (
              <div className="vh-note-surface">
                <header className="vh-note-header">
                  <div className="vh-note-title-block">
                    <h2 className="vh-note-title">{activeCapture.title}</h2>
                    <div className="vh-note-meta-pills">
                      <span className="vh-meta-pill">
                        {activeCapture.folder || activeCapture.area}
                      </span>
                      <span className="vh-meta-pill">{activeCapture.asrModel}</span>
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
                  </div>

                  <div className="vh-note-actions">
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
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyAction === "notion"}
                      onClick={() => void handleSendToNotion()}
                    >
                      {busyAction === "notion" ? "Sending…" : "Send to Notion"}
                    </button>
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      onClick={() => void handleRetranscribe()}
                      disabled={isTranscribing}
                    >
                      Re-transcribe
                    </button>
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      onClick={() => setExportOpen(true)}
                    >
                      Export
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

                {/* Audio Player + Waveform at top of Note */}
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
                  />

                  {/* Speaker Talk-Time Bar + ICS Attendee Assignment Dropdown */}
                  <SpeakerBar
                    speakers={activeCapture.speakers}
                    calendarEvents={calendar?.events ?? []}
                    captureTitle={activeCapture.title}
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

                {/* Latest Summary & Action Items Card (only shown when present) */}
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

                {/* Clean Focus Transcript Surface */}
                <div className="vh-transcript-card">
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
                <h2>Select a note or start recording</h2>
                <p className="vh-muted-copy">
                  Your transcripts, speakers, and summaries live here.
                </p>
                <button
                  type="button"
                  className="vh-pill-btn vh-pill-btn-primary"
                  onClick={() => void handleInstantRecordToggle()}
                >
                  Instant Record
                </button>
              </div>
            )}
          </main>
        </div>
      )}

      {/* Subtle Floating Toast */}
      {toast && (
        <div className="vh-toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}

      {/* Unified Settings Drawer */}
      <SettingsModal
        open={settingsOpen}
        initialTab={settingsTab}
        onClose={() => setSettingsOpen(false)}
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
          apiKey: string
        ) => {
          if (apiKey.trim()) {
            await client.setNotionApiKey(apiKey.trim());
          }
          const updated = await client.updateNotionConfig({
            parentKind,
            parentId,
          });
          setNotionConfig(updated);
        }}
        onClearNotionKey={async () => {
          const updated = await client.clearNotionApiKey();
          setNotionConfig(updated);
        }}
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
