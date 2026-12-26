import React, { useMemo, useState } from "react";
import type {
  CaptureSummary,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
} from "../types";

export type CalendarRangeMode = "5d" | "7d" | "month";

export interface MinimalCalendarViewProps {
  snapshot: UpcomingCalendarSnapshot | null;
  recentCaptures: CaptureSummary[];
  onPrepareEvent: (event: UpcomingCalendarEvent) => Promise<void>;
  onSelectCapture: (captureId: string) => void;
  onRefresh: (horizonDays: number) => Promise<void>;
  onOpenCalendarSettings: () => void;
  onQuickAddIcsUrl: (url: string) => Promise<void>;
}

function sameDayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate()
  ).padStart(2, "0")}`;
}

export function MinimalCalendarView({
  snapshot,
  recentCaptures,
  onPrepareEvent,
  onSelectCapture,
  onRefresh,
  onOpenCalendarSettings,
  onQuickAddIcsUrl,
}: MinimalCalendarViewProps): React.ReactElement {
  const [range, setRange] = useState<CalendarRangeMode>("5d");
  const [collapsed, setCollapsed] = useState(false);
  const [quickUrl, setQuickUrl] = useState("");
  const [busy, setBusy] = useState(false);

  const hasSources = (snapshot?.sources.length ?? 0) > 0;
  const events = snapshot?.events ?? [];

  const switchRange = async (next: CalendarRangeMode) => {
    setRange(next);
    const days = next === "5d" ? 5 : next === "7d" ? 7 : 31;
    await onRefresh(days);
  };

  const dayColumns = useMemo(() => {
    const count = range === "5d" ? 5 : range === "7d" ? 7 : 28;
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const cols: { key: string; weekday: string; dayNum: number; isToday: boolean; events: UpcomingCalendarEvent[] }[] = [];
    for (let i = 0; i < count; i += 1) {
      const d = new Date(today.getTime() + i * 86_400_000);
      const key = sameDayKey(d);
      cols.push({
        key,
        weekday: d.toLocaleDateString(undefined, { weekday: "short" }),
        dayNum: d.getDate(),
        isToday: i === 0,
        events: events.filter((ev) => {
          const parsed = new Date(ev.startsAt);
          return !Number.isNaN(parsed.getTime()) && sameDayKey(parsed) === key;
        }),
      });
    }
    return cols;
  }, [range, events]);

  // Last 5 recorded meetings/notes -> highlighted current/next -> following fadeout
  const pastFive = useMemo(
    () =>
      recentCaptures
        .filter((c) => c.captureKind === "Capture-Meeting" || c.area === "Meetings")
        .slice(0, 5),
    [recentCaptures]
  );

  const currentOrNext = events[0] ?? null;
  const following = events.slice(1, 9);

  if (!hasSources && events.length === 0) {
    return (
      <section className="vh-calendar-shell" aria-label="Calendar">
        <div className="vh-glass-card vh-calendar-empty">
          <div className="vh-calendar-empty-head">
            <div>
              <h2>Calendar</h2>
              <p className="vh-muted-copy">
                Connect any ICS subscription (<code>webcal://</code> or <code>.ics</code>) to see meetings and auto-suggest speaker names from invitees.
              </p>
            </div>
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => setCollapsed((v) => !v)}
            >
              {collapsed ? "Expand" : "Collapse"}
            </button>
          </div>
          {!collapsed && (
            <form
              className="vh-quick-ics-form"
              onSubmit={async (e) => {
                e.preventDefault();
                if (!quickUrl.trim()) return;
                setBusy(true);
                try {
                  await onQuickAddIcsUrl(quickUrl.trim());
                  setQuickUrl("");
                } finally {
                  setBusy(false);
                }
              }}
            >
              <input
                type="url"
                className="vh-pill-input"
                placeholder="https://… or webcal://… calendar feed URL"
                value={quickUrl}
                onChange={(e) => setQuickUrl(e.target.value)}
                aria-label="ICS feed URL"
              />
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={busy || !quickUrl.trim()}
              >
                {busy ? "Connecting…" : "Connect ICS"}
              </button>
              <button
                type="button"
                className="vh-pill-btn"
                onClick={onOpenCalendarSettings}
              >
                Import .ics file
              </button>
            </form>
          )}
        </div>
      </section>
    );
  }

  return (
    <section
      className={`vh-calendar-shell ${range === "month" ? "is-wide" : ""}`}
      aria-label="Calendar"
    >
      <div className="vh-calendar-header">
        <div className="vh-cal-range-pills" role="group" aria-label="Calendar range">
          {(["5d", "7d", "month"] as const).map((m) => (
            <button
              key={m}
              type="button"
              className={`vh-seg-pill ${range === m ? "is-active" : ""}`}
              onClick={() => void switchRange(m)}
            >
              {m === "5d" ? "5 Days" : m === "7d" ? "7 Days" : "Month"}
            </button>
          ))}
        </div>
        <div className="vh-cal-header-actions">
          <button
            type="button"
            className="vh-ghost-pill"
            onClick={() => void switchRange(range)}
          >
            Sync
          </button>
          <button
            type="button"
            className="vh-ghost-pill"
            onClick={onOpenCalendarSettings}
          >
            Feeds ({snapshot?.sources.length ?? 0})
          </button>
        </div>
      </div>

      <div className={`vh-cal-grid vh-cal-grid-${range}`}>
        {dayColumns.map((col) => (
          <div
            key={col.key}
            className={`vh-cal-cell ${col.isToday ? "is-today" : ""}`}
          >
            <div className="vh-cal-cell-head">
              <span className="vh-cal-weekday">{col.weekday}</span>
              <span className="vh-cal-daynum num">{col.dayNum}</span>
            </div>
            <div className="vh-cal-cell-events">
              {col.events.slice(0, range === "month" ? 2 : 4).map((ev) => (
                <button
                  key={ev.id}
                  type="button"
                  className="vh-cal-event-dot-row"
                  onClick={() => void onPrepareEvent(ev)}
                  title={`${ev.title} (${ev.timeLabel})`}
                >
                  <span className="vh-cal-event-time num">{ev.timeLabel}</span>
                  <span className="vh-cal-event-title">{ev.title}</span>
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>

      <div className="vh-meeting-timeline-wrap" aria-label="Meeting timeline">
        <div className="vh-meeting-timeline-scroll">
          {pastFive.length > 0 && (
            <div className="vh-timeline-group vh-timeline-past">
              <span className="vh-micro-label">Recent Meetings</span>
              {pastFive.map((cap) => (
                <button
                  key={cap.id}
                  type="button"
                  className="vh-timeline-row"
                  onClick={() => onSelectCapture(cap.id)}
                >
                  <span className="vh-timeline-title">{cap.title}</span>
                  <span className="vh-timeline-meta">{cap.dateGroup}</span>
                </button>
              ))}
            </div>
          )}

          {currentOrNext && (
            <div className="vh-timeline-group">
              <span className="vh-micro-label">Up Next</span>
              <div className="vh-timeline-row vh-timeline-current">
                <div className="vh-timeline-current-info">
                  <span className="vh-timeline-title">{currentOrNext.title}</span>
                  <span className="vh-timeline-meta">
                    {currentOrNext.dayGroup} · {currentOrNext.timeLabel}
                    {currentOrNext.attendees.length > 0
                      ? ` · ${currentOrNext.attendees.slice(0, 3).join(", ")}`
                      : ""}
                  </span>
                </div>
                <button
                  type="button"
                  className="vh-pill-btn vh-pill-btn-primary"
                  onClick={() => void onPrepareEvent(currentOrNext)}
                >
                  Open Note
                </button>
              </div>
            </div>
          )}

          {following.length > 0 && (
            <div className="vh-timeline-group vh-timeline-following">
              <span className="vh-micro-label">Following</span>
              {following.map((ev) => (
                <button
                  key={ev.id}
                  type="button"
                  className="vh-timeline-row"
                  onClick={() => void onPrepareEvent(ev)}
                >
                  <span className="vh-timeline-title">{ev.title}</span>
                  <span className="vh-timeline-meta">
                    {ev.dayGroup} · {ev.timeLabel}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
