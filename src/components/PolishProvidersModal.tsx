import React, { useEffect, useState } from "react";
import type {
  ConfigureLlmProviderInput,
  CreatePolishProfileInput,
  LlmProviderStatus,
  LlmSettingsSnapshot,
  PolishProfileSummary,
  UpdatePolishProfileInput,
} from "../types";

export type PolishModalTab = "providers" | "profiles";

export interface PolishProvidersModalProps {
  isOpen: boolean;
  initialTab?: PolishModalTab;
  workspaceId: string;
  llmSettings: LlmSettingsSnapshot | null;
  polishProfiles: PolishProfileSummary[];
  onClose: () => void;
  onSaveApiKey: (providerId: string, apiKey: string) => Promise<void>;
  onClearApiKey: (providerId: string) => Promise<void>;
  onConfigureProvider: (input: ConfigureLlmProviderInput) => Promise<void>;
  onCreateProfile: (input: CreatePolishProfileInput) => Promise<void>;
  onUpdateProfile: (input: UpdatePolishProfileInput) => Promise<void>;
  onDeleteProfile: (profileId: string) => Promise<void>;
}

const DEFAULT_BADGE_SMALL =
  "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B";
const DEFAULT_BADGE_DEEP = "Deep Reasoning · Claude Sonnet / DeepSeek R1";

export function resolveModelFitBadge(profile: PolishProfileSummary): string {
  if (profile.modelFitBadge && profile.modelFitBadge.trim().length > 0) {
    return profile.modelFitBadge;
  }
  if (profile.id === "prof-journal-reflection") {
    return "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Local 8B";
  }
  return profile.modelFitTier === "deep_reasoning"
    ? DEFAULT_BADGE_DEEP
    : DEFAULT_BADGE_SMALL;
}

function protocolLabel(protocol: LlmProviderStatus["protocol"]): string {
  if (protocol === "anthropic_messages") return "Anthropic Messages API";
  if (protocol === "google_gemini") return "Gemini GenerateContent API";
  return "OpenAI-compatible Chat Completions";
}

