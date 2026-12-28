-- Voice Harness E1 Complete SQLite WAL + FTS5 Schema (Spec #8)
-- Governed by GLOSSARY.md, DESIGN.md v1.0, and ADR-0001.

CREATE TABLE IF NOT EXISTS workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS captures (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    capture_kind TEXT NOT NULL CHECK (capture_kind IN ('Capture-Single', 'Capture-Meeting')),
    area TEXT NOT NULL CHECK (area IN ('Unsorted', 'Meetings', 'Recordings', 'Conversations', 'Journal')),
    sub_area TEXT,
    folder TEXT,
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    media_type TEXT NOT NULL DEFAULT 'audio' CHECK (media_type IN ('audio', 'video')),
    media_storage_kind TEXT NOT NULL DEFAULT 'managed' CHECK (media_storage_kind IN ('managed', 'linked', 'removed')),
    media_path TEXT,
    source_label TEXT NOT NULL DEFAULT '',
    asr_model TEXT NOT NULL DEFAULT 'cohere-transcribe-2.0 · Q8_0 (CPU)',
    duration_ms INTEGER NOT NULL DEFAULT 0,
    waveform_peaks_20hz BLOB NOT NULL DEFAULT X'',
    waveform_channels INTEGER NOT NULL DEFAULT 1,
    retention_override TEXT,
    suggested_area TEXT,
    suggested_sub_area TEXT,
    suggested_rule TEXT,
    meeting_notes_md TEXT NOT NULL DEFAULT '',
    pre_meeting_notes_snapshot TEXT,
    recorded_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_captures_workspace_area
    ON captures(workspace_id, area, sub_area, recorded_at DESC);
CREATE INDEX IF NOT EXISTS idx_captures_workspace_folder
    ON captures(workspace_id, folder);
CREATE INDEX IF NOT EXISTS idx_captures_workspace_pinned
    ON captures(workspace_id, pinned, recorded_at DESC);

CREATE TABLE IF NOT EXISTS tags (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    UNIQUE(workspace_id, name)
);

CREATE TABLE IF NOT EXISTS capture_tags (
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (capture_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_capture_tags_tag
    ON capture_tags(tag_id, capture_id);

CREATE TABLE IF NOT EXISTS speakers (
    id TEXT PRIMARY KEY,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    slot_id TEXT NOT NULL,
    name TEXT NOT NULL,
    is_self INTEGER NOT NULL DEFAULT 0 CHECK (is_self IN (0, 1)),
    color_var TEXT NOT NULL DEFAULT '--spk-1',
    talk_ms INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_speakers_capture
    ON speakers(capture_id);

CREATE TABLE IF NOT EXISTS transcript_blocks (
    id TEXT PRIMARY KEY,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    speaker_id TEXT REFERENCES speakers(id) ON DELETE SET NULL,
    text TEXT NOT NULL,
    words_json TEXT,
    healed_history_json TEXT
);

CREATE INDEX IF NOT EXISTS idx_transcript_blocks_capture_seq
    ON transcript_blocks(capture_id, seq);

CREATE TABLE IF NOT EXISTS editor_notes (
    block_id TEXT PRIMARY KEY REFERENCES transcript_blocks(id) ON DELETE CASCADE,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_editor_notes_capture
    ON editor_notes(capture_id);

CREATE TABLE IF NOT EXISTS polish_profiles (
    id TEXT PRIMARY KEY,
    workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    system_prompt TEXT NOT NULL DEFAULT '',
    model_fit_tier TEXT NOT NULL DEFAULT 'small_friendly',
    default_provider TEXT NOT NULL DEFAULT 'openai_compat',
    default_model TEXT NOT NULL DEFAULT 'deepseek-chat',
    is_builtin INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS polish_outputs (
    id TEXT PRIMARY KEY,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    profile_id TEXT REFERENCES polish_profiles(id) ON DELETE SET NULL,
    profile_name TEXT NOT NULL,
    version_num INTEGER NOT NULL DEFAULT 1,
    provider TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT '',
    tokens_used INTEGER NOT NULL DEFAULT 0,
    summary TEXT NOT NULL DEFAULT '',
    content_md TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_polish_outputs_capture
    ON polish_outputs(capture_id, version_num DESC);

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    source_ms INTEGER NOT NULL DEFAULT 0,
    text TEXT NOT NULL,
    owner TEXT,
    done INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tasks_workspace_done
    ON tasks(workspace_id, done, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_tasks_capture
    ON tasks(capture_id, source_ms ASC);

CREATE TABLE IF NOT EXISTS source_rules (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    match_pattern TEXT NOT NULL,
    match_field TEXT NOT NULL DEFAULT 'portal.app_id',
    target_area TEXT NOT NULL CHECK (target_area IN ('Unsorted', 'Meetings', 'Recordings', 'Conversations', 'Journal')),
    target_sub_area TEXT,
    capture_kind TEXT NOT NULL DEFAULT 'Capture-Meeting' CHECK (capture_kind IN ('Capture-Single', 'Capture-Meeting')),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    priority INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS harness_vocab (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    wrong_variant TEXT NOT NULL,
    canonical_term TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 0.5,
    status TEXT NOT NULL CHECK (status IN ('pending_card', 'active', 'ignored')),
    capture_id TEXT REFERENCES captures(id) ON DELETE SET NULL,
    block_id TEXT REFERENCES transcript_blocks(id) ON DELETE SET NULL,
    start_ms INTEGER,
    end_ms INTEGER,
    context_sentence TEXT,
    candidates_json TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_harness_vocab_workspace_status
    ON harness_vocab(workspace_id, status);

CREATE TABLE IF NOT EXISTS workspace_context_sources (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('git_repo', 'directory', 'note')),
    label TEXT NOT NULL,
    path_or_content TEXT NOT NULL,
    token_budget INTEGER NOT NULL DEFAULT 1000,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS calendar_sources (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('maton_google', 'google_calendar', 'outlook_calendar', 'ics_file', 'ics_url')),
    label TEXT NOT NULL,
    endpoint_or_path TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    last_synced_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS calendar_cache (
    id TEXT PRIMARY KEY,
    source_id TEXT REFERENCES calendar_sources(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    title TEXT NOT NULL,
    starts_at TEXT NOT NULL,
    ends_at TEXT NOT NULL,
    attendees_json TEXT,
    location_or_url TEXT,
    fetched_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_calendar_cache_workspace_starts
    ON calendar_cache(workspace_id, starts_at ASC);

CREATE TABLE IF NOT EXISTS area_retention_policies (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    area TEXT NOT NULL CHECK (area IN ('Meetings', 'Recordings', 'Conversations', 'Journal')),
    retain_days INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    updated_at TEXT NOT NULL,
    PRIMARY KEY (workspace_id, area)
);

CREATE TABLE IF NOT EXISTS app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    theme TEXT NOT NULL DEFAULT 'carbon' CHECK (theme IN ('carbon', 'smoke-glass', 'white-glass', 'midnight', 'paper')),
    accent TEXT NOT NULL DEFAULT 'copper' CHECK (accent IN ('copper', 'teal', 'cobalt')),
    tile_opacity REAL NOT NULL DEFAULT 0.76,
    glass_blur INTEGER NOT NULL DEFAULT 16,
    active_workspace_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    extra_json TEXT NOT NULL DEFAULT '{}'
);

INSERT OR IGNORE INTO app_settings (id, theme, accent, tile_opacity, glass_blur)
VALUES (1, 'carbon', 'copper', 0.76, 16);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    capture_id TEXT REFERENCES captures(id) ON DELETE CASCADE,
    job_kind TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    priority INTEGER NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL DEFAULT '{}',
    result_json TEXT,
    error_message TEXT,
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_jobs_status_priority
    ON jobs(status, priority DESC, created_at ASC);

CREATE VIRTUAL TABLE IF NOT EXISTS archive_fts USING fts5(
    entity_kind UNINDEXED,
    entity_id UNINDEXED,
    capture_id UNINDEXED,
    workspace_id UNINDEXED,
    start_ms UNINDEXED,
    title,
    body,
    tags,
    speaker_name
);

CREATE TABLE IF NOT EXISTS tracking_settings (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0,
    auto_analyze_on_transcribe INTEGER NOT NULL DEFAULT 0,
    track_outcomes INTEGER NOT NULL DEFAULT 1,
    track_meeting_progress INTEGER NOT NULL DEFAULT 1,
    track_project_tracks INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS capture_insights (
    capture_id TEXT PRIMARY KEY REFERENCES captures(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    outcomes_json TEXT NOT NULL DEFAULT '[]',
    progress_status TEXT NOT NULL DEFAULT 'in_progress',
    progress_summary TEXT NOT NULL DEFAULT '',
    progress_percent INTEGER NOT NULL DEFAULT 0,
    project_tracks_json TEXT NOT NULL DEFAULT '[]',
    analyzed_with TEXT NOT NULL DEFAULT 'local_heuristic',
    analyzed_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS project_tracks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'at_risk', 'blocked', 'completed', 'paused')),
    progress_percent INTEGER NOT NULL DEFAULT 0,
    latest_outcome TEXT NOT NULL DEFAULT '',
    last_capture_id TEXT REFERENCES captures(id) ON DELETE SET NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(workspace_id, name)
);

CREATE INDEX IF NOT EXISTS idx_project_tracks_workspace
    ON project_tracks(workspace_id, updated_at DESC);

-- Voice Harness v1.4/v1.5: Unified Persons (CRM) <-> Projects (Topic Clusters) <-> Notes,
-- Bidirectional Commitment Ledger & Firewalled Private Notes.

CREATE TABLE IF NOT EXISTS persons (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    email TEXT,
    role_or_org TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE(workspace_id, name)
);

CREATE INDEX IF NOT EXISTS idx_persons_workspace
    ON persons(workspace_id, last_seen_at DESC);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'on_hold', 'completed')),
    rolling_brief TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(workspace_id, name)
);

CREATE INDEX IF NOT EXISTS idx_projects_workspace
    ON projects(workspace_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS capture_projects (
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    PRIMARY KEY (capture_id, project_id)
);

CREATE TABLE IF NOT EXISTS capture_persons (
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    PRIMARY KEY (capture_id, person_id)
);

CREATE TABLE IF NOT EXISTS commitments (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    capture_id TEXT REFERENCES captures(id) ON DELETE SET NULL,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    person_id TEXT REFERENCES persons(id) ON DELETE SET NULL,
    direction TEXT NOT NULL DEFAULT 'i_owe' CHECK (direction IN ('i_owe', 'they_owe', 'mutual')),
    text TEXT NOT NULL,
    owner_name TEXT NOT NULL DEFAULT '',
    evidence_quote TEXT NOT NULL DEFAULT '',
    source_ms INTEGER NOT NULL DEFAULT 0,
    deadline_at TEXT,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'deferred', 'cancelled', 'resolved_in_call')),
    times_deferred INTEGER NOT NULL DEFAULT 0,
    confirmed INTEGER NOT NULL DEFAULT 1 CHECK (confirmed IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_commitments_workspace_status
    ON commitments(workspace_id, status, deadline_at ASC);
CREATE INDEX IF NOT EXISTS idx_commitments_capture
    ON commitments(capture_id);

CREATE TABLE IF NOT EXISTS capture_private_notes (
    capture_id TEXT PRIMARY KEY REFERENCES captures(id) ON DELETE CASCADE,
    content_md TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ritual_entries (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('morning_braindump', 'evening_shutdown')),
    capture_id TEXT REFERENCES captures(id) ON DELETE SET NULL,
    raw_text TEXT NOT NULL DEFAULT '',
    extracted_commitment_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ritual_entries_workspace_time
    ON ritual_entries(workspace_id, created_at DESC);

CREATE TABLE IF NOT EXISTS commitment_calendar_links (
    commitment_id TEXT PRIMARY KEY REFERENCES commitments(id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('google_calendar', 'outlook_calendar', 'ics_export')),
    external_event_id TEXT NOT NULL,
    event_url TEXT,
    synced_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS linked_github_repos (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    owner_repo TEXT NOT NULL,
    default_branch TEXT NOT NULL DEFAULT 'main',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    last_synced_at TEXT,
    created_at TEXT NOT NULL,
    UNIQUE(workspace_id, owner_repo)
);

CREATE TABLE IF NOT EXISTS github_items_cache (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    repo_id TEXT NOT NULL REFERENCES linked_github_repos(id) ON DELETE CASCADE,
    owner_repo TEXT NOT NULL,
    item_kind TEXT NOT NULL CHECK (item_kind IN ('issue', 'pr')),
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open',
    author_login TEXT NOT NULL DEFAULT '',
    assignees_json TEXT NOT NULL DEFAULT '[]',
    reviewers_json TEXT NOT NULL DEFAULT '[]',
    labels_json TEXT NOT NULL DEFAULT '[]',
    html_url TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(workspace_id, owner_repo, item_kind, number)
);

CREATE INDEX IF NOT EXISTS idx_github_items_workspace_state
    ON github_items_cache(workspace_id, state, number DESC);

CREATE TABLE IF NOT EXISTS harness_skills (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    skill_kind TEXT NOT NULL CHECK (skill_kind IN (
        'glossary_pack', 'meeting_format', 'polish_playbook', 'client_recap'
    )),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN (
        'draft', 'active', 'stale', 'archived'
    )),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    origin TEXT NOT NULL DEFAULT 'mined_local' CHECK (origin IN (
        'user', 'mined_local', 'llm_refined'
    )),
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    area_filter TEXT,
    trigger_keywords_json TEXT NOT NULL DEFAULT '[]',
    trigger_people_json TEXT NOT NULL DEFAULT '[]',
    trigger_title_globs_json TEXT NOT NULL DEFAULT '[]',
    glossary_rules_json TEXT NOT NULL DEFAULT '[]',
    polish_instructions TEXT NOT NULL DEFAULT '',
    summary_template_md TEXT NOT NULL DEFAULT '',
    recap_template_json TEXT NOT NULL DEFAULT '{}',
    preferred_profile_id TEXT REFERENCES polish_profiles(id) ON DELETE SET NULL,
    evidence_capture_ids_json TEXT NOT NULL DEFAULT '[]',
    confidence REAL NOT NULL DEFAULT 0.6,
    usage_count INTEGER NOT NULL DEFAULT 0,
    thumbs_up INTEGER NOT NULL DEFAULT 0,
    thumbs_down INTEGER NOT NULL DEFAULT 0,
    post_edit_count INTEGER NOT NULL DEFAULT 0,
    last_applied_at TEXT,
    previous_revision_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(workspace_id, slug)
);

CREATE INDEX IF NOT EXISTS idx_harness_skills_ws_status
    ON harness_skills(workspace_id, status, pinned DESC, usage_count DESC);

CREATE TABLE IF NOT EXISTS skill_applications (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL REFERENCES harness_skills(id) ON DELETE CASCADE,
    capture_id TEXT NOT NULL REFERENCES captures(id) ON DELETE CASCADE,
    stage TEXT NOT NULL CHECK (stage IN ('transcript_heal', 'polish', 'client_recap', 'voicey_hint')),
    match_score INTEGER NOT NULL DEFAULT 0,
    feedback INTEGER CHECK (feedback IN (-1, 0, 1)),
    applied_at TEXT NOT NULL,
    UNIQUE(skill_id, capture_id, stage)
);

CREATE INDEX IF NOT EXISTS idx_skill_apps_capture
    ON skill_applications(capture_id, applied_at DESC);

-- Voice Harness v2.0: Encrypted Local-First Multi-Device Sync (CRDT + HLC)
CREATE TABLE IF NOT EXISTS sync_field_clocks (
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    field_name TEXT NOT NULL,
    hlc_wall_ms INTEGER NOT NULL,
    hlc_logical INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    PRIMARY KEY (entity_kind, entity_id, field_name)
);

CREATE TABLE IF NOT EXISTS sync_orset_dots (
    set_kind TEXT NOT NULL,
    item_key TEXT NOT NULL,
    dot_id TEXT NOT NULL,
    hlc_wall_ms INTEGER NOT NULL,
    hlc_logical INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
    PRIMARY KEY (set_kind, item_key, dot_id)
);

CREATE INDEX IF NOT EXISTS idx_sync_orset_active
    ON sync_orset_dots(set_kind, item_key, removed);

CREATE TABLE IF NOT EXISTS sync_tombstones (
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    hlc_wall_ms INTEGER NOT NULL,
    hlc_logical INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    PRIMARY KEY (entity_kind, entity_id)
);

CREATE TABLE IF NOT EXISTS sync_applied_segments (
    workspace_id TEXT NOT NULL,
    segment_name TEXT NOT NULL,
    device_id TEXT NOT NULL,
    max_hlc_wall_ms INTEGER NOT NULL,
    op_count INTEGER NOT NULL DEFAULT 0,
    applied_at TEXT NOT NULL,
    PRIMARY KEY (workspace_id, segment_name)
);
