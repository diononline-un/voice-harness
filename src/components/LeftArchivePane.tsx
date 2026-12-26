import React, { useMemo, useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type AppearanceState,
  type Area,
  type AreaRetentionPolicy,
  type CaptureSortRule,
  type CaptureSummary,
  type CaptureWorkbenchPrefs,
  type CompanionEngineState,
  type GroupedArchiveView,
  type PrimaryBucket,
  type RecordingSessionStatus,
  type RecordingSetupProposal,
  type RetentionSweepReport,
  type SourceRuleMatchResult,
  type StartRecordingRequest,
  type UpdateAppearanceInput,
  type UpsertSourceRuleInput,
  type WorkspaceSummary,
} from "../types";
import { AppearancePopover } from "./AppearancePopover";
import { CompanionSeal } from "./CompanionSeal";
import { Icon } from "./Icons";
import {
  LiveRecordingControlBar,
  RecordingPopover,
} from "./RecordingPopover";
import { RetentionPopover } from "./RetentionPopover";
import { SORT_FIELD_LABELS, SortPopover } from "./SortPopover";

export interface LeftArchivePaneProps {
  workspaces: WorkspaceSummary[];
  activeWorkspaceId: string;
  onSelectWorkspace: (workspaceId: string) => void;
  onCreateWorkspace: (name: string) => void;
  appearance: AppearanceState;
  onUpdateAppearance: (update: UpdateAppearanceInput) => void;
  retentionPolicies: AreaRetentionPolicy[];
  onUpdateRetentionPolicy: (
    area: Area,
    retainDays: number | null,
    enabled: boolean
  ) => Promise<void>;
  onRunRetentionSweep: () => Promise<RetentionSweepReport>;
  engineState: CompanionEngineState;
  pendingMemoryCards: number;
  onImportClick: () => void;
  onRecordClick: () => void;
  onStartDictation?: () => void;
  activeModelLabel?: string;
  autoMeetingMonitor?: boolean;
  onToggleAutoMeetingMonitor?: (enabled: boolean) => void;
  matchedMeetingBanner?: SourceRuleMatchResult | null;
  onStartDetectedMeeting?: () => void;
  onDismissMeetingBanner?: () => void;
  showRecordingPopover: boolean;
  recordingProposal: RecordingSetupProposal | null;
  recordingStatus: RecordingSessionStatus;
  onRefreshRecordingProposal: () => Promise<void>;
  onStartRecording: (request: StartRecordingRequest) => Promise<void>;
  onPauseRecording: () => Promise<void>;
  onResumeRecording: () => Promise<void>;
  onStopRecording: () => Promise<void>;
  onToggleSourceRule: (ruleId: string, enabled: boolean) => Promise<void>;
  onUpsertSourceRule: (input: UpsertSourceRuleInput) => Promise<void>;
  onDeleteSourceRule: (ruleId: string) => Promise<void>;
  onCloseRecordingPopover: () => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement>;
  activeBucket: PrimaryBucket;
  onSelectBucket: (bucket: PrimaryBucket) => void;
  activeSubArea: string;
  onSelectSubArea: (subArea: string) => void;
  workspaceTags: string[];
  activeTag: string | null;
  onToggleTagFilter: (tag: string) => void;
  archive: GroupedArchiveView;
  selectedCaptureId: string | null;
  onSelectCapture: (captureId: string) => void;
  onOpenSearchModal: () => void;
  onOpenExport: () => void;
  onOpenMemory?: () => void;
  sortRules?: CaptureSortRule[];
  onChangeSortRules?: (rules: CaptureSortRule[]) => void;
  archiveViewMode?: "grouped" | "sorted";
  onChangeArchiveViewMode?: (mode: "grouped" | "sorted") => void;
  capturePrefs?: CaptureWorkbenchPrefs;
  onUpdateCapturePrefs?: (prefs: CaptureWorkbenchPrefs) => void;
}

