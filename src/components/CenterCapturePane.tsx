import React, { useEffect, useRef, useState } from "react";
import { formatRecordedLabel } from "../lib/ipc";
import {
  MEETINGS_SUB_AREAS,
  PRIMARY_AREAS,
  type Area,
  type CaptureDetail,
  type LlmSettingsSnapshot,
  type ManualCleanupMode,
  type PolishProfileSummary,
} from "../types";
import { Icon } from "./Icons";
import { PlayerWaveform } from "./PlayerWaveform";
import {
  resolveModelFitBadge,
  type PolishModalTab,
} from "./PolishProvidersModal";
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
  onRunPolish: (
    profileId: string,
    providerOverride?: string | null,
    modelOverride?: string | null
  ) => void;
  llmSettings?: LlmSettingsSnapshot | null;
  polishError?: string | null;
  onDismissPolishError?: () => void;
  onOpenPolishModal?: (tab: PolishModalTab) => void;
  onManualCleanup?: (mode: ManualCleanupMode) => void;
  onOpenEngine?: () => void;
  onOpenAgentWorker?: () => void;
  onCopyTranscript?: (copiedText: string) => void;
  onRevertBlockHeal?: (
    blockId: string,
    healId?: string | null
  ) => Promise<void> | void;
  onPlaybackTimeUpdate?: (currentMs: number) => void;
  onPlaybackEnded?: () => void;
}

function buildTranscriptClipboardText(capture: CaptureDetail): string {
  const blocks = capture.blocks.filter((b) => b.text.trim().length > 0);
  if (capture.captureKind === "Capture-Meeting") {
    return blocks
      .map((blk) => {
        const speakerName =
          capture.speakers.find((s) => s.id === blk.speakerId)?.name ??
          "You (Mic)";
        return `${speakerName}: ${blk.text.trim()}`;
      })
      .join("\n\n");
  }
  return blocks.map((blk) => blk.text.trim()).join("\n\n");
}

type PolishBodySegment =
  | { kind: "heading"; text: string }
  | { kind: "bullets"; items: string[] };

