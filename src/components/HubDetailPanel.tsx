import React, { useEffect, useState } from "react";
import type {
  CaptureSummary,
  CommitmentDirection,
  CommitmentItem,
  PersonHubSummary,
  ProjectHubSummary,
  UpsertPersonInput,
  UpsertProjectInput,
} from "../types";
import { GlassSelect } from "./GlassSelect";
import { IconClose } from "./Icons";

export interface HubDetailPanelProps {
  project: ProjectHubSummary | null;
  person: PersonHubSummary | null;
  commitments: CommitmentItem[];
  capturesById: Record<string, CaptureSummary>;
  onClose: () => void;
  onOpenCapture: (captureId: string, jumpMs?: number) => void;
  onMarkCommitmentDone: (commitmentId: string) => Promise<void>;
  onDeferCommitment: (commitmentId: string) => Promise<void>;
  onAddCommitment: (params: {
    text: string;
    direction: CommitmentDirection;
    dueHint: string;
    projectId?: string | null;
    personId?: string | null;
    ownerName?: string | null;
  }) => Promise<void>;
  onUpdatePerson?: (input: UpsertPersonInput) => Promise<void>;
  onUpdateProject?: (input: UpsertProjectInput) => Promise<void>;
  onRefreshProjectBrief?: (projectId: string) => Promise<void>;
}

const DIRECTION_OPTIONS: ReadonlyArray<{
  value: CommitmentDirection;
  label: string;
}> = [
  { value: "i_owe", label: "I owe" },
  { value: "they_owe", label: "They owe" },
  { value: "mutual", label: "Mutual" },
];

type ProjectStatusOption = "active" | "on_hold" | "at_risk" | "completed";

const PROJECT_STATUS_OPTIONS: ReadonlyArray<{
  value: ProjectStatusOption;
  label: string;
}> = [
  { value: "active", label: "Active" },
  { value: "on_hold", label: "On hold" },
  { value: "at_risk", label: "At risk" },
  { value: "completed", label: "Completed" },
];

function normalizeProjectStatus(status: string | undefined): ProjectStatusOption {
  if (
    status === "active" ||
    status === "on_hold" ||
    status === "at_risk" ||
    status === "completed"
  ) {
    return status;
  }
  return "active";
}

function formatProjectStatusLabel(status: string): string {
  const match = PROJECT_STATUS_OPTIONS.find((opt) => opt.value === status);
  return match ? match.label : status;
}

function formatMinutes(ms: number): string {
  const mins = Math.max(0, Math.round(ms / 60_000));
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const rem = mins % 60;
  return rem > 0 ? `${h}h ${rem}m` : `${h}h`;
}

