import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { CompanionSeal } from "./components/CompanionSeal";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Calm 25-50-25 Workbench (Seam 4)", () => {
  it("renders the 3-pane English workbench, Companion Seal states, and bottom telemetry bar", async () => {
    const client = createInMemoryIpcClient();
    render(<App client={client} pendingMemoryCardsOverride={2} />);

    expect(
      await screen.findByRole("heading", {
        name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
      })
    ).toBeInTheDocument();

    expect(
      screen.getByRole("complementary", { name: "Archive and navigation" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("main", { name: "Reading and processing" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("complementary", {
        name: "Upcoming schedule and Workspace tasks",
      })
    ).toBeInTheDocument();

    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    expect(footer).toHaveTextContent("CPU 38x RTF · 612 MiB");
    expect(footer).toHaveTextContent(
      "Ctrl+K Search · Space Play · Ctrl+Shift+R Record"
    );

    // Companion Seal idle + ? badge for unread Memory Cards
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — idle" })
    ).toBeInTheDocument();
    expect(screen.getByLabelText("2 unread Memory Cards")).toHaveTextContent(
      "?"
    );
  });

  it("animates CompanionSeal only during active engine states and stays still when idle", () => {
    const { rerender } = render(<CompanionSeal engineState="idle" />);
    expect(
      screen.getByRole("img", { name: /companion seal — idle/i })
    ).not.toHaveClass("is-active");

    for (const state of ["recording", "transcribing", "polishing"] as const) {
      rerender(<CompanionSeal engineState={state} />);
      expect(
        screen.getByRole("img", {
          name: new RegExp(`companion seal — ${state}`, "i"),
        })
      ).toHaveClass("is-active");
    }
  });

  it("switches Workspaces and creates a new isolated Workspace", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const wsSelect = screen.getByLabelText("Workspace");
    await user.selectOptions(wsSelect, "ws-studio");

    expect(
      await screen.findByRole("heading", {
        name: "Evening Note: Quiet Acoustic Instruments Over Dashboard Clutter",
      })
    ).toBeInTheDocument();

    // Create a brand new Workspace
    await user.click(screen.getByRole("button", { name: "New Workspace" }));
    const nameInput = screen.getByLabelText("Workspace name");
    await user.type(nameInput, "Kernel Research");
    await user.click(screen.getByRole("button", { name: "Create" }));

    expect(
      await screen.findByText("Select a Capture from the archive on the left")
    ).toBeInTheDocument();
    expect(screen.getByText("No matching Captures")).toBeInTheDocument();
  });

  it("filters by Areas, Meetings sub-areas, Unsorted inbox, expandable Folders, #tags, and Pinned vs History", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });

    // Separated Pinned and date-grouped History sections exist
    const pinnedSection = within(leftPane).getByRole("region", {
      name: "Pinned",
    });
    const historySection = within(leftPane).getByRole("region", {
      name: "History",
    });
    expect(
      within(pinnedSection).getByText(
        "PipeWire Audio Routing and Wayland Scrubbing Sync"
      )
    ).toBeInTheDocument();
    expect(within(historySection).getByText("Today")).toBeInTheDocument();
    expect(within(historySection).getByText("Yesterday")).toBeInTheDocument();
    expect(within(historySection).getByText("This Week")).toBeInTheDocument();
    expect(within(historySection).getByText("Older")).toBeInTheDocument();

    // Expand folder in-place
    const foldersSection = within(leftPane).getByRole("region", {
      name: "Folders",
    });
    const archFolderBtn = within(foldersSection).getByRole("button", {
      name: /E1 Architecture/i,
    });
    expect(archFolderBtn).toHaveAttribute("aria-expanded", "false");
    await user.click(archFolderBtn);
    expect(archFolderBtn).toHaveAttribute("aria-expanded", "true");
    expect(
      within(foldersSection).getByText(
        "Open Source Wayland Audio Contract Check-in"
      )
    ).toBeInTheDocument();

    // Filter by Meetings -> Professional sub-area
    const primaryNav = within(leftPane).getByRole("navigation", {
      name: "Primary Areas",
    });
    await user.click(
      within(primaryNav).getByRole("button", { name: "Meetings" })
    );

    const subNav = within(leftPane).getByRole("generic", {
      name: "Meetings sub-areas",
    });
    await user.click(
      within(subNav).getByRole("button", { name: "Professional" })
    );

    expect(
      await screen.findByRole("heading", {
        name: "Open Source Wayland Audio Contract Check-in",
      })
    ).toBeInTheDocument();

    // Filter by Unsorted and apply suggested destination Move
    await user.click(
      within(primaryNav).getByRole("button", { name: /Unsorted/i })
    );
    expect(
      await screen.findByRole("heading", {
        name: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
      })
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Move" }));

    // Unsorted is now empty
    expect(await screen.findByText("No matching Captures")).toBeInTheDocument();

    // Return to All and filter across Areas by #wayland tag
    await user.click(within(primaryNav).getByRole("button", { name: "All" }));
    const tagGroup = within(leftPane).getByRole("group", {
      name: "Tag filters",
    });
    await user.click(
      within(tagGroup).getByRole("button", { name: "#video-import" })
    );

    expect(
      await screen.findByRole("heading", {
        name: "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
      })
    ).toBeInTheDocument();
  });

  it("distinguishes Capture-Meeting speaker talk-time from Capture-Single continuous prose and keeps Transcript untouched on + Polish", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    // 1. Default selected item is Capture-Meeting: shows speaker track & speaker shares
    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });
    expect(
      screen.getByLabelText("Synchronized speaker track")
    ).toBeInTheDocument();
    expect(screen.getByText("38%")).toBeInTheDocument();
    expect(screen.getByText("44%")).toBeInTheDocument();
    expect(
      screen.getByLabelText("Speaker-attributed Capture-Meeting Transcript")
    ).toBeInTheDocument();

    // Run + Polish and verify Transcript prose remains untouched
    const originalFirstTurn = (
      screen.getByLabelText(/Spoken turn by You \(Mic\)/i) as HTMLTextAreaElement
    ).value;
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    await user.click(
      screen.getByRole("button", { name: "Technical ADR / Spec Draft" })
    );

    expect(
      await screen.findByRole("tab", {
        name: /Technical ADR \/ Spec Draft · v2/i,
      })
    ).toBeInTheDocument();
    expect(
      (
        screen.getByLabelText(
          /Spoken turn by You \(Mic\)/i
        ) as HTMLTextAreaElement
      ).value
    ).toBe(originalFirstTurn);

    // 2. Select Capture-Single item: omits speaker talk-time track & renders continuous prose
    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(
      within(leftPane).getByRole("button", {
        name: /Why the Spoken Transcript Is Never Overwritten/i,
      })
    );

    expect(
      await screen.findByRole("heading", {
        name: "Why the Spoken Transcript Is Never Overwritten",
      })
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Synchronized speaker track")
    ).not.toBeInTheDocument();
    expect(
      screen.getByLabelText("Continuous Capture-Single Transcript")
    ).toBeInTheDocument();
  });

  it("switches all 5 themes, 3 signal accents, tile opacity, and hot-reloads ~/.config/voice-harness/theme.css", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Open discrete Appearance & Custom CSS popover
    await user.click(
      screen.getByRole("button", { name: "Appearance and custom CSS" })
    );

    const themeSelect = screen.getByLabelText("Theme");
    for (const theme of [
      "smoke-glass",
      "white-glass",
      "midnight",
      "paper",
      "carbon",
    ] as const) {
      await user.selectOptions(themeSelect, theme);
      expect(document.documentElement.dataset.theme).toBe(theme);
    }

    for (const [accentKey, label] of [
      ["teal", "Signal accent Teal"],
      ["cobalt", "Signal accent Cobalt"],
      ["copper", "Signal accent Copper"],
    ] as const) {
      await user.click(screen.getByRole("button", { name: label }));
      expect(document.documentElement.dataset.accent).toBe(accentKey);
    }

    // Adjust --tile-opacity slider
    const opacityInput = screen.getByLabelText("Tile opacity");
    await act(async () => {
      fireEvent.change(opacityInput, { target: { value: "0.65" } });
    });
    expect(
      document.documentElement.style.getPropertyValue("--tile-opacity")
    ).toBe("0.65");
    expect(screen.getByText("65%")).toBeInTheDocument();

    // Edit Custom CSS inside the popover
    const cssBox = screen.getByRole("textbox", { name: /^Custom CSS \(/i });
    await act(async () => {
      fireEvent.change(cssBox, {
        target: { value: ":root { --glass-blur: 24px; }" },
      });
    });
    expect(document.getElementById("vh-user-theme-css")?.textContent).toContain(
      "--glass-blur: 24px;"
    );

    // Simulate external disk hot-reload of ~/.config/voice-harness/theme.css
    act(() => {
      client.simulateExternalThemeCssWrite(
        ":root { --tile-opacity: 0.58; --glass-blur: 28px; }"
      );
    });
    expect(document.getElementById("vh-user-theme-css")?.textContent).toContain(
      "--tile-opacity: 0.58;"
    );
  });

  it("supports single-folder replacement, multi-#tag attach/detach, Pin toggle, and Open Across Workspace task jump", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Replace single folder
    const folderInput = screen.getByLabelText("Capture folder");
    await user.clear(folderInput);
    await user.type(folderInput, "Wayland Audio");
    await user.click(screen.getByRole("button", { name: "Set folder" }));

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    const foldersSection = within(leftPane).getByRole("region", {
      name: "Folders",
    });
    expect(
      await within(foldersSection).findByRole("button", {
        name: /Wayland Audio/i,
      })
    ).toBeInTheDocument();

    // Attach and detach a #tag
    const addTagInput = screen.getByLabelText("Add tag");
    await user.type(addTagInput, "#hyprecosystem");
    await user.click(screen.getByRole("button", { name: "Add tag" }));
    expect(
      await screen.findByRole("button", { name: "Remove tag hyprecosystem" })
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Remove tag hyprecosystem" })
    );
    expect(
      screen.queryByRole("button", { name: "Remove tag hyprecosystem" })
    ).not.toBeInTheDocument();

    // Unpin active capture so it moves out of Pinned into Today history
    await user.click(screen.getByRole("button", { name: "Pinned" }));
    expect(
      await screen.findByRole("button", { name: "Pin" })
    ).toBeInTheDocument();

    // Click an Open Across Workspace task jump link in the right pane
    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const crossSection = within(rightPane).getByRole("region", {
      name: "Open Across Workspace",
    });
    await user.click(
      within(crossSection).getByRole("button", {
        name: /Discord Sync: Worker File Paths Instead of Giant Stdin Pipes/i,
      })
    );

    expect(
      await screen.findByRole("heading", {
        name: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
      })
    ).toBeInTheDocument();
    expect(screen.getByText(/01:28 \/ 10:40/)).toBeInTheDocument();
  });
});
