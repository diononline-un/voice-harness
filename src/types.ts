export type CaptureKind = "Capture-Single" | "Capture-Meeting";

export type Area =
  | "Unsorted"
  | "Meetings"
  | "Recordings"
  | "Conversations"
  | "Journal";

export type PrimaryBucket = "All" | Area;

export type MeetingsSubArea = "Work" | "Professional" | "Private";

export type MediaType = "audio" | "video";

export type MediaStorageKind = "managed" | "linked" | "removed";

export type ThemeKey =
  | "carbon"
  | "smoke-glass"
  | "white-glass"
  | "midnight"
  | "paper";

export type AccentKey = "copper" | "teal" | "cobalt";

export type DateGroup = "Today" | "Yesterday" | "This Week" | "Older";

export type CompanionEngineState =
  | "idle"
  | "recording"
  | "transcribing"
  | "polishing";

export interface WorkspaceSummary {
  id: string;
  name: string;
  captureCount: number;
  unsortedCount: number;
  createdAt: string;
}

export interface SuggestedDestination {
  area: Area;
  subArea: string | null;
  rule: string;
}

export interface CaptureSummary {
  id: string;
  workspaceId: string;
  title: string;
  captureKind: CaptureKind;
  area: Area;
  subArea: string | null;
  folder: string | null;
  pinned: boolean;
  mediaType: MediaType;
  mediaStorageKind: MediaStorageKind;
  durationMs: number;
  tags: string[];
  speakerNames?: string[];
  recordedAt: string;
  dateGroup: DateGroup;
}

export interface SpeakerSummary {
  id: string;
  slotId: string;
  name: string;
  isSelf: boolean;
  colorVar: string;
  talkMs: number;
  sharePct: number;
}

export interface TimelineSegment {
  speakerId: string;
  startMs: number;
  endMs: number;
  startPct: number;
  widthPct: number;
}

export interface WordAnchor {
  text: string;
  startMs: number;
  endMs: number;
}

export interface TranscriptHealRecord {
  healId: string;
  vocabId: string | null;
  wrongVariant: string;
  canonicalTerm: string;
  previousText: string;
  previousWordsJson?: string | null;
  healedAt: string;
  occurrences: number;
}

export interface TranscriptBlock {
  id: string;
  captureId: string;
  seq: number;
  startMs: number;
  endMs: number;
  speakerId: string | null;
  text: string;
  editorNote: string | null;
  words?: WordAnchor[];
  healedHistory?: TranscriptHealRecord[];
}

export interface SplitTranscriptBlocks {
  first: TranscriptBlock;
  second: TranscriptBlock;
}

export type SearchEntityKind =
  | "capture"
  | "block"
  | "editor_note"
  | "polish_output"
  | "tag"
  | "speaker";

export interface SearchHit {
  entityKind: SearchEntityKind;
  entityId: string;
  captureId: string;
  captureTitle: string;
  area: Area;
  subArea: string | null;
  snippet: string;
  startMs: number;
  jumpMs: number;
  rank: number;
}

export interface ExportedCaptureFiles {
  captureId: string;
  title: string;
  slug: string;
  markdownPath: string;
  metaJsonPath: string;
  audioPath: string | null;
  markdownPreview: string;
}

export interface WorkspaceExportReport {
  workspaceId: string;
  workspaceName: string;
  destDir: string;
  workspaceIndexPath: string;
  captures: ExportedCaptureFiles[];
}

export interface PolishProfileSummary {
  id: string;
  name: string;
  description: string;
  modelFitTier: string;
  modelFitBadge?: string;
  systemPrompt?: string;
  defaultProvider: string;
  defaultModel: string;
  isBuiltin: boolean;
}

export type LlmWireProtocol =
  | "anthropic_messages"
  | "open_ai_compatible"
  | "google_gemini";

export interface LocalEndpointQuickPreset {
  id: string;
  label: string;
  baseUrl: string;
  defaultModel: string;
}

export interface LlmProviderStatus {
  id: string;
  label: string;
  group: string;
  protocol: LlmWireProtocol;
  baseUrl: string;
  defaultBaseUrl: string;
  selectedModel: string;
  defaultModel: string;
  recommendedModels: string[];
  requiresApiKey: boolean;
  hasApiKey: boolean;
  localQuickPresets: LocalEndpointQuickPreset[];
}

export interface ConfigureLlmProviderInput {
  providerId: string;
  baseUrl?: string | null;
  selectedModel?: string | null;
  setAsActive?: boolean | null;
}

export interface LlmSettingsSnapshot {
  providers: LlmProviderStatus[];
  activeProviderId: string | null;
  activeModel: string | null;
  keyringBackend: string;
}

export interface CreatePolishProfileInput {
  workspaceId?: string | null;
  name: string;
  description: string;
  systemPrompt: string;
  modelFitTier: string;
  defaultProvider: string;
  defaultModel: string;
}

export interface UpdatePolishProfileInput {
  id: string;
  name?: string | null;
  description?: string | null;
  systemPrompt?: string | null;
  modelFitTier?: string | null;
  defaultProvider?: string | null;
  defaultModel?: string | null;
}

export interface RunPolishRequest {
  captureId: string;
  profileId: string;
  providerOverride?: string | null;
  modelOverride?: string | null;
}

export interface ExtractedPolishTask {
  text: string;
  owner: string | null;
  sourceMs: number;
}

export interface RunPolishResult {
  output: PolishOutputSummary;
  addedTasks: TaskItem[];
  deduplicatedTaskCount: number;
  sessionPolishTokens: number;
}

