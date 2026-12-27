import React, { useEffect, useState } from "react";
import type { ClientRecapDraft, PseudonymizeResult } from "../types";
import { IconClose, IconCopy, IconLock, IconSend, IconShield } from "./Icons";

export interface ClientRecapModalProps {
  open: boolean;
  draft: ClientRecapDraft | null;
  pseudonymized: PseudonymizeResult | null;
  loading: boolean;
  onClose: () => void;
  onRequestPseudonymize: () => Promise<void>;
  onCopySuccess: (msg: string) => void;
  onSkillFeedback?: (
    skillId: string,
    captureId: string,
    stage: string,
    feedback: number
  ) => Promise<void>;
}

export function ClientRecapModal({
  open,
  draft,
  pseudonymized,
  loading,
  onClose,
  onRequestPseudonymize,
  onCopySuccess,
  onSkillFeedback,
}: ClientRecapModalProps): React.ReactElement | null {
  const [activeTab, setActiveTab] = useState<"recap" | "pseudonymized">("recap");
  const [subject, setSubject] = useState("");
  const [bodyMd, setBodyMd] = useState("");
  const [ratedFeedback, setRatedFeedback] = useState<number | null>(null);
  const [ratingBusy, setRatingBusy] = useState(false);

  useEffect(() => {
    if (draft) {
      setSubject(draft.subject);
      setBodyMd(draft.bodyMd);
      setActiveTab("recap");
      setRatedFeedback(null);
    }
  }, [draft]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleCopyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onCopySuccess(`${label} copied to clipboard.`);
    } catch {
      onCopySuccess(`${label} ready (clipboard unavailable in preview).`);
    }
  };

  const mailtoHref = `mailto:?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(bodyMd)}`;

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
        aria-label="Client Recap"
      >
        <header className="vh-settings-header">
          <h2>Client Recap</h2>
          <button
            type="button"
            className="vh-icon-pill"
            onClick={onClose}
            aria-label="Close Client Recap"
            title="Close"
          >
            <IconClose size={16} />
          </button>
        </header>

        <div className="vh-firewall-banner" role="status">
          <IconLock size={14} />
          <span>
            <strong>Private Notes Excluded</strong> — Scratchpad notes never leave this workspace.
          </span>
        </div>

        <nav className="vh-settings-tabs" aria-label="Recap modes">
          <button
            type="button"
            className={`vh-seg-pill ${activeTab === "recap" ? "is-active" : ""}`}
            onClick={() => setActiveTab("recap")}
          >
            <IconSend size={13} />
            <span>Client Recap Draft</span>
          </button>
          <button
            type="button"
            className={`vh-seg-pill ${
              activeTab === "pseudonymized" ? "is-active" : ""
            }`}
            onClick={() => {
              setActiveTab("pseudonymized");
              if (!pseudonymized) void onRequestPseudonymize();
            }}
          >
            <IconShield size={13} />
            <span>PII-Safe Transcript (MCP / Claude)</span>
          </button>
        </nav>

        <div className="vh-settings-body">
          {loading ? (
            <p className="vh-muted-copy">Preparing draft…</p>
          ) : activeTab === "recap" ? (
            <div className="vh-settings-stack">
              {draft?.appliedSkillId && draft?.appliedSkillName && (
                <div className="vh-skill-pill" role="status">
                  <span>Skill applied: {draft.appliedSkillName}</span>
                  {onSkillFeedback && (
                    <div className="vh-inline-actions">
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        aria-label={`Mark skill ${draft.appliedSkillName} helpful`}
                        disabled={ratedFeedback !== null || ratingBusy}
                        onClick={() => {
                          setRatingBusy(true);
                          void onSkillFeedback(
                            draft.appliedSkillId!,
                            draft.captureId,
                            "client_recap",
                            1
                          )
                            .then(() => setRatedFeedback(1))
                            .finally(() => setRatingBusy(false));
                        }}
                      >
                        {ratedFeedback === 1 ? "Helpful ✓" : "Helpful"}
                      </button>
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        aria-label={`Mark skill ${draft.appliedSkillName} needs tweak`}
                        disabled={ratedFeedback !== null || ratingBusy}
                        onClick={() => {
                          setRatingBusy(true);
                          void onSkillFeedback(
                            draft.appliedSkillId!,
                            draft.captureId,
                            "client_recap",
                            -1
                          )
                            .then(() => setRatedFeedback(-1))
                            .finally(() => setRatingBusy(false));
                        }}
                      >
                        {ratedFeedback === -1 ? "Noted" : "Needs tweak"}
                      </button>
                    </div>
                  )}
                </div>
              )}

              <label className="vh-field-stack">
                <span className="vh-micro-label">Subject</span>
                <input
                  type="text"
                  className="vh-pill-input"
                  value={subject}
                  onChange={(e) => setSubject(e.target.value)}
                  aria-label="Recap subject"
                />
              </label>

              <label className="vh-field-stack">
                <span className="vh-micro-label">
                  Audience-Safe Markdown Body ({draft?.includedCommitmentsCount ?? 0} open next steps)
                </span>
                <textarea
                  className="vh-textarea vh-recap-textarea"
                  rows={11}
                  value={bodyMd}
                  onChange={(e) => setBodyMd(e.target.value)}
                  aria-label="Recap body"
                />
              </label>

              <div className="vh-inline-actions">
                <button
                  type="button"
                  className="vh-pill-btn vh-pill-btn-primary"
                  onClick={() =>
                    void handleCopyText(`${subject}\n\n${bodyMd}`, "Client Recap")
                  }
                >
                  <IconCopy size={14} />
                  <span>Copy Recap</span>
                </button>
                <a className="vh-pill-btn" href={mailtoHref}>
                  <IconSend size={14} />
                  <span>Open in Email</span>
                </a>
              </div>
            </div>
          ) : (
            <div className="vh-settings-stack">
              <p className="vh-muted-copy">
                Locally replaces emails, IBANs, phone numbers, and known names with deterministic placeholders before pasting into external AI tools.
              </p>
              {pseudonymized && pseudonymized.replacements.length > 0 && (
                <div className="vh-redaction-chips" aria-label="Redacted entities">
                  {pseudonymized.replacements.map(([ph]) => (
                    <span key={ph} className="vh-meta-pill num">
                      {ph}
                    </span>
                  ))}
                </div>
              )}
              <textarea
                className="vh-textarea vh-recap-textarea"
                rows={11}
                readOnly
                value={pseudonymized?.sanitizedText ?? "Running local PII pseudonymizer…"}
                aria-label="Pseudonymized transcript"
              />
              <div className="vh-inline-actions">
                <button
                  type="button"
                  className="vh-pill-btn vh-pill-btn-primary"
                  disabled={!pseudonymized}
                  onClick={() =>
                    pseudonymized &&
                    void handleCopyText(
                      pseudonymized.sanitizedText,
                      "Pseudonymized transcript"
                    )
                  }
                >
                  <IconCopy size={14} />
                  <span>Copy Pseudonymized Text</span>
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
