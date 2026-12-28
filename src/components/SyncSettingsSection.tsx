import React, { useEffect, useState } from "react";
import type {
  ConfigureSyncInput,
  SyncAudioBlobPolicy,
  SyncRunReport,
  SyncStatusSnapshot,
} from "../types";
import { GlassSelect } from "./GlassSelect";

const AUDIO_POLICY_OPTIONS: ReadonlyArray<{
  value: SyncAudioBlobPolicy;
  label: string;
}> = [
  { value: "text_and_context_only", label: "Text & Context Only (Default)" },
  { value: "last_30_days_audio", label: "Last 30 Days Audio" },
  { value: "full_audio_archive", label: "Full Audio Archive" },
];

export interface SyncSettingsSectionProps {
  workspaceId: string;
  status: SyncStatusSnapshot | null;
  onConfigureSync: (input: ConfigureSyncInput) => Promise<SyncStatusSnapshot>;
  onRunSyncNow: () => Promise<SyncRunReport>;
  onClearSyncKey: () => Promise<SyncStatusSnapshot>;
  onNotice: (msg: string) => void;
}

function LocalGlassSwitch({
  checked,
  label,
  onChange,
}: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
}): React.ReactElement {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className={`vh-switch ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="vh-switch-thumb" />
    </button>
  );
}

export function SyncSettingsSection({
  workspaceId,
  status,
  onConfigureSync,
  onRunSyncNow,
  onClearSyncKey,
  onNotice,
}: SyncSettingsSectionProps): React.ReactElement {
  const [syncFolder, setSyncFolder] = useState(status?.syncFolder ?? "");
  const [passphrase, setPassphrase] = useState("");
  const [enabled, setEnabled] = useState(status?.enabled ?? false);
  const [includePrivateNotes, setIncludePrivateNotes] = useState(
    status?.includePrivateNotes ?? false
  );
  const [audioBlobPolicy, setAudioBlobPolicy] = useState<SyncAudioBlobPolicy>(
    status?.audioBlobPolicy ?? "text_and_context_only"
  );
  const [autoWatch, setAutoWatch] = useState(status?.autoWatch ?? true);
  const [busy, setBusy] = useState<string | null>(null);
  const [lastReport, setLastReport] = useState<SyncRunReport | null>(null);

  useEffect(() => {
    if (!status) return;
    setSyncFolder(status.syncFolder);
    setEnabled(status.enabled);
    setIncludePrivateNotes(status.includePrivateNotes);
    setAudioBlobPolicy(status.audioBlobPolicy);
    setAutoWatch(status.autoWatch);
  }, [status]);

  const run = async (id: string, fn: () => Promise<string>) => {
    setBusy(id);
    try {
      const msg = await fn();
      onNotice(msg);
    } catch (err) {
      onNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(null);
    }
  };

  const handleSave = (nextOverrides?: Partial<ConfigureSyncInput>) => {
    const folder = (nextOverrides?.syncFolder ?? syncFolder).trim();
    const nextEnabled = nextOverrides?.enabled ?? enabled;
    const nextPass = nextOverrides?.passphrase ?? (passphrase.trim() || null);
    const nextPriv = nextOverrides?.includePrivateNotes ?? includePrivateNotes;
    const nextPolicy = nextOverrides?.audioBlobPolicy ?? audioBlobPolicy;
    const nextWatch = nextOverrides?.autoWatch ?? autoWatch;

    void run("save-sync", async () => {
      const updated = await onConfigureSync({
        workspaceId,
        enabled: nextEnabled,
        syncFolder: folder,
        passphrase: nextPass,
        includePrivateNotes: nextPriv,
        audioBlobPolicy: nextPolicy,
        autoWatch: nextWatch,
      });
      setPassphrase("");
      return updated.enabled
        ? `Sync saved for ${updated.deviceName}.`
        : "Sync settings saved.";
    });
  };

  return (
    <div className="vh-settings-stack" aria-label="Local-first multi-device sync">
      <div className="vh-setting-card">
        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Encrypted Multi-Device Sync</h3>
            <p className="vh-muted-copy">
              Sync over Syncthing, Nextcloud, iCloud Drive, Dropbox, or a NAS folder using
              append-only XChaCha20-Poly1305 event logs. Zero mandatory cloud account.
            </p>
          </div>
          <LocalGlassSwitch
            checked={enabled}
            label="Enable local-first multi-device sync"
            onChange={(next) => {
              setEnabled(next);
              if (status?.configured || !next || syncFolder.trim()) {
                handleSave({ enabled: next });
              }
            }}
          />
        </div>

        <form
          className="vh-field-stack"
          onSubmit={(e) => {
            e.preventDefault();
            handleSave();
          }}
        >
          <div className="vh-field-stack">
            <label className="vh-micro-label" htmlFor="vh-sync-folder-input">
              Shared Sync Folder Path
            </label>
            <input
              id="vh-sync-folder-input"
              type="text"
              className="vh-pill-input"
              placeholder="/home/you/Sync/voice-harness-vault"
              value={syncFolder}
              onChange={(e) => setSyncFolder(e.target.value)}
            />
          </div>

          <div className="vh-field-stack">
            <label className="vh-micro-label" htmlFor="vh-sync-passphrase-input">
              Recovery Passphrase (Argon2id · stored in OS keyring)
            </label>
            <input
              id="vh-sync-passphrase-input"
              type="password"
              className="vh-pill-input"
              placeholder={
                status?.hasSyncKey
                  ? "Key stored in keyring — enter to rotate or re-join"
                  : "Enter a strong passphrase to encrypt this workspace"
              }
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
            />
          </div>

          <div className="vh-inline-actions">
            <button
              type="submit"
              className="vh-pill-btn vh-pill-btn-primary"
              disabled={busy !== null || !syncFolder.trim()}
            >
              {busy === "save-sync" ? "Saving…" : "Initialize / Save Sync"}
            </button>
            <button
              type="button"
              className="vh-pill-btn"
              disabled={busy !== null || !status?.configured || !status.hasSyncKey}
              onClick={() =>
                void run("sync-now", async () => {
                  const report = await onRunSyncNow();
                  setLastReport(report);
                  return `Synced: ${report.pushedOps} pushed, ${report.pulledOps} pulled, ${report.conflictsResolved} merged.`;
                })
              }
            >
              {busy === "sync-now" ? "Syncing…" : "Sync Now"}
            </button>
            {status?.hasSyncKey && (
              <button
                type="button"
                className="vh-ghost-pill"
                disabled={busy !== null}
                onClick={() =>
                  void run("clear-key", async () => {
                    await onClearSyncKey();
                    return "Sync encryption key cleared from local keyring.";
                  })
                }
              >
                Clear Key
              </button>
            )}
          </div>
        </form>
      </div>

      <div className="vh-setting-card">
        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Audio Blob Policy</h3>
            <p className="vh-muted-copy">
              Text transcripts, notes, projects, commitments, and skills always sync. Opus audio
              blobs are strictly opt-in.
            </p>
          </div>
          <GlassSelect
            value={audioBlobPolicy}
            options={AUDIO_POLICY_OPTIONS}
            ariaLabel="Audio blob sync policy"
            align="right"
            className="vh-setting-select"
            onChange={(val) => {
              const policy = val as SyncAudioBlobPolicy;
              setAudioBlobPolicy(policy);
              if (status?.configured) {
                handleSave({ audioBlobPolicy: policy });
              }
            }}
          />
        </div>

        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Include Private Notes in E2EE Sync</h3>
            <p className="vh-muted-copy">
              Off by default (Local-Only firewall). Enable only if you explicitly want
              encrypted Private Notes replicated across your own devices.
            </p>
          </div>
          <LocalGlassSwitch
            checked={includePrivateNotes}
            label="Include private notes in encrypted sync"
            onChange={(next) => {
              setIncludePrivateNotes(next);
              if (status?.configured) {
                handleSave({ includePrivateNotes: next });
              }
            }}
          />
        </div>

        <div className="vh-setting-row">
          <div className="vh-setting-copy">
            <h3 className="vh-setting-heading">Watch Sync Folder Live</h3>
            <p className="vh-muted-copy">
              Automatically merge incoming peer event logs without touching SQLite files.
            </p>
          </div>
          <LocalGlassSwitch
            checked={autoWatch}
            label="Watch sync folder for peer updates"
            onChange={(next) => {
              setAutoWatch(next);
              if (status?.configured) {
                handleSave({ autoWatch: next });
              }
            }}
          />
        </div>
      </div>

      {status && (
        <div className="vh-setting-card" aria-label="Sync device and peer status">
          <div className="vh-setting-row">
            <div className="vh-setting-copy">
              <h3 className="vh-setting-heading">Device &amp; Peer Status</h3>
              <p className="vh-muted-copy num">
                {status.deviceName} · {status.hasSyncKey ? "Key ready" : "No key"} ·{" "}
                {status.peers.length} peer{status.peers.length === 1 ? "" : "s"} ·{" "}
                {status.localBlobCount} local / {status.remoteBlobCount} remote audio blobs
              </p>
            </div>
            {status.lastSyncAt && (
              <span className="vh-meta-pill num">
                Last sync {new Date(status.lastSyncAt).toLocaleTimeString()}
              </span>
            )}
          </div>
          {lastReport && (
            <p className="vh-muted-copy num" role="status">
              Pushed {lastReport.pushedOps} ops · Pulled {lastReport.pulledOps} ops · Merged{" "}
              {lastReport.mergedCaptures} capture{lastReport.mergedCaptures === 1 ? "" : "s"}
              {lastReport.snapshotWritten ? " · Snapshot compacted" : ""}
            </p>
          )}
          {status.lastError && (
            <p className="vh-muted-copy" role="alert">
              {status.lastError}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
