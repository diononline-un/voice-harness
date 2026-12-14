// Three structurally distinct UI variants of the Voice Harness shell & Capture view,
// switchable via ?variant=A|B|C on the prototype route.

import {
  AREAS,
  INITIAL_CAPTURES,
  POLISH_PROFILES,
  SOURCE_RULES,
  UPCOMING_MEETINGS,
  WORKSPACES,
} from "./mock-data.js";

const VARIANTS = [
  { key: "E", name: "Calm 25 · 50 · 25 (Navigation · Work & Polish · Meetings & Tasks + Telemetry Bar)" },
  { key: "D", name: "Cut B1: 4-Column Finder Workbench" },
  { key: "A", name: "Topbar + 3-Zone Focus" },
  { key: "B", name: "Classic Sidebar Workbench" },
  { key: "C", name: "Topbar + Studio Deck" },
];

const THEMES = [
  { key: "carbon", label: "Carbon Dark" },
  { key: "smoke-glass", label: "Smoke Black Glass" },
  { key: "white-glass", label: "Apple White Glass" },
  { key: "midnight", label: "Graphite Midnight" },
  { key: "paper", label: "Warm Paper" },
];

const ACCENTS = [
  { key: "copper", label: "Copper", hex: "#ee9b63" },
  { key: "teal", label: "Teal", hex: "#3dd6be" },
  { key: "cobalt", label: "Cobalt", hex: "#7aa7f7" },
];

const params = new URLSearchParams(window.location.search);

const state = {
  variant: ["A", "B", "C", "D", "E"].includes(params.get("variant")) ? params.get("variant") : "E",
  theme: ["carbon", "smoke-glass", "white-glass", "midnight", "paper"].includes(
    params.get("theme")
  )
    ? params.get("theme")
    : "carbon",
  accent: ["teal", "copper", "cobalt"].includes(params.get("accent"))
    ? params.get("accent")
    : "copper",
  workspaceId: "ws-werkbank",
  activeBucket: "All", // "All" | "Meetings" | "Recordings" | "Conversations" | "Journal" | "Unsorted"
  activeSubFilter: "Alle",
  activeFolderFilter: null,
  activeTagFilter: null,
  expandedFolder: null,
  showThemePopover: false,
  tileOpacity: 0.76,
  customCss: ":root {\n  --tile-opacity: 0.76;\n  --glass-blur: 16px;\n}",
  sessionTokens: 3420,
  showPolishPicker: false,
  activeLensId: "transcript", // "transcript" | polishOutput.id
  treeCollapsed: false,
  inspectorCollapsed: false,
  searchQuery: "",
  captures: structuredClone(INITIAL_CAPTURES),
  selectedCaptureId: "cap-pipewire-sync",
  currentTimeSec: 94,
  isPlaying: false,
  speakerFilterId: null,
  highlightedKeyword: null,
  centerDocTab: "transcript", // "transcript" | "polish" (used in Variant A)
  selectedProfileId: POLISH_PROFILES[0].id,
  selectedPolishIndex: 0,
  isPolishing: false,
  kindPreviewOverride: null, // null | "Capture-Single" | "Capture-Meeting"
  showSourceRules: false,
};

let playTimer = null;

function renderCompanionSeal() {
  const active = state.isPlaying || state.isPolishing;
  return `
    <svg
      class="companion-seal ${active ? "is-active" : ""}"
      viewBox="0 0 24 24"
      role="img"
      aria-label="Voice Harness companion seal"
    >
      <path
        fill="var(--surface-2)"
        stroke="var(--line-strong)"
        stroke-width="1"
        d="M3 12C3 5 5 3 12 3C19 3 21 5 21 12C21 19 19 21 12 21C5 21 3 19 3 12Z"
      ></path>
      <rect x="6" y="11.2" width="12" height="1.6" rx="0.8" fill="var(--ink-secondary)"></rect>
      <g class="seal-needle">
        <path d="M12 5L14.2 12L9.8 12Z" fill="var(--accent-fill)"></path>
        <path d="M12 19L9.8 12L14.2 12Z" fill="var(--ink-primary)"></path>
      </g>
      <circle cx="12" cy="12" r="1.2" fill="var(--ground)"></circle>
    </svg>
  `;
}

function svgIcon(name) {
  const paths = {
    play: '<polygon points="6 4 20 12 6 20 6 4"></polygon>',
    pause: '<rect x="6" y="4" width="4" height="16"></rect><rect x="14" y="4" width="4" height="16"></rect>',
    mic: '<rect x="9" y="2" width="6" height="11" rx="3"></rect><path d="M5 10a7 7 0 0 0 14 0"></path><line x1="12" y1="17" x2="12" y2="22"></line>',
    pin: '<path d="M12 17v5"></path><path d="M8 3h8l-1 6 3 3v2H6v-2l3-3-1-6z"></path>',
    spark: '<path d="M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2L12 3z"></path>',
    video: '<rect x="2" y="5" width="14" height="14" rx="2"></rect><polygon points="16 10 22 7 22 17 16 14 16 10"></polygon>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"></path>',
    panelLeft: '<rect x="3" y="3" width="18" height="18" rx="2"></rect><line x1="9" y1="3" x2="9" y2="21"></line>',
    panelRight: '<rect x="3" y="3" width="18" height="18" rx="2"></rect><line x1="15" y1="3" x2="15" y2="21"></line>',
    sliders: '<line x1="4" y1="21" x2="4" y2="14"></line><line x1="4" y1="10" x2="4" y2="3"></line><line x1="12" y1="21" x2="12" y2="12"></line><line x1="12" y1="8" x2="12" y2="3"></line><line x1="20" y1="21" x2="20" y2="16"></line><line x1="20" y1="12" x2="20" y2="3"></line><line x1="1" y1="14" x2="7" y2="14"></line><line x1="9" y1="8" x2="15" y2="8"></line><line x1="17" y1="16" x2="23" y2="16"></line>',
    arrowLeft: '<polyline points="15 18 9 12 15 6"></polyline>',
    arrowRight: '<polyline points="9 18 15 12 9 6"></polyline>',
  };
  return `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true" stroke-linecap="round" stroke-linejoin="round">${paths[name] || ""}</svg>`;
}