export interface PolishOutputSummary {
  id: string;
  captureId: string;
  profileId: string | null;
  profileName: string;
  versionNum: number;
  provider: string;
  model: string;
  tokensUsed: number;
  summary: string;
  contentMd: string;
  createdAt: string;
}

export interface TaskItem {
  id: string;
  workspaceId: string;
  captureId: string;
  captureTitle: string;
  sourceMs: number;
  text: string;
  owner: string | null;
  done: boolean;
}

export interface AppliedSkillSummary {
  skillId: string;
  skillName: string;
  stage: string;
  feedback: number | null;
}

export interface CaptureDetail {
  id: string;
  workspaceId: string;
  title: string;
  captureKind: CaptureKind;
  area: Area;
  subArea: string | null;
  folder: string | null;
  pinned: boolean;
  mediaType: MediaType;
  mediaStorageKind: MediaStorageKind;
  mediaPath: string | null;
  mediaSizeBytes?: number | null;
  sourceLabel: string;
  asrModel: string;
  durationMs: number;
  waveformPeaks20hz: number[];
  waveformChannels: number;
  suggestedDestination: SuggestedDestination | null;
  tags: string[];
  recordedAt: string;
  dateGroup: DateGroup;
  speakers: SpeakerSummary[];
  timelineSegments: TimelineSegment[];
  blocks: TranscriptBlock[];
  polishOutputs: PolishOutputSummary[];
  tasks: TaskItem[];
  meetingNotesMd?: string;
  preMeetingNotesSnapshot?: string | null;
  appliedSkills?: AppliedSkillSummary[];
}

export interface FolderGroup {
  name: string;
  captures: CaptureSummary[];
}

export interface HistoryDateGroup {
  group: DateGroup;
  captures: CaptureSummary[];
}

export type CaptureSortField =
  | "recordedAt"
  | "title"
  | "durationMs"
  | "area"
  | "captureKind"
  | "pinned";

export type SortDirection = "asc" | "desc";

export interface CaptureSortRule {
  field: CaptureSortField;
  direction: SortDirection;
}

export interface GroupedArchiveView {
  pinned: CaptureSummary[];
  folders: FolderGroup[];
  historyGroups: HistoryDateGroup[];
  sortedCaptures?: CaptureSummary[];
}

export interface CaptureFilter {
  workspaceId: string;
  bucket?: string | null;
  subArea?: string | null;
  folder?: string | null;
  tag?: string | null;
  pinnedOnly?: boolean;
  searchQuery?: string | null;
  sortRules?: CaptureSortRule[];
}

export interface AppearanceState {
  theme: ThemeKey;
  accent: AccentKey;
  tileOpacity: number;
  glassBlur: number;
  customCss: string;
  themeCssPath: string;
}

export interface UpdateAppearanceInput {
  theme?: ThemeKey;
  accent?: AccentKey;
  tileOpacity?: number;
  glassBlur?: number;
  customCss?: string;
}

export interface HorizonEvent {
  id: string;
  title: string;
  timeLabel: string;
  sourceHint: string;
  isLive: boolean;
  defaultArea: Area;
  defaultSubArea: string | null;
}

export type CalendarProviderKind =
  | "maton_google"
  | "google_calendar"
  | "outlook_calendar"
  | "ics_file"
  | "ics_url";

export type CalendarSyncState =
  | "unconfigured"
  | "synced"
  | "cached"
  | "offlineCached";

export interface CalendarSourceConfig {
  id: string;
  workspaceId: string;
  provider: CalendarProviderKind;
  label: string;
  endpointOrPath: string;
  enabled: boolean;
  lastSyncedAt: string | null;
  createdAt: string;
}

export interface UpsertCalendarSourceInput {
  workspaceId: string;
  provider: CalendarProviderKind;
  label?: string | null;
  endpointOrPath?: string | null;
  enabled?: boolean | null;
}

export interface UpcomingCalendarEvent {
  id: string;
  sourceId: string | null;
  sourceProvider: string;
  sourceLabel: string;
  externalId: string;
  title: string;
  startsAt: string;
  endsAt: string;
  dayGroup: string;
  timeLabel: string;
  attendees: string[];
  locationOrUrl: string | null;
  suggestedArea: Area;
  suggestedSubArea: string | null;
}

export interface UpcomingCalendarSnapshot {
  workspaceId: string;
  events: UpcomingCalendarEvent[];
  sources: CalendarSourceConfig[];
  hasMatonApiKey: boolean;
  hasGoogleCalendarToken?: boolean;
  hasOutlookCalendarToken?: boolean;
  syncState: CalendarSyncState;
  statusNotice: string | null;
  lastSyncedAt: string | null;
}

export interface TelemetrySnapshot {
  activeModel: string;
  cpuRtfLabel: string;
  sessionPolishTokens: number;
  vocabTermCount: number;
  contextSourceCount: number;
  pendingMemoryCards: number;
}

export interface WorkbenchBootstrap {
  workspaces: WorkspaceSummary[];
  activeWorkspaceId: string;
  appearance: AppearanceState;
  archive: GroupedArchiveView;
  workspaceTags: string[];
  activeCapture: CaptureDetail | null;
  polishProfiles: PolishProfileSummary[];
  workspaceOpenTasks: TaskItem[];
  horizonEvents: HorizonEvent[];
  telemetry: TelemetrySnapshot;
}

export const THEME_OPTIONS: ReadonlyArray<{ key: ThemeKey; label: string }> = [
  { key: "carbon", label: "Carbon Dark" },
  { key: "smoke-glass", label: "Smoke Black Glass" },
  { key: "white-glass", label: "Apple White Glass" },
  { key: "midnight", label: "Graphite Midnight" },
  { key: "paper", label: "Warm Paper" },
];

