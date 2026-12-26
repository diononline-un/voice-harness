import React, { useMemo, useState } from "react";
import type {
  CaptureDetail,
  CaptureSortRule,
  CaptureSummary,
  GroupedArchiveView,
  WorkspaceSummary,
} from "../types";
import { IconFolder, IconPlus, IconSearch, IconTag, IconUsers } from "./Icons";
import { SortPopover } from "./SortPopover";

export type SidebarTreeMode = "files" | "topics" | "people";

export interface MinimalSidebarProps {
  workspaces: WorkspaceSummary[];
  activeWorkspaceId: string;
  archive: GroupedArchiveView | null;
  activeCaptureId: string | null;
  activeCapture: CaptureDetail | null;
  knownSpeakersByCapture: Record<string, string[]>;
  customFolders: string[];
  sortRules: CaptureSortRule[];
  onSelectCapture: (captureId: string) => void;
  onSelectWorkspace: (workspaceId: string) => void;
  onCreateWorkspace: (name: string) => Promise<void>;
  onCreateCustomFolder: (folderPath: string) => void;
  onChangeSortRules: (rules: CaptureSortRule[]) => void;
  onOpenSearch: () => void;
  onOpenImport: () => void;
}

function formatDurationShort(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${String(rem).padStart(2, "0")}`;
}

function collectAllCaptures(archive: GroupedArchiveView | null): CaptureSummary[] {
  if (!archive) return [];
  const seen = new Set<string>();
  const out: CaptureSummary[] = [];
  const pushList = (items: CaptureSummary[]) => {
    for (const item of items) {
      if (!seen.has(item.id)) {
        seen.add(item.id);
        out.push(item);
      }
    }
  };
  pushList(archive.pinned);
  for (const g of archive.historyGroups) pushList(g.captures);
  for (const f of archive.folders) pushList(f.captures);
  return out;
}

export function MinimalSidebar({
  workspaces,
  activeWorkspaceId,
  archive,
  activeCaptureId,
  activeCapture,
  knownSpeakersByCapture,
  customFolders,
  sortRules,
  onSelectCapture,
  onSelectWorkspace,
  onCreateWorkspace,
  onCreateCustomFolder,
  onChangeSortRules,
  onOpenSearch,
  onOpenImport,
}: MinimalSidebarProps): React.ReactElement {
  const [treeMode, setTreeMode] = useState<SidebarTreeMode>("files");
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [addingFolder, setAddingFolder] = useState(false);
  const [newFolderInput, setNewFolderInput] = useState("");
  const [addingWs, setAddingWs] = useState(false);
  const [newWsName, setNewWsName] = useState("");
  const [sortOpen, setSortOpen] = useState(false);
  const [sortViewMode, setSortViewMode] = useState<"grouped" | "sorted">("grouped");

  const allCaptures = useMemo(() => collectAllCaptures(archive), [archive]);

  const toggleGroup = (key: string) =>
    setCollapsedGroups((prev) => ({ ...prev, [key]: !prev[key] }));

  // 1. Obsidian-style File Tree: Top-level areas/buckets (Work, Private, Freelance/custom) -> projects -> Unsorted
  const fileTree = useMemo(() => {
    const groups = new Map<string, Map<string, CaptureSummary[]>>();
    const ensure = (root: string, sub: string) => {
      if (!groups.has(root)) groups.set(root, new Map());
      const subMap = groups.get(root)!;
      if (!subMap.has(sub)) subMap.set(sub, []);
      return subMap.get(sub)!;
    };

    // Seed custom user folders so newly created folders appear immediately.
    for (const cf of customFolders) {
      const parts = cf
        .split("/")
        .map((p) => p.trim())
        .filter(Boolean);
      if (parts.length >= 2) {
        ensure(parts[0], parts.slice(1).join(" / "));
      } else if (parts.length === 1) {
        ensure(parts[0], "General");
      }
    }

    const unsorted: CaptureSummary[] = [];
    for (const cap of allCaptures) {
      if (cap.area === "Unsorted" && !cap.folder && !cap.subArea) {
        unsorted.push(cap);
        continue;
      }
      let root = cap.subArea || (cap.area === "Journal" ? "Private" : "Work");
      let project = cap.folder || cap.area;
      if (cap.folder && cap.folder.includes("/")) {
        const parts = cap.folder
          .split("/")
          .map((p) => p.trim())
          .filter(Boolean);
        if (parts.length >= 2) {
          root = parts[0];
          project = parts.slice(1).join(" / ");
        }
      }
      ensure(root, project).push(cap);
    }

    return {
      roots: Array.from(groups.entries()).map(([rootName, subMap]) => ({
        rootName,
        projects: Array.from(subMap.entries()).map(([projectName, items]) => ({
          projectName,
          items,
        })),
      })),
      unsorted,
    };
  }, [allCaptures, customFolders]);

  // 2. Topic / Label Tree
  const topicTree = useMemo(() => {
    const byTag = new Map<string, CaptureSummary[]>();
    const untagged: CaptureSummary[] = [];
    for (const cap of allCaptures) {
      if (cap.tags.length === 0) {
        untagged.push(cap);
        continue;
      }
      for (const tag of cap.tags) {
        if (!byTag.has(tag)) byTag.set(tag, []);
        byTag.get(tag)!.push(cap);
      }
    }
    const sorted = Array.from(byTag.entries()).sort((a, b) => b[1].length - a[1].length);
    if (untagged.length > 0) sorted.push(["untagged", untagged]);
    return sorted;
  }, [allCaptures]);

  // 3. People / Relationship Tree
  const peopleTree = useMemo(() => {
    const byPerson = new Map<string, CaptureSummary[]>();
    for (const cap of allCaptures) {
      let names = knownSpeakersByCapture[cap.id] ?? [];
      if (activeCapture && activeCapture.id === cap.id && activeCapture.speakers.length > 0) {
        names = activeCapture.speakers
          .filter((s) => !s.isSelf)
          .map((s) => s.name);
      }
      if (names.length === 0) {
        // Infer recurring series or solo note cleanly when speaker roster isn't loaded yet.
        const fallback =
          cap.captureKind === "Capture-Meeting" ? "Meeting Participants" : "Solo Notes";
        if (!byPerson.has(fallback)) byPerson.set(fallback, []);
        byPerson.get(fallback)!.push(cap);
      } else {
        for (const name of names) {
          const clean = name.trim();
          if (!clean) continue;
          if (!byPerson.has(clean)) byPerson.set(clean, []);
          byPerson.get(clean)!.push(cap);
        }
      }
    }
    return Array.from(byPerson.entries()).sort((a, b) => b[1].length - a[1].length);
  }, [allCaptures, knownSpeakersByCapture, activeCapture]);

  const renderCaptureRow = (cap: CaptureSummary) => {
    const isActive = cap.id === activeCaptureId;
    return (
      <button
        key={cap.id}
        type="button"
        className={`vh-tree-item ${isActive ? "is-active" : ""}`}
        onClick={() => onSelectCapture(cap.id)}
      >
        <span className="vh-tree-item-title">{cap.title}</span>
        <span className="vh-tree-item-meta num">
          {formatDurationShort(cap.durationMs)}
        </span>
      </button>
    );
  };

  return (
    <aside className="vh-minimal-sidebar" aria-label="Library navigation">
      <div className="vh-sidebar-top">
        <div className="vh-ws-row">
          <select
            className="vh-pill-select"
            aria-label="Workspace"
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
            className="vh-icon-pill"
            onClick={() => setAddingWs((v) => !v)}
            aria-label="New workspace"
            title="New workspace"
          >
            <IconPlus size={14} />
          </button>
        </div>

        {addingWs && (
          <form
            className="vh-inline-add"
            onSubmit={async (e) => {
              e.preventDefault();
              if (!newWsName.trim()) return;
              await onCreateWorkspace(newWsName.trim());
              setNewWsName("");
              setAddingWs(false);
            }}
          >
            <input
              type="text"
              className="vh-pill-input"
              placeholder="Workspace name..."
              value={newWsName}
              onChange={(e) => setNewWsName(e.target.value)}
              autoFocus
            />
            <button type="submit" className="vh-pill-btn vh-pill-btn-primary">
              Add
            </button>
          </form>
        )}

        <div className="vh-sidebar-tools">
          <button
            type="button"
            className="vh-search-pill"
            onClick={onOpenSearch}
          >
            <IconSearch size={14} />
            <span>Search…</span>
            <kbd>⌘K</kbd>
          </button>
          <div className="vh-sort-wrap">
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => setSortOpen((v) => !v)}
              aria-expanded={sortOpen}
              aria-label="Sort captures"
            >
              Sort{sortRules.length > 0 ? ` (${sortRules.length})` : ""}
            </button>
            {sortOpen && (
              <div className="vh-sort-dropdown">
                <SortPopover
                  sortRules={sortRules}
                  onChangeSortRules={onChangeSortRules}
                  viewMode={sortViewMode}
                  onChangeViewMode={setSortViewMode}
                  onClose={() => setSortOpen(false)}
                />
              </div>
            )}
          </div>
        </div>

        <div
          className="vh-view-switcher"
          role="tablist"
          aria-label="Library view mode"
        >
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "files"}
            className={`vh-seg-pill ${treeMode === "files" ? "is-active" : ""}`}
            onClick={() => setTreeMode("files")}
          >
            <IconFolder size={13} />
            <span>Files</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "topics"}
            className={`vh-seg-pill ${treeMode === "topics" ? "is-active" : ""}`}
            onClick={() => setTreeMode("topics")}
          >
            <IconTag size={13} />
            <span>Topics</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "people"}
            className={`vh-seg-pill ${treeMode === "people" ? "is-active" : ""}`}
            onClick={() => setTreeMode("people")}
          >
            <IconUsers size={13} />
            <span>People</span>
          </button>
        </div>
      </div>

      <div className="vh-tree-scroll">
        {treeMode === "files" && (
          <div className="vh-tree-section">
            <div className="vh-tree-actions-row">
              <button
                type="button"
                className="vh-ghost-pill"
                onClick={() => setAddingFolder((v) => !v)}
              >
                + Folder
              </button>
              <button
                type="button"
                className="vh-ghost-pill"
                onClick={onOpenImport}
              >
                + Import audio
              </button>
            </div>

            {addingFolder && (
              <form
                className="vh-inline-add"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!newFolderInput.trim()) return;
                  onCreateCustomFolder(newFolderInput.trim());
                  setNewFolderInput("");
                  setAddingFolder(false);
                }}
              >
                <input
                  type="text"
                  className="vh-pill-input"
                  placeholder="e.g. Selbstständigkeit/Kunde A"
                  value={newFolderInput}
                  onChange={(e) => setNewFolderInput(e.target.value)}
                  autoFocus
                />
                <button type="submit" className="vh-pill-btn vh-pill-btn-primary">
                  Save
                </button>
              </form>
            )}

            {fileTree.roots.map(({ rootName, projects }) => {
              const rootKey = `root:${rootName}`;
              const isCollapsed = Boolean(collapsedGroups[rootKey]);
              return (
                <div key={rootKey} className="vh-tree-branch">
                  <button
                    type="button"
                    className="vh-tree-root-btn"
                    onClick={() => toggleGroup(rootKey)}
                    aria-expanded={!isCollapsed}
                  >
                    <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                    <span>{rootName}</span>
                  </button>
                  {!isCollapsed && (
                    <div className="vh-tree-children">
                      {projects.map(({ projectName, items }) => {
                        const subKey = `sub:${rootName}/${projectName}`;
                        const subCollapsed = Boolean(collapsedGroups[subKey]);
                        return (
                          <div key={subKey} className="vh-tree-subbranch">
                            <button
                              type="button"
                              className="vh-tree-folder-btn"
                              onClick={() => toggleGroup(subKey)}
                              aria-expanded={!subCollapsed}
                            >
                              <span className="vh-chevron">
                                {subCollapsed ? "▸" : "▾"}
                              </span>
                              <span className="vh-tree-folder-name">{projectName}</span>
                              <span className="vh-tree-count num">{items.length}</span>
                            </button>
                            {!subCollapsed && (
                              <div className="vh-tree-leaf-list">
                                {items.map(renderCaptureRow)}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}

            {fileTree.unsorted.length > 0 && (
              <div className="vh-tree-branch">
                <div className="vh-tree-root-label">
                  <span>Unsorted</span>
                  <span className="vh-tree-count num">
                    {fileTree.unsorted.length}
                  </span>
                </div>
                <div className="vh-tree-leaf-list">
                  {fileTree.unsorted.map(renderCaptureRow)}
                </div>
              </div>
            )}
          </div>
        )}

        {treeMode === "topics" && (
          <div className="vh-tree-section">
            {topicTree.map(([tag, items]) => {
              const key = `tag:${tag}`;
              const isCollapsed = Boolean(collapsedGroups[key]);
              return (
                <div key={key} className="vh-tree-branch">
                  <button
                    type="button"
                    className="vh-tree-folder-btn"
                    onClick={() => toggleGroup(key)}
                    aria-expanded={!isCollapsed}
                  >
                    <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                    <span className="vh-tree-folder-name">#{tag}</span>
                    <span className="vh-tree-count num">{items.length}</span>
                  </button>
                  {!isCollapsed && (
                    <div className="vh-tree-leaf-list">
                      {items.map(renderCaptureRow)}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {treeMode === "people" && (
          <div className="vh-tree-section">
            {peopleTree.map(([person, items]) => {
              const key = `person:${person}`;
              const isCollapsed = Boolean(collapsedGroups[key]);
              return (
                <div key={key} className="vh-tree-branch">
                  <button
                    type="button"
                    className="vh-tree-folder-btn"
                    onClick={() => toggleGroup(key)}
                    aria-expanded={!isCollapsed}
                  >
                    <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                    <span className="vh-tree-folder-name">{person}</span>
                    <span className="vh-tree-count num">{items.length}</span>
                  </button>
                  {!isCollapsed && (
                    <div className="vh-tree-leaf-list">
                      {items.map(renderCaptureRow)}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {allCaptures.length === 0 && (
          <div className="vh-empty-hint">
            No recordings yet. Hit Instant Record to capture your first note.
          </div>
        )}
      </div>
    </aside>
  );
}