function escapeHtml(str) {
  return String(str)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function formatSec(totalSec) {
  const s = Math.max(0, Math.floor(totalSec));
  const mins = Math.floor(s / 60);
  const secs = s % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function highlightText(text, term) {
  const safe = escapeHtml(text);
  if (!term) return safe;
  const escapedTerm = escapeHtml(term).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return safe.replace(new RegExp(`(${escapedTerm})`, "gi"), '<mark class="kw-hit">$1</mark>');
}

function syncUrlAndTheme() {
  document.documentElement.dataset.theme = state.theme;
  document.documentElement.dataset.accent = state.accent;
  const next = new URL(window.location.href);
  next.searchParams.set("variant", state.variant);
  next.searchParams.set("theme", state.theme);
  next.searchParams.set("accent", state.accent);
  window.history.replaceState({}, "", next);
}

function getWorkspaceCaptures() {
  return state.captures.filter((c) => c.workspaceId === state.workspaceId);
}

function getFilteredCaptures() {
  const q = state.searchQuery.trim().toLowerCase();
  return getWorkspaceCaptures().filter((c) => {
    if (state.activeFolderFilter) {
      if (c.folder !== state.activeFolderFilter) return false;
    } else if (state.activeBucket === "All") {
      // Gesamthistorie: includes all Captures in the Workspace
    } else if (state.activeBucket === "Unsorted") {
      if (c.area !== "Unsorted") return false;
      if (state.activeSubFilter !== "Alle" && c.unsortedGroup !== state.activeSubFilter) {
        return false;
      }
    } else {
      if (c.area !== state.activeBucket) return false;
      if (state.activeSubFilter !== "Alle" && c.subArea !== state.activeSubFilter) {
        return false;
      }
    }
    if (state.activeTagFilter && !c.tags.includes(state.activeTagFilter)) {
      return false;
    }
    if (q) {
      const inTitle = c.title.toLowerCase().includes(q);
      const inBlocks = c.blocks.some((b) => b.text.toLowerCase().includes(q));
      const inTags = c.tags.some((t) => t.toLowerCase().includes(q));
      const inPolish = c.polishOutputs.some((p) => p.summary.toLowerCase().includes(q));
      if (!inTitle && !inBlocks && !inTags && !inPolish) return false;
    }
    return true;
  });
}

function getActiveCapture() {
  const filtered = getFilteredCaptures();
  const exact = filtered.find((c) => c.id === state.selectedCaptureId);
  if (exact) return exact;
  if (filtered.length > 0) return filtered[0];
  return null;
}

function getSubFiltersForBucket(bucket) {
  if (bucket === "Unsorted") return ["Alle", "Heute", "Gestern"];
  const area = AREAS.find((a) => a.id === bucket);
  return area ? area.subAreas : ["Alle"];
}

function getActiveBlockId(capture) {
  if (!capture || capture.blocks.length === 0) return null;
  let active = capture.blocks[0].id;
  for (const b of capture.blocks) {
    if (state.currentTimeSec >= b.sec) active = b.id;
  }
  return active;
}

/* ==========================================================================
   Shared Partial Renderers
   ========================================================================== */

function renderThemeControls() {
  return `
    <div class="theme-controls" role="group" aria-label="Antigravity Farbthema und Akzent">
      <div class="field-inline">
        <label class="field-label" for="theme-select">Theme</label>
        <select id="theme-select" class="select-control" data-action="set-theme">
          ${THEMES.map(
            (t) =>
              `<option value="${t.key}" ${state.theme === t.key ? "selected" : ""}>${t.label}</option>`
          ).join("")}
        </select>
      </div>
      ${ACCENTS.map(
        (a) => `
          <button
            type="button"
            class="swatch-btn"
            data-action="set-accent"
            data-accent="${a.key}"
            aria-pressed="${state.accent === a.key}"
            aria-label="Signal-Akzent ${a.label}"
            title="Signal-Akzent: ${a.label}"
          >
            <span class="swatch-core" style="background:${a.hex}"></span>
          </button>
        `
      ).join("")}
    </div>
  `;
}

function renderTwoTierTopbar({ showCaptureStrip = false } = {}) {
  const wsCaptures = getWorkspaceCaptures();
  const unsortedCount = wsCaptures.filter((c) => c.area === "Unsorted").length;
  const subFilters = getSubFiltersForBucket(state.activeBucket);
  const currentAreaObj = AREAS.find((a) => a.id === state.activeBucket);
  const allTags = [...new Set(wsCaptures.flatMap((c) => c.tags))];

  return `
    <header>
      <div class="topbar-tier1">
        <div class="topbar-left">
          <span class="brand-mark">
            <span class="brand-dot"></span>
            <span>Voice Harness</span>
          </span>
          <div class="field-inline">
            <label class="field-label" for="ws-select">Workspace</label>
            <select id="ws-select" class="select-control" data-action="set-workspace">
              ${WORKSPACES.map(
                (w) =>
                  `<option value="${w.id}" ${
                    state.workspaceId === w.id ? "selected" : ""
                  }>${escapeHtml(w.name)}</option>`
              ).join("")}
            </select>
          </div>
        </div>

        <nav class="topbar-center" aria-label="Primäre Areas und Unsorted">
          ${AREAS.map((area) => {
            const count = wsCaptures.filter((c) => c.area === area.id).length;
            return `
              <button
                type="button"
                class="nav-tab"
                data-action="set-bucket"
                data-bucket="${area.id}"
                aria-pressed="${state.activeBucket === area.id}"
              >
                <span>${area.label}</span>
                <span class="badge-count">${count}</span>
              </button>
            `;
          }).join("")}
          <button
            type="button"
            class="nav-tab"
            data-action="set-bucket"
            data-bucket="Unsorted"
            aria-pressed="${state.activeBucket === "Unsorted"}"
          >
            <span>Unsorted</span>
            <span class="badge-count">${unsortedCount}</span>
          </button>
        </nav>

        <div class="topbar-right">
          <form class="field-inline" data-action="search-form" role="search">
            <label class="field-label" for="global-search">Suche</label>
            <input
              id="global-search"
              class="search-input"
              type="search"
              value="${escapeHtml(state.searchQuery)}"
              placeholder="Transcript, Tag, Polish…"
              data-action="search-input"
            />
          </form>
          <button type="button" class="btn btn-primary" data-action="simulate-capture">
            ${svgIcon("mic")}
            <span>Neue Capture</span>
          </button>
          ${renderThemeControls()}
        </div>
      </div>

      <div class="topbar-tier2" aria-label="Unterkategorien und Filter">
        <div class="subbar-group">
          <span class="field-label">${
            state.activeBucket === "Unsorted"
              ? "Eingang nach Datum:"
              : `${state.activeBucket}-Unterkategorien:`
          }</span>
          ${subFilters
            .map(
              (sf) => `
              <button
                type="button"
                class="sub-tab"
                data-action="set-subfilter"
                data-subfilter="${escapeHtml(sf)}"
                aria-pressed="${state.activeSubFilter === sf}"
              >
                ${escapeHtml(sf)}
              </button>
            `
            )
            .join("")}
          ${
            state.activeTagFilter
              ? `<button type="button" class="pill" aria-pressed="true" data-action="clear-tag-filter">
                   Tag-Filter: #${escapeHtml(state.activeTagFilter)} ×
                 </button>`
              : allTags.length > 0
                ? `<div class="field-inline">
                     <label class="field-label" for="tag-filter-select">Tag</label>
                     <select id="tag-filter-select" class="select-control" data-action="select-tag-filter">
                       <option value="">Alle Tags</option>
                       ${allTags
                         .map((t) => `<option value="${escapeHtml(t)}">#${escapeHtml(t)}</option>`)
                         .join("")}
                     </select>
                   </div>`
                : ""
          }
        </div>

        <div class="subbar-group">
          <span class="field-label">
            ${
              currentAreaObj
                ? `Standard: ${currentAreaObj.defaultKind} · ${currentAreaObj.retentionDefault}`
                : "Unsorted · Source Rules schlagen Ziel-Area automatisch vor"
            }
          </span>
          <button
            type="button"
            class="pill"
            data-action="toggle-source-rules"
            aria-pressed="${state.showSourceRules}"
          >
            Source Rules (${SOURCE_RULES.filter((r) => r.active).length})
          </button>
        </div>
      </div>

      ${
        state.showSourceRules
          ? `<div class="topbar-tier2" role="region" aria-label="Aktive Source Rules">
               <div class="subbar-group">
                 <span class="field-label">PipeWire App → Area Zuordnung:</span>
                 ${SOURCE_RULES.map(
                   (r) =>
                     `<span class="kind-badge">${escapeHtml(r.app)} → ${escapeHtml(r.target)} (${
                       r.active ? "aktiv" : "aus"
                     })</span>`
                 ).join("")}
               </div>
             </div>`
          : ""
      }

      ${
        showCaptureStrip
          ? `<div class="capture-strip-c" aria-label="Captures in dieser Ansicht">
               ${renderHorizontalCapturePills()}
             </div>`
          : ""
      }
    </header>
  `;
}

function renderHorizontalCapturePills() {
  const list = getFilteredCaptures();
  const active = getActiveCapture();
  if (list.length === 0) {
    return `<span class="field-label">Keine Captures für diesen Filter</span>`;
  }
  return list
    .map(
      (c) => `
        <button
          type="button"
          class="pill"
          data-action="select-capture"
          data-id="${c.id}"
          aria-pressed="${active && active.id === c.id}"
        >
          <span>${escapeHtml(c.title)}</span>
          <span class="mono">${formatSec(c.durationSec)}</span>
        </button>
      `
    )
    .join("");
}

function renderCaptureListItems() {
  const list = getFilteredCaptures();
  const active = getActiveCapture();
  if (list.length === 0) {
    return `
      <div class="empty-box">
        <p>Keine Captures in dieser Auswahl gefunden.</p>
        <button type="button" class="btn" data-action="reset-filters">Filter zurücksetzen</button>
      </div>
    `;
  }
  return `
    <ul class="capture-list">
      ${list
        .map(
          (c) => `
          <li>
            <button
              type="button"
              class="capture-item-btn"
              data-action="select-capture"
              data-id="${c.id}"
              aria-current="${active && active.id === c.id ? "true" : "false"}"
            >
              <span class="capture-item-title">${escapeHtml(c.title)}</span>
              <span class="capture-item-meta">
                <span class="kind-badge">${c.kind}</span>
                <span class="mono">${formatSec(c.durationSec)}</span>
                <span>${escapeHtml(c.recordedAt)}</span>
                ${c.folder ? `<span>Ordner: ${escapeHtml(c.folder)}</span>` : ""}
              </span>
            </button>
          </li>
        `
        )
        .join("")}
    </ul>
  `;
}

function renderCaptureHeader(capture) {
  const effectiveKind = state.kindPreviewOverride || capture.kind;
  return `
    <div class="capture-header">
      ${
        capture.area === "Unsorted" && capture.suggestedTarget
          ? `<div class="unsorted-banner">
               <span>
                 <strong>Unsorted (${escapeHtml(capture.unsortedGroup)}):</strong>
                 Source Rule <em>${escapeHtml(capture.suggestedTarget.rule)}</em> erkannt.
               </span>
               <button type="button" class="btn btn-primary" data-action="apply-suggested-area">
                 Nach ${escapeHtml(capture.suggestedTarget.area)} / ${escapeHtml(
                   capture.suggestedTarget.subArea
                 )} verschieben
               </button>
             </div>`
          : ""
      }
      <div class="capture-meta-row">
        <span class="kind-badge">${effectiveKind}</span>
        <span>${escapeHtml(capture.area)}${
          capture.subArea ? ` / ${escapeHtml(capture.subArea)}` : ""
        }</span>
        ${capture.folder ? `<span>Ordner: ${escapeHtml(capture.folder)}</span>` : ""}
        <span class="mono">${escapeHtml(capture.recordedAt)}</span>
      </div>
      <h1 class="capture-title">${escapeHtml(capture.title)}</h1>
      <div class="capture-meta-row">
        <span>Quelle: ${escapeHtml(capture.sourceLabel)}</span>
        <span class="mono">ASR: ${escapeHtml(capture.asrModel)}</span>
        <span>${escapeHtml(capture.retentionNote)}</span>
      </div>
    </div>
  `;
}

function renderKrispPlayer(capture) {
  const effectiveKind = state.kindPreviewOverride || capture.kind;
  const pct = capture.durationSec > 0 ? (state.currentTimeSec / capture.durationSec) * 100 : 0;
  const playedBars = Math.round((pct / 100) * capture.peaks.length);

  return `
    <section class="player-box" aria-label="Medien-Player und Waveform-Scrubber">
      ${
        capture.mediaType === "video"
          ? `<div class="video-stage">
               <div class="capture-meta-row">
                 <span class="kind-badge">${svgIcon("video")} Lokaler HTTP 206 Video-Stream (127.0.0.1)</span>
                 <span class="mono">1080p · SHM-Fallback aktiv</span>
               </div>
               <p class="mono">Aktueller Video-Frame bei ${formatSec(state.currentTimeSec)} / ${formatSec(
                 capture.durationSec
               )}</p>
             </div>`
          : ""
      }
      <div class="player-controls-row">
        <div class="subbar-group">
          <button
            type="button"
            class="btn btn-primary"
            data-action="toggle-play"
            aria-label="${state.isPlaying ? "Wiedergabe pausieren" : "Wiedergabe starten"}"
          >
            ${state.isPlaying ? svgIcon("pause") : svgIcon("play")}
            <span>${state.isPlaying ? "Pause" : "Abspielen"}</span>
          </button>
          <span class="mono">${formatSec(state.currentTimeSec)} / ${formatSec(
            capture.durationSec
          )}</span>
        </div>

        <div class="subbar-group">
          <button
            type="button"
            class="pill"
            data-action="toggle-kind-preview"
            aria-pressed="${Boolean(state.kindPreviewOverride)}"
            title="Vergleiche Capture-Meeting (Sprecher-Blöcke) gegen Capture-Single (fließende Prosa)"
          >
            Layout-Vergleich: ${
              effectiveKind === "Capture-Meeting"
                ? "Zu Capture-Single wechseln"
                : "Zu Capture-Meeting wechseln"
            }
          </button>
          <button
            type="button"
            class="pill"
            data-action="toggle-pin"
            aria-pressed="${capture.pinned}"
          >
            ${svgIcon("pin")}
            <span>${capture.pinned ? "Gepinnt" : "Pinnen"}</span>
          </button>
        </div>
      </div>

      <div
        class="waveform-track"
        data-action="scrub-waveform"
        role="slider"
        tabindex="0"
        aria-label="Audio-Waveform Zeitposition"
        aria-valuemin="0"
        aria-valuemax="${capture.durationSec}"
        aria-valuenow="${Math.floor(state.currentTimeSec)}"
      >
        ${capture.peaks
          .map(
            (peak, idx) => `
            <span
              class="wave-bar ${idx < playedBars ? "is-played" : ""}"
              style="height:${Math.max(16, peak)}%"
            ></span>
          `
          )
          .join("")}
      </div>

      ${
        effectiveKind === "Capture-Meeting" && capture.speakers.length > 0
          ? `<div class="talktime-wrap">
               <div class="talktime-bar" aria-label="Synchronisierte Sprecher-Spur">
                 ${capture.timelineSegments
                   .map((seg) => {
                     const spk =
                       capture.speakers.find((s) => s.id === seg.speakerId) || capture.speakers[0];
                     const targetSec = Math.round((seg.startPct / 100) * capture.durationSec);
                     return `
                       <button
                         type="button"
                         class="talktime-seg"
                         data-action="seek-sec"
                         data-sec="${targetSec}"
                         style="width:${seg.widthPct}%"
                         title="${escapeHtml(spk.name)} ab ${formatSec(targetSec)}"
                         aria-label="Springe zu ${escapeHtml(spk.name)} bei ${formatSec(targetSec)}"
                       ><span class="talktime-fill" style="background:var(${spk.colorVar})"></span></button>
                     `;
                   })
                   .join("")}
               </div>
               <div class="speaker-legend">
                 ${capture.speakers
                   .map(
                     (spk) => `
                     <button
                       type="button"
                       class="speaker-chip"
                       data-action="filter-speaker"
                       data-speaker="${spk.id}"
                       aria-pressed="${state.speakerFilterId === spk.id}"
                     >
                       <span class="spk-dot" style="background:var(${spk.colorVar})"></span>
                       <span>${escapeHtml(spk.name)}</span>
                       <span class="mono">${spk.sharePct} %</span>
                     </button>
                   `
                   )
                   .join("")}
                 ${
                   state.speakerFilterId
                     ? `<button type="button" class="pill" data-action="clear-speaker-filter">Alle Sprecher</button>`
                     : ""
                 }
               </div>
             </div>`
          : `<div class="capture-meta-row">
               <span class="mono">Capture-Single · Durchgehende Zeit-Prosa ohne Sprecher-Splitting</span>
             </div>`
      }
    </section>
  `;
}

function renderTranscriptSurface(capture) {
  const effectiveKind = state.kindPreviewOverride || capture.kind;
  const activeBlockId = getActiveBlockId(capture);
  const visibleBlocks = state.speakerFilterId
    ? capture.blocks.filter((b) => !b.speakerId || b.speakerId === state.speakerFilterId)
    : capture.blocks;

  if (effectiveKind === "Capture-Single") {
    return `
      <div class="transcript-single" aria-label="Editierbares Capture-Single Transcript">
        ${visibleBlocks
          .map(
            (b) => `
            <article class="single-paragraph ${activeBlockId === b.id ? "is-current" : ""}">
              <button
                type="button"
                class="ts-btn mono"
                data-action="seek-sec"
                data-sec="${b.sec}"
                aria-label="Springe zu ${formatSec(b.sec)}"
              >
                ${formatSec(b.sec)}
              </button>
              <div
                class="block-prose"
                contenteditable="true"
                spellcheck="false"
                role="textbox"
                aria-multiline="true"
                aria-label="Transcript-Absatz bei ${formatSec(b.sec)}"
                data-action="edit-block"
                data-block-id="${b.id}"
              >${highlightText(b.text, state.highlightedKeyword)}</div>
            </article>
          `
          )
          .join("")}
      </div>
    `;
  }

  return `
    <div class="transcript-sheet" aria-label="Editierbares Capture-Meeting Transcript">
      ${visibleBlocks
        .map((b) => {
          const spk = capture.speakers.find((s) => s.id === b.speakerId) || {
            name: "You (Mic)",
            colorVar: "--spk-1",
          };
          return `
            <article class="transcript-block ${activeBlockId === b.id ? "is-current" : ""}">
              <div class="block-header">
                <span class="speaker-label">
                  <span class="spk-dot" style="background:var(${spk.colorVar})"></span>
                  <span>${escapeHtml(spk.name)}</span>
                </span>
                <button
                  type="button"
                  class="ts-btn mono"
                  data-action="seek-sec"
                  data-sec="${b.sec}"
                  aria-label="Springe zu ${formatSec(b.sec)}"
                >
                  ${formatSec(b.sec)}
                </button>
              </div>
              <div
                class="block-prose"
                contenteditable="true"
                spellcheck="false"
                role="textbox"
                aria-multiline="true"
                aria-label="Redebeitrag von ${escapeHtml(spk.name)} bei ${formatSec(b.sec)}"
                data-action="edit-block"
                data-block-id="${b.id}"
              >${highlightText(b.text, state.highlightedKeyword)}</div>
            </article>
          `;
        })
        .join("")}
    </div>
  `;
}

function renderPolishOutputReader(capture) {
  const outputs = capture.polishOutputs;
  if (outputs.length === 0) {
    return `
      <div class="empty-box">
        <p>Für diese Capture existiert noch kein Polish Output. Das Original-Transcript bleibt unangetastet.</p>
        <button type="button" class="btn btn-primary" data-action="run-polish">
          ${svgIcon("spark")}
          <span>Jetzt Polish Profile ausführen</span>
        </button>
      </div>
    `;
  }
  const idx = Math.min(state.selectedPolishIndex, outputs.length - 1);
  const current = outputs[idx];

  return `
    <div class="polish-box" aria-label="Persistierter Polish Output">
      <div class="player-controls-row">
        <span class="kind-badge">${escapeHtml(current.profileName)}</span>
        <span class="mono" style="font-size:0.75rem; color:var(--ink-secondary)">
          ${escapeHtml(current.createdAt)} · ${escapeHtml(current.engine)}
        </span>
      </div>
      ${
        outputs.length > 1
          ? `<div class="chip-list" role="group" aria-label="Polish Output Historie">
               ${outputs
                 .map(
                   (o, i) => `
                   <button
                     type="button"
                     class="pill"
                     data-action="select-polish-version"
                     data-index="${i}"
                     aria-pressed="${i === idx}"
                   >
                     ${escapeHtml(o.createdAt)}
                   </button>
                 `
                 )
                 .join("")}
             </div>`
          : ""
      }
      <p style="font-size:0.9375rem; line-height:1.65">${escapeHtml(current.summary)}</p>
      <ul class="polish-bullets">
        ${current.bullets.map((item) => `<li>${escapeHtml(item)}</li>`).join("")}
      </ul>
    </div>
  `;
}

function renderRightRefinementRail(capture, { includeFullPolishBelow = false } = {}) {
  return `
    <div class="panel-section">
      <div class="section-heading">
        <span>Tags</span>
        <span class="mono">${capture.tags.length}</span>
      </div>
      <div class="chip-list">
        ${capture.tags
          .map(
            (t) => `
            <button
              type="button"
              class="tag-pill"
              data-action="toggle-tag-filter"
              data-tag="${escapeHtml(t)}"
              aria-pressed="${state.activeTagFilter === t}"
            >
              #${escapeHtml(t)}
            </button>
          `
          )
          .join("")}
      </div>
      <form class="field-inline" data-action="add-tag-form">
        <label class="field-label" for="new-tag-input">Neuer Tag</label>
        <input
          id="new-tag-input"
          class="tag-input"
          type="text"
          name="tag"
          placeholder="z. B. release-e1"
        />
        <button type="submit" class="btn">+</button>
      </form>
    </div>

    <div class="panel-section">
      <div class="section-heading">
        <span>Erkannte Schlagwörter</span>
        ${
          state.highlightedKeyword
            ? `<button type="button" class="pill" data-action="clear-keyword">Markierung lösen</button>`
            : ""
        }
      </div>
      <div class="chip-list">
        ${
          capture.keywords.length > 0
            ? capture.keywords
                .map(
                  (kw) => `
                  <button
                    type="button"
                    class="kw-pill"
                    data-action="highlight-keyword"
                    data-term="${escapeHtml(kw.term)}"
                    data-sec="${kw.firstSec}"
                    aria-pressed="${state.highlightedKeyword === kw.term}"
                  >
                    <span>${escapeHtml(kw.term)}</span>
                    <span class="mono">${formatSec(kw.firstSec)}</span>
                  </button>
                `
                )
                .join("")
            : `<span class="field-label">Noch keine Schlagwörter extrahiert</span>`
        }
      </div>
    </div>

    <div class="panel-section">
      <div class="section-heading">
        <span>Erkannte To-Dos (Refinement)</span>
        <span class="mono">${capture.todos.filter((t) => !t.done).length} offen</span>
      </div>
      ${
        capture.todos.length > 0
          ? `<ul class="todo-list">
               ${capture.todos
                 .map(
                   (td) => `
                   <li class="todo-row">
                     <input
                       id="chk-${td.id}"
                       class="todo-check"
                       type="checkbox"
                       ${td.done ? "checked" : ""}
                       data-action="toggle-todo"
                       data-todo-id="${td.id}"
                       aria-label="To-Do erledigt: ${escapeHtml(td.text)}"
                     />
                     <div class="todo-body">
                       <label for="chk-${td.id}" class="todo-text ${td.done ? "is-done" : ""}">
                         ${escapeHtml(td.text)}
                       </label>
                       <div class="capture-meta-row">
                         <span>${escapeHtml(td.owner)}</span>
                         <button
                           type="button"
                           class="ts-btn mono"
                           data-action="seek-sec"
                           data-sec="${td.sec}"
                         >
                           Quelle ${formatSec(td.sec)}
                         </button>
                       </div>
                     </div>
                   </li>
                 `
                 )
                 .join("")}
             </ul>`
          : `<p class="field-label">Keine To-Dos erkannt — Polish Profile starten</p>`
      }
    </div>

    <div class="panel-section">
      <div class="section-heading">
        <span>Polish Profile ausführen</span>
      </div>
      <div class="field-inline">
        <label class="field-label" for="profile-select">Profil</label>
        <select id="profile-select" class="select-control" data-action="select-profile" style="flex:1">
          ${POLISH_PROFILES.map(
            (p) =>
              `<option value="${p.id}" ${
                state.selectedProfileId === p.id ? "selected" : ""
              }>${escapeHtml(p.name)} (${escapeHtml(p.engine)})</option>`
          ).join("")}
        </select>
      </div>
      <button
        type="button"
        class="btn btn-primary"
        data-action="run-polish"
        ${state.isPolishing ? "disabled" : ""}
      >
        ${svgIcon("spark")}
        <span>${
          state.isPolishing
            ? "Erzeuge neuen Polish Output…"
            : "Neuen Polish Output erzeugen (verlustfrei)"
        }</span>
      </button>
    </div>

    ${
      includeFullPolishBelow
        ? `<div class="panel-section">
             <div class="section-heading">
               <span>Polish Output</span>
               <span class="mono">${capture.polishOutputs.length} Version(en)</span>
             </div>
             ${renderPolishOutputReader(capture)}
           </div>`
        : ""
    }
  `;
}

/* ==========================================================================
   Variant A: User's Vision (2-Tier Topbar + Left Timeline/Actions + Center Doc + Right Tags/To-Dos)
   ========================================================================== */
export function VariantA() {
  const capture = getActiveCapture();
  return `
    ${renderTwoTierTopbar({ showCaptureStrip: false })}
    <div class="layout-a">
      <aside class="rail-left" aria-label="Timeline, Aktionen und Capture-Wechsel">
        ${
          capture
            ? `<div class="panel-section">
                 <div class="section-heading">
                   <span>Timeline & Kapitel</span>
                   <span class="mono">${formatSec(capture.durationSec)}</span>
                 </div>
                 <ul class="timeline-list">
                   ${capture.chapters
                     .map((ch, idx) => {
                       const nextSec =
                         idx + 1 < capture.chapters.length
                           ? capture.chapters[idx + 1].sec
                           : Infinity;
                       const isActive =
                         state.currentTimeSec >= ch.sec && state.currentTimeSec < nextSec;
                       return `
                         <li>
                           <button
                             type="button"
                             class="timeline-btn ${isActive ? "is-active" : ""}"
                             data-action="seek-sec"
                             data-sec="${ch.sec}"
                           >
                             <span class="mono">${formatSec(ch.sec)}</span>
                             <span>${escapeHtml(ch.label)}</span>
                           </button>
                         </li>
                       `;
                     })
                     .join("")}
                 </ul>
               </div>

               <div class="panel-section">
                 <div class="section-heading">
                   <span>Capture-Aktionen</span>
                 </div>
                 <div class="field-inline">
                   <label class="field-label" for="move-area-a">Area</label>
                   <select id="move-area-a" class="select-control" data-action="move-capture-area" style="flex:1">
                     <option value="Unsorted" ${capture.area === "Unsorted" ? "selected" : ""}>Unsorted</option>
                     ${AREAS.map(
                       (a) =>
                         `<option value="${a.id}" ${
                           capture.area === a.id ? "selected" : ""
                         }>${a.label}</option>`
                     ).join("")}
                   </select>
                 </div>
               </div>`
            : ""
        }

        <div class="panel-section">
          <div class="section-heading">
            <span>Captures (${escapeHtml(state.activeBucket)})</span>
            <span class="mono">${getFilteredCaptures().length}</span>
          </div>
          ${renderCaptureListItems()}
        </div>
      </aside>

      <main class="center-sheet">
        <div class="center-inner">
          ${
            capture
              ? `
                ${renderCaptureHeader(capture)}
                ${renderKrispPlayer(capture)}

                <div class="doc-mode-bar">
                  <div class="subbar-group" role="tablist" aria-label="Dokument-Ansicht">
                    <button
                      type="button"
                      class="nav-tab"
                      data-action="set-doc-tab"
                      data-tab="transcript"
                      aria-pressed="${state.centerDocTab === "transcript"}"
                    >
                      Original-Transcript (editierbar)
                    </button>
                    <button
                      type="button"
                      class="nav-tab"
                      data-action="set-doc-tab"
                      data-tab="polish"
                      aria-pressed="${state.centerDocTab === "polish"}"
                    >
                      Polish Outputs (${capture.polishOutputs.length})
                    </button>
                  </div>
                  <span class="field-label">Klick auf Text korrigiert Wortlaut · Zeitanker bleiben stabil</span>
                </div>

                ${
                  state.centerDocTab === "transcript"
                    ? renderTranscriptSurface(capture)
                    : renderPolishOutputReader(capture)
                }
              `
              : `<div class="empty-box">
                   <p>Keine Capture in dieser Unterkategorie.</p>
                   <button type="button" class="btn" data-action="reset-filters">Alle anzeigen</button>
                 </div>`
          }
        </div>
      </main>

      <aside class="rail-right" aria-label="Tags, Schlagwörter und erkannte To-Dos">
        ${capture ? renderRightRefinementRail(capture, { includeFullPolishBelow: false }) : ""}
      </aside>
    </div>
  `;
}

/* ==========================================================================
   Variant B: Classic Sidebar + Master List + Split Capture Workbench
   ========================================================================== */
export function VariantB() {
  const wsCaptures = getWorkspaceCaptures();
  const unsortedCount = wsCaptures.filter((c) => c.area === "Unsorted").length;
  const capture = getActiveCapture();

  return `
    <div class="layout-b">
      <aside class="sidebar-b" aria-label="Sidebar-Navigation">
        <div class="brand-mark">
          <span class="brand-dot"></span>
          <span>Voice Harness</span>
        </div>

        <div class="field-inline">
          <label class="field-label" for="ws-select-b">Workspace</label>
          <select id="ws-select-b" class="select-control" data-action="set-workspace" style="flex:1">
            ${WORKSPACES.map(
              (w) =>
                `<option value="${w.id}" ${
                  state.workspaceId === w.id ? "selected" : ""
                }>${escapeHtml(w.name)}</option>`
            ).join("")}
          </select>
        </div>

        <button type="button" class="btn btn-primary" data-action="simulate-capture">
          ${svgIcon("mic")}
          <span>Neue Capture</span>
        </button>

        <div class="panel-section">
          <div class="section-heading"><span>Eingang</span></div>
          <button
            type="button"
            class="nav-tab"
            style="justify-content:space-between"
            data-action="set-bucket"
            data-bucket="Unsorted"
            aria-pressed="${state.activeBucket === "Unsorted"}"
          >
            <span>Unsorted</span>
            <span class="badge-count">${unsortedCount}</span>
          </button>
        </div>

        <div class="panel-section">
          <div class="section-heading"><span>Areas & Sub-Areas</span></div>
          ${AREAS.map((area) => {
            const count = wsCaptures.filter((c) => c.area === area.id).length;
            const isSelected = state.activeBucket === area.id;
            return `
              <div style="display:flex; flex-direction:column; gap:4px">
                <button
                  type="button"
                  class="nav-tab"
                  style="justify-content:space-between"
                  data-action="set-bucket"
                  data-bucket="${area.id}"
                  aria-pressed="${isSelected}"
                >
                  <span>${area.label}</span>
                  <span class="badge-count">${count}</span>
                </button>
                ${
                  isSelected
                    ? `<div class="chip-list" style="padding-left:8px">
                         ${area.subAreas
                           .map(
                             (sf) => `
                             <button
                               type="button"
                               class="sub-tab"
                               data-action="set-subfilter"
                               data-subfilter="${escapeHtml(sf)}"
                               aria-pressed="${state.activeSubFilter === sf}"
                             >
                               ${escapeHtml(sf)}
                             </button>
                           `
                           )
                           .join("")}
                       </div>`
                    : ""
                }
              </div>
            `;
          }).join("")}
        </div>

        <div class="panel-section" style="margin-top:auto">
          <div class="section-heading"><span>Darstellung</span></div>
          ${renderThemeControls()}
        </div>
      </aside>

      <section class="master-list-b" aria-label="Capture-Liste">
        <form class="field-inline" data-action="search-form" role="search">
          <label class="field-label" for="search-b">Suche</label>
          <input
            id="search-b"
            class="search-input"
            style="flex:1"
            type="search"
            value="${escapeHtml(state.searchQuery)}"
            placeholder="Archiv durchsuchen…"
            data-action="search-input"
          />
        </form>
        <div class="section-heading">
          <span>${escapeHtml(state.activeBucket)} · ${escapeHtml(state.activeSubFilter)}</span>
          <span class="mono">${getFilteredCaptures().length}</span>
        </div>
        ${renderCaptureListItems()}
      </section>

      <main class="detail-b">
        ${
          capture
            ? `
              ${renderCaptureHeader(capture)}
              ${renderKrispPlayer(capture)}
              <div class="detail-b-columns">
                <section class="panel-section">
                  <div class="section-heading">
                    <span>Editierbares Transcript (Quelle)</span>
                  </div>
                  ${renderTranscriptSurface(capture)}
                </section>
                <aside class="panel-section">
                  ${renderRightRefinementRail(capture, { includeFullPolishBelow: true })}
                </aside>
              </div>
            `
            : `<div class="empty-box">
                 <p>Derzeit ist in dieser Ansicht kein Eintrag vorhanden.</p>
                 <button type="button" class="btn" data-action="reset-filters">Filter zurücksetzen</button>
               </div>`
        }
      </main>
    </div>
  `;
}

/* ==========================================================================
   Variant C: Critique Synthesis (2-Tier Topbar + Full-Width Waveform Deck + 2-Column Split Sheet)
   ========================================================================== */
export function VariantC() {
  const capture = getActiveCapture();
  return `
    ${renderTwoTierTopbar({ showCaptureStrip: true })}
    ${
      capture
        ? `
          <section class="deck-c" aria-label="Volle-Breite Studio-Timeline-Deck">
            ${renderKrispPlayer(capture)}
            <div class="subbar-group">
              <span class="field-label">Kapitel-Sprungmarken:</span>
              ${capture.chapters
                .map(
                  (ch) => `
                  <button
                    type="button"
                    class="pill"
                    data-action="seek-sec"
                    data-sec="${ch.sec}"
                  >
                    <span class="mono">${formatSec(ch.sec)}</span>
                    <span>${escapeHtml(ch.label)}</span>
                  </button>
                `
                )
                .join("")}
            </div>
          </section>

          <main class="layout-c">
            <section class="panel-section">
              ${renderCaptureHeader(capture)}
              <div class="section-heading">
                <span>Original-Transcript (65ch Lesebreite · direkt editierbar)</span>
              </div>
              ${renderTranscriptSurface(capture)}
            </section>

            <aside class="panel-section" aria-label="Refinement-Board mit Tags, To-Dos und Polish Output">
              ${renderRightRefinementRail(capture, { includeFullPolishBelow: true })}
            </aside>
          </main>
        `
        : `<main class="layout-c">
             <div class="empty-box">
               <p>Keine Captures für diesen Filter.</p>
               <button type="button" class="btn" data-action="reset-filters">Filter zurücksetzen</button>
             </div>
           </main>`
    }
  `;
}

/* ==========================================================================
   Variant D (B1 Safe UX Standard): Collapsible Finder Tree + Separated Pinned/History List
   + Centered 65ch Sheet + Collapsible Right Inspector
   ========================================================================== */
function renderHistoryItemCard(c, activeId) {
  return `
    <li>
      <button
        type="button"
        class="capture-item-btn"
        data-action="select-capture"
        data-id="${c.id}"
        aria-current="${activeId === c.id ? "true" : "false"}"
      >
        <span class="capture-item-title">${escapeHtml(c.title)}</span>
        <span class="capture-item-meta">
          <span class="kind-badge">${c.kind === "Capture-Meeting" ? "Meeting" : "Single"}</span>
          <span class="mono">${formatSec(c.durationSec)}</span>
          <span>${escapeHtml(c.area)}${c.subArea ? ` / ${escapeHtml(c.subArea)}` : ""}</span>
        </span>
        <span class="capture-item-meta">
          <span>${escapeHtml(c.recordedAt)}</span>
          ${c.folder ? `<span>· ${escapeHtml(c.folder)}</span>` : ""}
        </span>
      </button>
    </li>
  `;
}

function renderSeparatedPinnedAndHistoryList() {
  const list = getFilteredCaptures();
  const active = getActiveCapture();
  const activeId = active ? active.id : null;

  if (list.length === 0) {
    return `
      <div class="empty-box">
        <p>Keine Captures in dieser Auswahl gefunden.</p>
        <button type="button" class="btn" data-action="reset-filters">Filter zurücksetzen</button>
      </div>
    `;
  }

  const pinnedItems = list.filter((c) => c.pinned);
  const streamItems = list.filter((c) => !c.pinned);
  const dateOrder = ["Heute", "Gestern", "Diese Woche"];
  const grouped = dateOrder
    .map((group) => ({
      group,
      items: streamItems.filter((c) => (c.dateGroup || "Diese Woche") === group),
    }))
    .filter((g) => g.items.length > 0);

  return `
    ${
      pinnedItems.length > 0
        ? `<div class="history-group">
             <div class="history-divider-label">
               <span>Gepinnt</span>
               <span class="mono">${pinnedItems.length}</span>
             </div>
             <ul class="capture-list">
               ${pinnedItems.map((c) => renderHistoryItemCard(c, activeId)).join("")}
             </ul>
           </div>`
        : ""
    }

    <div class="history-group">
      <div class="history-divider-label">
        <span>Chronologische Historie</span>
        <span class="mono">${streamItems.length}</span>
      </div>
      ${
        grouped.length > 0
          ? grouped
              .map(
                (g) => `
                <div style="display:flex; flex-direction:column; gap:8px">
                  <span class="field-label" style="padding:0 4px">${escapeHtml(g.group)}</span>
                  <ul class="capture-list">
                    ${g.items.map((c) => renderHistoryItemCard(c, activeId)).join("")}
                  </ul>
                </div>
              `
              )
              .join("")
          : `<span class="field-label" style="padding:0 4px">Alle Einträge dieser Ansicht sind oben gepinnt</span>`
      }
    </div>
  `;
}

export function VariantD() {
  const wsCaptures = getWorkspaceCaptures();
  const unsortedCount = wsCaptures.filter((c) => c.area === "Unsorted").length;
  const folders = [...new Set(wsCaptures.map((c) => c.folder).filter(Boolean))];
  const allTags = [...new Set(wsCaptures.flatMap((c) => c.tags))];
  const capture = getActiveCapture();

  const layoutClasses = [
    "layout-d",
    state.treeCollapsed ? "is-tree-collapsed" : "",
    state.inspectorCollapsed ? "is-inspector-collapsed" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const currentScopeLabel = state.activeFolderFilter
    ? `Ordner: ${state.activeFolderFilter}`
    : state.activeBucket === "All"
      ? "Gesamthistorie"
      : `${state.activeBucket}${
          state.activeSubFilter !== "Alle" ? ` / ${state.activeSubFilter}` : ""
        }`;

  return `
    <div class="${layoutClasses}">
      ${
        !state.treeCollapsed
          ? `<aside class="tree-d" aria-label="Archiv-Strukturbaum">
               <div class="brand-mark">
                 <span class="brand-dot"></span>
                 <span>Voice Harness</span>
               </div>

               <div class="field-inline">
                 <label class="field-label" for="ws-select-d">Space</label>
                 <select id="ws-select-d" class="select-control" data-action="set-workspace" style="flex:1">
                   ${WORKSPACES.map(
                     (w) =>
                       `<option value="${w.id}" ${
                         state.workspaceId === w.id ? "selected" : ""
                       }>${escapeHtml(w.name)}</option>`
                   ).join("")}
                 </select>
               </div>

               <button type="button" class="btn btn-primary" data-action="simulate-capture">
                 ${svgIcon("mic")}
                 <span>Neue Capture</span>
               </button>

               <div class="panel-section">
                 <div class="section-heading"><span>Überblick</span></div>
                 <ul class="tree-list">
                   <li>
                     <button
                       type="button"
                       class="tree-item-btn"
                       data-action="set-bucket"
                       data-bucket="All"
                       aria-pressed="${state.activeBucket === "All" && !state.activeFolderFilter}"
                     >
                       <span>Gesamthistorie</span>
                       <span class="badge-count">${wsCaptures.length}</span>
                     </button>
                   </li>
                   <li>
                     <button
                       type="button"
                       class="tree-item-btn"
                       data-action="set-bucket"
                       data-bucket="Unsorted"
                       aria-pressed="${
                         state.activeBucket === "Unsorted" && !state.activeFolderFilter
                       }"
                     >
                       <span>Unsorted</span>
                       <span class="badge-count">${unsortedCount}</span>
                     </button>
                   </li>
                 </ul>
               </div>

               <div class="panel-section">
                 <div class="section-heading"><span>Areas</span></div>
                 <ul class="tree-list">
                   ${AREAS.map((area) => {
                     const count = wsCaptures.filter((c) => c.area === area.id).length;
                     const isSelected =
                       state.activeBucket === area.id && !state.activeFolderFilter;
                     return `
                       <li>
                         <button
                           type="button"
                           class="tree-item-btn"
                           data-action="set-bucket"
                           data-bucket="${area.id}"
                           aria-pressed="${isSelected}"
                         >
                           <span>${area.label}</span>
                           <span class="badge-count">${count}</span>
                         </button>
                         ${
                           isSelected
                             ? `<div class="chip-list" style="padding:4px 0 4px 8px">
                                  ${area.subAreas
                                    .map(
                                      (sf) => `
                                      <button
                                        type="button"
                                        class="sub-tab"
                                        data-action="set-subfilter"
                                        data-subfilter="${escapeHtml(sf)}"
                                        aria-pressed="${state.activeSubFilter === sf}"
                                      >
                                        ${escapeHtml(sf)}
                                      </button>
                                    `
                                    )
                                    .join("")}
                                </div>`
                             : ""
                         }
                       </li>
                     `;
                   }).join("")}
                 </ul>
               </div>

               <div class="panel-section">
                 <div class="section-heading">
                   <span>Ordner (separiert)</span>
                   <span class="mono">${folders.length}</span>
                 </div>
                 <ul class="tree-list">
                   ${folders
                     .map((f) => {
                       const count = wsCaptures.filter((c) => c.folder === f).length;
                       return `
                         <li>
                           <button
                             type="button"
                             class="tree-item-btn"
                             data-action="set-folder-filter"
                             data-folder="${escapeHtml(f)}"
                             aria-pressed="${state.activeFolderFilter === f}"
                           >
                             <span>${escapeHtml(f)}</span>
                             <span class="badge-count">${count}</span>
                           </button>
                         </li>
                       `;
                     })
                     .join("")}
                 </ul>
               </div>

               ${
                 allTags.length > 0
                   ? `<div class="panel-section">
                        <div class="section-heading"><span>Tags</span></div>
                        <div class="chip-list">
                          ${allTags
                            .map(
                              (t) => `
                              <button
                                type="button"
                                class="tag-pill"
                                data-action="toggle-tag-filter"
                                data-tag="${escapeHtml(t)}"
                                aria-pressed="${state.activeTagFilter === t}"
                              >
                                #${escapeHtml(t)}
                              </button>
                            `
                            )
                            .join("")}
                        </div>
                      </div>`
                   : ""
               }

               <div class="panel-section" style="margin-top:auto">
                 <div class="section-heading"><span>Theme &amp; Akzent</span></div>
                 ${renderThemeControls()}
               </div>
             </aside>`
          : ""
      }

      <section class="history-d" aria-label="Gepinnte Einträge und Historie">
        <form class="field-inline" data-action="search-form" role="search">
          <label class="field-label" for="search-d">Suche</label>
          <input
            id="search-d"
            class="search-input"
            style="flex:1"
            type="search"
            value="${escapeHtml(state.searchQuery)}"
            placeholder="Historie durchsuchen…"
            data-action="search-input"
          />
        </form>

        <div class="section-heading">
          <span>${escapeHtml(currentScopeLabel)}</span>
          <span class="mono">${getFilteredCaptures().length}</span>
        </div>

        ${renderSeparatedPinnedAndHistoryList()}
      </section>

      <main class="center-d">
        <div class="center-d-inner">
          <div class="player-controls-row">
            <button
              type="button"
              class="pill"
              data-action="toggle-tree"
              aria-pressed="${!state.treeCollapsed}"
            >
              ${svgIcon("panelLeft")}
              <span>${state.treeCollapsed ? "Strukturbaum einblenden" : "Strukturbaum ausblenden"}</span>
            </button>
            <button
              type="button"
              class="pill"
              data-action="toggle-inspector"
              aria-pressed="${!state.inspectorCollapsed}"
            >
              ${svgIcon("panelRight")}
              <span>${state.inspectorCollapsed ? "Inspector einblenden" : "Inspector ausblenden"}</span>
            </button>
          </div>

          ${
            capture
              ? `
                ${renderCaptureHeader(capture)}
                ${renderKrispPlayer(capture)}

                <div class="doc-mode-bar">
                  <div class="subbar-group" role="tablist" aria-label="Dokument-Ansicht">
                    <button
                      type="button"
                      class="nav-tab"
                      data-action="set-doc-tab"
                      data-tab="transcript"
                      aria-pressed="${state.centerDocTab === "transcript"}"
                    >
                      Transcript (Original)
                    </button>
                    <button
                      type="button"
                      class="nav-tab"
                      data-action="set-doc-tab"
                      data-tab="polish"
                      aria-pressed="${state.centerDocTab === "polish"}"
                    >
                      Polish Outputs (${capture.polishOutputs.length})
                    </button>
                  </div>
                  <span class="field-label">Direkt im Text korrigierbar · Zeitanker bleiben stabil</span>
                </div>

                ${
                  state.centerDocTab === "transcript"
                    ? renderTranscriptSurface(capture)
                    : renderPolishOutputReader(capture)
                }
              `
              : `<div class="empty-box">
                   <p>Derzeit ist in dieser Ansicht kein Eintrag vorhanden.</p>
                   <button type="button" class="btn" data-action="reset-filters">Filter zurücksetzen</button>
                 </div>`
          }
        </div>
      </main>

      ${
        !state.inspectorCollapsed && capture
          ? `<aside class="inspector-d" aria-label="Kontext-Inspector für Tags, Schlagwörter und To-Dos">
               <div class="panel-section">
                 <div class="section-heading"><span>Ablage &amp; Area</span></div>
                 <div class="field-inline">
                   <label class="field-label" for="move-area-d">Area</label>
                   <select id="move-area-d" class="select-control" data-action="move-capture-area" style="flex:1">
                     <option value="Unsorted" ${capture.area === "Unsorted" ? "selected" : ""}>Unsorted</option>
                     ${AREAS.map(
                       (a) =>
                         `<option value="${a.id}" ${
                           capture.area === a.id ? "selected" : ""
                         }>${a.label}</option>`
                     ).join("")}
                   </select>
                 </div>
               </div>
               ${renderRightRefinementRail(capture, { includeFullPolishBelow: false })}
             </aside>`
          : ""
      }
    </div>
  `;
}

/* ==========================================================================
   Variant E: Calm 25 · 50 · 25 ("Dumbified" — Navigation · Work/Read/Process · Meetings & To-Dos)
   ========================================================================== */
function renderQuietHistoryRow(c, activeId) {
  return `
    <li>
      <button
        type="button"
        class="quiet-row-btn"
        data-action="select-capture"
        data-id="${c.id}"
        aria-current="${activeId === c.id ? "true" : "false"}"
      >
        <span class="quiet-row-title">${escapeHtml(c.title)}</span>
        <span class="mono" style="font-size:0.75rem; color:var(--ink-muted)">${formatSec(
          c.durationSec
        )}</span>
      </button>
    </li>
  `;
}

export function VariantE() {
  const wsCaptures = getWorkspaceCaptures();
  const list = getFilteredCaptures();
  const capture = getActiveCapture();
  const activeId = capture ? capture.id : null;
  const unsortedCount = wsCaptures.filter((c) => c.area === "Unsorted").length;
  const folders = [...new Set(wsCaptures.map((c) => c.folder).filter(Boolean))];

  const pinnedItems = list.filter((c) => c.pinned);
  const streamItems = list.filter((c) => !c.pinned);
  const dateOrder = ["Heute", "Gestern", "Diese Woche"];
  const grouped = dateOrder
    .map((group) => ({
      group,
      items: streamItems.filter((c) => (c.dateGroup || "Diese Woche") === group),
    }))
    .filter((g) => g.items.length > 0);

  const currentAreaObj = AREAS.find((a) => a.id === state.activeBucket);
  const effectiveKind = capture ? state.kindPreviewOverride || capture.kind : "Capture-Single";
  const pct =
    capture && capture.durationSec > 0 ? (state.currentTimeSec / capture.durationSec) * 100 : 0;
  const playedBars = capture ? Math.round((pct / 100) * capture.peaks.length) : 0;

  const currentTodos = capture ? capture.todos : [];
  const otherTodos = wsCaptures
    .filter((c) => !capture || c.id !== capture.id)
    .flatMap((c) =>
      c.todos
        .filter((td) => !td.done)
        .map((td) => ({ ...td, captureId: c.id, captureTitle: c.title }))
    );

  const selectedPolishOutput =
    capture && state.activeLensId !== "transcript"
      ? capture.polishOutputs.find((p) => p.id === state.activeLensId) || capture.polishOutputs[0]
      : null;

  return `
    <div class="layout-e">
      <aside class="pane-e-left" aria-label="Navigation and History">
        <div class="quiet-header-row">
          <div class="field-inline">
            ${renderCompanionSeal()}
            <label class="field-label" for="ws-select-e" style="position:absolute; width:1px; height:1px; overflow:hidden; clip:rect(0,0,0,0)">Workspace</label>
            <select id="ws-select-e" class="quiet-select" data-action="set-workspace">
              ${WORKSPACES.map(
                (w) =>
                  `<option value="${w.id}" ${
                    state.workspaceId === w.id ? "selected" : ""
                  }>${escapeHtml(w.name)}</option>`
              ).join("")}
            </select>
          </div>
          <div class="field-inline">
            <button
              type="button"
              class="icon-btn"
              data-action="toggle-theme-popover"
              aria-pressed="${state.showThemePopover}"
              aria-label="Theme, Glass Opacity, and Custom CSS"
              title="Appearance &amp; Custom CSS"
            >
              ${svgIcon("sliders")}
            </button>
            <button type="button" class="btn btn-primary" data-action="simulate-capture">
              ${svgIcon("mic")}
              <span>Record</span>
            </button>
          </div>
        </div>

        ${
          state.showThemePopover
            ? `<div class="theme-popover">
                 ${renderThemeControls()}
                 <div class="field-inline">
                   <label class="field-label" for="opacity-range">Tile opacity</label>
                   <input
                     id="opacity-range"
                     type="range"
                     min="0.35"
                     max="1"
                     step="0.05"
                     value="${state.tileOpacity}"
                     data-action="set-tile-opacity"
                     style="flex:1"
                   />
                   <span class="mono" style="font-size:0.75rem">${Math.round(
                     state.tileOpacity * 100
                   )}%</span>
                 </div>
                 <div style="display:flex; flex-direction:column; gap:4px">
                   <label class="field-label" for="custom-css-box">Custom CSS (~/.config/voice-harness/theme.css)</label>
                   <textarea
                     id="custom-css-box"
                     class="css-editor-area"
                     data-action="edit-custom-css"
                     spellcheck="false"
                   >${escapeHtml(state.customCss)}</textarea>
                 </div>
               </div>`
            : ""
        }

        <form data-action="search-form" role="search">
          <label class="field-label" for="search-e" style="position:absolute; width:1px; height:1px; overflow:hidden; clip:rect(0,0,0,0)">Search archive</label>
          <input
            id="search-e"
            class="quiet-search"
            type="search"
            value="${escapeHtml(state.searchQuery)}"
            placeholder="Search…"
            data-action="search-input"
          />
        </form>

        <nav class="quiet-nav-strip" aria-label="Primary Areas">
          <button
            type="button"
            class="quiet-tab"
            data-action="set-bucket"
            data-bucket="All"
            aria-pressed="${state.activeBucket === "All" && !state.activeFolderFilter}"
          >
            All
          </button>
          <button
            type="button"
            class="quiet-tab"
            data-action="set-bucket"
            data-bucket="Unsorted"
            aria-pressed="${state.activeBucket === "Unsorted" && !state.activeFolderFilter}"
          >
            Unsorted${unsortedCount > 0 ? ` (${unsortedCount})` : ""}
          </button>
          ${AREAS.map(
            (a) => `
            <button
              type="button"
              class="quiet-tab"
              data-action="set-bucket"
              data-bucket="${a.id}"
              aria-pressed="${state.activeBucket === a.id && !state.activeFolderFilter}"
            >
              ${a.label}
            </button>
          `
          ).join("")}
        </nav>

        ${
          currentAreaObj
            ? `<div class="quiet-nav-strip" aria-label="Sub-areas">
                 ${currentAreaObj.subAreas
                   .map(
                     (sf) => `
                     <button
                       type="button"
                       class="quiet-tab"
                       data-action="set-subfilter"
                       data-subfilter="${escapeHtml(sf)}"
                       aria-pressed="${state.activeSubFilter === sf}"
                     >
                       ${escapeHtml(sf === "Alle" ? "All" : sf)}
                     </button>
                   `
                   )
                   .join("")}
               </div>`
            : ""
        }

        ${
          pinnedItems.length > 0
            ? `<div class="quiet-group">
                 <span class="quiet-group-label">Pinned</span>
                 <ul class="quiet-list">
                   ${pinnedItems.map((c) => renderQuietHistoryRow(c, activeId)).join("")}
                 </ul>
               </div>`
            : ""
        }

        ${
          folders.length > 0 && state.activeBucket === "All" && !state.searchQuery
            ? `<div class="quiet-group">
                 <span class="quiet-group-label">Folders</span>
                 <ul class="quiet-list">
                   ${folders
                     .map((f) => {
                       const folderItems = wsCaptures.filter((c) => c.folder === f);
                       const isOpen = state.expandedFolder === f;
                       return `
                         <li>
                           <button
                             type="button"
                             class="quiet-row-btn"
                             data-action="toggle-expand-folder"
                             data-folder="${escapeHtml(f)}"
                             aria-expanded="${isOpen}"
                           >
                             <span class="quiet-row-title">${isOpen ? "▾" : "▸"} ${escapeHtml(
                               f
                             )}</span>
                             <span class="mono" style="font-size:0.75rem; color:var(--ink-muted)">${
                               folderItems.length
                             }</span>
                           </button>
                           ${
                             isOpen
                               ? `<ul class="quiet-list" style="padding-left:12px">
                                    ${folderItems
                                      .map((c) => renderQuietHistoryRow(c, activeId))
                                      .join("")}
                                  </ul>`
                               : ""
                           }
                         </li>
                       `;
                     })
                     .join("")}
                 </ul>
               </div>`
            : ""
        }

        <div class="quiet-group">
          <span class="quiet-group-label">History</span>
          ${
            grouped.length > 0
              ? grouped
                  .map(
                    (g) => `
                    <div style="display:flex; flex-direction:column; gap:4px; margin-bottom:8px">
                      <span class="field-label" style="padding:0 8px">${escapeHtml(
                        g.group === "Heute"
                          ? "Today"
                          : g.group === "Gestern"
                            ? "Yesterday"
                            : "This Week"
                      )}</span>
                      <ul class="quiet-list">
                        ${g.items.map((c) => renderQuietHistoryRow(c, activeId)).join("")}
                      </ul>
                    </div>
                  `
                  )
                  .join("")
              : list.length === 0
                ? `<span class="field-label" style="padding:0 8px">No captures found</span>`
                : ""
          }
        </div>
      </aside>

      <main class="pane-e-center" aria-label="Reading and Processing">
        <div class="pane-e-doc">
          ${
            capture
              ? `
                ${
                  capture.area === "Unsorted" && capture.suggestedTarget
                    ? `<div class="unsorted-banner">
                         <span>Suggested Area: <strong>${escapeHtml(
                           capture.suggestedTarget.area
                         )} / ${escapeHtml(capture.suggestedTarget.subArea)}</strong></span>
                         <button type="button" class="btn" data-action="apply-suggested-area">
                           Move
                         </button>
                       </div>`
                    : ""
                }

                <div style="display:flex; flex-direction:column; gap:8px">
                  <div class="capture-meta-row">
                    <span>${escapeHtml(capture.area)}${
                      capture.subArea ? ` / ${escapeHtml(capture.subArea)}` : ""
                    }</span>
                    <span>·</span>
                    <span>${escapeHtml(capture.recordedAt)}</span>
                    ${capture.tags
                      .map((t) => `<span style="color:var(--ink-muted)">#${escapeHtml(t)}</span>`)
                      .join("")}
                  </div>
                  <h1 class="capture-title">${escapeHtml(capture.title)}</h1>
                </div>

                <section class="quiet-player" aria-label="Audio Playback">
                  <div class="quiet-header-row">
                    <div class="field-inline">
                      <button
                        type="button"
                        class="btn btn-primary"
                        data-action="toggle-play"
                        aria-label="${state.isPlaying ? "Pause" : "Play"}"
                      >
                        ${state.isPlaying ? svgIcon("pause") : svgIcon("play")}
                        <span>${state.isPlaying ? "Pause" : "Play"}</span>
                      </button>
                      <span class="mono" style="font-size:0.8125rem; color:var(--ink-secondary)">
                        ${formatSec(state.currentTimeSec)} / ${formatSec(capture.durationSec)}
                      </span>
                    </div>

                    <button
                      type="button"
                      class="quiet-tab"
                      data-action="toggle-pin"
                      aria-pressed="${capture.pinned}"
                    >
                      ${svgIcon("pin")}
                      <span>${capture.pinned ? "Pinned" : "Pin"}</span>
                    </button>
                  </div>

                  <div
                    class="waveform-track"
                    data-action="scrub-waveform"
                    role="slider"
                    tabindex="0"
                    aria-label="Audio waveform timeline"
                    aria-valuemin="0"
                    aria-valuemax="${capture.durationSec}"
                    aria-valuenow="${Math.floor(state.currentTimeSec)}"
                  >
                    ${capture.peaks
                      .map(
                        (peak, idx) => `
                        <span
                          class="wave-bar ${idx < playedBars ? "is-played" : ""}"
                          style="height:${Math.max(16, peak)}%"
                        ></span>
                      `
                      )
                      .join("")}
                  </div>

                  ${
                    effectiveKind === "Capture-Meeting" && capture.speakers.length > 0
                      ? `<div class="talktime-wrap">
                           <div class="talktime-bar" aria-label="Synchronized speaker track">
                             ${capture.timelineSegments
                               .map((seg) => {
                                 const spk =
                                   capture.speakers.find((s) => s.id === seg.speakerId) ||
                                   capture.speakers[0];
                                 const targetSec = Math.round(
                                   (seg.startPct / 100) * capture.durationSec
                                 );
                                 return `
                                   <button
                                     type="button"
                                     class="talktime-seg"
                                     data-action="seek-sec"
                                     data-sec="${targetSec}"
                                     style="width:${seg.widthPct}%"
                                     title="${escapeHtml(spk.name)} at ${formatSec(targetSec)}"
                                     aria-label="Jump to ${escapeHtml(spk.name)} at ${formatSec(
                                       targetSec
                                     )}"
                                   ><span class="talktime-fill" style="background:var(${
                                     spk.colorVar
                                   })"></span></button>
                                 `;
                               })
                               .join("")}
                           </div>
                           <div class="capture-meta-row" style="font-size:0.75rem">
                             ${capture.speakers
                               .map(
                                 (spk) => `
                                 <button
                                   type="button"
                                   class="quiet-tab"
                                   data-action="filter-speaker"
                                   data-speaker="${spk.id}"
                                   aria-pressed="${state.speakerFilterId === spk.id}"
                                 >
                                   <span class="spk-dot" style="background:var(${
                                     spk.colorVar
                                   })"></span>
                                   <span>${escapeHtml(spk.name)}</span>
                                   <span class="mono">${spk.sharePct}%</span>
                                 </button>
                               `
                               )
                               .join("")}
                           </div>
                         </div>`
                      : ""
                  }
                </section>

                <div class="quiet-lens-bar" role="tablist" aria-label="Transcript and Polish Outputs">
                  <button
                    type="button"
                    class="lens-tab"
                    data-action="set-lens"
                    data-lens="transcript"
                    aria-pressed="${state.activeLensId === "transcript"}"
                  >
                    Transcript
                  </button>
                  ${capture.polishOutputs
                    .map(
                      (po) => `
                      <button
                        type="button"
                        class="lens-tab"
                        data-action="set-lens"
                        data-lens="${po.id}"
                        aria-pressed="${state.activeLensId === po.id}"
                      >
                        ${escapeHtml(po.profileName)}
                      </button>
                    `
                    )
                    .join("")}
                  <button
                    type="button"
                    class="lens-tab"
                    data-action="toggle-polish-picker"
                    aria-pressed="${state.showPolishPicker}"
                  >
                    ${state.isPolishing ? "Polishing…" : "+ Polish"}
                  </button>
                </div>

                ${
                  state.showPolishPicker
                    ? `<div class="chip-list" role="group" aria-label="Select Polish Profile">
                         ${POLISH_PROFILES.map(
                           (p) => `
                           <button
                             type="button"
                             class="pill"
                             data-action="run-polish-profile"
                             data-profile-id="${p.id}"
                           >
                             ${svgIcon("spark")}
                             <span>${escapeHtml(p.name)}</span>
                           </button>
                         `
                         ).join("")}
                       </div>`
                    : ""
                }

                ${
                  selectedPolishOutput
                    ? `<article style="display:flex; flex-direction:column; gap:16px; max-width:65ch">
                         <p class="field-label">${escapeHtml(
                           selectedPolishOutput.createdAt
                         )} · ${escapeHtml(selectedPolishOutput.engine)}</p>
                         <p style="font-size:0.9375rem; line-height:1.7">${escapeHtml(
                           selectedPolishOutput.summary
                         )}</p>
                         <ul class="polish-bullets">
                           ${selectedPolishOutput.bullets
                             .map((item) => `<li>${escapeHtml(item)}</li>`)
                             .join("")}
                         </ul>
                       </article>`
                    : renderTranscriptSurface(capture)
                }
              `
              : `<div class="empty-box">
                   <p>Select a Capture from the archive on the left.</p>
                 </div>`
          }
        </div>
      </main>

      <aside class="pane-e-right" aria-label="Upcoming Meetings and Workspace Tasks">
        <section class="quiet-group">
          <span class="quiet-group-label">Upcoming &amp; Active</span>
          ${UPCOMING_MEETINGS.map(
            (m) => `
            <div class="quiet-meeting-row ${m.isLive ? "is-live" : ""}">
              <div style="display:flex; flex-direction:column; gap:4px; min-width:0">
                <span style="font-size:0.8125rem; font-weight:500; color:var(--ink-primary)">
                  ${escapeHtml(m.title)}
                </span>
                <span class="field-label">
                  ${m.isLive ? "● Live now · PipeWire stream detected" : `${escapeHtml(m.time)} · Local schedule`}
                </span>
              </div>
              ${
                m.isLive
                  ? `<button type="button" class="btn" data-action="simulate-capture">Capture</button>`
                  : ""
              }
            </div>
          `
          ).join("")}
        </section>

        <section class="quiet-group">
          <span class="quiet-group-label">Tasks · This Capture</span>
          ${
            currentTodos.length > 0
              ? `<div style="display:flex; flex-direction:column; gap:4px">
                   ${currentTodos
                     .map(
                       (td) => `
                       <div class="quiet-todo-item">
                         <input
                           id="e-chk-${td.id}"
                           class="todo-check"
                           type="checkbox"
                           ${td.done ? "checked" : ""}
                           data-action="toggle-todo"
                           data-todo-id="${td.id}"
                           aria-label="Complete task: ${escapeHtml(td.text)}"
                         />
                         <div class="todo-body">
                           <label for="e-chk-${td.id}" class="todo-text ${
                             td.done ? "is-done" : ""
                           }">
                             ${escapeHtml(td.text)}
                           </label>
                           <button
                             type="button"
                             class="quiet-link-btn mono"
                             data-action="seek-sec"
                             data-sec="${td.sec}"
                           >
                             Jump to ${formatSec(td.sec)}
                           </button>
                         </div>
                       </div>
                     `
                     )
                     .join("")}
                 </div>`
              : `<span class="field-label" style="padding:0 8px">No open tasks</span>`
          }
        </section>

        ${
          otherTodos.length > 0
            ? `<section class="quiet-group">
                 <span class="quiet-group-label">Open Across Workspace</span>
                 <div style="display:flex; flex-direction:column; gap:4px">
                   ${otherTodos
                     .map(
                       (td) => `
                       <div class="quiet-todo-item">
                         <input
                           id="e-other-${td.id}"
                           class="todo-check"
                           type="checkbox"
                           data-action="toggle-any-todo"
                           data-capture-id="${td.captureId}"
                           data-todo-id="${td.id}"
                           aria-label="Complete task: ${escapeHtml(td.text)}"
                         />
                         <div class="todo-body">
                           <label for="e-other-${td.id}" class="todo-text">
                             ${escapeHtml(td.text)}
                           </label>
                           <button
                             type="button"
                             class="quiet-link-btn"
                             data-action="jump-capture-sec"
                             data-id="${td.captureId}"
                             data-sec="${td.sec}"
                           >
                             ${escapeHtml(td.captureTitle)} · <span class="mono">${formatSec(
                               td.sec
                             )}</span>
                           </button>
                         </div>
                       </div>
                     `
                     )
                     .join("")}
                 </div>
               </section>`
            : ""
        }
      </aside>
    </div>
  `;
}

