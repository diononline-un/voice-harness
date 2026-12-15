import React, { useEffect, useState } from "react";
import { formatRecordedLabel } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type Area,
  type CaptureDetail,
  type ManualCleanupMode,
  type PolishProfileSummary,
} from "../types";
import { Icon } from "./Icons";
import { PlayerWaveform } from "./PlayerWaveform";
import { TranscriptSurface } from "./TranscriptSurface";

export interface CenterCapturePaneProps {
  capture: CaptureDetail | null;
  mediaStreamUrl?: string | null;
  currentTimeMs: number;
  isPlaying: boolean;
  isPolishing: boolean;
  polishProfiles: PolishProfileSummary[];
  onTogglePlay: () => void;
  onSeekMs: (targetMs: number) => void;
  onTogglePin: () => void;
  onUpdateOrganization: (
    area: Area,
    subArea: string | null,
    folder: string | null
  ) => void;
  onAttachTag: (tag: string) => void;
  onDetachTag: (tag: string) => void;
  onUpdateBlockText: (blockId: string, nextText: string) => void;
  onSplitBlock: (
    blockId: string,
    charOffset: number
  ) => Promise<string | null> | void;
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
  onRunPolish: (profileId: string) => void;
  onManualCleanup?: (mode: ManualCleanupMode) => void;
  onOpenEngine?: () => void;
}