function formatDurationClock(ms: number): string {
  const totalSec = Math.max(0, Math.round(ms / 1000));
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

function formatTimelineDate(iso: string | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  const months = [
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
  return `${months[d.getUTCMonth()]} ${d.getUTCDate()}`;
}

export function HubDetailPanel({
  project,
  person,
  commitments,
  capturesById,
  onClose,
  onOpenCapture,
  onMarkCommitmentDone,
  onDeferCommitment,
  onAddCommitment,
  onUpdatePerson,
  onUpdateProject,
  onRefreshProjectBrief,
}: HubDetailPanelProps): React.ReactElement | null {
  const [newText, setNewText] = useState("");
  const [newDir, setNewDir] = useState<CommitmentDirection>("i_owe");
  const [newDue, setNewDue] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const [editing, setEditing] = useState(false);
  const [savingEdit, setSavingEdit] = useState(false);
  const [refreshingBrief, setRefreshingBrief] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  // Person edit drafts
  const [roleOrOrgDraft, setRoleOrOrgDraft] = useState("");
  const [emailDraft, setEmailDraft] = useState("");
  const [notesDraft, setNotesDraft] = useState("");

  // Project edit drafts
  const [statusDraft, setStatusDraft] = useState<ProjectStatusOption>("active");
  const [descriptionDraft, setDescriptionDraft] = useState("");
  const [rollingBriefDraft, setRollingBriefDraft] = useState("");

  const entityKey = project ? `prj:${project.id}` : person ? `per:${person.id}` : "";

  useEffect(() => {
    setEditing(false);
    setActionError(null);
  }, [entityKey]);

  if (!project && !person) return null;

  const isProject = Boolean(project);
  const title = project ? project.name : person!.name;
  const captureIds = project ? project.captureIds : person!.captureIds;
  const captureSet = new Set(captureIds);
  const meetingCount = project ? project.meetingCount : person!.meetingCount;
  const canEdit = isProject ? Boolean(onUpdateProject) : Boolean(onUpdatePerson);

  const relevantCommitments = commitments.filter((c) => {
    if (c.status !== "open") return false;
    if (project) {
      return (
        c.projectId === project.id ||
        c.projectName?.toLowerCase() === project.name.toLowerCase() ||
        (c.captureId !== null && captureSet.has(c.captureId))
      );
    }
    return (
      c.personId === person!.id ||
      c.personName?.toLowerCase() === person!.name.toLowerCase() ||
      (c.captureId !== null && captureSet.has(c.captureId))
    );
  });

  const handleToggleEdit = () => {
    setActionError(null);
    if (!editing) {
      if (project) {
        setStatusDraft(normalizeProjectStatus(project.status));
        setDescriptionDraft(project.description ?? "");
        setRollingBriefDraft(project.rollingBrief ?? "");
      } else if (person) {
        setRoleOrOrgDraft(person.roleOrOrg ?? "");
        setEmailDraft(person.email ?? "");
        setNotesDraft(person.notes ?? "");
      }
      setEditing(true);
    } else {
      setEditing(false);
    }
  };

  const handleSavePerson = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!person || !onUpdatePerson) return;
    setSavingEdit(true);
    setActionError(null);
    try {
      await onUpdatePerson({
        workspaceId: person.workspaceId,
        name: person.name,
        roleOrOrg: roleOrOrgDraft.trim(),
        email: emailDraft.trim() || null,
        notes: notesDraft,
      });
      setEditing(false);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not save person details.");
    } finally {
      setSavingEdit(false);
    }
  };

  const handleSaveProject = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!project || !onUpdateProject) return;
    setSavingEdit(true);
    setActionError(null);
    try {
      await onUpdateProject({
        workspaceId: project.workspaceId,
        name: project.name,
        status: statusDraft,
        description: descriptionDraft.trim(),
        rollingBrief: rollingBriefDraft,
      });
      setEditing(false);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not save project details.");
    } finally {
      setSavingEdit(false);
    }
  };

  const handleRefreshBrief = async () => {
    if (!project || !onRefreshProjectBrief) return;
    setRefreshingBrief(true);
    setActionError(null);
    try {
      await onRefreshProjectBrief(project.id);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not refresh rolling brief.");
    } finally {
      setRefreshingBrief(false);
    }
  };

  const handleMarkDone = async (commitmentId: string) => {
    setActionError(null);
    try {
      await onMarkCommitmentDone(commitmentId);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not mark commitment done.");
    }
  };

  const handleDefer = async (commitmentId: string) => {
    setActionError(null);
    try {
      await onDeferCommitment(commitmentId);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not defer commitment.");
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newText.trim()) return;
    setSubmitting(true);
    setActionError(null);
    try {
      await onAddCommitment({
        text: newText.trim(),
        direction: newDir,
        dueHint: newDue.trim(),
        projectId: project?.id ?? null,
        personId: person?.id ?? null,
        ownerName:
          newDir === "they_owe"
            ? person?.name || project?.personNames[0] || "Partner"
            : "You",
      });
      setNewText("");
      setNewDue("");
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not add commitment.");
    } finally {
      setSubmitting(false);
    }
  };

  const personMetaParts = person
    ? [person.roleOrOrg?.trim(), person.email?.trim()].filter(Boolean)
    : [];

  const linkedCaptures = captureIds
    .map((cid) => ({ id: cid, capture: capturesById[cid] ?? null }))
    .sort((a, b) => {
      const ta = a.capture?.recordedAt ?? "";
      const tb = b.capture?.recordedAt ?? "";
      return tb.localeCompare(ta);
    });

  const personTopics = person
    ? Array.from(
        new Set(
          linkedCaptures.flatMap((entry) => entry.capture?.tags ?? [])
        )
      ).slice(0, 12)
    : [];

  const participantNames = project?.personNames ?? [];
  const recurringTopics = project ? project.recurringTopics : personTopics;
  const totalMeetingMs = project
    ? project.totalMeetingMs
    : person!.totalMeetingMs;
  const openIOweCount = project
    ? project.openIOweCount
    : person!.openIOweCount;
  const openTheyOweCount = project
    ? project.openTheyOweCount
    : person!.openTheyOweCount;
  const deferredTotal = project
    ? project.deferredTotal
    : person!.deferredCount;

  return (
    <section
      className="vh-hub-workspace"
      aria-label={isProject ? `Project ${title}` : `Person ${title}`}
    >
      {/* Top workspace header bar */}
      <header className="vh-hub-workspace-header">
        <div className="vh-hub-workspace-identity">
          <div className="vh-hub-workspace-kicker">
            <span className="vh-micro-label">
              {isProject ? "Project Workspace" : "Person Workspace"}
            </span>
            {project?.status && (
              <span className="vh-meta-pill">
                {formatProjectStatusLabel(project.status)}
              </span>
            )}
            <span className="vh-meta-pill num">
              {meetingCount} {meetingCount === 1 ? "meeting" : "meetings"} ·{" "}
              {formatMinutes(totalMeetingMs)}
            </span>
          </div>
          <h3 className="vh-hub-workspace-title">{title}</h3>
          {person && !editing && personMetaParts.length > 0 && (
            <p className="vh-muted-copy">{personMetaParts.join(" · ")}</p>
          )}
          {project && !editing && project.description && (
            <p className="vh-muted-copy">{project.description}</p>
          )}
        </div>
        <div className="vh-inline-actions">
          {project && onRefreshProjectBrief && (
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => void handleRefreshBrief()}
              disabled={refreshingBrief}
            >
              {refreshingBrief ? "Refreshing…" : "Refresh Brief"}
            </button>
          )}
          {canEdit && (
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={handleToggleEdit}
              disabled={savingEdit}
            >
              {editing ? "Cancel" : "Edit"}
            </button>
          )}
          <button
            type="button"
            className="vh-icon-pill vh-icon-pill-sm"
            onClick={onClose}
            aria-label="Close hub detail"
            title="Close"
          >
            <IconClose size={14} />
          </button>
        </div>
      </header>

      {actionError && (
        <div className="vh-async-notice" role="alert">
          {actionError}
        </div>
      )}

      {editing && person && onUpdatePerson && (
        <form className="vh-hub-subblock vh-hub-workspace-edit" onSubmit={handleSavePerson}>
          <label className="vh-field-stack">
            <span className="vh-micro-label">Role / Org</span>
            <input
              type="text"
              className="vh-pill-input"
              value={roleOrOrgDraft}
              onChange={(e) => setRoleOrOrgDraft(e.target.value)}
              placeholder="e.g. Engineering Lead · Acme"
              aria-label="Role / Org"
            />
          </label>
          <label className="vh-field-stack">
            <span className="vh-micro-label">Email</span>
            <input
              type="email"
              className="vh-pill-input"
              value={emailDraft}
              onChange={(e) => setEmailDraft(e.target.value)}
              placeholder="name@example.com"
              aria-label="Email"
            />
          </label>
          <label className="vh-field-stack">
            <span className="vh-micro-label">Notes</span>
            <textarea
              className="vh-textarea"
              rows={3}
              value={notesDraft}
              onChange={(e) => setNotesDraft(e.target.value)}
              placeholder="Working style, preferences, background…"
              aria-label="Notes"
            />
          </label>
          <div className="vh-inline-actions">
            <button
              type="submit"
              className="vh-pill-btn vh-pill-btn-primary"
              disabled={savingEdit}
            >
              {savingEdit ? "Saving…" : "Save"}
            </button>
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => setEditing(false)}
              disabled={savingEdit}
            >
              Cancel
            </button>
          </div>
        </form>
      )}

      {editing && project && onUpdateProject && (
        <form className="vh-hub-subblock vh-hub-workspace-edit" onSubmit={handleSaveProject}>
          <div className="vh-field-stack">
            <span className="vh-micro-label">Status</span>
            <GlassSelect
              value={statusDraft}
              options={PROJECT_STATUS_OPTIONS}
              ariaLabel="Project status"
              onChange={setStatusDraft}
            />
          </div>
          <label className="vh-field-stack">
            <span className="vh-micro-label">Description</span>
            <input
              type="text"
              className="vh-pill-input"
              value={descriptionDraft}
              onChange={(e) => setDescriptionDraft(e.target.value)}
              placeholder="Concise project scope…"
              aria-label="Description"
            />
          </label>
          <label className="vh-field-stack">
            <span className="vh-micro-label">Rolling Brief</span>
            <textarea
              className="vh-textarea"
              rows={4}
              value={rollingBriefDraft}
              onChange={(e) => setRollingBriefDraft(e.target.value)}
              placeholder="Current status, recent decisions, open items…"
              aria-label="Rolling Brief"
            />
          </label>
          <div className="vh-inline-actions">
            <button
              type="submit"
              className="vh-pill-btn vh-pill-btn-primary"
              disabled={savingEdit}
            >
              {savingEdit ? "Saving…" : "Save"}
            </button>
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => setEditing(false)}
              disabled={savingEdit}
            >
              Cancel
            </button>
          </div>
        </form>
      )}

      {/* Responsive 2-column workspace canvas */}
      <div className="vh-hub-workspace-grid">
        {/* Left column: Rolling Brief / Person Notes + Linked Notes Timeline */}
        <div className="vh-hub-workspace-col vh-hub-workspace-main">
          {project && !editing && (
            <div className="vh-hub-workspace-section vh-hub-subblock">
              <span className="vh-micro-label">Rolling Brief</span>
              {project.rollingBrief?.trim() ? (
                <p className="vh-hub-brief-copy" style={{ whiteSpace: "pre-wrap" }}>
                  {project.rollingBrief}
                </p>
              ) : (
                <p className="vh-muted-copy">
                  No rolling brief yet. Use Refresh Brief or Edit to summarize recent decisions and open threads.
                </p>
              )}
            </div>
          )}

          {person && !editing && (
            <div className="vh-hub-workspace-section vh-hub-subblock">
              <span className="vh-micro-label">Person Notes</span>
              {person.notes?.trim() ? (
                <p className="vh-hub-brief-copy" style={{ whiteSpace: "pre-wrap" }}>
                  {person.notes}
                </p>
              ) : (
                <p className="vh-muted-copy">
                  No notes recorded yet. Click Edit to capture background, preferences, or context.
                </p>
              )}
            </div>
          )}

          {project?.asyncCandidateNotice && (
            <div className="vh-async-notice" role="note">
              <strong>Meeting cadence note:</strong>{" "}
              {project.asyncCandidateNotice}
            </div>
          )}

          {/* Linked Notes Timeline */}
          <div className="vh-hub-workspace-section vh-hub-subblock">
            <span className="vh-micro-label">
              Linked Notes ({linkedCaptures.length})
            </span>
            {linkedCaptures.length === 0 ? (
              <p className="vh-muted-copy">
                {isProject
                  ? "No notes linked yet. Drag a note onto this project in the sidebar or select it from the note header."
                  : "No meetings or notes linked to this person yet."}
              </p>
            ) : (
              <div className="vh-hub-timeline">
                {linkedCaptures.map(({ id: cid, capture: cap }) => (
                  <button
                    key={cid}
                    type="button"
                    className="vh-hub-timeline-item"
                    onClick={() => onOpenCapture(cid)}
                  >
                    <span className="vh-hub-timeline-date num">
                      {formatTimelineDate(cap?.recordedAt)}
                    </span>
                    <span className="vh-hub-timeline-title">
                      {cap?.title ?? cid}
                    </span>
                    <span className="vh-hub-timeline-duration num">
                      {cap ? formatDurationClock(cap.durationMs) : "—"}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>

        {/* Right column: Open Debts & Commitments + Participants / Recurring Topics */}
        <div className="vh-hub-workspace-col vh-hub-workspace-side">
          <div className="vh-hub-workspace-section vh-hub-subblock">
            <div className="vh-hub-section-head">
              <span className="vh-micro-label">
                Open Debts &amp; Commitments ({relevantCommitments.length})
              </span>
              <div className="vh-hub-metrics-row">
                <span className="vh-dir-badge is-i-owe num">
                  I owe: {openIOweCount}
                </span>
                <span className="vh-dir-badge is-they-owe num">
                  They owe: {openTheyOweCount}
                </span>
                {deferredTotal > 0 && (
                  <span className="vh-deferred-pill num">
                    Deferred: {deferredTotal}
                  </span>
                )}
              </div>
            </div>

            {relevantCommitments.length === 0 ? (
              <p className="vh-muted-copy">No open commitments tracked yet.</p>
            ) : (
              <div className="vh-commitment-list">
                {relevantCommitments.map((c) => (
                  <div key={c.id} className="vh-commitment-row">
                    <div className="vh-commitment-main">
                      <div className="vh-commitment-badges">
                        <span
                          className={`vh-dir-badge ${
                            c.direction === "i_owe"
                              ? "is-i-owe"
                              : c.direction === "they_owe"
                                ? "is-they-owe"
                                : "is-mutual"
                          }`}
                        >
                          {c.direction === "i_owe"
                            ? "I owe"
                            : c.direction === "they_owe"
                              ? "They owe"
                              : "Mutual"}
                        </span>
                        {c.deadlineAt && (
                          <span className="vh-deadline-pill num">
                            Due {c.deadlineAt.slice(0, 10)}
                          </span>
                        )}
                        {c.timesDeferred > 0 && (
                          <span className="vh-deferred-pill num">
                            Deferred ×{c.timesDeferred}
                          </span>
                        )}
                      </div>
                      <p className="vh-commitment-text">{c.text}</p>
                    </div>
                    <div className="vh-commitment-actions">
                      <button
                        type="button"
                        className="vh-pill-btn"
                        onClick={() => void handleMarkDone(c.id)}
                      >
                        Done
                      </button>
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        onClick={() => void handleDefer(c.id)}
                      >
                        Defer
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}

            <form className="vh-hub-add-form" onSubmit={handleSubmit}>
              <GlassSelect
                value={newDir}
                options={DIRECTION_OPTIONS}
                ariaLabel="Commitment direction"
                onChange={setNewDir}
              />
              <input
                type="text"
                className="vh-pill-input"
                placeholder="Add commitment (e.g. Send proposal by Thursday)"
                value={newText}
                onChange={(e) => setNewText(e.target.value)}
                aria-label="New commitment text"
              />
              <input
                type="text"
                className="vh-pill-input vh-due-input"
                placeholder="Due (e.g. tomorrow / Fri)"
                value={newDue}
                onChange={(e) => setNewDue(e.target.value)}
                aria-label="Commitment due hint"
              />
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={submitting || !newText.trim()}
              >
                Add
              </button>
            </form>
          </div>

          {(participantNames.length > 0 || recurringTopics.length > 0) && (
            <div className="vh-hub-workspace-section vh-hub-subblock">
              {participantNames.length > 0 && (
                <div className="vh-hub-topics-row">
                  <span className="vh-micro-label">Participants</span>
                  {participantNames.map((name) => (
                    <span key={name} className="vh-meta-pill">
                      {name}
                    </span>
                  ))}
                </div>
              )}
              {recurringTopics.length > 0 && (
                <div className="vh-hub-topics-row">
                  <span className="vh-micro-label">Recurring topics</span>
                  {recurringTopics.map((topic) => (
                    <span key={topic} className="vh-meta-pill">
                      #{topic}
                    </span>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