/* ==========================================================================
   Floating Prototype Variant Switcher (prototype/UI.md)
   ========================================================================== */
function renderPrototypeSwitcher() {
  const currentObj = VARIANTS.find((v) => v.key === state.variant) || VARIANTS[0];
  const capture = getActiveCapture();
  const effectiveKind = capture ? state.kindPreviewOverride || capture.kind : "—";

  return `
    <div class="proto-dock">
      <aside class="proto-switcher" aria-label="Prototyp-Varianten-Umschalter">
      <button
        type="button"
        class="icon-btn"
        data-action="prev-variant"
        aria-label="Vorherige Variante (Pfeil links)"
      >
        ${svgIcon("arrowLeft")}
      </button>
      <span class="proto-label">
        Variante ${currentObj.key}: ${escapeHtml(currentObj.name)}
      </span>
      <button
        type="button"
        class="icon-btn"
        data-action="next-variant"
        aria-label="Nächste Variante (Pfeil rechts)"
      >
        ${svgIcon("arrowRight")}
      </button>
      <div class="subbar-group" role="group" aria-label="Direktwahl Variante">
        ${VARIANTS.map(
          (v) => `
          <button
            type="button"
            class="pill"
            data-action="set-variant"
            data-variant="${v.key}"
            aria-pressed="${state.variant === v.key}"
          >
            ${v.key}
          </button>
        `
        ).join("")}
      </div>
      <span class="proto-state-note mono">
        ${escapeHtml(state.activeBucket)} · ${effectiveKind} · ${escapeHtml(state.theme)}/${escapeHtml(
          state.accent
        )}
      </span>
      </aside>
    </div>
  `;
}