export const ACCENT_OPTIONS: ReadonlyArray<{ key: AccentKey; label: string }> = [
  { key: "copper", label: "Copper" },
  { key: "teal", label: "Teal" },
  { key: "cobalt", label: "Cobalt" },
];

export const PRIMARY_AREAS: ReadonlyArray<Area> = [
  "Meetings",
  "Recordings",
  "Conversations",
  "Journal",
];

export const MEETINGS_SUB_AREAS: ReadonlyArray<MeetingsSubArea> = [
  "Work",
  "Professional",
  "Private",
];

export type AudioTrackRole = "mic" | "app" | "mixed" | "ignore";

export interface AudioTrackAssignment {
  streamIndex: number;
  role: AudioTrackRole;
}

export interface ProbedAudioTrack {
  streamIndex: number;
  trackId: number;
  codec: string;
  channels: number;
  sampleRateHz: number;
  label: string | null;
  suggestedRole: AudioTrackRole;
}

export interface MediaProbeResult {
  path: string;
  fileName: string;
  extension: string;
  fileSizeBytes: number;
  mediaType: MediaType;
  mimeType: string;
  durationMs: number;
  audioTracks: ProbedAudioTrack[];
  defaultStorageKind: MediaStorageKind;
  exceedsCopyThreshold: boolean;
}

export interface IngestMediaRequest {
  workspaceId: string;
  sourcePath: string;
  title?: string | null;
  area?: Area | null;
  subArea?: string | null;
  folder?: string | null;
  captureKind?: CaptureKind | null;
  storageKind?: MediaStorageKind | null;
  trackAssignments: AudioTrackAssignment[];
  tags: string[];
  pinned: boolean;
  recordedAt?: string | null;
}

export interface IngestMediaResult {
  capture: CaptureDetail;
  micScratchWavPath: string;
  appScratchWavPath: string | null;
  usedFfmpegFallback: boolean;
}

export interface AreaRetentionPolicy {
  workspaceId: string;
  area: Area;
  retainDays: number | null;
  enabled: boolean;
  updatedAt: string;
}

export interface RetentionSweepReport {
  workspaceId: string;
  cleanedCaptureIds: string[];
  bytesReclaimed: number;
}

export type ManualCleanupMode =
  | "keep_transcript_and_polish_only"
  | "keep_media_only"
  | "remove_completely";

export interface ManualCleanupOutcome {
  captureId: string;
  mode: ManualCleanupMode;
  capture: CaptureDetail | null;
  deletedManagedMediaFile: boolean;
}

export const LINK_IN_PLACE_THRESHOLD_BYTES = 100 * 1024 * 1024;

export type SpeechModelRole = "asr" | "diarize" | "vad";

export type ModelAvailability =
  | "bundled"
  | "ready_shared_handy"
  | "ready_shared_hf"
  | "ready_downloaded"
  | "downloadable";

export interface DiscoveredSpeechModel {
  id: string;
  displayName: string;
  role: SpeechModelRole;
  quantization: string;
  filename: string;
  sizeMib: number;
  license: string;
  supportsWordTimestamps: boolean;
  hfRepo: string;
  hfRevision: string;
  downloadUrl: string;
  expectedSha256: string | null;
  availability: ModelAvailability;
  availabilityLabel: string;
  localPath: string | null;
  ggufVersion: number | null;
}

export interface ModelDownloadProgress {
  modelId: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
}

export type CloudSttProvider = "groq_whisper" | "openai_audio" | "deepgram";

export type HardwareTier = "Class A" | "Class B" | "Class C";

export interface HardwareProfile {
  cpuModel: string;
  logicalCores: number;
  availableRamMib: number;
  totalRamMib: number;
  hasAvx2: boolean;
  hasAvx512: boolean;
  hasVulkan: boolean;
  vulkanDeviceName: string | null;
}

export interface HardwareTierRecommendation {
  tier: HardwareTier;
  headline: string;
  rationale: string;
  prefersCloudStt: boolean;
  recommendedAsrModelId: string;
  alternativeAsrModelIds: string[];
  recommendedDiarizerModelId: string | null;
  recommendedCloudProviders: CloudSttProvider[];
  profile: HardwareProfile;
}

export type TranscriptionBackendMode = "local_gguf" | "cloud_stt";

export type LocalComputeTarget = "cpu_only" | "vulkan";

export interface TranscriptionTargetSelection {
  backendMode: TranscriptionBackendMode;
  localModelId: string;
  computeTarget: LocalComputeTarget;
  cloudProvider: CloudSttProvider;
  cloudModel: string;
  languageHint: string | null;
}

export interface CloudProviderKeyStatus {
  provider: CloudSttProvider;
  label: string;
  secretKeyName: string;
  hasApiKey: boolean;
  defaultModel: string;
}

export type TranscriptionJobStatus =
  | "queued"
  | "running"
  | "succeeded"
  | "failed"
  | "cancelled";

export interface TranscriptionJobSummary {
  id: string;
  workspaceId: string | null;
  captureId: string;
  captureTitle: string;
  status: TranscriptionJobStatus;
  backendMode: TranscriptionBackendMode;
  modelLabel: string;
  preferCpuOnly: boolean;
  rtfX: number | null;
  peakRssMib: number | null;
  errorMessage: string | null;
  attempts: number;
  createdAt: string;
  updatedAt: string;
}

export interface EnqueueTranscriptionInput {
  captureId: string;
  micScratchWavPath?: string | null;
  appScratchWavPath?: string | null;
  overrideSelection?: TranscriptionTargetSelection | null;
  vocabularyHints?: string[];
  priority?: number;
}

