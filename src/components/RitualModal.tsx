import React, { useEffect, useState } from "react";
import type {
  CalendarDeadlinePushResult,
  CommitmentItem,
  RitualEntryRecord,
  RitualKind,
} from "../types";
import { IconBrief, IconCalendar, IconMic, IconMoon } from "./Icons";

export interface RitualModalProps {
  open: boolean;
  initialKind: RitualKind;
  recentEntries: RitualEntryRecord[];
  onClose: () => void;
  onStartVoiceDump: (kind: RitualKind) => void;
  onSubmitDump: (kind: RitualKind, rawText: string) => Promise<CommitmentItem[]>;
  onPushCommitmentToCalendar: (
    commitmentId: string
  ) => Promise<CalendarDeadlinePushResult>;
}

export function RitualModal({
  open,
  initialKind,
  recentEntries,
  onClose,
  onStartVoiceDump,
  onSubmitDump,
  onPushCommitmentToCalendar,
}: RitualModalProps): React.ReactElement | null {
  const [kind, setKind] = useState<RitualKind>(initialKind);
  const [text, setText] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [created, setCreated] = useState<CommitmentItem[]>([]);
  const [pushedMsg, setPushedMsg] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setKind(initialKind);
      setCreated([]);
      setPushedMsg(null);
    }
  }, [open, initialKind]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const isMorning = kind === "morning_braindump";

  return (
    <div
      className="vh-modal-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="vh-settings-sheet vh-recap-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Daily Rituals"
      >
        <header className="vh-settings-header">
          <div>
            <h2>
              {isMorning ? "Morning Braindump" : "Evening Speak-it-down"}
            </h2>
            <p className="vh-muted-copy">
              {isMorning
                ? "Externalize today's open loops into concrete plans (Masicampo & Baumeister, 2011)."
                : "Offload tomorrow's concrete next steps so your mind can let go and sleep faster (Scullin et al., 2018)."}
            </p>
          </div>
          <button
            type="button"
            className="vh-pill-btn"
            onClick={onClose}
            aria-label="Close Daily Rituals"
          >
            Done
          </button>
        </header>

        <nav className="vh-settings-tabs" aria-label="Ritual mode">
          <button
            type="button"
            className={`vh-seg-pill ${isMorning ? "is-active" : ""}`}
            onClick={() => setKind("morning_braindump")}
          >
            <IconBrief size={13} />
            <span>Morning Braindump</span>
          </button>
          <button
            type="button"
            className={`vh-seg-pill ${!isMorning ? "is-active" : ""}`}
            onClick={() => setKind("evening_shutdown")}
          >
            <IconMoon size={13} />
            <span>Evening Speak-it-down</span>
          </button>
        </nav>

        <div className="vh-settings-body">
          <div className="vh-settings-stack">
            <div className="vh-inline-actions">
              <button
                type="button"
                className="vh-pill-btn vh-pill-btn-primary"
                onClick={() => {
                  onClose();
                  onStartVoiceDump(kind);
                }}
              >
                <IconMic size={14} />
                <span>
                  {isMorning
                    ? "Speak Morning Braindump"
                    : "Speak Evening Shutdown"}
                </span>
              </button>
              <span className="vh-muted-copy">
                or jot down lines below to turn directly into tracked commitments:
              </span>
            </div>

            <textarea
              className="vh-textarea vh-recap-textarea"
              rows={5}
              placeholder={
                isMorning
                  ? "- Send proposal to Bob bis Donnerstag\n- Review Heroflow Skills PR 555 heute\n- Prepare Friday client sync"
                  : "- Follow up with Lea on DPA morgen\n- Ship release notes Friday\n- Clear head: everything else waits until tomorrow 09:00"
              }
              value={text}
              onChange={(e) => setText(e.target.value)}
              aria-label="Braindump text"
            />

            <div className="vh-inline-actions">
              <button
                type="button"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={submitting || !text.trim()}
                onClick={async () => {
                  setSubmitting(true);
                  try {
                    const items = await onSubmitDump(kind, text.trim());
                    setCreated(items);
                    setText("");
                  } finally {
                    setSubmitting(false);
                  }
                }}
              >
                {submitting
                  ? "Saving…"
                  : "Extract Commitments & Close Loops"}
              </button>
            </div>

            {pushedMsg && (
              <div className="vh-settings-notice" role="status">
                {pushedMsg}
              </div>
            )}

            {created.length > 0 && (
              <div className="vh-scrub-section">
                <span className="vh-micro-label">
                  Created Commitments ({created.length}) — Optional Phone Calendar Push
                </span>
                <div className="vh-commitment-list">
                  {created.map((c) => (
                    <div key={c.id} className="vh-commitment-row">
                      <div className="vh-commitment-main">
                        <p className="vh-commitment-text">{c.text}</p>
                        {c.deadlineAt && (
                          <span className="vh-deadline-pill num">
                            Due {c.deadlineAt.slice(0, 10)}
                          </span>
                        )}
                      </div>
                      <button
                        type="button"
                        className="vh-pill-btn"
                        onClick={async () => {
                          const res = await onPushCommitmentToCalendar(c.id);
                          setPushedMsg(res.message);
                        }}
                      >
                        <IconCalendar size={13} />
                        <span>Push to Calendar</span>
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {recentEntries.length > 0 && (
              <div className="vh-scrub-section">
                <span className="vh-micro-label">Recent Rituals</span>
                <div className="vh-commitment-list">
                  {recentEntries.slice(0, 3).map((e) => (
                    <div key={e.id} className="vh-commitment-row">
                      <div className="vh-commitment-main">
                        <div className="vh-commitment-badges">
                          <span className="vh-meta-pill">
                            {e.kind === "morning_braindump"
                              ? "Morning"
                              : "Evening"}
                          </span>
                          <span className="vh-meta-fact num">
                            {e.extractedCommitmentCount} tasks
                          </span>
                        </div>
                        <p className="vh-muted-copy">
                          {e.rawText.slice(0, 120)}
                        </p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