function renderStatusBarE() {
  const capture = getActiveCapture();
  const asr = capture ? capture.asrModel : "cohere-transcribe-2.0 · Q8_0 (CPU)";
  return `
    <footer class="status-bar-e" aria-label="Engine Telemetry and Shortcuts">
      <div class="status-cluster mono">
        <span>Model: ${escapeHtml(asr)}</span>
        <span>·</span>
        <span>CPU 38x RTF · 612 MiB</span>
        <span>·</span>
        <span>Polish: ${state.sessionTokens.toLocaleString("en-US")} tok</span>
      </div>
      <div class="status-cluster mono">
        <span>Memory: 14 vocab terms · 3 repos</span>
        <span>·</span>
        <span>Ctrl+K Search · Space Play · Ctrl+Shift+R Record</span>
      </div>
    </footer>
  `;
}

function render() {
  syncUrlAndTheme();
  const customStyleEl = document.getElementById("user-custom-css");
  if (customStyleEl) customStyleEl.textContent = state.customCss;

  const root = document.getElementById("app");
  let viewHtml = "";
  if (state.variant === "E") viewHtml = VariantE();
  else if (state.variant === "D") viewHtml = VariantD();
  else if (state.variant === "A") viewHtml = VariantA();
  else if (state.variant === "B") viewHtml = VariantB();
  else viewHtml = VariantC();

  const statusHtml = state.variant === "E" ? renderStatusBarE() : "";
  root.innerHTML = `<div class="app-scroll-stage">${viewHtml}</div>${statusHtml}${renderPrototypeSwitcher()}`;
}