export function PolishProvidersModal({
  isOpen,
  initialTab = "providers",
  workspaceId,
  llmSettings,
  polishProfiles,
  onClose,
  onSaveApiKey,
  onClearApiKey,
  onConfigureProvider,
  onCreateProfile,
  onUpdateProfile,
  onDeleteProfile,
}: PolishProvidersModalProps): React.ReactElement | null {
  const [activeTab, setActiveTab] = useState<PolishModalTab>(initialTab);
  const [selectedProviderId, setSelectedProviderId] =
    useState<string>("anthropic");
  const [apiKeyDraft, setApiKeyDraft] = useState<string>("");
  const [baseUrlDraft, setBaseUrlDraft] = useState<string>("");
  const [modelDraft, setModelDraft] = useState<string>("");
  const [setAsActiveDraft, setSetAsActiveDraft] = useState<boolean>(false);

  const [editingProfileId, setEditingProfileId] = useState<string | null>(null);
  const [profName, setProfName] = useState<string>("");
  const [profDesc, setProfDesc] = useState<string>("");
  const [profPrompt, setProfPrompt] = useState<string>("");
  const [profTier, setProfTier] = useState<string>("small_friendly");
  const [profProvider, setProfProvider] = useState<string>("deepseek");
  const [profModel, setProfModel] = useState<string>("deepseek-chat");

  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [isBusy, setIsBusy] = useState<boolean>(false);

  useEffect(() => {
    if (!isOpen) return;
    setActiveTab(initialTab);
    setStatusMsg(null);
    setErrorMsg(null);
    setApiKeyDraft("");
  }, [isOpen, initialTab]);

  const providers = llmSettings?.providers ?? [];
  const selectedProvider =
    providers.find((p) => p.id === selectedProviderId) ?? providers[0] ?? null;

  useEffect(() => {
    if (!selectedProvider) return;
    setBaseUrlDraft(selectedProvider.baseUrl);
    setModelDraft(selectedProvider.selectedModel);
    setSetAsActiveDraft(llmSettings?.activeProviderId === selectedProvider.id);
    setApiKeyDraft("");
  }, [
    selectedProvider?.id,
    selectedProvider?.baseUrl,
    selectedProvider?.selectedModel,
    llmSettings?.activeProviderId,
  ]);

  if (!isOpen) return null;

  function resetProfileForm(): void {
    setEditingProfileId(null);
    setProfName("");
    setProfDesc("");
    setProfPrompt("");
    setProfTier("small_friendly");
    setProfProvider("deepseek");
    setProfModel("deepseek-chat");
  }

  function startEditProfile(prof: PolishProfileSummary): void {
    setEditingProfileId(prof.id);
    setProfName(prof.name);
    setProfDesc(prof.description);
    setProfPrompt(prof.systemPrompt ?? "");
    setProfTier(prof.modelFitTier);
    setProfProvider(prof.defaultProvider);
    setProfModel(prof.defaultModel);
    setStatusMsg(null);
    setErrorMsg(null);
  }

  async function handleSaveKeySubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    if (!selectedProvider) return;
    const trimmed = apiKeyDraft.trim();
    if (!trimmed) {
      setErrorMsg("Enter an API key before saving");
      return;
    }
    setIsBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await onSaveApiKey(selectedProvider.id, trimmed);
      setApiKeyDraft("");
      setStatusMsg(`Saved ${selectedProvider.label} key to keyring`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleClearKeyClick(): Promise<void> {
    if (!selectedProvider) return;
    setIsBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await onClearApiKey(selectedProvider.id);
      setApiKeyDraft("");
      setStatusMsg(`Cleared ${selectedProvider.label} key from keyring`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleSaveEndpointSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    if (!selectedProvider) return;
    setIsBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await onConfigureProvider({
        providerId: selectedProvider.id,
        baseUrl: baseUrlDraft.trim() || selectedProvider.defaultBaseUrl,
        selectedModel: modelDraft.trim() || selectedProvider.defaultModel,
        setAsActive: setAsActiveDraft,
      });
      setStatusMsg(`Updated ${selectedProvider.label} endpoint settings`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleSaveProfileSubmit(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const trimmedName = profName.trim();
    if (!trimmedName) {
      setErrorMsg("Polish Profile name is required");
      return;
    }
    setIsBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      if (editingProfileId) {
        await onUpdateProfile({
          id: editingProfileId,
          name: trimmedName,
          description: profDesc.trim(),
          systemPrompt: profPrompt.trim(),
          modelFitTier: profTier,
          defaultProvider: profProvider,
          defaultModel: profModel.trim() || "deepseek-chat",
        });
        setStatusMsg(`Updated Polish Profile "${trimmedName}"`);
      } else {
        await onCreateProfile({
          workspaceId,
          name: trimmedName,
          description: profDesc.trim(),
          systemPrompt: profPrompt.trim(),
          modelFitTier: profTier,
          defaultProvider: profProvider,
          defaultModel: profModel.trim() || "deepseek-chat",
        });
        setStatusMsg(`Created Polish Profile "${trimmedName}"`);
      }
      resetProfileForm();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleDeleteProfileClick(
    prof: PolishProfileSummary
  ): Promise<void> {
    setIsBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await onDeleteProfile(prof.id);
      if (editingProfileId === prof.id) {
        resetProfileForm();
      }
      setStatusMsg(`Removed custom Polish Profile "${prof.name}"`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  }

  const keyringDesc =
    llmSettings?.keyringBackend === "libsecret"
      ? "Linux Secret Service (libsecret) · keys never touch SQLite or config files"
      : "Headless keyring fallback · keys held in session memory with zero plaintext disk writes";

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
        className="vh-modal-dialog vh-modal-wide"
        role="dialog"
        aria-modal="true"
        aria-label="Polish providers and profiles"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="quiet-header-row">
          <h2 className="vh-modal-title">Polish providers and profiles</h2>
          <button type="button" className="quiet-tab" onClick={onClose}>
            Close
          </button>
        </div>

        <div
          className="quiet-lens-bar"
          role="tablist"
          aria-label="Polish configuration sections"
        >
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeTab === "providers"}
            onClick={() => {
              setActiveTab("providers");
              setStatusMsg(null);
              setErrorMsg(null);
            }}
          >
            Providers & keys
          </button>
          <button
            type="button"
            role="tab"
            className="lens-tab"
            aria-selected={activeTab === "profiles"}
            onClick={() => {
              setActiveTab("profiles");
              setStatusMsg(null);
              setErrorMsg(null);
            }}
          >
            Polish Profiles
          </button>
        </div>

        {errorMsg && (
          <p className="retention-notice" role="alert">
            {errorMsg}
          </p>
        )}
        {statusMsg && (
          <p className="retention-notice" role="status">
            {statusMsg}
          </p>
        )}

        {activeTab === "providers" && (
          <div className="vh-modal-form">
            <span className="field-label">{keyringDesc}</span>

            <div
              className="provider-pill-grid"
              role="group"
              aria-label="LLM provider presets"
            >
              {providers.map((prov) => (
                <button
                  key={prov.id}
                  type="button"
                  className="pill"
                  aria-pressed={selectedProvider?.id === prov.id}
                  onClick={() => {
                    setSelectedProviderId(prov.id);
                    setStatusMsg(null);
                    setErrorMsg(null);
                  }}
                >
                  <span>{prov.label}</span>
                  <span className="mono field-label">
                    {prov.hasApiKey
                      ? "Key set"
                      : prov.requiresApiKey
                        ? "No key"
                        : "Local"}
                  </span>
                </button>
              ))}
            </div>

            {selectedProvider && (
              <div className="polish-config-card">
                <div className="quiet-header-row">
                  <div className="field-inline">
                    <strong>{selectedProvider.label}</strong>
                    <span className="kind-badge">{selectedProvider.group}</span>
                    <span className="field-label">
                      {protocolLabel(selectedProvider.protocol)}
                    </span>
                  </div>
                  <span className="field-label mono">
                    {selectedProvider.hasApiKey
                      ? "Key saved in keyring"
                      : selectedProvider.requiresApiKey
                        ? "API key required"
                        : "Keyless local endpoint"}
                  </span>
                </div>

                {selectedProvider.localQuickPresets.length > 0 && (
                  <div className="field-stack">
                    <span className="field-label">Local server presets</span>
                    <div
                      className="chip-list"
                      role="group"
                      aria-label="Local server quick presets"
                    >
                      {selectedProvider.localQuickPresets.map((qp) => (
                        <button
                          key={qp.id}
                          type="button"
                          className="pill"
                          onClick={() => {
                            setBaseUrlDraft(qp.baseUrl);
                            setModelDraft(qp.defaultModel);
                          }}
                        >
                          <span>{qp.label}</span>
                          <span className="mono field-label">{qp.baseUrl}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                <form
                  className="calendar-form-row"
                  onSubmit={(e) => void handleSaveKeySubmit(e)}
                >
                  <label className="sr-only" htmlFor="vh-provider-apikey-input">
                    Provider API key
                  </label>
                  <input
                    id="vh-provider-apikey-input"
                    aria-label="Provider API key"
                    className="text-input input-grow"
                    type="password"
                    autoComplete="off"
                    placeholder={
                      selectedProvider.hasApiKey
                        ? "Key stored in keyring (enter new key to replace)"
                        : selectedProvider.requiresApiKey
                          ? `Enter ${selectedProvider.label} API key`
                          : "Optional local bearer token (leave blank for keyless)"
                    }
                    value={apiKeyDraft}
                    onChange={(e) => setApiKeyDraft(e.target.value)}
                  />
                  <button type="submit" className="btn" disabled={isBusy}>
                    Save key
                  </button>
                  {selectedProvider.hasApiKey && (
                    <button
                      type="button"
                      className="quiet-tab"
                      disabled={isBusy}
                      onClick={() => void handleClearKeyClick()}
                    >
                      Clear key
                    </button>
                  )}
                </form>

                <form
                  className="vh-modal-form"
                  onSubmit={(e) => void handleSaveEndpointSubmit(e)}
                >
                  <div className="field-stack">
                    <label
                      className="field-label"
                      htmlFor="vh-provider-baseurl-input"
                    >
                      Base URL
                    </label>
                    <input
                      id="vh-provider-baseurl-input"
                      aria-label="Provider base URL"
                      className="text-input mono"
                      type="text"
                      value={baseUrlDraft}
                      onChange={(e) => setBaseUrlDraft(e.target.value)}
                    />
                  </div>

                  <div className="field-stack">
                    <label
                      className="field-label"
                      htmlFor="vh-provider-model-input"
                    >
                      Default model
                    </label>
                    <input
                      id="vh-provider-model-input"
                      aria-label="Provider default model"
                      className="text-input mono"
                      type="text"
                      value={modelDraft}
                      onChange={(e) => setModelDraft(e.target.value)}
                    />
                    {selectedProvider.recommendedModels.length > 0 && (
                      <div className="chip-list">
                        {selectedProvider.recommendedModels.map((recModel) => (
                          <button
                            key={recModel}
                            type="button"
                            className="quiet-tab mono"
                            onClick={() => setModelDraft(recModel)}
                          >
                            {recModel}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  <div className="quiet-header-row">
                    <label className="field-inline export-checkbox-label">
                      <input
                        type="checkbox"
                        className="todo-check"
                        checked={setAsActiveDraft}
                        onChange={(e) => setSetAsActiveDraft(e.target.checked)}
                      />
                      <span>Use as active default Polish provider</span>
                    </label>
                    <button
                      type="submit"
                      className="btn btn-primary"
                      disabled={isBusy}
                    >
                      Save endpoint
                    </button>
                  </div>
                </form>
              </div>
            )}
          </div>
        )}

        {activeTab === "profiles" && (
          <div className="vh-modal-form">
            <div
              className="polish-profile-list"
              role="list"
              aria-label="Configured Polish Profiles"
            >
              {polishProfiles.map((prof) => (
                <div
                  key={prof.id}
                  role="listitem"
                  className="polish-profile-card"
                >
                  <div className="quiet-header-row">
                    <div className="field-inline">
                      <strong>{prof.name}</strong>
                      <span className="polish-tier-badge">
                        {resolveModelFitBadge(prof)}
                      </span>
                    </div>
                    <div className="field-inline">
                      <span className="field-label mono">
                        {prof.defaultProvider} · {prof.defaultModel}
                      </span>
                      {prof.isBuiltin ? (
                        <span className="kind-badge">Built-in</span>
                      ) : (
                        <>
                          <button
                            type="button"
                            className="quiet-tab"
                            onClick={() => startEditProfile(prof)}
                          >
                            Edit
                          </button>
                          <button
                            type="button"
                            className="quiet-tab"
                            aria-label={`Delete profile ${prof.name}`}
                            onClick={() => void handleDeleteProfileClick(prof)}
                          >
                            Delete
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                  <span className="field-label">{prof.description}</span>
                </div>
              ))}
            </div>

            <form
              className="polish-config-card"
              onSubmit={(e) => void handleSaveProfileSubmit(e)}
            >
              <div className="quiet-header-row">
                <strong>
                  {editingProfileId
                    ? "Edit custom Polish Profile"
                    : "New custom Polish Profile"}
                </strong>
                {editingProfileId && (
                  <button
                    type="button"
                    className="quiet-tab"
                    onClick={resetProfileForm}
                  >
                    Cancel edit
                  </button>
                )}
              </div>

              <div className="field-stack">
                <label className="field-label" htmlFor="vh-prof-name-input">
                  Profile name
                </label>
                <input
                  id="vh-prof-name-input"
                  aria-label="Profile name"
                  className="text-input"
                  type="text"
                  placeholder="e.g. Incident Postmortem"
                  value={profName}
                  onChange={(e) => setProfName(e.target.value)}
                />
              </div>

              <div className="field-stack">
                <label className="field-label" htmlFor="vh-prof-desc-input">
                  Short description
                </label>
                <input
                  id="vh-prof-desc-input"
                  aria-label="Profile description"
                  className="text-input"
                  type="text"
                  placeholder="Timeline, root cause, and timestamped action items"
                  value={profDesc}
                  onChange={(e) => setProfDesc(e.target.value)}
                />
              </div>

              <div className="calendar-form-row">
                <div className="field-stack input-grow">
                  <label className="field-label" htmlFor="vh-prof-tier-select">
                    Model-fit tier
                  </label>
                  <select
                    id="vh-prof-tier-select"
                    aria-label="Model-fit tier"
                    className="select-control"
                    value={profTier}
                    onChange={(e) => setProfTier(e.target.value)}
                  >
                    <option value="small_friendly">
                      Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B
                    </option>
                    <option value="deep_reasoning">
                      Deep Reasoning · Claude Sonnet / DeepSeek R1
                    </option>
                  </select>
                </div>

                <div className="field-stack">
                  <label
                    className="field-label"
                    htmlFor="vh-prof-provider-select"
                  >
                    Default provider
                  </label>
                  <select
                    id="vh-prof-provider-select"
                    aria-label="Default provider"
                    className="select-control"
                    value={profProvider}
                    onChange={(e) => {
                      const pid = e.target.value;
                      setProfProvider(pid);
                      const found = providers.find((p) => p.id === pid);
                      if (found) setProfModel(found.selectedModel);
                    }}
                  >
                    {providers.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field-stack">
                  <label className="field-label" htmlFor="vh-prof-model-input">
                    Default model
                  </label>
                  <input
                    id="vh-prof-model-input"
                    aria-label="Default model"
                    className="text-input mono"
                    type="text"
                    value={profModel}
                    onChange={(e) => setProfModel(e.target.value)}
                  />
                </div>
              </div>

              <div className="field-stack">
                <label className="field-label" htmlFor="vh-prof-prompt-input">
                  Profile instructions
                </label>
                <textarea
                  id="vh-prof-prompt-input"
                  aria-label="Profile instructions"
                  className="editor-note-input"
                  rows={3}
                  placeholder="Describe how to transform the Transcript and interpret Editor Notes"
                  value={profPrompt}
                  onChange={(e) => setProfPrompt(e.target.value)}
                />
              </div>

              <div className="quiet-header-row">
                <span className="field-label">
                  Produces a non-destructive Polish Output sibling tab and timestamped tasks
                </span>
                <button
                  type="submit"
                  className="btn btn-primary"
                  disabled={isBusy}
                >
                  {editingProfileId
                    ? "Update Polish Profile"
                    : "Save Polish Profile"}
                </button>
              </div>
            </form>
          </div>
        )}
      </div>
    </div>
  );
}
