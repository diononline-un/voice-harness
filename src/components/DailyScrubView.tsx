import React from "react";
import type {
  CommitmentItem,
  DailyScrubSnapshot,
  PreCallBrief,
  RitualKind,
} from "../types";
import { IconBrief, IconCalendar, IconMoon, IconRadio } from "./Icons";

export interface DailyScrubViewProps {
  scrub: DailyScrubSnapshot | null;
  allCommitments: CommitmentItem[];
  onOpenCapture: (captureId: string, jumpMs?: number) => void;
  onStartMeetingForEvent: (title: string) => void;
  onMarkCommitmentDone: (commitmentId: string) => Promise<void>;
  onDeferCommitment: (commitmentId: string) => Promise<void>;
  onPushCommitmentToCalendar?: (commitmentId: string) => Promise<void>;
  onOpenRitual?: (kind: RitualKind) => void;
  onRefresh: () => Promise<void>;
}

function formatHoursMinutes(ms: number): string {
  const totalMin = Math.max(0, Math.round(ms / 60_000));
  if (totalMin < 60) return `${totalMin}m`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

function formatShortDate(iso: string | null): string {
  if (!iso) return "No date";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return d.toLocaleDateString(undefined, { day: "2-digit", month: "short" });
}

function isOverdue(iso: string | null): boolean {
  if (!iso) return false;
  const ts = Date.parse(iso);
  return !Number.isNaN(ts) && ts < Date.now();
}

export function DailyScrubView({
  scrub,
  allCommitments,
  onOpenCapture,
  onStartMeetingForEvent,
  onMarkCommitmentDone,
  onDeferCommitment,
  onPushCommitmentToCalendar,
  onOpenRitual,
  onRefresh,
}: DailyScrubViewProps): React.ReactElement {
  const openCommitments = allCommitments.filter((c) => c.status === "open");
  const openIOwe = openCommitments.filter((c) => c.direction === "i_owe").length;
  const openTheyOwe = openCommitments.filter(
    (c) => c.direction === "they_owe"
  ).length;
  const dueItems = scrub?.dueTodayOrOverdue ?? [];
  const deferredItems = scrub?.recentlyDeferred ?? [];
  const dueIds = new Set(dueItems.map((c) => c.id));
  const uniqueDeferredItems = deferredItems.filter((c) => !dueIds.has(c.id));
  const preCallBriefs = scrub?.preCallBriefs ?? [];
  const recentRecaps = scrub?.yesterdayRecaps ?? [];

  const renderCommitmentRow = (item: CommitmentItem) => {
    const overdue = isOverdue(item.deadlineAt);
    return (
      <div key={item.id} className="vh-commitment-row">
        <div className="vh-commitment-main">
          <div className="vh-commitment-badges">
            <span
              className={`vh-dir-badge ${
                item.direction === "i_owe"
                  ? "is-i-owe"
                  : item.direction === "they_owe"
                    ? "is-they-owe"
                    : "is-mutual"
              }`}
            >
              {item.direction === "i_owe"
                ? "I owe"
                : item.direction === "they_owe"
                  ? "They owe"
                  : "Mutual"}
            </span>
            {item.ownerName && (
              <span className="vh-meta-fact">{item.ownerName}</span>
            )}
            {item.deadlineAt && (
              <span
                className={`vh-deadline-pill num ${overdue ? "is-overdue" : ""}`}
              >
                {overdue ? "Overdue · " : "Due "}
                {formatShortDate(item.deadlineAt)}
              </span>
            )}
            {item.timesDeferred > 0 && (
              <span className="vh-deferred-pill num">
                Deferred ×{item.timesDeferred}
              </span>
            )}
          </div>
          <p className="vh-commitment-text">{item.text}</p>
          {item.captureId && (
            <button
              type="button"
              className="vh-inline-link"
              onClick={() => onOpenCapture(item.captureId!, item.sourceMs)}
            >
              {item.captureTitle || "Open source note"}
            </button>
          )}
        </div>
        <div className="vh-commitment-actions">
          {onPushCommitmentToCalendar && (
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => void onPushCommitmentToCalendar(item.id)}
              title="Push deadline reminder to Calendar or .ics"
            >
              <IconCalendar size={12} />
              <span>Calendar</span>
            </button>
          )}
          <button
            type="button"
            className="vh-pill-btn"
            onClick={() => void onMarkCommitmentDone(item.id)}
          >
            Done
          </button>
          <button
            type="button"
            className="vh-ghost-pill"
            onClick={() => void onDeferCommitment(item.id)}
            title="Defer by 2 days"
          >
            Defer
          </button>
        </div>
      </div>
    );
  };

  return (
    <section className="vh-scrub-shell" aria-label="Daily Scrub">
      <header className="vh-scrub-header">
        <div>
          <div className="vh-scrub-title-row">
            <IconBrief size={18} />
            <h2>Daily Scrub</h2>
          </div>
          <p className="vh-muted-copy">
            Open commitments, carry-overs, and pre-call briefs.
          </p>
        </div>
        <div className="vh-inline-actions">
          {onOpenRitual && (
            <>
              <button
                type="button"
                className="vh-pill-btn"
                onClick={() => onOpenRitual("morning_braindump")}
              >
                Morning Braindump
              </button>
              <button
                type="button"
                className="vh-pill-btn"
                onClick={() => onOpenRitual("evening_shutdown")}
              >
                <IconMoon size={13} />
                <span>Evening Shutdown</span>
              </button>
            </>
          )}
          <button
            type="button"
            className="vh-ghost-pill"
            onClick={() => void onRefresh()}
          >
            Refresh
          </button>
        </div>
      </header>

      {/* Objective Meeting Time & Commitment Counters */}
      <div className="vh-roi-grid" aria-label="Workspace commitment summary">
        <div className="vh-roi-card">
          <span className="vh-micro-label">Meetings (7d)</span>
          <strong className="vh-roi-value num">
            {formatHoursMinutes(scrub?.totalMeetingMsLast7d ?? 0)}
          </strong>
        </div>
        <div className="vh-roi-card">
          <span className="vh-micro-label">I owe</span>
          <strong className="vh-roi-value num">{openIOwe}</strong>
        </div>
        <div className="vh-roi-card">
          <span className="vh-micro-label">They owe</span>
          <strong className="vh-roi-value num">{openTheyOwe}</strong>
        </div>
        <div className="vh-roi-card">
          <span className="vh-micro-label">Deferred items</span>
          <strong className="vh-roi-value num">{deferredItems.length}</strong>
        </div>
      </div>

      {/* Pre-Call Briefs (Granola silence-over-filler: omitted when no real history exists) */}
      {preCallBriefs.length > 0 && (
        <div className="vh-scrub-section">
          <h3 className="vh-setting-heading">Pre-Call Briefs</h3>
          <div className="vh-brief-grid">
            {preCallBriefs.map((brief: PreCallBrief, idx: number) => (
              <article key={brief.calendarEventId} className="vh-brief-card">
                <div className="vh-brief-card-top">
                  <div>
                    <span className="vh-meta-pill num">{brief.timeLabel}</span>
                    <h4 className="vh-brief-title">{brief.eventTitle}</h4>
                  </div>
                  <button
                    type="button"
                    className={
                      idx === 0
                        ? "vh-pill-btn vh-pill-btn-primary"
                        : "vh-pill-btn"
                    }
                    onClick={() => onStartMeetingForEvent(brief.eventTitle)}
                  >
                    <IconRadio size={13} />
                    <span>Record Meeting</span>
                  </button>
                </div>

                {brief.lastMeetingTitle && (
                  <div className="vh-brief-history">
                    <span className="vh-micro-label">Last call</span>
                    <p className="vh-muted-copy">
                      {brief.lastMeetingCaptureId ? (
                        <button
                          type="button"
                          className="vh-inline-link"
                          onClick={() =>
                            onOpenCapture(brief.lastMeetingCaptureId!)
                          }
                        >
                          {brief.lastMeetingTitle}
                        </button>
                      ) : (
                        brief.lastMeetingTitle
                      )}
                      {brief.lastMeetingSummary
                        ? ` — ${brief.lastMeetingSummary}`
                        : ""}
                    </p>
                  </div>
                )}

                {(brief.iOweItems.length > 0 ||
                  brief.theyOweItems.length > 0) && (
                  <div className="vh-brief-ledger">
                    {brief.iOweItems.map((c) => (
                      <div key={c.id} className="vh-brief-ledger-line">
                        <span className="vh-dir-badge is-i-owe">I owe</span>
                        <span>{c.text}</span>
                      </div>
                    ))}
                    {brief.theyOweItems.map((c) => (
                      <div key={c.id} className="vh-brief-ledger-line">
                        <span className="vh-dir-badge is-they-owe">
                          They owe
                        </span>
                        <span>{c.text}</span>
                      </div>
                    ))}
                  </div>
                )}
              </article>
            ))}
          </div>
        </div>
      )}

      {/* Due Today & Overdue */}
      <div className="vh-scrub-section">
        <h3 className="vh-setting-heading">Due Today &amp; Overdue</h3>
        {dueItems.length === 0 ? (
          <p className="vh-muted-copy">
            No commitments due today. All clear.
          </p>
        ) : (
          <div className="vh-commitment-list">
            {dueItems.map(renderCommitmentRow)}
          </div>
        )}
      </div>

      {/* Deferred / Slipped Tracker */}
      {uniqueDeferredItems.length > 0 && (
        <div className="vh-scrub-section">
          <h3 className="vh-setting-heading">
            Deferred Commitments
          </h3>
          <div className="vh-commitment-list">
            {uniqueDeferredItems.map(renderCommitmentRow)}
          </div>
        </div>
      )}

      {/* Recent Meeting Recaps */}
      {recentRecaps.length > 0 && (
        <div className="vh-scrub-section">
          <h3 className="vh-setting-heading">Recent Recaps</h3>
          <div className="vh-recap-list">
            {recentRecaps.map((rec) => (
              <button
                key={rec.captureId}
                type="button"
                className="vh-recap-row"
                onClick={() => onOpenCapture(rec.captureId)}
              >
                <div className="vh-recap-row-top">
                  <strong>{rec.title}</strong>
                  <span className="vh-meta-fact num">
                    {formatHoursMinutes(rec.durationMs)}
                    {rec.openCommitmentCount > 0
                      ? ` · ${rec.openCommitmentCount} open`
                      : ""}
                  </span>
                </div>
                <p className="vh-muted-copy">{rec.summaryExcerpt}</p>
              </button>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
