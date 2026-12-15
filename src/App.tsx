import React, { useCallback, useEffect, useRef, useState } from "react";
import { CenterCapturePane } from "./components/CenterCapturePane";
import { ExportModal } from "./components/ExportModal";
import { ImportMediaModal } from "./components/ImportMediaModal";
import { LeftArchivePane } from "./components/LeftArchivePane";
import {
  PolishProvidersModal,
  type PolishModalTab,
} from "./components/PolishProvidersModal";
import { RightHorizonPane } from "./components/RightHorizonPane";
import { SearchModal } from "./components/SearchModal";
import { TelemetryStatusBar } from "./components/TelemetryStatusBar";
import { TranscriptionEngineModal } from "./components/TranscriptionEngineModal";
import { vhIpc, type VhIpcClient } from "./lib/ipc";
import type {
  AppearanceState,
  Area,
  AreaRetentionPolicy,
  CaptureDetail,
  CompanionEngineState,
  ConfigureLlmProviderInput,
  CreatePolishProfileInput,
  GroupedArchiveView,
  IngestMediaRequest,
  LlmSettingsSnapshot,
  ManualCleanupMode,
  PolishProfileSummary,
  PrimaryBucket,
  RetentionSweepReport,
  SearchHit,
  TaskItem,
  TelemetrySnapshot,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
  UpdateAppearanceInput,
  UpdatePolishProfileInput,
  WorkspaceSummary,
} from "./types";

export interface AppProps {
  client?: VhIpcClient;
  pendingMemoryCardsOverride?: number;
}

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
  } else if (document.head.lastElementChild !== styleEl) {
    document.head.appendChild(styleEl);
  }
  styleEl.textContent = appearance.customCss;
}

const DEFAULT_APPEARANCE: AppearanceState = {
  theme: "carbon",
  accent: "copper",
  tileOpacity: 0.76,
  glassBlur: 16,
  customCss: "",
  themeCssPath: "~/.config/voice-harness/theme.css",
};

const DEFAULT_TELEMETRY: TelemetrySnapshot = {
  activeModel: "cohere-transcribe-2.0 · Q8_0 (CPU)",
  cpuRtfLabel: "CPU 38x RTF · 612 MiB",
  sessionPolishTokens: 0,
  vocabTermCount: 0,
  contextSourceCount: 0,
  pendingMemoryCards: 0,
};

