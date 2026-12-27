import React, { useState } from "react";
import {
  MAX_WORKSPACE_CONTEXT_TOKENS,
  type AddWorkspaceContextSourceInput,
  type ConfirmMemoryCardInput,
  type ConfirmMemoryCardResult,
  type ContextSourceKind,
  type HarnessMemorySnapshot,
  type HarnessVocabEntry,
  type SelfHealReport,
  type UpsertHarnessVocabInput,
  type WorkspaceContextSource,
} from "../types";
import { GlassSelect } from "./GlassSelect";

export interface MemorySectionProps {
  harnessMemory: HarnessMemorySnapshot | null;
  activeWorkspaceId: string;
  onConfirmMemoryCard?: (input: ConfirmMemoryCardInput) => Promise<ConfirmMemoryCardResult>;
  onIgnoreMemoryCard?: (cardId: string) => Promise<HarnessVocabEntry>;
  onUpsertHarnessVocab?: (input: UpsertHarnessVocabInput) => Promise<HarnessVocabEntry>;
  onDeleteHarnessVocab?: (vocabId: string) => Promise<void>;
  onSelfHealVocab?: (vocabId: string) => Promise<SelfHealReport>;
  onAddContextSource?: (input: AddWorkspaceContextSourceInput) => Promise<WorkspaceContextSource>;
  onToggleContextSource?: (sourceId: string, enabled: boolean) => Promise<WorkspaceContextSource>;
  onRemoveContextSource?: (sourceId: string) => Promise<void>;
}

const CONTEXT_KIND_OPTIONS: ReadonlyArray<{ value: ContextSourceKind; label: string }> = [
  { value: "git_repo", label: "Git Repository" },
  { value: "directory", label: "Directory" },
  { value: "note", label: "Note" },
];

const CONTEXT_KIND_LABELS: Record<ContextSourceKind, string> = {
  git_repo: "Git Repo",
  directory: "Directory",
  note: "Note",
};

