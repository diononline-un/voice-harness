import React, { useEffect, useRef, useState } from "react";
import { vhIpc, type VhIpcClient } from "../lib/ipc";
import type {
  UpcomingCalendarEvent,
  UpcomingCalendarSnapshot,
} from "../types";

export interface UpcomingCalendarProps {
  snapshot: UpcomingCalendarSnapshot;
  isRefreshing: boolean;
  onRefresh: () => void;
  onSaveMatonKey: (apiKey: string) => Promise<void> | void;
  onClearMatonKey: () => Promise<void> | void;
  onAddIcsSource: (
    provider: "ics_file" | "ics_url",
    endpointOrPath: string
  ) => Promise<void> | void;
  onRemoveSource: (sourceId: string) => Promise<void> | void;
  onSelectEvent: (event: UpcomingCalendarEvent) => Promise<void> | void;
  workspaceId?: string;
  client?: VhIpcClient;
  onImportIcsContent?: (
    label: string | null,
    rawIcs: string
  ) => Promise<void> | void;
  onLoadCalendarView?: (
    horizonDays: number,
    forceRefresh: boolean
  ) => Promise<UpcomingCalendarSnapshot>;
}

function isSafeExternalHttpUrl(raw: string): boolean {
  const lower = raw.trim().toLowerCase();
  return lower.startsWith("https://") || lower.startsWith("http://");
}

function groupEventsByDay(
  events: UpcomingCalendarEvent[]
): Array<{ dayGroup: string; events: UpcomingCalendarEvent[] }> {
  const groups: Array<{ dayGroup: string; events: UpcomingCalendarEvent[] }> =
    [];
  const byDay = new Map<string, UpcomingCalendarEvent[]>();
  for (const ev of events) {
    const key = ev.dayGroup || "Upcoming";
    let bucket = byDay.get(key);
    if (!bucket) {
      bucket = [];
      byDay.set(key, bucket);
      groups.push({ dayGroup: key, events: bucket });
    }
    bucket.push(ev);
  }
  return groups;
}

