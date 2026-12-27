import React, { useEffect, useRef, useState } from "react";
import type { LiveContextCard, VoiceyCompanionPrefs } from "../types";
import { IconClose, IconGitBranch } from "./Icons";

export interface VoiceyOverlayProps {
  prefs: VoiceyCompanionPrefs | null;
  cards: LiveContextCard[];
  isRecording: boolean;
  suppressAutoExpand?: boolean;
  onOpenCapture: (captureId: string) => void;
  onDismissCard: (cardKey: string) => void;
  onSimulateScan?: () => Promise<void>;
}

/**
 * Floating glass audio-bubble companion ("Voicey").
 * Reacts subtly to pointer proximity via transform without triggering React re-renders,
 * and waves softly when live meeting context (GitHub PR/Issue, commitment, past note) is found.
 */
export function VoiceyOverlay({
  prefs,
  cards,
  isRecording,
  suppressAutoExpand = false,
  onOpenCapture,
  onDismissCard,
  onSimulateScan,
}: VoiceyOverlayProps): React.ReactElement | null {
  const [expanded, setExpanded] = useState(false);
  const orbRef = useRef<HTMLButtonElement | null>(null);
  const eyeGroupRef = useRef<SVGGElement | null>(null);
  const lastAutoExpandedSigRef = useRef<string>("");

  useEffect(() => {
    if (!prefs?.enabled || !prefs.reactToCursor) return;
    let cx = 0;
    let cy = 0;
    let rafId = 0;
    let lastX = 0;
    let lastY = 0;

    const measure = () => {
      const orb = orbRef.current;
      if (!orb) return;
      const rect = orb.getBoundingClientRect();
      cx = rect.left + rect.width / 2;
      cy = rect.top + rect.height / 2;
    };
    measure();

    const apply = () => {
      rafId = 0;
      const eyes = eyeGroupRef.current;
      if (!eyes) return;
      const dx = lastX - cx;
      const dy = lastY - cy;
      const dist = Math.hypot(dx, dy);
      if (dist > 340) {
        eyes.removeAttribute("transform");
        return;
      }
      const safeDist = dist || 1;
      const maxOffset = 2.4;
      const ox = (dx / safeDist) * Math.min(maxOffset, safeDist / 60);
      const oy = (dy / safeDist) * Math.min(maxOffset, safeDist / 60);
      eyes.setAttribute("transform", `translate(${ox.toFixed(2)}, ${oy.toFixed(2)})`);
    };

    const onMove = (e: MouseEvent) => {
      lastX = e.clientX;
      lastY = e.clientY;
      if (!rafId) {
        rafId = window.requestAnimationFrame(apply);
      }
    };

    window.addEventListener("mousemove", onMove, { passive: true });
    window.addEventListener("resize", measure, { passive: true });
    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("resize", measure);
    };
  }, [prefs?.enabled, prefs?.reactToCursor]);

  useEffect(() => {
    if (suppressAutoExpand) {
      setExpanded(false);
    }
  }, [suppressAutoExpand]);

  const cardSig = cards.map((c) => c.cardKey).join("|");
  useEffect(() => {
    if (
      isRecording &&
      !suppressAutoExpand &&
      cards.length > 0 &&
      prefs?.liveContextPopups &&
      cardSig !== lastAutoExpandedSigRef.current
    ) {
      lastAutoExpandedSigRef.current = cardSig;
      setExpanded(true);
    }
  }, [cardSig, cards.length, isRecording, prefs?.liveContextPopups, suppressAutoExpand]);

  if (!prefs?.enabled) return null;

  const name = prefs.companionName || "Voicey";
  const hasAlert = cards.length > 0;

  return (
    <div
      className="vh-voicey-dock"
      aria-label={`${name} live assistant`}
    >
      {expanded && !suppressAutoExpand && (
        <div
          className="vh-voicey-popover"
          role="region"
          aria-label={`${name} context suggestions`}
        >
          <div className="vh-card-head-row">
            <strong>
              {name}
              {isRecording ? " · Listening" : ""}
            </strong>
            <div className="vh-inline-actions">
              {onSimulateScan && (
                <button
                  type="button"
                  className="vh-ghost-pill"
                  onClick={() => void onSimulateScan()}
                >
                  Scan
                </button>
              )}
              <button
                type="button"
                className="vh-icon-pill vh-icon-pill-sm"
                onClick={() => setExpanded(false)}
                aria-label={`Minimize ${name}`}
                title="Close"
              >
                <IconClose size={14} />
              </button>
            </div>
          </div>

          {cards.length === 0 ? (
            <p className="vh-muted-copy">
              Standing by for GitHub PRs, issues, or open commitments.
            </p>
          ) : (
            <div className="vh-voicey-card-list">
              {cards.map((card) => (
                <div key={card.cardKey} className="vh-voicey-card">
                  <div className="vh-commitment-badges">
                    <span className="vh-dir-badge is-i-owe">
                      {card.kind === "github_pr" ? (
                        <>
                          <IconGitBranch size={11} /> PR
                        </>
                      ) : card.kind === "github_issue" ? (
                        <>
                          <IconGitBranch size={11} /> Issue
                        </>
                      ) : card.kind === "commitment" ? (
                        "Commitment"
                      ) : card.kind === "skill_match" ? (
                        "Skill"
                      ) : (
                        "Past Note"
                      )}
                    </span>
                    <span className="vh-meta-fact">{card.reason}</span>
                  </div>
                  <strong className="vh-voicey-card-title">{card.title}</strong>
                  <p className="vh-muted-copy">{card.subtitle}</p>
                  <div className="vh-inline-actions">
                    {card.url && (
                      <a
                        className="vh-pill-btn vh-pill-btn-primary"
                        href={card.url}
                        target="_blank"
                        rel="noopener noreferrer"
                      >
                        Open Link
                      </a>
                    )}
                    {card.captureId && (
                      <button
                        type="button"
                        className="vh-pill-btn"
                        onClick={() => onOpenCapture(card.captureId!)}
                      >
                        Open Note
                      </button>
                    )}
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      onClick={() => onDismissCard(card.cardKey)}
                    >
                      Dismiss
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      <button
        ref={orbRef}
        type="button"
        className={`vh-voicey-orb ${hasAlert ? "is-alert" : ""} ${
          isRecording ? "is-listening" : ""
        }`}
        onClick={() => setExpanded((v) => !v)}
        aria-label={`Toggle ${name} assistant${hasAlert ? ` (${cards.length} suggestions)` : ""}`}
        aria-expanded={expanded}
        title={
          hasAlert
            ? `${name} found ${cards.length} relevant link${cards.length === 1 ? "" : "s"}`
            : `${name} — Live context assistant`
        }
      >
        <svg
          width="32"
          height="32"
          viewBox="0 0 36 36"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M18 4C10.3 4 4 10.1 4 17.6c0 4.3 2 8.1 5.2 10.6L8 32l5.1-1.9c1.5.5 3.2.8 4.9.8 7.7 0 14-6.1 14-13.3C32 10.1 25.7 4 18 4z"
            fill="currentColor"
            fillOpacity="0.14"
            stroke="currentColor"
            strokeWidth="1.6"
          />
          <g ref={eyeGroupRef}>
            <line
              x1="13"
              y1="14.5"
              x2="13"
              y2="20.5"
              stroke="var(--accent-text)"
              strokeWidth="2.4"
              strokeLinecap="round"
            />
            <line
              x1="18"
              y1="12.5"
              x2="18"
              y2="22.5"
              stroke="currentColor"
              strokeWidth="2.4"
              strokeLinecap="round"
            />
            <line
              x1="23"
              y1="14.5"
              x2="23"
              y2="20.5"
              stroke="var(--accent-text)"
              strokeWidth="2.4"
              strokeLinecap="round"
            />
          </g>
        </svg>
        {hasAlert && (
          <span className="vh-voicey-count num">{cards.length}</span>
        )}
      </button>
    </div>
  );
}
