import React, { useCallback, useEffect, useState } from "react";
import type {
  CompanionActionPayload,
  CompanionStatePayload,
} from "../lib/companion";
import { vhIpc } from "../lib/ipc";
import { CompanionPill } from "./CompanionPill";
import { LiveScratchpad } from "./LiveScratchpad";

const FALLBACK_STATE: CompanionStatePayload = {
  theme: "carbon",
  accent: "copper",
  tileOpacity: 0.78,
  glassBlurPx: 22,
  customCss: "",
  recordingState: "idle",
  captureKind: null,
  isTranscribing: false,
  elapsedMs: 0,
  micLevel: 0,
  appLevel: 0,
  micSilentSecs: 0,
  appSilentSecs: 0,
  virtualOutputActive: false,
  callProposal: null,
  notesContextLabel: "Active capture",
  meetingNotesMd: "",
  privateNoteMd: "",
  privateNoteRevealed: false,
  markers: [],
  lastSavedLabel: "Saved locally",
};

function applyCompanionTheme(
  state: CompanionStatePayload,
  view: "companion-pill" | "live-scratchpad"
): void {
  const root = document.documentElement;
  root.dataset.theme = state.theme;
  root.dataset.accent = state.accent;
  root.style.setProperty("--tile-opacity", String(state.tileOpacity));
  root.style.setProperty("--glass-blur", `${state.glassBlurPx}px`);
  root.classList.add("vh-companion-window-body");
  document.body.classList.add("vh-companion-window-body");
  root.classList.toggle(
    "vh-companion-view-companion-pill",
    view === "companion-pill"
  );
  document.body.classList.toggle(
    "vh-companion-view-companion-pill",
    view === "companion-pill"
  );
  root.classList.toggle(
    "vh-companion-view-live-scratchpad",
    view === "live-scratchpad"
  );
  document.body.classList.toggle(
    "vh-companion-view-live-scratchpad",
    view === "live-scratchpad"
  );

  const styleId = "vh-user-theme-css";
  let styleEl = document.getElementById(styleId) as HTMLStyleElement | null;
  if (!styleEl) {
    styleEl = document.createElement("style");
    styleEl.id = styleId;
    document.head.appendChild(styleEl);
  }
  styleEl.textContent = state.customCss || "";
}

export function CompanionWindowHost({
  view,
}: {
  view: "companion-pill" | "live-scratchpad";
}): React.ReactElement {
  const [state, setState] = useState<CompanionStatePayload>(FALLBACK_STATE);

  useEffect(() => {
    applyCompanionTheme(FALLBACK_STATE, view);
    let active = true;
    let unsub: (() => void) | null = null;

    void vhIpc
      .getCompanionState()
      .then((cached) => {
        if (!active || !cached) return;
        setState(cached);
        applyCompanionTheme(cached, view);
      })
      .catch(() => {});

    void vhIpc
      .subscribeCompanionState((next) => {
        if (!active) return;
        setState(next);
        applyCompanionTheme(next, view);
      })
      .then((fn) => {
        if (active) {
          unsub = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});

    return () => {
      active = false;
      if (unsub) unsub();
    };
  }, [view]);

  const handleAction = useCallback((action: CompanionActionPayload) => {
    if (action.type === "update_meeting_notes") {
      setState((prev) => ({ ...prev, meetingNotesMd: action.contentMd }));
    } else if (action.type === "update_private_note") {
      setState((prev) => ({ ...prev, privateNoteMd: action.contentMd }));
    } else if (action.type === "toggle_private_reveal") {
      setState((prev) => ({
        ...prev,
        privateNoteRevealed: !prev.privateNoteRevealed,
      }));
    }
    void vhIpc.dispatchCompanionAction(action).catch(() => {});
  }, []);

  if (view === "companion-pill") {
    return <CompanionPill state={state} onAction={handleAction} standalone />;
  }
  return <LiveScratchpad state={state} onAction={handleAction} standalone />;
}
