import {
  LINK_IN_PLACE_THRESHOLD_BYTES,
  type AppearanceState,
  type Area,
  type AreaRetentionPolicy,
  type CaptureDetail,
  type CaptureFilter,
  type CaptureKind,
  type CaptureSummary,
  type DateGroup,
  type GroupedArchiveView,
  type IngestMediaRequest,
  type IngestMediaResult,
  type ManualCleanupMode,
  type ManualCleanupOutcome,
  type MediaProbeResult,
  type MediaStorageKind,
  type MediaType,
  type PolishOutputSummary,
  type PolishProfileSummary,
  type ProbedAudioTrack,
  type RetentionSweepReport,
  type TaskItem,
  type TranscriptBlock,
  type UpdateAppearanceInput,
  type WorkbenchBootstrap,
  type WorkspaceSummary,
} from "../types";

export interface VhIpcClient {
  bootstrapWorkbench(): Promise<WorkbenchBootstrap>;
  listWorkspaces(): Promise<WorkspaceSummary[]>;
  createWorkspace(name: string): Promise<WorkspaceSummary>;
  setActiveWorkspace(workspaceId: string): Promise<WorkbenchBootstrap>;
  listGroupedArchive(filter: CaptureFilter): Promise<GroupedArchiveView>;
  getCaptureDetail(captureId: string): Promise<CaptureDetail>;
  createQuickUnsortedNote(workspaceId: string, title?: string): Promise<CaptureDetail>;
  updateCaptureOrganization(
    captureId: string,
    area: Area,
    subArea: string | null,
    folder: string | null
  ): Promise<CaptureDetail>;
  setCapturePinned(captureId: string, pinned: boolean): Promise<boolean>;
  attachTag(captureId: string, tag: string): Promise<string[]>;
  detachTag(captureId: string, tag: string): Promise<string[]>;
  listWorkspaceTags(workspaceId: string): Promise<string[]>;
  updateTranscriptBlockText(blockId: string, text: string): Promise<TranscriptBlock>;
  runStarterPolish(captureId: string, profileId: string): Promise<PolishOutputSummary>;
  toggleTask(taskId: string, done: boolean): Promise<TaskItem>;
  listWorkspaceOpenTasks(workspaceId: string): Promise<TaskItem[]>;
  getAppearance(): Promise<AppearanceState>;
  updateAppearance(input: UpdateAppearanceInput): Promise<AppearanceState>;
  subscribeThemeCss(onCssChanged: (newCss: string) => void): Promise<() => void>;
  getMediaStreamUrl(captureId: string): Promise<string | null>;
  probeMediaFile(path: string): Promise<MediaProbeResult>;
  ingestMediaFile(request: IngestMediaRequest): Promise<IngestMediaResult>;
  listRetentionPolicies(workspaceId: string): Promise<AreaRetentionPolicy[]>;
  updateRetentionPolicy(
    workspaceId: string,
    area: Area,
    retainDays: number | null,
    enabled: boolean
  ): Promise<AreaRetentionPolicy>;
  runRetentionSweep(workspaceId: string): Promise<RetentionSweepReport>;
  manualCleanupCapture(
    captureId: string,
    mode: ManualCleanupMode
  ): Promise<ManualCleanupOutcome>;
}

function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

export function formatDurationMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function formatRecordedLabel(isoString: string, dateGroup: DateGroup): string {
  const d = new Date(isoString);
  if (Number.isNaN(d.getTime())) {
    return dateGroup;
  }
  const hh = String(d.getUTCHours()).padStart(2, "0");
  const mm = String(d.getUTCMinutes()).padStart(2, "0");
  if (dateGroup === "Today" || dateGroup === "Yesterday") {
    return `${dateGroup}, ${hh}:${mm}`;
  }
  const monthNames = [
    "Jan",
    "Feb",
    "Mar",
    "Apr",
    "May",
    "Jun",
    "Jul",
    "Aug",
    "Sep",
    "Oct",
    "Nov",
    "Dec",
  ];
  return `${monthNames[d.getUTCMonth()]} ${d.getUTCDate()}, ${hh}:${mm}`;
}

export function formatBytesLabel(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  }
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  if (bytes >= 1024) {
    return `${Math.round(bytes / 1024)} KB`;
  }
  return `${bytes} B`;
}

// ============================================================================
// Tauri Desktop Runtime IPC Adapter
// ============================================================================

function createTauriIpcClient(): VhIpcClient {
  async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }

  return {
    bootstrapWorkbench: () => call<WorkbenchBootstrap>("bootstrap_workbench"),
    listWorkspaces: () => call<WorkspaceSummary[]>("list_workspaces"),
    createWorkspace: (name) => call<WorkspaceSummary>("create_workspace", { name }),
    setActiveWorkspace: (workspaceId) =>
      call<WorkbenchBootstrap>("set_active_workspace", { workspaceId }),
    listGroupedArchive: (filter) =>
      call<GroupedArchiveView>("list_grouped_archive", {
        filter: {
          ...filter,
          pinnedOnly: filter.pinnedOnly ?? false,
        },
      }),
    getCaptureDetail: (captureId) =>
      call<CaptureDetail>("get_capture_detail", { captureId }),
    createQuickUnsortedNote: (workspaceId, title) =>
      call<CaptureDetail>("create_capture", {
        input: {
          workspaceId,
          title: title ?? "Quick Voice Note",
          captureKind: "Capture-Single",
          area: "Unsorted",
          subArea: null,
          folder: null,
          pinned: false,
          mediaType: "audio",
          mediaStorageKind: "managed",
          mediaPath: null,
          sourceLabel: "Default Mic · 48 kHz (.opus)",
          asrModel: "parakeet-ultra · Q8_0 (CPU)",
          durationMs: 72_000,
          waveformPeaks20hz: [22, 46, 68, 74, 53, 41, 63, 77, 59, 38, 49, 65],
          tags: ["quick-note"],
          speakers: [],
          blocks: [
            {
              startMs: 0,
              endMs: 72_000,
              speakerSlotId: null,
              text: "Captured into Unsorted inbox for later filing without interrupting focus.",
            },
          ],
          suggestedDestination: {
            area: "Journal",
            subArea: null,
            rule: "Single microphone -> Journal",
          },
          recordedAt: null,
        },
      }),
    updateCaptureOrganization: (captureId, area, subArea, folder) =>
      call<CaptureDetail>("update_capture_organization", {
        captureId,
        area,
        subArea,
        folder,
      }),
    setCapturePinned: (captureId, pinned) =>
      call<boolean>("set_capture_pinned", { captureId, pinned }),
    attachTag: (captureId, tag) => call<string[]>("attach_tag", { captureId, tag }),
    detachTag: (captureId, tag) => call<string[]>("detach_tag", { captureId, tag }),
    listWorkspaceTags: (workspaceId) =>
      call<string[]>("list_workspace_tags", { workspaceId }),
    updateTranscriptBlockText: (blockId, text) =>
      call<TranscriptBlock>("update_transcript_block_text", { blockId, text }),
    runStarterPolish: (captureId, profileId) =>
      call<PolishOutputSummary>("run_starter_polish", { captureId, profileId }),
    toggleTask: (taskId, done) => call<TaskItem>("toggle_task", { taskId, done }),
    listWorkspaceOpenTasks: (workspaceId) =>
      call<TaskItem[]>("list_workspace_open_tasks", { workspaceId }),
    getAppearance: () => call<AppearanceState>("get_appearance"),
    updateAppearance: (input) => call<AppearanceState>("update_appearance", { input }),
    subscribeThemeCss: async (onCssChanged) => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<string>("vh://theme-css-updated", (ev) => {
        onCssChanged(ev.payload);
      });
      return () => {
        unlisten();
      };
    },
    getMediaStreamUrl: (captureId) =>
      call<string>("get_media_stream_url", { captureId }),
    probeMediaFile: (path) => call<MediaProbeResult>("probe_media_file", { path }),
    ingestMediaFile: (request) =>
      call<IngestMediaResult>("ingest_media_file", { request }),
    listRetentionPolicies: (workspaceId) =>
      call<AreaRetentionPolicy[]>("list_retention_policies", { workspaceId }),
    updateRetentionPolicy: (workspaceId, area, retainDays, enabled) =>
      call<AreaRetentionPolicy>("update_retention_policy", {
        workspaceId,
        area,
        retainDays,
        enabled,
      }),
    runRetentionSweep: (workspaceId) =>
      call<RetentionSweepReport>("run_retention_sweep", { workspaceId }),
    manualCleanupCapture: (captureId, mode) =>
      call<ManualCleanupOutcome>("manual_cleanup_capture", { captureId, mode }),
  };
}