export type JobProcessOutcome =
  | { outcome: "emptyQueue" }
  | { outcome: "yieldedToRecording" }
  | {
      outcome: "processed";
      job: TranscriptionJobSummary;
      capture: CaptureDetail;
      telemetry: TelemetrySnapshot;
    };

export interface NativeRuntimeStatus {
  installed: boolean;
  version: string | null;
  runtimeDir: string | null;
  loadedModelPath: string | null;
  loadedBackend: string | null;
  lastLoadMs: number | null;
  downloadUrl: string;
}

export interface TranscriptionEngineSnapshot {
  workspaceId: string;
  captureId: string | null;
  hardware: HardwareTierRecommendation;
  models: DiscoveredSpeechModel[];
  workspaceDefault: TranscriptionTargetSelection;
  captureOverride: TranscriptionTargetSelection | null;
  cloudProviders: CloudProviderKeyStatus[];
  jobs: TranscriptionJobSummary[];
  isRecordingActive: boolean;
  activeRunningJobs: number;
  telemetry: TelemetrySnapshot;
  runtime?: NativeRuntimeStatus;
  detectedLocale?: string;
}

export interface DetectedAudioStream {
  nodeId: string;
  portalAppId: string | null;
  applicationId: string | null;
  binaryName: string | null;
  displayName: string;
  hasActiveOutput: boolean;
  hasActiveMic: boolean;
}

export type SourceRuleMatchField =
  | "portal.app_id"
  | "application.id"
  | "binary"
  | "any";

export interface SourceRule {
  id: string;
  workspaceId: string;
  matchPattern: string;
  matchField: SourceRuleMatchField;
  targetArea: Area;
  targetSubArea: string | null;
  captureKind: CaptureKind;
  enabled: boolean;
  priority: number;
  createdAt: string;
}

export interface UpsertSourceRuleInput {
  id?: string | null;
  workspaceId: string;
  matchPattern: string;
  matchField?: SourceRuleMatchField | null;
  targetArea: Area;
  targetSubArea?: string | null;
  captureKind?: CaptureKind | null;
  enabled?: boolean | null;
  priority?: number | null;
}

export interface SourceRuleMatchResult {
  rule: SourceRule;
  matchedStream: DetectedAudioStream;
  matchedOnField: string;
  ruleLabel: string;
}

export interface RecordingSetupProposal {
  detectedStreams: DetectedAudioStream[];
  sourceRules: SourceRule[];
  matchedRule: SourceRuleMatchResult | null;
  preselectedStreamNodeIds: string[];
  suggestedCaptureKind: CaptureKind;
  suggestedArea: Area;
  suggestedSubArea: string | null;
  autoStarted: boolean;
}

export type RecordingLifecycleState = "idle" | "recording" | "paused";

export interface RecordingSessionStatus {
  state: RecordingLifecycleState;
  sessionId: string | null;
  workspaceId: string | null;
  title: string | null;
  elapsedMs: number;
  micLevel: number;
  appLevel: number;
  micSilentSecs?: number;
  appSilentSecs?: number;
  captureKind: CaptureKind;
  selectedStreams: DetectedAudioStream[];
  targetArea: Area;
  targetSubArea: string | null;
  matchedRuleLabel: string | null;
}

export interface StartRecordingRequest {
  workspaceId: string;
  title?: string | null;
  captureKind?: CaptureKind | null;
  selectedStreamNodeIds?: string[] | null;
  micDeviceId?: string | null;
  targetArea?: Area | null;
  targetSubArea?: string | null;
  lockRuleDestination?: boolean | null;
  preparedCaptureId?: string | null;
}

export interface StoppedRecordingResult {
  capture: CaptureDetail;
  primaryMediaPath: string;
  micScratchWavPath: string;
  appScratchWavPath: string | null;
  queuedJobId: string;
}

export const MAX_WORKSPACE_CONTEXT_TOKENS = 4000;

export type HarnessVocabStatus = "pending_card" | "active" | "ignored";

export interface HarnessVocabEntry {
  id: string;
  workspaceId: string;
  wrongVariant: string;
  canonicalTerm: string;
  confidence: number;
  status: HarnessVocabStatus;
  captureId: string | null;
  captureTitle: string | null;
  blockId: string | null;
  startMs: number | null;
  endMs: number | null;
  contextSentence: string | null;
  candidates: string[];
  createdAt: string;
}

export interface ConfirmMemoryCardInput {
  cardId: string;
  canonicalTerm?: string | null;
  selfHeal?: boolean;
}

export interface SelfHealReport {
  workspaceId: string;
  vocabId: string | null;
  wrongVariant: string;
  canonicalTerm: string;
  healedCaptureIds: string[];
  healedBlockIds: string[];
  totalReplacements: number;
}

export interface ConfirmMemoryCardResult {
  entry: HarnessVocabEntry;
  healReport: SelfHealReport | null;
  telemetry: TelemetrySnapshot;
}

export interface UpsertHarnessVocabInput {
  id?: string | null;
  workspaceId: string;
  wrongVariant: string;
  canonicalTerm: string;
  status?: HarnessVocabStatus | null;
}

export type ContextSourceKind = "git_repo" | "directory" | "note";

export interface WorkspaceContextSource {
  id: string;
  workspaceId: string;
  sourceKind: ContextSourceKind;
  label: string;
  pathOrContent: string;
  tokenBudget: number;
  enabled: boolean;
  createdAt: string;
}

export interface AddWorkspaceContextSourceInput {
  workspaceId: string;
  sourceKind: ContextSourceKind;
  label?: string | null;
  pathOrContent: string;
  tokenBudget?: number | null;
}

