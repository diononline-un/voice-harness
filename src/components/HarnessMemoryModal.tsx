import React, { useCallback, useEffect, useRef, useState } from "react";
import { formatDurationMs, type VhIpcClient } from "../lib/ipc";
import {
  MAX_WORKSPACE_CONTEXT_TOKENS,
  type ContextSourceKind,
  type HarnessMemorySnapshot,
  type HarnessVocabEntry,
  type HarnessVocabStatus,
  type TelemetrySnapshot,
} from "../types";
import { Icon } from "./Icons";

export type HarnessMemoryTab = "cards" | "vocabulary" | "context";

export interface HarnessMemoryModalProps {
  isOpen: boolean;
  initialTab?: HarnessMemoryTab;
  workspaceId: string;
  workspaceName: string;
  client: VhIpcClient;
  onClose: () => void;
  onMemoryMutated: (nextTelemetry: TelemetrySnapshot) => Promise<void> | void;
  onSeekCaptureSnippet?: (captureId: string, startMs: number) => void;
}

function renderHighlightedContext(
  sentence: string | null,
  wrongVariant: string
): React.ReactNode {
  const base = sentence && sentence.trim() ? sentence.trim() : wrongVariant;
  const target = wrongVariant.trim();
  if (!target) return base;

  const escaped = target.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(`(${escaped})`, "gi");
  const parts = base.split(re);

  return parts.map((part, idx) =>
    part.toLowerCase() === target.toLowerCase() ? (
      <mark key={idx} className="memory-highlight">
        {part}
      </mark>
    ) : (
      <React.Fragment key={idx}>{part}</React.Fragment>
    )
  );
}

