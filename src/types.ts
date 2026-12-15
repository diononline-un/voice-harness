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
  defaultProvider: string;
  defaultModel: string;
  isBuiltin: boolean;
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
}

export interface FolderGroup {
  name: string;
  captures: CaptureSummary[];
}

export interface HistoryDateGroup {
  group: DateGroup;
  captures: CaptureSummary[];
}

export interface GroupedArchiveView {
  pinned: CaptureSummary[];
  folders: FolderGroup[];
  historyGroups: HistoryDateGroup[];
}

export interface CaptureFilter {
  workspaceId: string;
  bucket?: string | null;
  subArea?: string | null;
  folder?: string | null;
  tag?: string | null;
  pinnedOnly?: boolean;
  searchQuery?: string | null;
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

export type CalendarProviderKind = "maton_google" | "ics_file" | "ics_url";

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
}

export interface StoppedRecordingResult {
  capture: CaptureDetail;
  primaryMediaPath: string;
  micScratchWavPath: string;
  appScratchWavPath: string | null;
  queuedJobId: string;
}