export interface ContextSourcePreview {
  source: WorkspaceContextSource;
  reachable: boolean;
  statusNote: string | null;
  gitBranch: string | null;
  recentCommits: string[];
  indexedFiles: string[];
  estimatedTokens: number;
  wasTruncated: boolean;
  excerpt: string;
}

export interface AssembledWorkspaceContext {
  workspaceId: string;
  maxTokenBudget: number;
  totalEstimatedTokens: number;
  wasTruncated: boolean;
  assembledText: string;
  sources: ContextSourcePreview[];
}

export interface HarnessMemorySnapshot {
  workspaceId: string;
  memoryCards: HarnessVocabEntry[];
  vocabulary: HarnessVocabEntry[];
  context: AssembledWorkspaceContext;
  telemetry: TelemetrySnapshot;
}

export interface McpToolDescriptor {
  name: string;
  description: string;
}

export interface McpConnectorStatus {
  serverName: string;
  binaryPath: string;
  launchArgs: string[];
  claudeConfigPath: string;
  claudeConfigExists: boolean;
  isInstalled: boolean;
  configSnippetJson: string;
  tools: McpToolDescriptor[];
  resources: string[];
}

export interface TrackingSettings {
  workspaceId: string;
  enabled: boolean;
  autoAnalyzeOnTranscribe: boolean;
  trackOutcomes: boolean;
  trackMeetingProgress: boolean;
  trackProjectTracks: boolean;
}

export interface UpdateTrackingSettingsInput {
  workspaceId: string;
  enabled?: boolean | null;
  autoAnalyzeOnTranscribe?: boolean | null;
  trackOutcomes?: boolean | null;
  trackMeetingProgress?: boolean | null;
  trackProjectTracks?: boolean | null;
}

export interface CaptureOutcomeItem {
  id: string;
  kind: "outcome" | "decision" | "blocker" | (string & {});
  summary: string;
  sourceMs: number;
}

export interface MeetingProgressSummary {
  status: "on_track" | "in_progress" | "blocked" | "completed" | "not_started" | (string & {});
  progressPercent: number;
  summary: string;
}

export interface ProjectTrackSummary {
  id: string;
  workspaceId: string;
  name: string;
  status: "active" | "at_risk" | "blocked" | "completed" | "paused" | (string & {});
  progressPercent: number;
  latestOutcome: string;
  lastCaptureId: string | null;
  lastCaptureTitle: string | null;
  updatedAt: string;
}

export interface CaptureAnalysisInsight {
  captureId: string;
  workspaceId: string;
  outcomes: CaptureOutcomeItem[];
  progress: MeetingProgressSummary;
  linkedTrackNames: string[];
  analyzedWith: string;
  analyzedAt: string;
}

export interface WorkspaceTrackingSnapshot {
  settings: TrackingSettings;
  activeCaptureInsight: CaptureAnalysisInsight | null;
  projectTracks: ProjectTrackSummary[];
}

export interface AudioInputDevice {
  id: string;
  name: string;
  description: string;
  isDefault: boolean;
}

export interface CaptureWorkbenchPrefs {
  autoMeetingMonitor: boolean;
  autoStartOnRuleMatch: boolean;
  copyDictationToClipboard: boolean;
  preferredMicDeviceId?: string | null;
  autoPasteDictation?: boolean;
  pasteShortcutStyle?: "ctrl_v" | "ctrl_shift_v" | "shift_insert" | (string & {});
  autoWrapMeetings?: boolean;
  minimizeToTrayOnClose?: boolean;
  launchAtLogin?: boolean;
  autoTagOnTranscribe?: boolean;
  companionPillEnabled?: boolean;
}

export type NotionParentKind = "page" | "database";

export interface NotionConnectorConfig {
  parentKind: NotionParentKind;
  parentId: string;
  apiBaseUrl: string | null;
  hasApiKey: boolean;
  titleProperty?: string;
  includeTranscript?: boolean;
}

export interface UpdateNotionConfigInput {
  parentKind?: NotionParentKind;
  parentId?: string;
  apiBaseUrl?: string;
  titleProperty?: string;
  includeTranscript?: boolean;
}

export interface NotionConnectionTestResult {
  ok: boolean;
  botName: string | null;
  targetTitle: string | null;
  targetKind: NotionParentKind;
  message: string;
}

export interface NotionExportResult {
  captureId: string;
  pageId: string;
  url: string;
  title: string;
  blocksSent: number;
}

// ============================================================================
// v1.4 / v1.5 — Unified Hub (Persons, Projects, Commitments, Daily Scrub,
// Firewalled Client Recap), Always-On Call Listener, and Local Polishing LLM
// ============================================================================

export type CommitmentDirection = "i_owe" | "they_owe" | "mutual";
export type CommitmentStatus =
  | "open"
  | "done"
  | "deferred"
  | "cancelled"
  | "resolved_in_call";

export interface PersonHubSummary {
  id: string;
  workspaceId: string;
  name: string;
  email: string | null;
  roleOrOrg: string;
  notes: string;
  firstSeenAt: string;
  lastSeenAt: string;
  meetingCount: number;
  totalMeetingMs: number;
  openIOweCount: number;
  openTheyOweCount: number;
  deferredCount: number;
  captureIds: string[];
}

export interface ProjectHubSummary {
  id: string;
  workspaceId: string;
  name: string;
  description: string;
  status: string;
  rollingBrief: string;
  updatedAt: string;
  meetingCount: number;
  totalMeetingMs: number;
  openIOweCount: number;
  openTheyOweCount: number;
  overdueCount: number;
  deferredTotal: number;
  recurringTopics: string[];
  asyncCandidateNotice: string | null;
  captureIds: string[];
  personNames: string[];
}

