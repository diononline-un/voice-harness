import React from "react";

export type IconName =
  | "play"
  | "pause"
  | "stop"
  | "mic"
  | "pin"
  | "sliders"
  | "spark"
  | "plus"
  | "import"
  | "export"
  | "clock"
  | "sort"
  | "copy"
  | "check"
  | "x";

export function Icon({ name }: { name: IconName }): React.ReactElement {
  return (
    <svg
      className="icon"
      viewBox="0 0 24 24"
      aria-hidden="true"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {name === "play" && <polygon points="6 4 20 12 6 20 6 4" />}
      {name === "pause" && (
        <>
          <rect x="6" y="4" width="4" height="16" />
          <rect x="14" y="4" width="4" height="16" />
        </>
      )}
      {name === "stop" && <rect x="6" y="6" width="12" height="12" rx="2" />}
      {name === "mic" && (
        <>
          <rect x="9" y="2" width="6" height="11" rx="3" />
          <path d="M5 10a7 7 0 0 0 14 0" />
          <line x1="12" y1="17" x2="12" y2="22" />
        </>
      )}
      {name === "pin" && (
        <>
          <path d="M12 17v5" />
          <path d="M8 3h8l-1 6 3 3v2H6v-2l3-3-1-6z" />
        </>
      )}
      {name === "sliders" && (
        <>
          <line x1="4" y1="21" x2="4" y2="14" />
          <line x1="4" y1="10" x2="4" y2="3" />
          <line x1="12" y1="21" x2="12" y2="12" />
          <line x1="12" y1="8" x2="12" y2="3" />
          <line x1="20" y1="21" x2="20" y2="16" />
          <line x1="20" y1="12" x2="20" y2="3" />
          <line x1="1" y1="14" x2="7" y2="14" />
          <line x1="9" y1="8" x2="15" y2="8" />
          <line x1="17" y1="16" x2="23" y2="16" />
        </>
      )}
      {name === "spark" && (
        <path d="M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2L12 3z" />
      )}
      {name === "plus" && (
        <>
          <line x1="12" y1="5" x2="12" y2="19" />
          <line x1="5" y1="12" x2="19" y2="12" />
        </>
      )}
      {name === "import" && (
        <>
          <path d="M12 3v12" />
          <path d="M8 11l4 4 4-4" />
          <path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
        </>
      )}
      {name === "export" && (
        <>
          <path d="M12 15V3" />
          <path d="M8 7l4-4 4 4" />
          <path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
        </>
      )}
      {name === "clock" && (
        <>
          <circle cx="12" cy="12" r="9" />
          <polyline points="12 7 12 12 15 14" />
        </>
      )}
      {name === "sort" && (
        <>
          <path d="M3 6h14" />
          <path d="M3 12h10" />
          <path d="M3 18h6" />
          <path d="M18 10v10" />
          <path d="M15 17l3 3 3-3" />
        </>
      )}
      {name === "copy" && (
        <>
          <rect x="9" y="9" width="11" height="11" rx="2" />
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
        </>
      )}
      {name === "check" && <polyline points="20 6 9 17 4 12" />}
      {name === "x" && (
        <>
          <line x1="18" y1="6" x2="6" y2="18" />
          <line x1="6" y1="6" x2="18" y2="18" />
        </>
      )}
    </svg>
  );
}