/* ==========================================================================
   Interactions & In-Memory Mutations
   ========================================================================== */
function cycleVariant(delta) {
  const idx = VARIANTS.findIndex((v) => v.key === state.variant);
  const nextIdx = (idx + delta + VARIANTS.length) % VARIANTS.length;
  state.variant = VARIANTS[nextIdx].key;
  if (!["D", "E"].includes(state.variant) && state.activeBucket === "All") {
    state.activeBucket = "Meetings";
    state.activeFolderFilter = null;
  } else if (["D", "E"].includes(state.variant) && !state.activeFolderFilter) {
    state.activeBucket = "All";
  }
  render();
}

function togglePlayback() {
  const capture = getActiveCapture();
  if (!capture) return;
  state.isPlaying = !state.isPlaying;
  if (state.isPlaying) {
    clearInterval(playTimer);
    playTimer = setInterval(() => {
      const active = getActiveCapture();
      if (!active) return;
      if (state.currentTimeSec >= active.durationSec) {
        state.currentTimeSec = 0;
        state.isPlaying = false;
        clearInterval(playTimer);
      } else {
        state.currentTimeSec += 4;
      }
      render();
    }, 350);
  } else {
    clearInterval(playTimer);
  }
  render();
}

function runPolishSimulation() {
  const capture = getActiveCapture();
  if (!capture || state.isPolishing) return;
  const profile =
    POLISH_PROFILES.find((p) => p.id === state.selectedProfileId) || POLISH_PROFILES[0];
  state.isPolishing = true;
  render();

  setTimeout(() => {
    const versionNum = capture.polishOutputs.length + 1;
    const firstBlock = capture.blocks[0] ? capture.blocks[0].text.slice(0, 120) : capture.title;
    const newId = `po-gen-${Date.now()}`;
    capture.polishOutputs.unshift({
      id: newId,
      profileId: profile.id,
      profileName: profile.name,
      createdAt: `Gerade eben · v${versionNum}`,
      engine: profile.engine,
      summary: `Nicht-destruktiver Lauf (${profile.name}) auf Basis des aktuellen Transcripts („${firstBlock}…“). Das historische Transcript blieb unverändert.`,
      bullets: [
        `Quell-Blöcke ausgewertet: ${capture.blocks.length} Zeitabschnitte (${capture.kind}).`,
        "Neue Version in der Polish-Historie abgelegt; ältere Ausgaben bleiben vergleichbar.",
      ],
    });
    if (capture.todos.length === 0) {
      capture.todos.push({
        id: `td-gen-${Date.now()}`,
        done: false,
        text: `Folgepunkt aus „${profile.name}“ prüfen`,
        owner: "Dion",
        sec: capture.blocks[0] ? capture.blocks[0].sec : 0,
      });
    }
    state.selectedPolishIndex = 0;
    state.activeLensId = newId;
    state.sessionTokens += 640;
    state.showPolishPicker = false;
    state.isPolishing = false;
    if (state.variant === "A") state.centerDocTab = "polish";
    render();
  }, 320);
}