export interface CommitmentItem {
  id: string;
  workspaceId: string;
  captureId: string | null;
  captureTitle: string | null;
  projectId: string | null;
  projectName: string | null;
  personId: string | null;
  personName: string | null;
  direction: CommitmentDirection | (string & {});
  text: string;
  ownerName: string;
  evidenceQuote: string;
  sourceMs: number;
  deadlineAt: string | null;
  status: CommitmentStatus | (string & {});
  timesDeferred: number;
  confirmed: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface UpsertCommitmentInput {
  workspaceId: string;
  captureId?: string | null;
  projectId?: string | null;
  personId?: string | null;
  direction?: CommitmentDirection | null;
  text: string;
  ownerName?: string | null;
  evidenceQuote?: string | null;
  sourceMs?: number | null;
  deadlineAt?: string | null;
  dueHint?: string | null;
}

export interface UpsertProjectInput {
  workspaceId: string;
  name: string;
  description?: string | null;
  status?: string | null;
  rollingBrief?: string | null;
}

export interface UpsertPersonInput {
  workspaceId: string;
  name: string;
  email?: string | null;
  roleOrOrg?: string | null;
  notes?: string | null;
}

export interface PreCallBrief {
  calendarEventId: string;
  eventTitle: string;
  startsAt: string;
  timeLabel: string;
  attendees: string[];
  lastMeetingCaptureId: string | null;
  lastMeetingTitle: string | null;
  lastMeetingSummary: string | null;
  iOweItems: CommitmentItem[];
  theyOweItems: CommitmentItem[];
}

export interface DailyScrubRecapItem {
  captureId: string;
  title: string;
  recordedAt: string;
  durationMs: number;
  openCommitmentCount: number;
  summaryExcerpt: string;
}

export interface DailyScrubSnapshot {
  workspaceId: string;
  generatedAt: string;
  dueTodayOrOverdue: CommitmentItem[];
  recentlyDeferred: CommitmentItem[];
  yesterdayRecaps: DailyScrubRecapItem[];
  preCallBriefs: PreCallBrief[];
  totalMeetingMsLast7d: number;
}

export interface PrivateNoteRecord {
  captureId: string;
  contentMd: string;
  updatedAt: string | null;
}

export interface ClientRecapDraft {
  captureId: string;
  subject: string;
  bodyMd: string;
  excludedPrivateNotes: boolean;
  includedCommitmentsCount: number;
  appliedSkillId?: string | null;
  appliedSkillName?: string | null;
}

export interface WorkspaceHubSnapshot {
  workspaceId: string;
  projects: ProjectHubSummary[];
  persons: PersonHubSummary[];
  commitments: CommitmentItem[];
  dailyScrub: DailyScrubSnapshot;
}

export type ListenerMode = "off" | "notify" | "auto_record";

export interface ListenerConfig {
  mode: ListenerMode;
  monitorMicStreams: boolean;
  monitorCameraV4l2: boolean;
  minCaptureSeconds: number;
  autoRecordCountdownSecs: number;
  autoStopCountdownSecs: number;
  desktopNotificationsEnabled: boolean;
  ignoredApps: string[];
}

export interface CallDetectionProposal {
  detectionKey: string;
  mode: ListenerMode;
  triggerReason: string;
  appDisplayName: string;
  streamNodeId: string | null;
  cameraActive: boolean;
  matchedCalendarEventId: string | null;
  matchedCalendarTitle: string | null;
  matchedAttendees: string[];
  matchedMeetingUrl: string | null;
  suggestedTitle: string;
  countdownSecs: number;
}

export type LocalLlmTier = "tier1_cpu" | "tier2_igpu_mac" | "tier3_gpu" | "embedding";

export interface CuratedLocalLlmModel {
  id: string;
  displayName: string;
  tier: LocalLlmTier;
  role: string;
  quantization: string;
  sizeMib: number;
  recommendedRamGb: number;
  contextWindow: number;
  germanQualityNote: string;
  downloadUrl: string;
  filename: string;
  installed: boolean;
  localPath: string | null;
}

export type SetupProfileMode = "local_only" | "hybrid" | "cloud_api";

export interface LocalLlmConfig {
  enabled: boolean;
  setupProfile?: SetupProfileMode;
  selectedModelId: string;
  preferGpuVulkan: boolean;
  ctxSize: number;
  sidecarBinaryOverride: string | null;
  pseudonymizeExternalHandoff: boolean;
}

export interface LocalLlmStatusSnapshot {
  config: LocalLlmConfig;
  sidecarInstalled: boolean;
  sidecarPath: string | null;
  sidecarRunning: boolean;
  sidecarEndpoint: string | null;
  detectedExternalServers: string[];
  recommendedModelId: string;
  models: CuratedLocalLlmModel[];
}

export interface PseudonymizeResult {
  sanitizedText: string;
  replacements: Array<[string, string]>;
}

// ============================================================================
// v1.6 — GitHub Release Updater, Review Mode & Self-Coaching, Morning/Evening
// Rituals + Calendar Deadline Push, GitHub Context & Voicey Companion
// ============================================================================

export type LinuxInstallChannel =
  | "app_image"
  | "deb"
  | "rpm"
  | "arch_or_source";

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseName: string;
  releaseUrl: string;
  releaseNotes: string;
  publishedAt: string | null;
  installChannel: LinuxInstallChannel;
  assetName: string | null;
  assetDownloadUrl: string | null;
  assetSizeBytes: number | null;
  linuxUpdateCommand: string;
  checkedAt: string;
}

