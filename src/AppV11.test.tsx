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

describe("Voice Harness v1.2 Minimal Glassy Experience", () => {
  it("renders calm Home Launcher with brand logo & 3 primary pills and slides into resizable 2-column workspace", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} />);

    expect(await screen.findByRole("heading", { name: "Voice Harness" })).toBeInTheDocument();
    expect(container.querySelector(".vh-logo-mark")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Instant Record/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Calendar" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Notes" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Notes" }));
    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });
    expect(sidebar).toBeInTheDocument();
    expect(screen.getByRole("separator", { name: "Resize sidebar" })).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "Workspace content" })).toBeInTheDocument();
    // No raw native <select> elements breaking the glass aesthetic in the workspace
    expect(container.querySelector("select")).toBeNull();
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

  it("supports Files (custom Obsidian folders, no empty General clutter), Topics, and hydrated People views", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });
    expect(within(sidebar).queryByText("General")).not.toBeInTheDocument();

    await user.click(within(sidebar).getByRole("button", { name: "+ Folder" }));
    await user.type(
      within(sidebar).getByPlaceholderText(/Selbstständigkeit/i),
      "Selbstständigkeit/Kunde Alpha"
    );
    await user.click(within(sidebar).getByRole("button", { name: "Save" }));
    expect(within(sidebar).getByText("Kunde Alpha")).toBeInTheDocument();

    await user.click(within(sidebar).getByRole("tab", { name: "Topics" }));
    expect(within(sidebar).getByRole("tab", { name: "Topics" })).toHaveAttribute(
      "aria-selected",
      "true"
    );

    // People view is hydrated immediately on boot from CaptureSummary.speakerNames
    await user.click(within(sidebar).getByRole("tab", { name: "People" }));
    expect(within(sidebar).getByText("Lea Weber")).toBeInTheDocument();
  });

  it("displays recording metadata and supports Delete audio only (keep note) and Delete entire note", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    const meta = await screen.findByLabelText("Recording metadata");
    expect(meta.textContent).toMatch(/audio/i);

    // Open overflow menu -> Delete audio only (keep transcript)
    await user.click(screen.getByRole("button", { name: "Note actions and deletion" }));
    await user.click(
      await screen.findByRole("menuitem", { name: /Delete audio only/i })
    );
    await waitFor(() => {
      expect(screen.getByLabelText("Recording metadata").textContent).toMatch(
        /Audio deleted · Transcript only/i
      );
    });

    // Open overflow menu -> 2-step permanent delete note
    const titleBefore = screen.getByRole("heading", { level: 2 }).textContent;
    await user.click(screen.getByRole("button", { name: "Note actions and deletion" }));
    await user.click(
      await screen.findByRole("menuitem", { name: /Delete note & audio/i })
    );
    await user.click(
      await screen.findByRole("menuitem", { name: /Confirm permanent delete/i })
    );
    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 2 }).textContent).not.toBe(
        titleBefore
      );
    });
  });

  it("starts and stops Instant Record with live in-app banner and transcribes into Notes", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: /Instant Record/i }));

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

  it("renders a single unified SpeakerBar and assigns speakers from ICS attendees", async () => {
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

    const { container } = render(<App client={client} initialView="notes" />);

    const speakerStrip = await screen.findByLabelText("Speakers and talk share");
    // Ensure legacy duplicate talktime-wrap is NOT rendered
    expect(container.querySelector(".talktime-wrap")).toBeNull();

    const assignBtn = within(speakerStrip).getAllByRole("button", {
      name: /Assign speaker/i,
    })[0];
    await user.click(assignBtn);

    const attendeeOpt = await screen.findByRole("button", {
      name: /Annemarie Weber/i,
    });
    await user.click(attendeeOpt);

    await waitFor(() => {
      expect(within(speakerStrip).getByText("Annemarie Weber")).toBeInTheDocument();
    });
  });

  it("renders Calendar with Today events, Month switcher, custom GlassSelect in Settings & Notion export", async () => {
    const user = userEvent.setup();
    const openSpy = vi.spyOn(window, "open").mockImplementation(() => null);
    const client = createInMemoryIpcClient();

    render(<App client={client} initialView="calendar" />);

    expect(await screen.findByRole("button", { name: "5 Days" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Today" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Record Meeting/i })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Month" }));
    expect(screen.getByRole("region", { name: "Calendar" })).toHaveClass("is-wide");

    // Open Settings -> zero raw <select> elements, custom GlassSelect works cleanly
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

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

    await user.click(screen.getByRole("button", { name: "Notes" }));
    await user.click(await screen.findByRole("button", { name: "Send to Notion" }));
    expect(await screen.findByText(/Sent ".*" to Notion/i)).toBeInTheDocument();
    openSpy.mockRestore();
  });
});
