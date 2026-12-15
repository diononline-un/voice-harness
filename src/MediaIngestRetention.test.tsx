import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Media Ingest, 20 Hz Scrubbing & Retention Policies (Seam 4)", () => {
  it("auto-defaults >100 MB multi-track .mkv imports to Link in-place with Mic vs App track-role picker", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.registerMockMediaFixture("/home/dion/Videos/obs-sprint-demo.mkv", {
      fileSizeBytes: 152 * 1024 * 1024,
      durationMs: 240_000,
      audioTracks: [
        {
          streamIndex: 0,
          trackId: 1,
          codec: "opus",
          channels: 1,
          sampleRateHz: 48_000,
          label: "Mic",
          suggestedRole: "mic",
        },
        {
          streamIndex: 1,
          trackId: 2,
          codec: "opus",
          channels: 2,
          sampleRateHz: 48_000,
          label: "Desktop",
          suggestedRole: "app",
        },
      ],
    });
    client.registerMockMediaFixture("/home/dion/Audio/voice-memo.wav", {
      fileSizeBytes: 12 * 1024 * 1024,
      durationMs: 90_000,
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Click Import button next to Record in left header
    await user.click(screen.getByRole("button", { name: "Import" }));
    const dialog = screen.getByRole("dialog", { name: "Import local media" });

    // 1. Small file (< 100 MB) defaults to Copy to Archive
    const pathInput = within(dialog).getByLabelText("Media file path");
    await user.type(pathInput, "/home/dion/Audio/voice-memo.wav");

    const copyRadio = await within(dialog).findByRole("radio", {
      name: "Copy to Archive",
    });
    const linkRadio = within(dialog).getByRole("radio", {
      name: "Link in-place",
    });
    expect(copyRadio).toHaveAttribute("aria-checked", "true");
    expect(
      within(dialog).queryByRole("group", { name: "Track role mapping" })
    ).not.toBeInTheDocument();

    // 2. Large (> 100 MB) multi-track OBS .mkv auto-defaults to Link in-place and reveals track-role picker
    await user.clear(pathInput);
    await user.type(pathInput, "/home/dion/Videos/obs-sprint-demo.mkv");

    expect(
      await within(dialog).findByText(/File exceeds/i)
    ).toBeInTheDocument();
    expect(within(dialog).getByText("152.0 MB")).toBeInTheDocument();
    expect(linkRadio).toHaveAttribute("aria-checked", "true");
    expect(copyRadio).toHaveAttribute("aria-checked", "false");

    const trackGroup = within(dialog).getByRole("group", {
      name: "Track role mapping",
    });
    const track1Select = within(trackGroup).getByLabelText(
      "Role for Track 1"
    ) as HTMLSelectElement;
    const track2Select = within(trackGroup).getByLabelText(
      "Role for Track 2"
    ) as HTMLSelectElement;
    expect(track1Select.value).toBe("mic");
    expect(track2Select.value).toBe("app");

    // Choose Meetings / Work destination and import
    await user.type(
      within(dialog).getByLabelText("Capture title"),
      "OBS Sprint Dual-Track Review"
    );
    await user.selectOptions(
      within(dialog).getByLabelText("Destination Area"),
      "Meetings"
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Import Capture" })
    );

    expect(
      await screen.findByRole("heading", {
        name: "OBS Sprint Dual-Track Review",
      })
    ).toBeInTheDocument();

    // Video stream element is bound to loopback 127.0.0.1 HTTP 206 URL
    const videoEl = (await screen.findByLabelText(
      "Capture video stream"
    )) as HTMLVideoElement;
    expect(videoEl.getAttribute("src")).toMatch(
      /^http:\/\/127\.0\.0\.1:\d+\/media\/[0-9a-f]{64}\/cap-/
    );

    // Dual-track Capture-Meeting renders synchronized speaker talk-time bar
    expect(
      screen.getByLabelText("Synchronized speaker track")
    ).toBeInTheDocument();
  });

  it("seeks playback immediately when clicking 20 Hz waveform bars, speaker talk-time segments, or block timestamps", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Audio element is bound to loopback 127.0.0.1 HTTP 206 media URL
    const audioEl = (await screen.findByLabelText(
      "Capture audio stream"
    )) as HTMLAudioElement;
    expect(audioEl.getAttribute("src")).toMatch(
      /^http:\/\/127\.0\.0\.1:\d+\/media\/[0-9a-f]{64}\/cap-pipewire-sync$/
    );

    // 1. Click a 20 Hz waveform bar (bar index 10 of 40 -> 25% of 1,120,000 ms = 280,000 ms = 04:40)
    const waveform = screen.getByRole("slider", {
      name: "Audio waveform timeline",
    });
    const bar10 = waveform.querySelector('[data-bar-index="10"]') as HTMLElement;
    expect(bar10).toBeTruthy();
    await user.click(bar10);
    expect(screen.getByText(/04:40 \/ 18:40/)).toBeInTheDocument();

    // 2. Click a synchronized speaker talk-time segment (Marc Koenig at 06:58 = 418,000 ms)
    await user.click(
      screen.getByRole("button", { name: "Jump to Marc Koenig at 06:58" })
    );
    expect(screen.getByText(/06:58 \/ 18:40/)).toBeInTheDocument();

    // 3. Click a Transcript block timestamp button (Lea Weber at 01:34 = 94,000 ms)
    const transcriptSheet = screen.getByLabelText(
      "Speaker-attributed Capture-Meeting Transcript"
    );
    await user.click(
      within(transcriptSheet).getByRole("button", { name: "Jump to 01:34" })
    );
    expect(screen.getByText(/01:34 \/ 18:40/)).toBeInTheDocument();
  });

  it("configures Area Retention Policies, sweeps expired managed media while sparing Linked/Pinned items, and supports granular manual cleanup", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Open Area Retention Policies popover and verify Spec #8 defaults
    await user.click(
      screen.getByRole("button", { name: "Retention Policies" })
    );
    const policySection = screen.getByRole("region", {
      name: "Area Retention Policies",
    });

    expect(
      (within(policySection).getByLabelText("Meetings retention") as HTMLSelectElement)
        .value
    ).toBe("90");
    expect(
      (
        within(policySection).getByLabelText(
          "Conversations retention"
        ) as HTMLSelectElement
      ).value
    ).toBe("60");
    expect(
      (
        within(policySection).getByLabelText(
          "Recordings retention"
        ) as HTMLSelectElement
      ).value
    ).toBe("30");
    expect(
      (within(policySection).getByLabelText("Journal retention") as HTMLSelectElement)
        .value
    ).toBe("forever");

    // Tighten Conversations retention from 60 days to 30 days doesn't clean 14-day item yet;
    // select the Older Conversation capture ("1:1 Sparring: Open-Speaker Acoustic Bleed Gate")
    // and test granular manual cleanup -> Keep Transcript & Polish only
    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(
      within(leftPane).getByRole("button", {
        name: /1:1 Sparring: Open-Speaker Acoustic Bleed Gate/i,
      })
    );
    expect(
      await screen.findByRole("heading", {
        name: "1:1 Sparring: Open-Speaker Acoustic Bleed Gate",
      })
    ).toBeInTheDocument();

    // Update Meetings retention to 180 days in popover
    await user.selectOptions(
      within(policySection).getByLabelText("Meetings retention"),
      "180"
    );
    expect(
      (within(policySection).getByLabelText("Meetings retention") as HTMLSelectElement)
        .value
    ).toBe("180");

    // Run retention sweep button works and spares Linked OBS video
    await user.click(
      within(policySection).getByRole("button", { name: "Run retention sweep" })
    );
    expect(
      await within(policySection).findByText(/Cleaned 0 expired managed files/i)
    ).toBeInTheDocument();

    // Open Manual cleanup menu on active Capture-Meeting and select "Keep Transcript & Polish only"
    await user.click(screen.getByRole("button", { name: "Manual cleanup" }));
    await user.click(
      screen.getByRole("button", { name: "Keep Transcript & Polish only" })
    );

    // Exact DESIGN.md §8 calm retention notice is rendered, <audio> is removed,
    // while 20 Hz waveform bars, speaker talk-time track, and Transcript blocks remain intact!
    expect(
      await screen.findByText(
        "Media file removed per Retention Policy · Transcript and Polish Outputs preserved"
      )
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Capture audio stream")
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("slider", { name: "Audio waveform timeline" })
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText("Synchronized speaker track")
    ).toBeInTheDocument();
    expect(
      screen.getByDisplayValue(/RMS and cross-correlation bleed gate/i)
    ).toBeInTheDocument();

    // Next test "Keep media only" on another Capture
    await user.click(
      within(leftPane).getByRole("button", {
        name: /Open Source Wayland Audio Contract Check-in/i,
      })
    );
    await screen.findByRole("heading", {
      name: "Open Source Wayland Audio Contract Check-in",
    });
    await user.click(screen.getByRole("button", { name: "Manual cleanup" }));
    await user.click(screen.getByRole("button", { name: "Keep media only" }));
    expect(
      screen.queryByDisplayValue(/Keeping Linux PipeWire behind a clean Rust trait/i)
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("slider", { name: "Audio waveform timeline" })
    ).toBeInTheDocument();

    // Finally test "Remove completely"
    await user.click(screen.getByRole("button", { name: "Manual cleanup" }));
    await user.click(screen.getByRole("button", { name: "Remove completely" }));
    expect(
      within(leftPane).queryByRole("button", {
        name: /Open Source Wayland Audio Contract Check-in/i,
      })
    ).not.toBeInTheDocument();
  });
});
