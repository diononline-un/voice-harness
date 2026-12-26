import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness M5 — Workbench Overhaul: Notion Sort, Dictate & Auto-Detect Meetings", () => {
  it("supports Notion-like multi-rule sorting across Title, Duration, Area, and Recorded Date with Grouped vs Sorted list views and Reset", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });

    // Open Sort popover
    await user.click(
      within(leftPane).getByRole("button", { name: "Sort captures" })
    );
    const sortPopover = within(leftPane).getByRole("region", {
      name: "Sort captures",
    });

    expect(
      within(sortPopover).getByText("Default order: Recorded Date · Desc")
    ).toBeInTheDocument();

    // Switch to flat Sorted list view
    await user.click(
      within(sortPopover).getByRole("button", { name: "Sorted list" })
    );
    const sortedSection = await within(leftPane).findByRole("region", {
      name: "Sorted captures",
    });

    const getSortedTitles = (): string[] =>
      within(sortedSection)
        .getAllByRole("button")
        .map(
          (btn) =>
            btn.querySelector(".quiet-row-title")?.textContent?.trim() ?? ""
        );

    // 1. Add rule 1 -> Title Asc
    await user.click(
      within(sortPopover).getByRole("button", { name: "+ Add sort" })
    );
    await user.selectOptions(
      within(sortPopover).getByLabelText("Sort field 1"),
      "title"
    );
    await user.click(
      within(sortPopover).getByRole("button", { name: /Sort direction 1/i })
    );

    expect(getSortedTitles()).toEqual([
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
      "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
      "Open Source Wayland Audio Contract Check-in",
      "PipeWire Audio Routing and Wayland Scrubbing Sync",
      "Why the Spoken Transcript Is Never Overwritten",
    ]);

    // Toggle rule 1 direction -> Title Desc
    await user.click(
      within(sortPopover).getByRole("button", { name: /Sort direction 1/i })
    );
    expect(getSortedTitles()).toEqual([
      "Why the Spoken Transcript Is Never Overwritten",
      "PipeWire Audio Routing and Wayland Scrubbing Sync",
      "Open Source Wayland Audio Contract Check-in",
      "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
    ]);

    // 2. Multi-rule sort: Area Asc + Duration Asc / Desc (tie-breaks within Meetings!)
    await user.selectOptions(
      within(sortPopover).getByLabelText("Sort field 1"),
      "area"
    );
    await user.click(
      within(sortPopover).getByRole("button", { name: /Sort direction 1/i })
    );
    await user.click(
      within(sortPopover).getByRole("button", { name: "+ Add sort" })
    );
    await user.selectOptions(
      within(sortPopover).getByLabelText("Sort field 2"),
      "durationMs"
    );
    // Rule 2 defaults to Desc -> PipeWire (18:40) before Open Source (08:00) inside Meetings
    expect(getSortedTitles()).toEqual([
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
      "Why the Spoken Transcript Is Never Overwritten",
      "PipeWire Audio Routing and Wayland Scrubbing Sync",
      "Open Source Wayland Audio Contract Check-in",
      "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
    ]);

    // Toggle rule 2 to Asc -> Open Source (08:00) before PipeWire (18:40) inside Meetings
    await user.click(
      within(sortPopover).getByRole("button", { name: /Sort direction 2/i })
    );
    expect(getSortedTitles()).toEqual([
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
      "Why the Spoken Transcript Is Never Overwritten",
      "Open Source Wayland Audio Contract Check-in",
      "PipeWire Audio Routing and Wayland Scrubbing Sync",
      "OBS Walkthrough: 1080p Wayland Video Scrubbing Benchmark",
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
    ]);

    // 3. Single-rule Recorded Date Asc vs Desc
    await user.click(
      within(sortPopover).getByRole("button", { name: "Remove sort rule 2" })
    );
    await user.selectOptions(
      within(sortPopover).getByLabelText("Sort field 1"),
      "recordedAt"
    );
    // Direction 1 is currently Asc -> oldest first
    expect(getSortedTitles()[0]).toBe(
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate"
    );
    expect(getSortedTitles()[5]).toBe(
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes"
    );

    // Toggle to Desc -> newest first
    await user.click(
      within(sortPopover).getByRole("button", { name: /Sort direction 1/i })
    );
    expect(getSortedTitles()[0]).toBe(
      "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes"
    );
    expect(getSortedTitles()[5]).toBe(
      "1:1 Sparring: Open-Speaker Acoustic Bleed Gate"
    );

    // 4. Reset restores default Grouped archive view and clears sort rules
    await user.click(within(sortPopover).getByRole("button", { name: "Reset" }));
    expect(
      within(sortPopover).getByText("Default order: Recorded Date · Desc")
    ).toBeInTheDocument();
    expect(
      within(leftPane).getByRole("region", { name: "Pinned" })
    ).toBeInTheDocument();
    expect(
      within(leftPane).getByRole("region", { name: "History" })
    ).toBeInTheDocument();
  });

  it("runs handy.computer-style 1-click Dictate, Ctrl+Shift+D hotkey with editable & concurrency guards, and Copy transcript", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.setMockDetectedStreams([]);

    const writeTextSpy = vi.fn(async (_text: string) => {});
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: writeTextSpy },
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });

    // 1. Editable input guard: Ctrl+Shift+D inside an input MUST NOT start dictation
    const searchInput = within(leftPane).getByLabelText("Search archive");
    await user.click(searchInput);
    await act(async () => {
      fireEvent.keyDown(searchInput, {
        key: "D",
        ctrlKey: true,
        shiftKey: true,
      });
    });
    expect(
      within(leftPane).queryByRole("region", {
        name: "Live recording controls",
      })
    ).not.toBeInTheDocument();

    // 2. 1-click Dictate starts mono Capture-Single immediately without opening Record popover
    await user.click(within(leftPane).getByRole("button", { name: /Dictate/i }));

    expect(
      within(leftPane).queryByRole("region", {
        name: "PipeWire recording setup",
      })
    ).not.toBeInTheDocument();
    const liveBar = await within(leftPane).findByRole("region", {
      name: "Live recording controls",
    });
    expect(liveBar).toHaveTextContent("Capture-Single");
    expect(liveBar).toHaveTextContent("Microphone · Recordings");
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — recording" })
    ).toHaveClass("is-active");

    // Concurrency guard while recording: Ctrl+Shift+D does not start a second session
    const startSpy = vi.spyOn(client, "startRecordingSession");
    await act(async () => {
      fireEvent.keyDown(window, {
        key: "D",
        ctrlKey: true,
        shiftKey: true,
      });
    });
    expect(startSpy).not.toHaveBeenCalled();

    // Stop dictation and allow transcription to finish
    await user.click(within(liveBar).getByRole("button", { name: "Stop" }));
    expect(
      await screen.findByRole("heading", { name: "Voice Note" })
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Default Mic · Mono 48 kHz \(\.opus\)/i)
    ).toBeInTheDocument();

    // 3. Copy transcript copies the Capture-Single prose and shows Copied feedback
    await screen.findByRole("img", { name: "Voice Harness companion seal — idle" });
    const centerPane = screen.getByRole("main", {
      name: "Reading and processing",
    });
    const copyBtn = within(centerPane).getByRole("button", {
      name: "Copy transcript",
    });
    await user.click(copyBtn);
    expect(writeTextSpy).toHaveBeenCalledTimes(1);
    expect(writeTextSpy.mock.calls[0]?.[0]).toContain(
      "Queued for local CPU transcription."
    );
    expect(await within(centerPane).findByText("Copied")).toBeInTheDocument();

    // 4. Global Ctrl+Shift+D starts dictation when idle, and guards while transcribing
    let resolveJob!: (val: Awaited<ReturnType<typeof client.processNextTranscriptionJob>>) => void;
    const realProcessJob = client.processNextTranscriptionJob.bind(client);
    vi.spyOn(client, "processNextTranscriptionJob").mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveJob = resolve;
        })
    );

    await act(async () => {
      fireEvent.keyDown(window, {
        key: "D",
        ctrlKey: true,
        shiftKey: true,
      });
    });

    const liveBar2 = await within(leftPane).findByRole("region", {
      name: "Live recording controls",
    });
    await user.click(within(liveBar2).getByRole("button", { name: "Stop" }));

    // While isTranscribing is active, Ctrl+Shift+D must be ignored
    await act(async () => {
      fireEvent.keyDown(window, {
        key: "D",
        ctrlKey: true,
        shiftKey: true,
      });
    });
    expect(startSpy).toHaveBeenCalledTimes(1);

    // Finish deferred transcription job cleanly
    const outcome = await realProcessJob();
    await act(async () => {
      resolveJob(outcome);
    });
  });

  it("keeps Auto-detect meetings strictly OFF on cold load and surfaces Meeting call detected with Start & Transcribe only when enabled", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.setMockDetectedStreams([
      {
        nodeId: "174",
        portalAppId: "com.discordapp.Discord",
        applicationId: null,
        binaryName: "discord",
        displayName: "Discord",
        hasActiveOutput: true,
        hasActiveMic: true,
      },
    ]);
    const inspectSpy = vi.spyOn(client, "inspectRecordingSetup");

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    const autoDetectSwitch = within(leftPane).getByRole("switch", {
      name: "Auto-detect meetings",
    });

    // Cold load: strictly OFF, zero polling, zero banner, zero auto-start
    expect(autoDetectSwitch).toHaveAttribute("aria-checked", "false");
    expect(autoDetectSwitch).toHaveTextContent("Off");
    expect(inspectSpy).not.toHaveBeenCalled();
    expect(
      within(leftPane).queryByRole("status", { name: "Meeting call detected" })
    ).not.toBeInTheDocument();
    expect(
      within(leftPane).queryByRole("region", {
        name: "Live recording controls",
      })
    ).not.toBeInTheDocument();

    // Explicitly toggle ON -> detects matching duplex call + SourceRule and surfaces banner (still no auto-start)
    await user.click(autoDetectSwitch);
    expect(autoDetectSwitch).toHaveAttribute("aria-checked", "true");
    expect(autoDetectSwitch).toHaveTextContent("On");

    const banner = await within(leftPane).findByRole("status", {
      name: "Meeting call detected",
    });
    expect(banner).toHaveTextContent("Meeting call detected");
    expect(banner).toHaveTextContent("Discord");
    expect(
      within(leftPane).queryByRole("region", {
        name: "Live recording controls",
      })
    ).not.toBeInTheDocument();

    // 1-click Start & Transcribe launches Capture-Meeting recording and clears banner
    await user.click(
      within(banner).getByRole("button", { name: "Start & Transcribe" })
    );

    const liveBar = await within(leftPane).findByRole("region", {
      name: "Live recording controls",
    });
    expect(liveBar).toHaveTextContent("Capture-Meeting");
    expect(liveBar).toHaveTextContent("Discord + Mic");
    expect(
      within(leftPane).queryByRole("status", { name: "Meeting call detected" })
    ).not.toBeInTheDocument();
  });
});
