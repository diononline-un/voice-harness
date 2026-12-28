import type {
  CompanionActionPayload,
  CompanionStatePayload,
} from "./companion";
import {
  LINK_IN_PLACE_THRESHOLD_BYTES,
  MAX_WORKSPACE_CONTEXT_TOKENS,
  type AddWorkspaceContextSourceInput,
  type AppearanceState,
  type Area,
  type AreaRetentionPolicy,
  type AssembledWorkspaceContext,
  type AudioInputDevice,
  type AudioOutputDevice,
  type AutoTagClassificationReport,
  type VirtualOutputConfig,
  type VirtualOutputStatus,
  type ConfigureSyncInput,
  type SyncAudioBlobPolicy,
  type SyncBlobFetchResult,
  type SyncRunReport,
  type SyncStatusSnapshot,
  type CalendarProviderKind,
  type CalendarSourceConfig,
  type CaptureAnalysisInsight,
  type CaptureDetail,
  type CaptureFilter,
  type CaptureKind,
  type CaptureOutcomeItem,
  type CaptureSortRule,
  type CaptureSummary,
  type CaptureWorkbenchPrefs,
  type CloudProviderKeyStatus,
  type CloudSttProvider,
  type ConfigureLlmProviderInput,
  type ConfirmMemoryCardInput,
  type ConfirmMemoryCardResult,
  type ContextSourcePreview,
  type CreatePolishProfileInput,
  type DateGroup,
  type DetectedAudioStream,
  type DiscoveredSpeechModel,
  type EnqueueTranscriptionInput,
  type ExportedCaptureFiles,
  type ExtractedPolishTask,
  type GroupedArchiveView,
  type HardwareProfile,
  type HardwareTierRecommendation,
  type HarnessMemorySnapshot,
  type HarnessVocabEntry,
  type HarnessVocabStatus,
  type IngestMediaRequest,
  type IngestMediaResult,
  type JobProcessOutcome,
  type LlmProviderStatus,
  type LlmSettingsSnapshot,
  type ManualCleanupMode,
  type ManualCleanupOutcome,
  type McpConnectorStatus,
  type MediaProbeResult,
  type MediaStorageKind,
  type MediaType,
  type MeetingProgressSummary,
  type ModelDownloadProgress,
  type NativeRuntimeStatus,
  type NotionConnectionTestResult,
  type NotionConnectorConfig,
  type NotionExportResult,
  type NotionReadyExport,
  type PolishOutputSummary,
  type PolishProfileSummary,
  type ProbedAudioTrack,
  type ProjectTrackSummary,
  type RecordingSessionStatus,
  type RecordingSetupProposal,
  type RetentionSweepReport,
  type RunPolishRequest,
  type RunPolishResult,
  type SearchHit,
  type SelfHealReport,
  type SourceRule,
  type SourceRuleMatchField,
  type SourceRuleMatchResult,
  type SplitTranscriptBlocks,
  type StartRecordingRequest,
  type StoppedRecordingResult,
  type TaskItem,
  type TelemetrySnapshot,
  type TrackingSettings,
  type TranscriptBlock,
  type TranscriptHealRecord,
  type TranscriptionEngineSnapshot,
  type TranscriptionJobSummary,
  type TranscriptionTargetSelection,
  type UpcomingCalendarEvent,
  type UpcomingCalendarSnapshot,
  type UpdateAppearanceInput,
  type UpdateNotionConfigInput,
  type UpdatePolishProfileInput,
  type UpdateTrackingSettingsInput,
  type UpsertCalendarSourceInput,
  type UpsertHarnessVocabInput,
  type UpsertSourceRuleInput,
  type CallDetectionProposal,
  type ClientRecapDraft,
  type CommitmentItem,
  type CuratedLocalLlmModel,
  type DailyScrubRecapItem,
  type ListenerConfig,
  type LocalLlmConfig,
  type LocalLlmStatusSnapshot,
  type PersonHubSummary,
  type PreCallBrief,
  type AppUpdateInfo,
  type AppliedSkillSummary,
  type ApplyUpdateOutcome,
  type CalendarDeadlinePushResult,
  type DictationPasteResult,
  type DownloadedUpdateBundle,
  type GitHubCachedItem,
  type GitHubContextSnapshot,
  type HarnessSkill,
  type HarnessSkillsSnapshot,
  type LinkedGitHubRepo,
  type LiveContextCard,
  type LocalLlmDownloadProgress,
  type MatchedSkill,
  type PrivateNoteRecord,
  type ProjectHubSummary,
  type PseudonymizeResult,
  type RitualAndReviewConfig,
  type RitualEntryRecord,
  type SetupProfileMode,
  type SkillCompactionReport,
  type SkillGlossaryApplyReport,
  type SkillGlossaryRule,
  type SkillKind,
  type SkillMiningReport,
  type SkillRecapTemplate,
  type SkillStatus,
  type SkillsPrefs,
  type SubmitRitualResult,
  type UpdateDownloadProgress,
  type UpsertCommitmentInput,
  type UpsertHarnessSkillInput,
  type UpsertPersonInput,
  type UpsertProjectInput,
  type VoiceyCompanionPrefs,
  type WaylandKeybindSnippets,
  type WeeklyReviewSnapshot,
  type WordAnchor,
  type WorkbenchBootstrap,
  type WorkspaceContextSource,
  type WorkspaceExportReport,
  type WorkspaceHubSnapshot,
  type WorkspaceSummary,
  type WorkspaceTrackingSnapshot,
} from "../types";

export interface VhIpcClient {
  bootstrapWorkbench(): Promise<WorkbenchBootstrap>;
  listWorkspaces(): Promise<WorkspaceSummary[]>;
  createWorkspace(name: string): Promise<WorkspaceSummary>;
  setActiveWorkspace(workspaceId: string): Promise<WorkbenchBootstrap>;
  listGroupedArchive(filter: CaptureFilter): Promise<GroupedArchiveView>;
  getCaptureDetail(captureId: string): Promise<CaptureDetail>;
  updateCaptureTitle(captureId: string, newTitle: string): Promise<CaptureDetail>;
  deleteCapture(captureId: string): Promise<void>;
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
  splitTranscriptBlock(
    blockId: string,
    charOffset: number
  ): Promise<SplitTranscriptBlocks>;
  mergeTranscriptBlocks(
    firstBlockId: string,
    secondBlockId: string
  ): Promise<TranscriptBlock>;
  renameSpeaker(
    captureId: string,
    speakerId: string,
    newName: string
  ): Promise<CaptureDetail>;
  mergeSpeakers(
    captureId: string,
    sourceSpeakerId: string,
    targetSpeakerId: string
  ): Promise<CaptureDetail>;
  upsertEditorNote(blockId: string, text: string): Promise<TranscriptBlock>;
  deleteEditorNote(blockId: string): Promise<TranscriptBlock>;
  searchWorkspace(
    workspaceId: string,
    query: string,
    limit?: number
  ): Promise<SearchHit[]>;
  exportCapture(
    captureId: string,
    destDir: string | null,
    includeAudio: boolean
  ): Promise<ExportedCaptureFiles>;
  exportWorkspace(
    workspaceId: string,
    destDir: string | null,
    includeAudio: boolean
  ): Promise<WorkspaceExportReport>;
  runStarterPolish(captureId: string, profileId: string): Promise<PolishOutputSummary>;
  toggleTask(taskId: string, done: boolean): Promise<TaskItem>;
  listWorkspaceOpenTasks(workspaceId: string): Promise<TaskItem[]>;
  getAppearance(): Promise<AppearanceState>;
  updateAppearance(input: UpdateAppearanceInput): Promise<AppearanceState>;
  subscribeThemeCss(onCssChanged: (newCss: string) => void): Promise<() => void>;
  listUpcomingCalendar(
    workspaceId: string,
    forceRefresh?: boolean
  ): Promise<UpcomingCalendarSnapshot>;
  setMatonApiKey(apiKey: string): Promise<boolean>;
  clearMatonApiKey(): Promise<boolean>;
  upsertCalendarSource(
    input: UpsertCalendarSourceInput
  ): Promise<CalendarSourceConfig>;
  removeCalendarSource(sourceId: string): Promise<void>;
  prepareCaptureFromEvent(
    workspaceId: string,
    eventIdOrTitle: string,
    subArea?: string | null
  ): Promise<CaptureDetail>;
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
  listLlmProviders(): Promise<LlmSettingsSnapshot>;
  configureLlmProvider(
    input: ConfigureLlmProviderInput
  ): Promise<LlmProviderStatus>;
  setLlmProviderApiKey(providerId: string, apiKey: string): Promise<boolean>;
  clearLlmProviderApiKey(providerId: string): Promise<boolean>;
  listPolishProfiles(workspaceId?: string | null): Promise<PolishProfileSummary[]>;
  createPolishProfile(
    input: CreatePolishProfileInput
  ): Promise<PolishProfileSummary>;
  updatePolishProfile(
    input: UpdatePolishProfileInput
  ): Promise<PolishProfileSummary>;
  deletePolishProfile(profileId: string): Promise<void>;
  runPolishProfile(request: RunPolishRequest): Promise<RunPolishResult>;
  getTranscriptionEngineSnapshot(
    workspaceId: string,
    captureId?: string | null
  ): Promise<TranscriptionEngineSnapshot>;
  setWorkspaceTranscriptionSelection(
    workspaceId: string,
    selection: TranscriptionTargetSelection
  ): Promise<TranscriptionTargetSelection>;
  setCaptureTranscriptionOverride(
    captureId: string,
    selection: TranscriptionTargetSelection | null
  ): Promise<TranscriptionTargetSelection | null>;
  setCloudSttApiKey(
    provider: CloudSttProvider,
    apiKey: string
  ): Promise<boolean>;
  clearCloudSttApiKey(provider: CloudSttProvider): Promise<boolean>;
  downloadSpeechModel(
    modelId: string,
    onProgress?: (progress: ModelDownloadProgress) => void
  ): Promise<DiscoveredSpeechModel>;
  enqueueAndRunTranscription(
    input: EnqueueTranscriptionInput
  ): Promise<JobProcessOutcome>;
  processNextTranscriptionJob(): Promise<JobProcessOutcome>;
  listCaptureStreams(): Promise<DetectedAudioStream[]>;
  inspectRecordingSetup(workspaceId: string): Promise<RecordingSetupProposal>;
  getRecordingStatus(): Promise<RecordingSessionStatus>;
  startRecordingSession(
    request: StartRecordingRequest
  ): Promise<RecordingSessionStatus>;
  pauseRecordingSession(): Promise<RecordingSessionStatus>;
  resumeRecordingSession(): Promise<RecordingSessionStatus>;
  stopRecordingSession(): Promise<StoppedRecordingResult>;
  listSourceRules(workspaceId: string): Promise<SourceRule[]>;
  upsertSourceRule(input: UpsertSourceRuleInput): Promise<SourceRule>;
  toggleSourceRule(ruleId: string, enabled: boolean): Promise<SourceRule>;
  deleteSourceRule(ruleId: string): Promise<void>;
  getTelemetry(
    workspaceId: string,
    activeModel?: string | null
  ): Promise<TelemetrySnapshot>;
  getHarnessMemorySnapshot(workspaceId: string): Promise<HarnessMemorySnapshot>;
  listMemoryCards(workspaceId: string): Promise<HarnessVocabEntry[]>;
  listHarnessVocab(workspaceId: string): Promise<HarnessVocabEntry[]>;
  confirmMemoryCard(
    input: ConfirmMemoryCardInput
  ): Promise<ConfirmMemoryCardResult>;
  ignoreMemoryCard(cardId: string): Promise<HarnessVocabEntry>;
  upsertHarnessVocab(
    input: UpsertHarnessVocabInput
  ): Promise<HarnessVocabEntry>;
  deleteHarnessVocab(vocabId: string): Promise<void>;
  selfHealWorkspaceVocab(vocabId: string): Promise<SelfHealReport>;
  revertTranscriptBlockHeal(
    blockId: string,
    healId?: string | null
  ): Promise<TranscriptBlock>;
  listWorkspaceContextSources(
    workspaceId: string
  ): Promise<WorkspaceContextSource[]>;
  addWorkspaceContextSource(
    input: AddWorkspaceContextSourceInput
  ): Promise<WorkspaceContextSource>;
  toggleWorkspaceContextSource(
    sourceId: string,
    enabled: boolean
  ): Promise<WorkspaceContextSource>;
  removeWorkspaceContextSource(sourceId: string): Promise<void>;
  assembleWorkspaceContext(
    workspaceId: string
  ): Promise<AssembledWorkspaceContext>;
  getMcpConnectorStatus(): Promise<McpConnectorStatus>;
  installClaudeDesktopMcp(): Promise<McpConnectorStatus>;
  listCalendarView(
    workspaceId: string,
    horizonDays?: number,
    forceRefresh?: boolean
  ): Promise<UpcomingCalendarSnapshot>;
  importIcsContent(
    workspaceId: string,
    label: string | null | undefined,
    rawIcs: string
  ): Promise<CalendarSourceConfig>;
  getTrackingSnapshot(
    workspaceId: string,
    captureId?: string | null
  ): Promise<WorkspaceTrackingSnapshot>;
  updateTrackingSettings(
    input: UpdateTrackingSettingsInput
  ): Promise<TrackingSettings>;
  analyzeCaptureTranscript(
    captureId: string,
    useLlm?: boolean
  ): Promise<WorkspaceTrackingSnapshot>;
  upsertProjectTrack(
    workspaceId: string,
    name: string,
    status: string,
    progressPercent: number,
    latestOutcome: string
  ): Promise<ProjectTrackSummary>;
  deleteProjectTrack(trackId: string): Promise<void>;
  getCaptureWorkbenchPrefs(): Promise<CaptureWorkbenchPrefs>;
  updateCaptureWorkbenchPrefs(
    prefs: CaptureWorkbenchPrefs
  ): Promise<CaptureWorkbenchPrefs>;
  installNativeRuntime(): Promise<NativeRuntimeStatus>;
  warmupTranscriptionModel(workspaceId: string): Promise<NativeRuntimeStatus>;
  getNotionConfig(): Promise<NotionConnectorConfig>;
  updateNotionConfig(
    input: UpdateNotionConfigInput
  ): Promise<NotionConnectorConfig>;
  setNotionApiKey(apiKey: string): Promise<NotionConnectorConfig>;
  clearNotionApiKey(): Promise<NotionConnectorConfig>;
  testNotionConnection(): Promise<NotionConnectionTestResult>;
  exportCaptureToNotion(captureId: string): Promise<NotionExportResult>;
  listAudioInputDevices(): Promise<AudioInputDevice[]>;
  listAudioOutputDevices(): Promise<AudioOutputDevice[]>;
  getVirtualOutputStatus(): Promise<VirtualOutputStatus>;
  updateVirtualOutputConfig(
    config: VirtualOutputConfig
  ): Promise<VirtualOutputStatus>;
  getSyncStatus(workspaceId: string): Promise<SyncStatusSnapshot>;
  configureSync(input: ConfigureSyncInput): Promise<SyncStatusSnapshot>;
  runSyncNow(workspaceId: string): Promise<SyncRunReport>;
  clearSyncKey(workspaceId: string): Promise<SyncStatusSnapshot>;
  fetchSyncedAudioBlob(captureId: string): Promise<SyncBlobFetchResult>;
  subscribeSyncUpdated(onUpdated: () => void): Promise<() => void>;
  setGoogleCalendarToken(token: string): Promise<void>;
  clearGoogleCalendarToken(): Promise<void>;
  setOutlookCalendarToken(token: string): Promise<void>;
  clearOutlookCalendarToken(): Promise<void>;
  getWorkspaceHub(workspaceId: string): Promise<WorkspaceHubSnapshot>;
  upsertPerson(input: UpsertPersonInput): Promise<PersonHubSummary>;
  upsertProject(input: UpsertProjectInput): Promise<ProjectHubSummary>;
  linkCaptureToProject(captureId: string, projectId: string): Promise<void>;
  upsertCommitment(input: UpsertCommitmentInput): Promise<CommitmentItem>;
  updateCommitmentStatus(
    commitmentId: string,
    status: string,
    newDeadlineAt?: string | null
  ): Promise<CommitmentItem>;
  listCommitments(workspaceId: string): Promise<CommitmentItem[]>;
  extractCommitmentsLocallyForCapture(
    captureId: string
  ): Promise<CommitmentItem[]>;
  getPrivateNote(captureId: string): Promise<PrivateNoteRecord>;
  upsertPrivateNote(
    captureId: string,
    contentMd: string
  ): Promise<PrivateNoteRecord>;
  generateClientRecap(captureId: string): Promise<ClientRecapDraft>;
  getListenerConfig(): Promise<ListenerConfig>;
  updateListenerConfig(config: ListenerConfig): Promise<ListenerConfig>;
  pollCallListener(workspaceId: string): Promise<CallDetectionProposal | null>;
  sendDesktopNotification(title: string, body: string): Promise<boolean>;
  getLocalLlmStatus(): Promise<LocalLlmStatusSnapshot>;
  updateLocalLlmConfig(config: LocalLlmConfig): Promise<LocalLlmStatusSnapshot>;
  applySetupProfile(
    workspaceId: string,
    profile: SetupProfileMode
  ): Promise<LocalLlmStatusSnapshot>;
  installLocalLlmRuntime(
    onProgress?: (progress: LocalLlmDownloadProgress) => void
  ): Promise<LocalLlmStatusSnapshot>;
  downloadLocalLlmModel(
    modelId: string,
    onProgress?: (progress: LocalLlmDownloadProgress) => void
  ): Promise<LocalLlmStatusSnapshot>;
  pseudonymizeCaptureForHandoff(
    captureId: string,
    knownNames?: string[]
  ): Promise<PseudonymizeResult>;
  checkForAppUpdate(): Promise<AppUpdateInfo>;
  downloadAppUpdateAsset(
    info: AppUpdateInfo,
    onProgress?: (progress: UpdateDownloadProgress) => void
  ): Promise<DownloadedUpdateBundle>;
  applyAndRelaunchAppUpdate(
    info: AppUpdateInfo,
    onProgress?: (progress: UpdateDownloadProgress) => void
  ): Promise<ApplyUpdateOutcome>;
  getRitualReviewConfig(): Promise<RitualAndReviewConfig>;
  updateRitualReviewConfig(
    config: RitualAndReviewConfig
  ): Promise<RitualAndReviewConfig>;
  getWeeklyReview(
    workspaceId: string,
    periodDays?: number
  ): Promise<WeeklyReviewSnapshot>;
  submitRitualDump(
    workspaceId: string,
    kind: string,
    rawText: string,
    captureId?: string | null
  ): Promise<SubmitRitualResult>;
  listRitualEntries(
    workspaceId: string,
    limit?: number
  ): Promise<RitualEntryRecord[]>;
  pushCommitmentToCalendar(
    commitmentId: string,
    preferredProvider?: string | null
  ): Promise<CalendarDeadlinePushResult>;
  setGithubContextToken(token: string): Promise<void>;
  clearGithubContextToken(): Promise<void>;
  getGithubContextSnapshot(workspaceId: string): Promise<GitHubContextSnapshot>;
  linkGithubRepo(
    workspaceId: string,
    ownerRepo: string,
    projectId?: string | null
  ): Promise<LinkedGitHubRepo>;
  unlinkGithubRepo(repoId: string): Promise<void>;
  syncGithubRepo(
    workspaceId: string,
    repoId: string
  ): Promise<GitHubCachedItem[]>;
  matchLiveContextForText(
    workspaceId: string,
    text: string,
    activeAttendees?: string[],
    currentUserLogin?: string | null,
    excludeCaptureId?: string | null
  ): Promise<LiveContextCard[]>;
  getVoiceyPrefs(): Promise<VoiceyCompanionPrefs>;
  updateVoiceyPrefs(
    prefs: VoiceyCompanionPrefs
  ): Promise<VoiceyCompanionPrefs>;
  updateCaptureMeetingNotes(
    captureId: string,
    contentMd: string
  ): Promise<CaptureDetail>;
  snapshotPreMeetingNotes(captureId: string): Promise<void>;
  pasteDictatedText(
    text: string,
    style?: string
  ): Promise<DictationPasteResult>;
  getWaylandDictateKeybindSnippets(): Promise<WaylandKeybindSnippets>;
  listHarnessSkills(
    workspaceId: string,
    statusFilter?: string | null
  ): Promise<HarnessSkillsSnapshot>;
  updateSkillsPrefs(prefs: SkillsPrefs): Promise<SkillsPrefs>;
  upsertHarnessSkill(input: UpsertHarnessSkillInput): Promise<HarnessSkill>;
  setHarnessSkillStatus(
    skillId: string,
    status: SkillStatus,
    pinned?: boolean | null
  ): Promise<HarnessSkill>;
  deleteHarnessSkill(skillId: string): Promise<void>;
  rollbackHarnessSkill(skillId: string): Promise<HarnessSkill>;
  mineHarnessSkills(workspaceId: string): Promise<SkillMiningReport>;
  compactHarnessSkills(workspaceId: string): Promise<SkillCompactionReport>;
  recordSkillFeedback(
    skillId: string,
    captureId: string,
    stage: string,
    feedback: number
  ): Promise<HarnessSkill>;
  applySkillGlossaryToCapture(
    captureId: string
  ): Promise<SkillGlossaryApplyReport>;
  testMatchSkillsForCapture(captureId: string): Promise<MatchedSkill[]>;
  exportSkillMarkdown(skillId: string): Promise<string>;
  importSkillMarkdown(
    workspaceId: string,
    rawMd: string
  ): Promise<HarnessSkill>;
  refineHarnessSkillLlm(skillId: string): Promise<HarnessSkill>;
  refreshProjectRollingBrief(projectId: string): Promise<ProjectHubSummary>;
  autoTagAndClassifyCapture(captureId: string): Promise<AutoTagClassificationReport>;
  buildNotionReadyMarkdown(captureId: string): Promise<NotionReadyExport>;
  setTrayRecordingState(state: string): Promise<void>;
  subscribeGlobalTriggers(handlers: {
    onToggleDictate: () => void;
    onToggleRecording: () => void;
    onCancel: () => void;
  }): Promise<() => void>;
  syncCompanionPill(visible: boolean): Promise<void>;
  openLiveScratchpad(): Promise<void>;
  hideLiveScratchpad(): Promise<void>;
  publishCompanionState(payload: CompanionStatePayload): Promise<void>;
  getCompanionState(): Promise<CompanionStatePayload | null>;
  dispatchCompanionAction(action: CompanionActionPayload): Promise<void>;
  subscribeCompanionState(
    onState: (state: CompanionStatePayload) => void
  ): Promise<() => void>;
  subscribeCompanionActions(
    onAction: (action: CompanionActionPayload) => void
  ): Promise<() => void>;
}

export function isTauriRuntime(): boolean {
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
          sortRules: filter.sortRules ?? [],
        },
      }),
    getCaptureDetail: (captureId) =>
      call<CaptureDetail>("get_capture_detail", { captureId }),
    updateCaptureTitle: (captureId, newTitle) =>
      call<CaptureDetail>("update_capture_title", { captureId, newTitle }),
    deleteCapture: (captureId) =>
      call<void>("delete_capture", { captureId }),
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
    splitTranscriptBlock: (blockId, charOffset) =>
      call<SplitTranscriptBlocks>("split_transcript_block", {
        blockId,
        charOffset,
      }),
    mergeTranscriptBlocks: (firstBlockId, secondBlockId) =>
      call<TranscriptBlock>("merge_transcript_blocks", {
        firstBlockId,
        secondBlockId,
      }),
    renameSpeaker: (captureId, speakerId, newName) =>
      call<CaptureDetail>("rename_speaker", {
        captureId,
        speakerId,
        newName,
      }),
    mergeSpeakers: (captureId, sourceSpeakerId, targetSpeakerId) =>
      call<CaptureDetail>("merge_speakers", {
        captureId,
        sourceSpeakerId,
        targetSpeakerId,
      }),
    upsertEditorNote: (blockId, text) =>
      call<TranscriptBlock>("upsert_editor_note", { blockId, text }),
    deleteEditorNote: (blockId) =>
      call<TranscriptBlock>("delete_editor_note", { blockId }),
    searchWorkspace: (workspaceId, query, limit) =>
      call<SearchHit[]>("search_workspace", {
        workspaceId,
        query,
        limit: limit ?? 24,
      }),
    exportCapture: (captureId, destDir, includeAudio) =>
      call<ExportedCaptureFiles>("export_capture", {
        captureId,
        destDir,
        includeAudio,
      }),
    exportWorkspace: (workspaceId, destDir, includeAudio) =>
      call<WorkspaceExportReport>("export_workspace", {
        workspaceId,
        destDir,
        includeAudio,
      }),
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
    listUpcomingCalendar: (workspaceId, forceRefresh) =>
      call<UpcomingCalendarSnapshot>("list_upcoming_calendar", {
        workspaceId,
        forceRefresh: forceRefresh ?? false,
      }),
    setMatonApiKey: (apiKey) =>
      call<boolean>("set_maton_api_key", { apiKey }),
    clearMatonApiKey: () => call<boolean>("clear_maton_api_key"),
    upsertCalendarSource: (input) =>
      call<CalendarSourceConfig>("upsert_calendar_source", { input }),
    removeCalendarSource: (sourceId) =>
      call<void>("remove_calendar_source", { sourceId }),
    prepareCaptureFromEvent: (workspaceId, eventIdOrTitle, subArea) =>
      call<CaptureDetail>("prepare_capture_from_event", {
        workspaceId,
        eventIdOrTitle,
        subArea: subArea ?? null,
      }),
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
    listLlmProviders: () => call<LlmSettingsSnapshot>("list_llm_providers"),
    configureLlmProvider: (input) =>
      call<LlmProviderStatus>("configure_llm_provider", { input }),
    setLlmProviderApiKey: (providerId, apiKey) =>
      call<boolean>("set_llm_provider_api_key", { providerId, apiKey }),
    clearLlmProviderApiKey: (providerId) =>
      call<boolean>("clear_llm_provider_api_key", { providerId }),
    listPolishProfiles: (workspaceId) =>
      call<PolishProfileSummary[]>("list_polish_profiles", {
        workspaceId: workspaceId ?? null,
      }),
    createPolishProfile: (input) =>
      call<PolishProfileSummary>("create_polish_profile", { input }),
    updatePolishProfile: (input) =>
      call<PolishProfileSummary>("update_polish_profile", { input }),
    deletePolishProfile: (profileId) =>
      call<void>("delete_polish_profile", { profileId }),
    runPolishProfile: (request) =>
      call<RunPolishResult>("run_polish_profile", { request }),
    getTranscriptionEngineSnapshot: (workspaceId, captureId) =>
      call<TranscriptionEngineSnapshot>("get_transcription_engine_snapshot", {
        workspaceId,
        captureId: captureId ?? null,
      }),
    setWorkspaceTranscriptionSelection: (workspaceId, selection) =>
      call<TranscriptionTargetSelection>(
        "set_workspace_transcription_selection",
        { workspaceId, selection }
      ),
    setCaptureTranscriptionOverride: (captureId, selection) =>
      call<TranscriptionTargetSelection | null>(
        "set_capture_transcription_override",
        { captureId, selection }
      ),
    setCloudSttApiKey: (provider, apiKey) =>
      call<boolean>("set_cloud_stt_api_key", { provider, apiKey }),
    clearCloudSttApiKey: (provider) =>
      call<boolean>("clear_cloud_stt_api_key", { provider }),
    downloadSpeechModel: async (modelId, onProgress) => {
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<ModelDownloadProgress>(
          "vh://model-download-progress",
          (ev) => {
            if (ev.payload.modelId === modelId) {
              onProgress(ev.payload);
            }
          }
        );
      }
      try {
        return await call<DiscoveredSpeechModel>("download_speech_model", {
          modelId,
        });
      } finally {
        if (unlisten) unlisten();
      }
    },
    enqueueAndRunTranscription: (input) =>
      call<JobProcessOutcome>("enqueue_and_run_transcription", { input }),
    processNextTranscriptionJob: () =>
      call<JobProcessOutcome>("process_next_transcription_job"),
    listCaptureStreams: () =>
      call<DetectedAudioStream[]>("list_capture_streams"),
    inspectRecordingSetup: (workspaceId) =>
      call<RecordingSetupProposal>("inspect_recording_setup", { workspaceId }),
    getRecordingStatus: () =>
      call<RecordingSessionStatus>("get_recording_status"),
    startRecordingSession: (request) =>
      call<RecordingSessionStatus>("start_recording_session", { request }),
    pauseRecordingSession: () =>
      call<RecordingSessionStatus>("pause_recording_session"),
    resumeRecordingSession: () =>
      call<RecordingSessionStatus>("resume_recording_session"),
    stopRecordingSession: () =>
      call<StoppedRecordingResult>("stop_recording_session"),
    listSourceRules: (workspaceId) =>
      call<SourceRule[]>("list_source_rules", { workspaceId }),
    upsertSourceRule: (input) =>
      call<SourceRule>("upsert_source_rule", { input }),
    toggleSourceRule: (ruleId, enabled) =>
      call<SourceRule>("toggle_source_rule", { ruleId, enabled }),
    deleteSourceRule: (ruleId) =>
      call<void>("delete_source_rule", { ruleId }),
    getTelemetry: (workspaceId, activeModel) =>
      call<TelemetrySnapshot>("get_telemetry", {
        workspaceId,
        activeModel: activeModel ?? null,
      }),
    getHarnessMemorySnapshot: (workspaceId) =>
      call<HarnessMemorySnapshot>("get_harness_memory_snapshot", {
        workspaceId,
      }),
    listMemoryCards: (workspaceId) =>
      call<HarnessVocabEntry[]>("list_memory_cards", { workspaceId }),
    listHarnessVocab: (workspaceId) =>
      call<HarnessVocabEntry[]>("list_harness_vocab", { workspaceId }),
    confirmMemoryCard: (input) =>
      call<ConfirmMemoryCardResult>("confirm_memory_card", {
        input: {
          cardId: input.cardId,
          canonicalTerm: input.canonicalTerm ?? null,
          selfHeal: input.selfHeal ?? true,
        },
      }),
    ignoreMemoryCard: (cardId) =>
      call<HarnessVocabEntry>("ignore_memory_card", { cardId }),
    upsertHarnessVocab: (input) =>
      call<HarnessVocabEntry>("upsert_harness_vocab", {
        input: {
          id: input.id ?? null,
          workspaceId: input.workspaceId,
          wrongVariant: input.wrongVariant,
          canonicalTerm: input.canonicalTerm,
          status: input.status ?? "active",
        },
      }),
    deleteHarnessVocab: (vocabId) =>
      call<void>("delete_harness_vocab", { vocabId }),
    selfHealWorkspaceVocab: (vocabId) =>
      call<SelfHealReport>("self_heal_workspace_vocab", { vocabId }),
    revertTranscriptBlockHeal: (blockId, healId) =>
      call<TranscriptBlock>("revert_transcript_block_heal", {
        blockId,
        healId: healId ?? null,
      }),
    listWorkspaceContextSources: (workspaceId) =>
      call<WorkspaceContextSource[]>("list_workspace_context_sources", {
        workspaceId,
      }),
    addWorkspaceContextSource: (input) =>
      call<WorkspaceContextSource>("add_workspace_context_source", {
        input: {
          workspaceId: input.workspaceId,
          sourceKind: input.sourceKind,
          label: input.label ?? null,
          pathOrContent: input.pathOrContent,
          tokenBudget: input.tokenBudget ?? null,
        },
      }),
    toggleWorkspaceContextSource: (sourceId, enabled) =>
      call<WorkspaceContextSource>("toggle_workspace_context_source", {
        sourceId,
        enabled,
      }),
    removeWorkspaceContextSource: (sourceId) =>
      call<void>("remove_workspace_context_source", { sourceId }),
    assembleWorkspaceContext: (workspaceId) =>
      call<AssembledWorkspaceContext>("assemble_workspace_context", {
        workspaceId,
      }),
    getMcpConnectorStatus: () =>
      call<McpConnectorStatus>("get_mcp_connector_status"),
    installClaudeDesktopMcp: () =>
      call<McpConnectorStatus>("install_claude_desktop_mcp"),
    listCalendarView: (workspaceId, horizonDays, forceRefresh) =>
      call<UpcomingCalendarSnapshot>("list_calendar_view", {
        workspaceId,
        horizonDays: horizonDays ?? null,
        forceRefresh: forceRefresh ?? null,
      }),
    importIcsContent: (workspaceId, label, rawIcs) =>
      call<CalendarSourceConfig>("import_ics_content", {
        workspaceId,
        label: label ?? null,
        rawIcs,
      }),
    getTrackingSnapshot: (workspaceId, captureId) =>
      call<WorkspaceTrackingSnapshot>("get_tracking_snapshot", {
        workspaceId,
        captureId: captureId ?? null,
      }),
    updateTrackingSettings: (input) =>
      call<TrackingSettings>("update_tracking_settings", { input }),
    analyzeCaptureTranscript: (captureId, useLlm) =>
      call<WorkspaceTrackingSnapshot>("analyze_capture_transcript", {
        captureId,
        useLlm: useLlm ?? null,
      }),
    upsertProjectTrack: (
      workspaceId,
      name,
      status,
      progressPercent,
      latestOutcome
    ) =>
      call<ProjectTrackSummary>("upsert_project_track", {
        workspaceId,
        name,
        status,
        progressPercent,
        latestOutcome,
      }),
    deleteProjectTrack: (trackId) =>
      call<void>("delete_project_track", { trackId }),
    getCaptureWorkbenchPrefs: () =>
      call<CaptureWorkbenchPrefs>("get_capture_workbench_prefs"),
    updateCaptureWorkbenchPrefs: (prefs) =>
      call<CaptureWorkbenchPrefs>("update_capture_workbench_prefs", { prefs }),
    installNativeRuntime: () =>
      call<NativeRuntimeStatus>("install_native_runtime"),
    warmupTranscriptionModel: (workspaceId) =>
      call<NativeRuntimeStatus>("warmup_transcription_model", { workspaceId }),
    getNotionConfig: () => call<NotionConnectorConfig>("get_notion_config"),
    updateNotionConfig: (input) =>
      call<NotionConnectorConfig>("update_notion_config", { input }),
    setNotionApiKey: (apiKey) =>
      call<NotionConnectorConfig>("set_notion_api_key", { apiKey }),
    clearNotionApiKey: () =>
      call<NotionConnectorConfig>("clear_notion_api_key"),
    testNotionConnection: () =>
      call<NotionConnectionTestResult>("test_notion_connection"),
    exportCaptureToNotion: (captureId) =>
      call<NotionExportResult>("export_capture_to_notion", { captureId }),
    listAudioInputDevices: () =>
      call<AudioInputDevice[]>("list_audio_input_devices"),
    listAudioOutputDevices: () =>
      call<AudioOutputDevice[]>("list_audio_output_devices"),
    getVirtualOutputStatus: () =>
      call<VirtualOutputStatus>("get_virtual_output_status"),
    updateVirtualOutputConfig: (config) =>
      call<VirtualOutputStatus>("update_virtual_output_config", { config }),
    getSyncStatus: (workspaceId) =>
      call<SyncStatusSnapshot>("get_sync_status", { workspaceId }),
    configureSync: (input) =>
      call<SyncStatusSnapshot>("configure_sync", { input }),
    runSyncNow: (workspaceId) =>
      call<SyncRunReport>("run_sync_now", { workspaceId }),
    clearSyncKey: (workspaceId) =>
      call<SyncStatusSnapshot>("clear_sync_key", { workspaceId }),
    fetchSyncedAudioBlob: (captureId) =>
      call<SyncBlobFetchResult>("fetch_synced_audio_blob", { captureId }),
    subscribeSyncUpdated: async (onUpdated) => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen("vh://sync-updated", () => {
        onUpdated();
      });
      return () => {
        unlisten();
      };
    },
    setGoogleCalendarToken: (token) =>
      call<void>("set_google_calendar_token", { token }),
    clearGoogleCalendarToken: () => call<void>("clear_google_calendar_token"),
    setOutlookCalendarToken: (token) =>
      call<void>("set_outlook_calendar_token", { token }),
    clearOutlookCalendarToken: () => call<void>("clear_outlook_calendar_token"),
    getWorkspaceHub: (workspaceId) =>
      call<WorkspaceHubSnapshot>("get_workspace_hub", { workspaceId }),
    upsertPerson: (input) => call<PersonHubSummary>("upsert_person", { input }),
    upsertProject: (input) => call<ProjectHubSummary>("upsert_project", { input }),
    linkCaptureToProject: (captureId, projectId) =>
      call<void>("link_capture_to_project", { captureId, projectId }),
    upsertCommitment: (input) =>
      call<CommitmentItem>("upsert_commitment", { input }),
    updateCommitmentStatus: (commitmentId, status, newDeadlineAt) =>
      call<CommitmentItem>("update_commitment_status", {
        commitmentId,
        status,
        newDeadlineAt: newDeadlineAt ?? null,
      }),
    listCommitments: (workspaceId) =>
      call<CommitmentItem[]>("list_commitments", { workspaceId }),
    extractCommitmentsLocallyForCapture: (captureId) =>
      call<CommitmentItem[]>("extract_commitments_locally_for_capture", {
        captureId,
      }),
    getPrivateNote: (captureId) =>
      call<PrivateNoteRecord>("get_private_note", { captureId }),
    upsertPrivateNote: (captureId, contentMd) =>
      call<PrivateNoteRecord>("upsert_private_note", { captureId, contentMd }),
    generateClientRecap: (captureId) =>
      call<ClientRecapDraft>("generate_client_recap", { captureId }),
    getListenerConfig: () => call<ListenerConfig>("get_listener_config"),
    updateListenerConfig: (config) =>
      call<ListenerConfig>("update_listener_config", { config }),
    pollCallListener: (workspaceId) =>
      call<CallDetectionProposal | null>("poll_call_listener", { workspaceId }),
    sendDesktopNotification: (title, body) =>
      call<boolean>("send_desktop_notification", { title, body }),
    getLocalLlmStatus: () => call<LocalLlmStatusSnapshot>("get_local_llm_status"),
    updateLocalLlmConfig: (config) =>
      call<LocalLlmStatusSnapshot>("update_local_llm_config", { config }),
    applySetupProfile: (workspaceId, profile) =>
      call<LocalLlmStatusSnapshot>("apply_setup_profile", {
        workspaceId,
        profile,
      }),
    installLocalLlmRuntime: async (onProgress) => {
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<LocalLlmDownloadProgress>(
          "vh://local-llm-download-progress",
          (ev) => {
            onProgress(ev.payload);
          }
        );
      }
      try {
        return await call<LocalLlmStatusSnapshot>("install_local_llm_runtime");
      } finally {
        if (unlisten) unlisten();
      }
    },
    downloadLocalLlmModel: async (modelId, onProgress) => {
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<LocalLlmDownloadProgress>(
          "vh://local-llm-download-progress",
          (ev) => {
            onProgress(ev.payload);
          }
        );
      }
      try {
        return await call<LocalLlmStatusSnapshot>("download_local_llm_model", {
          modelId,
        });
      } finally {
        if (unlisten) unlisten();
      }
    },
    pseudonymizeCaptureForHandoff: (captureId, knownNames) =>
      call<PseudonymizeResult>("pseudonymize_capture_for_handoff", {
        captureId,
        knownNames: knownNames ?? null,
      }),
    checkForAppUpdate: () => call<AppUpdateInfo>("check_for_app_update"),
    downloadAppUpdateAsset: async (info, onProgress) => {
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<UpdateDownloadProgress>(
          "vh://update-download-progress",
          (ev) => {
            onProgress(ev.payload);
          }
        );
      }
      try {
        return await call<DownloadedUpdateBundle>("download_app_update_asset", {
          info,
        });
      } finally {
        if (unlisten) unlisten();
      }
    },
    applyAndRelaunchAppUpdate: async (info, onProgress) => {
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<UpdateDownloadProgress>(
          "vh://update-download-progress",
          (ev) => {
            onProgress(ev.payload);
          }
        );
      }
      try {
        return await call<ApplyUpdateOutcome>("apply_and_relaunch_app_update", {
          info,
        });
      } finally {
        if (unlisten) unlisten();
      }
    },
    getRitualReviewConfig: () =>
      call<RitualAndReviewConfig>("get_ritual_review_config"),
    updateRitualReviewConfig: (config) =>
      call<RitualAndReviewConfig>("update_ritual_review_config", { config }),
    getWeeklyReview: (workspaceId, periodDays) =>
      call<WeeklyReviewSnapshot>("get_weekly_review", {
        workspaceId,
        periodDays: periodDays ?? 7,
      }),
    submitRitualDump: (workspaceId, kind, rawText, captureId) =>
      call<SubmitRitualResult>("submit_ritual_dump", {
        workspaceId,
        kind,
        rawText,
        captureId: captureId ?? null,
      }),
    listRitualEntries: (workspaceId, limit) =>
      call<RitualEntryRecord[]>("list_ritual_entries", {
        workspaceId,
        limit: limit ?? 20,
      }),
    pushCommitmentToCalendar: (commitmentId, preferredProvider) =>
      call<CalendarDeadlinePushResult>("push_commitment_to_calendar", {
        commitmentId,
        preferredProvider: preferredProvider ?? null,
      }),
    setGithubContextToken: (token) =>
      call<void>("set_github_context_token", { token }),
    clearGithubContextToken: () => call<void>("clear_github_context_token"),
    getGithubContextSnapshot: (workspaceId) =>
      call<GitHubContextSnapshot>("get_github_context_snapshot", { workspaceId }),
    linkGithubRepo: (workspaceId, ownerRepo, projectId) =>
      call<LinkedGitHubRepo>("link_github_repo", {
        workspaceId,
        ownerRepo,
        projectId: projectId ?? null,
      }),
    unlinkGithubRepo: (repoId) =>
      call<void>("unlink_github_repo", { repoId }),
    syncGithubRepo: (workspaceId, repoId) =>
      call<GitHubCachedItem[]>("sync_github_repo", { workspaceId, repoId }),
    matchLiveContextForText: (
      workspaceId,
      text,
      activeAttendees,
      currentUserLogin,
      excludeCaptureId
    ) =>
      call<LiveContextCard[]>("match_live_context_for_text", {
        workspaceId,
        text,
        activeAttendees: activeAttendees ?? [],
        currentUserLogin: currentUserLogin ?? null,
        excludeCaptureId: excludeCaptureId ?? null,
      }),
    getVoiceyPrefs: () => call<VoiceyCompanionPrefs>("get_voicey_prefs"),
    updateVoiceyPrefs: (prefs) =>
      call<VoiceyCompanionPrefs>("update_voicey_prefs", { prefs }),
    updateCaptureMeetingNotes: (captureId, contentMd) =>
      call<CaptureDetail>("update_capture_meeting_notes", {
        captureId,
        contentMd,
      }),
    snapshotPreMeetingNotes: (captureId) =>
      call<void>("snapshot_pre_meeting_notes", { captureId }),
    pasteDictatedText: (text, style) =>
      call<DictationPasteResult>("paste_dictated_text", {
        text,
        style: style ?? null,
      }),
    getWaylandDictateKeybindSnippets: () =>
      call<WaylandKeybindSnippets>("get_wayland_dictate_keybind_snippets"),
    listHarnessSkills: (workspaceId, statusFilter) =>
      call<HarnessSkillsSnapshot>("list_harness_skills", {
        workspaceId,
        statusFilter: statusFilter ?? null,
      }),
    updateSkillsPrefs: (prefs) =>
      call<SkillsPrefs>("update_skills_prefs", { prefs }),
    upsertHarnessSkill: (input) =>
      call<HarnessSkill>("upsert_harness_skill", { input }),
    setHarnessSkillStatus: (skillId, status, pinned) =>
      call<HarnessSkill>("set_harness_skill_status", {
        skillId,
        status,
        pinned: pinned ?? null,
      }),
    deleteHarnessSkill: (skillId) =>
      call<void>("delete_harness_skill", { skillId }),
    rollbackHarnessSkill: (skillId) =>
      call<HarnessSkill>("rollback_harness_skill", { skillId }),
    mineHarnessSkills: (workspaceId) =>
      call<SkillMiningReport>("mine_harness_skills", { workspaceId }),
    compactHarnessSkills: (workspaceId) =>
      call<SkillCompactionReport>("compact_harness_skills", { workspaceId }),
    recordSkillFeedback: (skillId, captureId, stage, feedback) =>
      call<HarnessSkill>("record_skill_feedback", {
        skillId,
        captureId,
        stage,
        feedback,
      }),
    applySkillGlossaryToCapture: (captureId) =>
      call<SkillGlossaryApplyReport>("apply_skill_glossary_to_capture", {
        captureId,
      }),
    testMatchSkillsForCapture: (captureId) =>
      call<MatchedSkill[]>("test_match_skills_for_capture", { captureId }),
    exportSkillMarkdown: (skillId) =>
      call<string>("export_skill_markdown", { skillId }),
    importSkillMarkdown: (workspaceId, rawMd) =>
      call<HarnessSkill>("import_skill_markdown", { workspaceId, rawMd }),
    refineHarnessSkillLlm: (skillId) =>
      call<HarnessSkill>("refine_harness_skill_llm", { skillId }),
    refreshProjectRollingBrief: (projectId) =>
      call<ProjectHubSummary>("refresh_project_rolling_brief", { projectId }),
    autoTagAndClassifyCapture: (captureId) =>
      call<AutoTagClassificationReport>("auto_tag_and_classify_capture", {
        captureId,
      }),
    buildNotionReadyMarkdown: (captureId) =>
      call<NotionReadyExport>("build_notion_ready_markdown", { captureId }),
    setTrayRecordingState: (state) =>
      call<void>("set_tray_recording_state", { state }),
    subscribeGlobalTriggers: async (handlers) => {
      const { listen } = await import("@tauri-apps/api/event");
      const [unlistenDictate, unlistenRecording, unlistenCancel] =
        await Promise.all([
          listen("vh://global-dictate-toggle", () => {
            handlers.onToggleDictate();
          }),
          listen("vh://global-recording-toggle", () => {
            handlers.onToggleRecording();
          }),
          listen("vh://global-recording-cancel", () => {
            handlers.onCancel();
          }),
        ]);
      return () => {
        unlistenDictate();
        unlistenRecording();
        unlistenCancel();
      };
    },
    syncCompanionPill: (visible) =>
      call<void>("sync_companion_pill", { visible }),
    openLiveScratchpad: () => call<void>("open_live_scratchpad"),
    hideLiveScratchpad: () => call<void>("hide_live_scratchpad"),
    publishCompanionState: (payload) =>
      call<void>("publish_companion_state", { payload }),
    getCompanionState: () =>
      call<CompanionStatePayload | null>("get_companion_state"),
    dispatchCompanionAction: (action) =>
      call<void>("dispatch_companion_action", { action }),
    subscribeCompanionState: async (onState) => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<CompanionStatePayload>(
        "vh://companion-state",
        (ev) => {
          onState(ev.payload);
        }
      );
      return () => {
        unlisten();
      };
    },
    subscribeCompanionActions: async (onAction) => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<CompanionActionPayload>(
        "vh://companion-action",
        (ev) => {
          onAction(ev.payload);
        }
      );
      return () => {
        unlisten();
      };
    },
  };
}

// ============================================================================
// Stateful In-Memory Adapter (for Vitest Seam 4 & Standalone Vite Preview)
// ============================================================================

export interface MockCalendarFixtureEvent {
  externalId: string;
  title: string;
  timeLabel: string;
  dayGroup: "Today" | "Tomorrow" | (string & {});
  suggestedSubArea?: string | null;
}

export interface MockMediaFixtureConfig {
  fileSizeBytes?: number;
  durationMs?: number;
  audioTracks?: ProbedAudioTrack[];
}

export interface MockLlmResponseFixture {
  summary: string;
  contentMd: string;
  tasks?: ExtractedPolishTask[];
  tokensUsed?: number;
}

export interface RecordedPolishPromptCall {
  captureId: string;
  profileId: string;
  providerId: string;
  model: string;
  userPrompt: string;
}

export interface MockRepoFixtureConfig {
  reachable?: boolean;
  branch?: string | null;
  commits?: string[];
  glossaryMd?: string | null;
  readmeMd?: string | null;
}

export interface InMemoryVhStore extends VhIpcClient {
  reset(): void;
  simulateExternalThemeCssWrite(newCss: string): void;
  simulateCalendarOffline(offline: boolean): void;
  setMockMatonEvents(events: MockCalendarFixtureEvent[]): void;
  setMockIcsFeedEvents(
    endpointOrPath: string,
    events: MockCalendarFixtureEvent[]
  ): void;
  registerMockMediaFixture(path: string, config: MockMediaFixtureConfig): void;
  registerMockRepoFixture(path: string, config: MockRepoFixtureConfig): void;
  enqueueMockLlmResponse(fixture: MockLlmResponseFixture): void;
  getRecordedPolishPrompts(): RecordedPolishPromptCall[];
  setMockHardwareProfile(profile: HardwareProfile): void;
  setMockRecordingActive(active: boolean): void;
  setMockDetectedStreams(streams: DetectedAudioStream[]): void;
  advanceMockRecordingClock(
    deltaMs: number,
    micLevel?: number,
    appLevel?: number
  ): void;
}

const DEFAULT_MATON_ENDPOINT =
  "https://gateway.maton.ai/google-calendar/calendar/v3/calendars/primary/events";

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

function defaultLabelForProvider(provider: CalendarProviderKind): string {
  if (provider === "maton_google") return "Maton AI · Google Calendar";
  if (provider === "google_calendar") return "Google Calendar";
  if (provider === "outlook_calendar") return "Outlook Calendar";
  if (provider === "ics_file") return "Local .ics schedule";
  return "ICS feed";
}

export function interpolateWordAnchors(
  text: string,
  startMs: number,
  endMs: number
): WordAnchor[] {
  const tokens = text.trim().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) return [];
  const safeEnd = Math.max(startMs, endMs);
  const spanMs = safeEnd - startMs;
  const weights = tokens.map((t) => Math.max(1, Array.from(t).length));
  const totalWeight = Math.max(
    1,
    weights.reduce((acc, w) => acc + w, 0)
  );

  const out: WordAnchor[] = [];
  let cumWeight = 0;
  let prevEnd = startMs;
  for (let i = 0; i < tokens.length; i += 1) {
    const wStart = prevEnd;
    cumWeight += weights[i];
    const rawEnd =
      i + 1 === tokens.length
        ? safeEnd
        : startMs + Math.round((spanMs * cumWeight) / totalWeight);
    const wEnd = Math.min(safeEnd, Math.max(wStart, rawEnd));
    prevEnd = wEnd;
    out.push({ text: tokens[i], startMs: wStart, endMs: wEnd });
  }
  return out;
}

function slugifyTitle(title: string, fallbackId: string): string {
  const slug = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 56);
  return slug || fallbackId;
}

function renderCaptureMarkdownInMemory(
  cap: CaptureDetail,
  audioFile: string | null
): string {
  const lines: string[] = [];
  lines.push("---");
  lines.push(`id: "${cap.id}"`);
  lines.push(`title: "${cap.title}"`);
  lines.push(`capture_kind: "${cap.captureKind}"`);
  lines.push(`area: "${cap.area}"`);
  if (cap.subArea) lines.push(`sub_area: "${cap.subArea}"`);
  if (cap.folder) lines.push(`folder: "${cap.folder}"`);
  lines.push(`pinned: ${cap.pinned}`);
  lines.push(`duration_ms: ${cap.durationMs}`);
  if (audioFile) lines.push(`bundled_audio: "${audioFile}"`);
  lines.push("---", "");
  lines.push(`# ${cap.title}`, "");
  if (cap.tags.length > 0) {
    lines.push(`- **Tags:** ${cap.tags.map((t) => `#${t}`).join(" ")}`);
  }
  if (audioFile) {
    lines.push(`- **Audio File:** \`${audioFile}\``);
  }
  lines.push("");

  if (cap.captureKind === "Capture-Meeting" && cap.speakers.length > 0) {
    lines.push("## Speakers", "");
    for (const spk of cap.speakers) {
      lines.push(
        `- **${spk.name}** — ${spk.sharePct}% (${formatDurationMs(spk.talkMs)})`
      );
    }
    lines.push("");
  }

  lines.push("## Transcript", "");
  for (const blk of cap.blocks) {
    const range = `[${formatDurationMs(blk.startMs)} – ${formatDurationMs(blk.endMs)}]`;
    if (cap.captureKind === "Capture-Meeting") {
      const spkName =
        cap.speakers.find((s) => s.id === blk.speakerId)?.name ?? "Speaker";
      lines.push(`### ${range} ${spkName}`, "", blk.text, "");
    } else {
      lines.push(`**${range}** ${blk.text}`, "");
    }
    if (blk.editorNote) {
      lines.push(`> **Editor Note:** ${blk.editorNote}`, "");
    }
  }

  if (cap.polishOutputs.length > 0) {
    lines.push("## Polish Outputs", "");
    for (const po of cap.polishOutputs) {
      lines.push(
        `### ${po.profileName} (v${po.versionNum} · ${po.model} · ${po.tokensUsed} tok)`,
        "",
        po.summary,
        "",
        po.contentMd,
        ""
      );
    }
  }

  if (cap.tasks.length > 0) {
    lines.push("## Tasks", "");
    for (const task of cap.tasks) {
      lines.push(
        `- [${task.done ? "x" : " "}] [${formatDurationMs(task.sourceMs)}] ${task.text}`
      );
    }
    lines.push("");
  }

  return lines.join("\n");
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

function defaultSourceRulesForWorkspace(workspaceId: string): SourceRule[] {
  const ts = "2026-12-15T10:00:00Z";
  return [
    {
      id: `${workspaceId}-sr-discord-portal`,
      workspaceId,
      matchPattern: "com.discordapp.Discord",
      matchField: "portal.app_id",
      targetArea: "Conversations",
      targetSubArea: null,
      captureKind: "Capture-Meeting",
      enabled: true,
      priority: 100,
      createdAt: ts,
    },
    {
      id: `${workspaceId}-sr-discord-bin`,
      workspaceId,
      matchPattern: "discord",
      matchField: "binary",
      targetArea: "Conversations",
      targetSubArea: null,
      captureKind: "Capture-Meeting",
      enabled: true,
      priority: 95,
      createdAt: ts,
    },
    {
      id: `${workspaceId}-sr-brave-portal`,
      workspaceId,
      matchPattern: "com.brave.Browser",
      matchField: "portal.app_id",
      targetArea: "Meetings",
      targetSubArea: "Work",
      captureKind: "Capture-Meeting",
      enabled: true,
      priority: 65,
      createdAt: ts,
    },
    {
      id: `${workspaceId}-sr-brave-bin`,
      workspaceId,
      matchPattern: "brave",
      matchField: "binary",
      targetArea: "Meetings",
      targetSubArea: "Work",
      captureKind: "Capture-Meeting",
      enabled: true,
      priority: 60,
      createdAt: ts,
    },
    {
      id: `${workspaceId}-sr-chrome-bin`,
      workspaceId,
      matchPattern: "chrome",
      matchField: "binary",
      targetArea: "Meetings",
      targetSubArea: "Work",
      captureKind: "Capture-Meeting",
      enabled: true,
      priority: 50,
      createdAt: ts,
    },
  ];
}

function normalizeBinaryBasename(raw: string): string {
  const parts = raw.trim().split(/[/\\]/);
  const base = (parts[parts.length - 1] ?? raw).replace(/\.exe$/i, "");
  return base.trim().toLowerCase();
}

function prioritizeDetectedStreamsInMemory(
  streams: DetectedAudioStream[]
): DetectedAudioStream[] {
  const rank = (s: DetectedAudioStream): number => {
    if (s.hasActiveOutput && s.hasActiveMic) return 0;
    if (s.hasActiveOutput) return 1;
    if (s.hasActiveMic) return 2;
    return 3;
  };
  return [...streams].sort((a, b) => {
    const rDiff = rank(a) - rank(b);
    if (rDiff !== 0) return rDiff;
    return a.displayName.localeCompare(b.displayName);
  });
}

function matchStreamsWithSourceRulesInMemory(
  streams: DetectedAudioStream[],
  rules: SourceRule[]
): SourceRuleMatchResult | null {
  const prioritized = prioritizeDetectedStreamsInMemory(streams);
  const enabledRules = [...rules]
    .filter((r) => r.enabled)
    .sort((a, b) => b.priority - a.priority);
  if (prioritized.length === 0 || enabledRules.length === 0) return null;

  const patternMatches = (pat: string, cand: string): boolean => {
    const p = pat.trim().toLowerCase();
    const c = cand.trim().toLowerCase();
    if (!p || !c) return false;
    return p.endsWith("*") ? c.startsWith(p.slice(0, -1)) : p === c;
  };

  const formatLabel = (
    name: string,
    area: Area,
    sub: string | null
  ): string => (sub ? `${name} -> ${area} / ${sub}` : `${name} -> ${area}`);

  for (const stream of prioritized) {
    if (!stream.hasActiveOutput && !stream.hasActiveMic) continue;

    if (stream.portalAppId) {
      for (const rule of enabledRules) {
        if (
          (rule.matchField === "portal.app_id" || rule.matchField === "any") &&
          patternMatches(rule.matchPattern, stream.portalAppId)
        ) {
          return {
            rule,
            matchedStream: stream,
            matchedOnField: "portal.app_id",
            ruleLabel: formatLabel(
              stream.displayName,
              rule.targetArea,
              rule.targetSubArea
            ),
          };
        }
      }
    }

    if (stream.applicationId) {
      for (const rule of enabledRules) {
        if (
          (rule.matchField === "application.id" || rule.matchField === "any") &&
          patternMatches(rule.matchPattern, stream.applicationId)
        ) {
          return {
            rule,
            matchedStream: stream,
            matchedOnField: "application.id",
            ruleLabel: formatLabel(
              stream.displayName,
              rule.targetArea,
              rule.targetSubArea
            ),
          };
        }
      }
    }

    if (stream.binaryName) {
      const normBin = normalizeBinaryBasename(stream.binaryName);
      for (const rule of enabledRules) {
        if (rule.matchField === "binary" || rule.matchField === "any") {
          const normPat = normalizeBinaryBasename(rule.matchPattern);
          if (patternMatches(normPat, normBin)) {
            return {
              rule,
              matchedStream: stream,
              matchedOnField: "binary",
              ruleLabel: formatLabel(
                stream.displayName,
                rule.targetArea,
                rule.targetSubArea
              ),
            };
          }
        }
      }
    }
  }

  return null;
}

const IDLE_RECORDING_STATUS: RecordingSessionStatus = {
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

export function createInMemoryIpcClient(): InMemoryVhStore {
  let workspaces: WorkspaceSummary[] = [];
  let activeWorkspaceId = "ws-engineering";
  let captures: CaptureDetail[] = [];
  let polishProfiles: PolishProfileSummary[] = [];
  let retentionByWorkspace = new Map<string, AreaRetentionPolicy[]>();
  let sourceRulesByWorkspace = new Map<string, SourceRule[]>();
  let mockDetectedStreams: DetectedAudioStream[] = [];
  let recordingStatus: RecordingSessionStatus = { ...IDLE_RECORDING_STATUS };
  let recordingAccumulatedMs = 0;
  let recordingResumedAtWallMs: number | null = null;
  let recordingPreparedCaptureId: string | null = null;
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
  let matonApiKeySecret: string | null = null;
  let llmProviders: LlmProviderStatus[] = [];
  const llmApiKeys = new Map<string, string>();
  let activePolishProviderId: string | null = null;
  let activePolishModel: string | null = null;
  const mockLlmQueue: MockLlmResponseFixture[] = [];
  const recordedPolishPrompts: RecordedPolishPromptCall[] = [];
  let calendarOffline = false;
  let calendarSources: CalendarSourceConfig[] = [];
  let calendarCacheByWorkspace = new Map<string, UpcomingCalendarEvent[]>();
  let mockMatonEvents: MockCalendarFixtureEvent[] = [];
  const mockIcsFeeds = new Map<string, MockCalendarFixtureEvent[]>();
  const cssListeners = new Set<(css: string) => void>();
  let mockHardwareProfile: HardwareProfile = {
    cpuModel: "AMD Ryzen 7 7800X3D",
    logicalCores: 16,
    availableRamMib: 32_768,
    totalRamMib: 65_536,
    hasAvx2: true,
    hasAvx512: true,
    hasVulkan: true,
    vulkanDeviceName: "AMD Radeon (Vulkan)",
  };
  let mockRecordingActive = false;
  let mockModels: DiscoveredSpeechModel[] = [];
  let mockLoadedBackend: string | null = null;
  let mockLoadedModelPath: string | null = null;
  let workspaceTranscriptionDefaults = new Map<
    string,
    TranscriptionTargetSelection
  >();
  let captureTranscriptionOverrides = new Map<
    string,
    TranscriptionTargetSelection
  >();
  let cloudApiKeys = new Map<CloudSttProvider, string>();
  let transcriptionJobs: TranscriptionJobSummary[] = [];
  let lastTranscriptionTelemetry: {
    activeModel: string;
    cpuRtfLabel: string;
  } | null = null;
  let harnessVocabEntries: HarnessVocabEntry[] = [];
  let workspaceContextSources: WorkspaceContextSource[] = [];
  const mockRepoFixtures = new Map<string, MockRepoFixtureConfig>();
  const importedIcsBySourceId = new Map<string, UpcomingCalendarEvent[]>();
  let mcpInstalled = false;
  let trackingSettingsByWorkspace = new Map<string, TrackingSettings>();
  let captureInsightsByCaptureId = new Map<string, CaptureAnalysisInsight>();
  let projectTracksByWorkspace = new Map<string, ProjectTrackSummary[]>();
  let captureWorkbenchPrefs: CaptureWorkbenchPrefs = {
    autoMeetingMonitor: false,
    autoStartOnRuleMatch: false,
    copyDictationToClipboard: false,
    preferredMicDeviceId: null,
    autoWrapMeetings: true,
    minimizeToTrayOnClose: true,
    launchAtLogin: false,
    autoTagOnTranscribe: true,
    companionPillEnabled: true,
  };
  let mockNotionConfig: NotionConnectorConfig = {
    parentKind: "page",
    parentId: "",
    apiBaseUrl: null,
    hasApiKey: false,
    titleProperty: "Name",
    includeTranscript: true,
  };
  let googleCalendarTokenSecret: string | null = null;
  let outlookCalendarTokenSecret: string | null = null;
  const mockInputDevices: AudioInputDevice[] = [
    {
      id: "default",
      name: "System Default",
      description: "Follows active desktop microphone",
      isDefault: true,
    },
    {
      id: "alsa_input.usb-Shure_MV7-00.mono-fallback",
      name: "Shure MV7 USB Microphone",
      description: "USB Audio · Mono 48 kHz",
      isDefault: false,
    },
    {
      id: "alsa_input.pci-0000_00_1f.3.analog-stereo",
      name: "Built-in Laptop Array Mic",
      description: "PipeWire Analog Stereo",
      isDefault: false,
    },
  ];
  const mockOutputDevices: AudioOutputDevice[] = [
    {
      id: "default",
      name: "Follow System Default",
      description: "Routes passthrough to active desktop speakers or headphones",
      isDefault: true,
      isVirtual: false,
    },
    {
      id: "alsa_output.usb-studio-headphones",
      name: "USB-C Studio Headphones",
      description: "USB Audio · Stereo 48 kHz",
      isDefault: false,
      isVirtual: false,
    },
    {
      id: "alsa_output.pci-desktop-monitors",
      name: "Desktop Monitors",
      description: "Line Out · Stereo 48 kHz",
      isDefault: false,
      isVirtual: false,
    },
  ];
  let mockVirtualOutputConfig: VirtualOutputConfig = {
    enabled: false,
    passthroughSinkId: null,
    autoTapOnRecord: true,
  };
  const buildMockVirtualOutputStatus = (): VirtualOutputStatus => {
    const req = mockVirtualOutputConfig.passthroughSinkId;
    const matched = req ? mockOutputDevices.find((d) => d.id === req) : null;
    return {
      enabled: mockVirtualOutputConfig.enabled,
      active: mockVirtualOutputConfig.enabled,
      deviceName: "Voice Harness Output",
      nodeName: "voice-harness-output",
      passthroughSinkId: req,
      effectivePassthroughId: matched?.id ?? "default",
      effectivePassthroughLabel: matched?.name ?? "Follow System Default",
      autoTapOnRecord: mockVirtualOutputConfig.autoTapOnRecord,
      liveSignalLevel: mockVirtualOutputConfig.enabled ? 0.34 : 0,
      hasActiveSignal: mockVirtualOutputConfig.enabled,
      estimatedLatencyMs: 5.33,
      failoverNotice:
        req && !matched
          ? `Previous output '${req}' disconnected — following System Default.`
          : null,
      platformMode: "pipewire_virtual_sink",
      platformNote:
        "Select 'Voice Harness Output' in Google Meet, Teams Web, Discord, or Zoom for clean Track 1 capture with low-latency passthrough to your real output.",
    };
  };
  let mockSyncState: {
    configured: boolean;
    enabled: boolean;
    hasSyncKey: boolean;
    workspaceUuid: string | null;
    syncFolder: string;
    includePrivateNotes: boolean;
    audioBlobPolicy: SyncAudioBlobPolicy;
    autoWatch: boolean;
    lastSyncAt: string | null;
    lastPushedOps: number;
    lastPulledOps: number;
  } = {
    configured: false,
    enabled: false,
    hasSyncKey: false,
    workspaceUuid: null,
    syncFolder: "",
    includePrivateNotes: false,
    audioBlobPolicy: "text_and_context_only",
    autoWatch: true,
    lastSyncAt: null,
    lastPushedOps: 0,
    lastPulledOps: 0,
  };
  const syncListeners = new Set<() => void>();
  const buildMockSyncStatus = (): SyncStatusSnapshot => ({
    configured: mockSyncState.configured,
    enabled: mockSyncState.enabled,
    hasSyncKey: mockSyncState.hasSyncKey,
    workspaceUuid: mockSyncState.workspaceUuid,
    syncFolder: mockSyncState.syncFolder,
    deviceId: "dev-preview-linux",
    deviceName: "Preview Workstation",
    includePrivateNotes: mockSyncState.includePrivateNotes,
    audioBlobPolicy: mockSyncState.audioBlobPolicy,
    autoWatch: mockSyncState.autoWatch,
    peers: mockSyncState.configured
      ? [
          {
            deviceId: "dev-laptop-01",
            lastHlcWallMs: Date.now() - 120_000,
            segmentCount: 3,
            lastSeenAt: new Date(Date.now() - 120_000).toISOString(),
          },
        ]
      : [],
    lastSyncAt: mockSyncState.lastSyncAt,
    lastPushedOps: mockSyncState.lastPushedOps,
    lastPulledOps: mockSyncState.lastPulledOps,
    localBlobCount:
      mockSyncState.audioBlobPolicy === "text_and_context_only" ? 0 : 2,
    remoteBlobCount:
      mockSyncState.audioBlobPolicy === "text_and_context_only" ? 0 : 2,
    lastError: null,
  });
  const mockCustomProjects = new Map<
    string,
    { id: string; workspaceId: string; name: string; description: string; status: string; rollingBrief: string; updatedAt: string }
  >();
  const mockCustomPersons = new Map<
    string,
    { id: string; workspaceId: string; name: string; email: string | null; roleOrOrg: string; notes: string; firstSeenAt: string; lastSeenAt: string }
  >();
  const mockCaptureProjectLinks = new Map<string, Set<string>>();
  const mockPrivateNotes = new Map<string, PrivateNoteRecord>();
  let mockCommitments: CommitmentItem[] = [
    {
      id: "cmt-seed-1",
      workspaceId: "ws-engineering",
      captureId: "cap-standup",
      captureTitle: "PipeWire Audio Routing Sync",
      projectId: "prj-auto-pipewire",
      projectName: "PipeWire Audio",
      personId: "per-auto-lea-weber",
      personName: "Lea Weber",
      direction: "i_owe",
      text: "Send revised PipeWire routing spec & latency benchmark by Thursday",
      ownerName: "You",
      evidenceQuote: "I will send the revised PipeWire routing spec by Thursday.",
      sourceMs: 42_000,
      deadlineAt: new Date(Date.now() + 86_400_000).toISOString(),
      status: "open",
      timesDeferred: 0,
      confirmed: true,
      createdAt: new Date(Date.now() - 86_400_000).toISOString(),
      updatedAt: new Date(Date.now() - 3_600_000).toISOString(),
    },
    {
      id: "cmt-seed-2",
      workspaceId: "ws-engineering",
      captureId: "cap-standup",
      captureTitle: "PipeWire Audio Routing Sync",
      projectId: "prj-auto-pipewire",
      projectName: "PipeWire Audio",
      personId: "per-auto-lea-weber",
      personName: "Lea Weber",
      direction: "they_owe",
      text: "Share signed DPA & Vulkan QA device checklist",
      ownerName: "Lea Weber",
      evidenceQuote: "Lea will share the signed DPA and Vulkan QA checklist.",
      sourceMs: 95_000,
      deadlineAt: new Date(Date.now() - 43_200_000).toISOString(),
      status: "open",
      timesDeferred: 2,
      confirmed: true,
      createdAt: new Date(Date.now() - 259_200_000).toISOString(),
      updatedAt: new Date(Date.now() - 43_200_000).toISOString(),
    },
  ];
  let mockListenerConfig: ListenerConfig = {
    mode: "notify",
    monitorMicStreams: true,
    monitorCameraV4l2: true,
    minCaptureSeconds: 30,
    autoRecordCountdownSecs: 5,
    autoStopCountdownSecs: 9,
    desktopNotificationsEnabled: true,
    ignoredApps: ["spotify", "vlc", "mpv", "rhythmbox", "firefox-media"],
  };
  let mockSidecarInstalled = false;
  let mockLocalLlmConfig: LocalLlmConfig = {
    enabled: true,
    setupProfile: "local_only",
    selectedModelId: "qwen3.5-9b-q4km",
    preferGpuVulkan: true,
    ctxSize: 16384,
    sidecarBinaryOverride: null,
    pseudonymizeExternalHandoff: true,
  };
  let mockLocalLlmCatalog: CuratedLocalLlmModel[] = [
    {
      id: "gemma-4-e4b-it-q4km",
      displayName: "Gemma 4 E4B Instruct",
      tier: "tier1_cpu",
      role: "chat",
      quantization: "Q4_K_M",
      sizeMib: 5100,
      recommendedRamGb: 8,
      contextWindow: 131072,
      germanQualityNote: "Apache 2.0 · DE+EN · Compact German prose & notes",
      downloadUrl: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/gemma-4-E4B-it-Q4_K_M.gguf",
      filename: "gemma-4-E4B-it-Q4_K_M.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "qwen3.5-4b-q4km",
      displayName: "Qwen 3.5 4B",
      tier: "tier1_cpu",
      role: "chat",
      quantization: "Q4_K_M",
      sizeMib: 2806,
      recommendedRamGb: 8,
      contextWindow: 262144,
      germanQualityNote: "Apache 2.0 · DE+EN · Fast CPU laptop preset",
      downloadUrl: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
      filename: "Qwen3.5-4B-Q4_K_M.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "qwen3.5-9b-q4km",
      displayName: "Qwen 3.5 9B",
      tier: "tier2_igpu_mac",
      role: "chat",
      quantization: "Q4_K_M",
      sizeMib: 5816,
      recommendedRamGb: 16,
      contextWindow: 262144,
      germanQualityNote: "Apache 2.0 · DE+EN · Hybrid DeltaNet for long meetings",
      downloadUrl: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf",
      filename: "Qwen3.5-9B-Q4_K_M.gguf",
      installed: true,
      localPath: "~/.local/share/voice-harness/models/llm/Qwen3.5-9B-Q4_K_M.gguf",
    },
    {
      id: "gemma-4-12b-it-q4km",
      displayName: "Gemma 4 12B Instruct",
      tier: "tier2_igpu_mac",
      role: "chat",
      quantization: "Q4_0",
      sizeMib: 7393,
      recommendedRamGb: 16,
      contextWindow: 256000,
      germanQualityNote: "Apache 2.0 · DE+EN · High German prose fidelity",
      downloadUrl: "https://huggingface.co/ggml-org/gemma-4-12B-it-GGUF/resolve/main/gemma-4-12B-it-Q4_0.gguf",
      filename: "gemma-4-12B-it-Q4_0.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "gemma-4-26b-a4b-it-q4km",
      displayName: "Gemma 4 26B-A4B MoE",
      tier: "tier3_gpu",
      role: "chat",
      quantization: "UD-Q4_K_M",
      sizeMib: 17306,
      recommendedRamGb: 24,
      contextWindow: 256000,
      germanQualityNote: "Apache 2.0 · DE+EN · Fast sparse MoE throughput",
      downloadUrl: "https://huggingface.co/unsloth/gemma-4-26B-A4B-it-GGUF/resolve/main/gemma-4-26B-A4B-it-UD-Q4_K_M.gguf",
      filename: "gemma-4-26B-A4B-it-UD-Q4_K_M.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "muse-glimmer-1.5-30b-q4",
      displayName: "Meta Muse Glimmer 1.5 (30B)",
      tier: "tier3_gpu",
      role: "chat",
      quantization: "UD-Q4_K_XL",
      sizeMib: 16080,
      recommendedRamGb: 24,
      contextWindow: 1000000,
      germanQualityNote: "Apache 2.0 · 1M context · Agentic & long-term memory",
      downloadUrl: "https://huggingface.co/unsloth/Muse-Glimmer-1.5-30B-GGUF/resolve/main/Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf",
      filename: "Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "qwen3.8-27b-q4km",
      displayName: "Qwen 3.8 27B",
      tier: "tier3_gpu",
      role: "chat",
      quantization: "UD-Q4_K_M",
      sizeMib: 17000,
      recommendedRamGb: 32,
      contextWindow: 262144,
      germanQualityNote: "Apache 2.0 · DE+EN · Deep synthesis & commitments",
      downloadUrl: "https://huggingface.co/unsloth/Qwen3.8-27B-GGUF/resolve/main/Qwen3.8-27B-UD-Q4_K_M.gguf",
      filename: "Qwen3.8-27B-UD-Q4_K_M.gguf",
      installed: false,
      localPath: null,
    },
    {
      id: "qwen3-embedding-0.6b-q8",
      displayName: "Qwen 3 Embedding 0.6B",
      tier: "embedding",
      role: "embedding",
      quantization: "Q8_0",
      sizeMib: 640,
      recommendedRamGb: 8,
      contextWindow: 32768,
      germanQualityNote: "Apache 2.0 · DE+EN · Multilingual clustering & search",
      downloadUrl: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/resolve/main/Qwen3-Embedding-0.6B-Q8_0.gguf",
      filename: "Qwen3-Embedding-0.6B-Q8_0.gguf",
      installed: true,
      localPath: "~/.local/share/voice-harness/models/llm/Qwen3-Embedding-0.6B-Q8_0.gguf",
    },
  ];
  let mockRitualReviewConfig: RitualAndReviewConfig = {
    reviewDays: ["Mon", "Fri"],
    morningBraindumpEnabled: true,
    morningBraindumpTime: "07:30",
    eveningShutdownEnabled: true,
    eveningShutdownTime: "17:30",
    privateCoachingEnabled: true,
    privateToneMirrorEnabled: true,
    autoPushDeadlinesToCalendar: false,
  };
  let mockRitualEntries: RitualEntryRecord[] = [];
  let mockGithubToken: string | null = null;
  let mockGithubRepos: LinkedGitHubRepo[] = [
    {
      id: "gh-repo-seed-1",
      workspaceId: "ws-engineering",
      projectId: "prj-auto-pipewire",
      ownerRepo: "diononline-un/heroflow-skills",
      defaultBranch: "main",
      enabled: true,
      lastSyncedAt: new Date(Date.now() - 600_000).toISOString(),
      cachedItemCount: 2,
    },
  ];
  let mockGithubItems: GitHubCachedItem[] = [
    {
      id: "gh-item-seed-555",
      workspaceId: "ws-engineering",
      repoId: "gh-repo-seed-1",
      ownerRepo: "diononline-un/heroflow-skills",
      itemKind: "pr",
      number: 555,
      title: "Heroflow Skills permission guard & PipeWire latency hook",
      state: "open",
      authorLogin: "bob",
      assignees: ["bob"],
      reviewers: ["dion"],
      labels: ["review-needed", "pipewire"],
      htmlUrl: "https://github.com/diononline-un/heroflow-skills/pull/555",
      updatedAt: new Date(Date.now() - 1_800_000).toISOString(),
    },
    {
      id: "gh-item-seed-561",
      workspaceId: "ws-engineering",
      repoId: "gh-repo-seed-1",
      ownerRepo: "diononline-un/heroflow-skills",
      itemKind: "issue",
      number: 561,
      title: "PipeWire audio routing fallback on Wayland niri suspend",
      state: "open",
      authorLogin: "lea-weber",
      assignees: ["dion"],
      reviewers: [],
      labels: ["bug", "audio"],
      htmlUrl: "https://github.com/diononline-un/heroflow-skills/issues/561",
      updatedAt: new Date(Date.now() - 3_600_000).toISOString(),
    },
  ];
  let mockVoiceyPrefs: VoiceyCompanionPrefs = {
    enabled: true,
    liveContextPopups: true,
    reactToCursor: true,
    companionName: "Voicey",
    niriWindowRuleSnippet:
      'window-rule {\n    match app-id=r#"voice-harness"# title=r#"Voicey"#\n    open-floating true\n}',
  };
  let mockSkillsPrefs: SkillsPrefs = {
    autoDraftEnabled: true,
    autoApplyTranscriptGlossary: true,
    staleAfterDays: 45,
    syncMarkdownFiles: true,
  };
  let mockSkills: HarnessSkill[] = [];
  const mockSkillRollbacks = new Map<string, HarnessSkill>();
  const blockEditBursts = new Map<
    string,
    {
      baselineText: string;
      baselineWords: WordAnchor[];
      lastEditMs: number;
      burstCardIds: string[];
    }
  >();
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
      speakerNames: c.speakers.filter((s) => !s.isSelf).map((s) => s.name),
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
          const hitNote = c.blocks.some(
            (b) => b.editorNote && b.editorNote.toLowerCase().includes(q)
          );
          const hitSpeaker = c.speakers.some((s) => s.name.toLowerCase().includes(q));
          const hitPolish = c.polishOutputs.some(
            (p) =>
              p.summary.toLowerCase().includes(q) ||
              p.contentMd.toLowerCase().includes(q)
          );
          if (
            !hitTitle &&
            !hitTag &&
            !hitBlock &&
            !hitNote &&
            !hitSpeaker &&
            !hitPolish
          ) {
            return false;
          }
        }
        return true;
      })
      .map(toSummary);
  }

  function sortCapturesInMemory(
    items: CaptureSummary[],
    sortRules?: CaptureSortRule[]
  ): CaptureSummary[] {
    const effectiveRules: CaptureSortRule[] =
      sortRules && sortRules.length > 0
        ? sortRules
        : [{ field: "recordedAt", direction: "desc" }];
    return [...items].sort((a, b) => {
      for (const rule of effectiveRules) {
        let cmp = 0;
        switch (rule.field) {
          case "recordedAt": {
            const ta = Date.parse(a.recordedAt);
            const tb = Date.parse(b.recordedAt);
            cmp =
              Number.isNaN(ta) || Number.isNaN(tb)
                ? a.recordedAt.localeCompare(b.recordedAt)
                : ta - tb;
            break;
          }
          case "title":
            cmp = a.title.toLowerCase().localeCompare(b.title.toLowerCase());
            break;
          case "durationMs":
            cmp = a.durationMs - b.durationMs;
            break;
          case "area":
            cmp = a.area.localeCompare(b.area);
            break;
          case "captureKind":
            cmp = a.captureKind.localeCompare(b.captureKind);
            break;
          case "pinned":
            cmp = (a.pinned ? 1 : 0) - (b.pinned ? 1 : 0);
            break;
        }
        if (cmp !== 0) {
          return rule.direction === "desc" ? -cmp : cmp;
        }
      }
      const tb = Date.parse(b.recordedAt);
      const ta = Date.parse(a.recordedAt);
      if (!Number.isNaN(tb) && !Number.isNaN(ta) && tb !== ta) {
        return tb - ta;
      }
      return a.id.localeCompare(b.id);
    });
  }

  function buildGroupedArchive(filter: CaptureFilter): GroupedArchiveView {
    const sortedCaptures = sortCapturesInMemory(
      filterCaptures(filter),
      filter.sortRules
    );
    const pinned = sortedCaptures.filter((c) => c.pinned);
    const unpinned = sortedCaptures.filter((c) => !c.pinned);

    const dateOrder: DateGroup[] = ["Today", "Yesterday", "This Week", "Older"];
    const historyGroups = dateOrder
      .map((group) => ({
        group,
        captures: unpinned.filter((c) => c.dateGroup === group),
      }))
      .filter((g) => g.captures.length > 0);

    const rawFolderSource =
      (!filter.bucket || filter.bucket === "All") &&
      !filter.folder &&
      !(filter.searchQuery && filter.searchQuery.trim())
        ? sortCapturesInMemory(
            filterCaptures({
              workspaceId: filter.workspaceId,
              bucket: "All",
              tag: filter.tag ?? null,
            }),
            filter.sortRules
          )
        : sortedCaptures;

    const folderMap = new Map<string, CaptureSummary[]>();
    for (const item of rawFolderSource) {
      if (item.folder) {
        const arr = folderMap.get(item.folder) ?? [];
        arr.push(item);
        folderMap.set(item.folder, arr);
      }
    }
    const folders = Array.from(folderMap.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([name, items]) => ({ name, captures: items }));

    return { pinned, folders, historyGroups, sortedCaptures };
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

    llmApiKeys.clear();
    activePolishProviderId = null;
    activePolishModel = null;
    mockLlmQueue.length = 0;
    recordedPolishPrompts.length = 0;
    llmProviders = [
      {
        id: "anthropic",
        label: "Anthropic",
        group: "Big 3",
        protocol: "anthropic_messages",
        baseUrl: "https://api.anthropic.com",
        defaultBaseUrl: "https://api.anthropic.com",
        selectedModel: "claude-sonnet-4-5",
        defaultModel: "claude-sonnet-4-5",
        recommendedModels: ["claude-sonnet-4-5", "claude-haiku-4-5"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "openai",
        label: "OpenAI",
        group: "Big 3",
        protocol: "open_ai_compatible",
        baseUrl: "https://api.openai.com/v1",
        defaultBaseUrl: "https://api.openai.com/v1",
        selectedModel: "gpt-4.1-mini",
        defaultModel: "gpt-4.1-mini",
        recommendedModels: ["gpt-4.1-mini", "gpt-4.1"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "gemini",
        label: "Google Gemini",
        group: "Big 3",
        protocol: "google_gemini",
        baseUrl: "https://generativelanguage.googleapis.com",
        defaultBaseUrl: "https://generativelanguage.googleapis.com",
        selectedModel: "gemini-2.5-flash",
        defaultModel: "gemini-2.5-flash",
        recommendedModels: ["gemini-2.5-flash", "gemini-2.5-pro"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "openrouter",
        label: "OpenRouter",
        group: "Aggregator",
        protocol: "open_ai_compatible",
        baseUrl: "https://openrouter.ai/api/v1",
        defaultBaseUrl: "https://openrouter.ai/api/v1",
        selectedModel: "deepseek/deepseek-chat-v3-0324",
        defaultModel: "deepseek/deepseek-chat-v3-0324",
        recommendedModels: [
          "deepseek/deepseek-chat-v3-0324",
          "anthropic/claude-sonnet-4.5",
          "google/gemini-2.5-flash",
        ],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "deepseek",
        label: "DeepSeek",
        group: "Chinese Models",
        protocol: "open_ai_compatible",
        baseUrl: "https://api.deepseek.com/v1",
        defaultBaseUrl: "https://api.deepseek.com/v1",
        selectedModel: "deepseek-chat",
        defaultModel: "deepseek-chat",
        recommendedModels: ["deepseek-chat", "deepseek-reasoner"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "qwen",
        label: "Qwen / DashScope",
        group: "Chinese Models",
        protocol: "open_ai_compatible",
        baseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        defaultBaseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        selectedModel: "qwen-plus",
        defaultModel: "qwen-plus",
        recommendedModels: ["qwen-plus", "qwen3-8b"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "kimi",
        label: "Moonshot / Kimi",
        group: "Chinese Models",
        protocol: "open_ai_compatible",
        baseUrl: "https://api.moonshot.ai/v1",
        defaultBaseUrl: "https://api.moonshot.ai/v1",
        selectedModel: "kimi-k2",
        defaultModel: "kimi-k2",
        recommendedModels: ["kimi-k2", "moonshot-v1-32k"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "glm",
        label: "Zhipu / GLM",
        group: "Chinese Models",
        protocol: "open_ai_compatible",
        baseUrl: "https://open.bigmodel.cn/api/paas/v4",
        defaultBaseUrl: "https://open.bigmodel.cn/api/paas/v4",
        selectedModel: "glm-4.5",
        defaultModel: "glm-4.5",
        recommendedModels: ["glm-4.5", "glm-4-flash"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "minimax",
        label: "MiniMax",
        group: "Chinese Models",
        protocol: "open_ai_compatible",
        baseUrl: "https://api.minimax.io/v1",
        defaultBaseUrl: "https://api.minimax.io/v1",
        selectedModel: "MiniMax-Text-01",
        defaultModel: "MiniMax-Text-01",
        recommendedModels: ["MiniMax-Text-01"],
        requiresApiKey: true,
        hasApiKey: false,
        localQuickPresets: [],
      },
      {
        id: "local_openai",
        label: "Local OpenAI-compatible",
        group: "Local",
        protocol: "open_ai_compatible",
        baseUrl: "http://127.0.0.1:11434/v1",
        defaultBaseUrl: "http://127.0.0.1:11434/v1",
        selectedModel: "qwen3:8b",
        defaultModel: "qwen3:8b",
        recommendedModels: [
          "qwen3:8b",
          "llama3.1:8b",
          "local-gguf",
          "Qwen/Qwen3-8B",
        ],
        requiresApiKey: false,
        hasApiKey: false,
        localQuickPresets: [
          {
            id: "ollama",
            label: "Ollama",
            baseUrl: "http://127.0.0.1:11434/v1",
            defaultModel: "qwen3:8b",
          },
          {
            id: "llama_server",
            label: "llama-server",
            baseUrl: "http://127.0.0.1:8080/v1",
            defaultModel: "local-gguf",
          },
          {
            id: "vllm",
            label: "vLLM",
            baseUrl: "http://127.0.0.1:8000/v1",
            defaultModel: "Qwen/Qwen3-8B",
          },
        ],
      },
    ];

    polishProfiles = [
      {
        id: "prof-meeting-distill",
        name: "Meeting Distill & Tasks",
        description: "Structured decisions, concise summary, and timestamp-linked tasks",
        modelFitTier: "small_friendly",
        modelFitBadge: "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B",
        systemPrompt:
          "Distill spoken blocks into structured decisions, concise summary, and timestamp-linked tasks while honoring Editor Notes.",
        defaultProvider: "deepseek",
        defaultModel: "deepseek-chat",
        isBuiltin: true,
      },
      {
        id: "prof-clean-monologue",
        name: "Clean Monologue",
        description: "Readable prose paragraphs preserving spoken intent and nuance",
        modelFitTier: "small_friendly",
        modelFitBadge: "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B",
        systemPrompt:
          "Transform spoken monologue into clear prose paragraphs while preserving voice and honoring Editor Notes.",
        defaultProvider: "qwen",
        defaultModel: "qwen3-8b",
        isBuiltin: true,
      },
      {
        id: "prof-adr-draft",
        name: "Technical ADR / Spec Draft",
        description: "Context, considered options, and architectural decision record",
        modelFitTier: "deep_reasoning",
        modelFitBadge: "Deep Reasoning · Claude Sonnet / DeepSeek R1",
        systemPrompt:
          "Draft a structured Technical Architecture Decision Record grounded in the Transcript and Editor Notes.",
        defaultProvider: "anthropic",
        defaultModel: "claude-sonnet-4-5",
        isBuiltin: true,
      },
      {
        id: "prof-journal-reflection",
        name: "Journal Reflection",
        description: "Calm synthesis of recurring themes and open questions",
        modelFitTier: "small_friendly",
        modelFitBadge: "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Local 8B",
        systemPrompt:
          "Synthesize recurring themes and open questions from a personal voice journal entry.",
        defaultProvider: "gemini",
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
    sourceRulesByWorkspace = new Map([
      ["ws-engineering", defaultSourceRulesForWorkspace("ws-engineering")],
      ["ws-studio", defaultSourceRulesForWorkspace("ws-studio")],
    ]);
    mockDetectedStreams = [
      {
        nodeId: "174",
        portalAppId: "com.discordapp.Discord",
        applicationId: null,
        binaryName: "discord",
        displayName: "Discord",
        hasActiveOutput: true,
        hasActiveMic: true,
      },
      {
        nodeId: "101",
        portalAppId: null,
        applicationId: null,
        binaryName: "spotify",
        displayName: "Spotify",
        hasActiveOutput: true,
        hasActiveMic: false,
      },
    ];
    recordingStatus = { ...IDLE_RECORDING_STATUS };
    recordingAccumulatedMs = 0;
    recordingResumedAtWallMs = null;
    recordingPreparedCaptureId = null;
    mockMediaFixtures.clear();
    mockRecordingActive = false;
    mockLoadedBackend = null;
    mockLoadedModelPath = null;
    mockHardwareProfile = {
      cpuModel: "AMD Ryzen 7 7800X3D",
      logicalCores: 16,
      availableRamMib: 32_768,
      totalRamMib: 65_536,
      hasAvx2: true,
      hasAvx512: true,
      hasVulkan: true,
      vulkanDeviceName: "AMD Radeon (Vulkan)",
    };
    mockModels = buildDefaultInMemorySpeechModels();
    workspaceTranscriptionDefaults = new Map();
    captureTranscriptionOverrides = new Map();
    cloudApiKeys = new Map();
    transcriptionJobs = [];
    lastTranscriptionTelemetry = null;
    mockRepoFixtures.clear();
    blockEditBursts.clear();

    const seedTs = "2026-12-15T10:00:00Z";
    harnessVocabEntries = [
      ["pipe wire", "PipeWire"],
      ["ryoko", "Ryoku"],
      ["hyperland", "Hyprland"],
      ["nemotron", "Nemotron"],
      ["cachy os", "CachyOS"],
    ].map(([wrongVariant, canonicalTerm], idx) => ({
      id: `voc-seed-${idx + 1}`,
      workspaceId: "ws-engineering",
      wrongVariant,
      canonicalTerm,
      confidence: 0.96,
      status: "active" as const,
      captureId: null,
      captureTitle: null,
      blockId: null,
      startMs: null,
      endMs: null,
      contextSentence: null,
      candidates: [canonicalTerm],
      createdAt: seedTs,
    }));

    workspaceContextSources = [
      {
        id: "ctx-seed-1",
        workspaceId: "ws-engineering",
        sourceKind: "git_repo",
        label: "voice-harness",
        pathOrContent: "~/src/voice-harness",
        tokenBudget: 1500,
        enabled: true,
        createdAt: seedTs,
      },
      {
        id: "ctx-seed-2",
        workspaceId: "ws-engineering",
        sourceKind: "git_repo",
        label: "ryoku-dotfiles",
        pathOrContent: "~/src/ryoku",
        tokenBudget: 1500,
        enabled: true,
        createdAt: seedTs,
      },
    ];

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

    matonApiKeySecret = null;
    calendarOffline = false;
    calendarSources = [];
    mockMatonEvents = [
      {
        externalId: "maton-default-1",
        title: "Wayland Shell & Retention Review",
        timeLabel: "17:30–18:00",
        dayGroup: "Today",
        suggestedSubArea: "Work",
      },
      {
        externalId: "maton-default-2",
        title: "Rust Worker IPC & Model Tiering",
        timeLabel: "Tomorrow, 10:00",
        dayGroup: "Tomorrow",
        suggestedSubArea: "Professional",
      },
    ];
    mockIcsFeeds.clear();
    importedIcsBySourceId.clear();
    mcpInstalled = false;
    trackingSettingsByWorkspace = new Map();
    captureInsightsByCaptureId = new Map();
    projectTracksByWorkspace = new Map();
    captureWorkbenchPrefs = {
      autoMeetingMonitor: false,
      autoStartOnRuleMatch: false,
      copyDictationToClipboard: false,
    };
    const todayDate = new Date();
    const mkIso = (dayOffset: number, hour: number, minute: number) => {
      const d = new Date(
        todayDate.getFullYear(),
        todayDate.getMonth(),
        todayDate.getDate() + dayOffset,
        hour,
        minute,
        0
      );
      return d.toISOString();
    };
    calendarCacheByWorkspace = new Map([
      [
        "ws-engineering",
        [
          {
            id: "calevt-seed-1",
            sourceId: null,
            sourceProvider: "local_cache",
            sourceLabel: "Local schedule",
            externalId: "hz-ux-checkin",
            title: "Wayland Shell & Retention Review",
            startsAt: mkIso(0, 17, 30),
            endsAt: mkIso(0, 18, 0),
            dayGroup: "Today",
            timeLabel: "17:30–18:00",
            attendees: ["Lea Weber", "Marc Koenig"],
            locationOrUrl: null,
            suggestedArea: "Meetings",
            suggestedSubArea: "Work",
          },
          {
            id: "calevt-seed-2",
            sourceId: null,
            sourceProvider: "local_cache",
            sourceLabel: "Local schedule",
            externalId: "hz-worker-ipc",
            title: "Rust Worker IPC & Model Tiering",
            startsAt: mkIso(1, 10, 0),
            endsAt: mkIso(1, 10, 45),
            dayGroup: "Tomorrow",
            timeLabel: "Tomorrow, 10:00",
            attendees: ["Marc Koenig"],
            locationOrUrl: null,
            suggestedArea: "Meetings",
            suggestedSubArea: "Professional",
          },
          {
            id: "calevt-seed-3",
            sourceId: null,
            sourceProvider: "local_cache",
            sourceLabel: "Local schedule",
            externalId: "hz-design-sync",
            title: "Weekly Design & Voice Polish",
            startsAt: mkIso(2, 14, 0),
            endsAt: mkIso(2, 14, 45),
            dayGroup: "In 2 days",
            timeLabel: "14:00–14:45",
            attendees: ["Annemarie Weber", "Lea Weber"],
            locationOrUrl: null,
            suggestedArea: "Meetings",
            suggestedSubArea: "Work",
          },
        ],
      ],
    ]);

    mockSkillsPrefs = {
      autoDraftEnabled: true,
      autoApplyTranscriptGlossary: true,
      staleAfterDays: 45,
      syncMarkdownFiles: true,
    };
    mockSkillRollbacks.clear();
    mockSkills = [
      {
        id: "skill-seed-vh-glossary",
        workspaceId: "ws-engineering",
        slug: "voice-harness-pipewire-glossary",
        name: "Voice Harness & PipeWire Glossary",
        description:
          "Normalizes Voice Harness, Ryoku, PipeWire, and Wayland terminology across transcripts and polish runs.",
        skillKind: "glossary_pack",
        status: "active",
        pinned: true,
        origin: "user",
        projectId: null,
        areaFilter: null,
        triggerKeywords: [
          "pipewire",
          "ryoku",
          "wayland",
          "webkitgtk",
          "voice harness",
        ],
        triggerPeople: ["Lea Weber", "Marc Koenig"],
        triggerTitleGlobs: ["*PipeWire*", "*Audio*"],
        glossaryRules: [
          { wrong: "pipe wire", canonical: "PipeWire" },
          { wrong: "ryoko", canonical: "Ryoku" },
          { wrong: "voice-harnesses", canonical: "Voice Harness" },
          { wrong: "way land", canonical: "Wayland" },
        ],
        polishInstructions:
          "Preserve exact Linux audio and desktop product names (Voice Harness, Ryoku, PipeWire, Wayland, WebKitGTK) and highlight architectural trade-offs.",
        summaryTemplateMd:
          "## Architecture Decisions\n## Audio & Wayland Risks\n## Next Steps",
        recapTemplate: {
          subjectPrefix: "",
          greeting: "",
          summaryHeading: "",
          decisionsHeading: "",
          actionsHeading: "",
          signoff: "",
          locale: "",
        },
        preferredProfileId: "prof-meeting-distill",
        evidenceCaptureIds: ["cap-pipewire-sync"],
        confidence: 0.94,
        usageCount: 4,
        thumbsUp: 3,
        thumbsDown: 0,
        postEditCount: 0,
        lastAppliedAt: "2026-12-15T15:30:00Z",
        markdownPath:
          "~/.local/share/voice-harness/skills/ws-engineering/voice-harness-pipewire-glossary.md",
        hasRollback: false,
        createdAt: "2026-12-10T09:00:00Z",
        updatedAt: "2026-12-15T15:30:00Z",
      },
      {
        id: "skill-seed-client-recap",
        workspaceId: "ws-engineering",
        slug: "client-sync-follow-up-recap",
        name: "Client Sync Follow-Up Recap",
        description:
          "Drafted from recurring Meetings/Work architecture syncs: produces a concise executive recap with confirmed decisions and owner-tagged next steps.",
        skillKind: "client_recap",
        status: "draft",
        pinned: false,
        origin: "mined_local",
        projectId: null,
        areaFilter: "Meetings",
        triggerKeywords: ["sync", "recap", "decision", "milestone", "client"],
        triggerPeople: ["Lea Weber"],
        triggerTitleGlobs: ["*Sync*", "*Review*"],
        glossaryRules: [],
        polishInstructions:
          "Lead with a 2-sentence executive summary, then bullet confirmed decisions and owner-tagged action items with concrete target dates.",
        summaryTemplateMd:
          "## Executive Summary\n## Confirmed Decisions\n## Action Items",
        recapTemplate: {
          subjectPrefix: "Follow-up: ",
          greeting: "Hi everyone,",
          summaryHeading: "Key Takeaways",
          decisionsHeading: "Confirmed Decisions",
          actionsHeading: "Next Steps",
          signoff: "Best regards,\nDion",
          locale: "en",
        },
        preferredProfileId: "prof-meeting-distill",
        evidenceCaptureIds: ["cap-pipewire-sync"],
        confidence: 0.82,
        usageCount: 0,
        thumbsUp: 0,
        thumbsDown: 0,
        postEditCount: 0,
        lastAppliedAt: null,
        markdownPath:
          "~/.local/share/voice-harness/skills/ws-engineering/client-sync-follow-up-recap.md",
        hasRollback: false,
        createdAt: "2026-12-15T15:45:00Z",
        updatedAt: "2026-12-15T15:45:00Z",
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
    if (
      activeCapture &&
      activeCapture.mediaStorageKind !== "removed" &&
      activeCapture.mediaSizeBytes == null
    ) {
      activeCapture.mediaSizeBytes = Math.max(
        24_000,
        Math.round((activeCapture.durationMs / 1000) * 6_400)
      );
    }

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
      telemetry: buildInMemoryTelemetry(
        activeWorkspaceId,
        activeCapture?.asrModel ?? null
      ),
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
    simulateCalendarOffline(offline: boolean) {
      calendarOffline = offline;
    },
    setMockMatonEvents(events: MockCalendarFixtureEvent[]) {
      mockMatonEvents = [...events];
    },
    setMockIcsFeedEvents(
      endpointOrPath: string,
      events: MockCalendarFixtureEvent[]
    ) {
      mockIcsFeeds.set(normalizeCalendarEndpointUrl(endpointOrPath), [...events]);
    },
    setMockHardwareProfile(profile: HardwareProfile) {
      mockHardwareProfile = structuredClone(profile);
    },
    setMockRecordingActive(active: boolean) {
      mockRecordingActive = active;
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
      const cloned = structuredClone(found);
      if (cloned.mediaStorageKind !== "removed" && cloned.mediaSizeBytes == null) {
        // Estimate realistic 48 kHz Opus size (~6 KB/s) for in-memory preview
        cloned.mediaSizeBytes = Math.max(24_000, Math.round((cloned.durationMs / 1000) * 6_400));
      }
      return cloned;
    },
    updateCaptureTitle: async (captureId, newTitle) => {
      const found = captures.find((c) => c.id === captureId);
      if (!found) throw new Error(`Capture '${captureId}' not found`);
      const trimmed = newTitle.trim();
      if (!trimmed) throw new Error("Capture title cannot be empty");
      found.title = trimmed;
      return structuredClone(found);
    },
    deleteCapture: async (captureId) => {
      const idx = captures.findIndex((c) => c.id === captureId);
      if (idx === -1) throw new Error(`Capture '${captureId}' not found`);
      captures.splice(idx, 1);
      recomputeWorkspaceCounts();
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
          const prevText = blk.text;
          const prevWords =
            blk.words && blk.words.length > 0
              ? blk.words
              : interpolateWordAnchors(prevText, blk.startMs, blk.endMs);
          blk.text = text;
          blk.words = interpolateWordAnchors(text, blk.startMs, blk.endMs);

          const nowMs = Date.now();
          const prevCleanToks = prevText
            .trim()
            .split(/\s+/)
            .map(stripOuterPunctInMemory)
            .filter(Boolean);
          const nextCleanToks = text
            .trim()
            .split(/\s+/)
            .map(stripOuterPunctInMemory)
            .filter(Boolean);
          const maxCleanLen = Math.max(
            prevCleanToks.length,
            nextCleanToks.length
          );
          const prevTokSet = new Set(prevCleanToks);
          const overlapCount = nextCleanToks.filter((t) =>
            prevTokSet.has(t)
          ).length;
          if (maxCleanLen >= 5 && overlapCount * 2 < maxCleanLen) {
            blockEditBursts.set(blockId, {
              baselineText: text,
              baselineWords: blk.words,
              lastEditMs: nowMs,
              burstCardIds: [],
            });
            return structuredClone(blk);
          }

          const existingBurst = blockEditBursts.get(blockId);
          const baselineText =
            existingBurst && nowMs - existingBurst.lastEditMs <= 10_000
              ? existingBurst.baselineText
              : prevText;
          const baselineWords =
            existingBurst && nowMs - existingBurst.lastEditMs <= 10_000
              ? existingBurst.baselineWords
              : prevWords;
          const staleIds =
            existingBurst && nowMs - existingBurst.lastEditMs <= 10_000
              ? existingBurst.burstCardIds
              : [];
          if (staleIds.length > 0) {
            const staleSet = new Set(staleIds);
            harnessVocabEntries = harnessVocabEntries.filter(
              (e) => !(staleSet.has(e.id) && e.status === "pending_card")
            );
          }

          const newIds = detectBlockEditCorrectionsInMemory(
            cap,
            blk,
            baselineText,
            baselineWords,
            text
          );
          blockEditBursts.set(blockId, {
            baselineText,
            baselineWords,
            lastEditMs: nowMs,
            burstCardIds: newIds,
          });
          return structuredClone(blk);
        }
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    splitTranscriptBlock: async (blockId, charOffset) => {
      for (const cap of captures) {
        const idx = cap.blocks.findIndex((b) => b.id === blockId);
        if (idx === -1) continue;
        const blk = cap.blocks[idx];
        const beforeText = blk.text.slice(0, charOffset).trim();
        const afterText = blk.text.slice(charOffset).trim();
        if (!beforeText || !afterText) {
          throw new Error("Split offset must leave non-empty text in both blocks");
        }

        const existingWords =
          blk.words && blk.words.length > 0
            ? blk.words
            : interpolateWordAnchors(blk.text, blk.startMs, blk.endMs);
        const origTokens = blk.text.trim().split(/\s+/).filter(Boolean);
        const beforeTokens = beforeText.split(/\s+/).filter(Boolean);
        const afterTokens = afterText.split(/\s+/).filter(Boolean);
        const k = beforeTokens.length;

        let midMs: number;
        let firstWords: WordAnchor[];
        let secondWords: WordAnchor[];
        if (
          k > 0 &&
          k + afterTokens.length === origTokens.length &&
          existingWords.length === origTokens.length &&
          beforeTokens.every((t, i) => t === origTokens[i]) &&
          afterTokens.every((t, i) => t === origTokens[k + i])
        ) {
          midMs = Math.min(
            blk.endMs,
            Math.max(blk.startMs, existingWords[k].startMs)
          );
          firstWords = existingWords.slice(0, k).map((w) => ({ ...w }));
          secondWords = existingWords.slice(k).map((w) => ({ ...w }));
        } else {
          const bLen = Math.max(1, beforeText.replace(/\s+/g, "").length);
          const aLen = Math.max(1, afterText.replace(/\s+/g, "").length);
          midMs =
            blk.startMs +
            Math.round(((blk.endMs - blk.startMs) * bLen) / (bLen + aLen));
          firstWords = interpolateWordAnchors(beforeText, blk.startMs, midMs);
          secondWords = interpolateWordAnchors(afterText, midMs, blk.endMs);
        }

        const origEnd = blk.endMs;
        blk.endMs = midMs;
        blk.text = beforeText;
        blk.words = firstWords;

        const secondBlock: TranscriptBlock = {
          id: nextId("blk"),
          captureId: cap.id,
          seq: blk.seq + 1,
          startMs: midMs,
          endMs: origEnd,
          speakerId: blk.speakerId,
          text: afterText,
          editorNote: null,
          words: secondWords,
        };

        cap.blocks.splice(idx + 1, 0, secondBlock);
        cap.blocks.forEach((b, seqIdx) => {
          b.seq = seqIdx;
        });
        blockEditBursts.delete(blockId);
        blockEditBursts.delete(secondBlock.id);

        return structuredClone({ first: blk, second: secondBlock });
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    mergeTranscriptBlocks: async (firstBlockId, secondBlockId) => {
      for (const cap of captures) {
        const i1 = cap.blocks.findIndex((b) => b.id === firstBlockId);
        const i2 = cap.blocks.findIndex((b) => b.id === secondBlockId);
        if (i1 === -1 && i2 === -1) continue;
        if (i1 === -1 || i2 === -1 || i1 + 1 !== i2) {
          throw new Error("Only adjacent Transcript blocks can be merged");
        }
        const first = cap.blocks[i1];
        const second = cap.blocks[i2];
        first.startMs = Math.min(first.startMs, second.startMs);
        first.endMs = Math.max(first.endMs, second.endMs);
        first.text = `${first.text.trimEnd()} ${second.text.trimStart()}`.trim();
        if (first.editorNote && second.editorNote) {
          first.editorNote = `${first.editorNote}\n${second.editorNote}`;
        } else if (!first.editorNote && second.editorNote) {
          first.editorNote = second.editorNote;
        }
        first.words = interpolateWordAnchors(
          first.text,
          first.startMs,
          first.endMs
        );
        cap.blocks.splice(i2, 1);
        cap.blocks.forEach((b, seqIdx) => {
          b.seq = seqIdx;
        });
        blockEditBursts.delete(firstBlockId);
        blockEditBursts.delete(secondBlockId);
        return structuredClone(first);
      }
      throw new Error(`Block '${firstBlockId}' not found`);
    },
    renameSpeaker: async (captureId, speakerId, newName) => {
      const trimmed = newName.trim();
      if (!trimmed) throw new Error("Speaker name cannot be empty");
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      const spk = cap.speakers.find((s) => s.id === speakerId);
      if (!spk) throw new Error(`Speaker '${speakerId}' not found`);
      spk.name = trimmed;
      return structuredClone(cap);
    },
    mergeSpeakers: async (captureId, sourceSpeakerId, targetSpeakerId) => {
      if (sourceSpeakerId === targetSpeakerId) {
        throw new Error("Source and target speakers must be distinct");
      }
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      const src = cap.speakers.find((s) => s.id === sourceSpeakerId);
      const tgt = cap.speakers.find((s) => s.id === targetSpeakerId);
      if (!src || !tgt) throw new Error("Speaker not found");

      for (const blk of cap.blocks) {
        if (blk.speakerId === sourceSpeakerId) {
          blk.speakerId = targetSpeakerId;
        }
      }
      tgt.talkMs += src.talkMs;
      if (src.isSelf) tgt.isSelf = true;
      cap.speakers = cap.speakers.filter((s) => s.id !== sourceSpeakerId);

      const totalTalk = cap.speakers.reduce((acc, s) => acc + s.talkMs, 0);
      if (totalTalk > 0 && cap.speakers.length > 0) {
        let sumPct = 0;
        let maxIdx = 0;
        cap.speakers.forEach((s, idx) => {
          s.sharePct = Math.round((s.talkMs / totalTalk) * 100);
          sumPct += s.sharePct;
          if (s.talkMs > cap.speakers[maxIdx].talkMs) {
            maxIdx = idx;
          }
        });
        const diff = 100 - sumPct;
        if (diff !== 0) {
          cap.speakers[maxIdx].sharePct = Math.min(
            100,
            Math.max(0, cap.speakers[maxIdx].sharePct + diff)
          );
        }
      }

      for (const seg of cap.timelineSegments) {
        if (seg.speakerId === sourceSpeakerId) {
          seg.speakerId = targetSpeakerId;
        }
      }

      return structuredClone(cap);
    },
    upsertEditorNote: async (blockId, text) => {
      for (const cap of captures) {
        const blk = cap.blocks.find((b) => b.id === blockId);
        if (blk) {
          const trimmed = text.trim();
          blk.editorNote = trimmed.length > 0 ? trimmed : null;
          return structuredClone(blk);
        }
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    deleteEditorNote: async (blockId) => {
      for (const cap of captures) {
        const blk = cap.blocks.find((b) => b.id === blockId);
        if (blk) {
          blk.editorNote = null;
          return structuredClone(blk);
        }
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    searchWorkspace: async (workspaceId, query, limit = 24) => {
      const trimmed = query.trim();
      if (!trimmed || limit <= 0) return [];
      const preferTag = trimmed.startsWith("#");
      const terms = trimmed
        .replace(/^#+/, "")
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter(Boolean);
      if (terms.length === 0) return [];

      const matchesAll = (haystack: string): boolean => {
        const lower = haystack.toLowerCase();
        return terms.every((t) => lower.includes(t));
      };

      const hits: SearchHit[] = [];
      for (const cap of captures) {
        if (cap.workspaceId !== workspaceId) continue;

        for (const tag of cap.tags) {
          if (matchesAll(tag)) {
            hits.push({
              entityKind: "tag",
              entityId: `${cap.id}:tag:${tag}`,
              captureId: cap.id,
              captureTitle: cap.title,
              area: cap.area,
              subArea: cap.subArea,
              snippet: `#${tag}`,
              startMs: 0,
              jumpMs: 0,
              rank: -4,
            });
          }
        }
        if (preferTag) continue;

        if (matchesAll(cap.title)) {
          hits.push({
            entityKind: "capture",
            entityId: cap.id,
            captureId: cap.id,
            captureTitle: cap.title,
            area: cap.area,
            subArea: cap.subArea,
            snippet: cap.title,
            startMs: 0,
            jumpMs: 0,
            rank: -5,
          });
        }

        for (const spk of cap.speakers) {
          if (matchesAll(spk.name)) {
            const firstBlk = cap.blocks.find((b) => b.speakerId === spk.id);
            const jumpMs = firstBlk?.startMs ?? 0;
            hits.push({
              entityKind: "speaker",
              entityId: spk.id,
              captureId: cap.id,
              captureTitle: cap.title,
              area: cap.area,
              subArea: cap.subArea,
              snippet: spk.name,
              startMs: jumpMs,
              jumpMs,
              rank: -3,
            });
          }
        }

        for (const blk of cap.blocks) {
          if (blk.editorNote && matchesAll(blk.editorNote)) {
            hits.push({
              entityKind: "editor_note",
              entityId: blk.id,
              captureId: cap.id,
              captureTitle: cap.title,
              area: cap.area,
              subArea: cap.subArea,
              snippet: blk.editorNote,
              startMs: blk.startMs,
              jumpMs: blk.startMs,
              rank: -3.5,
            });
          }
          if (matchesAll(blk.text)) {
            hits.push({
              entityKind: "block",
              entityId: blk.id,
              captureId: cap.id,
              captureTitle: cap.title,
              area: cap.area,
              subArea: cap.subArea,
              snippet: blk.text,
              startMs: blk.startMs,
              jumpMs: blk.startMs,
              rank: -2,
            });
          }
        }

        for (const po of cap.polishOutputs) {
          const combined = `${po.profileName} — ${po.summary} ${po.contentMd}`;
          if (matchesAll(combined)) {
            hits.push({
              entityKind: "polish_output",
              entityId: po.id,
              captureId: cap.id,
              captureTitle: cap.title,
              area: cap.area,
              subArea: cap.subArea,
              snippet: `${po.profileName} — ${po.summary}`,
              startMs: 0,
              jumpMs: 0,
              rank: -1.5,
            });
          }
        }
      }

      hits.sort((a, b) => a.rank - b.rank || a.jumpMs - b.jumpMs);
      return structuredClone(hits.slice(0, limit));
    },
    exportCapture: async (captureId, destDir, includeAudio) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      const dir = (destDir && destDir.trim()) || "~/Exports/voice-harness";
      const slug = slugifyTitle(cap.title, cap.id);
      const audioExt =
        cap.mediaPath && cap.mediaPath.includes(".")
          ? cap.mediaPath.split(".").pop() || "opus"
          : "opus";
      const audioFilename =
        includeAudio && cap.mediaStorageKind !== "removed"
          ? `${slug}.${audioExt}`
          : null;
      const md = renderCaptureMarkdownInMemory(cap, audioFilename);
      return {
        captureId: cap.id,
        title: cap.title,
        slug,
        markdownPath: `${dir}/${slug}.md`,
        metaJsonPath: `${dir}/${slug}.meta.json`,
        audioPath: audioFilename ? `${dir}/${audioFilename}` : null,
        markdownPreview: md,
      };
    },
    exportWorkspace: async (workspaceId, destDir, includeAudio) => {
      const ws = workspaces.find((w) => w.id === workspaceId);
      if (!ws) throw new Error(`Workspace '${workspaceId}' not found`);
      const dir = (destDir && destDir.trim()) || "~/Exports/voice-harness";
      const wsCaps = captures.filter((c) => c.workspaceId === workspaceId);
      const exported: ExportedCaptureFiles[] = [];
      const usedSlugs = new Set<string>();
      for (const cap of wsCaps) {
        const base = slugifyTitle(cap.title, cap.id);
        let slug = base;
        let n = 2;
        while (usedSlugs.has(slug)) {
          slug = `${base}-${n}`;
          n += 1;
        }
        usedSlugs.add(slug);
        const audioExt =
          cap.mediaPath && cap.mediaPath.includes(".")
            ? cap.mediaPath.split(".").pop() || "opus"
            : "opus";
        const audioFilename =
          includeAudio && cap.mediaStorageKind !== "removed"
            ? `${slug}.${audioExt}`
            : null;
        const md = renderCaptureMarkdownInMemory(cap, audioFilename);
        exported.push({
          captureId: cap.id,
          title: cap.title,
          slug,
          markdownPath: `${dir}/${slug}.md`,
          metaJsonPath: `${dir}/${slug}.meta.json`,
          audioPath: audioFilename ? `${dir}/${audioFilename}` : null,
          markdownPreview: md,
        });
      }
      return {
        workspaceId: ws.id,
        workspaceName: ws.name,
        destDir: dir,
        workspaceIndexPath: `${dir}/workspace.json`,
        captures: exported,
      };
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
    listUpcomingCalendar: async (workspaceId, forceRefresh = false) =>
      syncCalendarSnapshotInMemory(workspaceId, 2, forceRefresh, true),
    listCalendarView: async (
      workspaceId,
      horizonDays = 7,
      forceRefresh = false
    ) => syncCalendarSnapshotInMemory(workspaceId, horizonDays, forceRefresh, false),
    importIcsContent: async (workspaceId, label, rawIcs) => {
      const trimmed = rawIcs.trim();
      if (!trimmed.toUpperCase().includes("BEGIN:VCALENDAR")) {
        throw new Error("Invalid ICS content: missing BEGIN:VCALENDAR");
      }
      const cleanLabel = label?.trim() || "Imported .ics schedule";
      const slug = slugifyTitle(cleanLabel, nextId("cal"));
      const endpointOrPath = `~/.config/voice-harness/calendars/${slug}.ics`;
      const existing = calendarSources.find(
        (s) =>
          s.workspaceId === workspaceId &&
          s.provider === "ics_file" &&
          s.endpointOrPath === endpointOrPath
      );
      const src: CalendarSourceConfig = existing
        ? existing
        : {
            id: nextId("calsrc"),
            workspaceId,
            provider: "ics_file",
            label: cleanLabel,
            endpointOrPath,
            enabled: true,
            lastSyncedAt: new Date().toISOString(),
            createdAt: new Date().toISOString(),
          };
      src.label = cleanLabel;
      src.enabled = true;
      src.lastSyncedAt = new Date().toISOString();
      if (!existing) {
        calendarSources.push(src);
      }

      const parsedEvents = parseIcsEventsInMemory(trimmed, src);
      importedIcsBySourceId.set(src.id, parsedEvents);

      const otherEvents = (calendarCacheByWorkspace.get(workspaceId) ?? []).filter(
        (ev) => ev.sourceId !== src.id
      );
      const merged = [...otherEvents, ...parsedEvents].sort((a, b) =>
        a.startsAt.localeCompare(b.startsAt)
      );
      calendarCacheByWorkspace.set(workspaceId, merged);

      return structuredClone(src);
    },
    setMatonApiKey: async (apiKey) => {
      const trimmed = apiKey.trim();
      if (!trimmed) {
        throw new Error("Maton API key cannot be empty");
      }
      matonApiKeySecret = trimmed;
      return true;
    },
    clearMatonApiKey: async () => {
      matonApiKeySecret = null;
      return false;
    },
    upsertCalendarSource: async (input) => {
      const rawEndpoint =
        input.provider === "maton_google"
          ? input.endpointOrPath?.trim() || DEFAULT_MATON_ENDPOINT
          : input.provider === "google_calendar"
            ? input.endpointOrPath?.trim() ||
              "https://www.googleapis.com/calendar/v3/calendars/primary/events"
            : input.provider === "outlook_calendar"
              ? input.endpointOrPath?.trim() ||
                "https://graph.microsoft.com/v1.0/me/calendarview"
              : (input.endpointOrPath ?? "").trim();
      const endpointOrPath =
        input.provider === "ics_url"
          ? normalizeCalendarEndpointUrl(rawEndpoint)
          : rawEndpoint;
      if (!endpointOrPath) {
        throw new Error("Calendar path or URL cannot be empty");
      }
      const label =
        input.label?.trim() || defaultLabelForProvider(input.provider);
      const enabled = input.enabled ?? true;

      const isSingletonProvider =
        input.provider === "maton_google" ||
        input.provider === "google_calendar" ||
        input.provider === "outlook_calendar";
      const existing = calendarSources.find(
        (s) =>
          s.workspaceId === input.workspaceId &&
          (isSingletonProvider
            ? s.provider === input.provider
            : s.provider === input.provider &&
              s.endpointOrPath === endpointOrPath)
      );

      if (existing) {
        if (existing.endpointOrPath !== endpointOrPath) {
          existing.lastSyncedAt = null;
        }
        existing.label = label;
        existing.endpointOrPath = endpointOrPath;
        existing.enabled = enabled;
        return structuredClone(existing);
      }

      const created: CalendarSourceConfig = {
        id: nextId("calsrc"),
        workspaceId: input.workspaceId,
        provider: input.provider,
        label,
        endpointOrPath,
        enabled,
        lastSyncedAt: null,
        createdAt: "2026-12-15T16:00:00Z",
      };
      calendarSources.push(created);
      return structuredClone(created);
    },
    removeCalendarSource: async (sourceId) => {
      const target = calendarSources.find((s) => s.id === sourceId);
      calendarSources = calendarSources.filter((s) => s.id !== sourceId);
      importedIcsBySourceId.delete(sourceId);
      if (target) {
        const prev = calendarCacheByWorkspace.get(target.workspaceId) ?? [];
        calendarCacheByWorkspace.set(
          target.workspaceId,
          prev.filter((ev) => ev.sourceId !== sourceId)
        );
      }
    },
    prepareCaptureFromEvent: async (workspaceId, eventIdOrTitle, subArea) => {
      const wsCache = calendarCacheByWorkspace.get(workspaceId) ?? [];
      const matched = wsCache.find(
        (ev) => ev.id === eventIdOrTitle || ev.externalId === eventIdOrTitle
      );
      const resolvedTitle = matched ? matched.title : eventIdOrTitle.trim();
      if (!resolvedTitle) {
        throw new Error("Event title cannot be empty");
      }
      const resolvedSub = subArea ?? matched?.suggestedSubArea ?? "Work";
      const id = nextId("cap");
      const spkId = nextId("spk");
      const created: CaptureDetail = {
        id,
        workspaceId,
        title: resolvedTitle,
        captureKind: "Capture-Meeting",
        area: "Meetings",
        subArea: resolvedSub,
        folder: null,
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: null,
        sourceLabel: matched
          ? `Scheduled · ${matched.sourceLabel}`
          : "Scheduled meeting",
        asrModel: "cohere-transcribe-2.0 · Q8_0 (CPU)",
        durationMs: 0,
        waveformPeaks20hz: [],
        waveformChannels: 1,
        suggestedDestination: null,
        tags: [],
        recordedAt: "2026-12-15T16:15:00Z",
        dateGroup: "Today",
        speakers: [
          {
            id: spkId,
            slotId: "spk-you",
            name: "You (Mic)",
            isSelf: true,
            colorVar: "--spk-1",
            talkMs: 0,
            sharePct: 100,
          },
        ],
        timelineSegments: [],
        blocks: [
          {
            id: nextId("blk"),
            captureId: id,
            seq: 0,
            startMs: 0,
            endMs: 0,
            speakerId: spkId,
            text: "",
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
    registerMockMediaFixture(path: string, config: MockMediaFixtureConfig) {
      mockMediaFixtures.set(path.trim(), config);
    },
    registerMockRepoFixture(path: string, config: MockRepoFixtureConfig) {
      mockRepoFixtures.set(path.trim(), structuredClone(config));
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
    enqueueMockLlmResponse(fixture: MockLlmResponseFixture) {
      mockLlmQueue.push(structuredClone(fixture));
    },
    getRecordedPolishPrompts() {
      return structuredClone(recordedPolishPrompts);
    },
    listLlmProviders: async () => {
      const synced = llmProviders.map((p) => ({
        ...p,
        hasApiKey: llmApiKeys.has(p.id),
      }));
      return structuredClone({
        providers: synced,
        activeProviderId: activePolishProviderId,
        activeModel: activePolishModel,
        keyringBackend: "session_memory",
      });
    },
    configureLlmProvider: async (input: ConfigureLlmProviderInput) => {
      const target = llmProviders.find((p) => p.id === input.providerId);
      if (!target) {
        throw new Error(`Unsupported LLM provider '${input.providerId}'`);
      }
      if (input.baseUrl !== undefined) {
        const trimmed = (input.baseUrl ?? "").trim();
        target.baseUrl = trimmed || target.defaultBaseUrl;
      }
      if (input.selectedModel !== undefined) {
        const trimmed = (input.selectedModel ?? "").trim();
        target.selectedModel = trimmed || target.defaultModel;
      }
      if (input.setAsActive === true) {
        activePolishProviderId = target.id;
        activePolishModel = target.selectedModel;
      } else if (
        input.setAsActive === false &&
        activePolishProviderId === target.id
      ) {
        activePolishProviderId = null;
        activePolishModel = null;
      } else if (activePolishProviderId === target.id) {
        activePolishModel = target.selectedModel;
      }
      target.hasApiKey = llmApiKeys.has(target.id);
      return structuredClone(target);
    },
    setLlmProviderApiKey: async (providerId: string, apiKey: string) => {
      const trimmed = apiKey.trim();
      if (!trimmed) {
        throw new Error("Provider API key cannot be empty");
      }
      llmApiKeys.set(providerId, trimmed);
      const target = llmProviders.find((p) => p.id === providerId);
      if (target) target.hasApiKey = true;
      return true;
    },
    clearLlmProviderApiKey: async (providerId: string) => {
      llmApiKeys.delete(providerId);
      const target = llmProviders.find((p) => p.id === providerId);
      if (target) target.hasApiKey = false;
      return false;
    },
    listPolishProfiles: async () => structuredClone(polishProfiles),
    createPolishProfile: async (input: CreatePolishProfileInput) => {
      const name = input.name.trim();
      if (!name) {
        throw new Error("Polish Profile name cannot be empty");
      }
      const tier =
        input.modelFitTier === "deep_reasoning"
          ? "deep_reasoning"
          : "small_friendly";
      const badge =
        tier === "deep_reasoning"
          ? "Deep Reasoning · Claude Sonnet / DeepSeek R1"
          : "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B";
      const created: PolishProfileSummary = {
        id: nextId("prof-custom"),
        name,
        description: input.description.trim(),
        systemPrompt:
          input.systemPrompt.trim() ||
          `Apply ${name} while honoring block Editor Notes.`,
        modelFitTier: tier,
        modelFitBadge: badge,
        defaultProvider: input.defaultProvider || "deepseek",
        defaultModel: input.defaultModel.trim() || "deepseek-chat",
        isBuiltin: false,
      };
      polishProfiles.push(created);
      return structuredClone(created);
    },
    updatePolishProfile: async (input: UpdatePolishProfileInput) => {
      const target = polishProfiles.find((p) => p.id === input.id);
      if (!target) {
        throw new Error(`Polish Profile '${input.id}' not found`);
      }
      if (input.name !== undefined && input.name !== null) {
        const trimmed = input.name.trim();
        if (!trimmed) throw new Error("Polish Profile name cannot be empty");
        if (target.isBuiltin && trimmed !== target.name) {
          throw new Error("Built-in Polish Profile names cannot be renamed");
        }
        target.name = trimmed;
      }
      if (input.description !== undefined && input.description !== null) {
        target.description = input.description.trim();
      }
      if (input.systemPrompt !== undefined && input.systemPrompt !== null) {
        const trimmed = input.systemPrompt.trim();
        if (trimmed) target.systemPrompt = trimmed;
      }
      if (input.modelFitTier !== undefined && input.modelFitTier !== null) {
        target.modelFitTier = input.modelFitTier;
        target.modelFitBadge =
          target.id === "prof-journal-reflection"
            ? "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Local 8B"
            : input.modelFitTier === "deep_reasoning"
              ? "Deep Reasoning · Claude Sonnet / DeepSeek R1"
              : "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B";
      }
      if (input.defaultProvider !== undefined && input.defaultProvider !== null) {
        target.defaultProvider = input.defaultProvider;
      }
      if (input.defaultModel !== undefined && input.defaultModel !== null) {
        const trimmed = input.defaultModel.trim();
        if (trimmed) target.defaultModel = trimmed;
      }
      return structuredClone(target);
    },
    deletePolishProfile: async (profileId: string) => {
      const target = polishProfiles.find((p) => p.id === profileId);
      if (!target) {
        throw new Error(`Polish Profile '${profileId}' not found`);
      }
      if (target.isBuiltin) {
        throw new Error("Built-in Polish Profiles cannot be deleted");
      }
      polishProfiles = polishProfiles.filter((p) => p.id !== profileId);
    },
    runPolishProfile: async (request: RunPolishRequest) => {
      const found = captures.find((c) => c.id === request.captureId);
      if (!found) {
        throw new Error(`Capture '${request.captureId}' not found`);
      }
      const profile =
        polishProfiles.find((p) => p.id === request.profileId) ??
        polishProfiles[0];

      const explicitOverride = request.providerOverride?.trim() || null;
      let resolvedProvider = "offline_local";
      let resolvedModel = "offline-synthesizer";

      if (explicitOverride) {
        if (explicitOverride === "offline_local") {
          resolvedProvider = "offline_local";
          resolvedModel = "offline-synthesizer";
        } else {
          const prov = llmProviders.find((p) => p.id === explicitOverride);
          if (!prov) {
            throw new Error(`Unsupported LLM provider '${explicitOverride}'`);
          }
          if (prov.requiresApiKey && !llmApiKeys.has(prov.id)) {
            throw new Error(
              `No API key connected for ${prov.label}. Open Providers & keys to connect your key in the system keyring`
            );
          }
          resolvedProvider = prov.id;
          resolvedModel = request.modelOverride?.trim() || prov.selectedModel;
        }
      } else if (activePolishProviderId) {
        if (activePolishProviderId === "offline_local") {
          resolvedProvider = "offline_local";
          resolvedModel = "offline-synthesizer";
        } else {
          const prov = llmProviders.find((p) => p.id === activePolishProviderId);
          if (prov) {
            if (prov.requiresApiKey && !llmApiKeys.has(prov.id)) {
              throw new Error(
                `No API key connected for ${prov.label}. Open Providers & keys to connect your key in the system keyring`
              );
            }
            resolvedProvider = prov.id;
            resolvedModel =
              request.modelOverride?.trim() ||
              activePolishModel ||
              prov.selectedModel;
          }
        }
      } else {
        const profProv = llmProviders.find(
          (p) => p.id === profile.defaultProvider
        );
        if (profProv && (!profProv.requiresApiKey || llmApiKeys.has(profProv.id))) {
          resolvedProvider = profProv.id;
          resolvedModel =
            request.modelOverride?.trim() || profile.defaultModel;
        }
      }

      const activeVocabPairs = harnessVocabEntries.filter(
        (v) => v.workspaceId === found.workspaceId && v.status === "active"
      );
      const assembledCtx = assembleWorkspaceContextInMemory(found.workspaceId);
      const matchedActiveSkills = matchSkillsForCaptureInMemory(found).slice(0, 2);
      const meetingNotesTrimmed = (found.meetingNotesMd ?? "").trim();
      const noteLines = found.blocks
        .filter((b) => b.editorNote && b.editorNote.trim().length > 0)
        .map(
          (b) =>
            `- [${formatDurationMs(b.startMs)} / start_ms=${b.startMs}]: ${b.editorNote!.trim()}`
        );
      const transcriptLines = found.blocks.map(
        (b) => `[${formatDurationMs(b.startMs)} / start_ms=${b.startMs}] ${b.text}`
      );
      const promptSections = [`CAPTURE METADATA:\n- Title: ${found.title}`];
      if (activeVocabPairs.length > 0) {
        promptSections.push(
          `HARNESS MEMORY VOCABULARY:\n${activeVocabPairs
            .map((v) => `- "${v.wrongVariant}" -> "${v.canonicalTerm}"`)
            .join("\n")}`
        );
      }
      if (matchedActiveSkills.length > 0) {
        promptSections.push(
          `ACTIVE HARNESS SKILLS:\n${matchedActiveSkills
            .map(
              (m) =>
                `- ${m.skill.name} (${m.skill.skillKind}): ${m.skill.polishInstructions || m.skill.description}`
            )
            .join("\n")}`
        );
      }
      if (assembledCtx.assembledText.trim()) {
        promptSections.push(
          `LINKED WORKSPACE CONTEXT:\n${assembledCtx.assembledText}`
        );
      }
      if (meetingNotesTrimmed) {
        promptSections.push(
          `PRE-MEETING & LIVE USER NOTES (HIGH PRIORITY INTENT):\n${meetingNotesTrimmed}`
        );
      }
      promptSections.push(
        `AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT):\n${
          noteLines.length > 0 ? noteLines.join("\n") : "(None attached)"
        }`
      );
      promptSections.push(
        `SPOKEN TRANSCRIPT (HISTORICAL SOURCE OF TRUTH):\n${transcriptLines.join("\n")}`
      );
      const userPrompt = promptSections.join("\n\n");

      recordedPolishPrompts.push({
        captureId: found.id,
        profileId: profile.id,
        providerId: resolvedProvider,
        model: resolvedModel,
        userPrompt,
      });

      const nextVersion =
        found.polishOutputs.reduce(
          (maxV, p) => Math.max(maxV, p.versionNum),
          0
        ) + 1;

      const queued = mockLlmQueue.shift();
      let summary: string;
      let contentMd: string;
      let candidateTasks: ExtractedPolishTask[] = [];
      let tokensUsed: number;

      if (queued) {
        summary = queued.summary;
        contentMd = queued.contentMd;
        candidateTasks = queued.tasks ?? [];
        tokensUsed = queued.tokensUsed ?? 640;
      } else {
        const bullets: string[] = [
          `- Evaluated ${found.blocks.length} source time blocks in ${found.title}.`,
        ];
        if (meetingNotesTrimmed) {
          const meetingNoteLines = meetingNotesTrimmed
            .split(/\r?\n/)
            .map((l) => l.replace(/^[-*•]\s*/, "").trim())
            .filter(Boolean);
          for (const line of meetingNoteLines) {
            bullets.push(`- Woven Meeting Note: ${line}`);
          }
        }
        for (const blk of found.blocks) {
          if (blk.editorNote && blk.editorNote.trim()) {
            const cleanNote = blk.editorNote.trim();
            bullets.push(
              `- Incorporated Editor Note at ${formatDurationMs(blk.startMs)}: ${cleanNote}`
            );
            const actionMatch = cleanNote.match(/^(?:TODO|Task|Action):\s*(.+)$/i);
            if (actionMatch && actionMatch[1].trim()) {
              candidateTasks.push({
                text: actionMatch[1].trim(),
                owner: null,
                sourceMs: blk.startMs,
              });
            }
          }
        }
        for (const m of matchedActiveSkills) {
          bullets.push(`- Applied Active Skill: ${m.skill.name}`);
        }
        bullets.push(
          `- Stored as sibling tab ${profile.name} · v${nextVersion} alongside Transcript.`
        );
        summary = `Non-destructive ${profile.name} (v${nextVersion}) synthesized from ${found.blocks.length} time-aligned ${found.captureKind} blocks. The spoken Transcript remains untouched.`;
        contentMd = bullets.join("\n");
        tokensUsed =
          520 +
          noteLines.length * 90 +
          (meetingNotesTrimmed ? 80 : 0) +
          matchedActiveSkills.length * 40;
      }

      if (matchedActiveSkills.length > 0) {
        const nowIso = new Date().toISOString();
        const existingApplied: AppliedSkillSummary[] = [
          ...(found.appliedSkills ?? []),
        ];
        for (const m of matchedActiveSkills) {
          const liveSkill = mockSkills.find((s) => s.id === m.skill.id);
          if (liveSkill) {
            liveSkill.usageCount += 1;
            liveSkill.lastAppliedAt = nowIso;
          }
          const already = existingApplied.find(
            (a) => a.skillId === m.skill.id && a.stage === "polish"
          );
          if (!already) {
            existingApplied.push({
              skillId: m.skill.id,
              skillName: m.skill.name,
              stage: "polish",
              feedback: null,
            });
          }
        }
        found.appliedSkills = existingApplied;
      }

      const out: PolishOutputSummary = {
        id: nextId("po"),
        captureId: found.id,
        profileId: profile.id,
        profileName: profile.name,
        versionNum: nextVersion,
        provider: resolvedProvider,
        model: resolvedModel,
        tokensUsed,
        summary,
        contentMd,
        createdAt: new Date().toISOString(),
      };
      found.polishOutputs.unshift(out);
      detectPostPolishDiscrepanciesInMemory(found, summary, contentMd);

      const normalizeDedup = (raw: string): string =>
        raw
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, " ")
          .trim()
          .replace(/\s+/g, " ");

      const seenOpen = new Set<string>(
        found.tasks
          .filter((t) => !t.done)
          .map((t) => normalizeDedup(t.text))
          .filter(Boolean)
      );

      const addedTasks: TaskItem[] = [];
      let deduplicatedTaskCount = 0;

      for (const cand of candidateTasks) {
        const cleanText = cand.text.trim();
        if (!cleanText) continue;
        const key = normalizeDedup(cleanText);
        if (!key || seenOpen.has(key)) {
          deduplicatedTaskCount += 1;
          continue;
        }
        seenOpen.add(key);
        const clampedMs =
          found.durationMs > 0
            ? Math.min(found.durationMs, Math.max(0, cand.sourceMs))
            : Math.max(0, cand.sourceMs);
        const createdTask: TaskItem = {
          id: nextId("tsk"),
          workspaceId: found.workspaceId,
          captureId: found.id,
          captureTitle: found.title,
          sourceMs: clampedMs,
          text: cleanText,
          owner: cand.owner,
          done: false,
        };
        found.tasks.push(createdTask);
        addedTasks.push(createdTask);
      }

      const sessionPolishTokens = captures
        .filter((c) => c.workspaceId === found.workspaceId)
        .flatMap((c) => c.polishOutputs)
        .reduce((acc, p) => acc + p.tokensUsed, 0);

      return structuredClone({
        output: out,
        addedTasks,
        deduplicatedTaskCount,
        sessionPolishTokens,
      });
    },
    getTranscriptionEngineSnapshot: async (workspaceId, captureId) => {
      const wsDefault =
        workspaceTranscriptionDefaults.get(workspaceId) ??
        defaultTranscriptionSelection();
      const capOverride = captureId
        ? captureTranscriptionOverrides.get(captureId) ?? null
        : null;
      const cloudProviders: CloudProviderKeyStatus[] = (
        ["groq_whisper", "openai_audio", "deepgram"] as const
      ).map((prov) => ({
        provider: prov,
        label: cloudProviderDisplayLabel(prov),
        secretKeyName: cloudProviderSecretName(prov),
        hasApiKey: Boolean(cloudApiKeys.get(prov)),
        defaultModel: cloudProviderDefaultModel(prov),
      }));
      const wsJobs = transcriptionJobs.filter(
        (j) => !j.workspaceId || j.workspaceId === workspaceId
      );
      return structuredClone({
        workspaceId,
        captureId: captureId ?? null,
        hardware: gradeInMemoryHardware(mockHardwareProfile),
        models: mockModels,
        workspaceDefault: wsDefault,
        captureOverride: capOverride,
        cloudProviders,
        jobs: wsJobs,
        isRecordingActive: mockRecordingActive,
        activeRunningJobs: 0,
        telemetry: buildInMemoryTelemetry(workspaceId, null),
        runtime: {
          installed: true,
          version: "0.6.0",
          runtimeDir: "~/.local/share/voice-harness/runtime",
          loadedModelPath:
            mockLoadedModelPath ??
            mockModels.find((m) => m.id === wsDefault.localModelId && m.localPath)
              ?.localPath ??
            mockModels.find((m) => m.role === "asr" && m.localPath)?.localPath ??
            null,
          loadedBackend:
            mockLoadedBackend ??
            (wsDefault.computeTarget === "vulkan" && mockHardwareProfile.hasVulkan
              ? "Vulkan0"
              : "CPU"),
          lastLoadMs: 420,
          downloadUrl:
            "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-linux-x86_64-cpu-vulkan.tar.gz",
        },
        detectedLocale: "de",
      });
    },
    setWorkspaceTranscriptionSelection: async (workspaceId, selection) => {
      const prev =
        workspaceTranscriptionDefaults.get(workspaceId) ??
        defaultTranscriptionSelection();
      const cloned = structuredClone(selection);
      workspaceTranscriptionDefaults.set(workspaceId, cloned);
      if (
        prev.computeTarget !== cloned.computeTarget ||
        prev.localModelId !== cloned.localModelId
      ) {
        mockLoadedBackend =
          cloned.computeTarget === "vulkan" && mockHardwareProfile.hasVulkan
            ? "Vulkan0"
            : "CPU";
        const matchedModel = mockModels.find(
          (m) => m.id === cloned.localModelId && m.localPath
        );
        if (matchedModel?.localPath) {
          mockLoadedModelPath = matchedModel.localPath;
        }
      }
      return structuredClone(cloned);
    },
    setCaptureTranscriptionOverride: async (captureId, selection) => {
      if (selection) {
        const cloned = structuredClone(selection);
        captureTranscriptionOverrides.set(captureId, cloned);
        return structuredClone(cloned);
      }
      captureTranscriptionOverrides.delete(captureId);
      return null;
    },
    setCloudSttApiKey: async (provider, apiKey) => {
      const trimmed = apiKey.trim();
      if (!trimmed) {
        throw new Error(`API key for ${provider} cannot be empty`);
      }
      cloudApiKeys.set(provider, trimmed);
      return true;
    },
    clearCloudSttApiKey: async (provider) => {
      cloudApiKeys.delete(provider);
      return false;
    },
    downloadSpeechModel: async (modelId, onProgress) => {
      const target = mockModels.find((m) => m.id === modelId);
      if (!target) {
        throw new Error(`Speech model '${modelId}' not found`);
      }
      const totalBytes = Math.round(target.sizeMib * 1024 * 1024);
      for (const pct of [35, 75, 100]) {
        onProgress?.({
          modelId,
          downloadedBytes: Math.round((totalBytes * pct) / 100),
          totalBytes,
          percent: pct,
        });
      }
      target.availability =
        target.id === "silero-vad-v6.2" ? "bundled" : "ready_downloaded";
      target.availabilityLabel =
        target.id === "silero-vad-v6.2" ? "Ready · Bundled" : "Ready · Local";
      target.localPath = `~/.local/share/voice-harness/models/${target.filename}`;
      target.ggufVersion = 3;
      return structuredClone(target);
    },
    enqueueAndRunTranscription: async (input) => {
      const cap = captures.find((c) => c.id === input.captureId);
      if (!cap) {
        throw new Error(`Capture '${input.captureId}' not found`);
      }
      const effectiveSelection =
        input.overrideSelection ??
        captureTranscriptionOverrides.get(cap.id) ??
        workspaceTranscriptionDefaults.get(cap.workspaceId) ??
        defaultTranscriptionSelection();

      const preferCpuOnly = effectiveSelection.computeTarget === "cpu_only";
      const modelLabel =
        effectiveSelection.backendMode === "local_gguf"
          ? `${effectiveSelection.localModelId} · Q8_0 (${
              preferCpuOnly ? "CPU" : "Vulkan"
            })`
          : `${cloudProviderDisplayLabel(
              effectiveSelection.cloudProvider
            )} · ${effectiveSelection.cloudModel}`;

      if (
        effectiveSelection.backendMode === "cloud_stt" &&
        !cloudApiKeys.get(effectiveSelection.cloudProvider)
      ) {
        throw new Error(
          `${cloudProviderSecretName(
            effectiveSelection.cloudProvider
          )} is not configured for ${cloudProviderDisplayLabel(
            effectiveSelection.cloudProvider
          )}`
        );
      }

      const nowIso = "2026-12-15T16:30:00Z";
      const job: TranscriptionJobSummary = {
        id: nextId("job"),
        workspaceId: cap.workspaceId,
        captureId: cap.id,
        captureTitle: cap.title,
        status: "queued",
        backendMode: effectiveSelection.backendMode,
        modelLabel,
        preferCpuOnly,
        rtfX: null,
        peakRssMib: null,
        errorMessage: null,
        attempts: 0,
        createdAt: nowIso,
        updatedAt: nowIso,
      };
      transcriptionJobs.unshift(job);

      if (mockRecordingActive) {
        return { outcome: "yieldedToRecording" };
      }

      const rtfX =
        effectiveSelection.backendMode === "cloud_stt"
          ? 46.8
          : preferCpuOnly
            ? 34.2
            : 52.4;
      const peakRssMib =
        effectiveSelection.backendMode === "cloud_stt"
          ? 64
          : effectiveSelection.localModelId === "cohere-transcribe-2.0"
            ? 2480
            : effectiveSelection.localModelId === "cohere-transcribe-2.0-nano"
              ? 640
              : 684;

      job.status = "succeeded";
      job.attempts = 1;
      job.rtfX = rtfX;
      job.peakRssMib = peakRssMib;

      cap.asrModel = modelLabel;
      if (cap.blocks.length === 0) {
        cap.blocks = [
          {
            id: nextId("blk"),
            captureId: cap.id,
            seq: 0,
            startMs: 0,
            endMs: Math.max(4_000, cap.durationMs),
            speakerId:
              cap.captureKind === "Capture-Meeting"
                ? cap.speakers[0]?.id ?? null
                : null,
            text: `Transcribed via ${modelLabel} through serial SQLite worker queue.`,
            editorNote: null,
          },
        ];
      }

      const rtfPrefix =
        effectiveSelection.backendMode === "cloud_stt"
          ? "Cloud"
          : preferCpuOnly
            ? "CPU"
            : "Vulkan";
      lastTranscriptionTelemetry = {
        activeModel: modelLabel,
        cpuRtfLabel: `${rtfPrefix} ${rtfX.toFixed(1)}x RTF · ${peakRssMib} MiB`,
      };

      const trackingSettings = getTrackingSettingsInMemory(cap.workspaceId);
      if (trackingSettings.enabled && trackingSettings.autoAnalyzeOnTranscribe) {
        try {
          analyzeCaptureTranscriptInMemory(cap.id, true);
        } catch {
          // Non-fatal: tracking failure never fails transcription
        }
      }

      const telemetry = buildInMemoryTelemetry(cap.workspaceId, cap.asrModel);
      return structuredClone({
        outcome: "processed" as const,
        job,
        capture: cap,
        telemetry,
      });
    },
    processNextTranscriptionJob: async () => {
      if (mockRecordingActive) {
        return { outcome: "yieldedToRecording" };
      }
      let nextQueued: TranscriptionJobSummary | undefined;
      for (let i = transcriptionJobs.length - 1; i >= 0; i -= 1) {
        if (transcriptionJobs[i].status === "queued") {
          nextQueued = transcriptionJobs[i];
          break;
        }
      }
      if (!nextQueued) {
        return { outcome: "emptyQueue" };
      }
      const cap = captures.find((c) => c.id === nextQueued.captureId);
      if (!cap) {
        nextQueued.status = "failed";
        nextQueued.errorMessage = `Capture '${nextQueued.captureId}' not found`;
        throw new Error(nextQueued.errorMessage);
      }

      const effectiveSelection =
        captureTranscriptionOverrides.get(cap.id) ??
        workspaceTranscriptionDefaults.get(cap.workspaceId) ??
        defaultTranscriptionSelection();

      if (
        effectiveSelection.backendMode === "cloud_stt" &&
        !cloudApiKeys.get(effectiveSelection.cloudProvider)
      ) {
        nextQueued.status = "failed";
        nextQueued.attempts += 1;
        nextQueued.errorMessage = `${cloudProviderSecretName(
          effectiveSelection.cloudProvider
        )} is not configured`;
        throw new Error(nextQueued.errorMessage);
      }

      const preferCpuOnly = nextQueued.preferCpuOnly;
      const rtfX =
        nextQueued.backendMode === "cloud_stt"
          ? 46.8
          : preferCpuOnly
            ? 34.2
            : 52.4;
      const peakRssMib = nextQueued.backendMode === "cloud_stt" ? 64 : 684;

      nextQueued.status = "succeeded";
      nextQueued.attempts += 1;
      nextQueued.rtfX = rtfX;
      nextQueued.peakRssMib = peakRssMib;
      cap.asrModel = nextQueued.modelLabel;

      const rtfPrefix =
        nextQueued.backendMode === "cloud_stt"
          ? "Cloud"
          : preferCpuOnly
            ? "CPU"
            : "Vulkan";
      lastTranscriptionTelemetry = {
        activeModel: nextQueued.modelLabel,
        cpuRtfLabel: `${rtfPrefix} ${rtfX.toFixed(1)}x RTF · ${peakRssMib} MiB`,
      };

      const trackingSettings = getTrackingSettingsInMemory(cap.workspaceId);
      if (trackingSettings.enabled && trackingSettings.autoAnalyzeOnTranscribe) {
        try {
          analyzeCaptureTranscriptInMemory(cap.id, true);
        } catch {
          // Non-fatal: tracking failure never fails transcription
        }
      }

      const telemetry = buildInMemoryTelemetry(cap.workspaceId, cap.asrModel);
      return structuredClone({
        outcome: "processed" as const,
        job: nextQueued,
        capture: cap,
        telemetry,
      });
    },
    setMockDetectedStreams: (streams: DetectedAudioStream[]) => {
      mockDetectedStreams = structuredClone(streams);
    },
    advanceMockRecordingClock: (
      deltaMs: number,
      micLevel?: number,
      appLevel?: number
    ) => {
      if (recordingStatus.state === "recording") {
        recordingAccumulatedMs += Math.max(0, deltaMs);
        recordingStatus.elapsedMs =
          recordingAccumulatedMs +
          (recordingResumedAtWallMs !== null
            ? Math.max(0, Date.now() - recordingResumedAtWallMs)
            : 0);
        if (micLevel !== undefined) recordingStatus.micLevel = micLevel;
        if (appLevel !== undefined) recordingStatus.appLevel = appLevel;
      }
    },
    listCaptureStreams: async () =>
      structuredClone(prioritizeDetectedStreamsInMemory(mockDetectedStreams)),
    listSourceRules: async (workspaceId: string) => {
      const existing =
        sourceRulesByWorkspace.get(workspaceId) ??
        defaultSourceRulesForWorkspace(workspaceId);
      sourceRulesByWorkspace.set(workspaceId, existing);
      return structuredClone(
        [...existing].sort((a, b) => b.priority - a.priority)
      );
    },
    upsertSourceRule: async (input: UpsertSourceRuleInput) => {
      const list =
        sourceRulesByWorkspace.get(input.workspaceId) ??
        defaultSourceRulesForWorkspace(input.workspaceId);
      const matchField: SourceRuleMatchField = input.matchField ?? "any";
      const targetSubArea =
        input.targetArea === "Unsorted" ? null : input.targetSubArea ?? null;
      const captureKind: CaptureKind =
        input.captureKind ??
        (input.targetArea === "Meetings" || input.targetArea === "Conversations"
          ? "Capture-Meeting"
          : "Capture-Single");
      const enabled = input.enabled ?? true;
      const priority = input.priority ?? 100;

      if (input.id) {
        const idx = list.findIndex((r) => r.id === input.id);
        if (idx >= 0) {
          list[idx] = {
            ...list[idx],
            matchPattern: input.matchPattern.trim(),
            matchField,
            targetArea: input.targetArea,
            targetSubArea,
            captureKind,
            enabled,
            priority,
          };
          sourceRulesByWorkspace.set(input.workspaceId, list);
          return structuredClone(list[idx]);
        }
      }

      const created: SourceRule = {
        id: input.id ?? nextId("sr"),
        workspaceId: input.workspaceId,
        matchPattern: input.matchPattern.trim(),
        matchField,
        targetArea: input.targetArea,
        targetSubArea,
        captureKind,
        enabled,
        priority,
        createdAt: "2026-12-15T16:00:00Z",
      };
      list.unshift(created);
      sourceRulesByWorkspace.set(input.workspaceId, list);
      return structuredClone(created);
    },
    toggleSourceRule: async (ruleId: string, enabled: boolean) => {
      for (const [wsId, list] of sourceRulesByWorkspace.entries()) {
        const idx = list.findIndex((r) => r.id === ruleId);
        if (idx >= 0) {
          list[idx] = { ...list[idx], enabled };
          sourceRulesByWorkspace.set(wsId, list);
          return structuredClone(list[idx]);
        }
      }
      throw new Error(`Source Rule '${ruleId}' not found`);
    },
    deleteSourceRule: async (ruleId: string) => {
      for (const [wsId, list] of sourceRulesByWorkspace.entries()) {
        const idx = list.findIndex((r) => r.id === ruleId);
        if (idx >= 0) {
          list.splice(idx, 1);
          sourceRulesByWorkspace.set(wsId, list);
          return;
        }
      }
      throw new Error(`Source Rule '${ruleId}' not found`);
    },
    inspectRecordingSetup: async (workspaceId: string) => {
      const detectedStreams =
        prioritizeDetectedStreamsInMemory(mockDetectedStreams);
      const sourceRules =
        sourceRulesByWorkspace.get(workspaceId) ??
        defaultSourceRulesForWorkspace(workspaceId);
      sourceRulesByWorkspace.set(workspaceId, sourceRules);
      const matchedRule = matchStreamsWithSourceRulesInMemory(
        detectedStreams,
        sourceRules
      );

      if (matchedRule) {
        return structuredClone({
          detectedStreams,
          sourceRules,
          matchedRule,
          preselectedStreamNodeIds:
            matchedRule.rule.captureKind === "Capture-Meeting"
              ? [matchedRule.matchedStream.nodeId]
              : [],
          suggestedCaptureKind: matchedRule.rule.captureKind,
          suggestedArea: matchedRule.rule.targetArea,
          suggestedSubArea: matchedRule.rule.targetSubArea,
          autoStarted: false,
        });
      }

      const activeCall = detectedStreams.find(
        (s) => s.hasActiveOutput && s.hasActiveMic
      );
      return structuredClone({
        detectedStreams,
        sourceRules,
        matchedRule: null,
        preselectedStreamNodeIds: activeCall ? [activeCall.nodeId] : [],
        suggestedCaptureKind: activeCall ? "Capture-Meeting" : "Capture-Single",
        suggestedArea: "Unsorted",
        suggestedSubArea: null,
        autoStarted: false,
      });
    },
    getRecordingStatus: async () => {
      const liveElapsedMs =
        recordingStatus.state === "idle"
          ? 0
          : recordingAccumulatedMs +
            (recordingStatus.state === "recording" &&
            recordingResumedAtWallMs !== null
              ? Math.max(0, Date.now() - recordingResumedAtWallMs)
              : 0);
      const isRecording = recordingStatus.state === "recording";
      return structuredClone({
        ...recordingStatus,
        elapsedMs: liveElapsedMs,
        micLevel: isRecording
          ? Math.max(0.25, recordingStatus.micLevel || 0.62)
          : recordingStatus.micLevel,
        appLevel:
          isRecording && recordingStatus.captureKind === "Capture-Meeting"
            ? Math.max(0.2, recordingStatus.appLevel || 0.48)
            : recordingStatus.appLevel,
        micSilentSecs: recordingStatus.micSilentSecs ?? 0,
        appSilentSecs: recordingStatus.appSilentSecs ?? 0,
      });
    },
    startRecordingSession: async (request: StartRecordingRequest) => {
      const detectedStreams =
        prioritizeDetectedStreamsInMemory(mockDetectedStreams);
      const sourceRules =
        sourceRulesByWorkspace.get(request.workspaceId) ??
        defaultSourceRulesForWorkspace(request.workspaceId);
      const matched = matchStreamsWithSourceRulesInMemory(
        detectedStreams,
        sourceRules
      );
      const selectedIds =
        request.selectedStreamNodeIds ??
        (matched && matched.rule.captureKind === "Capture-Meeting"
          ? [matched.matchedStream.nodeId]
          : []);
      const selectedStreams = detectedStreams.filter((s) =>
        selectedIds.includes(s.nodeId)
      );
      const captureKind: CaptureKind =
        request.captureKind ??
        (selectedStreams.length > 0 ? "Capture-Meeting" : "Capture-Single");
      const lockRule = request.lockRuleDestination ?? true;
      const targetArea: Area =
        request.targetArea ??
        (lockRule && matched ? matched.rule.targetArea : "Unsorted");
      const targetSubArea: string | null =
        targetArea === "Unsorted"
          ? null
          : request.targetSubArea !== undefined
            ? request.targetSubArea
            : lockRule && matched
              ? matched.rule.targetSubArea
              : null;

      recordingAccumulatedMs = 1_000;
      recordingResumedAtWallMs = Date.now();
      recordingPreparedCaptureId = request.preparedCaptureId?.trim() || null;
      recordingStatus = {
        state: "recording",
        sessionId: nextId("rec"),
        workspaceId: request.workspaceId,
        title: request.title?.trim() || null,
        elapsedMs: recordingAccumulatedMs,
        micLevel: 0.62,
        appLevel:
          captureKind === "Capture-Meeting" && selectedStreams.length > 0
            ? 0.48
            : 0,
        micSilentSecs: 0,
        appSilentSecs: 0,
        captureKind,
        selectedStreams:
          captureKind === "Capture-Meeting" ? selectedStreams : [],
        targetArea,
        targetSubArea,
        matchedRuleLabel: matched?.ruleLabel ?? null,
      };
      return structuredClone(recordingStatus);
    },
    pauseRecordingSession: async () => {
      if (recordingStatus.state === "idle") {
        throw new Error("No active recording session to pause");
      }
      if (
        recordingStatus.state === "recording" &&
        recordingResumedAtWallMs !== null
      ) {
        recordingAccumulatedMs += Math.max(
          0,
          Date.now() - recordingResumedAtWallMs
        );
      }
      recordingResumedAtWallMs = null;
      recordingStatus = {
        ...recordingStatus,
        state: "paused",
        elapsedMs: recordingAccumulatedMs,
        micLevel: 0,
        appLevel: 0,
        micSilentSecs: 0,
        appSilentSecs: 0,
      };
      return structuredClone(recordingStatus);
    },
    resumeRecordingSession: async () => {
      if (recordingStatus.state === "idle") {
        throw new Error("No active recording session to resume");
      }
      if (
        recordingStatus.state !== "recording" ||
        recordingResumedAtWallMs === null
      ) {
        recordingResumedAtWallMs = Date.now();
      }
      recordingStatus = {
        ...recordingStatus,
        state: "recording",
        elapsedMs:
          recordingAccumulatedMs +
          Math.max(0, Date.now() - recordingResumedAtWallMs),
        micLevel: 0.58,
        appLevel:
          recordingStatus.captureKind === "Capture-Meeting" &&
          recordingStatus.selectedStreams.length > 0
            ? 0.44
            : 0,
        micSilentSecs: 0,
        appSilentSecs: 0,
      };
      return structuredClone(recordingStatus);
    },
    stopRecordingSession: async () => {
      if (recordingStatus.state === "idle" || !recordingStatus.workspaceId) {
        throw new Error("No active recording session to stop");
      }
      const finalElapsedMs =
        recordingAccumulatedMs +
        (recordingStatus.state === "recording" &&
        recordingResumedAtWallMs !== null
          ? Math.max(0, Date.now() - recordingResumedAtWallMs)
          : 0);
      const snap = { ...recordingStatus, elapsedMs: finalElapsedMs };
      const preparedId = recordingPreparedCaptureId;
      recordingStatus = { ...IDLE_RECORDING_STATUS };
      recordingAccumulatedMs = 0;
      recordingResumedAtWallMs = null;
      recordingPreparedCaptureId = null;

      let inheritedMeetingNotesMd: string | undefined;
      let inheritedPreMeetingSnapshot: string | null | undefined;
      if (preparedId) {
        const placeholderIdx = captures.findIndex((c) => c.id === preparedId);
        if (placeholderIdx >= 0) {
          const placeholder = captures[placeholderIdx];
          if (placeholder.meetingNotesMd !== undefined) {
            inheritedMeetingNotesMd = placeholder.meetingNotesMd;
          }
          if (placeholder.preMeetingNotesSnapshot !== undefined) {
            inheritedPreMeetingSnapshot = placeholder.preMeetingNotesSnapshot;
          }
          const hasNonEmptyBlocks = placeholder.blocks.some(
            (b) => b.text.trim().length > 0
          );
          const hasMedia = Boolean(placeholder.mediaPath);
          if (!hasNonEmptyBlocks && !hasMedia) {
            captures.splice(placeholderIdx, 1);
          }
        }
      }

      const id = nextId("cap");
      const isDual =
        snap.captureKind === "Capture-Meeting" &&
        snap.selectedStreams.length > 0;
      const appNames = snap.selectedStreams.map((s) => s.displayName);
      const defaultTitle =
        snap.title ||
        (snap.captureKind === "Capture-Meeting"
          ? appNames[0]
            ? `${appNames[0]} Session`
            : "Dual-Track Session"
          : "Voice Note");
      const durationMs = Math.max(4_000, snap.elapsedMs);
      const primaryMediaPath = `~/.local/share/voice-harness/media/${id}.opus`;

      const speakers =
        snap.captureKind === "Capture-Meeting"
          ? [
              {
                id: `${id}-spk-you`,
                slotId: "spk-you",
                name: "You (Mic)",
                isSelf: true,
                colorVar: "--spk-1",
                talkMs: Math.floor(durationMs * 0.5),
                sharePct: 50,
              },
              {
                id: `${id}-spk-app`,
                slotId: "spk-app",
                name: appNames[0] ?? "App / Speakers",
                isSelf: false,
                colorVar: "--spk-2",
                talkMs: durationMs - Math.floor(durationMs * 0.5),
                sharePct: 50,
              },
            ]
          : [];

      const created: CaptureDetail = {
        id,
        workspaceId: snap.workspaceId ?? activeWorkspaceId,
        title: defaultTitle,
        captureKind: snap.captureKind,
        area: snap.targetArea,
        subArea: snap.targetSubArea,
        folder: null,
        pinned: false,
        mediaType: "audio",
        mediaStorageKind: "managed",
        mediaPath: primaryMediaPath,
        sourceLabel: isDual
          ? `${appNames.join(" + ")} + Mic · Dual-track 48 kHz (.opus)`
          : "Default Mic · Mono 48 kHz (.opus)",
        asrModel: "parakeet-ultra · Q8_0 (CPU)",
        durationMs,
        waveformPeaks20hz: [38, 64, 92, 118, 86, 72, 104, 132, 96, 58, 74, 88],
        waveformChannels: isDual ? 2 : 1,
        suggestedDestination:
          snap.targetArea === "Unsorted" && snap.matchedRuleLabel
            ? {
                area: "Conversations",
                subArea: null,
                rule: snap.matchedRuleLabel,
              }
            : null,
        tags: [],
        recordedAt: "2026-12-15T16:30:00Z",
        dateGroup: "Today",
        speakers,
        timelineSegments:
          speakers.length === 2
            ? [
                {
                  speakerId: speakers[0].id,
                  startMs: 0,
                  endMs: Math.floor(durationMs * 0.5),
                  startPct: 0,
                  widthPct: 50,
                },
                {
                  speakerId: speakers[1].id,
                  startMs: Math.floor(durationMs * 0.5),
                  endMs: durationMs,
                  startPct: 50,
                  widthPct: 50,
                },
              ]
            : [],
        blocks: [
          {
            id: nextId("blk"),
            captureId: id,
            seq: 0,
            startMs: 0,
            endMs: durationMs,
            speakerId: speakers[0]?.id ?? null,
            text: "Queued for local CPU transcription.",
            editorNote: null,
          },
        ],
        polishOutputs: [],
        tasks: [],
        ...(inheritedMeetingNotesMd !== undefined
          ? { meetingNotesMd: inheritedMeetingNotesMd }
          : {}),
        ...(inheritedPreMeetingSnapshot !== undefined
          ? { preMeetingNotesSnapshot: inheritedPreMeetingSnapshot }
          : {}),
      };

      captures.unshift(created);
      recomputeWorkspaceCounts();

      const wsSelection =
        workspaceTranscriptionDefaults.get(created.workspaceId) ??
        defaultTranscriptionSelection();
      const preferCpuOnly = wsSelection.computeTarget === "cpu_only";
      const modelLabel =
        wsSelection.backendMode === "local_gguf"
          ? `${wsSelection.localModelId} · Q8_0 (${
              preferCpuOnly ? "CPU" : "Vulkan"
            })`
          : `${cloudProviderDisplayLabel(wsSelection.cloudProvider)} · ${
              wsSelection.cloudModel
            }`;
      const queuedJobId = nextId("job");
      transcriptionJobs.unshift({
        id: queuedJobId,
        workspaceId: created.workspaceId,
        captureId: created.id,
        captureTitle: created.title,
        status: "queued",
        backendMode: wsSelection.backendMode,
        modelLabel,
        preferCpuOnly,
        rtfX: null,
        peakRssMib: null,
        errorMessage: null,
        attempts: 0,
        createdAt: "2026-12-15T16:30:00Z",
        updatedAt: "2026-12-15T16:30:00Z",
      });

      return structuredClone({
        capture: created,
        primaryMediaPath,
        micScratchWavPath: `/tmp/vh-scratch/${id}_mic_16k.wav`,
        appScratchWavPath: isDual ? `/tmp/vh-scratch/${id}_app_16k.wav` : null,
        queuedJobId,
      });
    },
    getTelemetry: async (workspaceId, activeModel) =>
      structuredClone(buildInMemoryTelemetry(workspaceId, activeModel ?? null)),
    getHarnessMemorySnapshot: async (workspaceId) =>
      structuredClone({
        workspaceId,
        memoryCards: harnessVocabEntries.filter(
          (e) => e.workspaceId === workspaceId && e.status === "pending_card"
        ),
        vocabulary: harnessVocabEntries.filter(
          (e) => e.workspaceId === workspaceId && e.status !== "pending_card"
        ),
        context: assembleWorkspaceContextInMemory(workspaceId),
        telemetry: buildInMemoryTelemetry(workspaceId, null),
      }),
    listMemoryCards: async (workspaceId) =>
      structuredClone(
        harnessVocabEntries.filter(
          (e) => e.workspaceId === workspaceId && e.status === "pending_card"
        )
      ),
    listHarnessVocab: async (workspaceId) =>
      structuredClone(
        harnessVocabEntries.filter(
          (e) => e.workspaceId === workspaceId && e.status !== "pending_card"
        )
      ),
    confirmMemoryCard: async (input: ConfirmMemoryCardInput) => {
      const target = harnessVocabEntries.find((e) => e.id === input.cardId);
      if (!target) {
        throw new Error(`Memory Card '${input.cardId}' not found`);
      }
      const canonical =
        input.canonicalTerm && input.canonicalTerm.trim()
          ? input.canonicalTerm.trim()
          : target.canonicalTerm;
      target.canonicalTerm = canonical;
      target.status = "active";
      target.confidence = Math.max(target.confidence, 0.96);
      if (!target.candidates.includes(canonical)) {
        target.candidates.unshift(canonical);
      }

      // Remove duplicate pending cards for the same spoken variant in this Workspace
      harnessVocabEntries = harnessVocabEntries.filter(
        (e) =>
          e.id === target.id ||
          !(
            e.workspaceId === target.workspaceId &&
            e.status === "pending_card" &&
            e.wrongVariant.trim().toLowerCase() ===
              target.wrongVariant.trim().toLowerCase()
          )
      );

      const shouldSelfHeal = input.selfHeal ?? true;
      const healReport = shouldSelfHeal
        ? selfHealWorkspaceInMemory(
            target.workspaceId,
            target.id,
            target.wrongVariant,
            target.canonicalTerm
          )
        : null;

      return structuredClone({
        entry: target,
        healReport,
        telemetry: buildInMemoryTelemetry(target.workspaceId, null),
      });
    },
    ignoreMemoryCard: async (cardId: string) => {
      const target = harnessVocabEntries.find((e) => e.id === cardId);
      if (!target) {
        throw new Error(`Memory Card '${cardId}' not found`);
      }
      target.status = "ignored";
      return structuredClone(target);
    },
    upsertHarnessVocab: async (input: UpsertHarnessVocabInput) => {
      const wrong = input.wrongVariant.trim();
      const canonical = input.canonicalTerm.trim();
      if (!wrong || !canonical) {
        throw new Error(
          "Both spoken variant and canonical spelling are required"
        );
      }
      const status: HarnessVocabStatus = input.status ?? "active";

      if (input.id) {
        const byId = harnessVocabEntries.find((e) => e.id === input.id);
        if (byId) {
          byId.wrongVariant = wrong;
          byId.canonicalTerm = canonical;
          byId.status = status;
          if (!byId.candidates.includes(canonical)) {
            byId.candidates.unshift(canonical);
          }
          return structuredClone(byId);
        }
      }

      const existing = harnessVocabEntries.find(
        (e) =>
          e.workspaceId === input.workspaceId &&
          e.wrongVariant.trim().toLowerCase() === wrong.toLowerCase()
      );
      if (existing) {
        existing.wrongVariant = wrong;
        existing.canonicalTerm = canonical;
        existing.status = status;
        existing.confidence = 0.98;
        if (!existing.candidates.includes(canonical)) {
          existing.candidates.unshift(canonical);
        }
        return structuredClone(existing);
      }

      const created: HarnessVocabEntry = {
        id: nextId("voc"),
        workspaceId: input.workspaceId,
        wrongVariant: wrong,
        canonicalTerm: canonical,
        confidence: 0.98,
        status,
        captureId: null,
        captureTitle: null,
        blockId: null,
        startMs: null,
        endMs: null,
        contextSentence: null,
        candidates: [canonical],
        createdAt: "2026-12-15T17:00:00Z",
      };
      harnessVocabEntries.unshift(created);
      return structuredClone(created);
    },
    deleteHarnessVocab: async (vocabId: string) => {
      const exists = harnessVocabEntries.some((e) => e.id === vocabId);
      if (!exists) {
        throw new Error(`Harness Memory entry '${vocabId}' not found`);
      }
      harnessVocabEntries = harnessVocabEntries.filter((e) => e.id !== vocabId);
    },
    selfHealWorkspaceVocab: async (vocabId: string) => {
      const entry = harnessVocabEntries.find((e) => e.id === vocabId);
      if (!entry) {
        throw new Error(`Harness Memory entry '${vocabId}' not found`);
      }
      return structuredClone(
        selfHealWorkspaceInMemory(
          entry.workspaceId,
          entry.id,
          entry.wrongVariant,
          entry.canonicalTerm
        )
      );
    },
    revertTranscriptBlockHeal: async (blockId, healId) => {
      for (const cap of captures) {
        const blk = cap.blocks.find((b) => b.id === blockId);
        if (!blk) continue;
        const history = blk.healedHistory ?? [];
        if (history.length === 0) {
          throw new Error(
            "Transcript block has no self-heal history to revert"
          );
        }
        const idx =
          healId && healId.trim()
            ? history.findIndex((h) => h.healId === healId.trim())
            : history.length - 1;
        if (idx < 0) {
          throw new Error(
            `Heal record '${healId}' not found on block '${blockId}'`
          );
        }
        const target = history[idx];
        blk.text = target.previousText;
        blk.words = interpolateWordAnchors(blk.text, blk.startMs, blk.endMs);
        blk.healedHistory = history.slice(0, idx);
        blockEditBursts.delete(blockId);
        return structuredClone(blk);
      }
      throw new Error(`Block '${blockId}' not found`);
    },
    listWorkspaceContextSources: async (workspaceId) =>
      structuredClone(
        workspaceContextSources.filter((s) => s.workspaceId === workspaceId)
      ),
    addWorkspaceContextSource: async (
      input: AddWorkspaceContextSourceInput
    ) => {
      const pathOrContent = input.pathOrContent.trim();
      if (!pathOrContent) {
        throw new Error("Context path or note content cannot be empty");
      }
      const defaultLabel =
        input.sourceKind === "note"
          ? pathOrContent.split("\n")[0].trim().slice(0, 32) || "Durable note"
          : pathOrContent
              .replace(/[/\\]+$/, "")
              .split(/[/\\]/)
              .pop() || pathOrContent;
      const label =
        input.label && input.label.trim() ? input.label.trim() : defaultLabel;
      const defaultBudget = input.sourceKind === "note" ? 800 : 1500;
      const tokenBudget = Math.min(
        MAX_WORKSPACE_CONTEXT_TOKENS,
        Math.max(64, Math.round(input.tokenBudget ?? defaultBudget))
      );
      const created: WorkspaceContextSource = {
        id: nextId("ctx"),
        workspaceId: input.workspaceId,
        sourceKind: input.sourceKind,
        label,
        pathOrContent,
        tokenBudget,
        enabled: true,
        createdAt: "2026-12-15T17:00:00Z",
      };
      workspaceContextSources.push(created);
      return structuredClone(created);
    },
    toggleWorkspaceContextSource: async (sourceId, enabled) => {
      const target = workspaceContextSources.find((s) => s.id === sourceId);
      if (!target) {
        throw new Error(`Context source '${sourceId}' not found`);
      }
      target.enabled = enabled;
      return structuredClone(target);
    },
    removeWorkspaceContextSource: async (sourceId) => {
      const exists = workspaceContextSources.some((s) => s.id === sourceId);
      if (!exists) {
        throw new Error(`Context source '${sourceId}' not found`);
      }
      workspaceContextSources = workspaceContextSources.filter(
        (s) => s.id !== sourceId
      );
    },
    assembleWorkspaceContext: async (workspaceId) =>
      structuredClone(assembleWorkspaceContextInMemory(workspaceId)),
    getMcpConnectorStatus: async () => structuredClone(buildMcpStatusInMemory()),
    installClaudeDesktopMcp: async () => {
      mcpInstalled = true;
      return structuredClone(buildMcpStatusInMemory());
    },
    getTrackingSnapshot: async (workspaceId, captureId) => {
      const settings = getTrackingSettingsInMemory(workspaceId);
      const activeCaptureInsight = captureId
        ? captureInsightsByCaptureId.get(captureId) ?? null
        : null;
      const projectTracks = projectTracksByWorkspace.get(workspaceId) ?? [];
      return structuredClone({
        settings,
        activeCaptureInsight,
        projectTracks,
      });
    },
    updateTrackingSettings: async (input: UpdateTrackingSettingsInput) => {
      const current = getTrackingSettingsInMemory(input.workspaceId);
      const updated: TrackingSettings = {
        workspaceId: input.workspaceId,
        enabled:
          input.enabled !== undefined && input.enabled !== null
            ? input.enabled
            : current.enabled,
        autoAnalyzeOnTranscribe:
          input.autoAnalyzeOnTranscribe !== undefined &&
          input.autoAnalyzeOnTranscribe !== null
            ? input.autoAnalyzeOnTranscribe
            : current.autoAnalyzeOnTranscribe,
        trackOutcomes:
          input.trackOutcomes !== undefined && input.trackOutcomes !== null
            ? input.trackOutcomes
            : current.trackOutcomes,
        trackMeetingProgress:
          input.trackMeetingProgress !== undefined &&
          input.trackMeetingProgress !== null
            ? input.trackMeetingProgress
            : current.trackMeetingProgress,
        trackProjectTracks:
          input.trackProjectTracks !== undefined &&
          input.trackProjectTracks !== null
            ? input.trackProjectTracks
            : current.trackProjectTracks,
      };
      trackingSettingsByWorkspace.set(input.workspaceId, updated);
      return structuredClone(updated);
    },
    analyzeCaptureTranscript: async (captureId, useLlm = false) =>
      structuredClone(analyzeCaptureTranscriptInMemory(captureId, useLlm)),
    upsertProjectTrack: async (
      workspaceId,
      name,
      status,
      progressPercent,
      latestOutcome
    ) => {
      const created = upsertProjectTrackInMemory(
        workspaceId,
        name,
        status,
        progressPercent,
        latestOutcome,
        null,
        null
      );
      return structuredClone(created);
    },
    deleteProjectTrack: async (trackId) => {
      for (const [wsId, list] of projectTracksByWorkspace.entries()) {
        const idx = list.findIndex((t) => t.id === trackId);
        if (idx >= 0) {
          list.splice(idx, 1);
          projectTracksByWorkspace.set(wsId, list);
          return;
        }
      }
      throw new Error(`Project track '${trackId}' not found`);
    },
    getCaptureWorkbenchPrefs: async () =>
      structuredClone(captureWorkbenchPrefs),
    updateCaptureWorkbenchPrefs: async (prefs) => {
      captureWorkbenchPrefs = {
        autoMeetingMonitor: Boolean(prefs.autoMeetingMonitor),
        autoStartOnRuleMatch: Boolean(prefs.autoStartOnRuleMatch),
        copyDictationToClipboard: Boolean(prefs.copyDictationToClipboard),
        preferredMicDeviceId:
          prefs.preferredMicDeviceId !== undefined
            ? prefs.preferredMicDeviceId
            : captureWorkbenchPrefs.preferredMicDeviceId ?? null,
        autoPasteDictation:
          prefs.autoPasteDictation !== undefined
            ? Boolean(prefs.autoPasteDictation)
            : captureWorkbenchPrefs.autoPasteDictation,
        pasteShortcutStyle:
          prefs.pasteShortcutStyle !== undefined
            ? prefs.pasteShortcutStyle
            : captureWorkbenchPrefs.pasteShortcutStyle,
        autoWrapMeetings:
          prefs.autoWrapMeetings !== undefined
            ? Boolean(prefs.autoWrapMeetings)
            : captureWorkbenchPrefs.autoWrapMeetings ?? true,
        minimizeToTrayOnClose:
          prefs.minimizeToTrayOnClose !== undefined
            ? Boolean(prefs.minimizeToTrayOnClose)
            : captureWorkbenchPrefs.minimizeToTrayOnClose ?? true,
        launchAtLogin:
          prefs.launchAtLogin !== undefined
            ? Boolean(prefs.launchAtLogin)
            : captureWorkbenchPrefs.launchAtLogin ?? false,
        autoTagOnTranscribe:
          prefs.autoTagOnTranscribe !== undefined
            ? Boolean(prefs.autoTagOnTranscribe)
            : captureWorkbenchPrefs.autoTagOnTranscribe ?? true,
        companionPillEnabled:
          prefs.companionPillEnabled !== undefined
            ? Boolean(prefs.companionPillEnabled)
            : captureWorkbenchPrefs.companionPillEnabled ?? true,
      };
      return structuredClone(captureWorkbenchPrefs);
    },
    installNativeRuntime: async () => ({
      installed: true,
      version: "0.6.0",
      runtimeDir: "~/.local/share/voice-harness/runtime",
      loadedModelPath: null,
      loadedBackend: "Vulkan0",
      lastLoadMs: 310,
      downloadUrl:
        "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-linux-x86_64-cpu-vulkan.tar.gz",
    }),
    warmupTranscriptionModel: async (workspaceId) => {
      const wsSelection =
        workspaceTranscriptionDefaults.get(workspaceId) ??
        defaultTranscriptionSelection();
      const backend =
        wsSelection.computeTarget === "vulkan" && mockHardwareProfile.hasVulkan
          ? "Vulkan0"
          : "CPU";
      const selectedModel =
        mockModels.find(
          (m) => m.id === wsSelection.localModelId && m.localPath
        ) ??
        mockModels.find((m) => m.role === "asr" && m.localPath) ??
        null;
      const modelPath =
        selectedModel?.localPath ??
        "~/.local/share/com.pais.handy/models/parakeet-ultra-Q8_0.gguf";
      mockLoadedBackend = backend;
      mockLoadedModelPath = modelPath;
      return {
        installed: true,
        version: "0.6.0",
        runtimeDir: "~/.local/share/voice-harness/runtime",
        loadedModelPath: modelPath,
        loadedBackend: backend,
        lastLoadMs: 380,
        downloadUrl:
          "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-linux-x86_64-cpu-vulkan.tar.gz",
      };
    },
    getNotionConfig: async () => structuredClone(mockNotionConfig),
    updateNotionConfig: async (input) => {
      mockNotionConfig = {
        ...mockNotionConfig,
        parentKind: input.parentKind ?? mockNotionConfig.parentKind,
        parentId: (input.parentId ?? mockNotionConfig.parentId).trim(),
        apiBaseUrl:
          input.apiBaseUrl !== undefined
            ? input.apiBaseUrl.trim() || null
            : mockNotionConfig.apiBaseUrl,
        titleProperty:
          input.titleProperty !== undefined
            ? input.titleProperty.trim() || "Name"
            : mockNotionConfig.titleProperty ?? "Name",
        includeTranscript:
          input.includeTranscript !== undefined
            ? input.includeTranscript
            : mockNotionConfig.includeTranscript ?? true,
      };
      return structuredClone(mockNotionConfig);
    },
    setNotionApiKey: async (apiKey) => {
      if (!apiKey.trim()) throw new Error("Notion API key cannot be empty");
      mockNotionConfig = { ...mockNotionConfig, hasApiKey: true };
      return structuredClone(mockNotionConfig);
    },
    clearNotionApiKey: async () => {
      mockNotionConfig = { ...mockNotionConfig, hasApiKey: false };
      return structuredClone(mockNotionConfig);
    },
    testNotionConnection: async () => {
      if (!mockNotionConfig.hasApiKey) {
        return {
          ok: false,
          botName: null,
          targetTitle: null,
          targetKind: mockNotionConfig.parentKind,
          message: "Notion API token is not configured.",
        };
      }
      if (!mockNotionConfig.parentId) {
        return {
          ok: true,
          botName: "Voice Harness Integration",
          targetTitle: null,
          targetKind: mockNotionConfig.parentKind,
          message: "Token valid (Voice Harness Integration), set a target Page/Database ID.",
        };
      }
      return {
        ok: true,
        botName: "Voice Harness Integration",
        targetTitle:
          mockNotionConfig.parentKind === "database"
            ? "Meetings Database"
            : "Voice Harness Inbox",
        targetKind: mockNotionConfig.parentKind,
        message: `Connected to ${
          mockNotionConfig.parentKind === "database"
            ? "Meetings Database"
            : "Voice Harness Inbox"
        } via Voice Harness Integration.`,
      };
    },
    exportCaptureToNotion: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      if (!mockNotionConfig.hasApiKey || !mockNotionConfig.parentId) {
        throw new Error("Configure Notion API token and target Page/Database ID first.");
      }
      return {
        captureId: cap.id,
        pageId: `notion-${cap.id}`,
        url: `https://www.notion.so/${encodeURIComponent(cap.title.replace(/\s+/g, "-"))}`,
        title: cap.title,
        blocksSent: Math.max(3, cap.blocks.length + 2),
      };
    },
    listAudioInputDevices: async () => structuredClone(mockInputDevices),
    listAudioOutputDevices: async () =>
      structuredClone(
        mockOutputDevices.filter(
          (d) => !d.isVirtual && !d.id.toLowerCase().includes("voice-harness-output")
        )
      ),
    getVirtualOutputStatus: async () => buildMockVirtualOutputStatus(),
    updateVirtualOutputConfig: async (config) => {
      const target = config.passthroughSinkId?.trim() || null;
      if (target && target.toLowerCase().includes("voice-harness-output")) {
        throw new Error(
          "Passthrough output cannot target 'Voice Harness Output' (feedback loop prevented)"
        );
      }
      mockVirtualOutputConfig = {
        enabled: config.enabled,
        passthroughSinkId: target === "default" ? null : target,
        autoTapOnRecord: config.autoTapOnRecord,
      };
      return buildMockVirtualOutputStatus();
    },
    getSyncStatus: async () => buildMockSyncStatus(),
    configureSync: async (input) => {
      const folder = input.syncFolder.trim();
      if (input.enabled && !folder) {
        throw new Error("Sync folder path cannot be empty");
      }
      if (input.passphrase && input.passphrase.trim().length < 6) {
        throw new Error("Recovery passphrase must be at least 6 characters");
      }
      mockSyncState = {
        configured: folder.length > 0,
        enabled: input.enabled && folder.length > 0,
        hasSyncKey:
          mockSyncState.hasSyncKey ||
          Boolean(input.passphrase && input.passphrase.trim().length >= 6),
        workspaceUuid: mockSyncState.workspaceUuid ?? `ws-sync-${input.workspaceId}`,
        syncFolder: folder,
        includePrivateNotes:
          input.includePrivateNotes ?? mockSyncState.includePrivateNotes,
        audioBlobPolicy: input.audioBlobPolicy ?? mockSyncState.audioBlobPolicy,
        autoWatch: input.autoWatch ?? mockSyncState.autoWatch,
        lastSyncAt: mockSyncState.lastSyncAt,
        lastPushedOps: mockSyncState.lastPushedOps,
        lastPulledOps: mockSyncState.lastPulledOps,
      };
      return buildMockSyncStatus();
    },
    runSyncNow: async () => {
      if (!mockSyncState.configured || !mockSyncState.hasSyncKey) {
        throw new Error("Configure sync folder and recovery passphrase first.");
      }
      const nowIso = new Date().toISOString();
      mockSyncState.lastSyncAt = nowIso;
      mockSyncState.lastPushedOps += 4;
      mockSyncState.lastPulledOps += 2;
      syncListeners.forEach((cb) => cb());
      return {
        pushedOps: 4,
        pulledOps: 2,
        mergedCaptures: 1,
        conflictsResolved: 0,
        blobsUploaded:
          mockSyncState.audioBlobPolicy === "text_and_context_only" ? 0 : 1,
        remoteBlobsAvailable:
          mockSyncState.audioBlobPolicy === "text_and_context_only" ? 0 : 2,
        snapshotWritten: true,
        syncedAt: nowIso,
      };
    },
    clearSyncKey: async () => {
      mockSyncState.hasSyncKey = false;
      mockSyncState.enabled = false;
      return buildMockSyncStatus();
    },
    fetchSyncedAudioBlob: async (captureId) => ({
      captureId,
      restoredMediaPath: `/tmp/vh-synced/${captureId}.opus`,
      bytesRestored: 184_320,
    }),
    subscribeSyncUpdated: async (onUpdated) => {
      syncListeners.add(onUpdated);
      return () => {
        syncListeners.delete(onUpdated);
      };
    },
    setGoogleCalendarToken: async (token) => {
      if (!token.trim()) throw new Error("Google Calendar token cannot be empty");
      googleCalendarTokenSecret = token.trim();
    },
    clearGoogleCalendarToken: async () => {
      googleCalendarTokenSecret = null;
    },
    setOutlookCalendarToken: async (token) => {
      if (!token.trim()) throw new Error("Outlook Calendar token cannot be empty");
      outlookCalendarTokenSecret = token.trim();
    },
    clearOutlookCalendarToken: async () => {
      outlookCalendarTokenSecret = null;
    },
    getWorkspaceHub: async (workspaceId) => buildMockWorkspaceHub(workspaceId),
    upsertPerson: async (input) => {
      const name = input.name.trim();
      if (!name) throw new Error("Person name cannot be empty");
      const nowIso = new Date().toISOString();
      const key = `${input.workspaceId}::${name.toLowerCase()}`;
      const existing = mockCustomPersons.get(key);
      const id = existing?.id ?? nextId("per");
      mockCustomPersons.set(key, {
        id,
        workspaceId: input.workspaceId,
        name,
        email:
          input.email !== undefined
            ? input.email?.trim() || null
            : existing?.email ?? null,
        roleOrOrg: input.roleOrOrg?.trim() ?? existing?.roleOrOrg ?? "",
        notes: input.notes ?? existing?.notes ?? "",
        firstSeenAt: existing?.firstSeenAt ?? nowIso,
        lastSeenAt: nowIso,
      });
      const hub = buildMockWorkspaceHub(input.workspaceId);
      const found = hub.persons.find((p) => p.name.toLowerCase() === name.toLowerCase());
      if (!found) throw new Error("Person not found after upsert");
      return found;
    },
    upsertProject: async (input) => {
      const name = input.name.trim();
      if (!name) throw new Error("Project name cannot be empty");
      const nowIso = new Date().toISOString();
      const key = `${input.workspaceId}::${name.toLowerCase()}`;
      const existing = mockCustomProjects.get(key);
      const id = existing?.id ?? nextId("prj");
      mockCustomProjects.set(key, {
        id,
        workspaceId: input.workspaceId,
        name,
        description: input.description?.trim() ?? existing?.description ?? "",
        status: input.status?.trim() || existing?.status || "active",
        rollingBrief: input.rollingBrief ?? existing?.rollingBrief ?? "",
        updatedAt: nowIso,
      });
      const hub = buildMockWorkspaceHub(input.workspaceId);
      const found = hub.projects.find((p) => p.name.toLowerCase() === name.toLowerCase());
      if (!found) throw new Error("Project not found after upsert");
      return found;
    },
    linkCaptureToProject: async (captureId, projectId) => {
      mockCaptureProjectLinks.set(captureId, new Set<string>([projectId]));
    },
    upsertCommitment: async (input) => {
      const text = input.text.trim();
      if (!text) throw new Error("Commitment text cannot be empty");
      const nowIso = new Date().toISOString();
      const cap = input.captureId ? captures.find((c) => c.id === input.captureId) : null;
      const item: CommitmentItem = {
        id: nextId("cmt"),
        workspaceId: input.workspaceId,
        captureId: input.captureId ?? null,
        captureTitle: cap?.title ?? null,
        projectId: input.projectId ?? null,
        projectName: null,
        personId: input.personId ?? null,
        personName: null,
        direction: input.direction ?? "i_owe",
        text,
        ownerName: input.ownerName?.trim() || (input.direction === "they_owe" ? "Partner" : "You"),
        evidenceQuote: input.evidenceQuote?.trim() || text,
        sourceMs: input.sourceMs ?? 0,
        deadlineAt: input.deadlineAt ?? (input.dueHint ? new Date(Date.now() + 86_400_000).toISOString() : null),
        status: "open",
        timesDeferred: 0,
        confirmed: true,
        createdAt: nowIso,
        updatedAt: nowIso,
      };
      mockCommitments = [item, ...mockCommitments];
      return structuredClone(item);
    },
    updateCommitmentStatus: async (commitmentId, status, newDeadlineAt) => {
      const idx = mockCommitments.findIndex((c) => c.id === commitmentId);
      if (idx === -1) throw new Error(`Commitment '${commitmentId}' not found`);
      const cur = mockCommitments[idx];
      const isDefer = status === "deferred";
      const updated: CommitmentItem = {
        ...cur,
        status: isDefer ? "open" : status,
        timesDeferred: isDefer ? cur.timesDeferred + 1 : cur.timesDeferred,
        deadlineAt: newDeadlineAt !== undefined && newDeadlineAt !== null ? newDeadlineAt : cur.deadlineAt,
        updatedAt: new Date().toISOString(),
      };
      mockCommitments[idx] = updated;
      return structuredClone(updated);
    },
    listCommitments: async (workspaceId) =>
      structuredClone(mockCommitments.filter((c) => c.workspaceId === workspaceId)),
    extractCommitmentsLocallyForCapture: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      const nowIso = new Date().toISOString();
      const extracted: CommitmentItem[] = [];
      for (const blk of cap.blocks) {
        const lower = blk.text.toLowerCase();
        if (
          /(schon erledigt|already done|just merged|hab ich gerade)/i.test(lower)
        ) {
          continue;
        }
        if (
          /(ich schicke|i will send|i'll send|follow up|bis donnerstag|by thursday|action item|next step|share)/i.test(
            lower
          )
        ) {
          const dup = mockCommitments.some(
            (c) => c.captureId === captureId && c.text.toLowerCase() === blk.text.trim().toLowerCase()
          );
          if (!dup) {
            const spk = cap.speakers.find((s) => s.id === blk.speakerId);
            const item: CommitmentItem = {
              id: nextId("cmt"),
              workspaceId: cap.workspaceId,
              captureId: cap.id,
              captureTitle: cap.title,
              projectId: null,
              projectName: cap.folder ?? null,
              personId: null,
              personName: spk && !spk.isSelf ? spk.name : null,
              direction: spk?.isSelf === false ? "they_owe" : "i_owe",
              text: blk.text.trim(),
              ownerName: spk?.name ?? "You",
              evidenceQuote: blk.text.trim(),
              sourceMs: blk.startMs,
              deadlineAt: new Date(Date.now() + 2 * 86_400_000).toISOString(),
              status: "open",
              timesDeferred: 0,
              confirmed: true,
              createdAt: nowIso,
              updatedAt: nowIso,
            };
            mockCommitments = [item, ...mockCommitments];
            extracted.push(item);
          }
        }
      }
      return structuredClone(
        mockCommitments.filter((c) => c.captureId === captureId)
      );
    },
    getPrivateNote: async (captureId) =>
      structuredClone(
        mockPrivateNotes.get(captureId) ?? {
          captureId,
          contentMd: "",
          updatedAt: null,
        }
      ),
    upsertPrivateNote: async (captureId, contentMd) => {
      const rec: PrivateNoteRecord = {
        captureId,
        contentMd,
        updatedAt: new Date().toISOString(),
      };
      mockPrivateNotes.set(captureId, rec);
      return structuredClone(rec);
    },
    generateClientRecap: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      // HARD FIREWALL: never reads `mockPrivateNotes` and never dumps raw transcript
      const openCmts = mockCommitments.filter(
        (c) => c.captureId === captureId && c.status === "open"
      );
      const dateShort = cap.recordedAt.slice(0, 10);
      const attendees = cap.speakers
        .map((s) => s.name.trim())
        .filter((n) => n && !/^speaker\s/i.test(n));
      const summary =
        cap.polishOutputs[0]?.summary ||
        cap.polishOutputs[0]?.contentMd ||
        cap.blocks
          .slice(0, 2)
          .map((b) => b.text.trim())
          .join(" ") ||
        "Thank you for the conversation today.";
      const lines = [
        `# ${cap.title}`,
        `Date: ${dateShort}`,
        attendees.length > 0 ? `Participants: ${attendees.join(", ")}` : "",
        "",
        "## Summary",
        summary,
        "",
        "## Agreed Next Steps",
        ...(openCmts.length > 0
          ? openCmts.map(
              (c) =>
                `- **${c.ownerName || "Team"}**: ${c.text}${
                  c.deadlineAt ? ` (by ${c.deadlineAt.slice(0, 10)})` : ""
                }`
            )
          : cap.tasks.length > 0
            ? cap.tasks.map((t) => `- [${t.done ? "x" : " "}] ${t.text}`)
            : ["- No open follow-up items recorded."]),
      ].filter((line, idx, arr) => !(line === "" && arr[idx - 1] === ""));
      return {
        captureId: cap.id,
        subject: `Recap: ${cap.title} (${dateShort})`,
        bodyMd: lines.join("\n"),
        excludedPrivateNotes: true,
        includedCommitmentsCount: openCmts.length,
      };
    },
    getListenerConfig: async () => structuredClone(mockListenerConfig),
    updateListenerConfig: async (config) => {
      mockListenerConfig = structuredClone(config);
      return structuredClone(mockListenerConfig);
    },
    pollCallListener: async () => null,
    sendDesktopNotification: async () => true,
    getLocalLlmStatus: async () => ({
      config: structuredClone(mockLocalLlmConfig),
      sidecarInstalled: mockSidecarInstalled,
      sidecarPath: mockSidecarInstalled
        ? "~/.local/share/voice-harness/runtime/llama-server"
        : null,
      sidecarRunning: false,
      sidecarEndpoint: null,
      detectedExternalServers: [],
      recommendedModelId: "qwen3.5-9b-q4km",
      models: structuredClone(mockLocalLlmCatalog),
    }),
    updateLocalLlmConfig: async (config) => {
      mockLocalLlmConfig = structuredClone(config);
      return {
        config: structuredClone(mockLocalLlmConfig),
        sidecarInstalled: mockSidecarInstalled,
        sidecarPath: mockSidecarInstalled
          ? "~/.local/share/voice-harness/runtime/llama-server"
          : null,
        sidecarRunning: false,
        sidecarEndpoint: null,
        detectedExternalServers: [],
        recommendedModelId: "qwen3.5-9b-q4km",
        models: structuredClone(mockLocalLlmCatalog),
      };
    },
    applySetupProfile: async (workspaceId, profile) => {
      mockLocalLlmConfig = {
        ...mockLocalLlmConfig,
        setupProfile: profile,
        enabled: profile === "local_only",
      };
      const curSel =
        workspaceTranscriptionDefaults.get(workspaceId) ??
        defaultTranscriptionSelection();
      workspaceTranscriptionDefaults.set(workspaceId, {
        ...curSel,
        backendMode: profile === "cloud_api" ? "cloud_stt" : "local_gguf",
      });
      return {
        config: structuredClone(mockLocalLlmConfig),
        sidecarInstalled: mockSidecarInstalled,
        sidecarPath: mockSidecarInstalled
          ? "~/.local/share/voice-harness/runtime/llama-server"
          : null,
        sidecarRunning: false,
        sidecarEndpoint: null,
        detectedExternalServers: [],
        recommendedModelId: "qwen3.5-9b-q4km",
        models: structuredClone(mockLocalLlmCatalog),
      };
    },
    installLocalLlmRuntime: async (onProgress) => {
      if (onProgress) {
        const totalBytes = 42_000_000;
        for (const step of [
          { percent: 0, phase: "starting", bytesPerSec: 0 },
          { percent: 50, phase: "downloading", bytesPerSec: 11_500_000 },
          { percent: 100, phase: "extracting", bytesPerSec: 14_000_000 },
        ]) {
          onProgress({
            targetId: "llama-server",
            label: "llama.cpp Local AI Runtime",
            bytesDownloaded: Math.round((totalBytes * step.percent) / 100),
            totalBytes,
            percent: step.percent,
            bytesPerSec: step.bytesPerSec,
            phase: step.phase,
          });
        }
      }
      mockSidecarInstalled = true;
      return {
        config: structuredClone(mockLocalLlmConfig),
        sidecarInstalled: true,
        sidecarPath: "~/.local/share/voice-harness/runtime/llama-server",
        sidecarRunning: false,
        sidecarEndpoint: null,
        detectedExternalServers: [],
        recommendedModelId: "qwen3.5-9b-q4km",
        models: structuredClone(mockLocalLlmCatalog),
      };
    },
    downloadLocalLlmModel: async (modelId, onProgress) => {
      const targetModel = mockLocalLlmCatalog.find((m) => m.id === modelId);
      if (onProgress) {
        const totalBytes = Math.round((targetModel?.sizeMib ?? 4_096) * 1024 * 1024);
        for (const step of [
          { percent: 0, phase: "starting", bytesPerSec: 0 },
          { percent: 50, phase: "downloading", bytesPerSec: 28_000_000 },
          { percent: 100, phase: "complete", bytesPerSec: 32_000_000 },
        ]) {
          onProgress({
            targetId: modelId,
            label: targetModel?.displayName ?? modelId,
            bytesDownloaded: Math.round((totalBytes * step.percent) / 100),
            totalBytes,
            percent: step.percent,
            bytesPerSec: step.bytesPerSec,
            phase: step.phase,
          });
        }
      }
      mockLocalLlmCatalog = mockLocalLlmCatalog.map((m) =>
        m.id === modelId
          ? {
              ...m,
              installed: true,
              localPath: `~/.local/share/voice-harness/models/llm/${m.filename}`,
            }
          : m
      );
      mockLocalLlmConfig = {
        ...mockLocalLlmConfig,
        selectedModelId: modelId,
      };
      return {
        config: structuredClone(mockLocalLlmConfig),
        sidecarInstalled: mockSidecarInstalled,
        sidecarPath: mockSidecarInstalled
          ? "~/.local/share/voice-harness/runtime/llama-server"
          : null,
        sidecarRunning: false,
        sidecarEndpoint: null,
        detectedExternalServers: [],
        recommendedModelId: "qwen3.5-9b-q4km",
        models: structuredClone(mockLocalLlmCatalog),
      };
    },
    pseudonymizeCaptureForHandoff: async (captureId, knownNames) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      const replacements: Array<[string, string]> = [];
      let text = [
        `# ${cap.title}`,
        ...cap.blocks.map((b) => {
          const spk = cap.speakers.find((s) => s.id === b.speakerId);
          return `[${formatDurationMs(b.startMs)}] ${spk?.name ?? "Speaker"}: ${b.text}`;
        }),
      ].join("\n");
      let emailIdx = 0;
      text = text.replace(/\b[\w.+-]+@[\w-]+\.[\w.-]+\b/g, (m) => {
        emailIdx += 1;
        const ph = `[EMAIL_${emailIdx}]`;
        replacements.push([ph, m]);
        return ph;
      });
      const people = [
        ...cap.speakers.filter((s) => !s.isSelf).map((s) => s.name),
        ...(knownNames ?? []),
      ].filter((n) => n && !/^speaker\s/i.test(n));
      let personIdx = 0;
      for (const name of new Set(people)) {
        const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        const re = new RegExp(`\\b${escaped}\\b`, "gi");
        if (re.test(text)) {
          personIdx += 1;
          const ph = `[PERSON_${personIdx}]`;
          replacements.push([ph, name]);
          text = text.replace(re, ph);
        }
      }
      return { sanitizedText: text, replacements };
    },
    checkForAppUpdate: async () => ({
      currentVersion: "2.1.5",
      latestVersion: "2.1.5",
      updateAvailable: false,
      releaseName: "Voice Harness v2.1.5",
      releaseUrl: "https://github.com/diononline-un/voice-harness/releases/tag/v2.1.5",
      releaseNotes:
        "Fixes the Companion Pill stretching on Hyprland and other Wayland tiling window managers by adding Wayland fixed-size hints, transparent window backgrounds, automatic Hyprland IPC floating/pinning/top-center placement below reserved bars (including portrait monitors), Sway fallback rules, and a strict 48 px CSS height guard.",
      publishedAt: new Date().toISOString(),
      installChannel: "app_image",
      assetName: "Voice.Harness_2.1.5_amd64.AppImage",
      assetDownloadUrl:
        "https://github.com/diononline-un/voice-harness/releases/download/v2.1.5/Voice.Harness_2.1.5_amd64.AppImage",
      assetSizeBytes: 171_739_640,
      linuxUpdateCommand:
        "chmod +x ~/.config/voice-harness/updates/Voice.Harness_2.1.5_amd64.AppImage && ~/.config/voice-harness/updates/Voice.Harness_2.1.5_amd64.AppImage",
      checkedAt: new Date().toISOString(),
    }),
    downloadAppUpdateAsset: async (info, onProgress) => {
      const totalBytes = info.assetSizeBytes ?? 58_400_000;
      if (onProgress) {
        for (const step of [
          { percent: 0, phase: "starting", bytesPerSec: 0 },
          { percent: 50, phase: "downloading", bytesPerSec: 12_400_000 },
          { percent: 100, phase: "verifying", bytesPerSec: 14_200_000 },
        ]) {
          onProgress({
            version: info.latestVersion,
            bytesDownloaded: Math.round((totalBytes * step.percent) / 100),
            totalBytes,
            percent: step.percent,
            bytesPerSec: step.bytesPerSec,
            phase: step.phase,
          });
        }
      }
      return {
        version: info.latestVersion,
        filePath: `~/.config/voice-harness/updates/${info.assetName ?? "VoiceHarness.AppImage"}`,
        bytesDownloaded: totalBytes,
        installChannel: info.installChannel,
        nextStepMessage:
          "Downloaded update bundle and marked executable. Restart Voice Harness to launch the new build.",
        appliedInPlace: info.installChannel === "app_image",
      };
    },
    applyAndRelaunchAppUpdate: async (info, onProgress) => {
      const totalBytes = info.assetSizeBytes ?? 58_400_000;
      if (onProgress) {
        for (const step of [
          { percent: 0, phase: "starting", bytesPerSec: 0 },
          { percent: 50, phase: "downloading", bytesPerSec: 12_400_000 },
          { percent: 100, phase: "relaunching", bytesPerSec: 14_200_000 },
        ]) {
          onProgress({
            version: info.latestVersion,
            bytesDownloaded: Math.round((totalBytes * step.percent) / 100),
            totalBytes,
            percent: step.percent,
            bytesPerSec: step.bytesPerSec,
            phase: step.phase,
          });
        }
      }
      const fileName =
        info.assetName ?? `VoiceHarness_${info.latestVersion}_amd64.AppImage`;
      const filePath = `~/.config/voice-harness/updates/${fileName}`;
      const isAppImage = info.installChannel === "app_image";
      return {
        version: info.latestVersion,
        installChannel: info.installChannel,
        filePath,
        appliedInPlace: isAppImage,
        willRelaunch: isAppImage,
        relaunchBinary: isAppImage ? filePath : null,
        message: isAppImage
          ? `Applied v${info.latestVersion} in place and relaunching Voice Harness.`
          : `Downloaded v${info.latestVersion} to ${filePath}. Run the system package command to complete the upgrade.`,
        fallbackCommand: isAppImage ? null : info.linuxUpdateCommand,
      };
    },
    getRitualReviewConfig: async () => structuredClone(mockRitualReviewConfig),
    updateRitualReviewConfig: async (config) => {
      mockRitualReviewConfig = structuredClone(config);
      return structuredClone(mockRitualReviewConfig);
    },
    getWeeklyReview: async (workspaceId, periodDays = 7) => {
      const wsCaptures = captures.filter((c) => c.workspaceId === workspaceId);
      const totalMeetingMs = wsCaptures.reduce((acc, c) => acc + c.durationMs, 0);
      const lowParticipationMeetings = wsCaptures
        .filter((c) => {
          const selfSpk = c.speakers.find((s) => s.isSelf);
          return selfSpk && selfSpk.sharePct < 10;
        })
        .map((c) => ({
          captureId: c.id,
          title: c.title,
          recordedAt: c.recordedAt,
          durationMs: c.durationMs,
          selfTalkPercent: c.speakers.find((s) => s.isSelf)?.sharePct ?? 0,
          openCommitmentsCount: mockCommitments.filter(
            (m) => m.captureId === c.id && m.status === "open"
          ).length,
        }));
      const firstCap = wsCaptures[0];
      const secondCap = wsCaptures[1] ?? firstCap;
      return {
        workspaceId,
        periodDays,
        generatedAt: new Date().toISOString(),
        totalMeetings: wsCaptures.length,
        totalMeetingMs,
        lowParticipationMeetings,
        zeroOutcomeMeetingsCount: wsCaptures.filter(
          (c) => !mockCommitments.some((m) => m.captureId === c.id)
        ).length,
        followUpResolvedCount: mockCommitments.filter(
          (m) =>
            m.workspaceId === workspaceId &&
            (m.status === "done" || m.status === "resolved_in_call")
        ).length,
        recurringTopics: ["PipeWire Audio", "Vulkan Local AI", "Heroflow Skills"],
        fillerReport: {
          totalSpokenWords: 1420,
          totalFillerCount: 19,
          fillerRatePer100WordsTenths: 13,
          topFillers: firstCap
            ? [
                {
                  word: "eigentlich",
                  count: 7,
                  exampleCaptureId: firstCap.id,
                  exampleCaptureTitle: firstCap.title,
                  exampleExcerpt:
                    "Wir sollten eigentlich die PipeWire-Latenz zuerst messen.",
                  sourceMs: firstCap.blocks[0]?.startMs ?? 0,
                },
                {
                  word: "quasi",
                  count: 5,
                  exampleCaptureId: firstCap.id,
                  exampleCaptureTitle: firstCap.title,
                  exampleExcerpt:
                    "Das ist quasi schon bereit fuer den Vulkan-Benchmark.",
                  sourceMs: firstCap.blocks[1]?.startMs ?? 12_000,
                },
              ]
            : [],
          hedgingPhraseCount: 3,
        },
        prepContradictions:
          firstCap && secondCap
            ? [
                {
                  captureId: firstCap.id,
                  captureTitle: firstCap.title,
                  sourceMs: 42_000,
                  spokenPhrase: "muss ich mir noch ansehen",
                  priorCaptureId: secondCap.id,
                  priorCaptureTitle: secondCap.title,
                  sharedTopic: "PipeWire Routing",
                },
              ]
            : [],
        toneItems: wsCaptures.slice(0, 6).map((c, idx) => ({
          captureId: c.id,
          title: c.title,
          recordedAt: c.recordedAt,
          tone: idx === 0 ? "constructive" : idx === 1 ? "high_friction" : "neutral",
          signalSummary:
            idx === 0
              ? "Clear agreements & next steps confirmed"
              : idx === 1
                ? "Repeated blocker & urgent deadline pressure"
                : "Balanced status check-in",
        })),
        highFrictionCount: wsCaptures.length > 1 ? 1 : 0,
        constructiveCount: wsCaptures.length > 0 ? 1 : 0,
        personalSummary: `Reviewed ${wsCaptures.length} captures (${Math.round(
          totalMeetingMs / 60_000
        )} min) locally. Keep private coaching cues strictly for your own reflection.`,
      };
    },
    submitRitualDump: async (workspaceId, kind, rawText, captureId) => {
      const lines = rawText
        .split(/\n|[.!?]+/)
        .map((l) => l.replace(/^[-*•\d.)\s]+/, "").trim())
        .filter((l) => l.length >= 4);
      const createdCommitments: CommitmentItem[] = lines.map((line) => {
        const nowIso = new Date().toISOString();
        const item: CommitmentItem = {
          id: nextId("cmt"),
          workspaceId,
          captureId: captureId ?? null,
          captureTitle:
            kind === "morning_braindump"
              ? "Morning Braindump"
              : "Evening Speak it down",
          projectId: null,
          projectName: null,
          personId: null,
          personName: null,
          direction: "i_owe",
          text: line,
          ownerName: "You",
          evidenceQuote: line,
          sourceMs: 0,
          deadlineAt: new Date(Date.now() + 86_400_000).toISOString(),
          status: "open",
          timesDeferred: 0,
          confirmed: true,
          createdAt: nowIso,
          updatedAt: nowIso,
        };
        mockCommitments = [item, ...mockCommitments];
        return item;
      });
      const entry: RitualEntryRecord = {
        id: nextId("rit"),
        workspaceId,
        kind,
        captureId: captureId ?? null,
        rawText: rawText.trim(),
        extractedCommitmentCount: createdCommitments.length,
        createdAt: new Date().toISOString(),
      };
      mockRitualEntries = [entry, ...mockRitualEntries];
      return {
        entry: structuredClone(entry),
        createdCommitments: structuredClone(createdCommitments),
      };
    },
    listRitualEntries: async (workspaceId, limit = 20) =>
      structuredClone(
        mockRitualEntries
          .filter((e) => e.workspaceId === workspaceId)
          .slice(0, limit)
      ),
    pushCommitmentToCalendar: async (commitmentId, preferredProvider) => {
      const item = mockCommitments.find((m) => m.id === commitmentId);
      if (!item) throw new Error(`Commitment '${commitmentId}' not found`);
      const provider =
        preferredProvider ??
        (googleCalendarTokenSecret
          ? "google_calendar"
          : outlookCalendarTokenSecret
            ? "outlook_calendar"
            : "ics_export");
      const externalEventId = `vh-evt-${commitmentId}`;
      const icsContent =
        provider === "ics_export"
          ? [
              "BEGIN:VCALENDAR",
              "VERSION:2.0",
              "PRODID:-//Voice Harness//Deadline Reminder//EN",
              "BEGIN:VEVENT",
              `UID:${externalEventId}@voice-harness.local`,
              `SUMMARY:[VH] ${item.text}`,
              "END:VEVENT",
              "END:VCALENDAR",
            ].join("\r\n")
          : null;
      return {
        commitmentId,
        provider,
        externalEventId,
        eventUrl:
          provider === "google_calendar"
            ? `https://calendar.google.com/calendar/event?eid=${externalEventId}`
            : null,
        icsContent,
        message:
          provider === "ics_export"
            ? "Generated .ics calendar reminder (connect Google or Outlook Calendar in Settings for direct push)."
            : `Synced [VH] reminder to ${provider}.`,
      };
    },
    setGithubContextToken: async (token) => {
      mockGithubToken = token.trim();
    },
    clearGithubContextToken: async () => {
      mockGithubToken = null;
    },
    getGithubContextSnapshot: async (workspaceId) => ({
      workspaceId,
      hasToken: Boolean(mockGithubToken),
      ghCliAvailable: true,
      repos: structuredClone(
        mockGithubRepos.filter((r) => r.workspaceId === workspaceId)
      ),
      items: structuredClone(
        mockGithubItems.filter((i) => i.workspaceId === workspaceId)
      ),
    }),
    linkGithubRepo: async (workspaceId, ownerRepo, projectId) => {
      const cleaned = ownerRepo
        .trim()
        .replace(/^https?:\/\/github\.com\//i, "")
        .replace(/\.git$/i, "")
        .replace(/^\/+|\/+$/g, "");
      if (!cleaned.includes("/")) {
        throw new Error("Repository must be in owner/repo format");
      }
      const existing = mockGithubRepos.find(
        (r) =>
          r.workspaceId === workspaceId &&
          r.ownerRepo.toLowerCase() === cleaned.toLowerCase()
      );
      if (existing) return structuredClone(existing);
      const repo: LinkedGitHubRepo = {
        id: nextId("ghrepo"),
        workspaceId,
        projectId: projectId ?? null,
        ownerRepo: cleaned,
        defaultBranch: "main",
        enabled: true,
        lastSyncedAt: new Date().toISOString(),
        cachedItemCount: 0,
      };
      mockGithubRepos = [repo, ...mockGithubRepos];
      return structuredClone(repo);
    },
    unlinkGithubRepo: async (repoId) => {
      mockGithubRepos = mockGithubRepos.filter((r) => r.id !== repoId);
      mockGithubItems = mockGithubItems.filter((i) => i.repoId !== repoId);
    },
    syncGithubRepo: async (workspaceId, repoId) => {
      const repo = mockGithubRepos.find(
        (r) => r.id === repoId && r.workspaceId === workspaceId
      );
      if (!repo) throw new Error(`GitHub repo '${repoId}' not found`);
      let items = mockGithubItems.filter((i) => i.repoId === repoId);
      if (items.length === 0) {
        const seeded: GitHubCachedItem = {
          id: nextId("ghitem"),
          workspaceId,
          repoId,
          ownerRepo: repo.ownerRepo,
          itemKind: "pr",
          number: 101,
          title: `Sync & telemetry cleanup for ${repo.ownerRepo.split("/")[1]}`,
          state: "open",
          authorLogin: "maintainer",
          assignees: ["dion"],
          reviewers: ["dion"],
          labels: ["open"],
          htmlUrl: `https://github.com/${repo.ownerRepo}/pull/101`,
          updatedAt: new Date().toISOString(),
        };
        mockGithubItems = [seeded, ...mockGithubItems];
        items = [seeded];
      }
      repo.lastSyncedAt = new Date().toISOString();
      repo.cachedItemCount = items.length;
      return structuredClone(items);
    },
    matchLiveContextForText: async (
      workspaceId,
      text,
      activeAttendees = [],
      currentUserLogin = null,
      excludeCaptureId = null
    ) => {
      const lower = text.toLowerCase();
      const cards: LiveContextCard[] = [];
      const numMatches = Array.from(
        text.matchAll(/(?:#|(?:issue|pr|pull request|ticket)\s*#?\s*)(\d+)/gi)
      ).map((m) => Number(m[1]));

      for (const item of mockGithubItems) {
        if (item.workspaceId !== workspaceId) continue;
        const numHit = numMatches.includes(item.number);
        const titleWords = item.title
          .toLowerCase()
          .split(/[^a-z0-9]+/)
          .filter((w) => w.length >= 4);
        const overlap = titleWords.filter((w) => lower.includes(w));
        if (numHit || overlap.length >= 2) {
          const isReviewer =
            currentUserLogin &&
            item.reviewers.some(
              (r) => r.toLowerCase() === currentUserLogin.toLowerCase()
            );
          cards.push({
            cardKey: `gh:${item.ownerRepo}#${item.number}`,
            kind: item.itemKind === "pr" ? "github_pr" : "github_issue",
            title: `${item.ownerRepo} #${item.number} · ${item.title}`,
            subtitle: `${item.itemKind.toUpperCase()} · Author: @${item.authorLogin}`,
            reason: numHit
              ? isReviewer
                ? `Mentioned #${item.number} · You are requested reviewer`
                : `Mentioned #${item.number}`
              : `Matched topic: ${overlap.slice(0, 2).join(", ")}`,
            url: item.htmlUrl,
            captureId: null,
            confidence: numHit ? 98 : 84,
          });
        }
      }

      const attendeeLowers = activeAttendees.map((a) => a.toLowerCase());
      for (const cmt of mockCommitments) {
        if (cmt.workspaceId !== workspaceId || cmt.status !== "open") continue;
        const personMatch =
          cmt.personName &&
          attendeeLowers.some((a) => a.includes(cmt.personName!.toLowerCase()));
        const textOverlap = cmt.text
          .toLowerCase()
          .split(/[^a-z0-9]+/)
          .filter((w) => w.length >= 4 && lower.includes(w));
        if (personMatch || textOverlap.length >= 2) {
          cards.push({
            cardKey: `cmt:${cmt.id}`,
            kind: "commitment",
            title: cmt.text,
            subtitle: `${cmt.direction === "they_owe" ? "They owe" : "You owe"} · ${cmt.ownerName}`,
            reason: personMatch
              ? `Open commitment with ${cmt.personName}`
              : `Related open commitment`,
            url: null,
            captureId: cmt.captureId,
            confidence: personMatch ? 90 : 78,
          });
        }
      }

      for (const cap of captures) {
        if (cap.workspaceId !== workspaceId || cap.id === excludeCaptureId) continue;
        const titleHits = cap.title
          .toLowerCase()
          .split(/[^a-z0-9]+/)
          .filter((w) => w.length >= 4 && lower.includes(w));
        if (titleHits.length >= 2) {
          cards.push({
            cardKey: `cap:${cap.id}`,
            kind: "past_note",
            title: cap.title,
            subtitle: `Past note · ${cap.dateGroup}`,
            reason: `Discussed ${titleHits.slice(0, 2).join(", ")}`,
            url: null,
            captureId: cap.id,
            confidence: 75,
          });
        }
      }

      return cards
        .sort((a, b) => b.confidence - a.confidence)
        .slice(0, 6);
    },
    getVoiceyPrefs: async () => structuredClone(mockVoiceyPrefs),
    updateVoiceyPrefs: async (prefs) => {
      mockVoiceyPrefs = structuredClone(prefs);
      return structuredClone(mockVoiceyPrefs);
    },
    updateCaptureMeetingNotes: async (captureId, contentMd) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      cap.meetingNotesMd = contentMd;
      return structuredClone(cap);
    },
    snapshotPreMeetingNotes: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      cap.preMeetingNotesSnapshot = cap.meetingNotesMd ?? "";
    },
    pasteDictatedText: async (text, style) => {
      if (!text.trim()) {
        return {
          pasted: false,
          method: "noop",
          clipboardRestored: true,
          message: "Nothing to paste",
        };
      }
      const resolvedStyle = style?.trim() || "ctrl_v";
      return {
        pasted: true,
        method: "wtype",
        clipboardRestored: true,
        message: `Pasted via wtype (${resolvedStyle})`,
      };
    },
    getWaylandDictateKeybindSnippets: async () => ({
      hyprland: "bind = SUPER, D, exec, voice-harness --toggle-dictate",
      niri: 'Super+D { spawn "voice-harness" "--toggle-dictate"; }',
      sway: "bindsym $mod+d exec voice-harness --toggle-dictate",
      signalNote:
        "For zero-fork signal toggling on Linux/Wayland, send SIGUSR2 (`pkill -USR2 voice-harness`). NEVER use SIGUSR1 on Linux: WebKitGTK's JavaScriptCore GC uses SIGUSR1 to suspend threads and would trigger phantom recordings.",
    }),
    listHarnessSkills: async (workspaceId, statusFilter) => {
      const wsSkills = mockSkills.filter((s) => s.workspaceId === workspaceId);
      const pendingDraftCount = wsSkills.filter(
        (s) => s.status === "draft"
      ).length;
      const activeCount = wsSkills.filter((s) => s.status === "active").length;
      const filterNorm = statusFilter?.trim().toLowerCase() ?? "";
      const filtered =
        filterNorm && filterNorm !== "all"
          ? wsSkills.filter((s) => s.status === filterNorm)
          : wsSkills;
      return {
        workspaceId,
        skills: structuredClone(filtered),
        pendingDraftCount,
        activeCount,
        prefs: structuredClone(mockSkillsPrefs),
      };
    },
    updateSkillsPrefs: async (prefs) => {
      mockSkillsPrefs = {
        autoDraftEnabled: Boolean(prefs.autoDraftEnabled),
        autoApplyTranscriptGlossary: Boolean(prefs.autoApplyTranscriptGlossary),
        staleAfterDays: Math.max(
          7,
          Math.min(365, Math.round(prefs.staleAfterDays || 45))
        ),
        syncMarkdownFiles: Boolean(prefs.syncMarkdownFiles),
      };
      return structuredClone(mockSkillsPrefs);
    },
    upsertHarnessSkill: async (input) => {
      const cleanName = input.name.trim();
      if (!cleanName) {
        throw new Error("Skill name cannot be empty");
      }
      const nowIso = new Date().toISOString();
      const emptyRecap = (): SkillRecapTemplate => ({
        subjectPrefix: "",
        greeting: "",
        summaryHeading: "",
        decisionsHeading: "",
        actionsHeading: "",
        signoff: "",
        locale: "",
      });
      if (input.id) {
        const existing = mockSkills.find((s) => s.id === input.id);
        if (existing) {
          mockSkillRollbacks.set(existing.id, structuredClone(existing));
          existing.name = cleanName;
          existing.slug = slugifyTitle(cleanName, existing.id);
          if (input.description !== undefined) {
            existing.description = input.description.trim();
          }
          existing.skillKind = input.skillKind;
          if (input.status) existing.status = input.status;
          if (input.pinned !== undefined && input.pinned !== null) {
            existing.pinned = input.pinned;
          }
          if (input.projectId !== undefined) {
            existing.projectId = input.projectId ?? null;
          }
          if (input.areaFilter !== undefined) {
            existing.areaFilter = input.areaFilter ?? null;
          }
          if (input.triggerKeywords !== undefined) {
            existing.triggerKeywords = [...input.triggerKeywords];
          }
          if (input.triggerPeople !== undefined) {
            existing.triggerPeople = [...input.triggerPeople];
          }
          if (input.triggerTitleGlobs !== undefined) {
            existing.triggerTitleGlobs = [...input.triggerTitleGlobs];
          }
          if (input.glossaryRules !== undefined) {
            existing.glossaryRules = input.glossaryRules.map((r) => ({ ...r }));
          }
          if (input.polishInstructions !== undefined) {
            existing.polishInstructions = input.polishInstructions.trim();
          }
          if (input.summaryTemplateMd !== undefined) {
            existing.summaryTemplateMd = input.summaryTemplateMd.trim();
          }
          if (input.recapTemplate !== undefined) {
            existing.recapTemplate = input.recapTemplate
              ? { ...input.recapTemplate }
              : emptyRecap();
          }
          if (input.preferredProfileId !== undefined) {
            existing.preferredProfileId = input.preferredProfileId ?? null;
          }
          existing.markdownPath = `~/.local/share/voice-harness/skills/${existing.workspaceId}/${existing.slug}.md`;
          existing.hasRollback = true;
          existing.updatedAt = nowIso;
          return structuredClone(existing);
        }
      }
      const id = nextId("skill");
      const slug = slugifyTitle(cleanName, id);
      const created: HarnessSkill = {
        id,
        workspaceId: input.workspaceId,
        slug,
        name: cleanName,
        description: (input.description ?? "").trim(),
        skillKind: input.skillKind,
        status: input.status ?? "active",
        pinned: input.pinned ?? false,
        origin: "user",
        projectId: input.projectId ?? null,
        areaFilter: input.areaFilter ?? null,
        triggerKeywords: [...(input.triggerKeywords ?? [])],
        triggerPeople: [...(input.triggerPeople ?? [])],
        triggerTitleGlobs: [...(input.triggerTitleGlobs ?? [])],
        glossaryRules: (input.glossaryRules ?? []).map((r) => ({ ...r })),
        polishInstructions: (input.polishInstructions ?? "").trim(),
        summaryTemplateMd: (input.summaryTemplateMd ?? "").trim(),
        recapTemplate: input.recapTemplate
          ? { ...input.recapTemplate }
          : emptyRecap(),
        preferredProfileId: input.preferredProfileId ?? null,
        evidenceCaptureIds: [],
        confidence: 1.0,
        usageCount: 0,
        thumbsUp: 0,
        thumbsDown: 0,
        postEditCount: 0,
        lastAppliedAt: null,
        markdownPath: `~/.local/share/voice-harness/skills/${input.workspaceId}/${slug}.md`,
        hasRollback: false,
        createdAt: nowIso,
        updatedAt: nowIso,
      };
      mockSkills.unshift(created);
      return structuredClone(created);
    },
    setHarnessSkillStatus: async (skillId, status, pinned) => {
      const skill = mockSkills.find((s) => s.id === skillId);
      if (!skill) throw new Error(`Skill '${skillId}' not found`);
      mockSkillRollbacks.set(skill.id, structuredClone(skill));
      skill.status = status;
      if (pinned !== undefined && pinned !== null) {
        skill.pinned = pinned;
      }
      skill.hasRollback = true;
      skill.updatedAt = new Date().toISOString();
      return structuredClone(skill);
    },
    deleteHarnessSkill: async (skillId) => {
      mockSkills = mockSkills.filter((s) => s.id !== skillId);
      mockSkillRollbacks.delete(skillId);
    },
    rollbackHarnessSkill: async (skillId) => {
      const idx = mockSkills.findIndex((s) => s.id === skillId);
      if (idx < 0) throw new Error(`Skill '${skillId}' not found`);
      const prev = mockSkillRollbacks.get(skillId);
      if (!prev) {
        throw new Error(`No rollback snapshot available for skill '${skillId}'`);
      }
      const restored: HarnessSkill = {
        ...structuredClone(prev),
        hasRollback: false,
        updatedAt: new Date().toISOString(),
      };
      mockSkills[idx] = restored;
      mockSkillRollbacks.delete(skillId);
      return structuredClone(restored);
    },
    mineHarnessSkills: async (workspaceId) => {
      const wsCaptures = captures.filter((c) => c.workspaceId === workspaceId);
      const wsVocab = harnessVocabEntries.filter(
        (v) => v.workspaceId === workspaceId && v.status === "active"
      );
      const nowIso = new Date().toISOString();
      const createdDrafts: HarnessSkill[] = [];
      let skippedDuplicates = 0;

      const candidateSlug = "mined-architecture-sync-playbook";
      const existingPlaybook = mockSkills.find(
        (s) => s.workspaceId === workspaceId && s.slug === candidateSlug
      );
      if (existingPlaybook) {
        skippedDuplicates += 1;
      } else if (wsCaptures.length > 0) {
        const keywords = Array.from(
          new Set(
            wsCaptures
              .flatMap((c) => c.tags)
              .map((t) => t.trim().toLowerCase())
              .filter(Boolean)
          )
        ).slice(0, 6);
        const people = Array.from(
          new Set(
            wsCaptures
              .flatMap((c) => c.speakers)
              .filter((s) => !s.isSelf && s.name.trim())
              .map((s) => s.name.trim())
          )
        ).slice(0, 4);
        const draft: HarnessSkill = {
          id: nextId("skill"),
          workspaceId,
          slug: candidateSlug,
          name: "Mined Architecture & Sync Playbook",
          description: `Deterministic local draft mined from ${wsCaptures.length} workspace capture(s) and ${wsVocab.length} active vocabulary rule(s).`,
          skillKind: "polish_playbook",
          status: "draft",
          pinned: false,
          origin: "mined_local",
          projectId: null,
          areaFilter: "Meetings",
          triggerKeywords:
            keywords.length > 0 ? keywords : ["architecture", "sync"],
          triggerPeople: people,
          triggerTitleGlobs: ["*Sync*"],
          glossaryRules: wsVocab.slice(0, 6).map((v) => ({
            wrong: v.wrongVariant,
            canonical: v.canonicalTerm,
          })),
          polishInstructions:
            "Synthesize concrete engineering decisions first, then group risks and owner-tagged follow-ups with timestamps.",
          summaryTemplateMd:
            "## Decisions\n## Risks & Blockers\n## Action Items",
          recapTemplate: {
            subjectPrefix: "",
            greeting: "",
            summaryHeading: "",
            decisionsHeading: "",
            actionsHeading: "",
            signoff: "",
            locale: "",
          },
          preferredProfileId: "prof-meeting-distill",
          evidenceCaptureIds: wsCaptures.slice(0, 3).map((c) => c.id),
          confidence: 0.79,
          usageCount: 0,
          thumbsUp: 0,
          thumbsDown: 0,
          postEditCount: 0,
          lastAppliedAt: null,
          markdownPath: `~/.local/share/voice-harness/skills/${workspaceId}/${candidateSlug}.md`,
          hasRollback: false,
          createdAt: nowIso,
          updatedAt: nowIso,
        };
        mockSkills.unshift(draft);
        createdDrafts.push(draft);
      }

      return {
        createdDrafts: structuredClone(createdDrafts),
        skippedDuplicates,
        scannedCaptures: wsCaptures.length,
        scannedVocab: wsVocab.length,
      };
    },
    compactHarnessSkills: async (workspaceId) => {
      const wsVocab = harnessVocabEntries.filter(
        (v) => v.workspaceId === workspaceId && v.status === "active"
      );
      const staleMs = mockSkillsPrefs.staleAfterDays * 86_400_000;
      const nowMs = Date.now();
      let markedStale = 0;
      let autoArchived = 0;
      let syncedVocabRules = 0;

      for (const skill of mockSkills) {
        if (skill.workspaceId !== workspaceId) continue;
        if (skill.status === "active" && skill.skillKind === "glossary_pack") {
          for (const v of wsVocab) {
            const exists = skill.glossaryRules.some(
              (r) =>
                r.wrong.toLowerCase() === v.wrongVariant.toLowerCase() &&
                r.canonical === v.canonicalTerm
            );
            if (!exists) {
              skill.glossaryRules.push({
                wrong: v.wrongVariant,
                canonical: v.canonicalTerm,
              });
              syncedVocabRules += 1;
            }
          }
        }
        if (skill.pinned) continue;
        const refTs = Date.parse(skill.lastAppliedAt ?? skill.updatedAt);
        const ageMs = Number.isNaN(refTs) ? 0 : Math.max(0, nowMs - refTs);
        if (
          skill.status === "active" &&
          (skill.thumbsDown >= 3 || ageMs > staleMs)
        ) {
          skill.status = "stale";
          skill.updatedAt = new Date().toISOString();
          markedStale += 1;
        } else if (skill.status === "stale" && ageMs > staleMs * 2) {
          skill.status = "archived";
          skill.updatedAt = new Date().toISOString();
          autoArchived += 1;
        }
      }

      return {
        markedStale,
        autoArchived,
        syncedVocabRules,
        prunedApplications: 0,
      };
    },
    recordSkillFeedback: async (skillId, captureId, stage, feedback) => {
      const skill = mockSkills.find((s) => s.id === skillId);
      if (!skill) throw new Error(`Skill '${skillId}' not found`);
      if (feedback > 0) {
        skill.thumbsUp += 1;
      } else if (feedback < 0) {
        skill.thumbsDown += 1;
      }
      skill.updatedAt = new Date().toISOString();

      const cap = captures.find((c) => c.id === captureId);
      if (cap) {
        const list: AppliedSkillSummary[] = [...(cap.appliedSkills ?? [])];
        const existing = list.find(
          (a) => a.skillId === skillId && a.stage === stage
        );
        if (existing) {
          existing.feedback = feedback;
        } else {
          list.push({
            skillId,
            skillName: skill.name,
            stage,
            feedback,
          });
        }
        cap.appliedSkills = list;
      }

      return structuredClone(skill);
    },
    applySkillGlossaryToCapture: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);

      const matched = matchSkillsForCaptureInMemory(cap).filter(
        (m) => m.skill.glossaryRules.length > 0
      );
      const fallbackActive =
        matched.length > 0
          ? matched.map((m) => m.skill)
          : mockSkills.filter(
              (s) =>
                s.workspaceId === cap.workspaceId &&
                s.status === "active" &&
                s.glossaryRules.length > 0
            );

      const appliedSkillIds: string[] = [];
      const healedBlockIdSet = new Set<string>();
      let totalReplacements = 0;
      const nowIso = new Date().toISOString();

      for (const skill of fallbackActive) {
        let skillApplied = false;
        for (const rule of skill.glossaryRules) {
          for (const blk of cap.blocks) {
            const res = replacePhraseWithBoundariesInMemory(
              blk.text,
              rule.wrong,
              rule.canonical
            );
            if (!res) continue;
            const prevText = blk.text;
            const prevWordsJson = JSON.stringify(
              blk.words ??
                interpolateWordAnchors(prevText, blk.startMs, blk.endMs)
            );
            blk.text = res.nextText;
            blk.words = interpolateWordAnchors(
              blk.text,
              blk.startMs,
              blk.endMs
            );
            const record: TranscriptHealRecord = {
              healId: nextId("heal"),
              vocabId: null,
              wrongVariant: rule.wrong,
              canonicalTerm: rule.canonical,
              previousText: prevText,
              previousWordsJson: prevWordsJson,
              healedAt: nowIso,
              occurrences: res.count,
            };
            blk.healedHistory = [...(blk.healedHistory ?? []), record];
            healedBlockIdSet.add(blk.id);
            totalReplacements += res.count;
            skillApplied = true;
          }
        }
        if (skillApplied) {
          appliedSkillIds.push(skill.id);
          const live = mockSkills.find((s) => s.id === skill.id);
          if (live) {
            live.usageCount += 1;
            live.lastAppliedAt = nowIso;
          }
          const existingApplied: AppliedSkillSummary[] = [
            ...(cap.appliedSkills ?? []),
          ];
          if (
            !existingApplied.some(
              (a) =>
                a.skillId === skill.id && a.stage === "transcript_glossary"
            )
          ) {
            existingApplied.push({
              skillId: skill.id,
              skillName: skill.name,
              stage: "transcript_glossary",
              feedback: null,
            });
            cap.appliedSkills = existingApplied;
          }
        }
      }

      return {
        captureId,
        appliedSkillIds,
        blocksHealed: healedBlockIdSet.size,
        totalReplacements,
      };
    },
    testMatchSkillsForCapture: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);
      return structuredClone(matchSkillsForCaptureInMemory(cap));
    },
    exportSkillMarkdown: async (skillId) => {
      const skill = mockSkills.find((s) => s.id === skillId);
      if (!skill) throw new Error(`Skill '${skillId}' not found`);
      return formatSkillMarkdownInMemory(skill);
    },
    importSkillMarkdown: async (workspaceId, rawMd) => {
      const parsed = parseSkillMarkdownInMemory(rawMd);
      const nowIso = new Date().toISOString();
      const targetSlug =
        parsed.slug || slugifyTitle(parsed.name, nextId("skill"));
      const existing = mockSkills.find(
        (s) => s.workspaceId === workspaceId && s.slug === targetSlug
      );
      if (existing) {
        mockSkillRollbacks.set(existing.id, structuredClone(existing));
        existing.name = parsed.name;
        existing.description = parsed.description;
        existing.skillKind = parsed.skillKind;
        existing.areaFilter = parsed.areaFilter;
        existing.preferredProfileId = parsed.preferredProfileId;
        existing.triggerKeywords = parsed.triggerKeywords;
        existing.triggerPeople = parsed.triggerPeople;
        existing.triggerTitleGlobs = parsed.triggerTitleGlobs;
        existing.glossaryRules = parsed.glossaryRules;
        existing.polishInstructions = parsed.polishInstructions;
        existing.summaryTemplateMd = parsed.summaryTemplateMd;
        existing.recapTemplate = parsed.recapTemplate;
        existing.hasRollback = true;
        existing.updatedAt = nowIso;
        return structuredClone(existing);
      }
      const id = nextId("skill");
      const created: HarnessSkill = {
        id,
        workspaceId,
        slug: targetSlug,
        name: parsed.name,
        description: parsed.description,
        skillKind: parsed.skillKind,
        status: "active",
        pinned: false,
        origin: "user",
        projectId: null,
        areaFilter: parsed.areaFilter,
        triggerKeywords: parsed.triggerKeywords,
        triggerPeople: parsed.triggerPeople,
        triggerTitleGlobs: parsed.triggerTitleGlobs,
        glossaryRules: parsed.glossaryRules,
        polishInstructions: parsed.polishInstructions,
        summaryTemplateMd: parsed.summaryTemplateMd,
        recapTemplate: parsed.recapTemplate,
        preferredProfileId: parsed.preferredProfileId,
        evidenceCaptureIds: [],
        confidence: 1.0,
        usageCount: 0,
        thumbsUp: 0,
        thumbsDown: 0,
        postEditCount: 0,
        lastAppliedAt: null,
        markdownPath: `~/.local/share/voice-harness/skills/${workspaceId}/${targetSlug}.md`,
        hasRollback: false,
        createdAt: nowIso,
        updatedAt: nowIso,
      };
      mockSkills.unshift(created);
      return structuredClone(created);
    },
    refineHarnessSkillLlm: async (skillId) => {
      const skill = mockSkills.find((s) => s.id === skillId);
      if (!skill) throw new Error(`Skill '${skillId}' not found`);
      mockSkillRollbacks.set(skill.id, structuredClone(skill));
      const baseInstr = skill.polishInstructions.trim();
      skill.polishInstructions = baseInstr
        ? `${baseInstr}\nKeep headings crisp, preserve timestamps, and avoid altering spoken quotes.`
        : `Apply ${skill.name} consistently while preserving exact terminology and timestamps.`;
      skill.origin = "llm_refined";
      skill.hasRollback = true;
      skill.updatedAt = new Date().toISOString();
      return structuredClone(skill);
    },
    refreshProjectRollingBrief: async (projectId) => {
      const targetId = projectId.trim();
      let matchedWorkspaceId: string | null = null;
      let matchedProject: ProjectHubSummary | null = null;
      const wsIds = Array.from(
        new Set([activeWorkspaceId, ...workspaces.map((w) => w.id)])
      );
      for (const wsId of wsIds) {
        const hub = buildMockWorkspaceHub(wsId);
        const found = hub.projects.find((p) => p.id === targetId);
        if (found) {
          matchedWorkspaceId = wsId;
          matchedProject = found;
          break;
        }
      }
      if (!matchedProject || !matchedWorkspaceId) {
        throw new Error(`Project '${targetId}' not found`);
      }

      const capSet = new Set(matchedProject.captureIds);
      const linkedCaptures = captures
        .filter(
          (c) =>
            c.workspaceId === matchedWorkspaceId && capSet.has(c.id)
        )
        .slice(0, 8);
      const openCommitments = mockCommitments
        .filter(
          (cm) =>
            cm.workspaceId === matchedWorkspaceId &&
            cm.status === "open" &&
            (cm.projectId === matchedProject!.id ||
              cm.projectName?.toLowerCase() ===
                matchedProject!.name.toLowerCase() ||
              (cm.captureId !== null && capSet.has(cm.captureId)))
        )
        .slice(0, 12);

      const totalMins = Math.max(
        0,
        Math.round(matchedProject.totalMeetingMs / 60_000)
      );
      const meetingWord =
        matchedProject.meetingCount === 1 ? "meeting" : "meetings";
      const lines: string[] = [
        `Status: ${matchedProject.status} · ${matchedProject.meetingCount} ${meetingWord} (${totalMins}m)`,
      ];

      if (linkedCaptures.length > 0) {
        lines.push("", "Recent updates:");
        for (const cap of linkedCaptures) {
          const dateShort = cap.recordedAt.slice(0, 10);
          const excerpt = (
            cap.polishOutputs[0]?.summary ||
            cap.blocks[0]?.text ||
            ""
          )
            .trim()
            .slice(0, 140);
          lines.push(
            excerpt
              ? `- ${dateShort} · ${cap.title}: ${excerpt}`
              : `- ${dateShort} · ${cap.title}`
          );
        }
      }

      if (openCommitments.length > 0) {
        lines.push("", "Open commitments:");
        for (const cm of openCommitments) {
          const dirLabel =
            cm.direction === "i_owe"
              ? "I owe"
              : cm.direction === "they_owe"
                ? "They owe"
                : "Mutual";
          const duePart = cm.deadlineAt
            ? ` (due ${cm.deadlineAt.slice(0, 10)})`
            : "";
          lines.push(`- [${dirLabel}] ${cm.text}${duePart}`);
        }
      }

      const rollingBrief = lines.join("\n");
      const nowIso = new Date().toISOString();
      const key = `${matchedWorkspaceId}::${matchedProject.name.toLowerCase()}`;
      const existing = mockCustomProjects.get(key);
      mockCustomProjects.set(key, {
        id: existing?.id ?? matchedProject.id,
        workspaceId: matchedWorkspaceId,
        name: matchedProject.name,
        description: existing?.description ?? matchedProject.description,
        status: existing?.status ?? matchedProject.status,
        rollingBrief,
        updatedAt: nowIso,
      });

      const refreshedHub = buildMockWorkspaceHub(matchedWorkspaceId);
      const refreshed = refreshedHub.projects.find(
        (p) => p.name.toLowerCase() === matchedProject!.name.toLowerCase()
      );
      if (!refreshed) {
        throw new Error(`Project '${targetId}' not found after refresh`);
      }
      return structuredClone(refreshed);
    },
    autoTagAndClassifyCapture: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);

      // HARD PRIVACY INVARIANT: Never reads `mockPrivateNotes`.
      const titleLower = cap.title.toLowerCase();
      const notesLower = (cap.meetingNotesMd ?? "").toLowerCase();
      const corpus = [
        cap.title,
        cap.meetingNotesMd ?? "",
        ...cap.blocks.map((b) => b.text),
      ]
        .filter((s) => s.trim().length > 0)
        .join("\n");
      const corpusLower = corpus.toLowerCase();

      const hasWholePhrase = (haystack: string, needle: string): boolean => {
        const clean = needle.trim().toLowerCase();
        if (!clean) return false;
        const escaped = clean.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        return new RegExp(`(^|[^a-z0-9])${escaped}([^a-z0-9]|$)`, "i").test(
          haystack
        );
      };

      const existingTags = new Set<string>(
        cap.tags
          .map((t) => normalizeTag(t))
          .filter((t): t is string => Boolean(t))
      );
      const workspaceTags = getWorkspaceTagList(cap.workspaceId);
      const candidates: string[] = [];

      // 1. Reuse matching existing workspace tags first
      for (const rawTag of workspaceTags) {
        const norm = normalizeTag(rawTag);
        if (!norm || existingTags.has(norm)) continue;
        if (hasWholePhrase(corpusLower, norm)) {
          existingTags.add(norm);
          candidates.push(norm);
          if (candidates.length >= 3) break;
        }
      }

      // 2. Extract topic keywords up to 3 total new topic tags
      const topicKeywords = [
        "pipewire",
        "wayland",
        "architecture",
        "design",
        "pricing",
        "roadmap",
        "podcast",
        "security",
        "onboarding",
        "deployment",
        "performance",
        "testing",
        "release",
        "budget",
        "marketing",
        "product",
        "backend",
        "frontend",
        "database",
        "api",
        "rust",
        "linux",
        "audio",
        "latency",
        "proposal",
        "feedback",
        "planning",
        "sprint",
        "refactor",
      ];
      if (candidates.length < 3) {
        for (const kw of topicKeywords) {
          if (candidates.length >= 3) break;
          if (existingTags.has(kw)) continue;
          if (hasWholePhrase(corpusLower, kw)) {
            existingTags.add(kw);
            candidates.push(kw);
          }
        }
      }

      const addedTags: string[] = [];
      for (const tag of candidates) {
        if (!cap.tags.includes(tag)) {
          cap.tags = [...cap.tags, tag].sort();
          addedTags.push(tag);
        }
      }

      // 3. Link matching project if found
      const hub = buildMockWorkspaceHub(cap.workspaceId);
      let bestProject: ProjectHubSummary | null = null;
      let bestScore = 0;
      for (const proj of hub.projects) {
        const projLower = proj.name.trim().toLowerCase();
        if (!projLower) continue;
        const directMatch = (haystack: string) =>
          projLower.length <= 3
            ? hasWholePhrase(haystack, projLower)
            : haystack.includes(projLower);
        let score = 0;
        if (directMatch(titleLower)) {
          score = 100 + projLower.length;
        } else if (directMatch(notesLower)) {
          score = 80 + projLower.length;
        } else if (directMatch(corpusLower)) {
          score = 60 + projLower.length;
        } else {
          const tokens = Array.from(
            new Set(
              projLower
                .split(/[^a-z0-9]+/)
                .filter((tok) => tok.length >= 3 && tok !== "project")
            )
          );
          const matchedTokens = tokens.filter((tok) =>
            hasWholePhrase(corpusLower, tok)
          );
          if (matchedTokens.length >= 2) {
            score = 30 + matchedTokens.length * 10;
          }
        }
        if (score > bestScore) {
          bestScore = score;
          bestProject = proj;
        }
      }

      let suggestedProjectId: string | null = null;
      let suggestedProjectName: string | null = null;
      if (bestProject) {
        mockCaptureProjectLinks.set(cap.id, new Set<string>([bestProject.id]));
        suggestedProjectId = bestProject.id;
        suggestedProjectName = bestProject.name;
      }

      // 4. Move Unsorted to Meetings / Journal / Recordings
      let suggestedArea: string | null = null;
      let appliedOrganization = false;
      if (cap.area === "Unsorted") {
        let targetArea: Area;
        if (
          cap.captureKind === "Capture-Meeting" ||
          cap.speakers.length >= 2
        ) {
          targetArea = "Meetings";
        } else if (
          /\b(journal|reflection|diary|tagebuch|braindump)\b/i.test(corpusLower)
        ) {
          targetArea = "Journal";
        } else {
          targetArea = "Recordings";
        }
        cap.area = targetArea;
        cap.suggestedDestination = null;
        recomputeWorkspaceCounts();
        suggestedArea = targetArea;
        appliedOrganization = true;
      }

      return {
        captureId: cap.id,
        addedTags,
        suggestedProjectId,
        suggestedProjectName,
        suggestedArea,
        appliedOrganization,
      };
    },
    buildNotionReadyMarkdown: async (captureId) => {
      const cap = captures.find((c) => c.id === captureId);
      if (!cap) throw new Error(`Capture '${captureId}' not found`);

      // HARD PRIVACY INVARIANT: Strictly excludes `mockPrivateNotes`.
      const openCommitments = mockCommitments.filter(
        (c) => c.captureId === captureId && c.status === "open"
      );

      const dateStr = cap.recordedAt.slice(0, 10);
      const areaDisplay =
        cap.subArea && cap.subArea.trim()
          ? `${cap.area} / ${cap.subArea.trim()}`
          : cap.area;
      const speakersDisplay =
        cap.speakers.length > 0
          ? cap.speakers
              .map((s) => s.name.trim())
              .filter(Boolean)
              .join(", ") || "Self"
          : "Self";

      const metaParts = [
        `**Date:** ${dateStr}`,
        `**Duration:** ${formatDurationMs(cap.durationMs)}`,
        `**Area:** ${areaDisplay}`,
        `**Speakers:** ${speakersDisplay}`,
      ];
      if (cap.tags.length > 0) {
        metaParts.push(
          `**Tags:** ${cap.tags.map((t) => `#${t}`).join(" ")}`
        );
      }

      const mdParts: string[] = [
        `# ${cap.title}`,
        "",
        `> ${metaParts.join(" · ")}`,
        "",
        "## Summary & Key Points",
        "",
      ];

      let wroteSummary = false;
      const latestPolish = cap.polishOutputs[0];
      if (latestPolish) {
        const summaryTrim = latestPolish.summary.trim();
        const contentTrim = latestPolish.contentMd.trim();
        if (summaryTrim) {
          mdParts.push(summaryTrim, "");
          wroteSummary = true;
        }
        if (contentTrim && contentTrim !== summaryTrim) {
          mdParts.push(contentTrim, "");
          wroteSummary = true;
        }
      }
      const notesTrim = (cap.meetingNotesMd ?? "").trim();
      if (notesTrim) {
        if (wroteSummary) {
          mdParts.push("### Meeting Notes", "");
        }
        mdParts.push(notesTrim, "");
        wroteSummary = true;
      }
      if (!wroteSummary) {
        mdParts.push("_No summary or notes captured yet._", "");
      }

      mdParts.push("## Action Items & Commitments", "");
      const seenActionTexts = new Set<string>();
      const actionLines: string[] = [];

      for (const c of openCommitments) {
        const text = c.text.trim();
        if (!text) continue;
        seenActionTexts.add(text.toLowerCase());
        const ownerTrim = c.ownerName.trim();
        const badge =
          c.direction === "i_owe"
            ? "I owe"
            : c.direction === "they_owe"
              ? ownerTrim
                ? `They owe · ${ownerTrim}`
                : "They owe"
              : ownerTrim || "Owner";
        const ts = `@${formatDurationMs(c.sourceMs)}`;
        const duePart = c.deadlineAt ? c.deadlineAt.slice(0, 10) : null;
        const suffix = duePart ? ` (Due ${duePart} · ${ts})` : ` (${ts})`;
        actionLines.push(`- [ ] **[${badge}]** ${text}${suffix}`);
      }

      for (const t of cap.tasks) {
        if (t.done) continue;
        const text = t.text.trim();
        if (!text || seenActionTexts.has(text.toLowerCase())) continue;
        seenActionTexts.add(text.toLowerCase());
        const badge = t.owner?.trim() || "Owner";
        const ts = `@${formatDurationMs(t.sourceMs)}`;
        actionLines.push(`- [ ] **[${badge}]** ${text} (${ts})`);
      }

      if (actionLines.length > 0) {
        mdParts.push(...actionLines, "");
      } else {
        mdParts.push("_No open action items or commitments._", "");
      }

      mdParts.push("## Transcript", "");
      const speakerById = new Map(cap.speakers.map((s) => [s.id, s.name]));
      const transcriptLines: string[] = [];
      for (const blk of cap.blocks) {
        const text = blk.text.trim();
        if (!text) continue;
        const spk =
          (blk.speakerId && speakerById.get(blk.speakerId)?.trim()) ||
          "Speaker";
        transcriptLines.push(
          `**[${formatDurationMs(blk.startMs)}] ${spk}:** ${text}`,
          ""
        );
      }
      if (transcriptLines.length > 0) {
        mdParts.push(...transcriptLines);
      } else {
        mdParts.push("_No transcript blocks recorded._", "");
      }

      const slug =
        cap.title
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/^-+|-+$/g, "")
          .slice(0, 64) || cap.id;

      return {
        captureId: cap.id,
        title: cap.title,
        filename: `${slug}-notion.md`,
        markdown: mdParts.join("\n"),
        notionNewPageUrl: "https://www.notion.so/new",
        excludedPrivateNotes: true,
      };
    },
    setTrayRecordingState: async () => {},
    subscribeGlobalTriggers: async () => () => {},
    syncCompanionPill: async () => {},
    openLiveScratchpad: async () => {},
    hideLiveScratchpad: async () => {},
    publishCompanionState: async () => {},
    getCompanionState: async () => null,
    dispatchCompanionAction: async () => {},
    subscribeCompanionState: async () => () => {},
    subscribeCompanionActions: async () => () => {},
  };

  function matchSkillsForCaptureInMemory(cap: CaptureDetail): MatchedSkill[] {
    const haystack = [
      cap.title,
      cap.meetingNotesMd ?? "",
      ...cap.tags,
      ...cap.blocks.map((b) => b.text),
      ...cap.blocks.map((b) => b.editorNote ?? ""),
    ]
      .join(" ")
      .toLowerCase();
    const speakerNames = cap.speakers
      .filter((s) => !s.isSelf)
      .map((s) => s.name.toLowerCase());

    const matches: MatchedSkill[] = [];
    for (const skill of mockSkills) {
      if (skill.workspaceId !== cap.workspaceId || skill.status !== "active") {
        continue;
      }
      let score = 0;
      const reasons: string[] = [];

      if (skill.pinned) {
        score += 35;
        reasons.push("Pinned skill");
      }
      if (
        skill.areaFilter &&
        skill.areaFilter.toLowerCase() === cap.area.toLowerCase()
      ) {
        score += 20;
        reasons.push(`Area: ${cap.area}`);
      }
      const kwHits = skill.triggerKeywords.filter(
        (kw) => kw.trim() && haystack.includes(kw.trim().toLowerCase())
      );
      if (kwHits.length > 0) {
        score += Math.min(45, kwHits.length * 18);
        reasons.push(`Keywords: ${kwHits.slice(0, 3).join(", ")}`);
      }
      const peopleHits = skill.triggerPeople.filter((p) => {
        const lp = p.trim().toLowerCase();
        return (
          lp &&
          (speakerNames.some((s) => s.includes(lp) || lp.includes(s)) ||
            haystack.includes(lp))
        );
      });
      if (peopleHits.length > 0) {
        score += 25;
        reasons.push(`People: ${peopleHits.slice(0, 2).join(", ")}`);
      }
      const titleLower = cap.title.toLowerCase();
      const globHits = skill.triggerTitleGlobs.filter((g) => {
        const pat = g.trim().toLowerCase();
        if (!pat) return false;
        const regex = new RegExp(
          `^${pat
            .replace(/[.+^${}()|[\]\\]/g, "\\$&")
            .replace(/\*/g, ".*")
            .replace(/\?/g, ".")}$`
        );
        return regex.test(titleLower);
      });
      if (globHits.length > 0) {
        score += 30;
        reasons.push(`Title match: ${globHits[0]}`);
      }

      if (score >= 45 || (skill.pinned && score >= 35)) {
        matches.push({
          skill: structuredClone(skill),
          score,
          matchReasons: reasons,
        });
      }
    }

    return matches.sort(
      (a, b) =>
        b.score - a.score ||
        Number(b.skill.pinned) - Number(a.skill.pinned) ||
        a.skill.name.localeCompare(b.skill.name)
    );
  }

  function yamlQuoteInMemory(val: string): string {
    return JSON.stringify(val);
  }

  function yamlUnquoteInMemory(raw: string): string {
    const t = raw.trim();
    if (
      (t.startsWith('"') && t.endsWith('"')) ||
      (t.startsWith("'") && t.endsWith("'"))
    ) {
      if (t.startsWith('"')) {
        try {
          return String(JSON.parse(t));
        } catch {
          return t.slice(1, -1);
        }
      }
      return t.slice(1, -1);
    }
    return t;
  }

  function formatSkillMarkdownInMemory(skill: HarnessSkill): string {
    const lines: string[] = [];
    lines.push("---");
    lines.push(`name: ${yamlQuoteInMemory(skill.name)}`);
    lines.push(`slug: ${yamlQuoteInMemory(skill.slug)}`);
    lines.push(`kind: ${skill.skillKind}`);
    if (skill.description.trim()) {
      lines.push(`description: ${yamlQuoteInMemory(skill.description)}`);
    }
    if (skill.areaFilter?.trim()) {
      lines.push(`area_filter: ${yamlQuoteInMemory(skill.areaFilter)}`);
    }
    if (skill.preferredProfileId?.trim()) {
      lines.push(
        `preferred_profile_id: ${yamlQuoteInMemory(skill.preferredProfileId)}`
      );
    }
    if (skill.triggerKeywords.length > 0) {
      lines.push("trigger_keywords:");
      for (const kw of skill.triggerKeywords) {
        lines.push(`  - ${yamlQuoteInMemory(kw)}`);
      }
    }
    if (skill.triggerPeople.length > 0) {
      lines.push("trigger_people:");
      for (const p of skill.triggerPeople) {
        lines.push(`  - ${yamlQuoteInMemory(p)}`);
      }
    }
    if (skill.triggerTitleGlobs.length > 0) {
      lines.push("trigger_title_globs:");
      for (const g of skill.triggerTitleGlobs) {
        lines.push(`  - ${yamlQuoteInMemory(g)}`);
      }
    }
    if (skill.glossaryRules.length > 0) {
      lines.push("glossary:");
      for (const r of skill.glossaryRules) {
        lines.push(`  - wrong: ${yamlQuoteInMemory(r.wrong)}`);
        lines.push(`    canonical: ${yamlQuoteInMemory(r.canonical)}`);
      }
    }
    const rt = skill.recapTemplate;
    if (
      rt &&
      (rt.subjectPrefix ||
        rt.greeting ||
        rt.summaryHeading ||
        rt.decisionsHeading ||
        rt.actionsHeading ||
        rt.signoff ||
        rt.locale)
    ) {
      lines.push("recap_template:");
      if (rt.subjectPrefix)
        lines.push(`  subject_prefix: ${yamlQuoteInMemory(rt.subjectPrefix)}`);
      if (rt.greeting)
        lines.push(`  greeting: ${yamlQuoteInMemory(rt.greeting)}`);
      if (rt.summaryHeading)
        lines.push(`  summary_heading: ${yamlQuoteInMemory(rt.summaryHeading)}`);
      if (rt.decisionsHeading)
        lines.push(
          `  decisions_heading: ${yamlQuoteInMemory(rt.decisionsHeading)}`
        );
      if (rt.actionsHeading)
        lines.push(`  actions_heading: ${yamlQuoteInMemory(rt.actionsHeading)}`);
      if (rt.signoff) lines.push(`  signoff: ${yamlQuoteInMemory(rt.signoff)}`);
      if (rt.locale) lines.push(`  locale: ${yamlQuoteInMemory(rt.locale)}`);
    }
    lines.push("---");
    lines.push("");
    lines.push(`# ${skill.name}`);
    if (skill.polishInstructions.trim()) {
      lines.push("");
      lines.push("## Polish Instructions");
      lines.push(skill.polishInstructions.trim());
    }
    if (skill.summaryTemplateMd.trim()) {
      lines.push("");
      lines.push("## Summary Template");
      lines.push(skill.summaryTemplateMd.trim());
    }
    lines.push("");
    return lines.join("\n");
  }

  function parseSkillMarkdownInMemory(rawMd: string): {
    slug: string | null;
    name: string;
    description: string;
    skillKind: SkillKind;
    areaFilter: string | null;
    preferredProfileId: string | null;
    triggerKeywords: string[];
    triggerPeople: string[];
    triggerTitleGlobs: string[];
    glossaryRules: SkillGlossaryRule[];
    polishInstructions: string;
    summaryTemplateMd: string;
    recapTemplate: SkillRecapTemplate;
  } {
    const normalized = rawMd.replace(/\r\n/g, "\n").trimStart();
    let frontmatter = "";
    let body = normalized;
    if (normalized.startsWith("---\n")) {
      const rest = normalized.slice(4);
      const closeIdx = rest.indexOf("\n---");
      if (closeIdx < 0) {
        throw new Error(
          "Malformed SKILL.md: missing closing '---' YAML frontmatter delimiter"
        );
      }
      frontmatter = rest.slice(0, closeIdx);
      body = rest.slice(closeIdx + 4).replace(/^\n/, "");
    }

    let slug: string | null = null;
    let name = "";
    let description = "";
    let skillKind: SkillKind = "polish_playbook";
    let areaFilter: string | null = null;
    let preferredProfileId: string | null = null;
    const triggerKeywords: string[] = [];
    const triggerPeople: string[] = [];
    const triggerTitleGlobs: string[] = [];
    const glossaryRules: SkillGlossaryRule[] = [];
    const recapTemplate: SkillRecapTemplate = {
      subjectPrefix: "",
      greeting: "",
      summaryHeading: "",
      decisionsHeading: "",
      actionsHeading: "",
      signoff: "",
      locale: "",
    };

    let section = "";
    let pendingWrong: string | null = null;
    const validKinds = new Set<SkillKind>([
      "glossary_pack",
      "meeting_format",
      "polish_playbook",
      "client_recap",
    ]);

    for (const rawLine of frontmatter.split("\n")) {
      const trimmed = rawLine.trim();
      if (!trimmed || trimmed.startsWith("#")) continue;
      if (rawLine.startsWith("  - ")) {
        const item = rawLine.slice(4).trim();
        if (section === "trigger_keywords") {
          triggerKeywords.push(yamlUnquoteInMemory(item));
        } else if (section === "trigger_people") {
          triggerPeople.push(yamlUnquoteInMemory(item));
        } else if (section === "trigger_title_globs") {
          triggerTitleGlobs.push(yamlUnquoteInMemory(item));
        } else if (section === "glossary" && item.startsWith("wrong:")) {
          pendingWrong = yamlUnquoteInMemory(item.slice("wrong:".length));
        }
        continue;
      }
      if (rawLine.startsWith("    ") && section === "glossary") {
        if (trimmed.startsWith("canonical:") && pendingWrong !== null) {
          const canon = yamlUnquoteInMemory(
            trimmed.slice("canonical:".length)
          );
          if (pendingWrong && canon) {
            glossaryRules.push({ wrong: pendingWrong, canonical: canon });
          }
          pendingWrong = null;
        }
        continue;
      }
      if (rawLine.startsWith("  ") && section === "recap_template") {
        const colon = trimmed.indexOf(":");
        if (colon > 0) {
          const k = trimmed.slice(0, colon).trim();
          const v = yamlUnquoteInMemory(trimmed.slice(colon + 1));
          if (k === "subject_prefix") recapTemplate.subjectPrefix = v;
          else if (k === "greeting") recapTemplate.greeting = v;
          else if (k === "summary_heading") recapTemplate.summaryHeading = v;
          else if (k === "decisions_heading") recapTemplate.decisionsHeading = v;
          else if (k === "actions_heading") recapTemplate.actionsHeading = v;
          else if (k === "signoff") recapTemplate.signoff = v;
          else if (k === "locale") recapTemplate.locale = v;
        }
        continue;
      }
      const colon = trimmed.indexOf(":");
      if (colon > 0) {
        const key = trimmed.slice(0, colon).trim();
        const val = trimmed.slice(colon + 1).trim();
        if (!val) {
          section = key;
        } else {
          section = "";
          const unq = yamlUnquoteInMemory(val);
          if (key === "name") name = unq;
          else if (key === "slug") slug = unq || null;
          else if (key === "kind" && validKinds.has(unq as SkillKind)) {
            skillKind = unq as SkillKind;
          } else if (key === "description") description = unq;
          else if (key === "area_filter") areaFilter = unq || null;
          else if (key === "preferred_profile_id") {
            preferredProfileId = unq || null;
          }
        }
      }
    }

    let polishInstructions = "";
    let summaryTemplateMd = "";
    let bodySection: "none" | "polish" | "summary" = "none";
    const polishBuf: string[] = [];
    const summaryBuf: string[] = [];

    for (const line of body.split("\n")) {
      const t = line.trim();
      if (!name && t.startsWith("# ")) {
        name = t.slice(2).trim();
        continue;
      }
      if (/^##\s+polish instructions/i.test(t)) {
        bodySection = "polish";
        continue;
      }
      if (/^##\s+summary template/i.test(t)) {
        bodySection = "summary";
        continue;
      }
      if (bodySection === "polish") polishBuf.push(line);
      else if (bodySection === "summary") summaryBuf.push(line);
    }
    polishInstructions = polishBuf.join("\n").trim();
    summaryTemplateMd = summaryBuf.join("\n").trim();

    if (!name.trim()) {
      throw new Error("Imported SKILL.md must include a skill name");
    }

    return {
      slug,
      name: name.trim(),
      description: description.trim(),
      skillKind,
      areaFilter,
      preferredProfileId,
      triggerKeywords,
      triggerPeople,
      triggerTitleGlobs,
      glossaryRules,
      polishInstructions,
      summaryTemplateMd,
      recapTemplate,
    };
  }

  function buildMockWorkspaceHub(workspaceId: string): WorkspaceHubSnapshot {
    const wsCaptures = captures.filter((c) => c.workspaceId === workspaceId);
    const wsCommitments = mockCommitments.filter((c) => c.workspaceId === workspaceId);
    const nowMs = Date.now();
    const endOfTodayMs = nowMs + 86_400_000;

    // 1. Hydrate Persons from speakers + custom persons
    const personMap = new Map<string, PersonHubSummary>();
    for (const custom of mockCustomPersons.values()) {
      if (custom.workspaceId !== workspaceId) continue;
      personMap.set(custom.name.toLowerCase(), {
        id: custom.id,
        workspaceId,
        name: custom.name,
        email: custom.email,
        roleOrOrg: custom.roleOrOrg,
        notes: custom.notes,
        firstSeenAt: custom.firstSeenAt,
        lastSeenAt: custom.lastSeenAt,
        meetingCount: 0,
        totalMeetingMs: 0,
        openIOweCount: 0,
        openTheyOweCount: 0,
        deferredCount: 0,
        captureIds: [],
      });
    }
    for (const cap of wsCaptures) {
      for (const spk of cap.speakers) {
        if (spk.isSelf || !spk.name.trim() || /^speaker\s/i.test(spk.name)) continue;
        const key = spk.name.trim().toLowerCase();
        const existing = personMap.get(key) ?? {
          id: `per-auto-${key.replace(/[^a-z0-9]+/g, "-")}`,
          workspaceId,
          name: spk.name.trim(),
          email: null,
          roleOrOrg: "",
          notes: "",
          firstSeenAt: cap.recordedAt,
          lastSeenAt: cap.recordedAt,
          meetingCount: 0,
          totalMeetingMs: 0,
          openIOweCount: 0,
          openTheyOweCount: 0,
          deferredCount: 0,
          captureIds: [],
        };
        if (!existing.captureIds.includes(cap.id)) {
          existing.captureIds.push(cap.id);
          existing.meetingCount += 1;
          existing.totalMeetingMs += cap.durationMs;
        }
        if (cap.recordedAt > existing.lastSeenAt) existing.lastSeenAt = cap.recordedAt;
        personMap.set(key, existing);
      }
    }
    for (const p of personMap.values()) {
      const capSet = new Set(p.captureIds);
      for (const c of wsCommitments) {
        const matches =
          c.personId === p.id ||
          c.personName?.toLowerCase() === p.name.toLowerCase() ||
          (c.captureId !== null && capSet.has(c.captureId));
        if (!matches) continue;
        if (c.status === "open") {
          if (c.direction === "i_owe") p.openIOweCount += 1;
          else if (c.direction === "they_owe") p.openTheyOweCount += 1;
        }
        if (c.timesDeferred > 0) p.deferredCount += c.timesDeferred;
      }
    }
    const persons = Array.from(personMap.values()).sort(
      (a, b) => b.totalMeetingMs - a.totalMeetingMs || a.name.localeCompare(b.name)
    );

    // 2. Hydrate Projects from folders + custom projects
    const projMap = new Map<string, ProjectHubSummary>();
    for (const custom of mockCustomProjects.values()) {
      if (custom.workspaceId !== workspaceId) continue;
      projMap.set(custom.name.toLowerCase(), {
        id: custom.id,
        workspaceId,
        name: custom.name,
        description: custom.description,
        status: custom.status,
        rollingBrief: custom.rollingBrief,
        updatedAt: custom.updatedAt,
        meetingCount: 0,
        totalMeetingMs: 0,
        openIOweCount: 0,
        openTheyOweCount: 0,
        overdueCount: 0,
        deferredTotal: 0,
        recurringTopics: [],
        asyncCandidateNotice: null,
        captureIds: [],
        personNames: [],
      });
    }
    for (const cap of wsCaptures) {
      const explicitLinks = mockCaptureProjectLinks.get(cap.id);
      if (explicitLinks && explicitLinks.size > 0) {
        for (const prj of projMap.values()) {
          if (explicitLinks.has(prj.id)) {
            if (!prj.captureIds.includes(cap.id)) {
              prj.captureIds.push(cap.id);
              prj.meetingCount += 1;
              prj.totalMeetingMs += cap.durationMs;
            }
            for (const t of cap.tags) {
              if (!prj.recurringTopics.includes(t)) prj.recurringTopics.push(t);
            }
            for (const s of cap.speakers) {
              if (!s.isSelf && s.name && !prj.personNames.includes(s.name)) {
                prj.personNames.push(s.name);
              }
            }
          }
        }
        continue;
      }
      const projName = (cap.folder || cap.subArea || "").trim();
      if (!projName || /^(work|professional|private|unsorted|general)$/i.test(projName)) {
        continue;
      }
      const key = projName.toLowerCase();
      const existing = projMap.get(key) ?? {
        id: `prj-auto-${key.replace(/[^a-z0-9]+/g, "-")}`,
        workspaceId,
        name: projName,
        description: "",
        status: "active",
        rollingBrief: cap.polishOutputs[0]?.summary ?? "",
        updatedAt: cap.recordedAt,
        meetingCount: 0,
        totalMeetingMs: 0,
        openIOweCount: 0,
        openTheyOweCount: 0,
        overdueCount: 0,
        deferredTotal: 0,
        recurringTopics: [],
        asyncCandidateNotice: null,
        captureIds: [],
        personNames: [],
      };
      if (!existing.captureIds.includes(cap.id)) {
        existing.captureIds.push(cap.id);
        existing.meetingCount += 1;
        existing.totalMeetingMs += cap.durationMs;
      }
      for (const t of cap.tags) {
        if (!existing.recurringTopics.includes(t)) existing.recurringTopics.push(t);
      }
      for (const s of cap.speakers) {
        if (!s.isSelf && s.name && !existing.personNames.includes(s.name)) {
          existing.personNames.push(s.name);
        }
      }
      projMap.set(key, existing);
    }
    for (const prj of projMap.values()) {
      const capSet = new Set(prj.captureIds);
      for (const c of wsCommitments) {
        const matches =
          c.projectId === prj.id ||
          c.projectName?.toLowerCase() === prj.name.toLowerCase() ||
          (c.captureId !== null && capSet.has(c.captureId));
        if (!matches) continue;
        if (c.status === "open") {
          if (c.direction === "i_owe") prj.openIOweCount += 1;
          else if (c.direction === "they_owe") prj.openTheyOweCount += 1;
          if (c.deadlineAt && Date.parse(c.deadlineAt) < nowMs) prj.overdueCount += 1;
        }
        prj.deferredTotal += c.timesDeferred;
      }
    }
    const projects = Array.from(projMap.values()).sort(
      (a, b) => b.totalMeetingMs - a.totalMeetingMs || a.name.localeCompare(b.name)
    );

    // 3. Build Daily Scrub + Pre-Call Briefs (silence-over-filler)
    const dueTodayOrOverdue = wsCommitments.filter(
      (c) => c.status === "open" && (!c.deadlineAt || Date.parse(c.deadlineAt) <= endOfTodayMs)
    );
    const recentlyDeferred = wsCommitments.filter(
      (c) => c.status === "open" && c.timesDeferred > 0
    );
    const yesterdayRecaps: DailyScrubRecapItem[] = wsCaptures.slice(0, 4).map((cap) => ({
      captureId: cap.id,
      title: cap.title,
      recordedAt: cap.recordedAt,
      durationMs: cap.durationMs,
      openCommitmentCount: wsCommitments.filter(
        (c) => c.captureId === cap.id && c.status === "open"
      ).length,
      summaryExcerpt:
        cap.polishOutputs[0]?.summary ||
        cap.blocks[0]?.text.slice(0, 140) ||
        "Recorded locally.",
    }));

    const wsCalendarEvents = calendarCacheByWorkspace.get(workspaceId) ?? [];
    const preCallBriefs: PreCallBrief[] = [];
    for (const ev of wsCalendarEvents.slice(0, 4)) {
      const matchedPerson = persons.find((p) =>
        ev.attendees.some((a) => a.toLowerCase().includes(p.name.toLowerCase().split(" ")[0] ?? ""))
      );
      const lastCapId = matchedPerson?.captureIds[0] ?? wsCaptures[0]?.id ?? null;
      const lastCap = lastCapId ? wsCaptures.find((c) => c.id === lastCapId) : null;
      const iOweItems = wsCommitments.filter(
        (c) =>
          c.status === "open" &&
          c.direction === "i_owe" &&
          (matchedPerson ? c.personName === matchedPerson.name || c.captureId === lastCapId : false)
      );
      const theyOweItems = wsCommitments.filter(
        (c) =>
          c.status === "open" &&
          c.direction === "they_owe" &&
          (matchedPerson ? c.personName === matchedPerson.name || c.captureId === lastCapId : false)
      );
      if (!lastCap && iOweItems.length === 0 && theyOweItems.length === 0) {
        continue; // Granola silence-over-filler rule
      }
      preCallBriefs.push({
        calendarEventId: ev.id,
        eventTitle: ev.title,
        startsAt: ev.startsAt,
        timeLabel: ev.timeLabel,
        attendees: ev.attendees,
        lastMeetingCaptureId: lastCap?.id ?? null,
        lastMeetingTitle: lastCap?.title ?? null,
        lastMeetingSummary: lastCap?.polishOutputs[0]?.summary ?? lastCap?.blocks[0]?.text ?? null,
        iOweItems,
        theyOweItems,
      });
    }

    return structuredClone({
      workspaceId,
      projects,
      persons,
      commitments: wsCommitments,
      dailyScrub: {
        workspaceId,
        generatedAt: new Date().toISOString(),
        dueTodayOrOverdue,
        recentlyDeferred,
        yesterdayRecaps,
        preCallBriefs,
        totalMeetingMsLast7d: wsCaptures.reduce((acc, c) => acc + c.durationMs, 0),
      },
    });
  }

  function normalizeCalendarEndpointUrl(raw: string): string {
    return raw.trim().replace(/^webcals?:\/\//i, "https://");
  }

  function formatCalendarDayLabel(dateMs: number, todayStartMs: number): string {
    const dayMs = 86_400_000;
    const d = new Date(dateMs);
    const eventDayStart = Date.UTC(
      d.getUTCFullYear(),
      d.getUTCMonth(),
      d.getUTCDate()
    );
    const diffDays = Math.round((eventDayStart - todayStartMs) / dayMs);
    if (diffDays === 0) return "Today";
    if (diffDays === 1) return "Tomorrow";
    const weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const months = [
      "Jan", "Feb", "Mar", "Apr", "May", "Jun",
      "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    return `${weekdays[d.getUTCDay()]}, ${months[d.getUTCMonth()]} ${d.getUTCDate()}`;
  }

  function parseIcsDateTime(rawVal: string): number | null {
    const val = rawVal.trim();
    const fullMatch = val.match(
      /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z?$/
    );
    if (fullMatch) {
      const [, y, m, d, hh, mm, ss] = fullMatch;
      return Date.UTC(
        Number(y),
        Number(m) - 1,
        Number(d),
        Number(hh),
        Number(mm),
        Number(ss)
      );
    }
    const dateOnlyMatch = val.match(/^(\d{4})(\d{2})(\d{2})$/);
    if (dateOnlyMatch) {
      const [, y, m, d] = dateOnlyMatch;
      return Date.UTC(Number(y), Number(m) - 1, Number(d), 9, 0, 0);
    }
    const parsed = Date.parse(val);
    return Number.isNaN(parsed) ? null : parsed;
  }

  function parseIcsEventsInMemory(
    rawIcs: string,
    src: CalendarSourceConfig
  ): UpcomingCalendarEvent[] {
    const unfolded = rawIcs.replace(/\r?\n[ \t]/g, "");
    const lines = unfolded.split(/\r?\n/);
    const now = new Date();
    const todayStartMs = Date.UTC(
      now.getUTCFullYear(),
      now.getUTCMonth(),
      now.getUTCDate()
    );
    const windowEndMs = todayStartMs + 31 * 86_400_000;

    const events: UpcomingCalendarEvent[] = [];
    let inEvent = false;
    let uid = "";
    let summary = "";
    let dtStartMs: number | null = null;
    let dtEndMs: number | null = null;
    let location: string | null = null;
    let rrule = "";
    const attendees: string[] = [];
    const exdates = new Set<number>();

    const flushEvent = (): void => {
      if (!summary || dtStartMs === null) return;
      const durationMs =
        dtEndMs !== null && dtEndMs >= dtStartMs
          ? dtEndMs - dtStartMs
          : 30 * 60_000;

      const occurrences: number[] = [];
      if (rrule) {
        const parts = Object.fromEntries(
          rrule
            .split(";")
            .map((p) => p.split("=", 2))
            .filter((p) => p.length === 2)
        );
        const freq = (parts.FREQ || "").toUpperCase();
        const interval = Math.max(1, Number.parseInt(parts.INTERVAL || "1", 10) || 1);
        const countLimit = parts.COUNT
          ? Math.min(500, Math.max(1, Number.parseInt(parts.COUNT, 10) || 1))
          : 500;
        const untilMs = parts.UNTIL ? parseIcsDateTime(parts.UNTIL) : null;
        const stepDays = freq === "WEEKLY" ? 7 * interval : freq === "DAILY" ? interval : 0;

        if (stepDays > 0) {
          let cur = dtStartMs;
          for (let step = 0; step < countLimit; step += 1) {
            if (untilMs !== null && cur > untilMs) break;
            if (cur >= windowEndMs) break;
            if (cur >= todayStartMs && !exdates.has(cur)) {
              occurrences.push(cur);
            }
            cur += stepDays * 86_400_000;
          }
        }
      } else if (!exdates.has(dtStartMs)) {
        occurrences.push(dtStartMs);
      }

      occurrences.forEach((occMs, occIdx) => {
        const endMs = occMs + durationMs;
        const sDate = new Date(occMs);
        const eDate = new Date(endMs);
        const sHm = `${String(sDate.getUTCHours()).padStart(2, "0")}:${String(
          sDate.getUTCMinutes()
        ).padStart(2, "0")}`;
        const eHm = `${String(eDate.getUTCHours()).padStart(2, "0")}:${String(
          eDate.getUTCMinutes()
        ).padStart(2, "0")}`;
        const dayGroup = formatCalendarDayLabel(occMs, todayStartMs);
        const extId = uid ? `${uid}-${occIdx}` : `${nextId("ics")}-${occIdx}`;
        events.push({
          id: `calevt-${src.id}-${extId}`,
          sourceId: src.id,
          sourceProvider: src.provider,
          sourceLabel: src.label,
          externalId: extId,
          title: summary,
          startsAt: sDate.toISOString(),
          endsAt: eDate.toISOString(),
          dayGroup,
          timeLabel:
            dayGroup === "Today"
              ? `${sHm}–${eHm}`
              : `${dayGroup}, ${sHm}`,
          attendees: [...attendees],
          locationOrUrl: location,
          suggestedArea: "Meetings",
          suggestedSubArea: "Work",
        });
      });
    };

    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (line === "BEGIN:VEVENT") {
        inEvent = true;
        uid = "";
        summary = "";
        dtStartMs = null;
        dtEndMs = null;
        location = null;
        rrule = "";
        attendees.length = 0;
        exdates.clear();
        continue;
      }
      if (line === "END:VEVENT") {
        if (inEvent) flushEvent();
        inEvent = false;
        continue;
      }
      if (!inEvent || !line.includes(":")) continue;

      const colonIdx = line.indexOf(":");
      const propPart = line.slice(0, colonIdx).toUpperCase();
      const propName = propPart.split(";")[0];
      const value = line.slice(colonIdx + 1).trim();

      if (propName === "UID") uid = value;
      else if (propName === "SUMMARY") summary = value;
      else if (propName === "DTSTART") dtStartMs = parseIcsDateTime(value);
      else if (propName === "DTEND") dtEndMs = parseIcsDateTime(value);
      else if (propName === "LOCATION") location = value || null;
      else if (propName === "RRULE") rrule = value;
      else if (propName === "ATTENDEE") {
        const rawHeader = line.slice(0, colonIdx);
        const cnMatch = rawHeader.match(/;CN=([^;]+)/i);
        const cnName = cnMatch ? cnMatch[1].replace(/^"|"$/g, "").trim() : "";
        const email = value.replace(/^mailto:/i, "").trim();
        const formatted = cnName || email;
        if (formatted) attendees.push(formatted);
      } else if (propName === "EXDATE") {
        for (const item of value.split(",")) {
          const exMs = parseIcsDateTime(item);
          if (exMs !== null) exdates.add(exMs);
        }
      }
    }

    return events;
  }

  function filterEventsForHorizon(
    events: UpcomingCalendarEvent[],
    horizonDays: number,
    upcomingOnly: boolean
  ): UpcomingCalendarEvent[] {
    if (upcomingOnly) {
      return events.filter(
        (ev) => ev.dayGroup === "Today" || ev.dayGroup === "Tomorrow"
      );
    }
    const clampedHorizon = Math.min(31, Math.max(1, Math.round(horizonDays)));
    const now = new Date();
    const todayStartMs = Date.UTC(
      now.getUTCFullYear(),
      now.getUTCMonth(),
      now.getUTCDate()
    );
    const horizonEndMs = todayStartMs + clampedHorizon * 86_400_000;
    return events.filter((ev) => {
      if (ev.sourceProvider === "local_cache") return true;
      if (ev.dayGroup === "Today" || ev.dayGroup === "Tomorrow") return true;
      const ms = Date.parse(ev.startsAt);
      if (Number.isNaN(ms)) return true;
      return ms >= todayStartMs && ms < horizonEndMs;
    });
  }

  async function syncCalendarSnapshotInMemory(
    workspaceId: string,
    horizonDays: number,
    forceRefresh: boolean,
    upcomingOnly: boolean
  ): Promise<UpcomingCalendarSnapshot> {
    const wsSources = calendarSources.filter(
      (s) => s.workspaceId === workspaceId
    );
    const enabledSources = wsSources.filter((s) => s.enabled);
    const existingCache = calendarCacheByWorkspace.get(workspaceId) ?? [];

    if (calendarOffline) {
      return {
        workspaceId,
        events: structuredClone(
          filterEventsForHorizon(existingCache, horizonDays, upcomingOnly)
        ),
        sources: structuredClone(wsSources),
        hasMatonApiKey: Boolean(matonApiKeySecret),
        hasGoogleCalendarToken: Boolean(googleCalendarTokenSecret),
        hasOutlookCalendarToken: Boolean(outlookCalendarTokenSecret),
        syncState: "offlineCached",
        statusNotice:
          existingCache.length > 0
            ? "Offline · showing cached schedule"
            : "Calendar unreachable · working offline",
        lastSyncedAt:
          wsSources
            .map((s) => s.lastSyncedAt)
            .filter((v): v is string => Boolean(v))
            .sort()
            .at(-1) ?? null,
      };
    }

    if (enabledSources.length === 0) {
      return {
        workspaceId,
        events: structuredClone(
          filterEventsForHorizon(existingCache, horizonDays, upcomingOnly)
        ),
        sources: structuredClone(wsSources),
        hasMatonApiKey: Boolean(matonApiKeySecret),
        hasGoogleCalendarToken: Boolean(googleCalendarTokenSecret),
        hasOutlookCalendarToken: Boolean(outlookCalendarTokenSecret),
        syncState: existingCache.length > 0 ? "cached" : "unconfigured",
        statusNotice: null,
        lastSyncedAt: null,
      };
    }

    let missingKeyNotice: string | null = null;
    let didSync = false;
    const nowIso = new Date().toISOString();
    const todayDate = nowIso.slice(0, 10);
    const tomorrowDate = new Date(Date.now() + 86_400_000).toISOString().slice(0, 10);
    const nextEvents: UpcomingCalendarEvent[] = [];

    for (const src of enabledSources) {
      if (src.provider === "maton_google") {
        if (!matonApiKeySecret) {
          missingKeyNotice =
            existingCache.length > 0
              ? "Maton API key not set · showing cached schedule"
              : "Add Maton API key in Calendar to sync";
          const cachedForSrc = existingCache.filter(
            (ev) => ev.sourceId === src.id
          );
          nextEvents.push(...cachedForSrc);
          continue;
        }
        if (forceRefresh || !src.lastSyncedAt) {
          src.lastSyncedAt = nowIso;
          didSync = true;
        }
        mockMatonEvents.forEach((item, idx) => {
          nextEvents.push({
            id: `calevt-${src.id}-${item.externalId}`,
            sourceId: src.id,
            sourceProvider: src.provider,
            sourceLabel: src.label,
            externalId: item.externalId,
            title: item.title,
            startsAt:
              item.dayGroup === "Today"
                ? `${todayDate}T18:0${idx}:00Z`
                : `${tomorrowDate}T09:0${idx}:00Z`,
            endsAt:
              item.dayGroup === "Today"
                ? `${todayDate}T18:4${idx}:00Z`
                : `${tomorrowDate}T09:4${idx}:00Z`,
            dayGroup: item.dayGroup,
            timeLabel: item.timeLabel,
            attendees: [],
            locationOrUrl: null,
            suggestedArea: "Meetings",
            suggestedSubArea: item.suggestedSubArea ?? "Work",
          });
        });
      } else if (src.provider === "google_calendar") {
        if (!googleCalendarTokenSecret) {
          missingKeyNotice = "Google Calendar token not set · showing cached schedule";
          continue;
        }
        if (forceRefresh || !src.lastSyncedAt) {
          src.lastSyncedAt = nowIso;
          didSync = true;
        }
        nextEvents.push({
          id: `calevt-${src.id}-gcal-sync`,
          sourceId: src.id,
          sourceProvider: src.provider,
          sourceLabel: src.label,
          externalId: "gcal-sync-1",
          title: "Google Meet · Architecture Sync",
          startsAt: `${todayDate}T15:00:00Z`,
          endsAt: `${todayDate}T15:45:00Z`,
          dayGroup: "Today",
          timeLabel: "15:00",
          attendees: ["Lea Weber <lea@example.com>", "Jonas Klein <jonas@example.com>"],
          locationOrUrl: "https://meet.google.com/abc-defg-hij",
          suggestedArea: "Meetings",
          suggestedSubArea: "Work",
        });
      } else if (src.provider === "outlook_calendar") {
        if (!outlookCalendarTokenSecret) {
          missingKeyNotice = "Outlook Calendar token not set · showing cached schedule";
          continue;
        }
        if (forceRefresh || !src.lastSyncedAt) {
          src.lastSyncedAt = nowIso;
          didSync = true;
        }
        nextEvents.push({
          id: `calevt-${src.id}-outlook-sync`,
          sourceId: src.id,
          sourceProvider: src.provider,
          sourceLabel: src.label,
          externalId: "outlook-sync-1",
          title: "Teams · Client Quarterly Review",
          startsAt: `${tomorrowDate}T11:00:00Z`,
          endsAt: `${tomorrowDate}T11:45:00Z`,
          dayGroup: "Tomorrow",
          timeLabel: "11:00",
          attendees: ["Dr. Hannah Berg <hannah@client.de>"],
          locationOrUrl: "https://teams.microsoft.com/l/meetup-join/example",
          suggestedArea: "Meetings",
          suggestedSubArea: "Work",
        });
      } else {
        if (forceRefresh || !src.lastSyncedAt) {
          src.lastSyncedAt = nowIso;
          didSync = true;
        }
        const imported = importedIcsBySourceId.get(src.id);
        if (imported) {
          nextEvents.push(...imported);
        } else {
          const feedItems = mockIcsFeeds.get(src.endpointOrPath) ?? [];
          feedItems.forEach((item, idx) => {
            nextEvents.push({
              id: `calevt-${src.id}-${item.externalId}`,
              sourceId: src.id,
              sourceProvider: src.provider,
              sourceLabel: src.label,
              externalId: item.externalId,
              title: item.title,
              startsAt:
                item.dayGroup === "Today"
                  ? `${todayDate}T19:0${idx}:00Z`
                  : `${tomorrowDate}T09:3${idx}:00Z`,
              endsAt:
                item.dayGroup === "Today"
                  ? `${todayDate}T19:3${idx}:00Z`
                  : `${tomorrowDate}T10:1${idx}:00Z`,
              dayGroup: item.dayGroup,
              timeLabel: item.timeLabel,
              attendees: [],
              locationOrUrl: null,
              suggestedArea: "Meetings",
              suggestedSubArea: item.suggestedSubArea ?? "Work",
            });
          });
        }
      }
    }

    nextEvents.sort((a, b) => a.startsAt.localeCompare(b.startsAt));
    calendarCacheByWorkspace.set(workspaceId, nextEvents);

    return {
      workspaceId,
      events: structuredClone(
        filterEventsForHorizon(nextEvents, horizonDays, upcomingOnly)
      ),
      sources: structuredClone(
        calendarSources.filter((s) => s.workspaceId === workspaceId)
      ),
      hasMatonApiKey: Boolean(matonApiKeySecret),
      hasGoogleCalendarToken: Boolean(googleCalendarTokenSecret),
      hasOutlookCalendarToken: Boolean(outlookCalendarTokenSecret),
      syncState: missingKeyNotice
        ? "offlineCached"
        : didSync
          ? "synced"
          : "cached",
      statusNotice: missingKeyNotice,
      lastSyncedAt:
        enabledSources
          .map((s) => s.lastSyncedAt)
          .filter((v): v is string => Boolean(v))
          .sort()
          .at(-1) ?? null,
    };
  }

  function buildMcpStatusInMemory(): McpConnectorStatus {
    const binaryPath = "/usr/local/bin/voice-harness";
    const launchArgs = ["--mcp"];
    const configSnippetJson = JSON.stringify(
      {
        mcpServers: {
          "voice-harness": {
            command: binaryPath,
            args: launchArgs,
          },
        },
      },
      null,
      2
    );
    return {
      serverName: "voice-harness",
      binaryPath,
      launchArgs,
      claudeConfigPath: "~/.config/Claude/claude_desktop_config.json",
      claudeConfigExists: mcpInstalled,
      isInstalled: mcpInstalled,
      configSnippetJson,
      tools: [
        {
          name: "list_workspaces",
          description: "List Voice Harness workspaces and capture counts",
        },
        {
          name: "list_captures",
          description: "List and sort captures in a workspace with optional filters",
        },
        {
          name: "get_capture_transcript",
          description:
            "Read capture metadata, speakers, transcript blocks, notes, polish outputs, and tasks",
        },
        {
          name: "search_archive",
          description:
            "Search transcripts, editor notes, tags, speakers, and polish outputs",
        },
        {
          name: "generate_summary_and_action_items",
          description:
            "Persist or generate non-destructive summary and timestamp-linked tasks without mutating Transcript",
        },
        {
          name: "list_upcoming_calendar",
          description: "List upcoming calendar events for a workspace",
        },
        {
          name: "get_project_tracking",
          description:
            "Read optional workspace outcomes, meeting progress, and project tracks",
        },
        {
          name: "get_project_brief",
          description:
            "Read a project's rolling brief, open commitments, and linked capture summaries (strictly excluding private notes).",
        },
        {
          name: "get_person_context",
          description:
            "Read a person's CRM summary, open commitments, and linked capture summaries (strictly excluding private notes).",
        },
        {
          name: "daily_digest",
          description:
            "Read the workspace daily scrub digest: due/overdue commitments, deferrals, recent recaps, pre-call briefs, and hub counts (strictly excluding private notes).",
        },
      ],
      resources: [
        "voice-harness://workspaces/{id}/captures",
        "voice-harness://captures/{id}/transcript",
      ],
    };
  }

  function analyzeCaptureTranscriptInMemory(
    captureId: string,
    useLlm = false
  ): WorkspaceTrackingSnapshot {
    const cap = captures.find((c) => c.id === captureId);
    if (!cap) {
      throw new Error(`Capture '${captureId}' not found`);
    }
    const settings = getTrackingSettingsInMemory(cap.workspaceId);
    if (!settings.enabled) {
      throw new Error(
        "Optional transcript analysis is disabled for this Workspace. Enable it in Tracking settings first."
      );
    }

    const analyzedAt = new Date().toISOString();
    if (cap.blocks.length === 0) {
      const emptyInsight: CaptureAnalysisInsight = {
        captureId: cap.id,
        workspaceId: cap.workspaceId,
        outcomes: [],
        progress: {
          status: "not_started",
          progressPercent: 0,
          summary: "",
        },
        linkedTrackNames: [],
        analyzedWith: useLlm ? "byok_llm" : "local_heuristic",
        analyzedAt,
      };
      captureInsightsByCaptureId.set(cap.id, emptyInsight);
      return {
        settings,
        activeCaptureInsight: emptyInsight,
        projectTracks: projectTracksByWorkspace.get(cap.workspaceId) ?? [],
      };
    }

    const outcomes: CaptureOutcomeItem[] = [];
    if (settings.trackOutcomes) {
      for (const blk of cap.blocks) {
        const text = blk.text.trim();
        if (!text) continue;
        const lower = text.toLowerCase();
        const kind =
          lower.includes("block") || lower.includes("issue") || lower.includes("risk")
            ? "blocker"
            : lower.includes("lock") ||
                lower.includes("decid") ||
                lower.includes("agreed") ||
                lower.includes("bypass") ||
                lower.includes("avoid")
              ? "decision"
              : "outcome";
        outcomes.push({
          id: nextId("out"),
          kind,
          summary: text.length > 140 ? `${text.slice(0, 137)}...` : text,
          sourceMs: blk.startMs,
        });
      }
    }

    let progress: MeetingProgressSummary = {
      status: "in_progress",
      progressPercent: 0,
      summary: "",
    };
    if (settings.trackMeetingProgress) {
      const totalTasks = cap.tasks.length;
      const doneTasks = cap.tasks.filter((t) => t.done).length;
      const hasBlocker = outcomes.some((o) => o.kind === "blocker");
      const pct =
        totalTasks > 0
          ? Math.round((doneTasks / totalTasks) * 100)
          : outcomes.length > 0
            ? 65
            : 25;
      const status = hasBlocker
        ? "blocked"
        : totalTasks > 0 && doneTasks === totalTasks
          ? "completed"
          : outcomes.length > 0
            ? "on_track"
            : "in_progress";
      progress = {
        status,
        progressPercent: pct,
        summary: `${outcomes.length} captured point(s) · ${doneTasks}/${totalTasks} tasks complete.`,
      };
    }

    const linkedTrackNames: string[] = [];
    if (settings.trackProjectTracks) {
      const trackName =
        (cap.folder && cap.folder.trim()) ||
        cap.title.split(":")[0].trim() ||
        "General";
      linkedTrackNames.push(trackName);
      const trackStatus =
        progress.status === "blocked"
          ? "blocked"
          : progress.status === "completed"
            ? "completed"
            : "active";
      upsertProjectTrackInMemory(
        cap.workspaceId,
        trackName,
        trackStatus,
        progress.progressPercent,
        outcomes[0]?.summary ?? progress.summary,
        cap.id,
        cap.title
      );
    }

    const hasActiveLlm =
      useLlm &&
      Boolean(activePolishProviderId) &&
      llmProviders.some(
        (p) =>
          p.id === activePolishProviderId &&
          (!p.requiresApiKey || llmApiKeys.has(p.id))
      );

    const insight: CaptureAnalysisInsight = {
      captureId: cap.id,
      workspaceId: cap.workspaceId,
      outcomes,
      progress,
      linkedTrackNames,
      analyzedWith: hasActiveLlm ? activePolishProviderId! : "local_heuristic",
      analyzedAt,
    };
    captureInsightsByCaptureId.set(cap.id, insight);

    return {
      settings,
      activeCaptureInsight: insight,
      projectTracks: projectTracksByWorkspace.get(cap.workspaceId) ?? [],
    };
  }

  function getTrackingSettingsInMemory(workspaceId: string): TrackingSettings {
    const existing = trackingSettingsByWorkspace.get(workspaceId);
    if (existing) return existing;
    const defaults: TrackingSettings = {
      workspaceId,
      enabled: false,
      autoAnalyzeOnTranscribe: false,
      trackOutcomes: true,
      trackMeetingProgress: true,
      trackProjectTracks: true,
    };
    trackingSettingsByWorkspace.set(workspaceId, defaults);
    return defaults;
  }

  function upsertProjectTrackInMemory(
    workspaceId: string,
    name: string,
    status: string,
    progressPercent: number,
    latestOutcome: string,
    lastCaptureId: string | null,
    lastCaptureTitle: string | null
  ): ProjectTrackSummary {
    const trimmedName = name.trim();
    if (!trimmedName) {
      throw new Error("Project track name cannot be empty");
    }
    const allowedStatuses = new Set([
      "active",
      "at_risk",
      "blocked",
      "completed",
      "paused",
    ]);
    const safeStatus = allowedStatuses.has(status) ? status : "active";
    const safePct = Math.min(100, Math.max(0, Math.round(progressPercent)));
    const list = projectTracksByWorkspace.get(workspaceId) ?? [];
    const existing = list.find(
      (t) => t.name.toLowerCase() === trimmedName.toLowerCase()
    );
    const updatedAt = new Date().toISOString();
    if (existing) {
      existing.name = trimmedName;
      existing.status = safeStatus;
      existing.progressPercent = safePct;
      existing.latestOutcome = latestOutcome;
      if (lastCaptureId !== null) existing.lastCaptureId = lastCaptureId;
      if (lastCaptureTitle !== null) existing.lastCaptureTitle = lastCaptureTitle;
      existing.updatedAt = updatedAt;
      return existing;
    }
    const created: ProjectTrackSummary = {
      id: nextId("trk"),
      workspaceId,
      name: trimmedName,
      status: safeStatus,
      progressPercent: safePct,
      latestOutcome,
      lastCaptureId,
      lastCaptureTitle,
      updatedAt,
    };
    list.unshift(created);
    projectTracksByWorkspace.set(workspaceId, list);
    return created;
  }

  function stripOuterPunctInMemory(tok: string): string {
    const trimmed = tok.replace(/^[^a-zA-Z0-9]+|[^a-zA-Z0-9]+$/g, "");
    const withoutPossessive = trimmed.replace(/(?:'s|’s)$/i, "");
    return withoutPossessive.length >= 2 ? withoutPossessive : trimmed;
  }

  function phoneticSkeletonInMemory(word: string): string {
    const lower = word.toLowerCase().replace(/[^a-z0-9]/g, "");
    if (!lower) return "";
    return lower
      .replace(/ph/g, "f")
      .replace(/ch|sh/g, "x")
      .replace(/y/g, "i")
      .replace(/[cq]/g, "k")
      .replace(/z/g, "s")
      .replace(/(.)\1+/g, "$1");
  }

  function levenshteinInMemory(a: string, b: string): number {
    const m = a.length;
    const n = b.length;
    if (m === 0) return n;
    if (n === 0) return m;
    let prev = Array.from({ length: n + 1 }, (_, j) => j);
    let curr = new Array<number>(n + 1).fill(0);
    for (let i = 1; i <= m; i += 1) {
      curr[0] = i;
      for (let j = 1; j <= n; j += 1) {
        const cost = a[i - 1] === b[j - 1] ? 0 : 1;
        curr[j] = Math.min(prev[j] + 1, curr[j - 1] + 1, prev[j - 1] + cost);
      }
      [prev, curr] = [curr, prev];
    }
    return prev[n];
  }

  function isCommonProseWordInMemory(lower: string): boolean {
    const COMMON = new Set([
      "a", "an", "and", "are", "as", "at", "audio", "archive", "bar", "be", "block", "blocks",
      "by", "capture", "captures", "companion", "completely", "decisions", "desktop", "editor",
      "everything", "fast", "first", "for", "from", "hello", "historical", "how", "in", "into",
      "is", "it", "journal", "kernel", "let", "lock", "long", "media", "meeting", "meetings",
      "memory", "needle", "note", "notes", "of", "on", "open", "or", "output", "outputs",
      "polish", "recorded", "recording", "rendered", "rewritten", "second", "sentence",
      "sentences", "session", "spoken", "status", "stay", "stays", "summary", "tested",
      "testing", "that", "the", "then", "this", "time", "to", "today", "tools", "transcript",
      "two", "uh", "um", "under", "untouched", "us", "voice", "was", "we", "widgets", "with",
      "work", "workspace", "yesterday", "you",
    ]);
    return COMMON.has(lower);
  }

  function isNearMissInMemory(wrong: string, canonical: string): boolean {
    const w = wrong.toLowerCase().replace(/[^a-z0-9]/g, "");
    const c = canonical.toLowerCase().replace(/[^a-z0-9]/g, "");
    if (!w || !c) return false;
    if (w === c) return true;
    if (w.length >= 4 && c.startsWith(w)) return true;
    if (
      w.length >= 4 &&
      phoneticSkeletonInMemory(w) === phoneticSkeletonInMemory(c)
    ) {
      return true;
    }
    const dist = levenshteinInMemory(w, c);
    const maxLen = Math.max(w.length, c.length);
    return w[0] === c[0] && ((maxLen >= 4 && dist <= 1) || (maxLen >= 6 && dist <= 2));
  }

  function extractContextSentenceInMemory(fullText: string, needle: string): string {
    const lowerNeedle = needle.toLowerCase();
    const parts = fullText.split(/(?<=[.!?])\s+|\n+/);
    for (const seg of parts) {
      if (seg.toLowerCase().includes(lowerNeedle)) {
        return seg.trim();
      }
    }
    return fullText.trim().slice(0, 220);
  }

  function enqueuePendingCardInMemory(
    workspaceId: string,
    wrongVariant: string,
    canonicalTerm: string,
    confidence: number,
    cap: CaptureDetail,
    blk: TranscriptBlock,
    startMs: number,
    endMs: number,
    contextSentence: string,
    extraCandidates: string[] = []
  ): string | null {
    const w = wrongVariant.trim();
    const c = canonicalTerm.trim();
    if (!w || !c || w === c) return null;
    const alreadyExists = harnessVocabEntries.some(
      (e) =>
        e.workspaceId === workspaceId &&
        e.wrongVariant.trim().toLowerCase() === w.toLowerCase()
    );
    if (alreadyExists) return null;

    const candidates: string[] = [c];
    for (const extra of extraCandidates) {
      const t = extra.trim();
      if (t && t !== w && !candidates.includes(t)) {
        candidates.push(t);
      }
    }
    if (!w.includes(" ")) {
      const titleCased = w[0].toUpperCase() + w.slice(1).toLowerCase();
      if (titleCased !== w && !candidates.includes(titleCased)) {
        candidates.push(titleCased);
      }
    }

    const cardId = nextId("voc");
    harnessVocabEntries.unshift({
      id: cardId,
      workspaceId,
      wrongVariant: w,
      canonicalTerm: c,
      confidence,
      status: "pending_card",
      captureId: cap.id,
      captureTitle: cap.title,
      blockId: blk.id,
      startMs,
      endMs,
      contextSentence,
      candidates: candidates.slice(0, 4),
      createdAt: "2026-12-15T17:05:00Z",
    });
    return cardId;
  }

  function detectBlockEditCorrectionsInMemory(
    cap: CaptureDetail,
    blk: TranscriptBlock,
    prevText: string,
    prevWords: WordAnchor[],
    newText: string
  ): string[] {
    const prevRaw = prevText.trim().split(/\s+/).filter(Boolean);
    const nextRaw = newText.trim().split(/\s+/).filter(Boolean);
    if (prevRaw.length === 0 || nextRaw.length === 0) return [];

    const prevClean = prevRaw.map(stripOuterPunctInMemory);
    const nextClean = nextRaw.map(stripOuterPunctInMemory);
    if (
      prevClean.length === nextClean.length &&
      prevClean.every((t, i) => t === nextClean[i])
    ) {
      return [];
    }

    let prefix = 0;
    while (
      prefix < prevClean.length &&
      prefix < nextClean.length &&
      prevClean[prefix] === nextClean[prefix]
    ) {
      prefix += 1;
    }
    let oldEnd = prevClean.length;
    let newEnd = nextClean.length;
    while (
      oldEnd > prefix &&
      newEnd > prefix &&
      prevClean[oldEnd - 1] === nextClean[newEnd - 1]
    ) {
      oldEnd -= 1;
      newEnd -= 1;
    }

    const midOld = prevClean.slice(prefix, oldEnd);
    const midNew = nextClean.slice(prefix, newEnd);
    if (
      midOld.length === 0 ||
      midNew.length === 0 ||
      midOld.length > 60 ||
      midNew.length > 60
    ) {
      return [];
    }

    const m = midOld.length;
    const n = midNew.length;
    const dp: number[][] = Array.from({ length: m + 1 }, () =>
      new Array<number>(n + 1).fill(0)
    );
    for (let i = m - 1; i >= 0; i -= 1) {
      for (let j = n - 1; j >= 0; j -= 1) {
        if (midOld[i] === midNew[j]) {
          dp[i][j] = 1 + dp[i + 1][j + 1];
        } else {
          dp[i][j] = Math.max(dp[i + 1][j], dp[i][j + 1]);
        }
      }
    }

    const totalMatched = prefix + (prevClean.length - oldEnd) + dp[0][0];
    const maxLen = Math.max(prevClean.length, nextClean.length);
    if (maxLen >= 5 && totalMatched * 2 < maxLen) {
      return [];
    }

    const matches: Array<[number, number]> = [];
    let i = 0;
    let j = 0;
    while (i < m && j < n) {
      if (midOld[i] === midNew[j]) {
        matches.push([prefix + i, prefix + j]);
        i += 1;
        j += 1;
      } else if (dp[i + 1][j] >= dp[i][j + 1]) {
        i += 1;
      } else {
        j += 1;
      }
    }
    matches.push([oldEnd, newEnd]);

    const createdIds: string[] = [];
    let prevO = prefix;
    let prevN = prefix;
    for (const [mo, mn] of matches) {
      if (mo > prevO && mn > prevN) {
        const oLen = mo - prevO;
        const nLen = mn - prevN;
        if (oLen >= 1 && oLen <= 2 && nLen >= 1 && nLen <= 3) {
          const wrongVariant = prevClean.slice(prevO, mo).join(" ");
          const canonicalTerm = nextClean.slice(prevN, mn).join(" ");
          const hasUpper = /[A-Z]/.test(canonicalTerm);
          const hasInternalUpper = /[A-Z]/.test(canonicalTerm.slice(1));
          const wLower = wrongVariant.toLowerCase();
          const cLower = canonicalTerm.toLowerCase();
          const atStart =
            prevO === 0 || /[.!?]$/.test(prevRaw[prevO - 1] ?? "");

          const isTrivialCommon =
            !hasInternalUpper &&
            !wrongVariant.includes(" ") &&
            !canonicalTerm.includes(" ") &&
            isCommonProseWordInMemory(cLower) &&
            (atStart || wLower === cLower || isCommonProseWordInMemory(wLower));

          if (
            !isTrivialCommon &&
            wrongVariant.length >= 2 &&
            canonicalTerm.length >= 2 &&
            ((hasUpper &&
              (isNearMissInMemory(wrongVariant, canonicalTerm) ||
                !isCommonProseWordInMemory(wLower))) ||
              (!isCommonProseWordInMemory(wLower) &&
                !isCommonProseWordInMemory(cLower) &&
                isNearMissInMemory(wrongVariant, canonicalTerm)))
          ) {
            const wStart =
              prevWords[prevO]?.startMs ?? blk.startMs;
            const wEnd =
              prevWords[Math.min(prevWords.length - 1, mo - 1)]?.endMs ??
              blk.endMs;
            const upperBound = Math.max(cap.durationMs, blk.endMs);
            const snipStart = Math.max(0, wStart - 1500);
            const snipEnd = Math.max(
              snipStart + 500,
              Math.min(upperBound, wEnd + 1500)
            );
            const sentence = extractContextSentenceInMemory(
              prevText,
              wrongVariant
            );
            const createdId = enqueuePendingCardInMemory(
              cap.workspaceId,
              wrongVariant,
              canonicalTerm,
              0.9,
              cap,
              blk,
              snipStart,
              snipEnd,
              sentence
            );
            if (createdId) {
              createdIds.push(createdId);
            }
          }
        }
      }
      prevO = mo + 1;
      prevN = mn + 1;
    }
    return createdIds;
  }

  function detectPostPolishDiscrepanciesInMemory(
    cap: CaptureDetail,
    summary: string,
    contentMd: string
  ): void {
    const combined = `${summary}\n${contentMd}`;
    const canonicalPool = new Set<string>();
    for (const rawTok of combined.split(/\s+/)) {
      const cleaned = stripOuterPunctInMemory(rawTok);
      if (cleaned.length < 4) continue;
      const hasInternalUpper = /[A-Z]/.test(cleaned.slice(1));
      const startsUpper = /^[A-Z]/.test(cleaned);
      if (
        hasInternalUpper ||
        (startsUpper && !isCommonProseWordInMemory(cleaned.toLowerCase()))
      ) {
        canonicalPool.add(cleaned);
      }
    }
    if (canonicalPool.size === 0) return;

    for (const blk of cap.blocks) {
      const words =
        blk.words && blk.words.length > 0
          ? blk.words
          : interpolateWordAnchors(blk.text, blk.startMs, blk.endMs);
      const tokens = blk.text
        .trim()
        .split(/\s+/)
        .filter(Boolean)
        .map(stripOuterPunctInMemory);
      tokens.forEach((tok, idx) => {
        if (tok.length < 4 || isCommonProseWordInMemory(tok.toLowerCase())) {
          return;
        }
        for (const canon of canonicalPool) {
          if (tok === canon) continue;
          if (
            tok.toLowerCase() === canon.toLowerCase() ||
            phoneticSkeletonInMemory(tok) === phoneticSkeletonInMemory(canon)
          ) {
            const wStart = words[idx]?.startMs ?? blk.startMs;
            const wEnd = words[idx]?.endMs ?? blk.endMs;
            const snipStart = Math.max(0, wStart - 1500);
            const snipEnd = Math.min(
              Math.max(cap.durationMs, blk.endMs),
              wEnd + 1500
            );
            enqueuePendingCardInMemory(
              cap.workspaceId,
              tok,
              canon,
              0.86,
              cap,
              blk,
              snipStart,
              Math.max(snipStart + 500, snipEnd),
              extractContextSentenceInMemory(blk.text, tok)
            );
            break;
          }
        }
      });
    }
  }

  function replacePhraseWithBoundariesInMemory(
    text: string,
    wrongVariant: string,
    canonicalTerm: string
  ): { nextText: string; count: number } | null {
    const patTokens = wrongVariant
      .trim()
      .split(/\s+/)
      .map(stripOuterPunctInMemory)
      .filter(Boolean);
    const canon = canonicalTerm.trim();
    if (patTokens.length === 0 || !canon) return null;

    const escaped = patTokens
      .map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
      .join("\\s+");
    const re = new RegExp(`(^|[^a-zA-Z0-9])(${escaped})(?=$|[^a-zA-Z0-9])`, "gi");
    let count = 0;
    const nextText = text.replace(re, (full, lead: string, matched: string) => {
      if (matched === canon) return full;
      count += 1;
      return `${lead}${canon}`;
    });
    return count > 0 ? { nextText, count } : null;
  }

  function selfHealWorkspaceInMemory(
    workspaceId: string,
    vocabId: string | null,
    wrongVariant: string,
    canonicalTerm: string
  ): SelfHealReport {
    const healedCaptureIds: string[] = [];
    const healedBlockIds: string[] = [];
    let totalReplacements = 0;

    for (const cap of captures) {
      if (cap.workspaceId !== workspaceId) continue;
      let capTouched = false;
      for (const blk of cap.blocks) {
        const res = replacePhraseWithBoundariesInMemory(
          blk.text,
          wrongVariant,
          canonicalTerm
        );
        if (!res) continue;
        const prevText = blk.text;
        const prevWordsJson = JSON.stringify(
          blk.words ?? interpolateWordAnchors(prevText, blk.startMs, blk.endMs)
        );
        blk.text = res.nextText;
        blk.words = interpolateWordAnchors(blk.text, blk.startMs, blk.endMs);
        const record: TranscriptHealRecord = {
          healId: nextId("heal"),
          vocabId,
          wrongVariant,
          canonicalTerm,
          previousText: prevText,
          previousWordsJson: prevWordsJson,
          healedAt: "2026-12-15T17:10:00Z",
          occurrences: res.count,
        };
        blk.healedHistory = [...(blk.healedHistory ?? []), record];
        healedBlockIds.push(blk.id);
        totalReplacements += res.count;
        capTouched = true;
      }
      if (capTouched) {
        healedCaptureIds.push(cap.id);
      }
    }

    return {
      workspaceId,
      vocabId,
      wrongVariant,
      canonicalTerm,
      healedCaptureIds,
      healedBlockIds,
      totalReplacements,
    };
  }

  function estimateTokensInMemory(text: string): number {
    const trimmed = text.trim();
    if (!trimmed) return 0;
    const charEst = Math.ceil(Array.from(trimmed).length / 4);
    const wordEst = trimmed
      .split(/\s+/)
      .reduce((acc, w) => acc + Math.max(1, Math.ceil(Array.from(w).length / 4)), 0);
    return Math.max(charEst, wordEst);
  }

  function truncateToTokenBudgetInMemory(
    text: string,
    maxTokens: number
  ): { text: string; truncated: boolean } {
    const trimmed = text.trim();
    if (maxTokens <= 0 || !trimmed) {
      return { text: "", truncated: Boolean(trimmed) };
    }
    const maxChars = maxTokens * 4;
    if (
      estimateTokensInMemory(trimmed) <= maxTokens &&
      Array.from(trimmed).length <= maxChars
    ) {
      return { text: trimmed, truncated: false };
    }
    const lines = trimmed.split("\n");
    let acc = "";
    for (let i = 0; i < lines.length; i += 1) {
      const cand = i === 0 && !acc ? lines[i] : `${acc}\n${lines[i]}`;
      if (
        estimateTokensInMemory(cand) <= maxTokens &&
        Array.from(cand).length <= maxChars
      ) {
        acc = cand;
      } else {
        if (!acc) {
          acc = lines[i].slice(0, maxChars);
        }
        return { text: acc, truncated: true };
      }
    }
    return { text: acc, truncated: true };
  }

  function assembleWorkspaceContextInMemory(
    workspaceId: string
  ): AssembledWorkspaceContext {
    const wsSources = workspaceContextSources.filter(
      (s) => s.workspaceId === workspaceId
    );
    const previews: ContextSourcePreview[] = [];
    const blocks: string[] = [];
    let runningTokens = 0;
    let wasTruncated = false;

    for (const src of wsSources) {
      if (!src.enabled) {
        previews.push({
          source: structuredClone(src),
          reachable: true,
          statusNote: "Disabled",
          gitBranch: null,
          recentCommits: [],
          indexedFiles: [],
          estimatedTokens: 0,
          wasTruncated: false,
          excerpt: "",
        });
        continue;
      }

      const remaining = Math.max(
        0,
        MAX_WORKSPACE_CONTEXT_TOKENS - runningTokens - 4
      );
      const budget = Math.min(src.tokenBudget, remaining);

      if (src.sourceKind === "note") {
        const raw = `### Durable Note: ${src.label}\n${src.pathOrContent}`;
        const tr = truncateToTokenBudgetInMemory(raw, budget);
        const est = estimateTokensInMemory(tr.text);
        if (tr.truncated) wasTruncated = true;
        if (tr.text) {
          runningTokens += est;
          blocks.push(tr.text);
        }
        previews.push({
          source: structuredClone(src),
          reachable: true,
          statusNote: null,
          gitBranch: null,
          recentCommits: [],
          indexedFiles: [],
          estimatedTokens: est,
          wasTruncated: tr.truncated,
          excerpt: tr.text.slice(0, 220),
        });
        continue;
      }

      const fixture = mockRepoFixtures.get(src.pathOrContent);
      const reachable = fixture?.reachable ?? true;
      if (!reachable) {
        previews.push({
          source: structuredClone(src),
          reachable: false,
          statusNote: "Path not found on disk",
          gitBranch: null,
          recentCommits: [],
          indexedFiles: [],
          estimatedTokens: 0,
          wasTruncated: false,
          excerpt: "",
        });
        continue;
      }

      const gitBranch =
        fixture?.branch !== undefined
          ? fixture.branch
          : src.sourceKind === "git_repo"
            ? "main"
            : null;
      const recentCommits =
        fixture?.commits ??
        (src.sourceKind === "git_repo"
          ? [`1f2e3d4 update ${src.label} domain glossary and docs`]
          : []);
      const glossaryMd =
        fixture?.glossaryMd !== undefined
          ? fixture.glossaryMd
          : `**${src.label}**: Linked Workspace context repository.`;
      const readmeMd =
        fixture?.readmeMd !== undefined
          ? fixture.readmeMd
          : `# ${src.label}\nLocal-first Linux systems repository.`;

      const indexedFiles: string[] = [];
      const parts: string[] = [`### Project: ${src.label} (${src.sourceKind})`];
      if (gitBranch) parts.push(`Branch: ${gitBranch}`);
      if (recentCommits.length > 0) {
        parts.push(
          `Recent commits:\n${recentCommits.map((c) => `- ${c}`).join("\n")}`
        );
      }
      if (glossaryMd) {
        indexedFiles.push("GLOSSARY.md");
        parts.push(`GLOSSARY.md:\n${glossaryMd}`);
      }
      if (readmeMd) {
        indexedFiles.push("README.md");
        parts.push(`README.md:\n${readmeMd}`);
      }

      const fullRaw = parts.join("\n");
      const tr = truncateToTokenBudgetInMemory(fullRaw, budget);
      const est = estimateTokensInMemory(tr.text);
      if (tr.truncated) wasTruncated = true;
      if (tr.text) {
        runningTokens += est;
        blocks.push(tr.text);
      }

      previews.push({
        source: structuredClone(src),
        reachable: true,
        statusNote: null,
        gitBranch,
        recentCommits,
        indexedFiles,
        estimatedTokens: est,
        wasTruncated: tr.truncated,
        excerpt: tr.text.slice(0, 220),
      });
    }

    const joined = blocks.join("\n\n");
    const finalBounded = truncateToTokenBudgetInMemory(
      joined,
      MAX_WORKSPACE_CONTEXT_TOKENS
    );
    if (finalBounded.truncated) wasTruncated = true;

    return {
      workspaceId,
      maxTokenBudget: MAX_WORKSPACE_CONTEXT_TOKENS,
      totalEstimatedTokens: estimateTokensInMemory(finalBounded.text),
      wasTruncated,
      assembledText: finalBounded.text,
      sources: previews,
    };
  }

  function buildInMemoryTelemetry(
    workspaceId: string,
    activeModelOverride: string | null
  ): TelemetrySnapshot {
    const totalPolishTokens = captures
      .filter((c) => c.workspaceId === workspaceId)
      .flatMap((c) => c.polishOutputs)
      .reduce((acc, p) => acc + p.tokensUsed, 0);
    const vocabTermCount = harnessVocabEntries.filter(
      (e) => e.workspaceId === workspaceId && e.status === "active"
    ).length;
    const pendingMemoryCards = harnessVocabEntries.filter(
      (e) => e.workspaceId === workspaceId && e.status === "pending_card"
    ).length;
    const contextSourceCount = workspaceContextSources.filter(
      (s) => s.workspaceId === workspaceId && s.enabled
    ).length;
    return {
      activeModel:
        activeModelOverride ??
        lastTranscriptionTelemetry?.activeModel ??
        "cohere-transcribe-2.0 · Q8_0 (CPU)",
      cpuRtfLabel:
        lastTranscriptionTelemetry?.cpuRtfLabel ?? "CPU 38x RTF · 612 MiB",
      sessionPolishTokens: totalPolishTokens,
      vocabTermCount,
      contextSourceCount,
      pendingMemoryCards,
    };
  }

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

function defaultTranscriptionSelection(): TranscriptionTargetSelection {
  return {
    backendMode: "local_gguf",
    localModelId: "parakeet-ultra-Q8_0",
    computeTarget: "cpu_only",
    cloudProvider: "groq_whisper",
    cloudModel: "whisper-large-v3-turbo",
    languageHint: null,
  };
}

function cloudProviderDisplayLabel(provider: CloudSttProvider): string {
  if (provider === "groq_whisper") return "Groq Whisper";
  if (provider === "openai_audio") return "OpenAI Audio";
  return "Deepgram";
}

function cloudProviderSecretName(provider: CloudSttProvider): string {
  if (provider === "groq_whisper") return "GROQ_API_KEY";
  if (provider === "openai_audio") return "OPENAI_API_KEY";
  return "DEEPGRAM_API_KEY";
}

function cloudProviderDefaultModel(provider: CloudSttProvider): string {
  if (provider === "groq_whisper") return "whisper-large-v3-turbo";
  if (provider === "openai_audio") return "whisper-1";
  return "nova-3";
}

function buildDefaultInMemorySpeechModels(): DiscoveredSpeechModel[] {
  return [
    {
      id: "silero-vad-v6.2",
      displayName: "Silero VAD v6.2",
      role: "vad",
      quantization: "F32",
      filename: "silero-vad-v6.2-F32.gguf",
      sizeMib: 1.2,
      license: "MIT",
      supportsWordTimestamps: false,
      hfRepo: "handy-computer/silero-vad-v6.2-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/main/silero-vad-v6.2-F32.gguf",
      expectedSha256: null,
      availability: "bundled",
      availabilityLabel: "Ready · Bundled",
      localPath: "~/.local/share/voice-harness/models/silero-vad-v6.2.gguf",
      ggufVersion: 3,
    },
    {
      id: "parakeet-ultra-Q8_0",
      displayName: "Parakeet Ultra",
      role: "asr",
      quantization: "Q8_0",
      filename: "parakeet-ultra-Q8_0.gguf",
      sizeMib: 706.1,
      license: "CC-BY-4.0",
      supportsWordTimestamps: true,
      hfRepo: "handy-computer/parakeet-ultra-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/main/parakeet-ultra-Q8_0.gguf",
      expectedSha256: null,
      availability: "ready_shared_handy",
      availabilityLabel: "Ready · Shared cache",
      localPath:
        "~/.local/share/com.pais.handy/models/parakeet-ultra-Q8_0.gguf",
      ggufVersion: 3,
    },
    {
      id: "cohere-transcribe-2.0-nano",
      displayName: "Cohere Transcribe 2.0 Nano",
      role: "asr",
      quantization: "Q8_0",
      filename: "cohere-transcribe-2.0-nano-Q8_0.gguf",
      sizeMib: 503.3,
      license: "Apache-2.0",
      supportsWordTimestamps: true,
      hfRepo: "handy-computer/cohere-transcribe-2.0-nano-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf",
      expectedSha256: null,
      availability: "ready_shared_hf",
      availabilityLabel: "Ready · Shared cache",
      localPath:
        "~/.cache/huggingface/hub/models--handy-computer--cohere-transcribe-2.0-nano-gguf/snapshots/main/cohere-transcribe-2.0-nano-Q8_0.gguf",
      ggufVersion: 3,
    },
    {
      id: "cohere-transcribe-2.0",
      displayName: "Cohere Transcribe 2.0",
      role: "asr",
      quantization: "Q8_0",
      filename: "cohere-transcribe-2.0-Q8_0.gguf",
      sizeMib: 2243.4,
      license: "Apache-2.0",
      supportsWordTimestamps: true,
      hfRepo: "handy-computer/cohere-transcribe-2.0-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q8_0.gguf",
      expectedSha256: null,
      availability: "downloadable",
      availabilityLabel: "Download",
      localPath: null,
      ggufVersion: null,
    },
    {
      id: "Nemotron-3-Diarization",
      displayName: "Nemotron 3 Diarization",
      role: "diarize",
      quantization: "Q8_0",
      filename: "Nemotron-3-Diarization-Q8_0.gguf",
      sizeMib: 104.0,
      license: "OpenMDW-1.1",
      supportsWordTimestamps: false,
      hfRepo: "handy-computer/Nemotron-3-Diarization-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf/resolve/main/Nemotron-3-Diarization-Q8_0.gguf",
      expectedSha256: null,
      availability: "downloadable",
      availabilityLabel: "Download",
      localPath: null,
      ggufVersion: null,
    },
    {
      id: "whisper-large-v3-turbo",
      displayName: "Whisper Large v3 Turbo",
      role: "asr",
      quantization: "Q8_0",
      filename: "whisper-large-v3-turbo-Q8_0.gguf",
      sizeMib: 845.3,
      license: "MIT",
      supportsWordTimestamps: false,
      hfRepo: "handy-computer/whisper-large-v3-turbo-gguf",
      hfRevision: "main",
      downloadUrl:
        "https://huggingface.co/handy-computer/whisper-large-v3-turbo-gguf/resolve/main/whisper-large-v3-turbo-Q8_0.gguf",
      expectedSha256: null,
      availability: "downloadable",
      availabilityLabel: "Download",
      localPath: null,
      ggufVersion: null,
    },
  ];
}

function gradeInMemoryHardware(
  profile: HardwareProfile
): HardwareTierRecommendation {
  const hasVector = profile.hasAvx2 || profile.hasAvx512;
  if (profile.availableRamMib < 8_192 || !hasVector) {
    return {
      tier: "Class A",
      headline: "Class A · Cloud STT or compact Nano Q8_0",
      rationale: `${profile.availableRamMib} MiB free RAM · Cloud STT or cohere-transcribe-2.0-nano Q8_0 (503 MiB) recommended`,
      prefersCloudStt: true,
      recommendedAsrModelId: "cohere-transcribe-2.0-nano",
      alternativeAsrModelIds: [],
      recommendedDiarizerModelId: null,
      recommendedCloudProviders: ["groq_whisper", "openai_audio", "deepgram"],
      profile: structuredClone(profile),
    };
  }
  if (
    profile.availableRamMib >= 16_384 &&
    (profile.hasAvx512 || profile.hasVulkan)
  ) {
    return {
      tier: "Class C",
      headline: "Class C · High-headroom CPU/RAM & 2B offline Q8_0",
      rationale: `${profile.availableRamMib} MiB free RAM · parakeet-ultra-Q8_0 + cohere-transcribe-2.0 (2,243 MiB) + Nemotron-3-Diarization`,
      prefersCloudStt: false,
      recommendedAsrModelId: "parakeet-ultra-Q8_0",
      alternativeAsrModelIds: [
        "cohere-transcribe-2.0",
        "cohere-transcribe-2.0-nano",
      ],
      recommendedDiarizerModelId: "Nemotron-3-Diarization",
      recommendedCloudProviders: ["groq_whisper", "openai_audio", "deepgram"],
      profile: structuredClone(profile),
    };
  }
  return {
    tier: "Class B",
    headline: "Class B · Balanced AVX2 CPU/RAM local Q8_0",
    rationale: `${profile.availableRamMib} MiB free RAM with AVX2 · parakeet-ultra-Q8_0 (706 MiB) + Nemotron-3-Diarization (104 MiB)`,
    prefersCloudStt: false,
    recommendedAsrModelId: "parakeet-ultra-Q8_0",
    alternativeAsrModelIds: ["cohere-transcribe-2.0-nano"],
    recommendedDiarizerModelId: "Nemotron-3-Diarization",
    recommendedCloudProviders: ["groq_whisper", "openai_audio", "deepgram"],
    profile: structuredClone(profile),
  };
}

export const defaultInMemoryIpc = createInMemoryIpcClient();

export const vhIpc: VhIpcClient = isTauriRuntime()
  ? createTauriIpcClient()
  : defaultInMemoryIpc;