// ============================================================================
// Stateful In-Memory Adapter (for Vitest Seam 4 & Standalone Vite Preview)
// ============================================================================

export interface MockMediaFixtureConfig {
  fileSizeBytes?: number;
  durationMs?: number;
  audioTracks?: ProbedAudioTrack[];
}

export interface InMemoryVhStore extends VhIpcClient {
  reset(): void;
  simulateExternalThemeCssWrite(newCss: string): void;
  registerMockMediaFixture(path: string, config: MockMediaFixtureConfig): void;
}

const DEFAULT_CUSTOM_CSS = `/* Voice Harness User CSS Canvas (~/.config/voice-harness/theme.css) */
:root {
  --tile-opacity: 0.76;
  --glass-blur: 16px;
}
`;

function normalizeTag(raw: string): string | null {
  const cleaned = raw.trim().replace(/^#+/, "").trim().toLowerCase();
  return cleaned.length > 0 ? cleaned : null;
}

function defaultPoliciesForWorkspace(workspaceId: string): AreaRetentionPolicy[] {
  const ts = "2026-12-15T10:00:00Z";
  return [
    { workspaceId, area: "Meetings", retainDays: 90, enabled: true, updatedAt: ts },
    { workspaceId, area: "Conversations", retainDays: 60, enabled: true, updatedAt: ts },
    { workspaceId, area: "Recordings", retainDays: 30, enabled: true, updatedAt: ts },
    { workspaceId, area: "Journal", retainDays: null, enabled: true, updatedAt: ts },
  ];
}

export function createInMemoryIpcClient(): InMemoryVhStore {
  let workspaces: WorkspaceSummary[] = [];
  let activeWorkspaceId = "ws-engineering";
  let captures: CaptureDetail[] = [];
  let polishProfiles: PolishProfileSummary[] = [];
  let retentionByWorkspace = new Map<string, AreaRetentionPolicy[]>();
  const mockMediaFixtures = new Map<string, MockMediaFixtureConfig>();
  const mockSessionToken = "a1b2c3d4".repeat(8);
  let appearance: AppearanceState = {
    theme: "carbon",
    accent: "copper",
    tileOpacity: 0.76,
    glassBlur: 16,
    customCss: DEFAULT_CUSTOM_CSS,
    themeCssPath: "~/.config/voice-harness/theme.css",
  };
  const cssListeners = new Set<(css: string) => void>();
  let idSeq = 100;

  function nextId(prefix: string): string {
    idSeq += 1;
    return `${prefix}-${idSeq}`;
  }

  function recomputeWorkspaceCounts(): void {
    workspaces = workspaces.map((w) => {
      const wsCaps = captures.filter((c) => c.workspaceId === w.id);
      return {
        ...w,
        captureCount: wsCaps.length,
        unsortedCount: wsCaps.filter((c) => c.area === "Unsorted").length,
      };
    });
  }

  function toSummary(c: CaptureDetail): CaptureSummary {
    return {
      id: c.id,
      workspaceId: c.workspaceId,
      title: c.title,
      captureKind: c.captureKind,
      area: c.area,
      subArea: c.subArea,
      folder: c.folder,
      pinned: c.pinned,
      mediaType: c.mediaType,
      mediaStorageKind: c.mediaStorageKind,
      durationMs: c.durationMs,
      tags: [...c.tags],
      recordedAt: c.recordedAt,
      dateGroup: c.dateGroup,
    };
  }

  function filterCaptures(filter: CaptureFilter): CaptureSummary[] {
    const bucket = filter.bucket && filter.bucket.trim() ? filter.bucket.trim() : "All";
    const subArea =
      filter.subArea && filter.subArea.trim() && filter.subArea !== "All"
        ? filter.subArea.trim()
        : null;
    const folder = filter.folder && filter.folder.trim() ? filter.folder.trim() : null;
    const tag = filter.tag ? normalizeTag(filter.tag) : null;
    const q = filter.searchQuery ? filter.searchQuery.trim().toLowerCase() : "";

    return captures
      .filter((c) => {
        if (c.workspaceId !== filter.workspaceId) return false;
        if (filter.pinnedOnly && !c.pinned) return false;
        if (folder && c.folder !== folder) return false;
        if (bucket !== "All" && c.area !== bucket) return false;
        if (subArea && c.subArea !== subArea) return false;
        if (tag && !c.tags.includes(tag)) return false;
        if (q) {
          const hitTitle = c.title.toLowerCase().includes(q);
          const hitTag = c.tags.some((t) => t.toLowerCase().includes(q.replace(/^#/, "")));
          const hitBlock = c.blocks.some((b) => b.text.toLowerCase().includes(q));
          const hitSpeaker = c.speakers.some((s) => s.name.toLowerCase().includes(q));
          const hitPolish = c.polishOutputs.some(
            (p) =>
              p.summary.toLowerCase().includes(q) ||
              p.contentMd.toLowerCase().includes(q)
          );
          if (!hitTitle && !hitTag && !hitBlock && !hitSpeaker && !hitPolish) {
            return false;
          }
        }
        return true;
      })
      .map(toSummary);
  }

  function buildGroupedArchive(filter: CaptureFilter): GroupedArchiveView {
    const filtered = filterCaptures(filter);
    const pinned = filtered.filter((c) => c.pinned);
    const unpinned = filtered.filter((c) => !c.pinned);

    const dateOrder: DateGroup[] = ["Today", "Yesterday", "This Week", "Older"];
    const historyGroups = dateOrder
      .map((group) => ({
        group,
        captures: unpinned.filter((c) => c.dateGroup === group),
      }))
      .filter((g) => g.captures.length > 0);

    const folderSource =
      (!filter.bucket || filter.bucket === "All") &&
      !filter.folder &&
      !(filter.searchQuery && filter.searchQuery.trim())
        ? filterCaptures({
            workspaceId: filter.workspaceId,
            bucket: "All",
            tag: filter.tag ?? null,
          })
        : filtered;

    const folderMap = new Map<string, CaptureSummary[]>();
    for (const item of folderSource) {
      if (item.folder) {
        const arr = folderMap.get(item.folder) ?? [];
        arr.push(item);
        folderMap.set(item.folder, arr);
      }
    }
    const folders = Array.from(folderMap.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([name, items]) => ({ name, captures: items }));

    return { pinned, folders, historyGroups };
  }

  function getOpenTasksForWorkspace(workspaceId: string): TaskItem[] {
    return captures
      .filter((c) => c.workspaceId === workspaceId)
      .flatMap((c) =>
        c.tasks
          .filter((t) => !t.done)
          .map((t) => ({ ...t, captureTitle: c.title }))
      );
  }

  function getWorkspaceTagList(workspaceId: string): string[] {
    const set = new Set<string>();
    for (const c of captures) {
      if (c.workspaceId === workspaceId) {
        for (const t of c.tags) set.add(t);
      }
    }
    return Array.from(set).sort();
  }

  function reset(): void {
    idSeq = 100;
    activeWorkspaceId = "ws-engineering";
    appearance = {
      theme: "carbon",
      accent: "copper",
      tileOpacity: 0.76,
      glassBlur: 16,
      customCss: DEFAULT_CUSTOM_CSS,
      themeCssPath: "~/.config/voice-harness/theme.css",
    };

    polishProfiles = [
      {
        id: "prof-meeting-distill",
        name: "Meeting Distill & Tasks",
        description: "Structured decisions, concise summary, and timestamp-linked tasks",
        modelFitTier: "small_friendly",
        defaultProvider: "openai_compat",
        defaultModel: "deepseek-chat",
        isBuiltin: true,
      },
      {
        id: "prof-clean-monologue",
        name: "Clean Monologue",
        description: "Readable prose paragraphs preserving spoken intent and nuance",
        modelFitTier: "small_friendly",
        defaultProvider: "openai_compat",
        defaultModel: "qwen3-8b",
        isBuiltin: true,
      },
      {
        id: "prof-adr-draft",
        name: "Technical ADR / Spec Draft",
        description: "Context, considered options, and architectural decision record",
        modelFitTier: "deep_reasoning",
        defaultProvider: "anthropic",
        defaultModel: "claude-sonnet-4-5",
        isBuiltin: true,
      },
      {
        id: "prof-journal-reflection",
        name: "Journal Reflection",
        description: "Calm synthesis of recurring themes and open questions",
        modelFitTier: "small_friendly",
        defaultProvider: "openai_compat",
        defaultModel: "gemini-2.5-flash",
        isBuiltin: true,
      },
    ];

    workspaces = [
      {
        id: "ws-engineering",
        name: "Engineering",
        captureCount: 6,
        unsortedCount: 1,
        createdAt: "2026-12-15T10:00:00Z",
      },
      {
        id: "ws-studio",
        name: "Personal Studio",
        captureCount: 1,
        unsortedCount: 0,
        createdAt: "2026-12-15T10:05:00Z",
      },
    ];
    retentionByWorkspace = new Map([
      ["ws-engineering", defaultPoliciesForWorkspace("ws-engineering")],
      ["ws-studio", defaultPoliciesForWorkspace("ws-studio")],
    ]);
    mockMediaFixtures.clear();

    captures = [
      {
        id: "cap-pipewire-sync",
        workspaceId: "ws-engineering",
        title: "PipeWire Audio Routing and Wayland Scrubbing Sync",
        captureKind: "Capture-Meeting",
        area: "Meetings",
        subArea: "Work",
        folder: "E1 Architecture",
        pinned: true,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Brave Meet + Shure MV7 (Dual-track .opus)",
        asrModel: "cohere-transcribe-2.0 · Q8_0 (CPU)",
        durationMs: 1_120_000,
        waveformPeaks20hz: [
          24, 42, 68, 55, 31, 62, 84, 79, 48, 36, 71, 88, 92, 64, 40, 29, 58, 76, 81, 53,
          45, 67, 73, 38, 22, 60, 85, 90, 74, 52, 41, 63, 77, 69, 34, 49, 82, 95, 78, 56,
        ],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["e1-spec", "pipewire", "wayland"],
        recordedAt: "2026-12-15T15:00:00Z",
        dateGroup: "Today",
        speakers: [
          {
            id: "spk-you",
            slotId: "spk-you",
            name: "You (Mic)",
            isSelf: true,
            colorVar: "--spk-1",
            talkMs: 425_600,
            sharePct: 38,
          },
          {
            id: "spk-lea",
            slotId: "spk-lea",
            name: "Lea Weber",
            isSelf: false,
            colorVar: "--spk-2",
            talkMs: 492_800,
            sharePct: 44,
          },
          {
            id: "spk-marc",
            slotId: "spk-marc",
            name: "Marc Koenig",
            isSelf: false,
            colorVar: "--spk-3",
            talkMs: 201_600,
            sharePct: 18,
          },
        ],
        timelineSegments: [
          { speakerId: "spk-you", startMs: 12_000, endMs: 94_000, startPct: 1, widthPct: 16 },
          { speakerId: "spk-lea", startMs: 94_000, endMs: 265_000, startPct: 8, widthPct: 24 },
          { speakerId: "spk-you", startMs: 265_000, endMs: 418_000, startPct: 24, widthPct: 18 },
          { speakerId: "spk-marc", startMs: 418_000, endMs: 710_000, startPct: 37, widthPct: 20 },
          { speakerId: "spk-lea", startMs: 710_000, endMs: 1_120_000, startPct: 63, widthPct: 22 },
        ],
        blocks: [
          {
            id: "blk-1",
            captureId: "cap-pipewire-sync",
            seq: 0,
            startMs: 12_000,
            endMs: 94_000,
            speakerId: "spk-you",
            text: "Let us lock the two open audio and media decisions for E1: how we tap individual apps like Discord or a browser tab under PipeWire without hijacking the desktop default audio sink.",
            editorNote: null,
          },
          {
            id: "blk-2",
            captureId: "cap-pipewire-sync",
            seq: 1,
            startMs: 94_000,
            endMs: 265_000,
            speakerId: "spk-lea",
            text: "We spawn a private support.null-audio-sink per session as Stream/Input/Audio and attach passive link-factory tees to the selected app output ports so desktop listening stays untouched while recording 48 kHz Opus.",
            editorNote: null,
          },
          {
            id: "blk-3",
            captureId: "cap-pipewire-sync",
            seq: 2,
            startMs: 418_000,
            endMs: 710_000,
            speakerId: "spk-marc",
            text: "For media scrubbing on Wayland WebKitGTK we bypass protocol-asset in favor of a token-authenticated 127.0.0.1 HTTP 206 Partial Content server paired with the DMA-BUF SHM safeguard.",
            editorNote: null,
          },
        ],
        polishOutputs: [
          {
            id: "po-seed-1",
            captureId: "cap-pipewire-sync",
            profileId: "prof-meeting-distill",
            profileName: "Meeting Distill & Tasks",
            versionNum: 1,
            provider: "anthropic",
            model: "claude-sonnet-4-5",
            tokensUsed: 3420,
            summary:
              "Locked three E1 architecture decisions: private passive PipeWire null-audio-sink routing into 48 kHz Opus, token-authenticated 127.0.0.1 HTTP 206 range streaming on Wayland WebKitGTK, and CPU-first post-recording diarization.",
            contentMd:
              "- Flatpak-safe Source Rules resolve portal.app_id -> application.id -> binary.\n- Pre-computed 20 Hz waveform peaks render long sessions immediately.\n- Transcript stays untouched while Polish Profiles append sibling outputs.",
            createdAt: "2026-12-15T15:30:00Z",
          },
        ],
        tasks: [
          {
            id: "tsk-1",
            workspaceId: "ws-engineering",
            captureId: "cap-pipewire-sync",
            captureTitle: "PipeWire Audio Routing and Wayland Scrubbing Sync",
            sourceMs: 94_000,
            text: "Encapsulate private PipeWire null-audio-sink behind AudioCaptureSource trait",
            owner: "Lea",
            done: false,
          },
          {
            id: "tsk-2",
            workspaceId: "ws-engineering",
            captureId: "cap-pipewire-sync",
            captureTitle: "PipeWire Audio Routing and Wayland Scrubbing Sync",
            sourceMs: 418_000,
            text: "Verify 127.0.0.1 HTTP 206 byte-range media seeking on Wayland WebKitGTK",
            owner: "Marc",
            done: true,
          },
        ],
      },
      {
        id: "cap-journal-single",
        workspaceId: "ws-engineering",
        title: "Why the Spoken Transcript Is Never Overwritten",
        captureKind: "Capture-Single",
        area: "Journal",
        subArea: null,
        folder: "Design Principles",
        pinned: true,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Shure MV7 · Mono 48 kHz (.opus)",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: 405_000,
        waveformPeaks20hz: [
          18, 32, 54, 61, 49, 44, 63, 70, 52, 28, 35, 58, 67, 73, 60, 41, 25, 48, 64, 69,
        ],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["journal", "polish-profiles"],
        recordedAt: "2026-12-14T21:15:00Z",
        dateGroup: "Yesterday",
        speakers: [],
        timelineSegments: [],
        blocks: [
          {
            id: "blk-s1",
            captureId: "cap-journal-single",
            seq: 0,
            startMs: 0,
            endMs: 112_000,
            speakerId: null,
            text: "In ephemeral push-to-talk tools, the spoken wording disappears the instant a language model smooths the text. In a long-term archive losing the original phrasing destroys the historical record.",
            editorNote: null,
          },
          {
            id: "blk-s2",
            captureId: "cap-journal-single",
            seq: 1,
            startMs: 112_000,
            endMs: 405_000,
            speakerId: null,
            text: "Separating the time-aligned Transcript from derived Polish Outputs lets us run a concise task extraction today and a technical specification draft next week against the exact same source paragraphs.",
            editorNote: null,
          },
        ],
        polishOutputs: [
          {
            id: "po-seed-2",
            captureId: "cap-journal-single",
            profileId: "prof-clean-monologue",
            profileName: "Clean Monologue",
            versionNum: 1,
            provider: "openai_compat",
            model: "deepseek-chat",
            tokensUsed: 980,
            summary:
              "Voice Harness preserves the spoken Transcript as the editable source of truth while Polish Profiles generate independent sibling tabs.",
            contentMd:
              "- Capture-Single omits speaker diarization in favor of continuous time-marked prose.\n- Retention Policies clean up managed media while keeping text searchable.",
            createdAt: "2026-12-14T21:23:00Z",
          },
        ],
        tasks: [
          {
            id: "tsk-j1",
            workspaceId: "ws-engineering",
            captureId: "cap-journal-single",
            captureTitle: "Why the Spoken Transcript Is Never Overwritten",
            sourceMs: 112_000,
            text: "Keep block start_ms and end_ms stable across inline human typo edits",
            owner: "Dion",
            done: false,
          },
        ],
      },
      {
        id: "cap-unsorted-discord",
        workspaceId: "ws-engineering",
        title: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
        captureKind: "Capture-Meeting",
        area: "Unsorted",
        subArea: null,
        folder: null,
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Discord + Mic (Dual-track .opus)",
        asrModel: "cohere-transcribe-2.0-nano · Q8_0 (CPU)",
        durationMs: 640_000,
        waveformPeaks20hz: [30, 58, 74, 62, 41, 35, 69, 83, 77, 50, 29, 64, 81, 72, 46, 38],
        waveformChannels: 1,
        suggestedDestination: {
          area: "Meetings",
          subArea: "Work",
          rule: "Discord -> Meetings / Work",
        },
        tags: ["rust-ipc", "worker"],
        recordedAt: "2026-12-15T15:40:00Z",
        dateGroup: "Today",
        speakers: [
          {
            id: "spk-u-you",
            slotId: "spk-you",
            name: "You (Mic)",
            isSelf: true,
            colorVar: "--spk-1",
            talkMs: 345_600,
            sharePct: 54,
          },
          {
            id: "spk-u-jan",
            slotId: "spk-jan",
            name: "Jan (Discord)",
            isSelf: false,
            colorVar: "--spk-2",
            talkMs: 294_400,
            sharePct: 46,
          },
        ],
        timelineSegments: [
          { speakerId: "spk-u-you", startMs: 0, endMs: 88_000, startPct: 0, widthPct: 54 },
          { speakerId: "spk-u-jan", startMs: 88_000, endMs: 240_000, startPct: 54, widthPct: 46 },
        ],
        blocks: [
          {
            id: "blk-u1",
            captureId: "cap-unsorted-discord",
            seq: 0,
            startMs: 0,
            endMs: 88_000,
            speakerId: "spk-u-you",
            text: "Piping raw PCM over stdin works for five-second dictations, but a two-hour meeting would push over half a gigabyte through a pipe.",
            editorNote: null,
          },
          {
            id: "blk-u2",
            captureId: "cap-unsorted-discord",
            seq: 1,
            startMs: 88_000,
            endMs: 240_000,
            speakerId: "spk-u-jan",
            text: "Passing the decoded 16 kHz mono scratch WAV file path to the isolated transcribe-cpp worker avoids pipe backpressure completely.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [
          {
            id: "tsk-u1",
            workspaceId: "ws-engineering",
            captureId: "cap-unsorted-discord",
            captureTitle: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
            sourceMs: 88_000,
            text: "Pass scratch WAV file path instead of stdin PCM pipe to transcribe-cpp worker",
            owner: "Dion",
            done: false,
          },
        ],
      },
      {
        id: "cap-prof-checkin",
        workspaceId: "ws-engineering",
        title: "Open Source Wayland Audio Contract Check-in",
        captureKind: "Capture-Meeting",
        area: "Meetings",
        subArea: "Professional",
        folder: "E1 Architecture",
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Brave Meet + Mic",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: 480_000,
        waveformPeaks20hz: [28, 52, 64, 71, 49, 38, 61, 79, 68, 44, 35, 57],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["community", "pipewire"],
        recordedAt: "2026-12-14T14:00:00Z",
        dateGroup: "Yesterday",
        speakers: [
          {
            id: "spk-p-you",
            slotId: "spk-you",
            name: "You (Mic)",
            isSelf: true,
            colorVar: "--spk-1",
            talkMs: 240_000,
            sharePct: 50,
          },
          {
            id: "spk-p-guest",
            slotId: "spk-guest",
            name: "Alex Rivera",
            isSelf: false,
            colorVar: "--spk-2",
            talkMs: 240_000,
            sharePct: 50,
          },
        ],
        timelineSegments: [
          { speakerId: "spk-p-you", startMs: 0, endMs: 240_000, startPct: 0, widthPct: 50 },
          { speakerId: "spk-p-guest", startMs: 240_000, endMs: 480_000, startPct: 50, widthPct: 50 },
        ],
        blocks: [
          {
            id: "blk-p1",
            captureId: "cap-prof-checkin",
            seq: 0,
            startMs: 0,
            endMs: 240_000,
            speakerId: "spk-p-you",
            text: "Keeping Linux PipeWire behind a clean Rust trait lets E1 ship dual-track per-app capture now without blocking future OS adapters.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      },
      {
        id: "cap-obs-video",
        workspaceId: "ws-engineering",
        title: "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
        captureKind: "Capture-Single",
        area: "Recordings",
        subArea: null,
        folder: "Benchmarks",
        pinned: false,
        mediaType: "video",
        mediaStorageKind: "linked",
        mediaPath: "/home/user/Videos/wayland-scrub-demo.mp4",
        sourceLabel: "Linked in-place · wayland-scrub-demo.mp4 (1080p)",
        asrModel: "cohere-transcribe-2.0 · Q8_0 (CPU)",
        durationMs: 310_000,
        waveformPeaks20hz: [22, 47, 63, 71, 58, 40, 52, 78, 84, 66, 45, 36, 61, 74, 69, 49],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["video-import", "wayland"],
        recordedAt: "2026-12-12T14:20:00Z",
        dateGroup: "This Week",
        speakers: [],
        timelineSegments: [],
        blocks: [
          {
            id: "blk-v1",
            captureId: "cap-obs-video",
            seq: 0,
            startMs: 0,
            endMs: 158_000,
            speakerId: null,
            text: "Linking a multi-hundred-megabyte OBS recording in-place avoids duplicating media on disk and permanently exempts user-owned files from automatic retention deletion.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      },
      {
        id: "cap-older-conv",
        workspaceId: "ws-engineering",
        title: "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
        captureKind: "Capture-Meeting",
        area: "Conversations",
        subArea: null,
        folder: null,
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Discord + Laptop Mic",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: 520_000,
        waveformPeaks20hz: [26, 44, 69, 75, 58, 39, 61, 82, 70, 48, 34, 57, 79, 64],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["audio-bleed", "vad"],
        recordedAt: "2026-12-01T11:05:00Z",
        dateGroup: "Older",
        speakers: [
          {
            id: "spk-c-you",
            slotId: "spk-you",
            name: "You (Mic)",
            isSelf: true,
            colorVar: "--spk-1",
            talkMs: 249_600,
            sharePct: 48,
          },
          {
            id: "spk-c-nora",
            slotId: "spk-nora",
            name: "Nora Blum",
            isSelf: false,
            colorVar: "--spk-2",
            talkMs: 270_400,
            sharePct: 52,
          },
        ],
        timelineSegments: [
          { speakerId: "spk-c-nora", startMs: 0, endMs: 270_400, startPct: 0, widthPct: 52 },
          { speakerId: "spk-c-you", startMs: 270_400, endMs: 520_000, startPct: 52, widthPct: 48 },
        ],
        blocks: [
          {
            id: "blk-c1",
            captureId: "cap-older-conv",
            seq: 0,
            startMs: 0,
            endMs: 95_000,
            speakerId: "spk-c-nora",
            text: "An RMS and cross-correlation bleed gate between the App track and Mic track suppresses open-speaker echo windows before Silero-VAD runs.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      },
      {
        id: "cap-studio-note",
        workspaceId: "ws-studio",
        title: "Evening Note: Quiet Acoustic Instruments Over Dashboard Clutter",
        captureKind: "Capture-Single",
        area: "Journal",
        subArea: null,
        folder: "Reflections",
        pinned: true,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Zoom H5 Import (.flac)",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: 230_000,
        waveformPeaks20hz: [16, 34, 52, 48, 39, 57, 64, 46, 30, 44, 58, 50, 33, 22],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: ["design", "focus"],
        recordedAt: "2026-12-13T22:10:00Z",
        dateGroup: "This Week",
        speakers: [],
        timelineSegments: [],
        blocks: [
          {
            id: "blk-st1",
            captureId: "cap-studio-note",
            seq: 0,
            startMs: 0,
            endMs: 115_000,
            speakerId: null,
            text: "A personal voice archive should read like an open notebook page with calm typography and instant jumps back to the spoken second.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      },
    ];
    recomputeWorkspaceCounts();
  }

  reset();

  async function buildBootstrap(): Promise<WorkbenchBootstrap> {
    recomputeWorkspaceCounts();
    const archive = buildGroupedArchive({
      workspaceId: activeWorkspaceId,
      bucket: "All",
    });
    const firstId =
      archive.pinned[0]?.id ?? archive.historyGroups[0]?.captures[0]?.id ?? null;
    const activeCapture = firstId
      ? structuredClone(captures.find((c) => c.id === firstId) ?? null)
      : null;

    const totalPolishTokens = captures
      .filter((c) => c.workspaceId === activeWorkspaceId)
      .flatMap((c) => c.polishOutputs)
      .reduce((acc, p) => acc + p.tokensUsed, 0);

    return {
      workspaces: structuredClone(workspaces),
      activeWorkspaceId,
      appearance: structuredClone(appearance),
      archive: structuredClone(archive),
      workspaceTags: getWorkspaceTagList(activeWorkspaceId),
      activeCapture,
      polishProfiles: structuredClone(polishProfiles),
      workspaceOpenTasks: structuredClone(getOpenTasksForWorkspace(activeWorkspaceId)),
      horizonEvents: [
        {
          id: "hz-live-discord",
          title: "Discord · #e1-architecture",
          timeLabel: "Live now",
          sourceHint: "PipeWire stream detected",
          isLive: true,
          defaultArea: "Meetings",
          defaultSubArea: "Work",
        },
        {
          id: "hz-ux-checkin",
          title: "Wayland Shell & Retention Review",
          timeLabel: "17:30",
          sourceHint: "Local schedule",
          isLive: false,
          defaultArea: "Meetings",
          defaultSubArea: "Work",
        },
        {
          id: "hz-worker-ipc",
          title: "Rust Worker IPC & Model Tiering",
          timeLabel: "Tomorrow, 10:00",
          sourceHint: "Local schedule",
          isLive: false,
          defaultArea: "Meetings",
          defaultSubArea: "Professional",
        },
      ],
      telemetry: {
        activeModel:
          activeCapture?.asrModel ?? "cohere-transcribe-2.0 · Q8_0 (CPU)",
        cpuRtfLabel: "CPU 38x RTF · 612 MiB",
        sessionPolishTokens: totalPolishTokens,
        vocabTermCount: 5,
        contextSourceCount: 2,
        pendingMemoryCards: 0,
      },
    };
  }

  return {
    reset,
    simulateExternalThemeCssWrite(newCss: string) {
      appearance = { ...appearance, customCss: newCss };
      for (const listener of cssListeners) {
        listener(newCss);
      }
    },
    bootstrapWorkbench: buildBootstrap,
    listWorkspaces: async () => {
      recomputeWorkspaceCounts();
      return structuredClone(workspaces);
    },
    createWorkspace: async (name: string) => {
      const trimmed = name.trim();
      if (!trimmed) {
        throw new Error("Workspace name cannot be empty");
      }
      const ws: WorkspaceSummary = {
        id: nextId("ws"),
        name: trimmed,
        captureCount: 0,
        unsortedCount: 0,
        createdAt: new Date().toISOString(),
      };
      workspaces.push(ws);
      retentionByWorkspace.set(ws.id, defaultPoliciesForWorkspace(ws.id));
      activeWorkspaceId = ws.id;
      return structuredClone(ws);
    },
    setActiveWorkspace: async (workspaceId: string) => {
      if (!workspaces.some((w) => w.id === workspaceId)) {
        throw new Error(`Workspace '${workspaceId}' not found`);
      }
      activeWorkspaceId = workspaceId;
      return buildBootstrap();
    },
    listGroupedArchive: async (filter) =>
      structuredClone(buildGroupedArchive(filter)),
    getCaptureDetail: async (captureId) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      return structuredClone(found);
    },
    createQuickUnsortedNote: async (workspaceId, title) => {
      const id = nextId("cap");
      const created: CaptureDetail = {
        id,
        workspaceId,
        title: title ?? "Quick Voice Note",
        captureKind: "Capture-Single",
        area: "Unsorted",
        subArea: null,
        folder: null,
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: "Default Mic · 48 kHz (.opus)",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: 72_000,
        waveformPeaks20hz: [22, 46, 68, 74, 53, 41, 63, 77, 59, 38, 49, 65],
        waveformChannels: 1,
        suggestedDestination: {
          area: "Journal",
          subArea: null,
          rule: "Single microphone -> Journal",
        },
        tags: ["quick-note"],
        recordedAt: "2026-12-15T16:10:00Z",
        dateGroup: "Today",
        speakers: [],
        timelineSegments: [],
        blocks: [
          {
            id: nextId("blk"),
            captureId: id,
            seq: 0,
            startMs: 0,
            endMs: 72_000,
            speakerId: null,
            text: "Captured into Unsorted inbox for later filing without interrupting focus.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      };
      captures.unshift(created);
      recomputeWorkspaceCounts();
      return structuredClone(created);
    },
    updateCaptureOrganization: async (captureId, area, subArea, folder) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      found.area = area;
      found.subArea =
        area === "Unsorted" ? null : subArea && subArea.trim() ? subArea.trim() : null;
      found.folder = folder && folder.trim() ? folder.trim() : null;
      if (area !== "Unsorted") {
        found.suggestedDestination = null;
      }
      recomputeWorkspaceCounts();
      return structuredClone(found);
    },
    setCapturePinned: async (captureId, pinned) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      found.pinned = pinned;
      return pinned;
    },
    attachTag: async (captureId, rawTag) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      const tag = normalizeTag(rawTag);
      if (tag && !found.tags.includes(tag)) {
        found.tags = [...found.tags, tag].sort();
      }
      return [...found.tags];
    },
    detachTag: async (captureId, rawTag) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      const tag = normalizeTag(rawTag);
      if (tag) {
        found.tags = found.tags.filter((t) => t !== tag);
      }
      return [...found.tags];
    },
    listWorkspaceTags: async (workspaceId) => getWorkspaceTagList(workspaceId),
    updateTranscriptBlockText: async (blockId, text) => {
      for (const cap of captures) {
        const blk = cap.blocks.find((b) => b.id === blockId);
        if (blk) {
          blk.text = text;
          return structuredClone(blk);
        }
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    runStarterPolish: async (captureId, profileId) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      const profile =
        polishProfiles.find((p) => p.id === profileId) ?? polishProfiles[0];
      const nextVersion = found.polishOutputs.length + 1;
      const out: PolishOutputSummary = {
        id: nextId("po"),
        captureId,
        profileId: profile.id,
        profileName: profile.name,
        versionNum: nextVersion,
        provider: profile.defaultProvider,
        model: profile.defaultModel,
        tokensUsed: 520,
        summary: `Non-destructive ${profile.name} (v${nextVersion}) synthesized from ${found.blocks.length} time-aligned ${found.captureKind} blocks. The spoken Transcript remains untouched.`,
        contentMd: `- Evaluated ${found.blocks.length} source time blocks in ${found.title}.\n- Stored as sibling tab ${profile.name} · v${nextVersion} alongside Transcript.`,
        createdAt: new Date().toISOString(),
      };
      found.polishOutputs.unshift(out);
      return structuredClone(out);
    },
    toggleTask: async (taskId, done) => {
      for (const cap of captures) {
        const task = cap.tasks.find((t) => t.id === taskId);
        if (task) {
          task.done = done;
          return structuredClone({ ...task, captureTitle: cap.title });
        }
      }
      throw new Error(`Task '${taskId}' not found`);
    },
    listWorkspaceOpenTasks: async (workspaceId) =>
      structuredClone(getOpenTasksForWorkspace(workspaceId)),
    getAppearance: async () => structuredClone(appearance),
    updateAppearance: async (input) => {
      appearance = {
        ...appearance,
        ...(input.theme !== undefined ? { theme: input.theme } : {}),
        ...(input.accent !== undefined ? { accent: input.accent } : {}),
        ...(input.tileOpacity !== undefined ? { tileOpacity: input.tileOpacity } : {}),
        ...(input.glassBlur !== undefined ? { glassBlur: input.glassBlur } : {}),
        ...(input.customCss !== undefined ? { customCss: input.customCss } : {}),
      };
      return structuredClone(appearance);
    },
    subscribeThemeCss: async (onCssChanged) => {
      cssListeners.add(onCssChanged);
      return () => {
        cssListeners.delete(onCssChanged);
      };
    },
    registerMockMediaFixture(path: string, config: MockMediaFixtureConfig) {
      mockMediaFixtures.set(path.trim(), config);
    },
    getMediaStreamUrl: async (captureId: string) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found || found.mediaStorageKind === "removed") {
        return null;
      }
      return `http://127.0.0.1:49206/media/${mockSessionToken}/${captureId}`;
    },
    probeMediaFile: async (rawPath: string) => {
      const trimmed = rawPath.trim();
      if (!trimmed) {
        throw new Error("Media file path cannot be empty");
      }
      const segments = trimmed.split(/[/\\]/);
      const fileName = segments[segments.length - 1] || "capture.opus";
      const dotIdx = fileName.lastIndexOf(".");
      const extension =
        dotIdx >= 0 ? fileName.slice(dotIdx + 1).toLowerCase() : "opus";
      const mediaType: MediaType = ["mp4", "mkv", "webm", "mov"].includes(extension)
        ? "video"
        : "audio";
      const mimeMap: Record<string, string> = {
        opus: "audio/opus",
        ogg: "audio/ogg",
        wav: "audio/wav",
        flac: "audio/flac",
        mp3: "audio/mpeg",
        mp4: "video/mp4",
        mkv: "video/x-matroska",
        webm: "video/webm",
      };
      const mimeType = mimeMap[extension] ?? "application/octet-stream";

      const registered = mockMediaFixtures.get(trimmed);
      const isDualByConvention =
        extension === "mkv" || /dual|multitrack|obs/i.test(fileName);
      const isLargeByConvention = /large|1080p|obs|4k|200mb/i.test(fileName);

      const fileSizeBytes =
        registered?.fileSizeBytes ??
        (isLargeByConvention ? 148 * 1024 * 1024 : 18 * 1024 * 1024);
      const durationMs = registered?.durationMs ?? 185_000;
      const exceedsCopyThreshold = fileSizeBytes > LINK_IN_PLACE_THRESHOLD_BYTES;
      const defaultStorageKind: MediaStorageKind = exceedsCopyThreshold
        ? "linked"
        : "managed";

      const audioTracks: ProbedAudioTrack[] =
        registered?.audioTracks ??
        (isDualByConvention
          ? [
              {
                streamIndex: 0,
                trackId: 1,
                codec: extension === "mp4" ? "aac" : "opus",
                channels: 1,
                sampleRateHz: 48_000,
                label: "Mic",
                suggestedRole: "mic",
              },
              {
                streamIndex: 1,
                trackId: 2,
                codec: extension === "mp4" ? "aac" : "opus",
                channels: 2,
                sampleRateHz: 48_000,
                label: "Desktop",
                suggestedRole: "app",
              },
            ]
          : [
              {
                streamIndex: 0,
                trackId: 0,
                codec: extension === "wav" ? "pcm" : extension,
                channels: 1,
                sampleRateHz: 48_000,
                label: null,
                suggestedRole: "mixed",
              },
            ]);

      return structuredClone({
        path: trimmed,
        fileName,
        extension,
        fileSizeBytes,
        mediaType,
        mimeType,
        durationMs,
        audioTracks,
        defaultStorageKind,
        exceedsCopyThreshold,
      });
    },
    ingestMediaFile: async (request: IngestMediaRequest) => {
      const probe = await defaultProbeHelper(request.sourcePath);
      const storageKind: MediaStorageKind =
        request.storageKind ?? probe.defaultStorageKind;
      const area: Area = request.area ?? "Unsorted";
      const hasDual =
        request.trackAssignments.some((a) => a.role === "mic") &&
        request.trackAssignments.some((a) => a.role === "app");
      const defaultKindByArea: CaptureKind =
        area === "Meetings" || area === "Conversations"
          ? "Capture-Meeting"
          : "Capture-Single";
      const captureKind: CaptureKind =
        request.captureKind ?? (hasDual ? "Capture-Meeting" : defaultKindByArea);

      const id = nextId("cap");
      const stem = probe.fileName.replace(/\.[^.]+$/, "") || "Imported Capture";
      const title =
        request.title && request.title.trim() ? request.title.trim() : stem;
      const storedPath =
        storageKind === "managed"
          ? `~/.local/share/voice-harness/media/${id}.${probe.extension}`
          : probe.path;
      const prefix =
        storageKind === "managed" ? "Copied to Archive" : "Linked in-place";

      const speakers =
        captureKind === "Capture-Meeting" && hasDual
          ? [
              {
                id: `${id}-spk-you`,
                slotId: "spk-you",
                name: "You (Mic)",
                isSelf: true,
                colorVar: "--spk-1",
                talkMs: Math.floor(probe.durationMs * 0.5),
                sharePct: 50,
              },
              {
                id: `${id}-spk-app`,
                slotId: "spk-app",
                name: "App / Speakers",
                isSelf: false,
                colorVar: "--spk-2",
                talkMs: probe.durationMs - Math.floor(probe.durationMs * 0.5),
                sharePct: 50,
              },
            ]
          : [];

      const timelineSegments =
        speakers.length === 2
          ? [
              {
                speakerId: speakers[0].id,
                startMs: 0,
                endMs: Math.floor(probe.durationMs * 0.5),
                startPct: 0,
                widthPct: 50,
              },
              {
                speakerId: speakers[1].id,
                startMs: Math.floor(probe.durationMs * 0.5),
                endMs: probe.durationMs,
                startPct: 50,
                widthPct: 50,
              },
            ]
          : [];

      const created: CaptureDetail = {
        id,
        workspaceId: request.workspaceId,
        title,
        captureKind,
        area,
        subArea: area === "Unsorted" ? null : request.subArea ?? null,
        folder: request.folder ?? null,
        pinned: request.pinned,
        mediaType: probe.mediaType,
        mediaStorageKind: storageKind,
        mediaPath: storedPath,
        sourceLabel: hasDual
          ? `${prefix} · ${probe.fileName} (Dual-track)`
          : `${prefix} · ${probe.fileName}`,
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs: probe.durationMs,
        waveformPeaks20hz: [
          96, 142, 188, 214, 172, 128, 164, 208, 232, 180, 134, 158, 198, 174, 120, 148,
        ],
        waveformChannels: hasDual ? 2 : 1,
        suggestedDestination: null,
        tags: request.tags
          .map(normalizeTag)
          .filter((t): t is string => t !== null),
        recordedAt: request.recordedAt ?? "2026-12-15T16:15:00Z",
        dateGroup: "Today",
        speakers,
        timelineSegments,
        blocks: [
          {
            id: nextId("blk"),
            captureId: id,
            seq: 0,
            startMs: 0,
            endMs: probe.durationMs,
            speakerId: speakers[0]?.id ?? null,
            text: `Imported ${probe.fileName} with 16 kHz scratch WAV and 20 Hz waveform peaks.`,
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
      };

      captures.unshift(created);
      recomputeWorkspaceCounts();

      return structuredClone({
        capture: created,
        micScratchWavPath: `/tmp/vh-scratch/${id}_mic_16k.wav`,
        appScratchWavPath: hasDual ? `/tmp/vh-scratch/${id}_app_16k.wav` : null,
        usedFfmpegFallback: false,
      });
    },
    listRetentionPolicies: async (workspaceId: string) => {
      const existing =
        retentionByWorkspace.get(workspaceId) ??
        defaultPoliciesForWorkspace(workspaceId);
      retentionByWorkspace.set(workspaceId, existing);
      return structuredClone(existing);
    },
    updateRetentionPolicy: async (
      workspaceId: string,
      area: Area,
      retainDays: number | null,
      enabled: boolean
    ) => {
      const list =
        retentionByWorkspace.get(workspaceId) ??
        defaultPoliciesForWorkspace(workspaceId);
      const updatedAt = "2026-12-15T16:20:00Z";
      const next = list.map((p) =>
        p.area === area ? { ...p, retainDays, enabled, updatedAt } : p
      );
      retentionByWorkspace.set(workspaceId, next);
      const found = next.find((p) => p.area === area)!;
      return structuredClone(found);
    },
    runRetentionSweep: async (workspaceId: string) => {
      const policies =
        retentionByWorkspace.get(workspaceId) ??
        defaultPoliciesForWorkspace(workspaceId);
      const nowMs = Date.parse("2026-12-15T16:00:00Z");
      const cleanedCaptureIds: string[] = [];
      let bytesReclaimed = 0;

      for (const cap of captures) {
        // CRITICAL DATA-SAFETY INVARIANT: Managed & unpinned ONLY — Linked files are immune
        if (
          cap.workspaceId !== workspaceId ||
          cap.mediaStorageKind !== "managed" ||
          cap.pinned ||
          cap.area === "Unsorted"
        ) {
          continue;
        }
        const pol = policies.find((p) => p.area === cap.area);
        if (!pol || !pol.enabled || pol.retainDays === null) {
          continue;
        }
        const recMs = Date.parse(cap.recordedAt);
        if (Number.isNaN(recMs)) continue;
        const ageDays = (nowMs - recMs) / (1000 * 60 * 60 * 24);
        if (ageDays >= pol.retainDays) {
          cap.mediaStorageKind = "removed";
          cap.mediaPath = null;
          cleanedCaptureIds.push(cap.id);
          bytesReclaimed += 12 * 1024 * 1024;
        }
      }

      return {
        workspaceId,
        cleanedCaptureIds,
        bytesReclaimed,
      };
    },
    manualCleanupCapture: async (captureId: string, mode: ManualCleanupMode) => {
      const idx = captures.findIndex((c) => c.id === captureId);
      if (idx < 0) {
        throw new Error(`Capture '${captureId}' not found`);
      }
      const found = captures[idx];
      const wasManaged = found.mediaStorageKind === "managed";

      if (mode === "keep_transcript_and_polish_only") {
        found.mediaStorageKind = "removed";
        found.mediaPath = null;
        return structuredClone({
          captureId,
          mode,
          capture: found,
          deletedManagedMediaFile: wasManaged,
        });
      }

      if (mode === "keep_media_only") {
        found.blocks = [];
        found.polishOutputs = [];
        found.tasks = [];
        found.speakers = [];
        found.timelineSegments = [];
        return structuredClone({
          captureId,
          mode,
          capture: found,
          deletedManagedMediaFile: false,
        });
      }

      captures.splice(idx, 1);
      recomputeWorkspaceCounts();
      return {
        captureId,
        mode,
        capture: null,
        deletedManagedMediaFile: wasManaged,
      };
    },
  };

  async function defaultProbeHelper(path: string): Promise<MediaProbeResult> {
    const trimmed = path.trim();
    const segments = trimmed.split(/[/\\]/);
    const fileName = segments[segments.length - 1] || "capture.opus";
    const dotIdx = fileName.lastIndexOf(".");
    const extension =
      dotIdx >= 0 ? fileName.slice(dotIdx + 1).toLowerCase() : "opus";
    const mediaType: MediaType = ["mp4", "mkv", "webm", "mov"].includes(extension)
      ? "video"
      : "audio";
    const registered = mockMediaFixtures.get(trimmed);
    const isLarge = /large|1080p|obs|4k|200mb/i.test(fileName);
    const fileSizeBytes =
      registered?.fileSizeBytes ?? (isLarge ? 148 * 1024 * 1024 : 18 * 1024 * 1024);
    const durationMs = registered?.durationMs ?? 185_000;
    const exceedsCopyThreshold = fileSizeBytes > LINK_IN_PLACE_THRESHOLD_BYTES;
    return {
      path: trimmed,
      fileName,
      extension,
      fileSizeBytes,
      mediaType,
      mimeType: mediaType === "video" ? "video/mp4" : "audio/opus",
      durationMs,
      audioTracks: registered?.audioTracks ?? [],
      defaultStorageKind: exceedsCopyThreshold ? "linked" : "managed",
      exceedsCopyThreshold,
    };
  }
}

export const defaultInMemoryIpc = createInMemoryIpcClient();

export const vhIpc: VhIpcClient = isTauriRuntime()
  ? createTauriIpcClient()
  : defaultInMemoryIpc;
