import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

function formatUtcIcsStamp(daysFromToday: number, hourUtc: number): string {
  const now = new Date();
  const dt = new Date(
    Date.UTC(
      now.getUTCFullYear(),
      now.getUTCMonth(),
      now.getUTCDate() + daysFromToday,
      hourUtc,
      0,
      0
    )
  );
  const pad = (n: number): string => String(n).padStart(2, "0");
  return `${dt.getUTCFullYear()}${pad(dt.getUTCMonth() + 1)}${pad(dt.getUTCDate())}T${pad(dt.getUTCHours())}${pad(dt.getUTCMinutes())}${pad(dt.getUTCSeconds())}Z`;
}

describe("Voice Harness M5 — Agnostic ICS Calendar View & Optional Transcript Tracking", () => {
  it("normalizes webcal:// feeds, imports .ics via Import ICS, displays 7-day Calendar View, and 1-click Prepares Capture-Meeting", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();

    // Mock feed registered at normalized https:// endpoint
    client.setMockIcsFeedEvents("https://cal.example.org/team.ics", [
      {
        externalId: "webcal-1",
        title: "Webcal Normalized Architecture Sync",
        timeLabel: "17:00–17:45",
        dayGroup: "Today",
        suggestedSubArea: "Work",
      },
    ]);

    const rawIcs = [
      "BEGIN:VCALENDAR",
      "VERSION:2.0",
      "PRODID:-//Voice Harness Test//EN",
      "BEGIN:VEVENT",
      "UID:ics-evt-day4",
      `DTSTART:${formatUtcIcsStamp(4, 14)}`,
      `DTEND:${formatUtcIcsStamp(4, 15)}`,
      "SUMMARY:Agnostic ICS Day-4 Milestone Review",
      "LOCATION:https://meet.example.com/day4",
      "ATTENDEE:mailto:lea@example.org",
      "ATTENDEE:mailto:marc@example.org",
      "END:VEVENT",
      "END:VCALENDAR",
    ].join("\r\n");

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const upcomingRegion = within(rightPane).getByRole("region", {
      name: "Upcoming",
    });

    // Open Calendar sources settings
    await user.click(
      within(upcomingRegion).getByRole("button", { name: "Calendar" })
    );
    const settingsRegion = within(upcomingRegion).getByRole("region", {
      name: "Calendar sources",
    });

    // 1. Add webcal:// URL -> normalizes to https:// and surfaces feed event in Upcoming
    await user.selectOptions(
      within(settingsRegion).getByLabelText("ICS source kind"),
      "ics_url"
    );
    await user.type(
      within(settingsRegion).getByLabelText("ICS path or URL"),
      "webcal://cal.example.org/team.ics"
    );
    await user.click(
      within(settingsRegion).getByRole("button", { name: "Add feed" })
    );

    expect(
      await within(upcomingRegion).findByRole("button", {
        name: /Webcal Normalized Architecture Sync/i,
      })
    ).toBeInTheDocument();

    // 2. Paste/import .ics content via Import ICS
    await user.type(
      within(settingsRegion).getByLabelText("ICS feed label"),
      "Team ICS Feed"
    );
    const icsTextarea = within(settingsRegion).getByLabelText(
      "Paste .ics subscription or calendar content"
    );
    await user.click(icsTextarea);
    await user.paste(rawIcs);
    await user.click(
      within(settingsRegion).getByRole("button", { name: "Import ICS" })
    );

    expect(
      await within(settingsRegion).findByText(
        "Imported .ics schedule into Calendar sources"
      )
    ).toBeInTheDocument();

    // 3. Open 7-day Calendar View modal and verify both Today webcal event and Day-4 ICS event
    await user.click(
      within(upcomingRegion).getByRole("button", { name: "Calendar View" })
    );
    const calDialog = await screen.findByRole("dialog", {
      name: "Calendar View",
    });

    expect(
      await within(calDialog).findByText("Webcal Normalized Architecture Sync")
    ).toBeInTheDocument();
    expect(
      await within(calDialog).findByText("Agnostic ICS Day-4 Milestone Review")
    ).toBeInTheDocument();
    expect(within(calDialog).getByText("2 attendees")).toBeInTheDocument();
    expect(
      within(calDialog).getByRole("link", { name: "Meeting link" })
    ).toHaveAttribute("href", "https://meet.example.com/day4");

    // 4. 1-click Prepare creates & focuses Capture-Meeting in center pane
    await user.click(
      within(calDialog).getByTitle(
        "Prepare Capture-Meeting: Agnostic ICS Day-4 Milestone Review"
      )
    );

    expect(
      screen.queryByRole("dialog", { name: "Calendar View" })
    ).not.toBeInTheDocument();

    const centerPane = screen.getByRole("main", {
      name: "Reading and processing",
    });
    expect(
      await within(centerPane).findByRole("heading", {
        name: "Agnostic ICS Day-4 Milestone Review",
      })
    ).toBeInTheDocument();
    expect(
      within(centerPane).getByText("Capture-Meeting")
    ).toBeInTheDocument();
    expect(within(centerPane).getByLabelText("Capture Area")).toHaveValue(
      "Meetings"
    );
  });

  it("keeps Optional Transcript Analysis OFF by default, gates analysis, surfaces Outcomes/Progress/Tracks when enabled, and preserves stored insights when disabled", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const originalFirstTurn = (
      screen.getByLabelText(/Spoken turn by You \(Mic\)/i) as HTMLTextAreaElement
    ).value;

    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const trackingSection = within(rightPane).getByRole("region", {
      name: "Transcript Analysis and Tracking",
    });

    // 1. Cold load: Transcript Analysis switch strictly OFF and Analyze Transcript gated
    const toggleSwitch = within(trackingSection).getByRole("switch", {
      name: "Transcript Analysis",
    });
    expect(toggleSwitch).toHaveAttribute("aria-checked", "false");
    expect(toggleSwitch).toHaveTextContent("Off");
    expect(
      within(trackingSection).queryByRole("button", {
        name: "Analyze Transcript",
      })
    ).not.toBeInTheDocument();
    expect(trackingSection).toHaveTextContent(
      "Transcript analysis is disabled for this Workspace"
    );

    // Direct IPC call while disabled must reject cleanly
    await expect(
      client.analyzeCaptureTranscript("cap-pipewire-sync", false)
    ).rejects.toThrow(/disabled for this Workspace/i);

    // 2. Enable Transcript Analysis and run Analyze Transcript
    await user.click(toggleSwitch);
    expect(toggleSwitch).toHaveAttribute("aria-checked", "true");
    expect(toggleSwitch).toHaveTextContent("Enabled");

    const analyzeBtn = await within(trackingSection).findByRole("button", {
      name: "Analyze Transcript",
    });
    await user.click(analyzeBtn);

    // Outcomes/Decisions, Meeting Progress, and Project Tracks render
    await within(trackingSection).findByText("On Track");
    const progressRegion = trackingSection.querySelector(
      '[aria-label="Meeting Progress"]'
    ) as HTMLElement;
    expect(progressRegion).toBeTruthy();
    expect(progressRegion).toHaveTextContent("On Track");
    expect(progressRegion).toHaveTextContent("50%");

    const outcomesRegion = within(trackingSection).getByLabelText(
      "Outcomes and Decisions"
    );
    expect(outcomesRegion).toHaveTextContent("decision");
    const jumpBtn = within(outcomesRegion).getByRole("button", {
      name: "Jump to 01:34",
    });
    await user.click(jumpBtn);
    expect(screen.getByText(/01:34 \/ 18:40/)).toBeInTheDocument();

    const tracksRegion = trackingSection.querySelector(
      '[aria-label="Project Tracks"]'
    ) as HTMLElement;
    expect(tracksRegion).toBeTruthy();
    expect(tracksRegion).toHaveTextContent("E1 Architecture");

    // Spoken Transcript remains untouched
    expect(
      (
        screen.getByLabelText(
          /Spoken turn by You \(Mic\)/i
        ) as HTMLTextAreaElement
      ).value
    ).toBe(originalFirstTurn);

    // 3. Disable Transcript Analysis -> cleanly hides analysis panels while preserving stored data
    await user.click(toggleSwitch);
    expect(toggleSwitch).toHaveAttribute("aria-checked", "false");
    expect(
      within(trackingSection).queryByRole("button", {
        name: "Analyze Transcript",
      })
    ).not.toBeInTheDocument();

    // Re-enable -> stored insight & Project Track are preserved
    await user.click(toggleSwitch);
    await within(trackingSection).findByText("On Track");
    expect(
      trackingSection.querySelector('[aria-label="Meeting Progress"]')
    ).toHaveTextContent("50%");
    expect(
      trackingSection.querySelector('[aria-label="Project Tracks"]')
    ).toHaveTextContent("E1 Architecture");
  });
});
