import React, { useState } from "react";
import type {
  HarnessSkill,
  HarnessSkillsSnapshot,
  MatchedSkill,
  SkillCompactionReport,
  SkillGlossaryRule,
  SkillKind,
  SkillMiningReport,
  SkillStatus,
  SkillsPrefs,
  UpsertHarnessSkillInput,
} from "../types";
import { GlassSelect } from "./GlassSelect";

export interface SkillsSectionProps {
  skillsSnapshot: HarnessSkillsSnapshot | null;
  activeWorkspaceId: string;
  activeCaptureId?: string | null;
  onMineSkills?: () => Promise<SkillMiningReport>;
  onCompactSkills?: () => Promise<SkillCompactionReport>;
  onUpsertSkill?: (input: UpsertHarnessSkillInput) => Promise<HarnessSkill>;
  onSetSkillStatus?: (
    skillId: string,
    status: SkillStatus,
    pinned?: boolean | null
  ) => Promise<HarnessSkill>;
  onDeleteSkill?: (skillId: string) => Promise<void>;
  onRollbackSkill?: (skillId: string) => Promise<HarnessSkill>;
  onRefineSkillLlm?: (skillId: string) => Promise<HarnessSkill>;
  onUpdateSkillsPrefs?: (prefs: SkillsPrefs) => Promise<SkillsPrefs>;
  onTestMatchSkills?: (captureId: string) => Promise<MatchedSkill[]>;
  onExportSkillMarkdown?: (skillId: string) => Promise<string>;
  onImportSkillMarkdown?: (rawMd: string) => Promise<HarnessSkill>;
}

interface SkillFormDraft {
  name: string;
  skillKind: SkillKind;
  description: string;
  triggersCsv: string;
  glossaryText: string;
  polishInstructions: string;
}

const EMPTY_DRAFT: SkillFormDraft = {
  name: "",
  skillKind: "glossary_pack",
  description: "",
  triggersCsv: "",
  glossaryText: "",
  polishInstructions: "",
};

const SKILL_KIND_OPTIONS: ReadonlyArray<{ value: SkillKind; label: string }> = [
  { value: "glossary_pack", label: "Glossary" },
  { value: "meeting_format", label: "Format" },
  { value: "polish_playbook", label: "Polish" },
  { value: "client_recap", label: "Recap" },
];

const KIND_LABELS: Record<SkillKind, string> = {
  glossary_pack: "Glossary",
  meeting_format: "Format",
  polish_playbook: "Polish",
  client_recap: "Recap",
};

const PREF_ROWS: ReadonlyArray<{
  key: "autoDraftEnabled" | "autoApplyTranscriptGlossary" | "syncMarkdownFiles";
  title: string;
  hint: string;
}> = [
  {
    key: "autoDraftEnabled",
    title: "Auto-draft local skills from transcripts",
    hint: "Propose reusable glossary and format skills deterministically.",
  },
  {
    key: "autoApplyTranscriptGlossary",
    title: "Auto-apply glossary skills post-ASR",
    hint: "Fix recurring domain terms non-destructively after transcription.",
  },
  {
    key: "syncMarkdownFiles",
    title: "Sync SKILL.md files to workspace",
    hint: "Keep YAML-frontmatter Markdown files mirrored on disk.",
  },
];

function parseGlossaryLines(raw: string): SkillGlossaryRule[] {
  return raw
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const sep = line.includes("->") ? "->" : "→";
      const parts = line.split(sep);
      if (parts.length < 2) return null;
      const wrong = parts[0].trim();
      const canonical = parts.slice(1).join(sep).trim();
      return wrong && canonical ? { wrong, canonical } : null;
    })
    .filter((r): r is SkillGlossaryRule => r !== null);
}

function formatGlossaryLines(rules: SkillGlossaryRule[]): string {
  return rules.map((r) => `${r.wrong} -> ${r.canonical}`).join("\n");
}

function parseCsvList(raw: string): string[] {
  return raw.split(",").map((s) => s.trim()).filter(Boolean);
}

