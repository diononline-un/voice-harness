import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  CaptureDetail,
  CaptureSortRule,
  CaptureSummary,
  GroupedArchiveView,
  PersonHubSummary,
  ProjectHubSummary,
  WorkspaceHubSnapshot,
} from "../types";
import {
  Icon,
  IconFolder,
  IconLayers,
  IconPanelLeft,
  IconSearch,
  IconTag,
  IconTrash,
  IconUsers,
} from "./Icons";
import { SortPopover } from "./SortPopover";

export type SidebarTreeMode = "files" | "projects" | "persons" | "topics";

export interface MinimalSidebarProps {
  archive: GroupedArchiveView | null;
  hub?: WorkspaceHubSnapshot | null;
  activeCaptureId: string | null;
  activeCapture: CaptureDetail | null;
  selectedProjectId?: string | null;
  selectedPersonId?: string | null;
  knownSpeakersByCapture: Record<string, string[]>;
  customFolders: string[];
  sortRules: CaptureSortRule[];
  widthPx: number;
  onResizeWidth: (nextPx: number) => void;
  onCollapse: () => void;
  onSelectCapture: (captureId: string) => void;
  onSelectProject?: (project: ProjectHubSummary) => void;
  onSelectPerson?: (person: PersonHubSummary) => void;
  onCreateProject?: (name: string) => Promise<void>;
  onQuickCreateProject?: (name: string) => Promise<void>;
  onQuickCreatePerson?: (name: string) => Promise<void>;
  onCreateCustomFolder: (folderPath: string) => void;
  onChangeSortRules: (rules: CaptureSortRule[]) => void;
  onOpenSearch: () => void;
  onOpenImport: () => void;
  workspaceTags?: string[];
  onQuickAttachTag?: (captureId: string, tag: string) => Promise<void>;
  onQuickLinkProject?: (captureId: string, projectId: string) => Promise<void>;
  onQuickMoveToFolder?: (captureId: string, folderName: string) => Promise<void>;
  onQuickTogglePin?: (captureId: string, nextPinned: boolean) => Promise<void>;
  onQuickDeleteCapture?: (captureId: string, title: string) => void;
  onQuickAutoTag?: (captureId: string) => Promise<void>;
}