document.addEventListener("click", (e) => {
  const wave = e.target.closest('[data-action="scrub-waveform"]');
  if (wave) {
    const capture = getActiveCapture();
    if (capture) {
      const rect = wave.getBoundingClientRect();
      const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
      state.currentTimeSec = Math.round(ratio * capture.durationSec);
      render();
    }
    return;
  }

  const btn = e.target.closest("[data-action]");
  if (!btn) return;
  const action = btn.dataset.action;

  if (action === "prev-variant") cycleVariant(-1);
  else if (action === "next-variant") cycleVariant(1);
  else if (action === "set-variant") {
    state.variant = btn.dataset.variant;
    if (!["D", "E"].includes(state.variant) && state.activeBucket === "All") {
      state.activeBucket = "Meetings";
      state.activeFolderFilter = null;
    } else if (["D", "E"].includes(state.variant) && !state.activeFolderFilter) {
      state.activeBucket = "All";
    }
    render();
  } else if (action === "toggle-theme-popover") {
    state.showThemePopover = !state.showThemePopover;
    render();
  } else if (action === "toggle-expand-folder") {
    const f = btn.dataset.folder;
    state.expandedFolder = state.expandedFolder === f ? null : f;
    render();
  } else if (action === "set-lens") {
    state.activeLensId = btn.dataset.lens;
    state.showPolishPicker = false;
    render();
  } else if (action === "toggle-polish-picker") {
    state.showPolishPicker = !state.showPolishPicker;
    render();
  } else if (action === "run-polish-profile") {
    state.selectedProfileId = btn.dataset.profileId;
    runPolishSimulation();
  } else if (action === "jump-capture-sec") {
    state.selectedCaptureId = btn.dataset.id;
    state.currentTimeSec = Number(btn.dataset.sec || 0);
    state.activeLensId = "transcript";
    state.speakerFilterId = null;
    render();
  } else if (action === "set-accent") {
    state.accent = btn.dataset.accent;
    render();
  } else if (action === "set-bucket") {
    state.activeBucket = btn.dataset.bucket;
    state.activeSubFilter = "Alle";
    state.activeFolderFilter = null;
    state.kindPreviewOverride = null;
    const first = getFilteredCaptures()[0];
    if (first) {
      state.selectedCaptureId = first.id;
      state.currentTimeSec = first.blocks[0]?.sec ?? 0;
    }
    render();
  } else if (action === "set-folder-filter") {
    const f = btn.dataset.folder;
    state.activeFolderFilter = state.activeFolderFilter === f ? null : f;
    const first = getFilteredCaptures()[0];
    if (first) state.selectedCaptureId = first.id;
    render();
  } else if (action === "toggle-tree") {
    state.treeCollapsed = !state.treeCollapsed;
    render();
  } else if (action === "toggle-inspector") {
    state.inspectorCollapsed = !state.inspectorCollapsed;
    render();
  } else if (action === "set-subfilter") {
    state.activeSubFilter = btn.dataset.subfilter;
    const first = getFilteredCaptures()[0];
    if (first) state.selectedCaptureId = first.id;
    render();
  } else if (action === "select-capture") {
    state.selectedCaptureId = btn.dataset.id;
    state.speakerFilterId = null;
    state.highlightedKeyword = null;
    state.kindPreviewOverride = null;
    state.selectedPolishIndex = 0;
    state.activeLensId = "transcript";
    state.showPolishPicker = false;
    const cap = getActiveCapture();
    state.currentTimeSec = cap?.blocks[0]?.sec ?? 0;
    render();
  } else if (action === "toggle-play") {
    togglePlayback();
  } else if (action === "seek-sec") {
    state.currentTimeSec = Number(btn.dataset.sec || 0);
    render();
  } else if (action === "filter-speaker") {
    const id = btn.dataset.speaker;
    state.speakerFilterId = state.speakerFilterId === id ? null : id;
    render();
  } else if (action === "clear-speaker-filter") {
    state.speakerFilterId = null;
    render();
  } else if (action === "highlight-keyword") {
    const term = btn.dataset.term;
    state.highlightedKeyword = state.highlightedKeyword === term ? null : term;
    if (state.highlightedKeyword && btn.dataset.sec) {
      state.currentTimeSec = Number(btn.dataset.sec);
      state.centerDocTab = "transcript";
    }
    render();
  } else if (action === "clear-keyword") {
    state.highlightedKeyword = null;
    render();
  } else if (action === "toggle-tag-filter") {
    const tag = btn.dataset.tag;
    state.activeTagFilter = state.activeTagFilter === tag ? null : tag;
    render();
  } else if (action === "clear-tag-filter") {
    state.activeTagFilter = null;
    render();
  } else if (action === "set-doc-tab") {
    state.centerDocTab = btn.dataset.tab;
    render();
  } else if (action === "run-polish") {
    runPolishSimulation();
  } else if (action === "select-polish-version") {
    state.selectedPolishIndex = Number(btn.dataset.index || 0);
    render();
  } else if (action === "toggle-pin") {
    const cap = getActiveCapture();
    if (cap) {
      cap.pinned = !cap.pinned;
      cap.retentionNote = cap.pinned
        ? "Gepinnt · Originaldatei vor Retention geschützt"
        : "Ungepinnt · Area-Retention aktiv";
      render();
    }
  } else if (action === "toggle-kind-preview") {
    const cap = getActiveCapture();
    if (!cap) return;
    if (state.kindPreviewOverride) {
      state.kindPreviewOverride = null;
    } else {
      state.kindPreviewOverride =
        cap.kind === "Capture-Meeting" ? "Capture-Single" : "Capture-Meeting";
    }
    state.centerDocTab = "transcript";
    render();
  } else if (action === "apply-suggested-area") {
    const cap = getActiveCapture();
    if (cap && cap.suggestedTarget) {
      cap.area = cap.suggestedTarget.area;
      cap.subArea = cap.suggestedTarget.subArea;
      cap.unsortedGroup = null;
      state.activeBucket = cap.area;
      state.activeSubFilter = cap.subArea;
      render();
    }
  } else if (action === "toggle-source-rules") {
    state.showSourceRules = !state.showSourceRules;
    render();
  } else if (action === "reset-filters") {
    state.activeBucket = state.variant === "D" ? "All" : "Meetings";
    state.activeSubFilter = "Alle";
    state.activeFolderFilter = null;
    state.activeTagFilter = null;
    state.searchQuery = "";
    render();
  } else if (action === "simulate-capture") {
    const newId = `cap-live-${Date.now()}`;
    state.captures.unshift({
      id: newId,
      workspaceId: state.workspaceId,
      title: "Neue Schnellaufnahme: PipeWire Mikrofon-Check",
      area: "Unsorted",
      subArea: null,
      unsortedGroup: "Heute",
      dateGroup: "Heute",
      suggestedTarget: { area: "Journal", subArea: "Architektur-Log", rule: "Einzelmikrofon → Journal" },
      folder: null,
      kind: "Capture-Single",
      mediaType: "audio",
      sourceLabel: "Standard-Mikrofon · 48 kHz (.opus)",
      recordedAt: "Gerade eben",
      durationSec: 42,
      pinned: false,
      retentionNote: "Unsorted · Greift nach Zuweisung in Area",
      asrModel: "cohere-transcribe-2.0-nano · Q8_0 (CPU)",
      diarizationModel: "Keine Diarisierung (Capture-Single)",
      tags: ["neu"],
      keywords: [{ term: "Mikrofon-Check", count: 1, firstSec: 0 }],
      speakers: [],
      chapters: [{ sec: 0, label: "Start der Aufnahme" }],
      timelineSegments: [],
      peaks: [20, 46, 68, 72, 54, 38, 61, 75, 59, 42, 30, 50, 65, 48, 28],
      blocks: [
        {
          id: `blk-${Date.now()}`,
          sec: 0,
          speakerId: null,
          text: "Frisch aufgenommene Capture landet zunächst datiert in Unsorted und schlägt über die passende Source Rule direkt die Ziel-Area vor.",
        },
      ],
      todos: [],
      polishOutputs: [],
    });
    state.activeBucket = "Unsorted";
    state.activeSubFilter = "Heute";
    state.selectedCaptureId = newId;
    state.currentTimeSec = 0;
    render();
  }
});

