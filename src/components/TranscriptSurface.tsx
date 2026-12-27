import React, { useEffect, useRef, useState } from "react";
import { formatDurationMs } from "../lib/ipc";
import type { CaptureDetail, TranscriptBlock } from "../types";
import { GlassSelect } from "./GlassSelect";

export interface TranscriptSurfaceProps {
  capture: CaptureDetail;
  currentTimeMs: number;
  speakerFilterId: string | null;
  findQuery?: string;
  activeMatchBlockId?: string | null;
  onSeekMs: (targetMs: number) => void;
  onUpdateBlockText: (blockId: string, nextText: string) => void;
  onBlurBlockText?: (blockId: string) => void;
  onSplitBlock: (blockId: string, charOffset: number) => Promise<string | null> | void;
  onMergeBlocks: (
    firstBlockId: string,
    secondBlockId: string
  ) => Promise<void> | void;
  onRenameSpeaker: (speakerId: string, newName: string) => Promise<void> | void;
  onMergeSpeakers: (
    sourceSpeakerId: string,
    targetSpeakerId: string
  ) => Promise<void> | void;
  onUpsertEditorNote: (blockId: string, text: string) => Promise<void> | void;
  onDeleteEditorNote: (blockId: string) => Promise<void> | void;
  onRevertBlockHeal?: (
    blockId: string,
    healId?: string | null
  ) => Promise<void> | void;
}

