import {
  CURATED_MODELS,
  displayLanguage,
  getModel as getCatalogModel,
  languageAccuracyGrade,
  recommendModels,
  type CatalogModel,
  type RecommendationRole,
} from "@handy-computer/models";
import React, { useCallback, useEffect, useMemo, useState } from "react";
import type { VhIpcClient } from "../lib/ipc";
import type {
  CaptureDetail,
  CloudSttProvider,
  DiscoveredSpeechModel,
  JobProcessOutcome,
  LocalComputeTarget,
  TelemetrySnapshot,
  TranscriptionBackendMode,
  TranscriptionEngineSnapshot,
  TranscriptionTargetSelection,
} from "../types";

export interface TranscriptionEngineModalProps {
  isOpen: boolean;
  workspaceId: string;
  workspaceName: string;
  activeCapture: CaptureDetail | null;
  client: VhIpcClient;
  onClose: () => void;
  onTranscriptionCompleted: (
    updatedCapture: CaptureDetail,
    updatedTelemetry: TelemetrySnapshot
  ) => void;
  onTranscribingStateChange?: (active: boolean) => void;
}

const CLOUD_DEFAULT_MODELS: Record<CloudSttProvider, string> = {
  groq_whisper: "whisper-large-v3-turbo",
  openai_audio: "whisper-1",
  deepgram: "nova-3",
};

const SPOKEN_LANGUAGE_CHOICES: ReadonlyArray<{ code: string; label: string }> = [
  { code: "de", label: "German (de)" },
  { code: "en", label: "English (en)" },
  { code: "fr", label: "French (fr)" },
  { code: "es", label: "Spanish (es)" },
  { code: "it", label: "Italian (it)" },
  { code: "nl", label: "Dutch (nl)" },
  { code: "pl", label: "Polish (pl)" },
  { code: "pt", label: "Portuguese (pt)" },
  { code: "uk", label: "Ukrainian (uk)" },
  { code: "tr", label: "Turkish (tr)" },
  { code: "ar", label: "Arabic (ar)" },
  { code: "zh", label: "Chinese (zh)" },
  { code: "ja", label: "Japanese (ja)" },
  { code: "ko", label: "Korean (ko)" },
];

const CORE_COLLAPSED_MODEL_IDS = new Set<string>([
  "silero-vad-v6.2",
  "parakeet-ultra-Q8_0",
  "cohere-transcribe-2.0-nano",
  "cohere-transcribe-2.0",
  "Nemotron-3-Diarization",
  "whisper-large-v3-turbo",
]);

function formatRoleBadge(role: RecommendationRole): string {
  if (role === "best") return "Best";
  if (role === "fast") return "Fast";
  return "Accurate";
}

function formatLanguageSummary(languages?: string[]): string | null {
  if (!languages || languages.length === 0) {
    return null;
  }
  if (languages.length === 1) {
    const only = languages[0];
    return `${displayLanguage(only)} only (${only})`;
  }
  const preview = languages.slice(0, 5).join(", ");
  return languages.length > 5
    ? `${languages.length} languages · ${preview}…`
    : `${languages.length} languages · ${preview}`;
}

interface ResolvedPickCard {
  discovered: DiscoveredSpeechModel;
  catalogModel: CatalogModel | undefined;
  roles: RecommendationRole[];
  exceedsTierRam: boolean;
}