export function UpcomingCalendar({
  snapshot,
  isRefreshing,
  onRefresh,
  onSaveMatonKey,
  onClearMatonKey,
  onAddIcsSource,
  onRemoveSource,
  onSelectEvent,
  workspaceId,
  client = vhIpc,
  onImportIcsContent,
  onLoadCalendarView,
}: UpcomingCalendarProps): React.ReactElement {
  const [showSettings, setShowSettings] = useState(false);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [icsKind, setIcsKind] = useState<"ics_file" | "ics_url">("ics_file");
  const [icsTargetDraft, setIcsTargetDraft] = useState("");

  const [icsLabelDraft, setIcsLabelDraft] = useState("");
  const [icsRawDraft, setIcsRawDraft] = useState("");
  const [icsImportBusy, setIcsImportBusy] = useState(false);
  const [icsImportNotice, setIcsImportNotice] = useState<string | null>(null);
  const [icsImportError, setIcsImportError] = useState<string | null>(null);

  const [showCalendarView, setShowCalendarView] = useState(false);
  const [calendarViewSnapshot, setCalendarViewSnapshot] =
    useState<UpcomingCalendarSnapshot | null>(null);
  const [calendarViewLoading, setCalendarViewLoading] = useState(false);

  const resolvedWorkspaceId = workspaceId || snapshot.workspaceId;
  const onLoadCalendarViewRef = useRef(onLoadCalendarView);
  onLoadCalendarViewRef.current = onLoadCalendarView;
  const snapshotRef = useRef(snapshot);
  snapshotRef.current = snapshot;

  useEffect(() => {
    if (!showCalendarView) return;
    let cancelled = false;
    setCalendarViewLoading(true);
    const loadView = onLoadCalendarViewRef.current;
    const fallbackSnapshot = snapshotRef.current;
    const loader = loadView
      ? loadView(7, false)
      : resolvedWorkspaceId
        ? client.listCalendarView(resolvedWorkspaceId, 7, false)
        : Promise.resolve(fallbackSnapshot);

    void loader
      .then((next) => {
        if (!cancelled) {
          setCalendarViewSnapshot(next);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setCalendarViewSnapshot(snapshotRef.current);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setCalendarViewLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [showCalendarView, resolvedWorkspaceId, client]);

  async function handleMatonSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const secret = apiKeyDraft.trim();
    if (!secret) return;
    // Clear draft immediately so secret never lingers in component state or DOM
    setApiKeyDraft("");
    await onSaveMatonKey(secret);
  }

  async function handleIcsSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const target = icsTargetDraft.trim();
    if (!target) return;
    const lower = target.toLowerCase();
    const resolvedKind: "ics_file" | "ics_url" =
      icsKind === "ics_url" ||
      lower.startsWith("http://") ||
      lower.startsWith("https://") ||
      lower.startsWith("webcal://") ||
      lower.startsWith("webcals://")
        ? "ics_url"
        : "ics_file";
    setIcsTargetDraft("");
    await onAddIcsSource(resolvedKind, target);
  }

  async function handleIcsFileUpload(
    e: React.ChangeEvent<HTMLInputElement>
  ): Promise<void> {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    setIcsRawDraft(text);
    if (!icsLabelDraft.trim()) {
      setIcsLabelDraft(file.name.replace(/\.ics$/i, ""));
    }
    setIcsImportError(null);
    setIcsImportNotice(null);
  }

  async function handleIcsContentImport(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const raw = icsRawDraft.trim();
    if (!raw || icsImportBusy) return;
    const label = icsLabelDraft.trim() || null;

    setIcsImportBusy(true);
    setIcsImportError(null);
    setIcsImportNotice(null);
    try {
      if (onImportIcsContent) {
        await onImportIcsContent(label, raw);
      } else if (resolvedWorkspaceId) {
        await client.importIcsContent(resolvedWorkspaceId, label, raw);
        onRefresh();
      } else {
        throw new Error("No active Workspace selected for ICS import.");
      }
      setIcsRawDraft("");
      setIcsLabelDraft("");
      setIcsImportNotice("Imported .ics schedule into Calendar sources");
    } catch (err) {
      setIcsImportError(err instanceof Error ? err.message : String(err));
    } finally {
      setIcsImportBusy(false);
    }
  }

  async function handleRefreshCalendarView(): Promise<void> {
    setCalendarViewLoading(true);
    try {
      const next = onLoadCalendarView
        ? await onLoadCalendarView(7, true)
        : resolvedWorkspaceId
          ? await client.listCalendarView(resolvedWorkspaceId, 7, true)
          : snapshot;
      setCalendarViewSnapshot(next);
    } catch {
      // Keep current cached view calmly
    } finally {
      setCalendarViewLoading(false);
    }
  }

  const viewSnap = calendarViewSnapshot ?? snapshot;
  const groupedDays = groupEventsByDay(viewSnap.events);

  return (
    <section className="quiet-group" aria-label="Upcoming">
      <div className="quiet-header-row">
        <span className="quiet-group-label">Upcoming</span>
        <div className="field-inline">
          <button
            type="button"
            className="quiet-tab"
            disabled={isRefreshing}
            onClick={onRefresh}
          >
            Refresh
          </button>
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={showCalendarView}
            onClick={() => setShowCalendarView(true)}
          >
            Calendar View
          </button>
          <button
            type="button"
            className="quiet-tab"
            aria-pressed={showSettings}
            aria-expanded={showSettings}
            onClick={() => setShowSettings((prev) => !prev)}
          >
            Calendar
          </button>
        </div>
      </div>

      {showSettings && (
        <section className="theme-popover" aria-label="Calendar sources">
          <div className="field-stack">
            <div className="quiet-header-row">
              <span className="field-label">Maton AI Google Calendar</span>
              <span className="field-label">
                {snapshot.hasMatonApiKey
                  ? "Keyring token saved"
                  : "No keyring token"}
              </span>
            </div>
            <form
              className="calendar-form-row"
              onSubmit={(e) => void handleMatonSubmit(e)}
            >
              <label className="sr-only" htmlFor="vh-maton-api-key">
                Maton API key
              </label>
              <input
                id="vh-maton-api-key"
                className="text-input calendar-input-grow"
                type="password"
                autoComplete="off"
                placeholder="MATON_API_KEY"
                value={apiKeyDraft}
                onChange={(e) => setApiKeyDraft(e.target.value)}
              />
              <button type="submit" className="btn">
                Save key
              </button>
              {snapshot.hasMatonApiKey && (
                <button
                  type="button"
                  className="quiet-tab"
                  onClick={() => void onClearMatonKey()}
                >
                  Clear key
                </button>
              )}
            </form>
          </div>

          <div className="field-stack">
            <span className="field-label">
              Local .ics file or webcal / https feed URL
            </span>
            <form
              className="field-stack"
              onSubmit={(e) => void handleIcsSubmit(e)}
            >
              <div className="calendar-form-row">
                <label className="sr-only" htmlFor="vh-ics-source-kind">
                  ICS source kind
                </label>
                <select
                  id="vh-ics-source-kind"
                  className="select-control"
                  value={icsKind}
                  onChange={(e) =>
                    setIcsKind(e.target.value as "ics_file" | "ics_url")
                  }
                >
                  <option value="ics_file">Local .ics file</option>
                  <option value="ics_url">Read-only .ics / webcal URL</option>
                </select>
              </div>
              <div className="calendar-form-row">
                <label className="sr-only" htmlFor="vh-ics-path-input">
                  ICS path or URL
                </label>
                <input
                  id="vh-ics-path-input"
                  className="text-input calendar-input-grow"
                  type="text"
                  placeholder="~/schedule.ics, https://... or webcal://..."
                  value={icsTargetDraft}
                  onChange={(e) => setIcsTargetDraft(e.target.value)}
                />
                <button type="submit" className="btn">
                  Add feed
                </button>
              </div>
            </form>
          </div>

          <form
            className="calendar-ics-import-box"
            onSubmit={(e) => void handleIcsContentImport(e)}
          >
            <div className="quiet-header-row">
              <span className="field-label">Import .ics content or file</span>
              <label className="quiet-link-btn" htmlFor="vh-ics-file-upload">
                Choose .ics
                <input
                  id="vh-ics-file-upload"
                  className="sr-only"
                  type="file"
                  accept=".ics,text/calendar"
                  aria-label="Upload .ics file"
                  onChange={(e) => void handleIcsFileUpload(e)}
                />
              </label>
            </div>
            <label className="sr-only" htmlFor="vh-ics-label-input">
              ICS feed label
            </label>
            <input
              id="vh-ics-label-input"
              className="text-input"
              type="text"
              placeholder="Calendar label (optional)"
              value={icsLabelDraft}
              onChange={(e) => setIcsLabelDraft(e.target.value)}
            />
            <label className="sr-only" htmlFor="vh-ics-raw-textarea">
              Paste .ics subscription or calendar content
            </label>
            <textarea
              id="vh-ics-raw-textarea"
              className="calendar-ics-textarea"
              placeholder="Paste BEGIN:VCALENDAR ... END:VCALENDAR"
              value={icsRawDraft}
              onChange={(e) => setIcsRawDraft(e.target.value)}
            />
            <div className="calendar-form-row">
              <button
                type="submit"
                className="btn"
                disabled={icsImportBusy || !icsRawDraft.trim()}
              >
                {icsImportBusy ? "Importing..." : "Import ICS"}
              </button>
              {icsImportNotice && (
                <span className="field-label">{icsImportNotice}</span>
              )}
            </div>
            {icsImportError && (
              <div className="retention-notice" role="alert">
                <span>{icsImportError}</span>
              </div>
            )}
          </form>

          {snapshot.sources.length > 0 && (
            <ul
              className="quiet-list"
              aria-label="Configured calendar sources"
            >
              {snapshot.sources.map((src) => (
                <li key={src.id} className="quiet-header-row">
                  <span className="field-label">{src.label}</span>
                  <button
                    type="button"
                    className="quiet-link-btn"
                    aria-label={`Remove ${src.label}`}
                    onClick={() => void onRemoveSource(src.id)}
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {snapshot.statusNotice && (
        <span className="date-subgroup-label">{snapshot.statusNotice}</span>
      )}

      {snapshot.events.length > 0 ? (
        <ul className="quiet-list">
          {snapshot.events.map((ev) => (
            <li key={ev.id}>
              <button
                type="button"
                className="upcoming-event-btn"
                title={`Prepare Capture-Meeting: ${ev.title}`}
                onClick={() => void onSelectEvent(ev)}
              >
                <span className="meeting-title">{ev.title}</span>
                <span className="field-label">
                  <span className="mono">{ev.timeLabel}</span> ·{" "}
                  {ev.sourceLabel}
                </span>
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <span className="date-subgroup-label">
          No scheduled meetings for today or tomorrow
        </span>
      )}

      {showCalendarView && (
        <div
          className="vh-modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowCalendarView(false);
          }}
        >
          <div
            className="vh-modal-dialog calendar-view-modal"
            role="dialog"
            aria-modal="true"
            aria-label="Calendar View"
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                setShowCalendarView(false);
              }
            }}
          >
            <div className="calendar-view-header">
              <div className="field-stack">
                <h2 className="vh-modal-title">Calendar View · 7-Day Horizon</h2>
                <span className="field-label">
                  {viewSnap.statusNotice ??
                    `${viewSnap.events.length} event(s) across ${viewSnap.sources.length} source(s)`}
                </span>
              </div>
              <div className="field-inline">
                <button
                  type="button"
                  className="btn"
                  disabled={calendarViewLoading}
                  onClick={() => void handleRefreshCalendarView()}
                >
                  {calendarViewLoading ? "Syncing..." : "Refresh"}
                </button>
                <button
                  type="button"
                  className="quiet-tab"
                  onClick={() => setShowCalendarView(false)}
                >
                  Close
                </button>
              </div>
            </div>

            <div className="engine-modal-scroll">
              {groupedDays.length === 0 ? (
                <div className="empty-box">
                  <p>No scheduled events in the next 7 days.</p>
                </div>
              ) : (
                groupedDays.map((group) => (
                  <section
                    key={group.dayGroup}
                    className="calendar-day-group"
                    aria-label={group.dayGroup}
                  >
                    <h3 className="calendar-day-heading">{group.dayGroup}</h3>
                    {group.events.map((ev) => (
                      <div key={ev.id} className="calendar-event-card">
                        <div className="field-stack">
                          <span className="meeting-title">{ev.title}</span>
                          <div className="calendar-event-meta">
                            <span className="mono">{ev.timeLabel}</span>
                            <span className="calendar-source-tag">
                              {ev.sourceLabel}
                            </span>
                            {ev.attendees.length > 0 && (
                              <span>
                                {ev.attendees.length} attendee
                                {ev.attendees.length === 1 ? "" : "s"}
                              </span>
                            )}
                            {ev.locationOrUrl &&
                              (isSafeExternalHttpUrl(ev.locationOrUrl) ? (
                                <a
                                  href={ev.locationOrUrl}
                                  target="_blank"
                                  rel="noreferrer noopener"
                                  className="quiet-link-btn"
                                >
                                  Meeting link
                                </a>
                              ) : (
                                <span>{ev.locationOrUrl}</span>
                              ))}
                          </div>
                        </div>
                        <button
                          type="button"
                          className="btn btn-primary"
                          title={`Prepare Capture-Meeting: ${ev.title}`}
                          onClick={() => {
                            void onSelectEvent(ev);
                            setShowCalendarView(false);
                          }}
                        >
                          Prepare
                        </button>
                      </div>
                    ))}
                  </section>
                ))
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