export interface DownloadedUpdateBundle {
  version: string;
  filePath: string;
  bytesDownloaded: number;
  installChannel: LinuxInstallChannel;
  nextStepMessage: string;
  appliedInPlace: boolean;
}

export interface RitualAndReviewConfig {
  reviewDays: string[];
  morningBraindumpEnabled: boolean;
  morningBraindumpTime: string;
  eveningShutdownEnabled: boolean;
  eveningShutdownTime: string;
  privateCoachingEnabled: boolean;
  privateToneMirrorEnabled: boolean;
  autoPushDeadlinesToCalendar: boolean;
}

export interface FillerWordHit {
  word: string;
  count: number;
  exampleCaptureId: string;
  exampleCaptureTitle: string;
  exampleExcerpt: string;
  sourceMs: number;
}

export interface FillerWordReport {
  totalSpokenWords: number;
  totalFillerCount: number;
  fillerRatePer100WordsTenths: number;
  topFillers: FillerWordHit[];
  hedgingPhraseCount: number;
}

export interface PrepContradictionHint {
  captureId: string;
  captureTitle: string;
  sourceMs: number;
  spokenPhrase: string;
  priorCaptureId: string;
  priorCaptureTitle: string;
  sharedTopic: string;
}

export interface MeetingToneItem {
  captureId: string;
  title: string;
  recordedAt: string;
  tone: "constructive" | "neutral" | "high_friction" | (string & {});
  signalSummary: string;
}

export interface LowParticipationMeeting {
  captureId: string;
  title: string;
  recordedAt: string;
  durationMs: number;
  selfTalkPercent: number;
  openCommitmentsCount: number;
}

export interface WeeklyReviewSnapshot {
  workspaceId: string;
  periodDays: number;
  generatedAt: string;
  totalMeetings: number;
  totalMeetingMs: number;
  lowParticipationMeetings: LowParticipationMeeting[];
  zeroOutcomeMeetingsCount: number;
  followUpResolvedCount: number;
  recurringTopics: string[];
  fillerReport: FillerWordReport;
  prepContradictions: PrepContradictionHint[];
  toneItems: MeetingToneItem[];
  highFrictionCount: number;
  constructiveCount: number;
  personalSummary: string;
}

export type RitualKind = "morning_braindump" | "evening_shutdown";

export interface RitualEntryRecord {
  id: string;
  workspaceId: string;
  kind: RitualKind | (string & {});
  captureId: string | null;
  rawText: string;
  extractedCommitmentCount: number;
  createdAt: string;
}

export interface SubmitRitualResult {
  entry: RitualEntryRecord;
  createdCommitments: CommitmentItem[];
}

export interface CalendarDeadlinePushResult {
  commitmentId: string;
  provider: "google_calendar" | "outlook_calendar" | "ics_export" | (string & {});
  externalEventId: string;
  eventUrl: string | null;
  icsContent: string | null;
  message: string;
}

export interface LinkedGitHubRepo {
  id: string;
  workspaceId: string;
  projectId: string | null;
  ownerRepo: string;
  defaultBranch: string;
  enabled: boolean;
  lastSyncedAt: string | null;
  cachedItemCount: number;
}

export interface GitHubCachedItem {
  id: string;
  workspaceId: string;
  repoId: string;
  ownerRepo: string;
  itemKind: "issue" | "pr" | (string & {});
  number: number;
  title: string;
  state: string;
  authorLogin: string;
  assignees: string[];
  reviewers: string[];
  labels: string[];
  htmlUrl: string;
  updatedAt: string;
}

export interface GitHubContextSnapshot {
  workspaceId: string;
  hasToken: boolean;
  ghCliAvailable: boolean;
  repos: LinkedGitHubRepo[];
  items: GitHubCachedItem[];
}

export interface LiveContextCard {
  cardKey: string;
  kind:
    | "github_pr"
    | "github_issue"
    | "commitment"
    | "past_note"
    | "skill_match"
    | (string & {});
  title: string;
  subtitle: string;
  reason: string;
  url: string | null;
  captureId: string | null;
  confidence: number;
}

export interface VoiceyCompanionPrefs {
  enabled: boolean;
  liveContextPopups: boolean;
  reactToCursor: boolean;
  companionName: string;
  niriWindowRuleSnippet: string;
}

// ============================================================================
// v1.7 — Auto-Update Progress & Relaunch, Wayland Dictation Paste &
// Local Self-Improving Skill Engine
// ============================================================================

export interface UpdateDownloadProgress {
  version: string;
  bytesDownloaded: number;
  totalBytes: number | null;
  percent: number;
  bytesPerSec: number;
  phase: string;
}

export interface ApplyUpdateOutcome {
  version: string;
  installChannel: LinuxInstallChannel;
  filePath: string;
  appliedInPlace: boolean;
  willRelaunch: boolean;
  relaunchBinary: string | null;
  message: string;
  fallbackCommand: string | null;
}

export interface LocalLlmDownloadProgress {
  targetId: string;
  label: string;
  bytesDownloaded: number;
  totalBytes: number | null;
  percent: number;
  bytesPerSec: number;
  phase: string;
}

export interface DictationPasteResult {
  pasted: boolean;
  method: string;
  clipboardRestored: boolean;
  message: string;
}

export interface WaylandKeybindSnippets {
  hyprland: string;
  niri: string;
  sway: string;
  signalNote: string;
}

export type SkillKind =
  | "glossary_pack"
  | "meeting_format"
  | "polish_playbook"
  | "client_recap";

