import React, { useState } from "react";
import type {
  CaptureSummary,
  CommitmentDirection,
  CommitmentItem,
  PersonHubSummary,
  ProjectHubSummary,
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
}

const DIRECTION_OPTIONS: ReadonlyArray<{
  value: CommitmentDirection;
  label: string;
}> = [
  { value: "i_owe", label: "I owe" },
  { value: "they_owe", label: "They owe" },
  { value: "mutual", label: "Mutual" },
];

function formatMinutes(ms: number): string {
  const mins = Math.max(0, Math.round(ms / 60_000));
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const rem = mins % 60;
  return rem > 0 ? `${h}h ${rem}m` : `${h}h`;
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
}: HubDetailPanelProps): React.ReactElement | null {
  const [newText, setNewText] = useState("");
  const [newDir, setNewDir] = useState<CommitmentDirection>("i_owe");
  const [newDue, setNewDue] = useState("");
  const [submitting, setSubmitting] = useState(false);

  if (!project && !person) return null;

  const isProject = Boolean(project);
  const title = project ? project.name : person!.name;
  const captureIds = project ? project.captureIds : person!.captureIds;
  const captureSet = new Set(captureIds);
  const meetingCount = project ? project.meetingCount : person!.meetingCount;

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

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newText.trim()) return;
    setSubmitting(true);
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
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <section
      className="vh-hub-detail-card"
      aria-label={isProject ? `Project ${title}` : `Person ${title}`}
    >
      <header className="vh-hub-detail-header">
        <div>
          <span className="vh-micro-label">
            {isProject ? "Project" : "Person"}
          </span>
          <h3 className="vh-hub-detail-title">{title}</h3>
          {person?.roleOrOrg && (
            <p className="vh-muted-copy">
              {person.roleOrOrg}
              {person.email ? ` · ${person.email}` : ""}
            </p>
          )}
          {project?.description && (
            <p className="vh-muted-copy">{project.description}</p>
          )}
        </div>
        <button
          type="button"
          className="vh-icon-pill vh-icon-pill-sm"
          onClick={onClose}
          aria-label="Close hub detail"
          title="Close"
        >
          <IconClose size={14} />
        </button>
      </header>

      <div className="vh-hub-metrics-row">
        <span className="vh-meta-pill num">
          {meetingCount} {meetingCount === 1 ? "meeting" : "meetings"} ·{" "}
          {formatMinutes(
            project ? project.totalMeetingMs : person!.totalMeetingMs
          )}
        </span>
        <span className="vh-dir-badge is-i-owe num">
          I owe: {project ? project.openIOweCount : person!.openIOweCount}
        </span>
        <span className="vh-dir-badge is-they-owe num">
          They owe:{" "}
          {project ? project.openTheyOweCount : person!.openTheyOweCount}
        </span>
        {(project ? project.deferredTotal : person!.deferredCount) > 0 && (
          <span className="vh-deferred-pill num">
            Deferred: {project ? project.deferredTotal : person!.deferredCount}
          </span>
        )}
      </div>

      {project?.asyncCandidateNotice && (
        <div className="vh-async-notice" role="note">
          <strong>Meeting cadence note:</strong> {project.asyncCandidateNotice}
        </div>
      )}

      {project && project.recurringTopics.length > 0 && (
        <div className="vh-hub-topics-row">
          <span className="vh-micro-label">Recurring topics</span>
          {project.recurringTopics.map((topic) => (
            <span key={topic} className="vh-meta-pill">
              #{topic}
            </span>
          ))}
        </div>
      )}

      {/* Open Commitments for this Project or Person */}
      <div className="vh-hub-subblock">
        <span className="vh-micro-label">
          Open Commitments ({relevantCommitments.length})
        </span>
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
                    onClick={() => void onMarkCommitmentDone(c.id)}
                  >
                    Done
                  </button>
                  <button
                    type="button"
                    className="vh-ghost-pill"
                    onClick={() => void onDeferCommitment(c.id)}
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

      {/* Linked Meetings / Notes */}
      {captureIds.length > 0 && (
        <div className="vh-hub-subblock">
          <span className="vh-micro-label">
            Linked Notes ({captureIds.length})
          </span>
          <div className="vh-hub-capture-chips">
            {captureIds.map((cid) => {
              const cap = capturesById[cid];
              return (
                <button
                  key={cid}
                  type="button"
                  className="vh-pill-btn"
                  onClick={() => onOpenCapture(cid)}
                >
                  {cap?.title ?? cid}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </section>
  );
}