function formatDurationShort(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${String(rem).padStart(2, "0")}`;
}

function formatMinutesShort(ms: number): string {
  const m = Math.max(0, Math.round(ms / 60_000));
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  const rem = m % 60;
  return rem > 0 ? `${h}h ${rem}m` : `${h}h`;
}

function isMacPlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  return /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent || "");
}

function collectAllCaptures(archive: GroupedArchiveView | null): CaptureSummary[] {
  if (!archive) return [];
  if (archive.sortedCaptures && archive.sortedCaptures.length > 0) {
    return archive.sortedCaptures;
  }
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
  archive,
  hub = null,
  activeCaptureId,
  activeCapture,
  selectedProjectId = null,
  selectedPersonId = null,
  knownSpeakersByCapture,
  customFolders,
  sortRules,
  widthPx,
  onResizeWidth,
  onCollapse,
  onSelectCapture,
  onSelectProject,
  onSelectPerson,
  onCreateProject,
  onQuickCreateProject,
  onQuickCreatePerson,
  onCreateCustomFolder,
  onChangeSortRules,
  onOpenSearch,
  onOpenImport,
  workspaceTags,
  onQuickAttachTag,
  onQuickLinkProject,
  onQuickMoveToFolder,
  onQuickTogglePin,
  onQuickDeleteCapture,
  onQuickAutoTag,
}: MinimalSidebarProps): React.ReactElement {
  const [treeMode, setTreeMode] = useState<SidebarTreeMode>("files");
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [addingFolder, setAddingFolder] = useState(false);
  const [newFolderInput, setNewFolderInput] = useState("");
  const [addingProject, setAddingProject] = useState(false);
  const [newProjectInput, setNewProjectInput] = useState("");
  const [creatingProject, setCreatingProject] = useState(false);
  const [addingPerson, setAddingPerson] = useState(false);
  const [newPersonInput, setNewPersonInput] = useState("");
  const [creatingPerson, setCreatingPerson] = useState(false);
  const createProjectHandler = onQuickCreateProject ?? onCreateProject;
  const projectSubmitLabel =
    onCreateProject && !onQuickCreateProject ? "Save" : "Add";
  const [sortOpen, setSortOpen] = useState(false);
  const [sortViewMode, setSortViewMode] = useState<"grouped" | "sorted">("grouped");
  const [dragging, setDragging] = useState(false);
  const [draggingCaptureId, setDraggingCaptureId] = useState<string | null>(null);
  const [dropTargetKey, setDropTargetKey] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    captureId: string;
    x: number;
    y: number;
  } | null>(null);
  const [contextTagInput, setContextTagInput] = useState("");
  const [contextBusy, setContextBusy] = useState(false);
  const sortWrapRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!sortOpen) return;
    const onDown = (e: MouseEvent) => {
      if (sortWrapRef.current && !sortWrapRef.current.contains(e.target as Node)) {
        setSortOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSortOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [sortOpen]);

  useEffect(() => {
    if (!contextMenu) return;
    const onDown = (e: MouseEvent) => {
      if (
        contextMenuRef.current &&
        !contextMenuRef.current.contains(e.target as Node)
      ) {
        setContextMenu(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setContextMenu(null);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [contextMenu]);

  const handleResizePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = widthPx;
    setDragging(true);
    const onMove = (ev: PointerEvent) => {
      const next = Math.max(220, Math.min(460, Math.round(startW + (ev.clientX - startX))));
      onResizeWidth(next);
    };
    const onUp = () => {
      setDragging(false);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const allCaptures = useMemo(() => collectAllCaptures(archive), [archive]);
  const capturesById = useMemo(() => {
    const map: Record<string, CaptureSummary> = {};
    for (const c of allCaptures) map[c.id] = c;
    return map;
  }, [allCaptures]);

  const toggleGroup = (key: string) =>
    setCollapsedGroups((prev) => ({ ...prev, [key]: !prev[key] }));

  const fileTree = useMemo(() => {
    const groups = new Map<string, Map<string, CaptureSummary[]>>();
    const directItems = new Map<string, CaptureSummary[]>();

    const ensureProject = (root: string, sub: string) => {
      if (!groups.has(root)) groups.set(root, new Map());
      const subMap = groups.get(root)!;
      if (!subMap.has(sub)) subMap.set(sub, []);
      return subMap.get(sub)!;
    };

    for (const cf of customFolders) {
      const parts = cf
        .split("/")
        .map((p) => p.trim())
        .filter(Boolean);
      if (parts.length >= 2) {
        ensureProject(parts[0], parts.slice(1).join(" / "));
      } else if (parts.length === 1) {
        if (!groups.has(parts[0])) groups.set(parts[0], new Map());
      }
    }

    const unsorted: CaptureSummary[] = [];
    for (const cap of allCaptures) {
      if (cap.area === "Unsorted" && !cap.folder && !cap.subArea) {
        unsorted.push(cap);
        continue;
      }

      let root =
        cap.subArea === "Private" || cap.area === "Journal"
          ? "Private"
          : cap.subArea && cap.subArea !== "Professional"
            ? cap.subArea
            : "Work";
      let project = cap.folder;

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

      if (project) {
        ensureProject(root, project).push(cap);
      } else {
        if (!groups.has(root)) groups.set(root, new Map());
        if (!directItems.has(root)) directItems.set(root, []);
        directItems.get(root)!.push(cap);
      }
    }

    const roots = Array.from(groups.entries())
      .map(([rootName, subMap]) => ({
        rootName,
        direct: directItems.get(rootName) ?? [],
        projects: Array.from(subMap.entries()).map(([projectName, items]) => ({
          projectName,
          items,
        })),
      }))
      .filter(
        (r) =>
          r.direct.length > 0 ||
          r.projects.length > 0 ||
          customFolders.some((cf) => cf.split("/")[0]?.trim() === r.rootName)
      );

    return { roots, unsorted };
  }, [allCaptures, customFolders]);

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

  const peopleFallbackTree = useMemo(() => {
    const byPerson = new Map<string, CaptureSummary[]>();
    for (const cap of allCaptures) {
      let names = knownSpeakersByCapture[cap.id] ?? cap.speakerNames ?? [];
      if (activeCapture && activeCapture.id === cap.id && activeCapture.speakers.length > 0) {
        names = activeCapture.speakers.filter((s) => !s.isSelf).map((s) => s.name);
      }
      if (names.length === 0) {
        const fallback =
          cap.captureKind === "Capture-Meeting" ? "Unassigned Meetings" : "Solo Notes";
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

  const shortcutLabel = isMacPlatform() ? "⌘K" : "Ctrl+K";

  const availableWorkspaceTags = useMemo(() => {
    if (workspaceTags !== undefined) return workspaceTags;
    const set = new Set<string>();
    for (const c of allCaptures) {
      for (const t of c.tags) {
        if (t.trim()) set.add(t.trim());
      }
    }
    return Array.from(set).sort();
  }, [workspaceTags, allCaptures]);

  const contextMenuCapture = contextMenu
    ? capturesById[contextMenu.captureId] ?? null
    : null;

  const contextMenuPos = useMemo(() => {
    if (!contextMenu) return null;
    const menuWidth = 264;
    const menuHeight = 360;
    const pad = 12;
    const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
    const vh = typeof window !== "undefined" ? window.innerHeight : 800;
    const left = Math.max(pad, Math.min(contextMenu.x, vw - menuWidth - pad));
    const top = Math.max(pad, Math.min(contextMenu.y, vh - menuHeight - pad));
    return { left, top };
  }, [contextMenu]);

  const extractDroppedCaptureId = (e: React.DragEvent): string | null => {
    const raw = e.dataTransfer?.getData("text/plain")?.trim();
    return raw || draggingCaptureId;
  };

  const makeFolderDropHandlers = (dropKey: string, folderName: string) => ({
    onDragOver: (e: React.DragEvent) => {
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
      if (dropTargetKey !== dropKey) setDropTargetKey(dropKey);
    },
    onDragLeave: () => {
      setDropTargetKey((prev) => (prev === dropKey ? null : prev));
    },
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      const capId = extractDroppedCaptureId(e);
      setDropTargetKey(null);
      setDraggingCaptureId(null);
      if (capId && onQuickMoveToFolder) {
        void onQuickMoveToFolder(capId, folderName);
      }
    },
  });

  const makeProjectDropHandlers = (dropKey: string, projectId: string) => ({
    onDragOver: (e: React.DragEvent) => {
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
      if (dropTargetKey !== dropKey) setDropTargetKey(dropKey);
    },
    onDragLeave: () => {
      setDropTargetKey((prev) => (prev === dropKey ? null : prev));
    },
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      const capId = extractDroppedCaptureId(e);
      setDropTargetKey(null);
      setDraggingCaptureId(null);
      if (capId && onQuickLinkProject) {
        void onQuickLinkProject(capId, projectId);
      }
    },
  });

  const renderCaptureRow = (cap: CaptureSummary) => {
    const isActive = cap.id === activeCaptureId;
    const isBeingDragged = cap.id === draggingCaptureId;
    return (
      <button
        key={cap.id}
        type="button"
        draggable
        className={`vh-tree-item ${isActive ? "is-active" : ""} ${
          isBeingDragged ? "is-dragging" : ""
        }`}
        onClick={() => onSelectCapture(cap.id)}
        onDragStart={(e) => {
          setDraggingCaptureId(cap.id);
          if (e.dataTransfer) {
            e.dataTransfer.setData("text/plain", cap.id);
            e.dataTransfer.effectAllowed = "move";
          }
        }}
        onDragEnd={() => {
          setDraggingCaptureId(null);
          setDropTargetKey(null);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          setContextTagInput("");
          setContextMenu({
            captureId: cap.id,
            x: e.clientX,
            y: e.clientY,
          });
        }}
        title={cap.title}
      >
        <span className="vh-tree-item-title">{cap.title}</span>
        <span className="vh-tree-item-meta num">
          {formatDurationShort(cap.durationMs)}
        </span>
      </button>
    );
  };

  return (
    <aside
      className={`vh-minimal-sidebar ${dragging ? "is-resizing" : ""}`}
      style={{ width: `${widthPx}px` }}
      aria-label="Library navigation"
    >
      <div className="vh-sidebar-top">
        <div className="vh-sidebar-tools">
          <button
            type="button"
            className="vh-search-pill"
            onClick={onOpenSearch}
          >
            <IconSearch size={14} />
            <span>Search…</span>
            <kbd>{shortcutLabel}</kbd>
          </button>

          <div ref={sortWrapRef} className="vh-sort-wrap">
            <button
              type="button"
              className={`vh-icon-pill vh-icon-pill-text ${
                sortOpen || sortRules.length > 0 ? "is-active" : ""
              }`}
              onClick={() => setSortOpen((v) => !v)}
              aria-expanded={sortOpen}
              aria-label="Sort captures"
            >
              Sort{sortRules.length > 0 ? ` · ${sortRules.length}` : ""}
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

          <button
            type="button"
            className="vh-icon-pill"
            onClick={onCollapse}
            aria-label="Collapse sidebar"
            title="Hide sidebar (Ctrl+\)"
          >
            <IconPanelLeft size={14} />
          </button>
        </div>

        <div
          className="vh-view-switcher vh-view-switcher-4"
          role="tablist"
          aria-label="Library view mode"
        >
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "files"}
            className={`vh-seg-pill ${treeMode === "files" ? "is-active" : ""}`}
            onClick={() => {
              setTreeMode("files");
              setSortViewMode("grouped");
            }}
          >
            <IconFolder size={13} />
            <span>Files</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "projects"}
            className={`vh-seg-pill ${treeMode === "projects" ? "is-active" : ""}`}
            onClick={() => {
              setTreeMode("projects");
              setSortViewMode("grouped");
            }}
          >
            <IconLayers size={13} />
            <span>Projects</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "persons"}
            className={`vh-seg-pill ${treeMode === "persons" ? "is-active" : ""}`}
            onClick={() => {
              setTreeMode("persons");
              setSortViewMode("grouped");
            }}
          >
            <IconUsers size={13} />
            <span>Persons</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={treeMode === "topics"}
            className={`vh-seg-pill ${treeMode === "topics" ? "is-active" : ""}`}
            onClick={() => {
              setTreeMode("topics");
              setSortViewMode("grouped");
            }}
          >
            <IconTag size={13} />
            <span>Topics</span>
          </button>
        </div>
      </div>

      <div className="vh-tree-scroll">
        {sortViewMode === "sorted" ? (
          <div className="vh-tree-section">
            <div className="vh-tree-root-label">
              <span>All Notes (Sorted)</span>
              <span className="vh-tree-count num">{allCaptures.length}</span>
            </div>
            <div className="vh-tree-flat-list">
              {allCaptures.map(renderCaptureRow)}
            </div>
          </div>
        ) : treeMode === "files" ? (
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
                  onKeyDown={(e) => {
                    if (e.key === "Escape") setAddingFolder(false);
                  }}
                  autoFocus
                />
                <button type="submit" className="vh-pill-btn vh-pill-btn-primary">
                  Save
                </button>
              </form>
            )}

            {fileTree.roots.map(({ rootName, direct, projects }) => {
              const rootKey = `root:${rootName}`;
              const isCollapsed = Boolean(collapsedGroups[rootKey]);
              return (
                <div key={rootKey} className="vh-tree-branch">
                  <button
                    type="button"
                    className={`vh-tree-root-btn ${
                      dropTargetKey === rootKey ? "is-drop-target" : ""
                    }`}
                    onClick={() => toggleGroup(rootKey)}
                    aria-expanded={!isCollapsed}
                    {...makeFolderDropHandlers(rootKey, rootName)}
                  >
                    <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                    <span>{rootName}</span>
                  </button>
                  {!isCollapsed && (
                    <div className="vh-tree-children">
                      {direct.map(renderCaptureRow)}
                      {projects.map(({ projectName, items }) => {
                        const subKey = `sub:${rootName}/${projectName}`;
                        const subCollapsed = Boolean(collapsedGroups[subKey]);
                        const targetFolderName =
                          rootName === "Work"
                            ? projectName
                            : `${rootName}/${projectName}`;
                        return (
                          <div key={subKey} className="vh-tree-subbranch">
                            <button
                              type="button"
                              className={`vh-tree-folder-btn ${
                                dropTargetKey === subKey ? "is-drop-target" : ""
                              }`}
                              onClick={() => toggleGroup(subKey)}
                              aria-expanded={!subCollapsed}
                              {...makeFolderDropHandlers(
                                subKey,
                                targetFolderName
                              )}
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
                <button
                  type="button"
                  className={`vh-tree-root-btn ${
                    dropTargetKey === "root:Unsorted" ? "is-drop-target" : ""
                  }`}
                  onClick={() => toggleGroup("root:Unsorted")}
                  aria-expanded={!collapsedGroups["root:Unsorted"]}
                  {...makeFolderDropHandlers("root:Unsorted", "Unsorted")}
                >
                  <span className="vh-chevron">
                    {collapsedGroups["root:Unsorted"] ? "▸" : "▾"}
                  </span>
                  <span className="vh-tree-folder-name">Unsorted</span>
                  <span className="vh-tree-count num">
                    {fileTree.unsorted.length}
                  </span>
                </button>
                {!collapsedGroups["root:Unsorted"] && (
                  <div className="vh-tree-leaf-list">
                    {fileTree.unsorted.map(renderCaptureRow)}
                  </div>
                )}
              </div>
            )}
          </div>
        ) : treeMode === "projects" ? (
          <div className="vh-tree-section">
            {createProjectHandler && (
              <div className="vh-tree-actions-row">
                <button
                  type="button"
                  className="vh-ghost-pill"
                  onClick={() => setAddingProject((v) => !v)}
                >
                  + Project
                </button>
              </div>
            )}

            {addingProject && createProjectHandler && (
              <form
                className="vh-inline-add"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const trimmed = newProjectInput.trim();
                  if (!trimmed || creatingProject) return;
                  setCreatingProject(true);
                  try {
                    await createProjectHandler(trimmed);
                    setNewProjectInput("");
                    setAddingProject(false);
                  } catch {
                    // Caller surfaces toast/error state
                  } finally {
                    setCreatingProject(false);
                  }
                }}
              >
                <input
                  type="text"
                  className="vh-pill-input"
                  placeholder="Project / topic cluster…"
                  aria-label="New project name"
                  value={newProjectInput}
                  onChange={(e) => setNewProjectInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") {
                      setAddingProject(false);
                      setNewProjectInput("");
                    }
                  }}
                  autoFocus
                />
                <button
                  type="submit"
                  className="vh-pill-btn vh-pill-btn-primary"
                  disabled={creatingProject || !newProjectInput.trim()}
                >
                  {projectSubmitLabel}
                </button>
              </form>
            )}

            {(hub?.projects ?? []).length === 0 ? (
              <div className="vh-empty-hint">
                No project clusters yet. Create a project or file notes into a folder to track time and commitments.
              </div>
            ) : (
              (hub?.projects ?? []).map((proj) => {
                const key = `prj:${proj.id}`;
                const isCollapsed = Boolean(collapsedGroups[key]);
                const openTotal = proj.openIOweCount + proj.openTheyOweCount;
                const linked = proj.captureIds
                  .map((id) => capturesById[id])
                  .filter((c): c is CaptureSummary => Boolean(c));
                return (
                  <div key={proj.id} className="vh-tree-branch">
                    <button
                      type="button"
                      className={`vh-tree-folder-btn ${
                        selectedProjectId === proj.id ? "is-selected" : ""
                      } ${dropTargetKey === key ? "is-drop-target" : ""}`}
                      onClick={() => {
                        onSelectProject?.(proj);
                        toggleGroup(key);
                      }}
                      aria-expanded={!isCollapsed}
                      {...makeProjectDropHandlers(key, proj.id)}
                    >
                      <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                      <span className="vh-tree-folder-name">{proj.name}</span>
                      <span className="vh-tree-count num">
                        {formatMinutesShort(proj.totalMeetingMs)}
                        {openTotal > 0 ? ` · ${openTotal}` : ""}
                      </span>
                    </button>
                    {!isCollapsed && linked.length > 0 && (
                      <div className="vh-tree-leaf-list">
                        {linked.map(renderCaptureRow)}
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </div>
        ) : treeMode === "persons" ? (
          <div className="vh-tree-section">
            {onQuickCreatePerson && (
              <div className="vh-tree-actions-row">
                <button
                  type="button"
                  className="vh-ghost-pill"
                  onClick={() => setAddingPerson((v) => !v)}
                >
                  + Person
                </button>
              </div>
            )}

            {addingPerson && onQuickCreatePerson && (
              <form
                className="vh-inline-add"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const trimmed = newPersonInput.trim();
                  if (!trimmed || creatingPerson) return;
                  setCreatingPerson(true);
                  try {
                    await onQuickCreatePerson(trimmed);
                    setNewPersonInput("");
                    setAddingPerson(false);
                  } catch {
                    // Caller surfaces toast/error state
                  } finally {
                    setCreatingPerson(false);
                  }
                }}
              >
                <input
                  type="text"
                  className="vh-pill-input"
                  placeholder="Person name…"
                  aria-label="New person name"
                  value={newPersonInput}
                  onChange={(e) => setNewPersonInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") {
                      setAddingPerson(false);
                      setNewPersonInput("");
                    }
                  }}
                  autoFocus
                />
                <button
                  type="submit"
                  className="vh-pill-btn vh-pill-btn-primary"
                  disabled={creatingPerson || !newPersonInput.trim()}
                >
                  Add
                </button>
              </form>
            )}

            {hub && hub.persons.length > 0 ? (
              hub.persons.map((person) => {
                const key = `person:${person.id}`;
                const isCollapsed = Boolean(collapsedGroups[key]);
                const openTotal = person.openIOweCount + person.openTheyOweCount;
                const linked = person.captureIds
                  .map((id) => capturesById[id])
                  .filter((c): c is CaptureSummary => Boolean(c));
                return (
                  <div key={person.id} className="vh-tree-branch">
                    <button
                      type="button"
                      className={`vh-tree-folder-btn ${
                        selectedPersonId === person.id ? "is-selected" : ""
                      }`}
                      onClick={() => {
                        onSelectPerson?.(person);
                        toggleGroup(key);
                      }}
                      aria-expanded={!isCollapsed}
                    >
                      <span className="vh-chevron">{isCollapsed ? "▸" : "▾"}</span>
                      <span className="vh-tree-folder-name">{person.name}</span>
                      <span className="vh-tree-count num">
                        {formatMinutesShort(person.totalMeetingMs)}
                        {openTotal > 0 ? ` · ${openTotal}` : ""}
                      </span>
                    </button>
                    {!isCollapsed && linked.length > 0 && (
                      <div className="vh-tree-leaf-list">
                        {linked.map(renderCaptureRow)}
                      </div>
                    )}
                  </div>
                );
              })
            ) : (
              peopleFallbackTree.map(([person, items]) => {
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
              })
            )}
          </div>
        ) : (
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

        {allCaptures.length === 0 && (
          <div className="vh-empty-hint">
            No recordings yet. Start Dictate or Record Meeting to capture your first note.
          </div>
        )}
      </div>

      {contextMenu && contextMenuCapture && contextMenuPos && (
        <div
          ref={contextMenuRef}
          className="vh-context-menu"
          role="menu"
          aria-label="Note actions"
          style={{
            position: "fixed",
            left: `${contextMenuPos.left}px`,
            top: `${contextMenuPos.top}px`,
          }}
        >
          <div className="vh-context-menu-header">
            <span className="vh-context-menu-title">
              {contextMenuCapture.title}
            </span>
          </div>

          <button
            type="button"
            role="menuitem"
            className="vh-context-menu-item"
            disabled={contextBusy || !onQuickAutoTag}
            onClick={async () => {
              if (!onQuickAutoTag) return;
              setContextBusy(true);
              try {
                await onQuickAutoTag(contextMenuCapture.id);
                setContextMenu(null);
              } catch {
                // Caller surfaces toast/error state
              } finally {
                setContextBusy(false);
              }
            }}
          >
            <Icon name="spark" />
            <span>Auto-Tag &amp; Classify</span>
          </button>

          <button
            type="button"
            role="menuitem"
            className="vh-context-menu-item"
            disabled={contextBusy || !onQuickTogglePin}
            onClick={async () => {
              if (!onQuickTogglePin) return;
              setContextBusy(true);
              try {
                await onQuickTogglePin(
                  contextMenuCapture.id,
                  !contextMenuCapture.pinned
                );
                setContextMenu(null);
              } catch {
                // Caller surfaces toast/error state
              } finally {
                setContextBusy(false);
              }
            }}
          >
            <Icon name="pin" />
            <span>{contextMenuCapture.pinned ? "Unpin" : "Pin"}</span>
          </button>

          <div className="vh-context-menu-divider" />

          <div className="vh-context-menu-section">
            <span className="vh-micro-label">Tags</span>
            {availableWorkspaceTags.length > 0 && (
              <div className="vh-context-menu-tags">
                {availableWorkspaceTags.slice(0, 12).map((tag) => {
                  const attached = contextMenuCapture.tags.includes(tag);
                  return (
                    <button
                      key={tag}
                      type="button"
                      className={`vh-context-tag-pill ${
                        attached ? "is-active" : ""
                      }`}
                      disabled={contextBusy || !onQuickAttachTag}
                      onClick={async () => {
                        if (!onQuickAttachTag) return;
                        setContextBusy(true);
                        try {
                          await onQuickAttachTag(contextMenuCapture.id, tag);
                          setContextMenu(null);
                        } catch {
                          // Caller surfaces toast/error state
                        } finally {
                          setContextBusy(false);
                        }
                      }}
                    >
                      #{tag}
                    </button>
                  );
                })}
              </div>
            )}
            <form
              className="vh-context-tag-form"
              onSubmit={async (e) => {
                e.preventDefault();
                const trimmed = contextTagInput.trim();
                if (!trimmed || contextBusy || !onQuickAttachTag) return;
                setContextBusy(true);
                try {
                  await onQuickAttachTag(contextMenuCapture.id, trimmed);
                  setContextTagInput("");
                  setContextMenu(null);
                } catch {
                  // Caller surfaces toast/error state
                } finally {
                  setContextBusy(false);
                }
              }}
            >
              <input
                type="text"
                className="vh-pill-input"
                placeholder="New tag…"
                aria-label="New tag"
                value={contextTagInput}
                onChange={(e) => setContextTagInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    e.stopPropagation();
                    setContextMenu(null);
                  }
                }}
              />
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={
                  contextBusy || !contextTagInput.trim() || !onQuickAttachTag
                }
              >
                Add
              </button>
            </form>
          </div>

          {(hub?.projects ?? []).length > 0 && (
            <>
              <div className="vh-context-menu-divider" />
              <div className="vh-context-menu-section">
                <span className="vh-micro-label">Move to Project</span>
                <div className="vh-context-menu-projects">
                  {(hub?.projects ?? []).map((proj) => {
                    const isLinked = proj.captureIds.includes(
                      contextMenuCapture.id
                    );
                    return (
                      <button
                        key={proj.id}
                        type="button"
                        role="menuitem"
                        className={`vh-context-menu-item ${
                          isLinked ? "is-active" : ""
                        }`}
                        disabled={contextBusy || !onQuickLinkProject}
                        onClick={async () => {
                          if (!onQuickLinkProject) return;
                          setContextBusy(true);
                          try {
                            await onQuickLinkProject(
                              contextMenuCapture.id,
                              proj.id
                            );
                            setContextMenu(null);
                          } catch {
                            // Caller surfaces toast/error state
                          } finally {
                            setContextBusy(false);
                          }
                        }}
                      >
                        <IconLayers size={13} />
                        <span>{proj.name}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            </>
          )}

          <div className="vh-context-menu-divider" />

          <button
            type="button"
            role="menuitem"
            className="vh-context-menu-item is-danger"
            disabled={contextBusy || !onQuickDeleteCapture}
            onClick={() => {
              if (!onQuickDeleteCapture) return;
              const { id, title } = contextMenuCapture;
              setContextMenu(null);
              onQuickDeleteCapture(id, title);
            }}
          >
            <IconTrash size={14} />
            <span>Delete Note</span>
          </button>
        </div>
      )}

      {/* Draggable resize handle */}
      <div
        className="vh-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize sidebar"
        onPointerDown={handleResizePointerDown}
        onDoubleClick={() => onResizeWidth(300)}
        title="Drag to resize sidebar (double-click to reset)"
      />
    </aside>
  );
}

