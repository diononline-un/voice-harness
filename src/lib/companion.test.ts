import { describe, expect, it } from "vitest";
import {
  appendChecklistItem,
  appendTimestampMarkerToNotes,
  formatMarkerTimestamp,
  mergeLiveNotesAndMarkersForCapture,
  parseChecklistItems,
  toggleChecklistLine,
  type LiveSessionMarker,
} from "./companion";

describe("companion helpers", () => {
  it("formats elapsed timestamps in MM:SS and H:MM:SS", () => {
    expect(formatMarkerTimestamp(0)).toBe("00:00");
    expect(formatMarkerTimestamp(-5000)).toBe("00:00");
    expect(formatMarkerTimestamp(75_000)).toBe("01:15");
    expect(formatMarkerTimestamp(3_661_000)).toBe("1:01:01");
  });

  it("appends, parses, and toggles markdown checklist items", () => {
    let md = appendChecklistItem("", "Confirm budget");
    md = appendChecklistItem(md, "Send follow-up deck");
    expect(md).toBe("- [ ] Confirm budget\n- [ ] Send follow-up deck");

    const parsed = parseChecklistItems(md);
    expect(parsed).toEqual([
      { lineIndex: 0, checked: false, text: "Confirm budget" },
      { lineIndex: 1, checked: false, text: "Send follow-up deck" },
    ]);

    const toggled = toggleChecklistLine(md, 0);
    expect(toggled).toBe("- [x] Confirm budget\n- [ ] Send follow-up deck");
    expect(toggleChecklistLine(toggled, 0)).toBe(md);
  });

  it("merges pre-meeting notes, live scratchpad notes, and timestamp markers without duplicates", () => {
    const markers: LiveSessionMarker[] = [
      {
        id: "m1",
        elapsedMs: 15_000,
        formattedTime: "00:15",
        label: "Pricing objection",
        createdAt: "2026-12-28T00:00:15Z",
      },
      {
        id: "m2",
        elapsedMs: 65_000,
        formattedTime: "01:05",
        label: "Flagged moment",
        createdAt: "2026-12-28T00:01:05Z",
      },
    ];

    const liveWithFirstMarker = appendTimestampMarkerToNotes(
      "- [x] Share roadmap",
      markers[0]
    );
    const merged = mergeLiveNotesAndMarkersForCapture(
      "Agenda: Q1 review",
      liveWithFirstMarker,
      markers
    );

    expect(merged).toContain("Agenda: Q1 review");
    expect(merged).toContain("- [x] Share roadmap");
    expect(merged.match(/\[00:15\]/g)?.length).toBe(1);
    expect(merged).toContain("- [01:05] Flagged moment");
  });
});
