import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Linux PipeWire Per-App Capture & Top-Left Companion Recording (Seam 4)", () => {
  it("pre-selects detected Discord call stream and target Area via Source Rules without auto-starting capture", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.setMockDetectedStreams([
      {
        nodeId: "101",
        portalAppId: null,
        applicationId: null,
        binaryName: "spotify",
        displayName: "Spotify",
        hasActiveOutput: true,
        hasActiveMic: false,
      },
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

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Hard privacy check: detecting an active Discord call NEVER auto-starts capture on load
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — idle" })
    ).not.toHaveClass("is-active");
    expect(
      screen.queryByRole("region", { name: "Live recording controls" })
    ).not.toBeInTheDocument();

    // Open top-left Record setup popover
    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(within(leftPane).getByRole("button", { name: "Record" }));

    const setupPopover = await within(leftPane).findByRole("region", {
      name: "PipeWire recording setup",
    });

    // Discord (active Mic + Output) is ranked ahead of Spotify (Output only)
    const streamItems = within(setupPopover).getAllByRole("listitem");
    expect(streamItems[0]).toHaveTextContent("Discord");
    expect(streamItems[0]).toHaveTextContent("Mic + Output");
    expect(streamItems[1]).toHaveTextContent("Spotify");

    // Source Rule pre-selects Discord stream, Capture-Meeting, and Conversations Area
    expect(setupPopover).toHaveTextContent("Discord -> Conversations");
    expect(
      within(setupPopover).getByRole("checkbox", {
        name: "Select stream Discord",
      })
    ).toBeChecked();
    expect(
      within(setupPopover).getByRole("checkbox", {
        name: "Select stream Spotify",
      })
    ).not.toBeChecked();
    expect(
      within(setupPopover).getByRole("button", { name: "Capture-Meeting" })
    ).toHaveAttribute("aria-pressed", "true");
    expect(
      within(setupPopover).getByLabelText("Target Area")
    ).toHaveValue("Conversations");

    // Opening popover and matching Source Rule STILL does not auto-start recording
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — idle" })
    ).not.toHaveClass("is-active");
  });

  it("toggles and adds Source Rules inside the top-left popover and updates pre-selected Area live", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(within(leftPane).getByRole("button", { name: "Record" }));

    const setupPopover = await within(leftPane).findByRole("region", {
      name: "PipeWire recording setup",
    });
    expect(
      within(setupPopover).getByLabelText("Target Area")
    ).toHaveValue("Conversations");

    // Expand Source Rules manager
    await user.click(
      within(setupPopover).getByRole("button", { name: /Source Rules/i })
    );

    // Disable both default Discord rules -> Target Area falls back to Unsorted
    await user.click(
      within(setupPopover).getByRole("checkbox", {
        name: "Enable Source Rule com.discordapp.Discord",
      })
    );
    await user.click(
      within(setupPopover).getByRole("checkbox", {
        name: "Enable Source Rule discord",
      })
    );
    expect(
      within(setupPopover).getByLabelText("Target Area")
    ).toHaveValue("Unsorted");

    // Add a custom Source Rule routing Discord -> Meetings / Private
    await user.type(
      within(setupPopover).getByLabelText("Rule match pattern"),
      "com.discordapp.Discord"
    );
    await user.selectOptions(
      within(setupPopover).getByLabelText("Rule target Area"),
      "Meetings"
    );
    await user.selectOptions(
      within(setupPopover).getByLabelText("Rule target sub-area"),
      "Private"
    );
    await user.click(
      within(setupPopover).getByRole("button", { name: "Add rule" })
    );

    expect(
      within(setupPopover).getByLabelText("Target Area")
    ).toHaveValue("Meetings");
    expect(
      within(setupPopover).getByLabelText("Target sub-area")
    ).toHaveValue("Private");
    expect(setupPopover).toHaveTextContent("Discord -> Meetings / Private");
  });

  it("drives full top-left dual-track recording lifecycle (Start -> Companion Seal pulse + timer + meters -> Pause -> Resume -> Stop -> Archive)", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(within(leftPane).getByRole("button", { name: "Record" }));

    const setupPopover = await within(leftPane).findByRole("region", {
      name: "PipeWire recording setup",
    });

    await user.type(
      within(setupPopover).getByLabelText("Session title"),
      "Wayland Dual-Track Architecture Sync"
    );
    await user.click(
      within(setupPopover).getByRole("button", { name: "Start recording" })
    );

    // 1. Active recording: Companion Seal pulses & top-left live control bar displays timer + meters
    const activeSeal = await screen.findByRole("img", {
      name: "Voice Harness companion seal — recording",
    });
    expect(activeSeal).toHaveClass("is-active");

    const liveBar = within(leftPane).getByRole("region", {
      name: "Live recording controls",
    });
    expect(liveBar).toHaveTextContent("Recording");
    expect(liveBar).toHaveTextContent("Capture-Meeting");
    expect(liveBar).toHaveTextContent("Discord + Mic");
    expect(
      within(liveBar).getByLabelText("Elapsed recording duration")
    ).toHaveTextContent("00:01");

    const micMeter = within(liveBar).getByRole("meter", {
      name: "Mic audio level",
    });
    const appMeter = within(liveBar).getByRole("meter", {
      name: "App audio level",
    });
    expect(Number(micMeter.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
    expect(Number(appMeter.getAttribute("aria-valuenow"))).toBeGreaterThan(0);

    // Advance mock clock & levels and wait for 250 ms live status poll
    await act(async () => {
      client.advanceMockRecordingClock(14_000, 0.75, 0.52);
      await new Promise((r) => setTimeout(r, 300));
    });
    expect(
      within(liveBar).getByLabelText("Elapsed recording duration")
    ).toHaveTextContent("00:15");
    expect(micMeter).toHaveAttribute("aria-valuenow", "75");
    expect(appMeter).toHaveAttribute("aria-valuenow", "52");

    // 2. Pause: Companion Seal becomes still and level meters drop to 0
    await user.click(within(liveBar).getByRole("button", { name: "Pause" }));
    expect(liveBar).toHaveTextContent("Paused");
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — idle" })
    ).not.toHaveClass("is-active");
    expect(
      within(liveBar).getByRole("meter", { name: "Mic audio level" })
    ).toHaveAttribute("aria-valuenow", "0");

    // 3. Resume: Companion Seal pulses again
    await user.click(within(liveBar).getByRole("button", { name: "Resume" }));
    expect(
      await screen.findByRole("img", {
        name: "Voice Harness companion seal — recording",
      })
    ).toHaveClass("is-active");

    // 4. Stop: hands finished 48 kHz `.opus` Capture directly into the archive and selects it
    await user.click(within(liveBar).getByRole("button", { name: "Stop" }));

    expect(
      within(leftPane).queryByRole("region", {
        name: "Live recording controls",
      })
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("img", { name: "Voice Harness companion seal — idle" })
    ).not.toHaveClass("is-active");

    expect(
      await screen.findByRole("heading", {
        name: "Wayland Dual-Track Architecture Sync",
      })
    ).toBeInTheDocument();
    expect(
      within(leftPane).getByRole("button", {
        name: /Wayland Dual-Track Architecture Sync/i,
      })
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Discord \+ Mic · Dual-track 48 kHz \(\.opus\)/i)
    ).toBeInTheDocument();
  });

  it("starts and stops single-mic Capture-Single recording via Ctrl+Shift+R global shortcut", async () => {
    const client = createInMemoryIpcClient();
    client.setMockDetectedStreams([]);
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    await act(async () => {
      fireEvent.keyDown(window, {
        key: "R",
        ctrlKey: true,
        shiftKey: true,
      });
    });

    expect(
      await screen.findByRole("img", {
        name: "Voice Harness companion seal — recording",
      })
    ).toHaveClass("is-active");

    await act(async () => {
      fireEvent.keyDown(window, {
        key: "R",
        ctrlKey: true,
        shiftKey: true,
      });
    });

    expect(
      await screen.findByRole("heading", { name: "Voice Note" })
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Default Mic · Mono 48 kHz \(\.opus\)/i)
    ).toBeInTheDocument();
  });
});
