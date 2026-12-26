import React, { useEffect, useMemo, useRef, useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import type {
  SpeakerSummary,
  TimelineSegment,
  UpcomingCalendarEvent,
} from "../types";
import { IconChevronDown } from "./Icons";

export interface SpeakerBarProps {
  speakers: SpeakerSummary[];
  timelineSegments?: TimelineSegment[];
  calendarEvents: UpcomingCalendarEvent[];
  captureTitle: string;
  speakerFilterId: string | null;
  onToggleSpeakerFilter: (speakerId: string) => void;
  onSeekMs: (targetMs: number) => void;
  onRenameSpeaker: (speakerId: string, newName: string) => Promise<void>;
}

function formatTalkDuration(ms: number): string {
  const secs = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return m > 0 ? `${m}m ${s}s` : `${s}s`;
}

export function SpeakerBar({
  speakers,
  timelineSegments = [],
  calendarEvents,
  captureTitle,
  speakerFilterId,
  onToggleSpeakerFilter,
  onSeekMs,
  onRenameSpeaker,
}: SpeakerBarProps): React.ReactElement | null {
  const [editingSpeakerId, setEditingSpeakerId] = useState<string | null>(null);
  const [customName, setCustomName] = useState("");
  const [saving, setSaving] = useState(false);
  const stripRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!editingSpeakerId) return;
    const onPointerDown = (e: MouseEvent) => {
      if (stripRef.current && !stripRef.current.contains(e.target as Node)) {
        setEditingSpeakerId(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setEditingSpeakerId(null);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [editingSpeakerId]);

  const attendeeCandidates = useMemo(() => {
    const normalizedTitle = captureTitle.trim().toLowerCase();
    const matched: string[] = [];
    const others: string[] = [];
    const seen = new Set<string>();

    for (const ev of calendarEvents) {
      const isMatch =
        normalizedTitle.length > 2 &&
        (ev.title.toLowerCase().includes(normalizedTitle) ||
          normalizedTitle.includes(ev.title.toLowerCase()));
      for (const att of ev.attendees) {
        const clean = att.replace(/<[^>]+>/g, "").trim();
        if (!clean) continue;
        const key = clean.toLowerCase();
        if (seen.has(key)) continue;
        seen.add(key);
        if (isMatch) matched.push(clean);
        else others.push(clean);
      }
    }
    return [...matched, ...others].slice(0, 14);
  }, [calendarEvents, captureTitle]);

  if (speakers.length === 0) return null;

  const totalTalkMs = speakers.reduce((acc, s) => acc + Math.max(0, s.talkMs), 0);

  async function commitRename(speakerId: string, nextName: string) {
    const trimmed = nextName.trim();
    if (!trimmed) return;
    setSaving(true);
    try {
      await onRenameSpeaker(speakerId, trimmed);
      setEditingSpeakerId(null);
      setCustomName("");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      ref={stripRef}
      className="vh-speaker-strip"
      aria-label="Speakers and talk share"
    >
      {/* Unified single speaker timeline / proportional talk-share bar */}
      {timelineSegments.length > 0 ? (
        <div
          className="vh-talk-bar"
          role="group"
          aria-label="Synchronized speaker track"
        >
          {timelineSegments.map((seg, idx) => {
            const spk =
              speakers.find((s) => s.id === seg.speakerId) ?? speakers[0];
            return (
              <button
                key={`${seg.speakerId}-${idx}`}
                type="button"
                className="vh-talk-bar-seg vh-talk-bar-btn"
                style={{
                  width: `${seg.widthPct}%`,
                  background: `var(${spk.colorVar || "--spk-1"})`,
                }}
                title={`${spk.name} at ${formatDurationMs(seg.startMs)}`}
                onClick={() => onSeekMs(seg.startMs)}
              />
            );
          })}
        </div>
      ) : totalTalkMs > 0 ? (
        <div
          className="vh-talk-bar"
          role="img"
          aria-label={speakers
            .map((s) => `${s.name} ${Math.round(s.sharePct)}%`)
            .join(", ")}
        >
          {speakers.map((s, idx) => {
            const pct =
              s.sharePct > 0
                ? s.sharePct
                : Math.round((Math.max(0, s.talkMs) / totalTalkMs) * 100);
            if (pct <= 0) return null;
            return (
              <span
                key={s.id}
                className="vh-talk-bar-seg"
                style={{
                  width: `${pct}%`,
                  background: `var(${s.colorVar || `--spk-${(idx % 4) + 1}`})`,
                }}
                title={`${s.name} · ${pct}% (${formatTalkDuration(s.talkMs)})`}
              />
            );
          })}
        </div>
      ) : null}

      <div className="vh-speaker-pills">
        {speakers.map((s, idx) => {
          const isOpen = editingSpeakerId === s.id;
          const isFiltered = speakerFilterId === s.id;
          const pct = Math.round(s.sharePct);
          return (
            <div key={s.id} className="vh-speaker-pill-wrap">
              <div
                className={`vh-pill-chip-group ${isFiltered ? "is-filtered" : ""} ${
                  isOpen ? "is-active" : ""
                }`}
              >
                <button
                  type="button"
                  className="vh-pill-chip-main"
                  aria-pressed={isFiltered}
                  title={`Filter transcript by ${s.name}`}
                  onClick={() => onToggleSpeakerFilter(s.id)}
                >
                  <span
                    className="vh-speaker-dot"
                    style={{
                      background: `var(${s.colorVar || `--spk-${(idx % 4) + 1}`})`,
                    }}
                    aria-hidden="true"
                  />
                  <span>{s.name}</span>
                  {pct > 0 && <span className="vh-speaker-pct num">{pct}%</span>}
                </button>
                <button
                  type="button"
                  className="vh-pill-chip-assign"
                  aria-label={`Assign speaker ${s.name}`}
                  aria-expanded={isOpen}
                  title="Assign from ICS attendees or rename"
                  onClick={() => {
                    if (isOpen) {
                      setEditingSpeakerId(null);
                    } else {
                      setEditingSpeakerId(s.id);
                      setCustomName(s.name);
                    }
                  }}
                >
                  <IconChevronDown size={12} />
                </button>
              </div>

              {isOpen && (
                <div
                  className="vh-speaker-popover"
                  role="dialog"
                  aria-label={`Assign speaker ${s.name}`}
                >
                  <form
                    className="vh-speaker-rename-form"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void commitRename(s.id, customName);
                    }}
                  >
                    <input
                      type="text"
                      className="vh-pill-input"
                      value={customName}
                      onChange={(e) => setCustomName(e.target.value)}
                      placeholder="Person name..."
                      aria-label="Speaker name"
                      autoFocus
                    />
                    <button
                      type="submit"
                      className="vh-pill-btn vh-pill-btn-primary vh-magnetic"
                      disabled={saving || !customName.trim()}
                    >
                      Save
                    </button>
                  </form>

                  {attendeeCandidates.length > 0 && (
                    <div className="vh-attendee-list">
                      <span className="vh-micro-label">From ICS Calendar</span>
                      <div className="vh-attendee-chips">
                        {attendeeCandidates.map((person) => (
                          <button
                            key={person}
                            type="button"
                            className="vh-attendee-option vh-magnetic"
                            disabled={saving}
                            onClick={() => void commitRename(s.id, person)}
                          >
                            {person}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