export type SkillStatus = "draft" | "active" | "stale" | "archived";

export type SkillOrigin = "user" | "mined_local" | "llm_refined";

export interface SkillGlossaryRule {
  wrong: string;
  canonical: string;
}

export interface SkillRecapTemplate {
  subjectPrefix: string;
  greeting: string;
  summaryHeading: string;
  decisionsHeading: string;
  actionsHeading: string;
  signoff: string;
  locale: string;
}

export interface HarnessSkill {
  id: string;
  workspaceId: string;
  slug: string;
  name: string;
  description: string;
  skillKind: SkillKind;
  status: SkillStatus;
  pinned: boolean;
  origin: SkillOrigin;
  projectId: string | null;
  areaFilter: string | null;
  triggerKeywords: string[];
  triggerPeople: string[];
  triggerTitleGlobs: string[];
  glossaryRules: SkillGlossaryRule[];
  polishInstructions: string;
  summaryTemplateMd: string;
  recapTemplate: SkillRecapTemplate;
  preferredProfileId: string | null;
  evidenceCaptureIds: string[];
  confidence: number;
  usageCount: number;
  thumbsUp: number;
  thumbsDown: number;
  postEditCount: number;
  lastAppliedAt: string | null;
  markdownPath: string | null;
  hasRollback: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface SkillsPrefs {
  autoDraftEnabled: boolean;
  autoApplyTranscriptGlossary: boolean;
  staleAfterDays: number;
  syncMarkdownFiles: boolean;
}

export interface HarnessSkillsSnapshot {
  workspaceId: string;
  skills: HarnessSkill[];
  pendingDraftCount: number;
  activeCount: number;
  prefs: SkillsPrefs;
}

export interface UpsertHarnessSkillInput {
  id?: string | null;
  workspaceId: string;
  name: string;
  description?: string;
  skillKind: SkillKind;
  status?: SkillStatus | null;
  pinned?: boolean | null;
  projectId?: string | null;
  areaFilter?: string | null;
  triggerKeywords?: string[];
  triggerPeople?: string[];
  triggerTitleGlobs?: string[];
  glossaryRules?: SkillGlossaryRule[];
  polishInstructions?: string;
  summaryTemplateMd?: string;
  recapTemplate?: SkillRecapTemplate | null;
  preferredProfileId?: string | null;
}

export interface MatchedSkill {
  skill: HarnessSkill;
  score: number;
  matchReasons: string[];
}

export interface SkillMiningReport {
  createdDrafts: HarnessSkill[];
  skippedDuplicates: number;
  scannedCaptures: number;
  scannedVocab: number;
}

export interface SkillCompactionReport {
  markedStale: number;
  autoArchived: number;
  syncedVocabRules: number;
  prunedApplications: number;
}

export interface SkillGlossaryApplyReport {
  captureId: string;
  appliedSkillIds: string[];
  blocksHealed: number;
  totalReplacements: number;
}

export interface AutoTagClassificationReport {
  captureId: string;
  addedTags: string[];
  suggestedProjectId: string | null;
  suggestedProjectName: string | null;
  suggestedArea: string | null;
  appliedOrganization: boolean;
}

export interface NotionReadyExport {
  captureId: string;
  title: string;
  filename: string;
  markdown: string;
  notionNewPageUrl: string;
  excludedPrivateNotes: boolean;
}

export interface AudioOutputDevice {
  id: string;
  name: string;
  description: string;
  isDefault: boolean;
  isVirtual: boolean;
}

export interface VirtualOutputConfig {
  enabled: boolean;
  passthroughSinkId: string | null;
  autoTapOnRecord: boolean;
}

export interface VirtualOutputStatus {
  enabled: boolean;
  active: boolean;
  deviceName: string;
  nodeName: string;
  passthroughSinkId: string | null;
  effectivePassthroughId: string;
  effectivePassthroughLabel: string;
  autoTapOnRecord: boolean;
  liveSignalLevel: number;
  hasActiveSignal: boolean;
  estimatedLatencyMs: number;
  failoverNotice: string | null;
  platformMode: string;
  platformNote: string;
}

export type SyncAudioBlobPolicy =
  | "text_and_context_only"
  | "last_30_days_audio"
  | "full_audio_archive";

export interface ConfigureSyncInput {
  workspaceId: string;
  enabled: boolean;
  syncFolder: string;
  passphrase?: string | null;
  includePrivateNotes?: boolean;
  audioBlobPolicy?: SyncAudioBlobPolicy;
  autoWatch?: boolean;
}

export interface SyncPeerSummary {
  deviceId: string;
  lastHlcWallMs: number;
  segmentCount: number;
  lastSeenAt: string;
}

export interface SyncStatusSnapshot {
  configured: boolean;
  enabled: boolean;
  hasSyncKey: boolean;
  workspaceUuid: string | null;
  syncFolder: string;
  deviceId: string;
  deviceName: string;
  includePrivateNotes: boolean;
  audioBlobPolicy: SyncAudioBlobPolicy;
  autoWatch: boolean;
  peers: SyncPeerSummary[];
  lastSyncAt: string | null;
  lastPushedOps: number;
  lastPulledOps: number;
  localBlobCount: number;
  remoteBlobCount: number;
  lastError: string | null;
}

export interface SyncRunReport {
  pushedOps: number;
  pulledOps: number;
  mergedCaptures: number;
  conflictsResolved: number;
  blobsUploaded: number;
  remoteBlobsAvailable: number;
  snapshotWritten: boolean;
  syncedAt: string;
}

export interface SyncBlobFetchResult {
  captureId: string;
  restoredMediaPath: string;
  bytesRestored: number;
}