document.addEventListener("change", (e) => {
  const el = e.target;
  const action = el.dataset.action;
  if (action === "set-theme") {
    state.theme = el.value;
    render();
  } else if (action === "set-workspace") {
    state.workspaceId = el.value;
    state.activeBucket = el.value === "ws-studio" ? "Journal" : "Meetings";
    state.activeSubFilter = "Alle";
    state.activeTagFilter = null;
    const first = getFilteredCaptures()[0];
    if (first) state.selectedCaptureId = first.id;
    render();
  } else if (action === "select-tag-filter") {
    state.activeTagFilter = el.value || null;
    render();
  } else if (action === "toggle-todo") {
    const cap = getActiveCapture();
    const td = cap?.todos.find((t) => t.id === el.dataset.todoId);
    if (td) {
      td.done = el.checked;
      render();
    }
  } else if (action === "toggle-any-todo") {
    const cap = state.captures.find((c) => c.id === el.dataset.captureId);
    const td = cap?.todos.find((t) => t.id === el.dataset.todoId);
    if (td) {
      td.done = el.checked;
      render();
    }
  } else if (action === "select-profile") {
    state.selectedProfileId = el.value;
  } else if (action === "move-capture-area") {
    const cap = getActiveCapture();
    if (cap) {
      cap.area = el.value;
      cap.subArea = el.value === "Unsorted" ? null : AREAS.find((a) => a.id === el.value)?.subAreas[1] || null;
      cap.unsortedGroup = el.value === "Unsorted" ? "Heute" : null;
      state.activeBucket = cap.area;
      state.activeSubFilter = "Alle";
      render();
    }
  }
});