function sortFallbackCaptures(
  items: CaptureSummary[],
  rules: CaptureSortRule[]
): CaptureSummary[] {
  if (rules.length === 0) return items;
  return [...items].sort((a, b) => {
    for (const rule of rules) {
      let cmp = 0;
      switch (rule.field) {
        case "recordedAt":
          cmp = Date.parse(a.recordedAt) - Date.parse(b.recordedAt);
          if (Number.isNaN(cmp)) {
            cmp = a.recordedAt.localeCompare(b.recordedAt);
          }
          break;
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
    return a.id.localeCompare(b.id);
  });
}

function ArchiveRow({
  item,
  isSelected,
  onSelect,
  showExtendedMeta = false,
}: {
  item: CaptureSummary;
  isSelected: boolean;
  onSelect: (id: string) => void;
  showExtendedMeta?: boolean;
}): React.ReactElement {
  return (
    <li>
      <button
        type="button"
        className="quiet-row-btn"
        aria-current={isSelected ? "true" : "false"}
        onClick={() => onSelect(item.id)}
      >
        <span className="quiet-row-title">{item.title}</span>
        {showExtendedMeta ? (
          <span className="sorted-row-meta">
            <span className="area-micro-badge">{item.area}</span>
            <span className="kind-micro-badge">
              {item.captureKind === "Capture-Meeting" ? "Meeting" : "Single"}
            </span>
            <span className="quiet-row-meta mono">
              {formatDurationMs(item.durationMs)}
            </span>
          </span>
        ) : (
          <span className="quiet-row-meta mono">
            {formatDurationMs(item.durationMs)}
          </span>
        )}
      </button>
    </li>
  );
}

export function LeftArchivePane({
  workspaces,
  activeWorkspaceId,
  onSelectWorkspace,
  onCreateWorkspace,
  appearance,
  onUpdateAppearance,
  retentionPolicies,
  onUpdateRetentionPolicy,
  onRunRetentionSweep,
  engineState,
  pendingMemoryCards,
  onImportClick,
  onRecordClick,
  onStartDictation,
  activeModelLabel,
  autoMeetingMonitor,
  onToggleAutoMeetingMonitor,
  matchedMeetingBanner = null,
  onStartDetectedMeeting,
  onDismissMeetingBanner,
  showRecordingPopover,
  recordingProposal,
  recordingStatus,
  onRefreshRecordingProposal,
  onStartRecording,
  onPauseRecording,
  onResumeRecording,
  onStopRecording,
  onToggleSourceRule,
  onUpsertSourceRule,
  onDeleteSourceRule,
  onCloseRecordingPopover,
  searchQuery,
  onSearchChange,
  searchInputRef,
  activeBucket,
  onSelectBucket,
  activeSubArea,
  onSelectSubArea,
  workspaceTags,
  activeTag,
  onToggleTagFilter,
  archive,
  selectedCaptureId,
  onSelectCapture,
  onOpenSearchModal,
  onOpenExport,
  onOpenMemory,
  sortRules,
  onChangeSortRules,
  archiveViewMode,
  onChangeArchiveViewMode,
  capturePrefs,
  onUpdateCapturePrefs,
}: LeftArchivePaneProps): React.ReactElement {
  const [showAppearance, setShowAppearance] = useState(false);
  const [showRetention, setShowRetention] = useState(false);
  const [showNewWorkspace, setShowNewWorkspace] = useState(false);
  const [newWorkspaceName, setNewWorkspaceName] = useState("");
  const [expandedFolders, setExpandedFolders] = useState<Record<string, boolean>>(
    {}
  );
  const [showSortPopover, setShowSortPopover] = useState(false);
  const [localSortRules, setLocalSortRules] = useState<CaptureSortRule[]>([]);
  const [localViewMode, setLocalViewMode] = useState<"grouped" | "sorted">(
    "grouped"
  );
  const [localAutoMonitor, setLocalAutoMonitor] = useState(false);
  const [localAutoStartOnRuleMatch, setLocalAutoStartOnRuleMatch] =
    useState(false);
  const [localCopyDictation, setLocalCopyDictation] = useState(false);

  const effectiveSortRules = sortRules ?? localSortRules;
  const effectiveViewMode = archiveViewMode ?? localViewMode;
  const effectiveAutoMonitor =
    autoMeetingMonitor ?? capturePrefs?.autoMeetingMonitor ?? localAutoMonitor;
  const effectivePrefs: CaptureWorkbenchPrefs = {
    autoMeetingMonitor: effectiveAutoMonitor,
    autoStartOnRuleMatch:
      capturePrefs?.autoStartOnRuleMatch ?? localAutoStartOnRuleMatch,
    copyDictationToClipboard:
      capturePrefs?.copyDictationToClipboard ?? localCopyDictation,
  };

  function handleUpdatePrefs(patch: Partial<CaptureWorkbenchPrefs>): void {
    const next: CaptureWorkbenchPrefs = {
      ...effectivePrefs,
      ...patch,
    };
    if (onUpdateCapturePrefs) {
      onUpdateCapturePrefs(next);
    } else {
      if (patch.autoMeetingMonitor !== undefined) {
        setLocalAutoMonitor(patch.autoMeetingMonitor);
      }
      if (patch.autoStartOnRuleMatch !== undefined) {
        setLocalAutoStartOnRuleMatch(patch.autoStartOnRuleMatch);
      }
      if (patch.copyDictationToClipboard !== undefined) {
        setLocalCopyDictation(patch.copyDictationToClipboard);
      }
    }
  }

  function handleSortRulesChange(nextRules: CaptureSortRule[]): void {
    if (onChangeSortRules) {
      onChangeSortRules(nextRules);
    } else {
      setLocalSortRules(nextRules);
    }
  }

  function handleViewModeChange(nextMode: "grouped" | "sorted"): void {
    if (onChangeArchiveViewMode) {
      onChangeArchiveViewMode(nextMode);
    } else {
      setLocalViewMode(nextMode);
    }
  }

  function handleToggleAutoMonitor(nextEnabled: boolean): void {
    if (onToggleAutoMeetingMonitor) {
      onToggleAutoMeetingMonitor(nextEnabled);
    } else {
      handleUpdatePrefs({ autoMeetingMonitor: nextEnabled });
    }
  }

  const activeWorkspace = workspaces.find((w) => w.id === activeWorkspaceId);
  const unsortedCount = activeWorkspace?.unsortedCount ?? 0;

  function handleWorkspaceSubmit(e: React.FormEvent): void {
    e.preventDefault();
    const trimmed = newWorkspaceName.trim();
    if (!trimmed) return;
    onCreateWorkspace(trimmed);
    setNewWorkspaceName("");
    setShowNewWorkspace(false);
  }

  function toggleFolder(folderName: string): void {
    setExpandedFolders((prev) => ({
      ...prev,
      [folderName]: !prev[folderName],
    }));
  }

  const totalVisibleCaptures =
    archive.pinned.length +
    archive.historyGroups.reduce((acc, g) => acc + g.captures.length, 0);

  const sortedFlatCaptures = useMemo(() => {
    if (archive.sortedCaptures) {
      return onChangeSortRules
        ? archive.sortedCaptures
        : sortFallbackCaptures(archive.sortedCaptures, effectiveSortRules);
    }
    const seen = new Set<string>();
    const combined: CaptureSummary[] = [];
    for (const item of [
      ...archive.pinned,
      ...archive.historyGroups.flatMap((g) => g.captures),
    ]) {
      if (!seen.has(item.id)) {
        seen.add(item.id);
        combined.push(item);
      }
    }
    return sortFallbackCaptures(combined, effectiveSortRules);
  }, [
    archive.historyGroups,
    archive.pinned,
    archive.sortedCaptures,
    effectiveSortRules,
    onChangeSortRules,
  ]);

  const isDictating =
    recordingStatus.state !== "idle" &&
    recordingStatus.captureKind === "Capture-Single";

  return (
    <aside className="vh-pane-left" aria-label="Archive and navigation">
      <div className="left-header-stack">
        <div className="left-header-top-row">
          <div className="left-workspace-cluster">
            <CompanionSeal
              engineState={engineState}
              pendingMemoryCards={pendingMemoryCards}
              onClick={onOpenMemory}
            />
            <label className="sr-only" htmlFor="vh-workspace-select">
              Workspace
            </label>
            <select
              id="vh-workspace-select"
              className="quiet-select"
              value={activeWorkspaceId}
              onChange={(e) => onSelectWorkspace(e.target.value)}
            >
              {workspaces.map((ws) => (
                <option key={ws.id} value={ws.id}>
                  {ws.name}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="icon-btn"
              aria-expanded={showNewWorkspace}
              aria-label="New Workspace"
              title="New Workspace"
              onClick={() => setShowNewWorkspace((v) => !v)}
            >
              <Icon name="plus" />
            </button>
          </div>

          <div className="left-toolbar-group">
            <button
              type="button"
              className="icon-btn"
              aria-pressed={showRetention}
              aria-label="Retention Policies"
              title="Retention Policies"
              onClick={() => setShowRetention((v) => !v)}
            >
              <Icon name="clock" />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-pressed={showAppearance}
              aria-label="Appearance and custom CSS"
              title="Appearance and custom CSS"
              onClick={() => setShowAppearance((v) => !v)}
            >
              <Icon name="sliders" />
            </button>
          </div>
        </div>

        <div className="left-header-actions-row">
          <button
            type="button"
            className="btn btn-primary btn-record"
            aria-expanded={
              recordingStatus.state === "idle"
                ? showRecordingPopover
                : undefined
            }
            title="Record (Ctrl+Shift+R)"
            onClick={onRecordClick}
          >
            <Icon name="mic" />
            <span>Record</span>
          </button>

          <button
            type="button"
            className="btn-dictate"
            aria-pressed={isDictating}
            title="Local dictation (Ctrl+Shift+D)"
            disabled={recordingStatus.state !== "idle" && !isDictating}
            onClick={() => {
              if (isDictating) {
                void onStopRecording();
              } else if (onStartDictation) {
                onStartDictation();
              } else {
                onRecordClick();
              }
            }}
          >
            <Icon name="mic" />
            <span>{isDictating ? "Stop Dictation" : "Dictate"}</span>
            <kbd className="kbd-chip">Ctrl+Shift+D</kbd>
          </button>

          <button type="button" className="btn" onClick={onImportClick}>
            <Icon name="import" />
            <span>Import</span>
          </button>

          <button type="button" className="btn" onClick={onOpenExport}>
            <Icon name="export" />
            <span>Export</span>
          </button>

          {onOpenMemory && (
            <button
              type="button"
              className="quiet-tab"
              onClick={onOpenMemory}
            >
              <span>Memory</span>
              {pendingMemoryCards > 0 && (
                <span className="mono">({pendingMemoryCards})</span>
              )}
            </button>
          )}
        </div>
      </div>

      <div className="autodetect-toggle-row">
        <span>Auto-detect meetings</span>
        <button
          type="button"
          role="switch"
          className="autodetect-switch"
          aria-label="Auto-detect meetings"
          aria-checked={effectiveAutoMonitor}
          onClick={() => handleToggleAutoMonitor(!effectiveAutoMonitor)}
        >
          {effectiveAutoMonitor ? "On" : "Off"}
        </button>
      </div>

      {effectiveAutoMonitor && (
        <div className="autodetect-toggle-row">
          <label className="stream-choice-label">
            <input
              type="checkbox"
              checked={effectivePrefs.autoStartOnRuleMatch}
              aria-label="Auto-start on rule match"
              onChange={(e) =>
                handleUpdatePrefs({ autoStartOnRuleMatch: e.target.checked })
              }
            />
            <span>Auto-start on rule match</span>
          </label>
        </div>
      )}

      {recordingStatus.state === "idle" && matchedMeetingBanner && (
        <div
          className="autodetect-banner"
          role="status"
          aria-label="Meeting call detected"
        >
          <div className="field-stack">
            <strong>Meeting call detected</strong>
            <span className="field-label">
              {matchedMeetingBanner.matchedStream.displayName} ·{" "}
              {matchedMeetingBanner.ruleLabel}
            </span>
          </div>
          <div className="autodetect-banner-actions">
            {onStartDetectedMeeting && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={onStartDetectedMeeting}
              >
                Start &amp; Transcribe
              </button>
            )}
            {onDismissMeetingBanner && (
              <button
                type="button"
                className="quiet-tab"
                onClick={onDismissMeetingBanner}
              >
                Dismiss
              </button>
            )}
          </div>
        </div>
      )}

      {recordingStatus.state !== "idle" && (
        <LiveRecordingControlBar
          status={recordingStatus}
          activeModelLabel={activeModelLabel}
          capturePrefs={effectivePrefs}
          onUpdateCapturePrefs={handleUpdatePrefs}
          onPause={onPauseRecording}
          onResume={onResumeRecording}
          onStop={onStopRecording}
        />
      )}

      {recordingStatus.state === "idle" && showRecordingPopover && (
        <RecordingPopover
          workspaceId={activeWorkspaceId}
          proposal={recordingProposal}
          capturePrefs={effectivePrefs}
          onUpdateCapturePrefs={handleUpdatePrefs}
          onRefreshProposal={onRefreshRecordingProposal}
          onStartRecording={onStartRecording}
          onToggleSourceRule={onToggleSourceRule}
          onUpsertSourceRule={onUpsertSourceRule}
          onDeleteSourceRule={onDeleteSourceRule}
          onClose={onCloseRecordingPopover}
        />
      )}

      {showNewWorkspace && (
        <form
          className="field-inline"
          onSubmit={handleWorkspaceSubmit}
          aria-label="Create Workspace"
        >
          <label className="sr-only" htmlFor="vh-new-workspace-input">
            Workspace name
          </label>
          <input
            id="vh-new-workspace-input"
            className="text-input"
            type="text"
            placeholder="Workspace name"
            value={newWorkspaceName}
            onChange={(e) => setNewWorkspaceName(e.target.value)}
          />
          <button type="submit" className="btn btn-primary">
            Create
          </button>
        </form>
      )}

      {showRetention && (
        <RetentionPopover
          policies={retentionPolicies}
          onUpdatePolicy={onUpdateRetentionPolicy}
          onRunSweep={onRunRetentionSweep}
        />
      )}

      {showAppearance && (
        <AppearancePopover
          appearance={appearance}
          onChange={onUpdateAppearance}
        />
      )}

      <div className="search-toolbar-row">
        <div
          className="search-row"
          role="search"
          style={{ flex: "1 1 0", minWidth: 0 }}
        >
          <label className="sr-only" htmlFor="vh-archive-search">
            Search archive
          </label>
          <input
            ref={searchInputRef}
            id="vh-archive-search"
            className="quiet-search"
            type="search"
            placeholder="Search…"
            style={{ flex: "1 1 0", minWidth: 0, width: "auto" }}
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
          />
          <button
            type="button"
            className="quiet-tab mono"
            style={{ flexShrink: 0 }}
            aria-label="Open full-text search"
            title="Open full-text search (Ctrl+K)"
            onClick={onOpenSearchModal}
          >
            Ctrl+K
          </button>
        </div>

        <button
          type="button"
          className={`sort-trigger-btn${
            effectiveSortRules.length > 0 || effectiveViewMode === "sorted"
              ? " is-active"
              : ""
          }`}
          aria-expanded={showSortPopover}
          aria-label="Sort captures"
          onClick={() => setShowSortPopover((v) => !v)}
        >
          <Icon name="sort" />
          <span>Sort</span>
          {effectiveSortRules.length > 0 && (
            <span className="mono">({effectiveSortRules.length})</span>
          )}
        </button>
      </div>

      {effectiveSortRules.length > 0 && (
        <div className="sort-active-chips" aria-label="Active sort rules">
          {effectiveSortRules.map((rule, idx) => (
            <span key={`${rule.field}-${idx}`} className="sort-chip mono">
              {SORT_FIELD_LABELS[rule.field]}{" "}
              {rule.direction === "asc" ? "↑" : "↓"}
            </span>
          ))}
        </div>
      )}

      {showSortPopover && (
        <SortPopover
          sortRules={effectiveSortRules}
          onChangeSortRules={handleSortRulesChange}
          viewMode={effectiveViewMode}
          onChangeViewMode={handleViewModeChange}
          onClose={() => setShowSortPopover(false)}
        />
      )}

      <nav className="quiet-nav-strip" aria-label="Primary Areas">
        <button
          type="button"
          className="quiet-tab"
          aria-pressed={activeBucket === "All"}
          onClick={() => onSelectBucket("All")}
        >
          All
        </button>
        <button
          type="button"
          className="quiet-tab"
          aria-pressed={activeBucket === "Unsorted"}
          onClick={() => onSelectBucket("Unsorted")}
        >
          <span>Unsorted</span>
          {unsortedCount > 0 && (
            <span className="mono">({unsortedCount})</span>
          )}
        </button>
        {PRIMARY_AREAS.map((area) => (
          <button
            key={area}
            type="button"
            className="quiet-tab"
            aria-pressed={activeBucket === area}
            onClick={() => onSelectBucket(area)}
          >
            {area}
          </button>
        ))}
      </nav>

      {activeBucket === "Meetings" && (
        <div className="quiet-nav-strip" aria-label="Meetings sub-areas">
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={activeSubArea === "All"}
            onClick={() => onSelectSubArea("All")}
          >
            All
          </button>
          {MEETINGS_SUB_AREAS.map((sub) => (
            <button
              key={sub}
              type="button"
              className="quiet-tab"
              aria-pressed={activeSubArea === sub}
              onClick={() => onSelectSubArea(sub)}
            >
              {sub}
            </button>
          ))}
        </div>
      )}

      {workspaceTags.length > 0 && (
        <div className="quiet-nav-strip" role="group" aria-label="Tag filters">
          {workspaceTags.map((tag) => (
            <button
              key={tag}
              type="button"
              className="quiet-tab"
              aria-pressed={activeTag === tag}
              onClick={() => onToggleTagFilter(tag)}
            >
              #{tag}
            </button>
          ))}
        </div>
      )}

      {effectiveViewMode === "sorted" ? (
        <section className="quiet-group" aria-label="Sorted captures">
          <span className="quiet-group-label">Sorted list</span>
          {sortedFlatCaptures.length > 0 ? (
            <ul className="quiet-list">
              {sortedFlatCaptures.map((item) => (
                <ArchiveRow
                  key={item.id}
                  item={item}
                  isSelected={selectedCaptureId === item.id}
                  onSelect={onSelectCapture}
                  showExtendedMeta
                />
              ))}
            </ul>
          ) : (
            <span className="date-subgroup-label">No matching Captures</span>
          )}
        </section>
      ) : (
        <>
          {archive.pinned.length > 0 && (
            <section className="quiet-group" aria-label="Pinned">
              <span className="quiet-group-label">Pinned</span>
              <ul className="quiet-list">
                {archive.pinned.map((item) => (
                  <ArchiveRow
                    key={item.id}
                    item={item}
                    isSelected={selectedCaptureId === item.id}
                    onSelect={onSelectCapture}
                  />
                ))}
              </ul>
            </section>
          )}

          {archive.folders.length > 0 && (
            <section className="quiet-group" aria-label="Folders">
              <span className="quiet-group-label">Folders</span>
              <ul className="quiet-list">
                {archive.folders.map((folder) => {
                  const isExpanded = Boolean(expandedFolders[folder.name]);
                  return (
                    <li key={folder.name}>
                      <button
                        type="button"
                        className="quiet-row-btn"
                        aria-expanded={isExpanded}
                        onClick={() => toggleFolder(folder.name)}
                      >
                        <span className="quiet-row-title">
                          {isExpanded ? "▾" : "▸"} {folder.name}
                        </span>
                        <span className="quiet-row-meta mono">
                          {folder.captures.length}
                        </span>
                      </button>
                      {isExpanded && (
                        <ul className="quiet-list quiet-list-nested">
                          {folder.captures.map((item) => (
                            <ArchiveRow
                              key={item.id}
                              item={item}
                              isSelected={selectedCaptureId === item.id}
                              onSelect={onSelectCapture}
                            />
                          ))}
                        </ul>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          )}

          <section className="quiet-group" aria-label="History">
            <span className="quiet-group-label">History</span>
            {archive.historyGroups.length > 0 ? (
              archive.historyGroups.map((group) => (
                <div key={group.group} className="date-subgroup">
                  <span className="date-subgroup-label">{group.group}</span>
                  <ul className="quiet-list">
                    {group.captures.map((item) => (
                      <ArchiveRow
                        key={item.id}
                        item={item}
                        isSelected={selectedCaptureId === item.id}
                        onSelect={onSelectCapture}
                      />
                    ))}
                  </ul>
                </div>
              ))
            ) : totalVisibleCaptures === 0 ? (
              <span className="date-subgroup-label">No matching Captures</span>
            ) : null}
          </section>
        </>
      )}
    </aside>
  );
}
