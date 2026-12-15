import React, { useCallback, useEffect, useState } from "react";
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

  async function handleDownloadModel(model: DiscoveredSpeechModel): Promise<void> {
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
      setStatusNotice(`Verified SHA-256 and saved ${model.filename}`);
      await loadSnapshot();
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
  const selectedCloudStatus =
    snapshot?.cloudProviders.find(
      (p) => p.provider === activeSelection.cloudProvider
    ) ?? null;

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
                          {Math.round(m.sizeMib)} MiB)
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
                        onClick={() => void handleComputeTargetChange("vulkan")}
                      >
                        Vulkan
                      </button>
                    </div>
                  </div>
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
              <span className="field-label">
                Local GGUF catalog (Handy & Hugging Face shared cache)
              </span>
              <div className="engine-model-list">
                {snapshot.models.map((model) => {
                  const isDownloading = downloadingModelId === model.id;
                  const pct = downloadProgress[model.id] ?? 0;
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