export function HarnessMemoryModal({
  isOpen,
  initialTab = "cards",
  workspaceId,
  workspaceName,
  client,
  onClose,
  onMemoryMutated,
  onSeekCaptureSnippet,
}: HarnessMemoryModalProps): React.ReactElement | null {
  const [activeTab, setActiveTab] = useState<HarnessMemoryTab>(initialTab);
  const [snapshot, setSnapshot] = useState<HarnessMemorySnapshot | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Per-card review state
  const [cardDrafts, setCardDrafts] = useState<Record<string, string>>({});
  const [selfHealEnabled, setSelfHealEnabled] = useState<boolean>(true);
  const [playingCardInfo, setPlayingCardInfo] = useState<{
    cardId: string;
    label: string;
  } | null>(null);

  // Vocabulary manual add / inline edit state
  const [newWrongVariant, setNewWrongVariant] = useState<string>("");
  const [newCanonicalTerm, setNewCanonicalTerm] = useState<string>("");
  const [editingVocabId, setEditingVocabId] = useState<string | null>(null);
  const [editWrongDraft, setEditWrongDraft] = useState<string>("");
  const [editCanonicalDraft, setEditCanonicalDraft] = useState<string>("");
  const [editStatusDraft, setEditStatusDraft] =
    useState<HarnessVocabStatus>("active");

  // Project Context add form state
  const [sourceKind, setSourceKind] = useState<ContextSourceKind>("git_repo");
  const [contextLabel, setContextLabel] = useState<string>("");
  const [pathOrContent, setPathOrContent] = useState<string>("");
  const [tokenBudgetDraft, setTokenBudgetDraft] = useState<string>("1500");

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const snippetTimerRef = useRef<number | null>(null);

  const stopSnippetPlayback = useCallback(() => {
    if (snippetTimerRef.current !== null) {
      window.clearTimeout(snippetTimerRef.current);
      snippetTimerRef.current = null;
    }
    if (audioRef.current) {
      try {
        audioRef.current.pause();
      } catch {
        // Headless jsdom media element safety
      }
      audioRef.current = null;
    }
  }, []);

  const loadSnapshot = useCallback(async (): Promise<HarnessMemorySnapshot | null> => {
    if (!workspaceId) return null;
    const snap = await client.getHarnessMemorySnapshot(workspaceId);
    setSnapshot(snap);
    setCardDrafts((prev) => {
      const next: Record<string, string> = {};
      for (const card of snap.memoryCards) {
        next[card.id] = prev[card.id] ?? card.canonicalTerm;
      }
      return next;
    });
    return snap;
  }, [client, workspaceId]);

  useEffect(() => {
    if (!isOpen || !workspaceId) {
      stopSnippetPlayback();
      setPlayingCardInfo(null);
      return;
    }
    setActiveTab(initialTab);
    setStatusMessage(null);
    setErrorMsg(null);
    void loadSnapshot().catch((err) => {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    });
    return () => {
      stopSnippetPlayback();
    };
  }, [initialTab, isOpen, loadSnapshot, stopSnippetPlayback, workspaceId]);

  if (!isOpen) return null;

  async function handlePlaySnippet(card: HarnessVocabEntry): Promise<void> {
    stopSnippetPlayback();
    const sMs = card.startMs ?? 0;
    const eMs = Math.max(sMs + 1_000, card.endMs ?? sMs + 3_000);
    const rangeLabel = `${formatDurationMs(sMs)} – ${formatDurationMs(eMs)}`;
    setPlayingCardInfo({
      cardId: card.id,
      label: `Playing snippet ${rangeLabel}`,
    });

    if (card.captureId && onSeekCaptureSnippet) {
      onSeekCaptureSnippet(card.captureId, sMs);
    }

    const isJsdom =
      typeof navigator !== "undefined" &&
      /jsdom/i.test(navigator.userAgent ?? "");

    if (card.captureId && !isJsdom) {
      try {
        const url = await client.getMediaStreamUrl(card.captureId);
        if (url && typeof Audio !== "undefined") {
          const audio = new Audio(url);
          audioRef.current = audio;
          audio.currentTime = sMs / 1000;
          audio.ontimeupdate = () => {
            if (audio.currentTime * 1000 >= eMs) {
              stopSnippetPlayback();
              setPlayingCardInfo((prev) =>
                prev?.cardId === card.id ? null : prev
              );
            }
          };
          const playPromise = audio.play();
          if (playPromise && typeof playPromise.catch === "function") {
            playPromise.catch(() => {});
          }
        }
      } catch {
        // Non-fatal when audio device is unavailable
      }
    }

    const durationToPlay = Math.min(8_000, Math.max(1_200, eMs - sMs));
    snippetTimerRef.current = window.setTimeout(() => {
      stopSnippetPlayback();
      setPlayingCardInfo((prev) =>
        prev?.cardId === card.id ? null : prev
      );
    }, durationToPlay);
  }

  async function handleConfirmCard(card: HarnessVocabEntry): Promise<void> {
    setErrorMsg(null);
    const chosenCanonical =
      (cardDrafts[card.id] ?? card.canonicalTerm).trim() || card.canonicalTerm;
    try {
      const res = await client.confirmMemoryCard({
        cardId: card.id,
        canonicalTerm: chosenCanonical,
        selfHeal: selfHealEnabled,
      });
      const healedCount = res.healReport?.healedBlockIds.length ?? 0;
      setStatusMessage(
        selfHealEnabled && healedCount > 0
          ? `Promoted "${chosenCanonical}" and healed ${healedCount} Transcript ${
              healedCount === 1 ? "block" : "blocks"
            }`
          : `Promoted "${chosenCanonical}" to active Harness Memory`
      );
      const nextSnap = await loadSnapshot();
      await onMemoryMutated(nextSnap?.telemetry ?? res.telemetry);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleIgnoreCard(card: HarnessVocabEntry): Promise<void> {
    setErrorMsg(null);
    try {
      await client.ignoreMemoryCard(card.id);
      setStatusMessage(`Ignored "${card.wrongVariant}"`);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleAddVocabSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    setErrorMsg(null);
    const wrong = newWrongVariant.trim();
    const canonical = newCanonicalTerm.trim();
    if (!wrong || !canonical) return;
    try {
      await client.upsertHarnessVocab({
        workspaceId,
        wrongVariant: wrong,
        canonicalTerm: canonical,
        status: "active",
      });
      setNewWrongVariant("");
      setNewCanonicalTerm("");
      setStatusMessage(`Added "${wrong}" -> "${canonical}" to Harness Memory`);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  function startEditVocab(entry: HarnessVocabEntry): void {
    setEditingVocabId(entry.id);
    setEditWrongDraft(entry.wrongVariant);
    setEditCanonicalDraft(entry.canonicalTerm);
    setEditStatusDraft(
      entry.status === "pending_card" ? "active" : entry.status
    );
  }

  async function handleSaveVocabEdit(entryId: string): Promise<void> {
    setErrorMsg(null);
    const wrong = editWrongDraft.trim();
    const canonical = editCanonicalDraft.trim();
    if (!wrong || !canonical) return;
    try {
      await client.upsertHarnessVocab({
        id: entryId,
        workspaceId,
        wrongVariant: wrong,
        canonicalTerm: canonical,
        status: editStatusDraft,
      });
      setEditingVocabId(null);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleDeleteVocab(entryId: string): Promise<void> {
    setErrorMsg(null);
    try {
      await client.deleteHarnessVocab(entryId);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleSelfHealVocab(entry: HarnessVocabEntry): Promise<void> {
    setErrorMsg(null);
    try {
      const report = await client.selfHealWorkspaceVocab(entry.id);
      const count = report.healedBlockIds.length;
      setStatusMessage(
        count > 0
          ? `Self-healed ${count} Transcript ${
              count === 1 ? "block" : "blocks"
            } for "${entry.canonicalTerm}"`
          : `No unhealed "${entry.wrongVariant}" occurrences found in ${workspaceName}`
      );
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleAttachContextSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    setErrorMsg(null);
    const trimmedTarget = pathOrContent.trim();
    if (!trimmedTarget) return;
    const parsedBudget = Number.parseInt(tokenBudgetDraft, 10);
    const tokenBudget = Number.isFinite(parsedBudget) ? parsedBudget : null;

    try {
      const created = await client.addWorkspaceContextSource({
        workspaceId,
        sourceKind,
        label: contextLabel.trim() || null,
        pathOrContent: trimmedTarget,
        tokenBudget,
      });
      setContextLabel("");
      setPathOrContent("");
      setStatusMessage(`Attached "${created.label}" to Workspace context`);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleToggleContextSource(
    sourceId: string,
    enabled: boolean
  ): Promise<void> {
    setErrorMsg(null);
    try {
      await client.toggleWorkspaceContextSource(sourceId, enabled);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRemoveContextSource(sourceId: string): Promise<void> {
    setErrorMsg(null);
    try {
      await client.removeWorkspaceContextSource(sourceId);
      const nextSnap = await loadSnapshot();
      if (nextSnap) {
        await onMemoryMutated(nextSnap.telemetry);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }

  const memoryCards = snapshot?.memoryCards ?? [];
  const vocabulary = snapshot?.vocabulary ?? [];
  const contextData = snapshot?.context ?? {
    workspaceId,
    maxTokenBudget: MAX_WORKSPACE_CONTEXT_TOKENS,
    totalEstimatedTokens: 0,
    wasTruncated: false,
    assembledText: "",
    sources: [],
  };
  const enabledSourceCount = contextData.sources.filter(
    (s) => s.source.enabled
  ).length;
  const budgetPct = Math.min(
    100,
    Math.round(
      (contextData.totalEstimatedTokens /
        Math.max(1, contextData.maxTokenBudget)) *
        100
    )
  );

  return (
    <div
      className="vh-modal-backdrop"
      onClick={onClose}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
    >
      <div
        className="vh-modal-dialog vh-modal-wide engine-modal-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Harness Memory"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="quiet-header-row">
          <div className="field-inline">
            <h2 className="vh-modal-title">Harness Memory</h2>
            <span className="kind-badge">{workspaceName}</span>
          </div>
          <button type="button" className="quiet-tab" onClick={onClose}>
            Close
          </button>
        </div>

        <div
          className="quiet-lens-bar"
          role="tablist"
          aria-label="Harness Memory sections"
        >
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeTab === "cards"}
            onClick={() => setActiveTab("cards")}
          >
            Memory Cards{" "}
            <span className="mono">({memoryCards.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeTab === "vocabulary"}
            onClick={() => setActiveTab("vocabulary")}
          >
            Vocabulary <span className="mono">({vocabulary.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeTab === "context"}
            onClick={() => setActiveTab("context")}
          >
            Project Context{" "}
            <span className="mono">({enabledSourceCount})</span>
          </button>
        </div>

        {statusMessage && (
          <p className="retention-notice" role="status">
            {statusMessage}
          </p>
        )}

        {errorMsg && (
          <p className="retention-notice" role="alert">
            {errorMsg}
          </p>
        )}

        <div className="engine-modal-scroll">
          {activeTab === "cards" && (
            <div className="memory-section-stack">
              <div className="quiet-header-row">
                <span className="field-label">
                  Confirm uncertain proper nouns and recurring transcription
                  near-misses for {workspaceName}
                </span>
                <label className="field-inline export-checkbox-label">
                  <input
                    type="checkbox"
                    className="todo-check"
                    checked={selfHealEnabled}
                    onChange={(e) => setSelfHealEnabled(e.target.checked)}
                  />
                  <span>Self-heal matching Transcripts</span>
                </label>
              </div>

              {playingCardInfo && (
                <p className="retention-notice mono" role="status">
                  {playingCardInfo.label}
                </p>
              )}

              {memoryCards.length === 0 ? (
                <div className="empty-box">
                  <p>No pending Memory Cards in this Workspace</p>
                </div>
              ) : (
                <div className="memory-card-list">
                  {memoryCards.map((card) => {
                    const draft =
                      cardDrafts[card.id] ?? card.canonicalTerm;
                    const sMs = card.startMs ?? 0;
                    const eMs = card.endMs ?? sMs;
                    const snippetRange =
                      card.startMs !== null
                        ? `${formatDurationMs(sMs)} – ${formatDurationMs(
                            Math.max(sMs, eMs)
                          )}`
                        : "00:00";

                    return (
                      <article
                        key={card.id}
                        className="memory-flashcard"
                        aria-label={`Memory Card for ${card.wrongVariant}`}
                      >
                        <div className="quiet-header-row">
                          <div className="field-inline">
                            <span className="meeting-title">
                              {card.captureTitle ?? "Workspace Capture"}
                            </span>
                            <span className="kind-badge mono">
                              {snippetRange}
                            </span>
                          </div>
                          <button
                            type="button"
                            className="btn"
                            aria-label={`Play snippet for ${card.wrongVariant}`}
                            onClick={() => void handlePlaySnippet(card)}
                          >
                            <Icon name="play" />
                            <span>Play snippet</span>
                          </button>
                        </div>

                        <blockquote className="memory-context-quote">
                          {renderHighlightedContext(
                            card.contextSentence,
                            card.wrongVariant
                          )}
                        </blockquote>

                        <div className="field-stack">
                          <span className="field-label">
                            Candidate spellings for{" "}
                            <span className="mono">
                              &quot;{card.wrongVariant}&quot;
                            </span>
                          </span>
                          <div className="chip-list">
                            {card.candidates.map((cand) => (
                              <button
                                key={cand}
                                type="button"
                                className="pill"
                                aria-label={`Candidate ${cand}`}
                                aria-pressed={draft === cand}
                                onClick={() =>
                                  setCardDrafts((prev) => ({
                                    ...prev,
                                    [card.id]: cand,
                                  }))
                                }
                              >
                                {cand}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="quiet-header-row">
                          <div className="field-inline input-grow">
                            <label
                              className="sr-only"
                              htmlFor={`vh-card-canon-${card.id}`}
                            >
                              Canonical spelling for {card.wrongVariant}
                            </label>
                            <input
                              id={`vh-card-canon-${card.id}`}
                              aria-label={`Canonical spelling for ${card.wrongVariant}`}
                              className="text-input input-grow"
                              type="text"
                              value={draft}
                              onChange={(e) =>
                                setCardDrafts((prev) => ({
                                  ...prev,
                                  [card.id]: e.target.value,
                                }))
                              }
                            />
                          </div>

                          <div className="field-inline">
                            <button
                              type="button"
                              className="btn"
                              aria-label={`Ignore Memory Card for ${card.wrongVariant}`}
                              onClick={() => void handleIgnoreCard(card)}
                            >
                              Ignore
                            </button>
                            <button
                              type="button"
                              className="btn btn-primary"
                              aria-label={
                                selfHealEnabled
                                  ? `Confirm & self-heal ${card.wrongVariant}`
                                  : `Confirm ${card.wrongVariant}`
                              }
                              onClick={() => void handleConfirmCard(card)}
                            >
                              {selfHealEnabled
                                ? "Confirm & self-heal"
                                : "Confirm"}
                            </button>
                          </div>
                        </div>
                      </article>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {activeTab === "vocabulary" && (
            <div className="memory-section-stack">
              <form
                className="polish-config-card"
                onSubmit={(e) => void handleAddVocabSubmit(e)}
                aria-label="Add Harness Memory term"
              >
                <span className="field-label">
                  Active terms guide local GGUF / Cloud STT hints and Polish
                  Profiles automatically
                </span>
                <div className="quiet-header-row">
                  <div className="field-inline input-grow">
                    <label className="sr-only" htmlFor="vh-vocab-wrong-input">
                      Spoken variant
                    </label>
                    <input
                      id="vh-vocab-wrong-input"
                      aria-label="Spoken variant"
                      className="text-input input-grow"
                      type="text"
                      placeholder="Spoken variant (e.g. rioku)"
                      value={newWrongVariant}
                      onChange={(e) => setNewWrongVariant(e.target.value)}
                    />
                    <label
                      className="sr-only"
                      htmlFor="vh-vocab-canonical-input"
                    >
                      Canonical spelling
                    </label>
                    <input
                      id="vh-vocab-canonical-input"
                      aria-label="Canonical spelling"
                      className="text-input input-grow"
                      type="text"
                      placeholder="Canonical spelling (e.g. Ryoku)"
                      value={newCanonicalTerm}
                      onChange={(e) => setNewCanonicalTerm(e.target.value)}
                    />
                  </div>
                  <button type="submit" className="btn btn-primary">
                    Add term
                  </button>
                </div>
              </form>

              {vocabulary.length === 0 ? (
                <div className="empty-box">
                  <p>No curated vocabulary mappings yet</p>
                </div>
              ) : (
                <div className="engine-model-list">
                  {vocabulary.map((entry) => {
                    const isEditing = editingVocabId === entry.id;
                    return (
                      <div key={entry.id} className="engine-model-row">
                        {isEditing ? (
                          <div className="quiet-header-row input-grow">
                            <div className="field-inline">
                              <input
                                aria-label={`Edit spoken variant for ${entry.wrongVariant}`}
                                className="text-input"
                                type="text"
                                value={editWrongDraft}
                                onChange={(e) =>
                                  setEditWrongDraft(e.target.value)
                                }
                              />
                              <input
                                aria-label={`Edit canonical spelling for ${entry.canonicalTerm}`}
                                className="text-input"
                                type="text"
                                value={editCanonicalDraft}
                                onChange={(e) =>
                                  setEditCanonicalDraft(e.target.value)
                                }
                              />
                              <select
                                aria-label="Entry status"
                                className="select-control"
                                value={editStatusDraft}
                                onChange={(e) =>
                                  setEditStatusDraft(
                                    e.target.value as HarnessVocabStatus
                                  )
                                }
                              >
                                <option value="active">Active</option>
                                <option value="ignored">Ignored</option>
                              </select>
                            </div>
                            <div className="field-inline">
                              <button
                                type="button"
                                className="btn btn-primary"
                                onClick={() =>
                                  void handleSaveVocabEdit(entry.id)
                                }
                              >
                                Save
                              </button>
                              <button
                                type="button"
                                className="quiet-tab"
                                onClick={() => setEditingVocabId(null)}
                              >
                                Cancel
                              </button>
                            </div>
                          </div>
                        ) : (
                          <>
                            <div className="field-inline">
                              <span className="mono field-label">
                                &quot;{entry.wrongVariant}&quot; -&gt;
                              </span>
                              <strong className="meeting-title">
                                {entry.canonicalTerm}
                              </strong>
                              <span className="kind-badge">
                                {entry.status === "ignored"
                                  ? "Ignored"
                                  : "Active"}
                              </span>
                            </div>
                            <div className="field-inline">
                              {entry.status === "active" && (
                                <button
                                  type="button"
                                  className="quiet-tab"
                                  onClick={() =>
                                    void handleSelfHealVocab(entry)
                                  }
                                >
                                  Self-heal transcripts
                                </button>
                              )}
                              <button
                                type="button"
                                className="quiet-tab"
                                onClick={() => startEditVocab(entry)}
                              >
                                Edit
                              </button>
                              <button
                                type="button"
                                className="quiet-tab"
                                onClick={() => void handleDeleteVocab(entry.id)}
                              >
                                Delete
                              </button>
                            </div>
                          </>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {activeTab === "context" && (
            <div className="memory-section-stack">
              <div className="probe-summary">
                <div className="quiet-header-row">
                  <span className="field-label">
                    Indexes GLOSSARY.md, README.md, active Git branch, recent
                    commits, and durable notes
                  </span>
                  <span
                    className="mono meeting-title"
                    aria-label="Context token usage"
                  >
                    {contextData.totalEstimatedTokens.toLocaleString("en-US")} /{" "}
                    {contextData.maxTokenBudget.toLocaleString("en-US")} tok
                  </span>
                </div>
                <div
                  className="context-budget-track"
                  role="progressbar"
                  aria-label="Workspace context token budget"
                  aria-valuemin={0}
                  aria-valuemax={contextData.maxTokenBudget}
                  aria-valuenow={contextData.totalEstimatedTokens}
                >
                  <span
                    className="context-budget-fill"
                    style={{ width: `${budgetPct}%` }}
                  />
                </div>
                {contextData.wasTruncated && (
                  <span className="field-label mono">
                    Truncated on line boundaries to fit 4,000-token cap
                  </span>
                )}
              </div>

              <form
                className="polish-config-card"
                onSubmit={(e) => void handleAttachContextSubmit(e)}
                aria-label="Attach Workspace context"
              >
                <div className="quiet-header-row">
                  <div className="field-inline">
                    <label
                      className="field-label"
                      htmlFor="vh-ctx-kind-select"
                    >
                      Kind
                    </label>
                    <select
                      id="vh-ctx-kind-select"
                      aria-label="Context source kind"
                      className="select-control"
                      value={sourceKind}
                      onChange={(e) => {
                        const nextKind = e.target.value as ContextSourceKind;
                        setSourceKind(nextKind);
                        setTokenBudgetDraft(
                          nextKind === "note" ? "800" : "1500"
                        );
                      }}
                    >
                      <option value="git_repo">Git repository</option>
                      <option value="directory">Directory</option>
                      <option value="note">Durable note</option>
                    </select>

                    <label className="sr-only" htmlFor="vh-ctx-label-input">
                      Context label
                    </label>
                    <input
                      id="vh-ctx-label-input"
                      aria-label="Context label"
                      className="text-input"
                      type="text"
                      placeholder="Optional label"
                      value={contextLabel}
                      onChange={(e) => setContextLabel(e.target.value)}
                    />
                  </div>

                  <div className="field-inline">
                    <label
                      className="field-label"
                      htmlFor="vh-ctx-budget-input"
                    >
                      Token budget
                    </label>
                    <input
                      id="vh-ctx-budget-input"
                      aria-label="Source token budget"
                      className="text-input mono context-budget-input"
                      type="number"
                      min={64}
                      max={4000}
                      value={tokenBudgetDraft}
                      onChange={(e) => setTokenBudgetDraft(e.target.value)}
                    />
                  </div>
                </div>

                {sourceKind === "note" ? (
                  <textarea
                    aria-label="Durable note content"
                    className="editor-note-input"
                    rows={3}
                    placeholder="Write durable project conventions, speaker roles, or domain notes…"
                    value={pathOrContent}
                    onChange={(e) => setPathOrContent(e.target.value)}
                  />
                ) : (
                  <div className="field-inline">
                    <input
                      aria-label="Repository or directory path"
                      className="text-input input-grow"
                      type="text"
                      placeholder="~/src/my-project"
                      value={pathOrContent}
                      onChange={(e) => setPathOrContent(e.target.value)}
                    />
                    <button
                      type="button"
                      className="btn"
                      onClick={() => {
                        void client
                          .pickFilesystemPath("directory")
                          .then((chosen) => {
                            if (chosen) setPathOrContent(chosen);
                          });
                      }}
                    >
                      Browse
                    </button>
                  </div>
                )}

                <div className="quiet-header-row">
                  <span className="field-label">
                    Injected automatically into Polish Profiles within the 4,000
                    tok Workspace budget
                  </span>
                  <button type="submit" className="btn btn-primary">
                    Attach context
                  </button>
                </div>
              </form>

              {contextData.sources.length === 0 ? (
                <div className="empty-box">
                  <p>No linked repositories or durable notes attached</p>
                </div>
              ) : (
                <div className="engine-model-list">
                  {contextData.sources.map((preview) => {
                    const src = preview.source;
                    return (
                      <div key={src.id} className="polish-profile-card">
                        <div className="quiet-header-row">
                          <label className="field-inline export-checkbox-label">
                            <input
                              type="checkbox"
                              className="todo-check"
                              aria-label={`Enable ${src.label}`}
                              checked={src.enabled}
                              onChange={(e) =>
                                void handleToggleContextSource(
                                  src.id,
                                  e.target.checked
                                )
                              }
                            />
                            <strong className="meeting-title">
                              {src.label}
                            </strong>
                            <span className="kind-badge">{src.sourceKind}</span>
                          </label>

                          <div className="field-inline">
                            <span className="mono field-label">
                              {preview.estimatedTokens.toLocaleString("en-US")}{" "}
                              tok
                            </span>
                            <button
                              type="button"
                              className="quiet-tab"
                              aria-label={`Remove ${src.label}`}
                              onClick={() =>
                                void handleRemoveContextSource(src.id)
                              }
                            >
                              Remove
                            </button>
                          </div>
                        </div>

                        <div className="field-inline">
                          {preview.gitBranch && (
                            <span className="polish-tier-badge mono">
                              Branch: {preview.gitBranch}
                            </span>
                          )}
                          {preview.recentCommits.length > 0 && (
                            <span className="polish-tier-badge mono">
                              {preview.recentCommits.length} commits
                            </span>
                          )}
                          {preview.indexedFiles.map((file) => (
                            <span key={file} className="polish-tier-badge mono">
                              {file}
                            </span>
                          ))}
                          {!preview.reachable && (
                            <span className="field-label">
                              {preview.statusNote ?? "Path not found on disk"}
                            </span>
                          )}
                        </div>

                        {src.sourceKind !== "note" ? (
                          <span className="field-label mono">
                            {src.pathOrContent}
                          </span>
                        ) : (
                          <p className="editor-note-text">{src.pathOrContent}</p>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}

              {contextData.assembledText.trim().length > 0 && (
                <div className="field-stack">
                  <span className="field-label">
                    Assembled Workspace context preview
                  </span>
                  <pre className="export-preview mono">
                    {contextData.assembledText}
                  </pre>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
