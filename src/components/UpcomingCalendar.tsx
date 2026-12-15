import React, { useState } from "react";
import { vhIpc } from "../lib/ipc";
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
}: UpcomingCalendarProps): React.ReactElement {
  const [showSettings, setShowSettings] = useState(false);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [icsKind, setIcsKind] = useState<"ics_file" | "ics_url">("ics_file");
  const [icsTargetDraft, setIcsTargetDraft] = useState("");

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
    const resolvedKind: "ics_file" | "ics_url" =
      icsKind === "ics_url" ||
      target.startsWith("http://") ||
      target.startsWith("https://")
        ? "ics_url"
        : "ics_file";
    setIcsTargetDraft("");
    await onAddIcsSource(resolvedKind, target);
  }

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
            <form className="calendar-form-row" onSubmit={(e) => void handleMatonSubmit(e)}>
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
            <span className="field-label">Local .ics file or feed URL</span>
            <form className="field-stack" onSubmit={(e) => void handleIcsSubmit(e)}>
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
                  <option value="ics_url">Read-only .ics URL</option>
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
                  placeholder="~/schedule.ics or https://..."
                  value={icsTargetDraft}
                  onChange={(e) => setIcsTargetDraft(e.target.value)}
                />
                {icsKind === "ics_file" && (
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      void vhIpc.pickFilesystemPath("ics_file").then((chosen) => {
                        if (chosen) setIcsTargetDraft(chosen);
                      });
                    }}
                  >
                    Browse
                  </button>
                )}
                <button type="submit" className="btn">
                  Add feed
                </button>
              </div>
            </form>
          </div>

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
    </section>
  );
}