export function TranscriptionEngineModal({
  isOpen,
  workspaceId,
  workspaceName,
  activeCapture,
  client,
  onClose,
  onTranscriptionCompleted,
  onTranscribingStateChange,
}: TranscriptionEngineModalProps): React.ReactElement | null {
  const [snapshot, setSnapshot] = useState<TranscriptionEngineSnapshot | null>(
    null
  );
  const [scope, setScope] = useState<"workspace" | "capture">("workspace");
  const [apiKeyDraft, setApiKeyDraft] = useState<string>("");
  const [catalogSearch, setCatalogSearch] = useState<string>("");
  const [showAllCatalog, setShowAllCatalog] = useState<boolean>(false);
  const [compatibleOnly, setCompatibleOnly] = useState<boolean>(false);
  const [downloadProgress, setDownloadProgress] = useState<
    Record<string, number>
  >({});
  const [downloadingModelId, setDownloadingModelId] = useState<string | null>(
    null
  );
  const [isRunningJob, setIsRunningJob] = useState<boolean>(false);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);

  const loadSnapshot = useCallback(async () => {
    if (!workspaceId) return;
    const snap = await client.getTranscriptionEngineSnapshot(
      workspaceId,
      activeCapture?.id ?? null
    );
    setSnapshot(snap);
  }, [client, workspaceId, activeCapture?.id]);

  useEffect(() => {
    if (!isOpen || !workspaceId) return;
    setStatusNotice(null);
    void loadSnapshot();
  }, [isOpen, workspaceId, loadSnapshot]);

  const effectiveLanguages = useMemo<string[]>(() => {
    const raw =
      snapshot?.spokenLanguages && snapshot.spokenLanguages.length > 0
        ? snapshot.spokenLanguages
        : snapshot?.hardware.spokenLanguages &&
            snapshot.hardware.spokenLanguages.length > 0
          ? snapshot.hardware.spokenLanguages
          : ["en"];
    return raw;
  }, [snapshot?.spokenLanguages, snapshot?.hardware.spokenLanguages]);

  const recommendedPicks = useMemo<ResolvedPickCard[]>(() => {
    if (!snapshot) return [];
    const tier = snapshot.hardware.tier;
    const maxTierMib =
      tier === "Class A" ? 860 : tier === "Class B" ? 1_650 : 8_192;

    const discoverByCatalogId = new Map<string, DiscoveredSpeechModel>();
    for (const mod of snapshot.models) {
      if (mod.role !== "asr") continue;
      discoverByCatalogId.set(mod.catalogId ?? mod.id, mod);
      discoverByCatalogId.set(mod.id, mod);
    }

    const commercialCurated = CURATED_MODELS.filter(
      (cm) =>
        cm.id !== "cohere-transcribe-03-2026" &&
        cm.id !== "canary-1b" &&
        !cm.id.endsWith("-nc") &&
        discoverByCatalogId.has(cm.id)
    );

    const ramFittedPool = commercialCurated.filter((cm) => {
      const disc = discoverByCatalogId.get(cm.id);
      return disc ? disc.sizeMib <= maxTierMib : true;
    });

    const pool = ramFittedPool.length > 0 ? ramFittedPool : commercialCurated;
    const picks = recommendModels(pool, effectiveLanguages);

    const cards: ResolvedPickCard[] = [];
    for (const pick of picks) {
      const disc = discoverByCatalogId.get(pick.model.id);
      if (!disc) continue;
      cards.push({
        discovered: disc,
        catalogModel: pick.model,
        roles: [...pick.roles],
        exceedsTierRam: disc.sizeMib > maxTierMib,
      });
    }

    // Ensure hardware tier's primary local recommendation is also represented if distinct
    const hwPrimary = snapshot.models.find(
      (m) =>
        m.role === "asr" &&
        m.id === snapshot.hardware.recommendedAsrModelId &&
        effectiveLanguages.every((lang) => m.languages?.includes(lang) ?? true)
    );
    if (hwPrimary && !cards.some((c) => c.discovered.id === hwPrimary.id)) {
      cards.unshift({
        discovered: hwPrimary,
        catalogModel: getCatalogModel(hwPrimary.catalogId ?? hwPrimary.id),
        roles: ["best"],
        exceedsTierRam: hwPrimary.sizeMib > maxTierMib,
      });
    }

    return cards.slice(0, 3);
  }, [snapshot, effectiveLanguages]);

  if (!isOpen) {
    return null;
  }

  const activeSelection: TranscriptionTargetSelection = snapshot
    ? scope === "capture" && activeCapture
      ? snapshot.captureOverride ?? snapshot.workspaceDefault
      : snapshot.workspaceDefault
    : {
        backendMode: "local_gguf",
        localModelId: "parakeet-ultra-Q8_0",
        computeTarget: "cpu_only",
        cloudProvider: "groq_whisper",
        cloudModel: "whisper-large-v3-turbo",
        languageHint: null,
      };

  async function persistSelection(
    next: TranscriptionTargetSelection
  ): Promise<void> {
    if (!workspaceId) return;
    setStatusNotice(null);
    if (scope === "capture" && activeCapture) {
      await client.setCaptureTranscriptionOverride(activeCapture.id, next);
    } else {
      await client.setWorkspaceTranscriptionSelection(workspaceId, next);
    }
    await loadSnapshot();
  }

  async function handleToggleSpokenLanguage(code: string): Promise<void> {
    if (!workspaceId) return;
    const exists = effectiveLanguages.includes(code);
    let next: string[];
    if (exists) {
      if (effectiveLanguages.length <= 1) {
        return;
      }
      next = effectiveLanguages.filter((c) => c !== code);
    } else {
      next = [...effectiveLanguages, code];
    }
    setStatusNotice(null);
    await client.setWorkspaceSpokenLanguages(workspaceId, next);
    await loadSnapshot();
  }

  async function handleClearCaptureOverride(): Promise<void> {
    if (!activeCapture) return;
    await client.setCaptureTranscriptionOverride(activeCapture.id, null);
    setStatusNotice("Cleared Capture override · inheriting Workspace default");
    await loadSnapshot();
  }

  async function handleBackendModeChange(
    mode: TranscriptionBackendMode
  ): Promise<void> {
    await persistSelection({
      ...activeSelection,
      backendMode: mode,
    });
  }

  async function handleLocalModelChange(modelId: string): Promise<void> {
    await persistSelection({
      ...activeSelection,
      backendMode: "local_gguf",
      localModelId: modelId,
    });
  }

  async function handleComputeTargetChange(
    target: LocalComputeTarget
  ): Promise<void> {
    await persistSelection({
      ...activeSelection,
      computeTarget: target,
    });
  }

  async function handleCloudProviderChange(
    provider: CloudSttProvider
  ): Promise<void> {
    await persistSelection({
      ...activeSelection,
      backendMode: "cloud_stt",
      cloudProvider: provider,
      cloudModel: CLOUD_DEFAULT_MODELS[provider],
    });
  }

  async function handleCloudModelChange(cloudModel: string): Promise<void> {
    await persistSelection({
      ...activeSelection,
      cloudModel,
    });
  }

  async function handleSaveCloudKey(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const trimmed = apiKeyDraft.trim();
    if (!trimmed) return;
    await client.setCloudSttApiKey(activeSelection.cloudProvider, trimmed);
    setApiKeyDraft("");
    setStatusNotice("Saved API key in OS keyring SecretStore");
    await loadSnapshot();
  }

  async function handleClearCloudKey(): Promise<void> {
    await client.clearCloudSttApiKey(activeSelection.cloudProvider);
    setStatusNotice("Removed API key from SecretStore");
    await loadSnapshot();
  }

  async function handleDownloadModel(
    model: DiscoveredSpeechModel,
    selectAfterDownload = false
  ): Promise<void> {
    if (downloadingModelId) return;
    setDownloadingModelId(model.id);
    setStatusNotice(null);
    setDownloadProgress((prev) => ({ ...prev, [model.id]: 0 }));
    try {
      await client.downloadSpeechModel(model.id, (prog) => {
        setDownloadProgress((prev) => ({
          ...prev,
          [model.id]: prog.percent,
        }));
      });
      if (selectAfterDownload && model.role === "asr") {
        await persistSelection({
          ...activeSelection,
          backendMode: "local_gguf",
          localModelId: model.id,
        });
      } else {
        await loadSnapshot();
      }
      setStatusNotice(`Verified SHA-256 and saved ${model.filename}`);
    } catch (err) {
      setStatusNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setDownloadingModelId(null);
    }
  }

  async function handleRunTranscription(): Promise<void> {
    if (!activeCapture || isRunningJob) return;
    setIsRunningJob(true);
    onTranscribingStateChange?.(true);
    setStatusNotice(null);
    try {
      const outcome: JobProcessOutcome =
        await client.enqueueAndRunTranscription({
          captureId: activeCapture.id,
        });
      await loadSnapshot();
      if (outcome.outcome === "yieldedToRecording") {
        setStatusNotice(
          "Job queued in SQLite · yielding CPU until live recording stops"
        );
      } else if (outcome.outcome === "processed") {
        onTranscriptionCompleted(outcome.capture, outcome.telemetry);
        setStatusNotice(
          `Transcribed ${outcome.capture.title} (${outcome.telemetry.cpuRtfLabel})`
        );
      }
    } catch (err) {
      setStatusNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setIsRunningJob(false);
      onTranscribingStateChange?.(false);
    }
  }

  const asrModels = (snapshot?.models ?? []).filter((m) => m.role === "asr");
  const selectedAsrModel =
    asrModels.find((m) => m.id === activeSelection.localModelId) ?? null;
  const selectedCloudStatus =
    snapshot?.cloudProviders.find(
      (p) => p.provider === activeSelection.cloudProvider
    ) ?? null;

  const queryLower = catalogSearch.trim().toLowerCase();
  const visibleCatalogModels = (snapshot?.models ?? []).filter((model) => {
    if (queryLower) {
      const haystack = `${model.displayName} ${model.id} ${model.filename} ${
        model.description ?? ""
      } ${(model.languages ?? []).join(" ")}`.toLowerCase();
      if (!haystack.includes(queryLower)) {
        return false;
      }
    }
    if (compatibleOnly && model.role === "asr") {
      const langs = model.languages ?? [];
      if (
        langs.length > 0 &&
        !effectiveLanguages.every((want) => langs.includes(want))
      ) {
        return false;
      }
    }
    if (!showAllCatalog && !queryLower && !compatibleOnly) {
      return (
        CORE_COLLAPSED_MODEL_IDS.has(model.id) ||
        model.availability !== "downloadable" ||
        model.id === activeSelection.localModelId
      );
    }
    return true;
  });

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        className="modal-sheet engine-modal-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Transcription engine and model queue"
      >
        <div className="quiet-header-row">
          <h2 className="modal-heading">Transcription engine</h2>
          <button type="button" className="quiet-tab" onClick={onClose}>
            Close
          </button>
        </div>

        {snapshot && (
          <div className="engine-modal-scroll">
            <section
              className="probe-summary"
              aria-label="Hardware tier recommendation"
            >
              <div className="capture-meta-row">
                <span className="kind-badge">{snapshot.hardware.tier}</span>
                <span>{snapshot.hardware.headline}</span>
              </div>
              <p className="field-label">{snapshot.hardware.rationale}</p>
              <div className="capture-meta-row mono">
                <span>{snapshot.hardware.profile.cpuModel}</span>
                <span>·</span>
                <span>{snapshot.hardware.profile.logicalCores} threads</span>
                <span>·</span>
                <span>
                  {snapshot.hardware.profile.availableRamMib.toLocaleString(
                    "en-US"
                  )}{" "}
                  MiB free
                </span>
                {snapshot.hardware.profile.hasAvx512 && (
                  <span className="kind-badge">AVX-512</span>
                )}
                {!snapshot.hardware.profile.hasAvx512 &&
                  snapshot.hardware.profile.hasAvx2 && (
                    <span className="kind-badge">AVX2</span>
                  )}
                {snapshot.hardware.profile.hasVulkan && (
                  <span className="kind-badge">Vulkan</span>
                )}
              </div>
            </section>

            <section
              className="field-stack"
              aria-label="Spoken languages and recommended models"
            >
              <div className="quiet-header-row">
                <span className="field-label">
                  Spoken languages ({workspaceName})
                </span>
                <span className="field-label mono">
                  Active:{" "}
                  {effectiveLanguages
                    .map((code) => displayLanguage(code))
                    .join(" + ")}
                </span>
              </div>
              <div
                className="chip-list"
                role="group"
                aria-label="Spoken language selection"
              >
                {SPOKEN_LANGUAGE_CHOICES.map((choice) => {
                  const selected = effectiveLanguages.includes(choice.code);
                  return (
                    <button
                      key={choice.code}
                      type="button"
                      className="pill"
                      aria-pressed={selected}
                      onClick={() =>
                        void handleToggleSpokenLanguage(choice.code)
                      }
                    >
                      {choice.label}
                    </button>
                  );
                })}
              </div>

              {recommendedPicks.length > 0 && (
                <div
                  className="engine-model-list"
                  aria-label="Recommended models for system and languages"
                >
                  {recommendedPicks.map((pick) => {
                    const model = pick.discovered;
                    const isSelected =
                      activeSelection.backendMode === "local_gguf" &&
                      activeSelection.localModelId === model.id;
                    const isDownloading = downloadingModelId === model.id;
                    const pct = downloadProgress[model.id] ?? 0;

                    return (
                      <div key={model.id} className="engine-model-row">
                        <div className="field-stack">
                          <div className="capture-meta-row">
                            {pick.roles.map((role) => (
                              <span key={role} className="kind-badge">
                                {formatRoleBadge(role)}
                              </span>
                            ))}
                            <strong>{model.displayName}</strong>
                            <span className="mono">
                              {model.quantization} ·{" "}
                              {Math.round(model.sizeMib)} MiB
                            </span>
                            {pick.catalogModel &&
                              effectiveLanguages.map((lang) => {
                                const grade = languageAccuracyGrade(
                                  pick.catalogModel!,
                                  lang
                                );
                                return grade ? (
                                  <span
                                    key={lang}
                                    className="kind-badge mono"
                                    title={`FLEURS benchmark accuracy for ${displayLanguage(
                                      lang
                                    )}`}
                                  >
                                    {lang}: {grade.label}
                                  </span>
                                ) : null;
                              })}
                            {model.supportsWordTimestamps ? (
                              <span className="kind-badge">
                                Word Timestamps
                              </span>
                            ) : (
                              <span className="kind-badge">
                                VAD Utterance Timestamps
                              </span>
                            )}
                          </div>
                          {model.description && (
                            <span className="field-label">
                              {model.description}
                            </span>
                          )}
                        </div>

                        <div className="field-inline">
                          {model.availability === "downloadable" ? (
                            <button
                              type="button"
                              className="btn btn-primary"
                              disabled={Boolean(downloadingModelId)}
                              onClick={() =>
                                void handleDownloadModel(model, true)
                              }
                            >
                              {isDownloading
                                ? `Downloading ${pct}%`
                                : "Download & use"}
                            </button>
                          ) : isSelected ? (
                            <span className="kind-badge mono">Active</span>
                          ) : (
                            <button
                              type="button"
                              className="btn"
                              onClick={() =>
                                void handleLocalModelChange(model.id)
                              }
                            >
                              Use model
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>

            <section
              className="field-stack"
              aria-label="Transcription backend configuration"
            >
              <div className="quiet-header-row">
                <span className="field-label">Configuration scope</span>
                <div className="chip-list" role="group" aria-label="Target scope">
                  <button
                    type="button"
                    className="pill"
                    aria-pressed={scope === "workspace"}
                    onClick={() => setScope("workspace")}
                  >
                    Workspace ({workspaceName})
                  </button>
                  {activeCapture && (
                    <button
                      type="button"
                      className="pill"
                      aria-pressed={scope === "capture"}
                      onClick={() => setScope("capture")}
                    >
                      This Capture override
                    </button>
                  )}
                  {scope === "capture" &&
                    activeCapture &&
                    snapshot.captureOverride && (
                      <button
                        type="button"
                        className="quiet-tab"
                        onClick={() => void handleClearCaptureOverride()}
                      >
                        Clear override
                      </button>
                    )}
                </div>
              </div>

              <div
                className="field-stack"
                role="radiogroup"
                aria-label="Transcription backend"
              >
                <span className="field-label">Active backend</span>
                <div className="chip-list">
                  <button
                    type="button"
                    role="radio"
                    className="pill"
                    aria-checked={activeSelection.backendMode === "local_gguf"}
                    aria-pressed={activeSelection.backendMode === "local_gguf"}
                    onClick={() => void handleBackendModeChange("local_gguf")}
                  >
                    Local GGUF (transcribe-cpp)
                  </button>
                  <button
                    type="button"
                    role="radio"
                    className="pill"
                    aria-checked={activeSelection.backendMode === "cloud_stt"}
                    aria-pressed={activeSelection.backendMode === "cloud_stt"}
                    onClick={() => void handleBackendModeChange("cloud_stt")}
                  >
                    Cloud STT API
                  </button>
                </div>
              </div>

              {activeSelection.backendMode === "local_gguf" ? (
                <div className="field-stack">
                  <div className="quiet-header-row">
                    <div className="field-stack input-grow">
                      <label
                        className="field-label"
                        htmlFor="vh-local-asr-model-select"
                      >
                        Local GGUF ASR model
                      </label>
                      <select
                        id="vh-local-asr-model-select"
                        aria-label="Local GGUF ASR model"
                        className="select-control"
                        value={activeSelection.localModelId}
                        onChange={(e) =>
                          void handleLocalModelChange(e.target.value)
                        }
                      >
                        {asrModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.displayName} ({m.quantization} ·{" "}
                            {Math.round(m.sizeMib)} MiB
                            {m.availability !== "downloadable" ? " · Ready" : ""}
                            )
                          </option>
                        ))}
                      </select>
                    </div>

                    <div
                      className="field-stack"
                      role="radiogroup"
                      aria-label="Local compute target"
                    >
                      <span className="field-label">Worker compute target</span>
                      <div className="chip-list">
                        <button
                          type="button"
                          role="radio"
                          className="pill"
                          aria-checked={
                            activeSelection.computeTarget === "cpu_only"
                          }
                          aria-pressed={
                            activeSelection.computeTarget === "cpu_only"
                          }
                          onClick={() =>
                            void handleComputeTargetChange("cpu_only")
                          }
                        >
                          CPU-only
                        </button>
                        <button
                          type="button"
                          role="radio"
                          className="pill"
                          aria-checked={
                            activeSelection.computeTarget === "vulkan"
                          }
                          aria-pressed={
                            activeSelection.computeTarget === "vulkan"
                          }
                          onClick={() =>
                            void handleComputeTargetChange("vulkan")
                          }
                        >
                          Vulkan
                        </button>
                      </div>
                    </div>
                  </div>

                  {selectedAsrModel &&
                    !selectedAsrModel.supportsWordTimestamps && (
                      <p className="field-label">
                        Note: {selectedAsrModel.displayName} uses segment or VAD
                        utterance timestamps rather than per-word anchors on
                        Capture-Meeting speaker turns.
                      </p>
                    )}
                </div>
              ) : (
                <div className="field-stack">
                  <div className="quiet-header-row">
                    <div className="field-stack input-grow">
                      <label
                        className="field-label"
                        htmlFor="vh-cloud-stt-provider-select"
                      >
                        Cloud STT provider (VAD silence chunks under 25 MB)
                      </label>
                      <select
                        id="vh-cloud-stt-provider-select"
                        aria-label="Cloud STT provider"
                        className="select-control"
                        value={activeSelection.cloudProvider}
                        onChange={(e) =>
                          void handleCloudProviderChange(
                            e.target.value as CloudSttProvider
                          )
                        }
                      >
                        {snapshot.cloudProviders.map((prov) => (
                          <option key={prov.provider} value={prov.provider}>
                            {prov.label} ({prov.defaultModel})
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="field-stack">
                      <label
                        className="field-label"
                        htmlFor="vh-cloud-stt-model-input"
                      >
                        Cloud model
                      </label>
                      <input
                        id="vh-cloud-stt-model-input"
                        aria-label="Cloud model"
                        className="text-input mono"
                        type="text"
                        value={activeSelection.cloudModel}
                        onChange={(e) =>
                          void handleCloudModelChange(e.target.value)
                        }
                      />
                    </div>
                  </div>

                  {selectedCloudStatus && (
                    <form
                      className="field-inline"
                      onSubmit={(e) => void handleSaveCloudKey(e)}
                    >
                      <label
                        className="sr-only"
                        htmlFor="vh-cloud-stt-key-input"
                      >
                        {selectedCloudStatus.secretKeyName}
                      </label>
                      <input
                        id="vh-cloud-stt-key-input"
                        aria-label="Cloud STT API key"
                        className="text-input input-grow mono"
                        type="password"
                        placeholder={
                          selectedCloudStatus.hasApiKey
                            ? `${selectedCloudStatus.secretKeyName} saved in keyring`
                            : `Enter ${selectedCloudStatus.secretKeyName}`
                        }
                        value={apiKeyDraft}
                        onChange={(e) => setApiKeyDraft(e.target.value)}
                      />
                      <button
                        type="submit"
                        className="btn"
                        disabled={!apiKeyDraft.trim()}
                      >
                        Save key
                      </button>
                      {selectedCloudStatus.hasApiKey && (
                        <button
                          type="button"
                          className="quiet-tab"
                          onClick={() => void handleClearCloudKey()}
                        >
                          Clear key
                        </button>
                      )}
                    </form>
                  )}
                </div>
              )}
            </section>

            <section
              className="field-stack"
              aria-label="Discovered local GGUF speech models"
            >
              <div className="quiet-header-row">
                <span className="field-label">
                  Local GGUF catalog (Handy & Hugging Face shared cache)
                </span>
                <div className="chip-list">
                  <button
                    type="button"
                    className="pill"
                    aria-pressed={compatibleOnly}
                    onClick={() => setCompatibleOnly((v) => !v)}
                  >
                    Compatible languages only
                  </button>
                  <button
                    type="button"
                    className="pill"
                    aria-pressed={showAllCatalog}
                    onClick={() => setShowAllCatalog((v) => !v)}
                  >
                    {showAllCatalog
                      ? "Core & ready models"
                      : `All catalog models (${snapshot.models.length})`}
                  </button>
                </div>
              </div>

              <input
                aria-label="Search local GGUF models"
                className="text-input"
                type="search"
                placeholder="Filter models by name, architecture, or language code (de, en, zh…)"
                value={catalogSearch}
                onChange={(e) => setCatalogSearch(e.target.value)}
              />

              <div className="engine-model-list">
                {visibleCatalogModels.map((model) => {
                  const isDownloading = downloadingModelId === model.id;
                  const pct = downloadProgress[model.id] ?? 0;
                  const langSummary = formatLanguageSummary(model.languages);

                  return (
                    <div key={model.id} className="engine-model-row">
                      <div className="field-stack">
                        <div className="capture-meta-row">
                          <strong>{model.displayName}</strong>
                          <span className="mono">{model.quantization}</span>
                          <span className="mono">
                            {model.sizeMib.toFixed(1)} MiB
                          </span>
                          <span className="kind-badge">{model.license}</span>
                          {model.supportsWordTimestamps && (
                            <span className="kind-badge">Word Timestamps</span>
                          )}
                          {langSummary && (
                            <span className="field-label">{langSummary}</span>
                          )}
                        </div>
                        <span className="field-label mono">
                          {model.localPath ?? model.filename}
                        </span>
                      </div>

                      <div className="field-inline">
                        {model.availability === "downloadable" ? (
                          <button
                            type="button"
                            className="btn"
                            aria-label={`Download ${model.displayName}`}
                            disabled={Boolean(downloadingModelId)}
                            onClick={() => void handleDownloadModel(model)}
                          >
                            {isDownloading
                              ? `Downloading ${pct}%`
                              : "Download"}
                          </button>
                        ) : (
                          <span className="kind-badge mono">
                            {model.availabilityLabel}
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>

            <section
              className="field-stack"
              aria-label="Serial transcription job queue"
            >
              <div className="quiet-header-row">
                <div className="capture-meta-row">
                  <span className="field-label">
                    Serial SQLite job queue (max 1 concurrent worker)
                  </span>
                  {snapshot.isRecordingActive && (
                    <span className="kind-badge">
                      Yielding to live recording
                    </span>
                  )}
                </div>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={!activeCapture || isRunningJob}
                  onClick={() => void handleRunTranscription()}
                >
                  {isRunningJob
                    ? "Transcribing…"
                    : "Transcribe active Capture"}
                </button>
              </div>

              {statusNotice && (
                <p className="retention-notice">{statusNotice}</p>
              )}

              {snapshot.jobs.length === 0 ? (
                <p className="field-label">
                  No queued or recent transcription jobs in this Workspace
                </p>
              ) : (
                <div className="engine-model-list" aria-label="Recent jobs">
                  {snapshot.jobs.slice(0, 5).map((job) => (
                    <div key={job.id} className="engine-model-row">
                      <div className="capture-meta-row">
                        <span className="kind-badge">{job.status}</span>
                        <span>{job.captureTitle}</span>
                        <span className="mono field-label">
                          {job.modelLabel}
                        </span>
                      </div>
                      {job.rtfX !== null && job.peakRssMib !== null && (
                        <span className="mono field-label">
                          {job.rtfX.toFixed(1)}x RTF · {job.peakRssMib} MiB
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>
          </div>
        )}
      </div>
    </div>
  );
}