document.addEventListener("input", (e) => {
  const el = e.target;
  if (el.dataset.action === "search-input") {
    state.searchQuery = el.value;
    render();
    const nextInput = document.getElementById(el.id);
    if (nextInput) {
      nextInput.focus();
      nextInput.setSelectionRange(state.searchQuery.length, state.searchQuery.length);
    }
  } else if (el.dataset.action === "set-tile-opacity") {
    state.tileOpacity = Number(el.value);
    state.customCss = `:root {\n  --tile-opacity: ${state.tileOpacity};\n  --glass-blur: 16px;\n}`;
    render();
  } else if (el.dataset.action === "edit-custom-css") {
    state.customCss = el.value;
    const customStyleEl = document.getElementById("user-custom-css");
    if (customStyleEl) customStyleEl.textContent = state.customCss;
  }
});

document.addEventListener(
  "blur",
  (e) => {
    const el = e.target;
    if (el.dataset?.action === "edit-block") {
      const cap = getActiveCapture();
      const blk = cap?.blocks.find((b) => b.id === el.dataset.blockId);
      if (blk) {
        blk.text = el.innerText.trim();
      }
    }
  },
  true
);

document.addEventListener("submit", (e) => {
  e.preventDefault();
  const form = e.target;
  if (form.dataset.action === "add-tag-form") {
    const input = form.elements.namedItem("tag");
    const raw = (input?.value || "").trim().replace(/^#+/, "").toLowerCase();
    const cap = getActiveCapture();
    if (raw && cap && !cap.tags.includes(raw)) {
      cap.tags.push(raw);
      render();
    }
  }
});

document.addEventListener("keydown", (e) => {
  const t = e.target;
  if (
    t &&
    (t.tagName === "INPUT" ||
      t.tagName === "TEXTAREA" ||
      t.tagName === "SELECT" ||
      t.isContentEditable)
  ) {
    return;
  }
  if (e.key === "ArrowLeft") {
    e.preventDefault();
    cycleVariant(-1);
  } else if (e.key === "ArrowRight") {
    e.preventDefault();
    cycleVariant(1);
  }
});

render();