function SkillFormFields({
  draft,
  onChange,
  prefix,
}: {
  draft: SkillFormDraft;
  onChange: React.Dispatch<React.SetStateAction<SkillFormDraft>>;
  prefix: string;
}): React.ReactElement {
  return (
    <div className="vh-form-grid">
      <input
        type="text"
        className="vh-pill-input"
        placeholder="Skill name (e.g. Client Acme Glossary)"
        value={draft.name}
        onChange={(e) => onChange((d) => ({ ...d, name: e.target.value }))}
        aria-label={`${prefix} skill name`}
      />
      <GlassSelect
        value={draft.skillKind}
        options={SKILL_KIND_OPTIONS}
        ariaLabel={`${prefix} skill kind`}
        onChange={(skillKind) => onChange((d) => ({ ...d, skillKind }))}
      />
      <input
        type="text"
        className="vh-pill-input"
        placeholder="Short description"
        value={draft.description}
        onChange={(e) => onChange((d) => ({ ...d, description: e.target.value }))}
        aria-label={`${prefix} skill description`}
      />
      <input
        type="text"
        className="vh-pill-input"
        placeholder="Trigger keywords (comma-separated, e.g. acme, sprint, pipewire)"
        value={draft.triggersCsv}
        onChange={(e) => onChange((d) => ({ ...d, triggersCsv: e.target.value }))}
        aria-label={`${prefix} trigger keywords`}
      />
      <textarea
        className="vh-textarea"
        rows={2}
        placeholder="Glossary rules (one per line: wrong -> canonical)"
        value={draft.glossaryText}
        onChange={(e) => onChange((d) => ({ ...d, glossaryText: e.target.value }))}
        aria-label={`${prefix} glossary rules`}
      />
      <textarea
        className="vh-textarea"
        rows={3}
        placeholder="Polish or recap instructions"
        value={draft.polishInstructions}
        onChange={(e) =>
          onChange((d) => ({ ...d, polishInstructions: e.target.value }))
        }
        aria-label={`${prefix} polish instructions`}
      />
    </div>
  );
}