function parsePolishContentSegments(contentMd: string): PolishBodySegment[] {
  const segments: PolishBodySegment[] = [];
  let pendingBullets: string[] = [];

  const flushBullets = (): void => {
    if (pendingBullets.length > 0) {
      segments.push({ kind: "bullets", items: pendingBullets });
      pendingBullets = [];
    }
  };

  for (const rawLine of contentMd.split("\n")) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;
    const headingMatch = /^#{1,6}\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      flushBullets();
      segments.push({ kind: "heading", text: headingMatch[1].trim() });
      continue;
    }
    pendingBullets.push(trimmed.replace(/^[-*]\s*/, "").trim());
  }
  flushBullets();
  return segments;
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
  llmSettings = null,
  polishError = null,
  onDismissPolishError,
  onOpenPolishModal,
  onManualCleanup,
  onOpenEngine,
  onOpenAgentWorker,
  onCopyTranscript,
  onRevertBlockHeal,
  onPlaybackTimeUpdate,
  onPlaybackEnded,
}: CenterCapturePaneProps): React.ReactElement {
  const [activeLensId, setActiveLensId] = useState<string>("transcript");
  const [showPolishPicker, setShowPolishPicker] = useState(false);
  const [providerOverride, setProviderOverride] = useState<string>("");
  const [modelOverride, setModelOverride] = useState<string>("");
  const [speakerFilterId, setSpeakerFilterId] = useState<string | null>(null);
  const [folderDraft, setFolderDraft] = useState<string>("");
  const [tagDraft, setTagDraft] = useState<string>("");
  const [copiedTranscript, setCopiedTranscript] = useState<boolean>(false);
  const copyResetTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setActiveLensId("transcript");
    setShowPolishPicker(false);
    setSpeakerFilterId(null);
    setFolderDraft(capture?.folder ?? "");
    setTagDraft("");
    setCopiedTranscript(false);
  }, [capture?.id]);

  useEffect(() => {
    return () => {
      if (copyResetTimerRef.current !== null) {
        window.clearTimeout(copyResetTimerRef.current);
      }
    };
  }, []);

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
    onRunPolish(
      profileId,
      providerOverride.trim() || null,
      modelOverride.trim() || null
    );
  }

  function handleProviderOverrideChange(nextProvider: string): void {
    setProviderOverride(nextProvider);
    if (!nextProvider || nextProvider === "offline_local") {
      setModelOverride("");
      return;
    }
    const found = llmSettings?.providers.find((p) => p.id === nextProvider);
    if (found) {
      setModelOverride(found.selectedModel);
    }
  }

  const polishSegments = selectedPolish
    ? parsePolishContentSegments(selectedPolish.contentMd)
    : [];

  async function handleCopyTranscript(): Promise<void> {
    const text = buildTranscriptClipboardText(activeCapture);
    if (!text) return;
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
    } catch {
      // Ignore headless clipboard permission failures; still update feedback & callback
    }
    onCopyTranscript?.(text);
    setCopiedTranscript(true);
    if (copyResetTimerRef.current !== null) {
      window.clearTimeout(copyResetTimerRef.current);
    }
    copyResetTimerRef.current = window.setTimeout(() => {
      setCopiedTranscript(false);
      copyResetTimerRef.current = null;
    }, 2000);
  }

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

            {activeCapture.sourceLabel && (
              <span className="field-label">{activeCapture.sourceLabel}</span>
            )}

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
          onPlaybackTimeUpdate={onPlaybackTimeUpdate}
          onPlaybackEnded={onPlaybackEnded}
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
          {onOpenAgentWorker && (
            <button
              type="button"
              className="lens-tab"
              onClick={onOpenAgentWorker}
            >
              Agent
            </button>
          )}
        </div>

        {polishError && (
          <div className="quiet-header-row retention-notice" role="alert">
            <span>{polishError}</span>
            <div className="field-inline">
              {onOpenPolishModal && (
                <button
                  type="button"
                  className="quiet-tab"
                  onClick={() => onOpenPolishModal("providers")}
                >
                  Providers & keys
                </button>
              )}
              {onDismissPolishError && (
                <button
                  type="button"
                  className="quiet-tab"
                  onClick={onDismissPolishError}
                >
                  Dismiss
                </button>
              )}
            </div>
          </div>
        )}

        {showPolishPicker && (
          <div
            className="polish-picker-panel"
            role="group"
            aria-label="Select Polish Profile"
          >
            <div className="quiet-header-row">
              <div className="field-inline">
                <label className="field-label" htmlFor="vh-inline-provider-sel">
                  Provider
                </label>
                <select
                  id="vh-inline-provider-sel"
                  aria-label="Polish provider"
                  className="select-control"
                  value={providerOverride}
                  onChange={(e) => handleProviderOverrideChange(e.target.value)}
                >
                  <option value="">
                    {llmSettings?.activeProviderId
                      ? `Active default (${llmSettings.activeProviderId})`
                      : "Profile default"}
                  </option>
                  {(llmSettings?.providers ?? []).map((prov) => (
                    <option key={prov.id} value={prov.id}>
                      {prov.label}
                      {prov.hasApiKey
                        ? " (Key set)"
                        : prov.requiresApiKey
                          ? ""
                          : " (Local)"}
                    </option>
                  ))}
                  <option value="offline_local">Offline fallback</option>
                </select>

                {providerOverride && providerOverride !== "offline_local" && (
                  <input
                    aria-label="Polish model"
                    className="text-input mono"
                    type="text"
                    placeholder="Model ID"
                    value={modelOverride}
                    onChange={(e) => setModelOverride(e.target.value)}
                  />
                )}
              </div>

              {onOpenPolishModal && (
                <div className="field-inline">
                  <button
                    type="button"
                    className="quiet-tab"
                    onClick={() => {
                      setShowPolishPicker(false);
                      onOpenPolishModal("profiles");
                    }}
                  >
                    + Custom Profile
                  </button>
                  <button
                    type="button"
                    className="quiet-tab"
                    onClick={() => {
                      setShowPolishPicker(false);
                      onOpenPolishModal("providers");
                    }}
                  >
                    Providers & keys
                  </button>
                </div>
              )}
            </div>

            <div className="polish-profile-list">
              {polishProfiles.map((prof) => (
                <div key={prof.id} className="polish-profile-row">
                  <div className="polish-profile-main">
                    <button
                      type="button"
                      className="pill"
                      disabled={isPolishing}
                      onClick={() => handlePolishRun(prof.id)}
                    >
                      <Icon name="spark" />
                      <span>{prof.name}</span>
                    </button>
                    <span className="polish-tier-badge">
                      {resolveModelFitBadge(prof)}
                    </span>
                  </div>
                  <span className="field-label">{prof.description}</span>
                </div>
              ))}
            </div>
          </div>
        )}

        {selectedPolish ? (
          <article
            className="polish-article"
            aria-label={`Polish Output ${selectedPolish.profileName}`}
          >
            <p className="field-label mono">
              {selectedPolish.profileName} · v{selectedPolish.versionNum} ·{" "}
              {selectedPolish.provider} · {selectedPolish.model} ·{" "}
              {selectedPolish.tokensUsed.toLocaleString("en-US")} tok
            </p>
            <p className="polish-summary">{selectedPolish.summary}</p>
            {polishSegments.map((seg, idx) =>
              seg.kind === "heading" ? (
                <h3 key={idx} className="polish-section-heading">
                  {seg.text}
                </h3>
              ) : (
                <ul key={idx} className="polish-bullets">
                  {seg.items.map((item, itemIdx) => (
                    <li key={itemIdx}>{item}</li>
                  ))}
                </ul>
              )
            )}
          </article>
        ) : (
          <>
            <div className="transcript-toolbar-row">
              <span className="field-label mono">
                {activeCapture.blocks.length}{" "}
                {activeCapture.blocks.length === 1 ? "block" : "blocks"} ·{" "}
                {activeCapture.asrModel}
              </span>
              <div className="field-inline">
                {copiedTranscript && (
                  <span className="copy-feedback-badge" role="status">
                    Copied
                  </span>
                )}
                <button
                  type="button"
                  className="copy-transcript-pill"
                  disabled={activeCapture.blocks.length === 0}
                  onClick={() => void handleCopyTranscript()}
                >
                  <Icon name={copiedTranscript ? "check" : "copy"} />
                  <span>Copy transcript</span>
                </button>
              </div>
            </div>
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
              onRevertBlockHeal={onRevertBlockHeal}
            />
          </>
        )}
      </div>
    </main>
  );
}
