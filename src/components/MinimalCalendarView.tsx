import React, { useMemo, useRef, useState } from "react";
import type {
  CaptureSummary,
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
} from "../types";
import {
  IconChevronLeft,
  IconChevronRight,
  IconRadio,
  IconRefresh,
} from "./Icons";

export type CalendarRangeMode = "5d" | "7d" | "month";

export interface MinimalCalendarViewProps {
  snapshot: UpcomingCalendarSnapshot | null;
  recentCaptures: CaptureSummary[];
  compact?: boolean;
  activeCaptureId?: string | null;
  onPrepareEvent: (event: UpcomingCalendarEvent, startRecording?: boolean) => Promise<void>;
  onSelectCapture: (captureId: string) => void;
  onRefresh: (horizonDays: number) => Promise<void>;
  onOpenCalendarSettings: () => void;
  onQuickAddIcsUrl: (url: string) => Promise<void>;
  onImportIcsFile: (label: string, rawIcs: string) => Promise<void>;
}

function sameDayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate()
  ).padStart(2, "0")}`;
}

function formatDurationShort(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(s / 60)}m`;
}

function formatClockOnly(ev: UpcomingCalendarEvent): string {
  const cleaned = ev.timeLabel
    .replace(/^(Today|Tomorrow|Mon|Tue|Wed|Thu|Fri|Sat|Sun)[^0-9]*,?\s*/i, "")
    .trim();
  return cleaned || ev.timeLabel;
}