export function App({
  client = vhIpc,
  pendingMemoryCardsOverride,
}: AppProps): React.ReactElement {
  const [workspaces, setWorkspaces] = useState<WorkspaceSummary[]>([]);
  const [activeWorkspaceId, setActiveWorkspaceId] = useState<string>("");
  const [appearance, setAppearance] =
    useState<AppearanceState>(DEFAULT_APPEARANCE);
  const [archive, setArchive] = useState<GroupedArchiveView>({
    pinned: [],
    folders: [],
    historyGroups: [],
  });
  const [workspaceTags, setWorkspaceTags] = useState<string[]>([]);
  const [activeCapture, setActiveCapture] = useState<CaptureDetail | null>(
    null
  );
  const [polishProfiles, setPolishProfiles] = useState<PolishProfileSummary[]>(
    []
  );
  const [workspaceOpenTasks, setWorkspaceOpenTasks] = useState<TaskItem[]>([]);
  const [upcomingCalendar, setUpcomingCalendar] =
    useState<UpcomingCalendarSnapshot>({
      workspaceId: "",
      events: [],
      sources: [],
      hasMatonApiKey: false,
      syncState: "unconfigured",
      statusNotice: null,
      lastSyncedAt: null,
    });
  const [isCalendarRefreshing, setIsCalendarRefreshing] =
    useState<boolean>(false);
  const [telemetry, setTelemetry] =
    useState<TelemetrySnapshot>(DEFAULT_TELEMETRY);

  const [activeBucket, setActiveBucket] = useState<PrimaryBucket>("All");
  const [activeSubArea, setActiveSubArea] = useState<string>("All");
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState<string>("");

  const [currentTimeMs, setCurrentTimeMs] = useState<number>(94_000);
  const [isPlaying, setIsPlaying] = useState<boolean>(false);
  const [isRecording, setIsRecording] = useState<boolean>(false);
  const [isPolishing, setIsPolishing] = useState<boolean>(false);
  const [polishError, setPolishError] = useState<string | null>(null);
  const [llmSettings, setLlmSettings] = useState<LlmSettingsSnapshot | null>(
    null
  );
  const [polishModalTab, setPolishModalTab] = useState<PolishModalTab | null>(
    null
  );
  const [isSearchModalOpen, setIsSearchModalOpen] = useState<boolean>(false);
  const [isExportModalOpen, setIsExportModalOpen] = useState<boolean>(false);
  const [isEngineModalOpen, setIsEngineModalOpen] = useState<boolean>(false);
  const [showImportModal, setShowImportModal] = useState<boolean>(false);
  const [mediaStreamUrl, setMediaStreamUrl] = useState<string | null>(null);
  const [retentionPolicies, setRetentionPolicies] = useState<
    AreaRetentionPolicy[]
  >([]);

  const searchInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let cancelled = false;
    client.bootstrapWorkbench().then((boot) => {
      if (cancelled) return;
      setWorkspaces(boot.workspaces);
      setActiveWorkspaceId(boot.activeWorkspaceId);
      setAppearance(boot.appearance);
      applyAppearanceToDom(boot.appearance);
      setArchive(boot.archive);
      setWorkspaceTags(boot.workspaceTags);
      setActiveCapture(boot.activeCapture);
      setPolishProfiles(boot.polishProfiles);
      setWorkspaceOpenTasks(boot.workspaceOpenTasks);
      setTelemetry(boot.telemetry);
      setCurrentTimeMs(boot.activeCapture?.blocks[0]?.startMs ?? 0);

      void client
        .listUpcomingCalendar(boot.activeWorkspaceId, false)
        .then((snap) => {
          if (!cancelled) {
            setUpcomingCalendar(snap);
          }
        })
        .catch(() => {
          // Non-blocking offline-first startup: never throw intrusive modals
        });

      void client
        .listRetentionPolicies(boot.activeWorkspaceId)
        .then((policies) => {
          if (!cancelled) setRetentionPolicies(policies);
        })
        .catch(() => {});

      void client
        .listLlmProviders()
        .then((snap) => {
          if (!cancelled) setLlmSettings(snap);
        })
        .catch(() => {});
    });

    let unlisten: (() => void) | null = null;
    client.subscribeThemeCss((newCss) => {
      if (cancelled) return;
      setAppearance((prev) => {
        const next = { ...prev, customCss: newCss };
        applyAppearanceToDom(next);
        return next;
      });
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [client]);

  const refreshArchive = useCallback(
    async (
      wsId: string,
      bucket: PrimaryBucket,
      subArea: string,
      tag: string | null,
      query: string,
      preferredCaptureId?: string | null
    ) => {
      if (!wsId) return;
      const [nextArchive, nextWorkspaces, nextTags, nextOpenTasks] =
        await Promise.all([
          client.listGroupedArchive({
            workspaceId: wsId,
            bucket,
            subArea: bucket === "Meetings" ? subArea : null,
            tag,
            searchQuery: query || null,
          }),
          client.listWorkspaces(),
          client.listWorkspaceTags(wsId),
          client.listWorkspaceOpenTasks(wsId),
        ]);
      setArchive(nextArchive);
      setWorkspaces(nextWorkspaces);
      setWorkspaceTags(nextTags);
      setWorkspaceOpenTasks(nextOpenTasks);

      const allVisibleIds = [
        ...nextArchive.pinned.map((c) => c.id),
        ...nextArchive.historyGroups.flatMap((g) =>
          g.captures.map((c) => c.id)
        ),
      ];

      const targetId =
        preferredCaptureId && allVisibleIds.includes(preferredCaptureId)
          ? preferredCaptureId
          : allVisibleIds[0] ?? null;

      if (targetId) {
        const detail = await client.getCaptureDetail(targetId);
        setActiveCapture(detail);
        setTelemetry((prev) => ({ ...prev, activeModel: detail.asrModel }));
      } else {
        setActiveCapture(null);
      }
    },
    [client]
  );

  useEffect(() => {
    if (!isPlaying || !activeCapture) return;
    const timer = window.setInterval(() => {
      setCurrentTimeMs((prev) => {
        if (prev + 1_000 >= activeCapture.durationMs) {
          setIsPlaying(false);
          return 0;
        }
        return prev + 1_000;
      });
    }, 500);
    return () => window.clearInterval(timer);
  }, [isPlaying, activeCapture]);

  async function handleSelectWorkspace(workspaceId: string): Promise<void> {
    setActiveBucket("All");
    setActiveSubArea("All");
    setActiveTag(null);
    setSearchQuery("");
    const [boot, nextPolicies] = await Promise.all([
      client.setActiveWorkspace(workspaceId),
      client.listRetentionPolicies(workspaceId),
    ]);
    setWorkspaces(boot.workspaces);
    setActiveWorkspaceId(boot.activeWorkspaceId);
    setRetentionPolicies(nextPolicies);
    setArchive(boot.archive);
    setWorkspaceTags(boot.workspaceTags);
    setActiveCapture(boot.activeCapture);
    setWorkspaceOpenTasks(boot.workspaceOpenTasks);
    setTelemetry(boot.telemetry);
    setCurrentTimeMs(boot.activeCapture?.blocks[0]?.startMs ?? 0);
    void client
      .listUpcomingCalendar(boot.activeWorkspaceId, false)
      .then((snap) => setUpcomingCalendar(snap))
      .catch(() => {});
  }

  useEffect(() => {
    let cancelled = false;
    if (!activeCapture || activeCapture.mediaStorageKind === "removed") {
      setMediaStreamUrl(null);
      return () => {
        cancelled = true;
      };
    }
    client
      .getMediaStreamUrl(activeCapture.id)
      .then((url) => {
        if (!cancelled) setMediaStreamUrl(url);
      })
      .catch(() => {
        if (!cancelled) setMediaStreamUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [client, activeCapture?.id, activeCapture?.mediaStorageKind]);

  async function handleCreateWorkspace(name: string): Promise<void> {
    const created = await client.createWorkspace(name);
    await handleSelectWorkspace(created.id);
  }

  async function handleUpdateAppearance(
    update: UpdateAppearanceInput
  ): Promise<void> {
    setAppearance((prev) => {
      const optimistic: AppearanceState = {
        ...prev,
        ...(update.theme !== undefined ? { theme: update.theme } : {}),
        ...(update.accent !== undefined ? { accent: update.accent } : {}),
        ...(update.tileOpacity !== undefined
          ? { tileOpacity: update.tileOpacity }
          : {}),
        ...(update.glassBlur !== undefined
          ? { glassBlur: update.glassBlur }
          : {}),
        ...(update.customCss !== undefined
          ? { customCss: update.customCss }
          : {}),
      };
      applyAppearanceToDom(optimistic);
      return optimistic;
    });
    const next = await client.updateAppearance(update);
    setAppearance(next);
    applyAppearanceToDom(next);
  }

  async function handleSelectBucket(bucket: PrimaryBucket): Promise<void> {
    const nextSub = "All";
    setActiveBucket(bucket);
    setActiveSubArea(nextSub);
    await refreshArchive(
      activeWorkspaceId,
      bucket,
      nextSub,
      activeTag,
      searchQuery,
      activeCapture?.id
    );
  }

  async function handleSelectSubArea(subArea: string): Promise<void> {
    setActiveSubArea(subArea);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      subArea,
      activeTag,
      searchQuery,
      activeCapture?.id
    );
  }

  async function handleToggleTagFilter(tag: string): Promise<void> {
    const nextTag = activeTag === tag ? null : tag;
    setActiveTag(nextTag);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      nextTag,
      searchQuery,
      activeCapture?.id
    );
  }

  async function handleSearchChange(q: string): Promise<void> {
    setSearchQuery(q);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      q,
      activeCapture?.id
    );
  }

  async function handleSelectCapture(captureId: string): Promise<void> {
    const detail = await client.getCaptureDetail(captureId);
    setActiveCapture(detail);
    setIsPlaying(false);
    setCurrentTimeMs(detail.blocks[0]?.startMs ?? 0);
    setTelemetry((prev) => ({ ...prev, activeModel: detail.asrModel }));
  }

  const handleRecordQuickCapture = useCallback(async () => {
    if (!activeWorkspaceId) return;
    setIsRecording(true);
    try {
      const created = await client.createQuickUnsortedNote(activeWorkspaceId);
      setActiveBucket("Unsorted");
      setActiveSubArea("All");
      setActiveTag(null);
      await refreshArchive(
        activeWorkspaceId,
        "Unsorted",
        "All",
        null,
        "",
        created.id
      );
      setCurrentTimeMs(0);
    } finally {
      setIsRecording(false);
    }
  }, [activeWorkspaceId, client, refreshArchive]);

  async function handleTogglePin(): Promise<void> {
    if (!activeCapture) return;
    await client.setCapturePinned(activeCapture.id, !activeCapture.pinned);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      activeCapture.id
    );
  }

  async function handleUpdateOrganization(
    area: Area,
    subArea: string | null,
    folder: string | null
  ): Promise<void> {
    if (!activeCapture) return;
    const updated = await client.updateCaptureOrganization(
      activeCapture.id,
      area,
      subArea,
      folder
    );
    setActiveCapture(updated);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      updated.id
    );
  }

  async function handleAttachTag(tag: string): Promise<void> {
    if (!activeCapture) return;
    await client.attachTag(activeCapture.id, tag);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      activeCapture.id
    );
  }

  async function handleDetachTag(tag: string): Promise<void> {
    if (!activeCapture) return;
    await client.detachTag(activeCapture.id, tag);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      activeCapture.id
    );
  }

  async function handleUpdateBlockText(
    blockId: string,
    nextText: string
  ): Promise<void> {
    if (!activeCapture) return;
    setActiveCapture((prev) =>
      prev
        ? {
            ...prev,
            blocks: prev.blocks.map((b) =>
              b.id === blockId ? { ...b, text: nextText } : b
            ),
          }
        : prev
    );
    const updatedBlk = await client.updateTranscriptBlockText(
      blockId,
      nextText
    );
    setActiveCapture((prev) =>
      prev
        ? {
            ...prev,
            blocks: prev.blocks.map((b) =>
              b.id === blockId ? updatedBlk : b
            ),
          }
        : prev
    );
  }

  async function handleSplitBlock(
    blockId: string,
    charOffset: number
  ): Promise<string | null> {
    if (!activeCapture) return null;
    const splitRes = await client.splitTranscriptBlock(blockId, charOffset);
    const reloaded = await client.getCaptureDetail(activeCapture.id);
    setActiveCapture(reloaded);
    return splitRes.second.id;
  }

  async function handleMergeBlocks(
    firstBlockId: string,
    secondBlockId: string
  ): Promise<void> {
    if (!activeCapture) return;
    await client.mergeTranscriptBlocks(firstBlockId, secondBlockId);
    const reloaded = await client.getCaptureDetail(activeCapture.id);
    setActiveCapture(reloaded);
  }

  async function handleRenameSpeaker(
    speakerId: string,
    newName: string
  ): Promise<void> {
    if (!activeCapture) return;
    const updated = await client.renameSpeaker(
      activeCapture.id,
      speakerId,
      newName
    );
    setActiveCapture(updated);
  }

  async function handleMergeSpeakers(
    sourceSpeakerId: string,
    targetSpeakerId: string
  ): Promise<void> {
    if (!activeCapture) return;
    const updated = await client.mergeSpeakers(
      activeCapture.id,
      sourceSpeakerId,
      targetSpeakerId
    );
    setActiveCapture(updated);
  }

  async function handleUpsertEditorNote(
    blockId: string,
    text: string
  ): Promise<void> {
    if (!activeCapture) return;
    const updatedBlk = await client.upsertEditorNote(blockId, text);
    setActiveCapture((prev) =>
      prev
        ? {
            ...prev,
            blocks: prev.blocks.map((b) =>
              b.id === blockId ? updatedBlk : b
            ),
          }
        : prev
    );
  }

  async function handleDeleteEditorNote(blockId: string): Promise<void> {
    if (!activeCapture) return;
    const updatedBlk = await client.deleteEditorNote(blockId);
    setActiveCapture((prev) =>
      prev
        ? {
            ...prev,
            blocks: prev.blocks.map((b) =>
              b.id === blockId ? updatedBlk : b
            ),
          }
        : prev
    );
  }

  async function handleSelectSearchHit(hit: SearchHit): Promise<void> {
    setIsSearchModalOpen(false);
    await handleJumpToCaptureMs(hit.captureId, hit.jumpMs);
  }

  async function handleRunPolish(
    profileId: string,
    providerOverride?: string | null,
    modelOverride?: string | null
  ): Promise<void> {
    if (!activeCapture || isPolishing) return;
    setIsPolishing(true);
    setPolishError(null);
    try {
      const res = await client.runPolishProfile({
        captureId: activeCapture.id,
        profileId,
        providerOverride: providerOverride ?? null,
        modelOverride: modelOverride ?? null,
      });
      const [reloaded, nextOpenTasks] = await Promise.all([
        client.getCaptureDetail(activeCapture.id),
        activeWorkspaceId
          ? client.listWorkspaceOpenTasks(activeWorkspaceId)
          : Promise.resolve([]),
      ]);
      setActiveCapture(reloaded);
      setWorkspaceOpenTasks(nextOpenTasks);
      setTelemetry((prev) => ({
        ...prev,
        sessionPolishTokens: Math.max(
          prev.sessionPolishTokens + res.output.tokensUsed,
          res.sessionPolishTokens
        ),
      }));
    } catch (err) {
      setPolishError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsPolishing(false);
    }
  }

  async function handleSaveProviderApiKey(
    providerId: string,
    apiKey: string
  ): Promise<void> {
    await client.setLlmProviderApiKey(providerId, apiKey);
    const snap = await client.listLlmProviders();
    setLlmSettings(snap);
    setPolishError(null);
  }

  async function handleClearProviderApiKey(providerId: string): Promise<void> {
    await client.clearLlmProviderApiKey(providerId);
    const snap = await client.listLlmProviders();
    setLlmSettings(snap);
  }

  async function handleConfigureLlmProvider(
    input: ConfigureLlmProviderInput
  ): Promise<void> {
    await client.configureLlmProvider(input);
    const snap = await client.listLlmProviders();
    setLlmSettings(snap);
  }

  async function handleCreatePolishProfile(
    input: CreatePolishProfileInput
  ): Promise<void> {
    await client.createPolishProfile(input);
    const next = await client.listPolishProfiles(activeWorkspaceId || null);
    setPolishProfiles(next);
  }

  async function handleUpdatePolishProfile(
    input: UpdatePolishProfileInput
  ): Promise<void> {
    await client.updatePolishProfile(input);
    const next = await client.listPolishProfiles(activeWorkspaceId || null);
    setPolishProfiles(next);
  }

  async function handleDeletePolishProfile(profileId: string): Promise<void> {
    await client.deletePolishProfile(profileId);
    const next = await client.listPolishProfiles(activeWorkspaceId || null);
    setPolishProfiles(next);
  }

  async function handleToggleTask(taskId: string, done: boolean): Promise<void> {
    await client.toggleTask(taskId, done);
    if (activeCapture) {
      const reloaded = await client.getCaptureDetail(activeCapture.id);
      setActiveCapture(reloaded);
    }
    if (activeWorkspaceId) {
      const nextOpen = await client.listWorkspaceOpenTasks(activeWorkspaceId);
      setWorkspaceOpenTasks(nextOpen);
    }
  }

  async function handleJumpToCaptureMs(
    captureId: string,
    targetMs: number
  ): Promise<void> {
    const detail = await client.getCaptureDetail(captureId);
    setActiveCapture(detail);
    setCurrentTimeMs(targetMs);
    setIsPlaying(false);
    setTelemetry((prev) => ({ ...prev, activeModel: detail.asrModel }));
  }

  async function handleRefreshCalendar(forceRefresh = true): Promise<void> {
    if (!activeWorkspaceId) return;
    setIsCalendarRefreshing(true);
    try {
      const snap = await client.listUpcomingCalendar(
        activeWorkspaceId,
        forceRefresh
      );
      setUpcomingCalendar(snap);
    } catch {
      setUpcomingCalendar((prev) => ({
        ...prev,
        syncState: "offlineCached",
        statusNotice:
          prev.events.length > 0
            ? "Offline · showing cached schedule"
            : "Calendar unreachable · working offline",
      }));
    } finally {
      setIsCalendarRefreshing(false);
    }
  }

  async function handleSaveMatonKey(apiKey: string): Promise<void> {
    if (!activeWorkspaceId) return;
    await client.setMatonApiKey(apiKey);
    await client.upsertCalendarSource({
      workspaceId: activeWorkspaceId,
      provider: "maton_google",
      enabled: true,
    });
    await handleRefreshCalendar(true);
  }

  async function handleClearMatonKey(): Promise<void> {
    if (!activeWorkspaceId) return;
    await client.clearMatonApiKey();
    await handleRefreshCalendar(true);
  }

  async function handleAddIcsSource(
    provider: "ics_file" | "ics_url",
    endpointOrPath: string
  ): Promise<void> {
    if (!activeWorkspaceId) return;
    await client.upsertCalendarSource({
      workspaceId: activeWorkspaceId,
      provider,
      endpointOrPath,
      enabled: true,
    });
    await handleRefreshCalendar(true);
  }

  async function handleRemoveCalendarSource(sourceId: string): Promise<void> {
    if (!activeWorkspaceId) return;
    await client.removeCalendarSource(sourceId);
    await handleRefreshCalendar(false);
  }

  async function handleSelectCalendarEvent(
    event: UpcomingCalendarEvent
  ): Promise<void> {
    if (!activeWorkspaceId) return;
    const created = await client.prepareCaptureFromEvent(
      activeWorkspaceId,
      event.id,
      event.suggestedSubArea
    );
    setActiveBucket("Meetings");
    setActiveSubArea("All");
    setActiveTag(null);
    setSearchQuery("");
    setIsPlaying(false);
    await refreshArchive(
      activeWorkspaceId,
      "Meetings",
      "All",
      null,
      "",
      created.id
    );
    setCurrentTimeMs(0);
  }

  async function handleSubmitMediaImport(
    request: IngestMediaRequest
  ): Promise<void> {
    const res = await client.ingestMediaFile(request);
    const targetBucket: PrimaryBucket =
      activeBucket === "All" ? "All" : res.capture.area;
    const targetSub =
      targetBucket === "Meetings" ? res.capture.subArea ?? "All" : "All";
    setActiveBucket(targetBucket);
    setActiveSubArea(targetSub);
    setActiveTag(null);
    setSearchQuery("");
    await refreshArchive(
      activeWorkspaceId,
      targetBucket,
      targetSub,
      null,
      "",
      res.capture.id
    );
    setCurrentTimeMs(0);
    setIsPlaying(false);
  }

  async function handleUpdateRetentionPolicy(
    area: Area,
    retainDays: number | null,
    enabled: boolean
  ): Promise<void> {
    if (!activeWorkspaceId) return;
    await client.updateRetentionPolicy(
      activeWorkspaceId,
      area,
      retainDays,
      enabled
    );
    const updated = await client.listRetentionPolicies(activeWorkspaceId);
    setRetentionPolicies(updated);
  }

  async function handleRunRetentionSweep(): Promise<RetentionSweepReport> {
    const report = await client.runRetentionSweep(activeWorkspaceId);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      activeCapture?.id
    );
    return report;
  }

  async function handleManualCleanup(mode: ManualCleanupMode): Promise<void> {
    if (!activeCapture) return;
    setIsPlaying(false);
    const outcome = await client.manualCleanupCapture(activeCapture.id, mode);
    await refreshArchive(
      activeWorkspaceId,
      activeBucket,
      activeSubArea,
      activeTag,
      searchQuery,
      outcome.capture?.id ?? null
    );
  }

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent): void {
      const target = e.target as HTMLElement | null;
      const isEditable =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setIsSearchModalOpen((prev) => !prev);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        void handleRecordQuickCapture();
        return;
      }
      if (!isEditable && e.code === "Space") {
        e.preventDefault();
        setIsPlaying((prev) => !prev);
      }
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleRecordQuickCapture]);

  const engineState: CompanionEngineState = isRecording
    ? "recording"
    : isPolishing
      ? "polishing"
      : "idle";

  const pendingCards =
    pendingMemoryCardsOverride ?? telemetry.pendingMemoryCards;

  const activeWorkspace =
    workspaces.find((w) => w.id === activeWorkspaceId) ?? null;

  return (
    <div className="vh-shell">
      <div className="vh-scroll-stage">
        <div className="vh-workbench">
          <LeftArchivePane
            workspaces={workspaces}
            activeWorkspaceId={activeWorkspaceId}
            onSelectWorkspace={(wsId) => void handleSelectWorkspace(wsId)}
            onCreateWorkspace={(name) => void handleCreateWorkspace(name)}
            appearance={appearance}
            onUpdateAppearance={(upd) => void handleUpdateAppearance(upd)}
            retentionPolicies={retentionPolicies}
            onUpdateRetentionPolicy={handleUpdateRetentionPolicy}
            onRunRetentionSweep={handleRunRetentionSweep}
            engineState={engineState}
            pendingMemoryCards={pendingCards}
            onImportClick={() => setShowImportModal(true)}
            onRecordClick={() => void handleRecordQuickCapture()}
            searchQuery={searchQuery}
            onSearchChange={(q) => void handleSearchChange(q)}
            searchInputRef={searchInputRef}
            activeBucket={activeBucket}
            onSelectBucket={(b) => void handleSelectBucket(b)}
            activeSubArea={activeSubArea}
            onSelectSubArea={(s) => void handleSelectSubArea(s)}
            workspaceTags={workspaceTags}
            activeTag={activeTag}
            onToggleTagFilter={(t) => void handleToggleTagFilter(t)}
            archive={archive}
            selectedCaptureId={activeCapture?.id ?? null}
            onSelectCapture={(id) => void handleSelectCapture(id)}
            onOpenSearchModal={() => setIsSearchModalOpen(true)}
            onOpenExport={() => setIsExportModalOpen(true)}
          />

          <CenterCapturePane
            capture={activeCapture}
            mediaStreamUrl={mediaStreamUrl}
            currentTimeMs={currentTimeMs}
            isPlaying={isPlaying}
            isPolishing={isPolishing}
            polishProfiles={polishProfiles}
            onTogglePlay={() => setIsPlaying((prev) => !prev)}
            onSeekMs={(ms) => setCurrentTimeMs(ms)}
            onTogglePin={() => void handleTogglePin()}
            onUpdateOrganization={(area, sub, folder) =>
              void handleUpdateOrganization(area, sub, folder)
            }
            onAttachTag={(tag) => void handleAttachTag(tag)}
            onDetachTag={(tag) => void handleDetachTag(tag)}
            onUpdateBlockText={(blkId, txt) =>
              void handleUpdateBlockText(blkId, txt)
            }
            onSplitBlock={(blkId, offset) => handleSplitBlock(blkId, offset)}
            onMergeBlocks={(firstId, secondId) =>
              handleMergeBlocks(firstId, secondId)
            }
            onRenameSpeaker={(spkId, name) => handleRenameSpeaker(spkId, name)}
            onMergeSpeakers={(srcId, tgtId) =>
              handleMergeSpeakers(srcId, tgtId)
            }
            onUpsertEditorNote={(blkId, txt) =>
              handleUpsertEditorNote(blkId, txt)
            }
            onDeleteEditorNote={(blkId) => handleDeleteEditorNote(blkId)}
            onRunPolish={(profId, provOverride, modOverride) =>
              void handleRunPolish(profId, provOverride, modOverride)
            }
            llmSettings={llmSettings}
            polishError={polishError}
            onDismissPolishError={() => setPolishError(null)}
            onOpenPolishModal={(tab) => setPolishModalTab(tab)}
            onManualCleanup={(mode) => void handleManualCleanup(mode)}
            onOpenEngine={() => setIsEngineModalOpen(true)}
          />

          <RightHorizonPane
            upcomingCalendar={upcomingCalendar}
            isCalendarRefreshing={isCalendarRefreshing}
            onRefreshCalendar={() => void handleRefreshCalendar(true)}
            onSaveMatonKey={(key) => handleSaveMatonKey(key)}
            onClearMatonKey={() => handleClearMatonKey()}
            onAddIcsSource={(prov, target) => handleAddIcsSource(prov, target)}
            onRemoveCalendarSource={(srcId) =>
              handleRemoveCalendarSource(srcId)
            }
            onSelectCalendarEvent={(ev) => handleSelectCalendarEvent(ev)}
            activeCapture={activeCapture}
            workspaceOpenTasks={workspaceOpenTasks}
            onToggleTask={(tid, done) => void handleToggleTask(tid, done)}
            onSeekCurrentCaptureMs={(ms) => setCurrentTimeMs(ms)}
            onJumpToCaptureMs={(cid, ms) => void handleJumpToCaptureMs(cid, ms)}
          />
        </div>
      </div>

      {showImportModal && activeWorkspaceId && (
        <ImportMediaModal
          workspaceId={activeWorkspaceId}
          onProbeFile={(p) => client.probeMediaFile(p)}
          onSubmitImport={handleSubmitMediaImport}
          onClose={() => setShowImportModal(false)}
        />
      )}

      <TelemetryStatusBar
        telemetry={telemetry}
        onOpenEngine={() => setIsEngineModalOpen(true)}
      />

      <TranscriptionEngineModal
        isOpen={isEngineModalOpen}
        workspaceId={activeWorkspaceId}
        workspaceName={activeWorkspace?.name ?? "Workspace"}
        activeCapture={activeCapture}
        client={client}
        onClose={() => setIsEngineModalOpen(false)}
        onTranscriptionCompleted={(updatedCap, updatedTelem) => {
          setActiveCapture(updatedCap);
          setTelemetry(updatedTelem);
        }}
      />

      <SearchModal
        isOpen={isSearchModalOpen}
        workspaceId={activeWorkspaceId}
        workspaceName={activeWorkspace?.name ?? "Workspace"}
        client={client}
        onClose={() => setIsSearchModalOpen(false)}
        onSelectHit={(hit) => void handleSelectSearchHit(hit)}
      />

      <ExportModal
        isOpen={isExportModalOpen}
        activeCapture={activeCapture}
        activeWorkspace={activeWorkspace}
        client={client}
        onClose={() => setIsExportModalOpen(false)}
      />

      <PolishProvidersModal
        isOpen={polishModalTab !== null}
        initialTab={polishModalTab ?? "providers"}
        workspaceId={activeWorkspaceId}
        llmSettings={llmSettings}
        polishProfiles={polishProfiles}
        onClose={() => setPolishModalTab(null)}
        onSaveApiKey={handleSaveProviderApiKey}
        onClearApiKey={handleClearProviderApiKey}
        onConfigureProvider={handleConfigureLlmProvider}
        onCreateProfile={handleCreatePolishProfile}
        onUpdateProfile={handleUpdatePolishProfile}
        onDeleteProfile={handleDeletePolishProfile}
      />
    </div>
  );
}
