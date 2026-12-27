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
  it("renders calm Home Launcher with brand logo & direct Record Meeting + Dictate pills and slides into resizable 2-column workspace", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} />);

    expect(await screen.findByRole("heading", { name: "Voice Harness" })).toBeInTheDocument();
    expect(container.querySelector(".vh-logo-mark")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Record Meeting/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Dictate/i })).toBeInTheDocument();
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

  it("supports Files (custom Obsidian folders, no empty General clutter), Projects, Persons, and Topics views", async () => {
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

    // Persons view is hydrated immediately from unified Hub / speakers
    await user.click(within(sidebar).getByRole("tab", { name: "Persons" }));
    expect(await within(sidebar).findByText("Lea Weber")).toBeInTheDocument();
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

  it("starts and stops Dictate in one click with live in-app banner and transcribes into Notes", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: /^Dictate$/i }));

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
    expect(screen.getAllByRole("button", { name: /Record Meeting/i }).length).toBeGreaterThan(0);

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

  it("supports Calendar & Notes Split View, Audio Device Picker, Retention Policy UI, Google/Outlook calendars, and Notion connection test", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    await screen.findByRole("main", { name: "Workspace content" });

    // Switch to Calendar & Notes Split View
    await user.click(screen.getByRole("button", { name: "Split" }));
    expect(await screen.findByRole("region", { name: "Calendar" })).toHaveClass(
      "is-compact"
    );
    expect(
      screen.getByRole("separator", { name: "Resize calendar and notes split" })
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Recording metadata")).toBeInTheDocument();

    // Open Settings -> Audio, Storage & Look -> Microphone Picker & Retention Policy UI
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

    await user.click(
      within(dialog).getByRole("button", { name: "Audio, Storage & Look" })
    );
    const micTrigger = await within(dialog).findByRole("button", {
      name: "Microphone input device",
    });
    await user.click(micTrigger);
    await user.click(
      await within(dialog).findByRole("option", { name: /Shure MV7 USB Microphone/i })
    );
    expect(
      await within(dialog).findByText(/Microphone input updated/i)
    ).toBeInTheDocument();

    // Retention Policy UI: update Meetings retention & run cleanup sweep
    const retSection = within(dialog).getByLabelText("Audio retention policies");
    const meetingsSelect = within(retSection).getByRole("button", {
      name: "Retention window for Meetings",
    });
    await user.click(meetingsSelect);
    await user.click(
      await within(retSection).findByRole("option", { name: "30 days" })
    );
    expect(
      await within(dialog).findByText(/Meetings retention updated/i)
    ).toBeInTheDocument();

    await user.click(
      within(retSection).getByRole("button", { name: "Run Cleanup Sweep" })
    );
    expect(
      await within(dialog).findByText(/Cleaned \d+ audio|No expired audio files to clean up/i)
    ).toBeInTheDocument();

    // Calendars tab: connect Google Calendar OAuth API & Outlook Graph API
    await user.click(within(dialog).getByRole("button", { name: "Calendars" }));
    const googleGroup = within(dialog).getByRole("group", {
      name: "Google Calendar connection mode",
    });
    await user.click(within(googleGroup).getByRole("button", { name: "OAuth API" }));
    await user.type(
      within(dialog).getByLabelText("Google Calendar credentials or ICS URL"),
      "ya29_test_google_token"
    );
    await user.click(within(dialog).getByRole("button", { name: "Connect Google" }));
    expect(
      await within(dialog).findByText(/Google Calendar API connected/i)
    ).toBeInTheDocument();

    const outlookGroup = within(dialog).getByRole("group", {
      name: "Outlook Calendar connection mode",
    });
    await user.click(within(outlookGroup).getByRole("button", { name: "Graph API" }));
    await user.type(
      within(dialog).getByLabelText("Outlook Calendar credentials or ICS URL"),
      "msgraph_test_outlook_token"
    );
    await user.click(within(dialog).getByRole("button", { name: "Connect Outlook" }));
    expect(
      await within(dialog).findByText(/Outlook Calendar Graph API connected/i)
    ).toBeInTheDocument();

    // Notion Test Connection
    await user.click(
      within(dialog).getByRole("button", { name: "Notion & Connectors" })
    );
    await user.type(
      within(dialog).getByLabelText("Notion target ID"),
      "0123456789abcdef0123456789abcdef"
    );
    await user.type(
      within(dialog).getByLabelText("Notion API token"),
      "ntn_verify_key"
    );
    await user.click(within(dialog).getByRole("button", { name: "Save Notion" }));
    await user.click(
      await within(dialog).findByRole("button", { name: "Test Connection" })
    );
    expect(
      await within(dialog).findByText(/Connected to Voice Harness Inbox/i)
    ).toBeInTheDocument();
  });

  it("supports v1.4/v1.5 Unified Projects & Persons Hub, Daily Scrub, Blurred Private Notes firewall, Client Recap + Pseudonymizer, Local LLM, and Always-On Listener settings", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });

    // 1. Projects tab: create project & open HubDetailPanel
    await user.click(within(sidebar).getByRole("tab", { name: "Projects" }));
    await user.click(within(sidebar).getByRole("button", { name: "+ Project" }));
    await user.type(
      within(sidebar).getByPlaceholderText(/Project \/ topic cluster/i),
      "Kunde Nordwind"
    );
    await user.click(within(sidebar).getByRole("button", { name: "Save" }));

    const hubCard = await screen.findByLabelText("Project Kunde Nordwind");
    expect(hubCard).toBeInTheDocument();
    await user.type(
      within(hubCard).getByLabelText("New commitment text"),
      "Send architecture proposal"
    );
    await user.click(within(hubCard).getByRole("button", { name: "Add" }));
    expect(
      await within(hubCard).findByText("Send architecture proposal")
    ).toBeInTheDocument();

    // 2. Blurred Private Notes + Firewalled Client Recap & PII Pseudonymizer
    const privateArea = screen.getByLabelText("Private scratchpad notes");
    expect(privateArea).toHaveClass("is-blurred");
    await user.click(privateArea);
    expect(privateArea).not.toHaveClass("is-blurred");
    await user.type(privateArea, "TOP_SECRET_MARGIN_42PCT");
    await user.click(screen.getByRole("button", { name: "Save Private Note" }));

    await user.click(screen.getByRole("button", { name: /Client Recap/i }));
    const recapDialog = await screen.findByRole("dialog", { name: "Client Recap" });
    expect(
      within(recapDialog).getByText(/Private Notes Excluded/i)
    ).toBeInTheDocument();
    const recapBody = within(recapDialog).getByLabelText("Recap body") as HTMLTextAreaElement;
    expect(recapBody.value).not.toContain("TOP_SECRET_MARGIN_42PCT");

    // Switch to Pseudonymized Transcript (Claude / MCP) tab
    await user.click(
      within(recapDialog).getByRole("button", { name: /Pseudonymized Transcript/i })
    );
    const pseudoBox = (await within(recapDialog).findByLabelText(
      "Pseudonymized transcript"
    )) as HTMLTextAreaElement;
    await waitFor(() => {
      expect(pseudoBox.value).toContain("[PERSON_1]");
    });
    await user.click(within(recapDialog).getByRole("button", { name: "Close Client Recap" }));

    // 3. Daily Scrub view: Morning Brief, Due Today, Defer action
    await user.click(screen.getByRole("button", { name: /Daily Scrub/i }));
    const scrubRegion = await screen.findByRole("region", { name: "Daily Scrub" });
    expect(
      within(scrubRegion).getByText(/Due Today & Overdue/i)
    ).toBeInTheDocument();
    const deferButtons = within(scrubRegion).getAllByRole("button", { name: "Defer" });
    await user.click(deferButtons[0]);
    expect(await screen.findByText(/Commitment deferred/i)).toBeInTheDocument();

    // 4. Settings -> Local Polishing LLM preset & Always-On Call Listener mode (zero native <select>)
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

    const localLlmSection = within(dialog).getByLabelText("Local polishing LLM engine");
    await user.click(
      within(localLlmSection).getByRole("button", {
        name: "Install Local AI Engine",
      })
    );
    expect(
      await within(dialog).findByText(/Local AI engine \(llama-server\) installed/i)
    ).toBeInTheDocument();

    await user.click(
      within(dialog).getByRole("button", { name: "Audio, Storage & Look" })
    );
    const listenerSection = within(dialog).getByLabelText("Always-on call listener");
    await user.click(
      within(listenerSection).getByRole("button", { name: "Auto-Record" })
    );
    expect(
      await within(dialog).findByText(/Call listener set to Auto-Record/i)
    ).toBeInTheDocument();
  });

  it("supports v1.6 3-Mode Setup, 1-Click Local AI Model Download, GitHub Context, Updates, Review Mode, Rituals + Calendar Push, and Voicey Companion", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} initialView="notes" />);

    await screen.findByRole("complementary", { name: "Library navigation" });

    // 1. Settings -> 3-Mode Setup Profile, Cloud STT fallback, 1-Click Muse Glimmer download
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

    const profileSection = within(dialog).getByLabelText("Processing mode profile");
    await user.click(
      within(profileSection).getByRole("button", { name: /Cloud API \(Low-RAM\)/i })
    );
    expect(
      await within(dialog).findByLabelText("Cloud speech-to-text configuration")
    ).toBeInTheDocument();

    // Switch back to 100% Local and download Meta Muse Glimmer 1.5 (30B)
    await user.click(
      within(profileSection).getByRole("button", { name: /100% Local/i })
    );
    const localLlmCard = within(dialog).getByLabelText("Local polishing LLM engine");
    expect(
      within(localLlmCard).getByText("Meta Muse Glimmer 1.5 (30B)")
    ).toBeInTheDocument();
    expect(
      within(localLlmCard).getByText("Gemma 4 E4B Instruct")
    ).toBeInTheDocument();
    const dlBtns = within(localLlmCard).getAllByRole("button", { name: "Download" });
    await user.click(dlBtns[0]);
    expect(
      await within(dialog).findByText(/Downloaded Gemma 4 E4B Instruct/i)
    ).toBeInTheDocument();

    // 2. Connectors -> GitHub Repository Context (Link & Sync)
    await user.click(
      within(dialog).getByRole("button", { name: "Notion & Connectors" })
    );
    const ghCard = within(dialog).getByLabelText("GitHub repository context");
    expect(within(ghCard).getByText("diononline-un/heroflow-skills")).toBeInTheDocument();
    await user.type(
      within(ghCard).getByLabelText("GitHub repository slug"),
      "acme/voice-api"
    );
    await user.click(within(ghCard).getByRole("button", { name: "Link Repo" }));
    expect(await within(ghCard).findByText("acme/voice-api")).toBeInTheDocument();

    // 3. Appearance -> Voicey Companion & App Updates (GitHub Releases)
    await user.click(
      within(dialog).getByRole("button", { name: "Audio, Storage & Look" })
    );
    const voiceyCard = within(dialog).getByLabelText("Voicey floating companion");
    expect(within(voiceyCard).getByText(/open-floating true/i)).toBeInTheDocument();

    const updatesCard = within(dialog).getByLabelText(
      "App updates and GitHub releases"
    );
    await user.click(
      within(updatesCard).getByRole("button", { name: "Check for Updates" })
    );
    expect(
      await within(updatesCard).findByText(/Voice Harness v1\.6\.0/i)
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Close settings" }));

    // 4. Personal Review Mode (Mon/Fri audit, filler words, tone mirror)
    await user.click(screen.getByRole("button", { name: /^Review$/i }));
    const reviewRegion = await screen.findByRole("region", {
      name: "Personal Review",
    });
    expect(
      within(reviewRegion).getByText(/Private Speech & Clarity Check/i)
    ).toBeInTheDocument();
    expect(
      within(reviewRegion).getAllByText(/eigentlich/i).length
    ).toBeGreaterThan(0);
    expect(
      within(reviewRegion).getByText(/Private Energy & Tone Mirror/i)
    ).toBeInTheDocument();

    // 5. Morning Braindump Ritual Modal -> extract commitments -> Push to Calendar
    await user.click(
      within(reviewRegion).getByRole("button", { name: /Morning Dump/i })
    );
    const ritualDialog = await screen.findByRole("dialog", {
      name: "Daily Rituals",
    });
    await user.type(
      within(ritualDialog).getByLabelText("Braindump text"),
      "- Message Bob about Heroflow PR 555\n- Review PipeWire latency numbers"
    );
    await user.click(
      within(ritualDialog).getByRole("button", {
        name: /Extract Commitments & Close Loops/i,
      })
    );
    expect(
      (
        await within(ritualDialog).findAllByText(
          /Message Bob about Heroflow PR 555/i
        )
      ).length
    ).toBeGreaterThan(0);
    const calPushBtns = within(ritualDialog).getAllByRole("button", {
      name: /Push to Calendar/i,
    });
    await user.click(calPushBtns[0]);
    expect(
      await within(ritualDialog).findByText(/Generated \.ics calendar reminder/i)
    ).toBeInTheDocument();
    await user.click(
      within(ritualDialog).getByRole("button", { name: "Close Daily Rituals" })
    );

    // 6. Voicey Floating Companion -> scan & surface Heroflow Skills PR 555
    const voiceyOrb = screen.getByRole("button", {
      name: /Toggle Voicey assistant/i,
    });
    if (voiceyOrb.getAttribute("aria-expanded") !== "true") {
      await user.click(voiceyOrb);
    }
    const voiceyPanel = await screen.findByRole("region", {
      name: /Voicey context suggestions/i,
    });
    const scanBtn = within(voiceyPanel).queryByRole("button", {
      name: /Check Context/i,
    });
    if (scanBtn) {
      await user.click(scanBtn);
    }
    expect(
      (await within(voiceyPanel).findAllByText(/heroflow-skills/i)).length
    ).toBeGreaterThan(0);
  });
});