export function MemorySection({
  harnessMemory,
  activeWorkspaceId,
  onConfirmMemoryCard,
  onIgnoreMemoryCard,
  onUpsertHarnessVocab,
  onDeleteHarnessVocab,
  onSelfHealVocab,
  onAddContextSource,
  onToggleContextSource,
  onRemoveContextSource,
}: MemorySectionProps): React.ReactElement {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [cardDrafts, setCardDrafts] = useState<Record<string, string>>({});
  const [wrongInput, setWrongInput] = useState("");
  const [canonicalInput, setCanonicalInput] = useState("");
  const [ctxKind, setCtxKind] = useState<ContextSourceKind>("git_repo");
  const [ctxLabel, setCtxLabel] = useState("");
  const [ctxPathOrNote, setCtxPathOrNote] = useState("");

  const memoryCards = harnessMemory?.memoryCards ?? [];
  const vocabulary = harnessMemory?.vocabulary ?? [];
  const context = harnessMemory?.context ?? null;
  const contextSources = context?.sources ?? [];
  const totalTokens = context?.totalEstimatedTokens ?? 0;
  const maxBudget = context?.maxTokenBudget ?? MAX_WORKSPACE_CONTEXT_TOKENS;

  const run = async (id: string, fn: () => Promise<string | void>, fallback: string) => {
    setBusyId(id);
    setStatusMsg(null);
    try {
      const msg = await fn();
      setStatusMsg(typeof msg === "string" && msg ? msg : fallback);
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="vh-settings-stack" aria-label="Harness memory workspace">
      {statusMsg && (
        <div className="vh-settings-notice" role="status">
          {statusMsg}
        </div>
      )}

      <div className="vh-setting-card" aria-label="Pending memory cards">
        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Pending Memory Cards</h3>
            <p className="vh-muted-copy">
              Confirm recurring terms to save to workspace vocabulary and heal past transcripts.
            </p>
          </div>
          {memoryCards.length > 0 && (
            <span className="vh-rec-badge num">{memoryCards.length} pending</span>
          )}
        </div>

        {memoryCards.length === 0 ? (
          <p className="vh-muted-copy">
            No pending memory cards. Domain terms spotted during transcription will appear here.
          </p>
        ) : (
          <div className="vh-model-table">
            {memoryCards.map((card) => {
              const draftTerm =
                cardDrafts[card.id] ?? (card.canonicalTerm || card.candidates[0] || "");
              return (
                <div key={card.id} className="vh-update-box vh-skill-card">
                  <span className="vh-model-name">
                    {card.wrongVariant}
                    <span className="vh-meta-pill num">{Math.round(card.confidence * 100)}%</span>
                    {card.captureTitle && <span className="vh-role-badge">{card.captureTitle}</span>}
                  </span>
                  {card.contextSentence && (
                    <p className="vh-muted-copy">“{card.contextSentence}”</p>
                  )}
                  {card.candidates.length > 0 && (
                    <div className="vh-theme-pills" role="group" aria-label="Suggested terms">
                      {card.candidates.map((cand) => (
                        <button
                          key={cand}
                          type="button"
                          className={`vh-ghost-pill ${draftTerm === cand ? "is-pinned" : ""}`}
                          onClick={() => setCardDrafts((prev) => ({ ...prev, [card.id]: cand }))}
                        >
                          {cand}
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="vh-inline-add">
                    <input
                      type="text"
                      className="vh-pill-input"
                      placeholder="Canonical term…"
                      value={draftTerm}
                      onChange={(e) =>
                        setCardDrafts((prev) => ({ ...prev, [card.id]: e.target.value }))
                      }
                      aria-label={`Canonical term for ${card.wrongVariant}`}
                    />
                    {onConfirmMemoryCard && (
                      <button
                        type="button"
                        className="vh-pill-btn vh-pill-btn-primary"
                        disabled={!draftTerm.trim() || busyId === `conf-${card.id}`}
                        onClick={() =>
                          void run(
                            `conf-${card.id}`,
                            async () => {
                              const term = draftTerm.trim();
                              const res = await onConfirmMemoryCard({
                                cardId: card.id,
                                canonicalTerm: term,
                                selfHeal: true,
                              });
                              const healed = res.healReport?.totalReplacements ?? 0;
                              return healed > 0
                                ? `Saved "${card.wrongVariant}" → "${term}" and healed ${healed} occurrence(s).`
                                : `Saved "${card.wrongVariant}" → "${term}".`;
                            },
                            "Memory card confirmed."
                          )
                        }
                      >
                        {busyId === `conf-${card.id}` ? "Healing…" : "Confirm & Heal"}
                      </button>
                    )}
                    {onIgnoreMemoryCard && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        disabled={busyId === `ign-${card.id}`}
                        onClick={() =>
                          void run(
                            `ign-${card.id}`,
                            async () => { await onIgnoreMemoryCard(card.id); },
                            `Ignored "${card.wrongVariant}".`
                          )
                        }
                      >
                        Ignore
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <div className="vh-setting-card" aria-label="Workspace vocabulary">
        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Workspace Vocabulary</h3>
            <p className="vh-muted-copy">
              Active terminology mappings applied to transcription and retroactive transcript healing.
            </p>
          </div>
          <span className="vh-meta-pill num">
            {vocabulary.length} {vocabulary.length === 1 ? "term" : "terms"}
          </span>
        </div>

        {onUpsertHarnessVocab && (
          <form
            className="vh-inline-add"
            onSubmit={(e) => {
              e.preventDefault();
              const wrong = wrongInput.trim();
              const canonical = canonicalInput.trim();
              if (!wrong || !canonical) return;
              void run(
                "add-vocab",
                async () => {
                  await onUpsertHarnessVocab({
                    workspaceId: activeWorkspaceId,
                    wrongVariant: wrong,
                    canonicalTerm: canonical,
                    status: "active",
                  });
                  setWrongInput("");
                  setCanonicalInput("");
                  return `Added "${wrong}" → "${canonical}".`;
                },
                "Vocabulary term added."
              );
            }}
          >
            <input
              type="text"
              className="vh-pill-input"
              placeholder="Wrong variant"
              value={wrongInput}
              onChange={(e) => setWrongInput(e.target.value)}
              aria-label="Wrong variant"
            />
            <input
              type="text"
              className="vh-pill-input"
              placeholder="Canonical term"
              value={canonicalInput}
              onChange={(e) => setCanonicalInput(e.target.value)}
              aria-label="Canonical term"
            />
            <button
              type="submit"
              className="vh-pill-btn vh-pill-btn-primary"
              disabled={!wrongInput.trim() || !canonicalInput.trim() || busyId === "add-vocab"}
            >
              Add Term
            </button>
          </form>
        )}

        {vocabulary.length === 0 ? (
          <p className="vh-muted-copy">
            No vocabulary mappings yet. Add a term above or confirm a memory card.
          </p>
        ) : (
          <div className="vh-model-table">
            {vocabulary.map((entry) => (
              <div key={entry.id} className="vh-model-row">
                <div className="vh-model-meta">
                  <span className="vh-model-name">
                    {entry.wrongVariant} → {entry.canonicalTerm}
                  </span>
                </div>
                <div className="vh-model-actions">
                  {onSelfHealVocab && (
                    <button
                      type="button"
                      className="vh-pill-btn"
                      disabled={busyId === `heal-${entry.id}`}
                      onClick={() =>
                        void run(
                          `heal-${entry.id}`,
                          async () => {
                            const rep = await onSelfHealVocab(entry.id);
                            return rep.totalReplacements > 0
                              ? `Healed ${rep.totalReplacements} occurrence(s) across ${rep.healedCaptureIds.length} capture(s).`
                              : `No unhealed matches found for "${entry.wrongVariant}".`;
                          },
                          "Self-heal completed."
                        )
                      }
                    >
                      {busyId === `heal-${entry.id}` ? "Healing…" : "1-Click Self-Heal"}
                    </button>
                  )}
                  {onDeleteHarnessVocab && (
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      disabled={busyId === `del-voc-${entry.id}`}
                      onClick={() =>
                        void run(
                          `del-voc-${entry.id}`,
                          () => onDeleteHarnessVocab(entry.id),
                          `Deleted "${entry.wrongVariant}".`
                        )
                      }
                    >
                      Delete
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="vh-setting-card" aria-label="Linked project context">
        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Linked Project Context</h3>
            <p className="vh-muted-copy">
              Local Git repositories, directories, or notes assembled into workspace context.
            </p>
          </div>
          <span className="vh-meta-pill num">
            {totalTokens} / {maxBudget} tok
          </span>
        </div>

        {onAddContextSource && (
          <form
            className="vh-form-grid"
            onSubmit={(e) => {
              e.preventDefault();
              const value = ctxPathOrNote.trim();
              if (!value) return;
              void run(
                "add-ctx",
                async () => {
                  await onAddContextSource({
                    workspaceId: activeWorkspaceId,
                    sourceKind: ctxKind,
                    label: ctxLabel.trim() || null,
                    pathOrContent: value,
                  });
                  setCtxLabel("");
                  setCtxPathOrNote("");
                },
                "Context source linked."
              );
            }}
          >
            <input
              type="text"
              className="vh-pill-input"
              placeholder="Label (optional)"
              value={ctxLabel}
              onChange={(e) => setCtxLabel(e.target.value)}
              aria-label="Context source label"
            />
            <GlassSelect
              value={ctxKind}
              options={CONTEXT_KIND_OPTIONS}
              ariaLabel="Context source type"
              onChange={setCtxKind}
            />
            {ctxKind === "note" ? (
              <textarea
                className="vh-textarea"
                rows={3}
                placeholder="Project note, domain glossary, or background…"
                value={ctxPathOrNote}
                onChange={(e) => setCtxPathOrNote(e.target.value)}
                aria-label="Context note content"
              />
            ) : (
              <input
                type="text"
                className="vh-pill-input"
                placeholder={ctxKind === "git_repo" ? "/path/to/git/repository" : "/path/to/directory"}
                value={ctxPathOrNote}
                onChange={(e) => setCtxPathOrNote(e.target.value)}
                aria-label="Context source path"
              />
            )}
            <div className="vh-inline-actions">
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={!ctxPathOrNote.trim() || busyId === "add-ctx"}
              >
                {busyId === "add-ctx" ? "Adding…" : "Add Context"}
              </button>
            </div>
          </form>
        )}

        {contextSources.length === 0 ? (
          <p className="vh-muted-copy">
            No context sources linked yet. Add a local repository, directory, or note above.
          </p>
        ) : (
          <div className="vh-model-table">
            {contextSources.map((preview) => {
              const src = preview.source;
              return (
                <div key={src.id} className="vh-model-row">
                  <div className="vh-model-meta">
                    <span className="vh-model-name">
                      {src.label}
                      <span className="vh-role-badge">{CONTEXT_KIND_LABELS[src.sourceKind]}</span>
                      <span className="vh-meta-pill num">{preview.estimatedTokens} tok</span>
                    </span>
                    <span className="vh-muted-copy">
                      {src.pathOrContent}
                      {preview.gitBranch ? ` · ${preview.gitBranch}` : ""}
                      {!preview.reachable ? ` · ${preview.statusNote ?? "Unreachable"}` : ""}
                    </span>
                  </div>
                  <div className="vh-model-actions">
                    {onToggleContextSource && (
                      <button
                        type="button"
                        role="switch"
                        aria-checked={src.enabled}
                        aria-label={`Toggle context source ${src.label}`}
                        className={`vh-switch ${src.enabled ? "is-on" : ""}`}
                        disabled={busyId === `tog-ctx-${src.id}`}
                        onClick={() =>
                          void run(
                            `tog-ctx-${src.id}`,
                            async () => { await onToggleContextSource(src.id, !src.enabled); },
                            src.enabled ? `Paused "${src.label}".` : `Enabled "${src.label}".`
                          )
                        }
                      >
                        <span className="vh-switch-thumb" />
                      </button>
                    )}
                    {onRemoveContextSource && (
                      <button
                        type="button"
                        className="vh-ghost-pill"
                        disabled={busyId === `rm-ctx-${src.id}`}
                        onClick={() =>
                          void run(
                            `rm-ctx-${src.id}`,
                            () => onRemoveContextSource(src.id),
                            `Removed "${src.label}".`
                          )
                        }
                      >
                        Remove
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
