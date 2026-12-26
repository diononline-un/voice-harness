import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

afterEach(() => {
  cleanup();
  try {
    window.localStorage?.clear?.();
  } catch {
    // ignore in Node environments without localStorage file
  }
});

function tomorrowIcsStamp(hourUtc: number): string {
  const d = new Date(Date.now() + 86_400_000);
  const y = d.getUTCFullYear();
  const m = String(d.getUTCMonth() + 1).padStart(2, "0");
  const day = String(d.getUTCDate()).padStart(2, "0");
  return `${y}${m}${day}T${String(hourUtc).padStart(2, "0")}0000Z`;
}

describe("Voice Harness v1.1 Minimal Glassy Experience", () => {
  it("renders calm Home Launcher with 3 primary pills and slides into 2-column workspace", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    // Home launcher shows 3 primary pills and model warmup status
    expect(await screen.findByRole("heading", { name: "Voice Harness" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Instant Record/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Calendar" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Notes" })).toBeInTheDocument();

    // No 3-column right-pane clutter
    expect(screen.queryByRole("complementary", { name: "Upcoming and context" })).not.toBeInTheDocument();

    // Click Notes -> slides dock to top and reveals 2-column workspace (Sidebar + Center Focus)
    await user.click(screen.getByRole("button", { name: "Notes" }));
    expect(await screen.findByRole("complementary", { name: "Library navigation" })).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "Workspace content" })).toBeInTheDocument();
  });

  it("toggles between Smoky Glassy and Light Glassy look in one click", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    const toggle = screen.getByRole("button", {
      name: "Toggle Light Glassy and Smoky Glassy",
    });

    await user.click(toggle);
    await waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe("white-glass");
    });

    await user.click(toggle);
    await waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe("smoke-glass");
    });
  });

  it("supports Files (custom Obsidian folders), Topics, and People sidebar views", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });

    // Files view + custom folder creation
    await user.click(within(sidebar).getByRole("button", { name: "+ Folder" }));
    await user.type(
      within(sidebar).getByPlaceholderText(/Selbstständigkeit/i),
      "Selbstständigkeit/Kunde Alpha"
    );
    await user.click(within(sidebar).getByRole("button", { name: "Save" }));
    expect(within(sidebar).getByText("Kunde Alpha")).toBeInTheDocument();

    // Topics view
    await user.click(within(sidebar).getByRole("tab", { name: "Topics" }));
    expect(within(sidebar).getByRole("tab", { name: "Topics" })).toHaveAttribute(
      "aria-selected",
      "true"
    );

    // People relationship view
    await user.click(within(sidebar).getByRole("tab", { name: "People" }));
    expect(within(sidebar).getByRole("tab", { name: "People" })).toHaveAttribute(
      "aria-selected",
      "true"
    );
  });

  it("starts and stops Instant Record with live in-app banner and transcribes into Notes", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: /Instant Record/i }));

    // Live in-app banner appears (no OS overlay)
    const finishBtn = await screen.findByRole("button", {
      name: /Finish & Transcribe/i,
    });
    expect(finishBtn).toBeInTheDocument();
    await user.click(finishBtn);

    await waitFor(() => {
      expect(
        screen.queryByRole("button", { name: /Finish & Transcribe/i })
      ).not.toBeInTheDocument();
    });
    expect(screen.getByRole("main", { name: "Workspace content" })).toBeInTheDocument();
  });

  it("assigns speakers from ICS calendar attendees via speaker dropdown and shows talk share", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const boot = await client.bootstrapWorkbench();
    await client.importIcsContent(
      boot.activeWorkspaceId,
      "Team ICS",
      [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "BEGIN:VEVENT",
        "UID:evt-annemarie",
        "SUMMARY:Weekly Product Sync",
        `DTSTART:${tomorrowIcsStamp(10)}`,
        `DTEND:${tomorrowIcsStamp(11)}`,
        "ATTENDEE;CN=Annemarie Weber:mailto:annemarie@example.com",
        "END:VEVENT",
        "END:VCALENDAR",
      ].join("\r\n")
    );

    render(<App client={client} initialView="notes" />);

    const speakerStrip = await screen.findByLabelText("Speakers and talk share");
    const speakerBtn = within(speakerStrip).getAllByRole("button")[0];
    await user.click(speakerBtn);

    const attendeeOpt = await screen.findByRole("button", {
      name: /Annemarie Weber/i,
    });
    await user.click(attendeeOpt);

    await waitFor(() => {
      expect(within(speakerStrip).getByText("Annemarie Weber")).toBeInTheDocument();
    });
  });

  it("renders Calendar 5-Day / 7-Day / Month switcher and Notion export in Settings", async () => {
    const user = userEvent.setup();
    const openSpy = vi.spyOn(window, "open").mockImplementation(() => null);
    const client = createInMemoryIpcClient();
    const boot = await client.bootstrapWorkbench();
    await client.importIcsContent(
      boot.activeWorkspaceId,
      "Work Calendar",
      [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "BEGIN:VEVENT",
        "UID:evt-1",
        "SUMMARY:Client Kickoff",
        `DTSTART:${tomorrowIcsStamp(9)}`,
        `DTEND:${tomorrowIcsStamp(10)}`,
        "END:VEVENT",
        "END:VCALENDAR",
      ].join("\r\n")
    );

    render(<App client={client} initialView="calendar" />);

    expect(await screen.findByRole("button", { name: "5 Days" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Month" }));
    expect(screen.getByRole("region", { name: "Calendar" })).toHaveClass("is-wide");

    // Open Settings -> Connectors -> configure Notion & Claude Desktop MCP
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(dialog).getByRole("button", { name: "Notion & Connectors" }));
    await user.type(
      within(dialog).getByLabelText("Notion target ID"),
      "0123456789abcdef0123456789abcdef"
    );
    await user.type(
      within(dialog).getByLabelText("Notion API token"),
      "ntn_test_123"
    );
    await user.click(within(dialog).getByRole("button", { name: "Save Notion" }));
    expect(await within(dialog).findByText(/Notion connector saved/i)).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: /Install MCP/i }));
    expect(await within(dialog).findByText(/MCP connector installed/i)).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Close settings" }));

    // Switch to Notes and click Send to Notion
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await user.click(await screen.findByRole("button", { name: "Send to Notion" }));
    expect(await screen.findByText(/Sent ".*" to Notion/i)).toBeInTheDocument();
    openSpy.mockRestore();
  });
});