export function CenterCapturePane({
  capture,
  mediaStreamUrl = null,
  currentTimeMs,
  isPlaying,
  isPolishing,
  polishProfiles,
  onTogglePlay,
  onSeekMs,
  onTogglePin,
  onUpdateOrganization,
  onAttachTag,
  onDetachTag,
  onUpdateBlockText,
  onSplitBlock,
  onMergeBlocks,
  onRenameSpeaker,
  onMergeSpeakers,
  onUpsertEditorNote,
  onDeleteEditorNote,
  onRunPolish,
  onManualCleanup,
  onOpenEngine,
}: CenterCapturePaneProps): React.ReactElement {
  const [activeLensId, setActiveLensId] = useState<string>("transcript");
  const [showPolishPicker, setShowPolishPicker] = useState(false);
  const [speakerFilterId, setSpeakerFilterId] = useState<string | null>(null);
  const [folderDraft, setFolderDraft] = useState<string>("");
  const [tagDraft, setTagDraft] = useState<string>("");

  useEffect(() => {
    setActiveLensId("transcript");
    setShowPolishPicker(false);
    setSpeakerFilterId(null);
    setFolderDraft(capture?.folder ?? "");
    setTagDraft("");
  }, [capture?.id]);

  useEffect(() => {
    setFolderDraft(capture?.folder ?? "");
  }, [capture?.folder]);

  if (!capture) {
    return (
      <main className="vh-pane-center" aria-label="Reading and processing">
        <div className="vh-center-doc">
          <div className="empty-box">
            <p>Select a Capture from the archive on the left</p>
          </div>
        </div>
      </main>
    );
  }

  const activeCapture = capture;

  const selectedPolish =
    activeLensId !== "transcript"
      ? activeCapture.polishOutputs.find((p) => p.id === activeLensId) ?? null
      : null;

  function handleAreaChange(nextArea: Area): void {
    const nextSub =
      nextArea === "Meetings"
        ? activeCapture.subArea &&
          MEETINGS_SUB_AREAS.includes(activeCapture.subArea as "Work")
          ? activeCapture.subArea
          : "Work"
        : null;
    onUpdateOrganization(nextArea, nextSub, activeCapture.folder);
  }

  function handleSubAreaChange(nextSub: string): void {
    onUpdateOrganization(
      activeCapture.area,
      nextSub === "None" ? null : nextSub,
      activeCapture.folder
    );
  }

  function handleFolderSubmit(e: React.FormEvent): void {
    e.preventDefault();
    const trimmed = folderDraft.trim();
    onUpdateOrganization(
      activeCapture.area,
      activeCapture.subArea,
      trimmed.length > 0 ? trimmed : null
    );
  }

  function handleTagSubmit(e: React.FormEvent): void {
    e.preventDefault();
    const trimmed = tagDraft.trim();
    if (!trimmed) return;
    onAttachTag(trimmed);
    setTagDraft("");
  }

  function handlePolishRun(profileId: string): void {
    setShowPolishPicker(false);
    onRunPolish(profileId);
  }

  const bulletLines = selectedPolish
    ? selectedPolish.contentMd
        .split("\n")
        .map((line) => line.replace(/^[-*]\s*/, "").trim())
        .filter(Boolean)
    : [];

  return (
    <main className="vh-pane-center" aria-label="Reading and processing">
      <div className="vh-center-doc">
        {activeCapture.area === "Unsorted" &&
          activeCapture.suggestedDestination && (
            <div className="unsorted-banner">
              <span>
                Suggested Area:{" "}
                <strong>
                  {activeCapture.suggestedDestination.area}
                  {activeCapture.suggestedDestination.subArea
                    ? ` / ${activeCapture.suggestedDestination.subArea}`
                    : ""}
                </strong>{" "}
                ({activeCapture.suggestedDestination.rule})
              </span>
              <button
                type="button"
                className="btn"
                onClick={() =>
                  onUpdateOrganization(
                    activeCapture.suggestedDestination!.area,
                    activeCapture.suggestedDestination!.subArea,
                    activeCapture.folder
                  )
                }
              >
                Move
              </button>
            </div>
          )}

        <header className="capture-header-stack">
          <div className="capture-meta-row">
            <span className="kind-badge">{activeCapture.captureKind}</span>

            <div className="field-inline">
              <label className="sr-only" htmlFor="vh-capture-area-select">
                Capture Area
              </label>
              <select
                id="vh-capture-area-select"
                className="select-control"
                value={activeCapture.area}
                onChange={(e) => handleAreaChange(e.target.value as Area)}
              >
                <option value="Unsorted">Unsorted</option>
                {PRIMARY_AREAS.map((a) => (
                  <option key={a} value={a}>
                    {a}
                  </option>
                ))}
              </select>
            </div>

            {activeCapture.area === "Meetings" && (
              <div className="field-inline">
                <label className="sr-only" htmlFor="vh-capture-subarea-select">
                  Meetings sub-area
                </label>
                <select
                  id="vh-capture-subarea-select"
                  className="select-control"
                  value={activeCapture.subArea ?? "Work"}
                  onChange={(e) => handleSubAreaChange(e.target.value)}
                >
                  {MEETINGS_SUB_AREAS.map((sub) => (
                    <option key={sub} value={sub}>
                      {sub}
                    </option>
                  ))}
                </select>
              </div>
            )}

            <form className="field-inline" onSubmit={handleFolderSubmit}>
              <label className="sr-only" htmlFor="vh-capture-folder-input">
                Capture folder
              </label>
              <input
                id="vh-capture-folder-input"
                className="text-input"
                type="text"
                placeholder="Folder"
                value={folderDraft}
                onChange={(e) => setFolderDraft(e.target.value)}
              />
              <button type="submit" className="quiet-tab">
                Set folder
              </button>
            </form>

            <span className="mono field-label">
              {formatRecordedLabel(
                activeCapture.recordedAt,
                activeCapture.dateGroup
              )}
            </span>
          </div>

          <h1 className="capture-title">{activeCapture.title}</h1>

          <div className="chip-list" aria-label="Capture tags">
            {activeCapture.tags.map((tag) => (
              <span key={tag} className="tag-chip">
                <span>#{tag}</span>
                <button
                  type="button"
                  className="tag-remove-btn"
                  aria-label={`Remove tag ${tag}`}
                  onClick={() => onDetachTag(tag)}
                >
                  ×
                </button>
              </span>
            ))}
            <form className="field-inline" onSubmit={handleTagSubmit}>
              <label className="sr-only" htmlFor="vh-add-tag-input">
                Add tag
              </label>
              <input
                id="vh-add-tag-input"
                className="text-input"
                type="text"
                placeholder="+ #tag"
                value={tagDraft}
                onChange={(e) => setTagDraft(e.target.value)}
              />
              <button type="submit" className="quiet-tab">
                Add tag
              </button>
            </form>
          </div>
        </header>

        <PlayerWaveform
          capture={activeCapture}
          mediaStreamUrl={mediaStreamUrl}
          currentTimeMs={currentTimeMs}
          isPlaying={isPlaying}
          onTogglePlay={onTogglePlay}
          onSeekMs={onSeekMs}
          onTogglePin={onTogglePin}
          speakerFilterId={speakerFilterId}
          onToggleSpeakerFilter={(spkId) =>
            setSpeakerFilterId((prev) => (prev === spkId ? null : spkId))
          }
          onManualCleanup={onManualCleanup}
        />

        <div
          className="quiet-lens-bar"
          role="tablist"
          aria-label="Transcript and Polish Outputs"
        >
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeLensId === "transcript"}
            onClick={() => setActiveLensId("transcript")}
          >
            Transcript
          </button>
          {activeCapture.polishOutputs.map((po) => (
            <button
              key={po.id}
              type="button"
              role="tab"
              className="lens-tab"
              aria-selected={activeLensId === po.id}
              onClick={() => setActiveLensId(po.id)}
            >
              {po.profileName} · <span className="mono">v{po.versionNum}</span>
            </button>
          ))}
          <button
            type="button"
            className="lens-tab"
            aria-pressed={showPolishPicker}
            onClick={() => setShowPolishPicker((v) => !v)}
          >
            {isPolishing ? "Polishing…" : "+ Polish"}
          </button>
          {onOpenEngine && (
            <button
              type="button"
              className="lens-tab"
              onClick={onOpenEngine}
            >
              Transcribe
            </button>
          )}
        </div>

        {showPolishPicker && (
          <div
            className="chip-list"
            role="group"
            aria-label="Select Polish Profile"
          >
            {polishProfiles.map((prof) => (
              <button
                key={prof.id}
                type="button"
                className="pill"
                onClick={() => handlePolishRun(prof.id)}
              >
                <Icon name="spark" />
                <span>{prof.name}</span>
              </button>
            ))}
          </div>
        )}

        {selectedPolish ? (
          <article
            className="polish-article"
            aria-label={`Polish Output ${selectedPolish.profileName}`}
          >
            <p className="field-label mono">
              {selectedPolish.profileName} · v{selectedPolish.versionNum} ·{" "}
              {selectedPolish.model} ·{" "}
              {selectedPolish.tokensUsed.toLocaleString("en-US")} tok
            </p>
            <p className="polish-summary">{selectedPolish.summary}</p>
            {bulletLines.length > 0 && (
              <ul className="polish-bullets">
                {bulletLines.map((item, idx) => (
                  <li key={idx}>{item}</li>
                ))}
              </ul>
            )}
          </article>
        ) : (
          <TranscriptSurface
            capture={activeCapture}
            currentTimeMs={currentTimeMs}
            speakerFilterId={speakerFilterId}
            onSeekMs={onSeekMs}
            onUpdateBlockText={onUpdateBlockText}
            onSplitBlock={onSplitBlock}
            onMergeBlocks={onMergeBlocks}
            onRenameSpeaker={onRenameSpeaker}
            onMergeSpeakers={onMergeSpeakers}
            onUpsertEditorNote={onUpsertEditorNote}
            onDeleteEditorNote={onDeleteEditorNote}
          />
        )}
      </div>
    </main>
  );
}
