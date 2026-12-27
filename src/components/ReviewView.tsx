import React from "react";
import type { RitualKind, WeeklyReviewSnapshot } from "../types";
import { IconBarChart, IconBrief, IconLock, IconMoon } from "./Icons";

export interface ReviewViewProps {
  review: WeeklyReviewSnapshot | null;
  periodDays: number;
  loading: boolean;
  onChangePeriod: (days: number) => Promise<void>;
  onOpenCapture: (captureId: string, jumpMs?: number) => void;
  onOpenRitual: (kind: RitualKind) => void;
}

function formatHoursMinutes(ms: number): string {
  const totalMin = Math.max(0, Math.round(ms / 60_000));
  if (totalMin < 60) return `${totalMin}m`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

export function ReviewView({
  review,
  periodDays,
  loading,
  onChangePeriod,
  onOpenCapture,
  onOpenRitual,
}: ReviewViewProps): React.ReactElement {
  const fillerRate = review
    ? (review.fillerReport.fillerRatePer100WordsTenths / 10).toFixed(1)
    : "0.0";

  return (
    <section className="vh-scrub-shell" aria-label="Personal Review">
      <header className="vh-scrub-header">
        <div>
          <div className="vh-scrub-title-row">
            <IconBarChart size={18} />
            <h2>Personal Review</h2>
          </div>
          <p className="vh-muted-copy">
            Private, on-device meeting audit, communication check, and energy mirror (never shared).
          </p>
        </div>

        <div className="vh-inline-actions">
          <div
            className="vh-seg-group"
            role="group"
            aria-label="Review time window"
          >
            {[7, 14, 30].map((d) => (
              <button
                key={d}
                type="button"
                className={`vh-seg-pill ${periodDays === d ? "is-active" : ""}`}
                onClick={() => void onChangePeriod(d)}
              >
                {d}d
              </button>
            ))}
          </div>
          <button
            type="button"
            className="vh-pill-btn"
            onClick={() => onOpenRitual("morning_braindump")}
          >
            <IconBrief size={13} />
            <span>Morning Dump</span>
          </button>
          <button
            type="button"
            className="vh-pill-btn"
            onClick={() => onOpenRitual("evening_shutdown")}
          >
            <IconMoon size={13} />
            <span>Evening Shutdown</span>
          </button>
        </div>
      </header>

      {loading && !review ? (
        <p className="vh-muted-copy">Computing local review…</p>
      ) : !review ? (
        <p className="vh-muted-copy">No meetings recorded yet.</p>
      ) : (
        <>
          {/* Personal summary reflection banner */}
          <div className="vh-firewall-banner" role="status">
            <IconLock size={14} />
            <span>
              <strong>Private Self-Review:</strong> {review.personalSummary}
            </span>
          </div>

          {/* Hard Meeting ROI Grid */}
          <div className="vh-roi-grid" aria-label="Review summary metrics">
            <div className="vh-roi-card">
              <span className="vh-micro-label">Meetings ({review.periodDays}d)</span>
              <strong className="vh-roi-value num">
                {review.totalMeetings} · {formatHoursMinutes(review.totalMeetingMs)}
              </strong>
            </div>
            <div className="vh-roi-card">
              <span className="vh-micro-label">Low Talk (&lt;5%)</span>
              <strong className="vh-roi-value num">
                {review.lowParticipationMeetings.length}
              </strong>
            </div>
            <div className="vh-roi-card">
              <span className="vh-micro-label">Zero-Outcome Calls</span>
              <strong className="vh-roi-value num">
                {review.zeroOutcomeMeetingsCount}
              </strong>
            </div>
            <div className="vh-roi-card">
              <span className="vh-micro-label">Follow-ups Closed</span>
              <strong className="vh-roi-value num">
                {review.followUpResolvedCount}
              </strong>
            </div>
          </div>

          {/* Low-Participation Meetings */}
          {review.lowParticipationMeetings.length > 0 && (
            <div className="vh-scrub-section">
              <h3 className="vh-setting-heading">
                Meetings Where You Spoke Under 5%
              </h3>
              <div className="vh-commitment-list">
                {review.lowParticipationMeetings.map((m) => (
                  <div key={m.captureId} className="vh-commitment-row">
                    <div className="vh-commitment-main">
                      <div className="vh-commitment-badges">
                        <span className="vh-deferred-pill num">
                          {m.selfTalkPercent}% talk share
                        </span>
                        <span className="vh-meta-fact num">
                          {formatHoursMinutes(m.durationMs)}
                        </span>
                        <span className="vh-meta-fact num">
                          {m.openCommitmentsCount} tasks
                        </span>
                      </div>
                      <button
                        type="button"
                        className="vh-inline-link"
                        onClick={() => onOpenCapture(m.captureId)}
                      >
                        {m.title}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Private Self-Coaching: Deterministic Filler & Hedging Words */}
          <div className="vh-scrub-section">
            <h3 className="vh-setting-heading">
              Private Speech &amp; Clarity Check (Your Raw Transcript)
            </h3>
            <div className="vh-brief-card">
              <div className="vh-hub-metrics-row">
                <span className="vh-meta-pill num">
                  {review.fillerReport.totalSpokenWords} words spoken
                </span>
                <span className="vh-meta-pill num">
                  {review.fillerReport.totalFillerCount} fillers ({fillerRate} / 100 words)
                </span>
                <span className="vh-meta-pill num">
                  {review.fillerReport.hedgingPhraseCount} hedging phrases
                </span>
              </div>

              {review.fillerReport.topFillers.length > 0 ? (
                <div className="vh-commitment-list">
                  {review.fillerReport.topFillers.slice(0, 6).map((hit) => (
                    <div key={hit.word} className="vh-commitment-row">
                      <div className="vh-commitment-main">
                        <div className="vh-commitment-badges">
                          <span className="vh-dir-badge is-i-owe">
                            &ldquo;{hit.word}&rdquo; ×{hit.count}
                          </span>
                          <button
                            type="button"
                            className="vh-inline-link"
                            onClick={() =>
                              onOpenCapture(hit.exampleCaptureId, hit.sourceMs)
                            }
                          >
                            {hit.exampleCaptureTitle}
                          </button>
                        </div>
                        <p className="vh-muted-copy">{hit.exampleExcerpt}</p>
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="vh-muted-copy">
                  Clean delivery — no significant filler word clusters detected in this period.
                </p>
              )}
            </div>
          </div>

          {/* Context / Prep Contradictions ("You already knew this!") */}
          {review.prepContradictions.length > 0 && (
            <div className="vh-scrub-section">
              <h3 className="vh-setting-heading">
                Context Check (Already Covered Previously)
              </h3>
              <div className="vh-commitment-list">
                {review.prepContradictions.map((hint, idx) => (
                  <div
                    key={`${hint.captureId}-${idx}`}
                    className="vh-commitment-row"
                  >
                    <div className="vh-commitment-main">
                      <div className="vh-commitment-badges">
                        <span className="vh-deferred-pill">
                          Topic: {hint.sharedTopic}
                        </span>
                      </div>
                      <p className="vh-commitment-text">
                        In{" "}
                        <button
                          type="button"
                          className="vh-inline-link"
                          onClick={() =>
                            onOpenCapture(hint.captureId, hint.sourceMs)
                          }
                        >
                          {hint.captureTitle}
                        </button>{" "}
                        you said &ldquo;{hint.spokenPhrase}&rdquo;, yet you already covered this in{" "}
                        <button
                          type="button"
                          className="vh-inline-link"
                          onClick={() => onOpenCapture(hint.priorCaptureId)}
                        >
                          {hint.priorCaptureTitle}
                        </button>
                        .
                      </p>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Private Energy & Friction Mirror */}
          {review.toneItems.length > 0 && (
            <div className="vh-scrub-section">
              <h3 className="vh-setting-heading">
                Private Energy &amp; Tone Mirror ({review.constructiveCount}{" "}
                constructive · {review.highFrictionCount} high-friction)
              </h3>
              <div className="vh-commitment-list">
                {review.toneItems.map((item) => (
                  <div key={item.captureId} className="vh-commitment-row">
                    <div className="vh-commitment-main">
                      <div className="vh-commitment-badges">
                        <span
                          className={`vh-dir-badge ${
                            item.tone === "constructive"
                              ? "is-they-owe"
                              : item.tone === "high_friction"
                                ? "is-i-owe"
                                : ""
                          }`}
                        >
                          {item.tone === "high_friction"
                            ? "High Friction / Escalation"
                            : item.tone === "constructive"
                              ? "Constructive"
                              : "Neutral"}
                        </span>
                        <button
                          type="button"
                          className="vh-inline-link"
                          onClick={() => onOpenCapture(item.captureId)}
                        >
                          {item.title}
                        </button>
                      </div>
                      <p className="vh-muted-copy">{item.signalSummary}</p>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </>
      )}
    </section>
  );
}
