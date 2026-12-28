import type { AccentKey, CaptureKind, ThemeKey } from "../types";

export interface LiveSessionMarker {
  id: string;
  elapsedMs: number;
  formattedTime: string;
  label: string;
  createdAt: string;
}

export interface CompanionCallProposal {
  title: string;
  appName: string;
  mode: "notify_only" | "auto_record";
  countdownSecs: number;
}

export interface CompanionStatePayload {
  theme: ThemeKey;
  accent: AccentKey;
  tileOpacity: number;
  glassBlurPx: number;
  customCss: string;
  recordingState: "idle" | "recording" | "paused";
  captureKind: CaptureKind | null;
  isTranscribing: boolean;
  elapsedMs: number;
  micLevel: number;
  appLevel: number;
  micSilentSecs: number;
  appSilentSecs: number;
  virtualOutputActive: boolean;
  callProposal: CompanionCallProposal | null;
  notesContextLabel: string;
  meetingNotesMd: string;
  privateNoteMd: string;
  privateNoteRevealed: boolean;
  markers: LiveSessionMarker[];
  lastSavedLabel: string;
}

export type CompanionActionPayload =
  | { type: "toggle_pause" }
  | { type: "stop_recording" }
  | { type: "flag_moment"; label?: string }
  | { type: "open_scratchpad" }
  | { type: "hide_scratchpad" }
  | { type: "hide_pill" }
  | { type: "show_main" }
  | { type: "update_meeting_notes"; contentMd: string }
  | { type: "update_private_note"; contentMd: string }
  | { type: "toggle_private_reveal" }
  | { type: "remove_marker"; markerId: string }
  | { type: "start_call_now" }
  | { type: "cancel_call_proposal" };

export interface ParsedChecklistItem {
  lineIndex: number;
  checked: boolean;
  text: string;
}

const CHECKLIST_RE = /^(\s*-\s*\[)([ xX])(\]\s*)(.*)$/;

export function formatMarkerTimestamp(elapsedMs: number): string {
  const safeMs = Number.isFinite(elapsedMs) ? Math.max(0, elapsedMs) : 0;
  const totalSecs = Math.floor(safeMs / 1000);
  const hours = Math.floor(totalSecs / 3600);
  const mins = Math.floor((totalSecs % 3600) / 60);
  const secs = totalSecs % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  if (hours > 0) {
    return `${hours}:${pad(mins)}:${pad(secs)}`;
  }
  return `${pad(mins)}:${pad(secs)}`;
}

export function parseChecklistItems(md: string): ParsedChecklistItem[] {
  const lines = md.split(/\r?\n/);
  const items: ParsedChecklistItem[] = [];
  for (let i = 0; i < lines.length; i += 1) {
    const match = CHECKLIST_RE.exec(lines[i]);
    if (match) {
      items.push({
        lineIndex: i,
        checked: match[2].toLowerCase() === "x",
        text: match[4],
      });
    }
  }
  return items;
}

export function toggleChecklistLine(md: string, lineIndex: number): string {
  const lines = md.split(/\r?\n/);
  if (lineIndex < 0 || lineIndex >= lines.length) {
    return md;
  }
  const match = CHECKLIST_RE.exec(lines[lineIndex]);
  if (!match) {
    return md;
  }
  const nextMark = match[2].toLowerCase() === "x" ? " " : "x";
  lines[lineIndex] = `${match[1]}${nextMark}${match[3]}${match[4]}`;
  return lines.join("\n");
}

export function appendChecklistItem(md: string, label?: string): string {
  const itemText = `- [ ] ${label ?? ""}`;
  const trimmed = md.replace(/\s+$/g, "");
  if (!trimmed) {
    return itemText;
  }
  return `${trimmed}\n${itemText}`;
}

export function formatMarkerMarkdownLine(marker: LiveSessionMarker): string {
  const label = marker.label.trim() || "Flagged moment";
  return `- [${marker.formattedTime}] ${label}`;
}

export function appendTimestampMarkerToNotes(
  md: string,
  marker: LiveSessionMarker
): string {
  const line = formatMarkerMarkdownLine(marker);
  const trimmed = md.replace(/\s+$/g, "");
  if (!trimmed) {
    return line;
  }
  return `${trimmed}\n${line}`;
}

export function mergeLiveNotesAndMarkersForCapture(
  existingNotesMd: string,
  liveNotesMd: string,
  markers: LiveSessionMarker[]
): string {
  const baseExisting = existingNotesMd.trim();
  const baseLive = liveNotesMd.trim();

  let combined = "";
  if (baseExisting && baseLive) {
    combined = baseLive.includes(baseExisting)
      ? baseLive
      : `${baseExisting}\n\n${baseLive}`;
  } else {
    combined = baseLive || baseExisting;
  }

  for (const marker of markers) {
    const token = `[${marker.formattedTime}]`;
    if (!combined.includes(token)) {
      combined = appendTimestampMarkerToNotes(combined, marker);
    }
  }
  return combined.trim();
}