export function SkillsSection({
  skillsSnapshot,
  activeWorkspaceId,
  activeCaptureId = null,
  onMineSkills,
  onCompactSkills,
  onUpsertSkill,
  onSetSkillStatus,
  onDeleteSkill,
  onRollbackSkill,
  onRefineSkillLlm,
  onUpdateSkillsPrefs,
  onTestMatchSkills,
  onExportSkillMarkdown,
  onImportSkillMarkdown,
}: SkillsSectionProps): React.ReactElement {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [filterTab, setFilterTab] = useState<"active" | "draft" | "archived">("active");
  const [showComposer, setShowComposer] = useState(false);
  const [showImport, setShowImport] = useState(false);
  const [composer, setComposer] = useState<SkillFormDraft>(EMPTY_DRAFT);
  const [importMd, setImportMd] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState<SkillFormDraft>(EMPTY_DRAFT);
  const [testResults, setTestResults] = useState<
    Record<string, { matched: boolean; score: number; reasons: string[] }>
  >({});

  const skills = skillsSnapshot?.skills ?? [];
  const prefs: SkillsPrefs = skillsSnapshot?.prefs ?? {
    autoDraftEnabled: true,
    autoApplyTranscriptGlossary: true,
    staleAfterDays: 30,
    syncMarkdownFiles: true,
  };

  const draftSkills = skills.filter((s) => s.status === "draft");
  const activeSkills = skills.filter((s) => s.status === "active");
  const archivedSkills = skills.filter(
    (s) => s.status === "stale" || s.status === "archived"
  );
  const visibleLibrary =
    filterTab === "active"
      ? activeSkills
      : filterTab === "draft"
        ? draftSkills
        : archivedSkills;

  const run = async (id: string, fn: () => Promise<unknown>, fallback: string) => {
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

  const startEditing = (skill: HarnessSkill) => {
    setEditingId(skill.id);
    setEditDraft({
      name: skill.name,
      skillKind: skill.skillKind,
      description: skill.description,
      triggersCsv: skill.triggerKeywords.join(", "),
      glossaryText: formatGlossaryLines(skill.glossaryRules),
      polishInstructions: skill.polishInstructions,
    });
  };

  const handleTestMatch = async (skillId: string) => {
    if (!activeCaptureId || !onTestMatchSkills) return;
    await run(`test-${skillId}`, async () => {
      const matches = await onTestMatchSkills(activeCaptureId);
      const hit = matches.find((m) => m.skill.id === skillId);
      setTestResults((prev) => ({
        ...prev,
        [skillId]: hit
          ? { matched: true, score: hit.score, reasons: hit.matchReasons }
          : { matched: false, score: 0, reasons: [] },
      }));
      return hit
        ? `Matched active note (score ${hit.score.toFixed(1)}).`
        : "No match on active note.";
    }, "Skill match test complete.");
  };

  const handleExportMd = (skill: HarnessSkill) => {
    if (!onExportSkillMarkdown) return;
    void run(`exp-${skill.id}`, async () => {
      const md = await onExportSkillMarkdown(skill.id);
      try {
        await navigator.clipboard.writeText(md);
        return `Copied ${skill.slug}.md to clipboard.`;
      } catch {
        return `Exported ${skill.slug}.md.`;
      }
    }, "Exported SKILL.md.");
  };

  return (
    <div className="vh-settings-stack" aria-label="Local skills workspace">
      {statusMsg && (
        <div className="vh-settings-notice" role="status">
          {statusMsg}
        </div>
      )}

      <div className="vh-setting-card" aria-label="Skills controls">
        <div className="vh-setting-copy">
          <h3 className="vh-setting-heading">Local Self-Improving Skills</h3>
          <p className="vh-muted-copy">
            Deterministic playbooks mined from your archive and synced as portable{" "}
            <code>SKILL.md</code> files.
          </p>
        </div>
        <div className="vh-theme-pills">
          {onMineSkills && (
            <button
              type="button"
              className="vh-pill-btn vh-pill-btn-primary"
              disabled={busyId === "mine"}
              onClick={() =>
                void run("mine", async () => {
                  const rep = await onMineSkills();
                  return `Created ${rep.createdDrafts.length} draft skill(s) from ${rep.scannedCaptures} captures`;
                }, "Pattern mining finished.")
              }
            >
              {busyId === "mine" ? "Mining…" : "Mine Patterns Now"}
            </button>
          )}
          {onCompactSkills && (
            <button
              type="button"
              className="vh-pill-btn"
              disabled={busyId === "compact"}
              onClick={() =>
                void run("compact", async () => {
                  const rep = await onCompactSkills();
                  return `Compacted ${rep.markedStale} stale and ${rep.autoArchived} archived skill(s).`;
                }, "Skill compaction finished.")
              }
            >
              {busyId === "compact" ? "Compacting…" : "Compact Stale Skills"}
            </button>
          )}
          {onUpsertSkill && (
            <button
              type="button"
              className="vh-pill-btn"
              onClick={() => {
                setShowComposer((v) => !v);
                setShowImport(false);
              }}
            >
              + New Skill
            </button>
          )}
          {onImportSkillMarkdown && (
            <button
              type="button"
              className="vh-ghost-pill"
              onClick={() => {
                setShowImport((v) => !v);
                setShowComposer(false);
              }}
            >
              Import SKILL.md
            </button>
          )}
        </div>

        {showComposer && onUpsertSkill && (
          <form
            className="vh-update-box"
            onSubmit={(e) => {
              e.preventDefault();
              if (!composer.name.trim()) return;
              void run("create-skill", async () => {
                await onUpsertSkill({
                  workspaceId: activeWorkspaceId,
                  name: composer.name.trim(),
                  skillKind: composer.skillKind,
                  description: composer.description.trim(),
                  status: "active",
                  triggerKeywords: parseCsvList(composer.triggersCsv),
                  glossaryRules: parseGlossaryLines(composer.glossaryText),
                  polishInstructions: composer.polishInstructions.trim(),
                });
                setComposer(EMPTY_DRAFT);
                setShowComposer(false);
              }, "Active skill created.");
            }}
          >
            <strong className="vh-model-name">New Local Skill</strong>
            <SkillFormFields draft={composer} onChange={setComposer} prefix="New" />
            <div className="vh-inline-actions">
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={!composer.name.trim() || busyId === "create-skill"}
              >
                Save Active Skill
              </button>
              <button type="button" className="vh-ghost-pill" onClick={() => setShowComposer(false)}>
                Cancel
              </button>
            </div>
          </form>
        )}

        {showImport && onImportSkillMarkdown && (
          <form
            className="vh-update-box"
            onSubmit={(e) => {
              e.preventDefault();
              if (!importMd.trim()) return;
              void run("import-md", async () => {
                const created = await onImportSkillMarkdown(importMd.trim());
                setImportMd("");
                setShowImport(false);
                return `Imported skill "${created.name}".`;
              }, "SKILL.md imported.");
            }}
          >
            <strong className="vh-model-name">Import SKILL.md</strong>
            <textarea
              className="vh-textarea"
              rows={5}
              placeholder={"---\nname: Client Glossary\nkind: glossary_pack\ntriggers: [acme]\n---\n"}
              value={importMd}
              onChange={(e) => setImportMd(e.target.value)}
              aria-label="SKILL.md markdown content"
            />
            <div className="vh-inline-actions">
              <button
                type="submit"
                className="vh-pill-btn vh-pill-btn-primary"
                disabled={!importMd.trim() || busyId === "import-md"}
              >
                Import Markdown
              </button>
              <button type="button" className="vh-ghost-pill" onClick={() => setShowImport(false)}>
                Cancel
              </button>
            </div>
          </form>
        )}
      </div>

      {draftSkills.length > 0 && (
        <div className="vh-setting-card" aria-label="Draft skill proposals">
          <div className="vh-setting-row">
            <h3 className="vh-setting-heading">Draft Proposals</h3>
            <span className="vh-rec-badge num">{draftSkills.length} pending</span>
          </div>
          <div className="vh-model-table">
            {draftSkills.map((skill) => (
              <div key={skill.id} className="vh-update-box vh-skill-card">
                <span className="vh-model-name">
                  {skill.name}
                  <span className="vh-role-badge">{KIND_LABELS[skill.skillKind]}</span>
                  <span className="vh-meta-pill num">{Math.round(skill.confidence * 100)}%</span>
                </span>
                {skill.triggerKeywords.length > 0 && (
                  <p className="vh-muted-copy">
                    Triggers: {skill.triggerKeywords.slice(0, 6).join(", ")}
                  </p>
                )}
                {skill.glossaryRules.length > 0 ? (
                  <p className="vh-muted-copy">
                    {skill.glossaryRules
                      .slice(0, 3)
                      .map((r) => `${r.wrong} → ${r.canonical}`)
                      .join(" · ")}
                  </p>
                ) : (
                  skill.polishInstructions && (
                    <p className="vh-muted-copy">{skill.polishInstructions.slice(0, 140)}</p>
                  )
                )}
                <div className="vh-inline-actions">
                  {onSetSkillStatus && (
                    <button
                      type="button"
                      className="vh-pill-btn vh-pill-btn-primary"
                      disabled={busyId === `app-${skill.id}`}
                      onClick={() =>
                        void run(`app-${skill.id}`, () => onSetSkillStatus(skill.id, "active"), `Approved "${skill.name}".`)
                      }
                    >
                      Approve
                    </button>
                  )}
                  {onRefineSkillLlm && (
                    <button
                      type="button"
                      className="vh-pill-btn"
                      disabled={busyId === `ref-${skill.id}`}
                      onClick={() =>
                        void run(`ref-${skill.id}`, () => onRefineSkillLlm(skill.id), `Refined "${skill.name}" locally.`)
                      }
                    >
                      {busyId === `ref-${skill.id}` ? "Refining…" : "Refine Locally"}
                    </button>
                  )}
                  {onSetSkillStatus && (
                    <button
                      type="button"
                      className="vh-ghost-pill"
                      disabled={busyId === `dis-${skill.id}`}
                      onClick={() =>
                        void run(`dis-${skill.id}`, () => onSetSkillStatus(skill.id, "archived"), `Dismissed "${skill.name}".`)
                      }
                    >
                      Dismiss
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="vh-setting-card" aria-label="Skills library">
        <div className="vh-setting-row">
          <h3 className="vh-setting-heading">Skills Library</h3>
          <div className="vh-seg-group" role="group" aria-label="Filter skills">
            {(
              [
                ["active", `Active (${activeSkills.length})`],
                ["draft", `Drafts (${draftSkills.length})`],
                ["archived", `Stale / Archived (${archivedSkills.length})`],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`vh-seg-pill ${filterTab === key ? "is-active" : ""}`}
                onClick={() => setFilterTab(key)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {visibleLibrary.length === 0 ? (
          <p className="vh-muted-copy">
            No skills in this view yet. Run Mine Patterns Now or create a new skill.
          </p>
        ) : (
          <div className="vh-model-table">
            {visibleLibrary.map((skill) => {
              const testRes = testResults[skill.id];
              const isEditing = editingId === skill.id;
              const isInactive = skill.status === "stale" || skill.status === "archived";
              return (
                <div key={skill.id} className="vh-update-box vh-skill-card">
                  <div className="vh-setting-row">
                    <div className="vh-model-meta">
                      <span className="vh-model-name">
                        {skill.name}
                        <span className="vh-role-badge">{KIND_LABELS[skill.skillKind]}</span>
                        {skill.status === "stale" && <span className="vh-meta-pill">Stale</span>}
                      </span>
                      <span className="vh-muted-copy num">
                        Used {skill.usageCount}× · +{skill.thumbsUp} / -{skill.thumbsDown}
                        {skill.description ? ` · ${skill.description}` : ""}
                      </span>
                    </div>
                    {onSetSkillStatus && (
                      <button
                        type="button"
                        className={`vh-ghost-pill ${skill.pinned ? "is-pinned" : ""}`}
                        onClick={() =>
                          void run(
                            `pin-${skill.id}`,
                            () => onSetSkillStatus(skill.id, skill.status, !skill.pinned),
                            skill.pinned ? "Skill unpinned." : "Skill pinned."
                          )
                        }
                      >
                        {skill.pinned ? "Pinned" : "Pin"}
                      </button>
                    )}
                  </div>

                  {testRes && (
                    <div className="vh-skill-pill num" role="status">
                      {testRes.matched
                        ? `Matched · Score ${testRes.score.toFixed(1)}${
                            testRes.reasons.length > 0 ? ` · ${testRes.reasons.join(", ")}` : ""
                          }`
                        : "No match on active note"}
                    </div>
                  )}

                  {isEditing && onUpsertSkill ? (
                    <form
                      className="vh-form-grid"
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (!editDraft.name.trim()) return;
                        void run(`save-${skill.id}`, async () => {
                          await onUpsertSkill({
                            id: skill.id,
                            workspaceId: activeWorkspaceId,
                            name: editDraft.name.trim(),
                            skillKind: editDraft.skillKind,
                            description: editDraft.description.trim(),
                            status: skill.status,
                            pinned: skill.pinned,
                            triggerKeywords: parseCsvList(editDraft.triggersCsv),
                            glossaryRules: parseGlossaryLines(editDraft.glossaryText),
                            polishInstructions: editDraft.polishInstructions.trim(),
                          });
                          setEditingId(null);
                        }, `Updated "${editDraft.name.trim()}".`);
                      }}
                    >
                      <SkillFormFields draft={editDraft} onChange={setEditDraft} prefix="Edit" />
                      <div className="vh-inline-actions">
                        <button
                          type="submit"
                          className="vh-pill-btn vh-pill-btn-primary"
                          disabled={busyId === `save-${skill.id}`}
                        >
                          Save Changes
                        </button>
                        <button type="button" className="vh-ghost-pill" onClick={() => setEditingId(null)}>
                          Cancel
                        </button>
                      </div>
                    </form>
                  ) : (
                    <div className="vh-theme-pills">
                      {onTestMatchSkills && (
                        <button
                          type="button"
                          className="vh-pill-btn"
                          disabled={!activeCaptureId || busyId === `test-${skill.id}`}
                          onClick={() => void handleTestMatch(skill.id)}
                        >
                          Test on Active Note
                        </button>
                      )}
                      {onUpsertSkill && (
                        <button type="button" className="vh-pill-btn" onClick={() => startEditing(skill)}>
                          Edit
                        </button>
                      )}
                      {onExportSkillMarkdown && (
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() => handleExportMd(skill)}
                        >
                          Export SKILL.md
                        </button>
                      )}
                      {skill.hasRollback && onRollbackSkill && (
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() =>
                            void run(`rb-${skill.id}`, () => onRollbackSkill(skill.id), `Rolled back "${skill.name}".`)
                          }
                        >
                          Rollback
                        </button>
                      )}
                      {onSetSkillStatus && (
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() =>
                            void run(
                              `${isInactive ? "res" : "arc"}-${skill.id}`,
                              () => onSetSkillStatus(skill.id, isInactive ? "active" : "archived"),
                              `${isInactive ? "Restored" : "Archived"} "${skill.name}".`
                            )
                          }
                        >
                          {isInactive ? "Restore" : "Archive"}
                        </button>
                      )}
                      {onDeleteSkill && (
                        <button
                          type="button"
                          className="vh-ghost-pill"
                          onClick={() =>
                            void run(`del-${skill.id}`, () => onDeleteSkill(skill.id), `Deleted "${skill.name}".`)
                          }
                        >
                          Delete
                        </button>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {onUpdateSkillsPrefs && (
        <div className="vh-setting-card" aria-label="Skills preferences">
          {PREF_ROWS.map((row) => (
            <div key={row.key} className="vh-setting-row">
              <div className="vh-setting-copy">
                <h3 className="vh-setting-heading">{row.title}</h3>
                <p className="vh-muted-copy">{row.hint}</p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={prefs[row.key]}
                aria-label={row.title}
                className={`vh-switch ${prefs[row.key] ? "is-on" : ""}`}
                onClick={() =>
                  void run(
                    `pref-${row.key}`,
                    () => onUpdateSkillsPrefs({ ...prefs, [row.key]: !prefs[row.key] }),
                    "Skills preference saved."
                  )
                }
              >
                <span className="vh-switch-thumb" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
