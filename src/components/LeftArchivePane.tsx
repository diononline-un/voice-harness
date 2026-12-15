import React, { useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type AppearanceState,
  type Area,
  type AreaRetentionPolicy,
  type CaptureSummary,
  type CompanionEngineState,
  type GroupedArchiveView,
  type PrimaryBucket,
  type RecordingSessionStatus,
  type RecordingSetupProposal,
  type RetentionSweepReport,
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
}

function ArchiveRow({
  item,
  isSelected,
  onSelect,
}: {
  item: CaptureSummary;
  isSelected: boolean;
  onSelect: (id: string) => void;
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
        <span className="quiet-row-meta mono">
          {formatDurationMs(item.durationMs)}
        </span>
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
}: LeftArchivePaneProps): React.ReactElement {
  const [showAppearance, setShowAppearance] = useState(false);
  const [showRetention, setShowRetention] = useState(false);
  const [showNewWorkspace, setShowNewWorkspace] = useState(false);
  const [newWorkspaceName, setNewWorkspaceName] = useState("");
  const [expandedFolders, setExpandedFolders] = useState<Record<string, boolean>>(
    {}
  );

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

  return (
    <aside className="vh-pane-left" aria-label="Archive and navigation">
      <div className="quiet-header-row">
        <div className="field-inline">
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
            className="quiet-tab"
            aria-expanded={showNewWorkspace}
            aria-label="New Workspace"
            title="New Workspace"
            onClick={() => setShowNewWorkspace((v) => !v)}
          >
            + New Workspace
          </button>
        </div>

        <div className="field-inline">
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
          <button
            type="button"
            className="quiet-tab"
            onClick={onOpenExport}
          >
            Export
          </button>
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
          <button
            type="button"
            className="btn"
            onClick={onImportClick}
          >
            <Icon name="import" />
            <span>Import</span>
          </button>
          <button
            type="button"
            className="btn btn-primary"
            aria-expanded={
              recordingStatus.state === "idle"
                ? showRecordingPopover
                : undefined
            }
            onClick={onRecordClick}
          >
            <Icon name="mic" />
            <span>Record</span>
          </button>
        </div>
      </div>

      {recordingStatus.state !== "idle" && (
        <LiveRecordingControlBar
          status={recordingStatus}
          onPause={onPauseRecording}
          onResume={onResumeRecording}
          onStop={onStopRecording}
        />
      )}

      {recordingStatus.state === "idle" && showRecordingPopover && (
        <RecordingPopover
          workspaceId={activeWorkspaceId}
          proposal={recordingProposal}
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

      <div className="search-row" role="search">
        <label className="sr-only" htmlFor="vh-archive-search">
          Search archive
        </label>
        <input
          ref={searchInputRef}
          id="vh-archive-search"
          className="quiet-search"
          type="search"
          placeholder="Search…"
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
        />
        <button
          type="button"
          className="quiet-tab mono"
          aria-label="Open full-text search"
          title="Open full-text search (Ctrl+K)"
          onClick={onOpenSearchModal}
        >
          Ctrl+K
        </button>
      </div>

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
    </aside>
  );
}