export function TranscriptSurface({
  capture,
  currentTimeMs,
  speakerFilterId,
  findQuery = "",
  activeMatchBlockId = null,
  onSeekMs,
  onUpdateBlockText,
  onBlurBlockText,
  onSplitBlock,
  onMergeBlocks,
  onRenameSpeaker,
  onMergeSpeakers,
  onUpsertEditorNote,
  onDeleteEditorNote,
  onRevertBlockHeal,
}: TranscriptSurfaceProps): React.ReactElement {
  const [managingSpeakerBlockId, setManagingSpeakerBlockId] = useState<
    string | null
  >(null);
  const [speakerNameDraft, setSpeakerNameDraft] = useState<string>("");
  const [mergeTargetId, setMergeTargetId] = useState<string>("");

  const [editingNoteBlockId, setEditingNoteBlockId] = useState<string | null>(
    null
  );
  const [noteDraft, setNoteDraft] = useState<string>("");
  const [inspectingHealBlockId, setInspectingHealBlockId] = useState<
    string | null
  >(null);

  const textareaRefs = useRef<Record<string, HTMLTextAreaElement | null>>({});
  const blockRefs = useRef<Record<string, HTMLElement | null>>({});

  useEffect(() => {
    setManagingSpeakerBlockId(null);
    setEditingNoteBlockId(null);
    setInspectingHealBlockId(null);
  }, [capture.id]);

  useEffect(() => {
    if (!activeMatchBlockId) return;
    const el = blockRefs.current[activeMatchBlockId];
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  }, [activeMatchBlockId]);

  const normalizedFindQuery = findQuery.trim().toLowerCase();
  const isBlockFindMatch = (blk: TranscriptBlock): boolean => {
    if (!normalizedFindQuery) return false;
    return (
      blk.text.toLowerCase().includes(normalizedFindQuery) ||
      (blk.editorNote ?? "").toLowerCase().includes(normalizedFindQuery)
    );
  };

  let activeBlockId = capture.blocks[0]?.id ?? null;
  for (const blk of capture.blocks) {
    if (currentTimeMs >= blk.startMs) {
      activeBlockId = blk.id;
    }
  }

  const visibleBlocks =
    capture.captureKind === "Capture-Meeting" && speakerFilterId
      ? capture.blocks.filter(
          (b) => !b.speakerId || b.speakerId === speakerFilterId
        )
      : capture.blocks;

  function openSpeakerControls(blk: TranscriptBlock): void {
    if (!blk.speakerId) return;
    if (managingSpeakerBlockId === blk.id) {
      setManagingSpeakerBlockId(null);
      return;
    }
    const currentSpk = capture.speakers.find((s) => s.id === blk.speakerId);
    const otherSpks = capture.speakers.filter((s) => s.id !== blk.speakerId);
    setManagingSpeakerBlockId(blk.id);
    setSpeakerNameDraft(currentSpk?.name ?? "");
    setMergeTargetId(otherSpks[0]?.id ?? "");
  }

  async function handleRenameSubmit(
    e: React.FormEvent,
    speakerId: string
  ): Promise<void> {
    e.preventDefault();
    const trimmed = speakerNameDraft.trim();
    if (!trimmed) return;
    await onRenameSpeaker(speakerId, trimmed);
    setManagingSpeakerBlockId(null);
  }

  async function handleMergeClick(sourceSpeakerId: string): Promise<void> {
    if (!mergeTargetId || mergeTargetId === sourceSpeakerId) return;
    await onMergeSpeakers(sourceSpeakerId, mergeTargetId);
    setManagingSpeakerBlockId(null);
  }

  function openNoteEditor(blk: TranscriptBlock): void {
    setEditingNoteBlockId(blk.id);
    setNoteDraft(blk.editorNote ?? "");
  }

  async function handleSaveNote(blockId: string): Promise<void> {
    await onUpsertEditorNote(blockId, noteDraft);
    setEditingNoteBlockId(null);
    setNoteDraft("");
  }

  async function handleRemoveNote(blockId: string): Promise<void> {
    await onDeleteEditorNote(blockId);
    if (editingNoteBlockId === blockId) {
      setEditingNoteBlockId(null);
      setNoteDraft("");
    }
  }

  async function handleProseKeyDown(
    e: React.KeyboardEvent<HTMLTextAreaElement>,
    blk: TranscriptBlock
  ): Promise<void> {
    if (
      e.key === "Enter" &&
      !e.shiftKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey
    ) {
      const offset = e.currentTarget.selectionStart ?? 0;
      const before = blk.text.slice(0, offset).trim();
      const after = blk.text.slice(offset).trim();
      if (before.length > 0 && after.length > 0) {
        e.preventDefault();
        const createdId = await onSplitBlock(blk.id, offset);
        if (createdId) {
          window.setTimeout(() => {
            const el = textareaRefs.current[createdId];
            if (el) {
              el.focus();
              el.setSelectionRange(0, 0);
            }
          }, 0);
        }
      }
      return;
    }

    if (
      e.key === "Backspace" &&
      !e.shiftKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      e.currentTarget.selectionStart === 0 &&
      e.currentTarget.selectionEnd === 0
    ) {
      const fullIdx = capture.blocks.findIndex((b) => b.id === blk.id);
      if (fullIdx > 0) {
        e.preventDefault();
        const prevBlk = capture.blocks[fullIdx - 1];
        const joinCursor = prevBlk.text.trimEnd().length;
        await onMergeBlocks(prevBlk.id, blk.id);
        window.setTimeout(() => {
          const el = textareaRefs.current[prevBlk.id];
          if (el) {
            el.focus();
            const pos = Math.min(el.value.length, joinCursor);
            el.setSelectionRange(pos, pos);
          }
        }, 0);
      }
    }
  }

  function renderEditorNoteSection(blk: TranscriptBlock): React.ReactElement | null {
    const ts = formatDurationMs(blk.startMs);
    if (editingNoteBlockId === blk.id) {
      return (
        <div
          className="editor-note-box"
          role="region"
          aria-label={`Editor Note editor at ${ts}`}
        >
          <span className="editor-note-badge">Editor Note</span>
          <textarea
            className="editor-note-input"
            rows={2}
            aria-label={`Editor Note input at ${ts}`}
            placeholder="Add high-priority Editor Note (kept separate from spoken Transcript)…"
            value={noteDraft}
            onChange={(e) => setNoteDraft(e.target.value)}
          />
          <div className="field-inline">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => void handleSaveNote(blk.id)}
            >
              Save note
            </button>
            <button
              type="button"
              className="quiet-tab"
              onClick={() => {
                setEditingNoteBlockId(null);
                setNoteDraft("");
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      );
    }

    if (blk.editorNote) {
      return (
        <aside
          className="editor-note-box"
          aria-label={`Editor Note at ${ts}`}
        >
          <div className="quiet-header-row">
            <span className="editor-note-badge">Editor Note</span>
            <div className="field-inline">
              <button
                type="button"
                className="quiet-tab"
                aria-label={`Edit Editor Note at ${ts}`}
                onClick={() => openNoteEditor(blk)}
              >
                Edit note
              </button>
              <button
                type="button"
                className="quiet-tab"
                aria-label={`Remove Editor Note at ${ts}`}
                onClick={() => void handleRemoveNote(blk.id)}
              >
                Remove note
              </button>
            </div>
          </div>
          <p className="editor-note-text">{blk.editorNote}</p>
        </aside>
      );
    }

    return null;
  }

  function renderHealedBadge(blk: TranscriptBlock): React.ReactElement | null {
    const heals = blk.healedHistory ?? [];
    if (heals.length === 0) return null;
    const ts = formatDurationMs(blk.startMs);
    const isExpanded = inspectingHealBlockId === blk.id;
    return (
      <button
        type="button"
        className="healed-pill mono"
        aria-expanded={isExpanded}
        aria-label={`Inspect self-healed tokens at ${ts}`}
        onClick={() =>
          setInspectingHealBlockId((prev) => (prev === blk.id ? null : blk.id))
        }
      >
        Healed
      </button>
    );
  }

  function renderHealedInspectSection(
    blk: TranscriptBlock
  ): React.ReactElement | null {
    const heals = blk.healedHistory ?? [];
    if (heals.length === 0 || inspectingHealBlockId !== blk.id) return null;
    const ts = formatDurationMs(blk.startMs);
    const latest = heals[heals.length - 1];

    return (
      <aside
        className="healed-inspect-bar"
        role="region"
        aria-label={`Self-healed history at ${ts}`}
      >
        <div className="quiet-header-row">
          <div className="field-inline">
            <span className="field-label">Harness Memory self-heal</span>
            {heals.map((h) => (
              <span key={h.healId} className="polish-tier-badge mono">
                &quot;{h.wrongVariant}&quot; -&gt; &quot;{h.canonicalTerm}&quot;
              </span>
            ))}
          </div>
          {onRevertBlockHeal && (
            <button
              type="button"
              className="btn"
              aria-label={`Revert self-heal at ${ts}`}
              onClick={() => {
                setInspectingHealBlockId(null);
                void onRevertBlockHeal(blk.id, latest.healId);
              }}
            >
              Revert
            </button>
          )}
        </div>
        <p className="field-label mono">
          Original raw text: {heals[0].previousText}
        </p>
      </aside>
    );
  }

  if (capture.captureKind === "Capture-Single") {
    return (
      <div
        className="transcript-single"
        aria-label="Continuous Capture-Single Transcript"
      >
        {visibleBlocks.length === 0 ? (
          <p className="field-label">No transcript blocks yet.</p>
        ) : null}
        {visibleBlocks.map((blk) => {
          const ts = formatDurationMs(blk.startMs);
          const findMatch = isBlockFindMatch(blk);
          const findActive = findMatch && activeMatchBlockId === blk.id;
          return (
            <article
              key={blk.id}
              ref={(el) => {
                blockRefs.current[blk.id] = el;
              }}
              className={`single-paragraph vh-transcript-block${
                activeBlockId === blk.id ? " is-current" : ""
              }${findMatch ? " is-find-match" : ""}${
                findActive ? " is-find-active" : ""
              }`}
              data-find-match={findMatch ? "true" : undefined}
              data-find-active={findActive ? "true" : undefined}
            >
              <div className="field-stack">
                <button
                  type="button"
                  className="ts-btn mono"
                  aria-label={`Jump to ${ts}`}
                  onClick={() => onSeekMs(blk.startMs)}
                >
                  {ts}
                </button>
                {renderHealedBadge(blk)}
                {!blk.editorNote && editingNoteBlockId !== blk.id && (
                  <button
                    type="button"
                    className="quiet-tab"
                    aria-label={`Add Editor Note at ${ts}`}
                    onClick={() => openNoteEditor(blk)}
                  >
                    + Note
                  </button>
                )}
              </div>
              <div className="single-prose-stack">
                <textarea
                  ref={(el) => {
                    textareaRefs.current[blk.id] = el;
                  }}
                  className="block-prose"
                  rows={Math.max(2, Math.ceil(blk.text.length / 68))}
                  aria-label={`Transcript paragraph at ${ts}`}
                  value={blk.text}
                  onChange={(e) => onUpdateBlockText(blk.id, e.target.value)}
                  onBlur={() => onBlurBlockText?.(blk.id)}
                  onKeyDown={(e) => void handleProseKeyDown(e, blk)}
                />
                {renderHealedInspectSection(blk)}
                {renderEditorNoteSection(blk)}
              </div>
            </article>
          );
        })}
      </div>
    );
  }

  return (
    <div
      className="transcript-sheet"
      aria-label="Speaker-attributed Capture-Meeting Transcript"
    >
      {visibleBlocks.length === 0 ? (
        <p className="field-label">No transcript blocks yet.</p>
      ) : null}
      {visibleBlocks.map((blk) => {
        const speaker = capture.speakers.find(
          (s) => s.id === blk.speakerId
        ) ?? {
          id: "",
          name: "You (Mic)",
          colorVar: "--spk-1",
        };
        const ts = formatDurationMs(blk.startMs);
        const otherSpeakers = capture.speakers.filter(
          (s) => s.id !== blk.speakerId
        );
        const isManagingSpeaker =
          Boolean(blk.speakerId) && managingSpeakerBlockId === blk.id;
        const findMatch = isBlockFindMatch(blk);
        const findActive = findMatch && activeMatchBlockId === blk.id;

        return (
          <article
            key={blk.id}
            ref={(el) => {
              blockRefs.current[blk.id] = el;
            }}
            className={`transcript-block vh-transcript-block${
              activeBlockId === blk.id ? " is-current" : ""
            }${findMatch ? " is-find-match" : ""}${
              findActive ? " is-find-active" : ""
            }`}
            data-find-match={findMatch ? "true" : undefined}
            data-find-active={findActive ? "true" : undefined}
          >
            <div className="block-header">
              <div className="field-inline">
                <span className="speaker-label">
                  <span
                    className="spk-dot"
                    style={{ background: `var(${speaker.colorVar})` }}
                  />
                  <span>{speaker.name}</span>
                </span>
                {blk.speakerId && (
                  <button
                    type="button"
                    className="quiet-tab"
                    aria-expanded={isManagingSpeaker}
                    aria-label={`Manage speaker ${speaker.name} at ${ts}`}
                    onClick={() => openSpeakerControls(blk)}
                  >
                    Speaker
                  </button>
                )}
              </div>

              <div className="field-inline">
                {renderHealedBadge(blk)}
                {!blk.editorNote && editingNoteBlockId !== blk.id && (
                  <button
                    type="button"
                    className="quiet-tab"
                    aria-label={`Add Editor Note at ${ts}`}
                    onClick={() => openNoteEditor(blk)}
                  >
                    + Note
                  </button>
                )}
                <button
                  type="button"
                  className="ts-btn mono"
                  aria-label={`Jump to ${ts}`}
                  onClick={() => onSeekMs(blk.startMs)}
                >
                  {ts}
                </button>
              </div>
            </div>

            {isManagingSpeaker && blk.speakerId && (
              <div
                className="speaker-manage-bar"
                role="group"
                aria-label={`Speaker controls for ${speaker.name}`}
              >
                <form
                  className="field-inline"
                  onSubmit={(e) => void handleRenameSubmit(e, blk.speakerId!)}
                >
                  <label className="sr-only" htmlFor={`spk-rename-${blk.id}`}>
                    New speaker name
                  </label>
                  <input
                    id={`spk-rename-${blk.id}`}
                    className="text-input"
                    type="text"
                    aria-label="New speaker name"
                    value={speakerNameDraft}
                    onChange={(e) => setSpeakerNameDraft(e.target.value)}
                  />
                  <button type="submit" className="btn">
                    Rename speaker
                  </button>
                </form>

                {otherSpeakers.length > 0 && (
                  <div className="field-inline">
                    <GlassSelect
                      ariaLabel="Merge into speaker"
                      value={mergeTargetId}
                      options={otherSpeakers.map((other) => ({
                        value: other.id,
                        label: other.name,
                      }))}
                      onChange={(nextId) => setMergeTargetId(nextId)}
                    />
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void handleMergeClick(blk.speakerId!)}
                    >
                      Merge speaker
                    </button>
                  </div>
                )}
              </div>
            )}

            <textarea
              ref={(el) => {
                textareaRefs.current[blk.id] = el;
              }}
              className="block-prose"
              rows={Math.max(2, Math.ceil(blk.text.length / 68))}
              aria-label={`Spoken turn by ${speaker.name} at ${ts}`}
              value={blk.text}
              onChange={(e) => onUpdateBlockText(blk.id, e.target.value)}
              onBlur={() => onBlurBlockText?.(blk.id)}
              onKeyDown={(e) => void handleProseKeyDown(e, blk)}
            />

            {renderHealedInspectSection(blk)}
            {renderEditorNoteSection(blk)}
          </article>
        );
      })}
    </div>
  );
}
