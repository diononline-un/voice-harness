import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Right-Rail Static Upcoming Calendar (Issue #16, Seam 4)", () => {
  it("renders static Upcoming events for today and tomorrow above Tasks while keeping Record top-left", async () => {
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });

    // Live Record button lives strictly in the left pane, never in the right calendar rail
    expect(
      within(leftPane).getByRole("button", { name: "Record" })
    ).toBeInTheDocument();
    expect(
      within(rightPane).queryByRole("button", { name: "Record" })
    ).not.toBeInTheDocument();

    const upcomingRegion = within(rightPane).getByRole("region", {
      name: "Upcoming",
    });
    const tasksRegion = within(rightPane).getByRole("region", {
      name: "Tasks · This Capture",
    });

    // Verify Upcoming appears structurally above Tasks in DOM order
    expect(
      upcomingRegion.compareDocumentPosition(tasksRegion) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    expect(
      await within(upcomingRegion).findByRole("button", {
        name: /Wayland Shell & Retention Review/i,
      })
    ).toBeInTheDocument();
    expect(
      within(upcomingRegion).getByRole("button", {
        name: /Rust Worker IPC & Model Tiering/i,
      })
    ).toBeInTheDocument();
  });

  it("configures Maton AI API key without echoing plaintext and supports local .ics fallback feeds", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.setMockMatonEvents([
      {
        externalId: "maton-gcal-1",
        title: "Maton Synced Kernel Audio Review",
        timeLabel: "18:00–18:45",
        dayGroup: "Today",
        suggestedSubArea: "Work",
      },
    ]);
    client.setMockIcsFeedEvents("/home/dion/calendars/studio.ics", [
      {
        externalId: "ics-local-1",
        title: "Local ICS PipeWire Graph Check",
        timeLabel: "Tomorrow, 09:30",
        dayGroup: "Tomorrow",
        suggestedSubArea: "Professional",
      },
    ]);

    render(<App client={client} />);

    const rightPane = await screen.findByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const upcomingRegion = within(rightPane).getByRole("region", {
      name: "Upcoming",
    });

    // Open compact Calendar disclosure popover
    await user.click(
      within(upcomingRegion).getByRole("button", { name: "Calendar" })
    );
    const settingsRegion = within(upcomingRegion).getByRole("region", {
      name: "Calendar sources",
    });

    // 1. Save MATON_API_KEY -> stored in SecretStore, input cleared, secret never echoed in DOM
    const secretValue = "maton_sk_secret_99182736";
    const keyInput = within(settingsRegion).getByLabelText("Maton API key");
    await user.type(keyInput, secretValue);
    await user.click(
      within(settingsRegion).getByRole("button", { name: "Save key" })
    );

    expect(
      await within(settingsRegion).findByText("Keyring token saved")
    ).toBeInTheDocument();
    expect(keyInput).toHaveValue("");
    expect(document.body.textContent).not.toContain(secretValue);

    expect(
      await within(upcomingRegion).findByRole("button", {
        name: /Maton Synced Kernel Audio Review/i,
      })
    ).toBeInTheDocument();

    // 2. Configure local .ics file fallback source
    const kindSelect = within(settingsRegion).getByLabelText("ICS source kind");
    await user.selectOptions(kindSelect, "ics_file");
    const pathInput = within(settingsRegion).getByLabelText("ICS path or URL");
    await user.type(pathInput, "/home/dion/calendars/studio.ics");
    await user.click(
      within(settingsRegion).getByRole("button", { name: "Add feed" })
    );

    expect(
      await within(upcomingRegion).findByRole("button", {
        name: /Local ICS PipeWire Graph Check/i,
      })
    ).toBeInTheDocument();

    // 3. Remove the local .ics source cleanly
    await user.click(
      within(settingsRegion).getByRole("button", {
        name: /Remove Local \.ics schedule/i,
      })
    );
    expect(
      within(upcomingRegion).queryByRole("button", {
        name: /Local ICS PipeWire Graph Check/i,
      })
    ).not.toBeInTheDocument();
  });

  it("renders cached Upcoming events calmly when offline with zero intrusive error modals", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    const rightPane = await screen.findByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const upcomingRegion = within(rightPane).getByRole("region", {
      name: "Upcoming",
    });

    expect(
      await within(upcomingRegion).findByRole("button", {
        name: /Wayland Shell & Retention Review/i,
      })
    ).toBeInTheDocument();

    // Simulate going offline and clicking Refresh
    client.simulateCalendarOffline(true);
    await user.click(
      within(upcomingRegion).getByRole("button", { name: "Refresh" })
    );

    // Cached events still render and a quiet inline status appears — zero modals or alertdialogs
    expect(
      await within(upcomingRegion).findByText(
        "Offline · showing cached schedule"
      )
    ).toBeInTheDocument();
    expect(
      within(upcomingRegion).getByRole("button", {
        name: /Wayland Shell & Retention Review/i,
      })
    ).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("prepares and focuses a pre-titled Capture-Meeting in the center pane on 1 click", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    const rightPane = await screen.findByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const upcomingRegion = within(rightPane).getByRole("region", {
      name: "Upcoming",
    });

    const eventBtn = await within(upcomingRegion).findByRole("button", {
      name: /Rust Worker IPC & Model Tiering/i,
    });
    await user.click(eventBtn);

    // Center reading & processing pane focuses the newly created Capture-Meeting
    const centerPane = screen.getByRole("main", {
      name: "Reading and processing",
    });
    expect(
      await within(centerPane).findByRole("heading", {
        name: "Rust Worker IPC & Model Tiering",
      })
    ).toBeInTheDocument();
    expect(
      within(centerPane).getByText("Capture-Meeting")
    ).toBeInTheDocument();
    expect(
      within(centerPane).getByLabelText("Capture Area")
    ).toHaveValue("Meetings");
  });
});