function extractHttpMeetingUrl(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  const match = trimmed.match(/https?:\/\/[^\s<>")]+/i);
  return match ? match[0] : null;
}

export function MinimalCalendarView({
  snapshot,
  recentCaptures,
  compact = false,
  activeCaptureId = null,
  onPrepareEvent,
  onSelectCapture,
  onRefresh,
  onOpenCalendarSettings,
  onQuickAddIcsUrl,
  onImportIcsFile,
}: MinimalCalendarViewProps): React.ReactElement {
  const [range, setRange] = useState<CalendarRangeMode>("5d");
  const [dayOffset, setDayOffset] = useState(0);
  const [monthOffset, setMonthOffset] = useState(0);
  const [collapsed, setCollapsed] = useState(false);
  const [quickUrl, setQuickUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const loadedHorizonDaysRef = useRef<number>(7);

  const effectiveRange: CalendarRangeMode = compact ? "5d" : range;
  const hasSources = (snapshot?.sources.length ?? 0) > 0;
  const events = snapshot?.events ?? [];

  const safeRefresh = async (days: number) => {
    try {
      await onRefresh(days);
      loadedHorizonDaysRef.current = days;
    } catch {
      // Parent reports refresh errors; avoid unhandled promise rejection
    }
  };

  const safePrepareEvent = async (
    ev: UpcomingCalendarEvent,
    startRecording = false
  ) => {
    try {
      await onPrepareEvent(ev, startRecording);
    } catch {
      // Parent reports preparation errors; avoid unhandled promise rejection
    }
  };

  const switchRange = async (next: CalendarRangeMode) => {
    setRange(next);
    setDayOffset(0);
    setMonthOffset(0);
    const days = next === "5d" ? 5 : next === "7d" ? 7 : 31;
    await safeRefresh(days);
  };

  const stepDays = effectiveRange === "5d" ? 5 : 7;

  const navigateRange = (direction: -1 | 1) => {
    if (effectiveRange === "month") {
      const nextMonthOffset = monthOffset + direction;
      setMonthOffset(nextMonthOffset);
      const requiredDays = Math.max(
        35,
        Math.min(120, (Math.abs(nextMonthOffset) + 2) * 31)
      );
      if (requiredDays > loadedHorizonDaysRef.current) {
        void safeRefresh(requiredDays);
      }
      return;
    }
    const nextDayOffset = dayOffset + direction * stepDays;
    setDayOffset(nextDayOffset);
    const neededWindowEnd = Math.abs(nextDayOffset) + stepDays;
    if (neededWindowEnd > loadedHorizonDaysRef.current) {
      const requiredDays = Math.max(
        14,
        Math.min(90, neededWindowEnd + stepDays)
      );
      void safeRefresh(requiredDays);
    }
  };

  const anchorDate = useMemo(() => {
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    if (effectiveRange === "month") {
      return new Date(d.getFullYear(), d.getMonth() + monthOffset, 1);
    }
    d.setDate(d.getDate() + dayOffset);
    return d;
  }, [dayOffset, monthOffset, effectiveRange]);

  const monthHeading = useMemo(
    () =>
      anchorDate.toLocaleDateString(undefined, {
        month: "long",
        year: "numeric",
      }),
    [anchorDate]
  );

  const dayColumns = useMemo(() => {
    const todayKey = sameDayKey(new Date());
    const cols: {
      key: string;
      weekday: string;
      dayNum: number;
      isToday: boolean;
      isOutsideMonth: boolean;
      events: UpcomingCalendarEvent[];
    }[] = [];

    if (effectiveRange === "month") {
      const year = anchorDate.getFullYear();
      const month = anchorDate.getMonth();
      const firstOfMonth = new Date(year, month, 1);
      const lastOfMonth = new Date(year, month + 1, 0);
      // Monday-first grid offset (0 = Mon .. 6 = Sun)
      const leadDays = (firstOfMonth.getDay() + 6) % 7;
      const totalCells = Math.ceil((leadDays + lastOfMonth.getDate()) / 7) * 7;
      const gridStart = new Date(year, month, 1 - leadDays);
      for (let i = 0; i < totalCells; i += 1) {
        const d = new Date(
          gridStart.getFullYear(),
          gridStart.getMonth(),
          gridStart.getDate() + i
        );
        const key = sameDayKey(d);
        cols.push({
          key,
          weekday: d.toLocaleDateString(undefined, { weekday: "short" }),
          dayNum: d.getDate(),
          isToday: key === todayKey,
          isOutsideMonth: d.getMonth() !== month,
          events: events.filter((ev) => {
            const parsed = new Date(ev.startsAt);
            return !Number.isNaN(parsed.getTime()) && sameDayKey(parsed) === key;
          }),
        });
      }
      return cols;
    }

    const count = effectiveRange === "5d" ? 5 : 7;
    for (let i = 0; i < count; i += 1) {
      const d = new Date(anchorDate.getTime() + i * 86_400_000);
      const key = sameDayKey(d);
      cols.push({
        key,
        weekday: d.toLocaleDateString(undefined, { weekday: "short" }),
        dayNum: d.getDate(),
        isToday: key === todayKey,
        isOutsideMonth: false,
        events: events.filter((ev) => {
          const parsed = new Date(ev.startsAt);
          return !Number.isNaN(parsed.getTime()) && sameDayKey(parsed) === key;
        }),
      });
    }
    return cols;
  }, [effectiveRange, anchorDate, events]);

  const pastFive = useMemo(
    () =>
      recentCaptures
        .filter((c) => c.captureKind === "Capture-Meeting" || c.area === "Meetings")
        .slice(0, 5),
    [recentCaptures]
  );

  const currentOrNext = events[0] ?? null;
  const currentMeetingUrl = extractHttpMeetingUrl(currentOrNext?.locationOrUrl);
  const following = events.slice(1, 9);

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setBusy(true);
    try {
      const text = await file.text();
      await onImportIcsFile(file.name.replace(/\.ics$/i, ""), text);
    } catch {
      // Parent reports import errors; avoid unhandled promise rejection
    } finally {
      setBusy(false);
      e.target.value = "";
    }
  };

  if (!hasSources && events.length === 0) {
    return (
      <section
        className={`vh-calendar-shell ${compact ? "is-compact" : ""}`}
        aria-label="Calendar"
      >
        <div className="vh-glass-card vh-calendar-empty">
          <div className="vh-calendar-empty-head">
            <div>
              <h2>Calendar</h2>
              <p className="vh-muted-copy">
                Connect Google Calendar, Outlook, or any ICS feed (<code>webcal://</code> / <code>.ics</code>) to prepare meetings and auto-suggest speaker names from invitees.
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
                } catch {
                  // Keep URL on failure and avoid unhandled promise rejection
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
                className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                disabled={busy || !quickUrl.trim()}
              >
                {busy ? "Connecting…" : "Connect ICS"}
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept=".ics,text/calendar"
                className="sr-only"
                onChange={(e) => void handleFileChange(e)}
              />
              <button
                type="button"
                className="vh-pill-btn vh-magnetic"
                onClick={() => fileInputRef.current?.click()}
              >
                Import .ics file
              </button>
              <button
                type="button"
                className="vh-ghost-pill vh-magnetic"
                onClick={onOpenCalendarSettings}
              >
                Google / Outlook…
              </button>
            </form>
          )}
        </div>
      </section>
    );
  }

  return (
    <section
      className={`vh-calendar-shell ${effectiveRange === "month" ? "is-wide" : ""} ${
        compact ? "is-compact" : ""
      }`}
      aria-label="Calendar"
    >
      <div className="vh-calendar-header">
        <div className="vh-cal-title-group">
          <h2 className="vh-cal-month-title">{monthHeading}</h2>
          <div className="vh-cal-nav-pills">
            <button
              type="button"
              className="vh-icon-pill vh-icon-pill-sm vh-magnetic"
              aria-label="Previous range"
              onClick={() => navigateRange(-1)}
            >
              <IconChevronLeft size={14} />
            </button>
            <button
              type="button"
              className="vh-ghost-pill vh-magnetic"
              onClick={() => {
                setDayOffset(0);
                setMonthOffset(0);
              }}
            >
              Today
            </button>
            <button
              type="button"
              className="vh-icon-pill vh-icon-pill-sm vh-magnetic"
              aria-label="Next range"
              onClick={() => navigateRange(1)}
            >
              <IconChevronRight size={14} />
            </button>
          </div>
        </div>

        {!compact && (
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
        )}

        <div className="vh-cal-header-actions">
          <button
            type="button"
            className="vh-pill-btn vh-magnetic"
            onClick={() => {
              const baseDays =
                effectiveRange === "month" ? 31 : effectiveRange === "7d" ? 7 : 5;
              const days =
                dayOffset !== 0 || monthOffset !== 0
                  ? Math.max(baseDays, loadedHorizonDaysRef.current)
                  : baseDays;
              void safeRefresh(days);
            }}
          >
            <IconRefresh size={13} />
            <span>Sync</span>
          </button>
          <button
            type="button"
            className="vh-pill-btn vh-magnetic"
            onClick={onOpenCalendarSettings}
          >
            Feeds ({snapshot?.sources.length ?? 0})
          </button>
        </div>
      </div>

      <div className={`vh-cal-grid vh-cal-grid-${effectiveRange}`}>
        {dayColumns.map((col) => (
          <div
            key={col.key}
            className={`vh-cal-cell ${col.isToday ? "is-today" : ""} ${
              col.isOutsideMonth ? "is-outside" : ""
            }`}
          >
            <div className="vh-cal-cell-head">
              <span className="vh-cal-weekday">{col.weekday}</span>
              <span className="vh-cal-daynum num">{col.dayNum}</span>
            </div>
            <div className="vh-cal-cell-events">
              {col.events
                .slice(0, effectiveRange === "month" ? 2 : compact ? 3 : 4)
                .map((ev) => (
                  <button
                    key={ev.id}
                    type="button"
                    className="vh-cal-event-dot-row"
                    onClick={() => void safePrepareEvent(ev, false)}
                    title={`${ev.title} (${formatClockOnly(ev)})`}
                  >
                    <span className="vh-cal-event-time num">
                      {formatClockOnly(ev)}
                    </span>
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
                  className={`vh-timeline-row ${
                    activeCaptureId === cap.id ? "is-active" : ""
                  }`}
                  onClick={() => onSelectCapture(cap.id)}
                >
                  <span className="vh-timeline-title">{cap.title}</span>
                  <span className="vh-timeline-meta num">
                    {cap.dateGroup} · {formatDurationShort(cap.durationMs)}
                  </span>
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
                    {currentOrNext.dayGroup} · {formatClockOnly(currentOrNext)}
                    {currentOrNext.attendees.length > 0
                      ? ` · ${currentOrNext.attendees.slice(0, 3).join(", ")}`
                      : ""}
                  </span>
                </div>
                <div className="vh-inline-actions vh-timeline-actions">
                  {currentMeetingUrl && (
                    <a
                      href={currentMeetingUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="vh-ghost-pill vh-magnetic"
                    >
                      Join Call
                    </a>
                  )}
                  <button
                    type="button"
                    className="vh-pill-btn vh-magnetic"
                    onClick={() => void safePrepareEvent(currentOrNext, false)}
                  >
                    Open Note
                  </button>
                  <button
                    type="button"
                    className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                    onClick={() => void safePrepareEvent(currentOrNext, true)}
                  >
                    <IconRadio size={14} />
                    <span>Record Meeting</span>
                  </button>
                </div>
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
                  onClick={() => void safePrepareEvent(ev, false)}
                >
                  <span className="vh-timeline-title">{ev.title}</span>
                  <span className="vh-timeline-meta">
                    {ev.dayGroup} · {formatClockOnly(ev)}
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
