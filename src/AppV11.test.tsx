import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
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
    await user.click(
      within(sidebar).getByRole("button", { name: /^(Save|Add)$/i })
    );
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

    await user.click(within(dialog).getByRole("button", { name: "Connectors" }));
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
      within(dialog).getByRole("button", { name: "Audio & Look" })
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
      within(dialog).getByRole("button", { name: "Connectors" })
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
    await user.click(
      within(sidebar).getByRole("button", { name: /^(Save|Add)$/i })
    );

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

    // 2. Blurred Private Notes (inside Private lens) + Firewalled Client Recap & PII Pseudonymizer
    await user.click(screen.getByRole("tab", { name: /Private/i }));
    const privateArea = await screen.findByLabelText("Private scratchpad notes");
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

    // Switch to PII-Safe Transcript (MCP / Claude) tab
    await user.click(
      within(recapDialog).getByRole("button", { name: /PII-Safe Transcript|Pseudonymized Transcript/i })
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
        name: "Install Engine",
      })
    );
    expect(
      await within(dialog).findByText(/Local AI engine \(llama-server\) installed/i)
    ).toBeInTheDocument();

    await user.click(
      within(dialog).getByRole("button", { name: "Audio & Look" })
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
      within(profileSection).getByRole("button", { name: /Cloud API/i })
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
      within(dialog).getByRole("button", { name: "Connectors" })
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
      within(dialog).getByRole("button", { name: "Audio & Look" })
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
      await within(updatesCard).findByText(/Voice Harness v\d+\.\d+\.\d+/i)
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
      name: /Scan|Check Context/i,
    });
    if (scanBtn) {
      await user.click(scanBtn);
    }
    expect(
      (await within(voiceyPanel).findAllByText(/heroflow-skills/i)).length
    ).toBeGreaterThan(0);
  });

  it("supports v1.7 Calm Lens Bar switching, Hybrid My Notes saving, Polish Profile GlassSelect & Enhance, Smart Copy menu, and zero native <select>", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} initialView="notes" />);

    const lensBar = await screen.findByRole("tablist", {
      name: "Note view lenses",
    });
    expect(within(lensBar).getByRole("tab", { name: /Notes/i })).toBeInTheDocument();
    expect(within(lensBar).getByRole("tab", { name: /Transcript/i })).toBeInTheDocument();
    expect(within(lensBar).getByRole("tab", { name: /Private/i })).toBeInTheDocument();

    // Switch to Notes lens, jot Hybrid My Notes, switch Polish Profile via GlassSelect, and Enhance
    await user.click(within(lensBar).getByRole("tab", { name: /Notes/i }));
    const myNotes = await screen.findByLabelText("My meeting notes");
    await user.clear(myNotes);
    await user.type(myNotes, "- Confirm PipeWire latency budget");
    await user.tab();

    const profileTrigger = await screen.findByRole("button", {
      name: "Polish profile",
    });
    await user.click(profileTrigger);
    const options = await screen.findAllByRole("option");
    expect(options.length).toBeGreaterThan(0);
    await user.click(options[options.length - 1]);

    await user.click(
      screen.getByRole("button", { name: /^(Enhance|Re-enhance)$/i })
    );
    expect(await screen.findByLabelText("Enhanced notes sheet")).toBeInTheDocument();

    // Smart Copy dropdown popover (zero native <select>)
    await user.click(screen.getByRole("button", { name: "Copy format options" }));
    const copyMenu = await screen.findByRole("menu", { name: "Copy format menu" });
    expect(within(copyMenu).getByRole("menuitem", { name: "Copy Notes" })).toBeInTheDocument();
    expect(within(copyMenu).getByRole("menuitem", { name: "Copy Transcript" })).toBeInTheDocument();
    expect(within(copyMenu).getByRole("menuitem", { name: "Copy All" })).toBeInTheDocument();
    await user.click(within(copyMenu).getByRole("menuitem", { name: "Copy Notes" }));

    // Private notes textarea takes 0 px (not mounted) while on Notes or Transcript
    expect(screen.queryByLabelText("Private scratchpad notes")).not.toBeInTheDocument();
    await user.click(within(lensBar).getByRole("tab", { name: /Transcript/i }));
    expect(screen.queryByLabelText("Private scratchpad notes")).not.toBeInTheDocument();

    await user.click(within(lensBar).getByRole("tab", { name: /Private/i }));
    expect(await screen.findByLabelText("Private scratchpad notes")).toBeInTheDocument();

    expect(container.querySelector("select")).toBeNull();
  });

  it("opens in-note Ctrl+F transcript find pill, filters matches, steps matches, and closes cleanly", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} initialView="notes" />);

    await screen.findByRole("tablist", { name: "Note view lenses" });

    // Trigger Ctrl+F shortcut -> switches to Transcript lens and opens Find pill
    await user.keyboard("{Control>}f{/Control}");
    const findRegion = await screen.findByRole("search", {
      name: "Find in transcript",
    });
    const findInput = within(findRegion).getByLabelText("Search transcript text");
    await user.type(findInput, "a");

    await waitFor(() => {
      const countText = findRegion.textContent ?? "";
      expect(countText).toMatch(/1 \/ [1-9]\d*/);
    });
    expect(container.querySelector(".vh-transcript-block.is-find-active")).toBeInTheDocument();

    // Step to next match and back
    await user.click(within(findRegion).getByRole("button", { name: "Next match" }));
    await user.click(within(findRegion).getByRole("button", { name: "Previous match" }));

    // Close find pill with circular close button
    await user.click(
      within(findRegion).getByRole("button", { name: "Close transcript find" })
    );
    expect(
      screen.queryByRole("search", { name: "Find in transcript" })
    ).not.toBeInTheDocument();
  });

  it("toggles live recording Pause / Resume cleanly on the unified live strip", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: /Record Meeting/i }));

    const pauseBtn = await screen.findByRole("button", { name: /^Pause$/i });
    expect(pauseBtn).toHaveAttribute("aria-pressed", "false");

    await user.click(pauseBtn);
    const resumeBtn = await screen.findByRole("button", { name: /^Resume$/i });
    expect(resumeBtn).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(/Paused Meeting/i)).toBeInTheDocument();

    await user.click(resumeBtn);
    expect(await screen.findByRole("button", { name: /^Pause$/i })).toHaveAttribute(
      "aria-pressed",
      "false"
    );

    await user.click(
      screen.getByRole("button", { name: /Finish & Transcribe/i })
    );
    await waitFor(() => {
      expect(
        screen.queryByRole("button", { name: /Finish & Transcribe/i })
      ).not.toBeInTheDocument();
    });
  });

  it("renders Settings Skills tab (Mine Patterns, Draft Proposals, Approve to Active), Dock Update badge & Update & Relaunch with zero native <select>", async () => {
    const user = userEvent.setup();
    const baseClient = createInMemoryIpcClient();
    const client = {
      ...baseClient,
      checkForAppUpdate: async () => ({
        currentVersion: "1.7.0",
        latestVersion: "1.8.0",
        updateAvailable: true,
        releaseName: "Voice Harness v1.8.0",
        releaseUrl:
          "https://github.com/diononline-un/voice-harness/releases/tag/v1.8.0",
        releaseNotes: "Local speedups and Wayland polish.",
        publishedAt: "2026-12-27T00:00:00Z",
        installChannel: "app_image" as const,
        assetName: "VoiceHarness_1.8.0_amd64.AppImage",
        assetDownloadUrl:
          "https://github.com/diononline-un/voice-harness/releases/download/v1.8.0/VoiceHarness_1.8.0_amd64.AppImage",
        assetSizeBytes: 58_400_000,
        linuxUpdateCommand: "echo update",
        checkedAt: "2026-12-27T00:00:00Z",
      }),
    };

    const { container } = render(<App client={client} initialView="notes" />);

    // Calm Dock Update badge appears after quiet startup check
    const updateBadge = await screen.findByRole("button", {
      name: /Update v1\.8\.0 available/i,
    });
    expect(updateBadge).toBeInTheDocument();
    await user.click(updateBadge);

    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

    // Update & Relaunch control is rendered inside App Updates card
    const updatesCard = within(dialog).getByLabelText(
      "App updates and GitHub releases"
    );
    const applyBtn = await within(updatesCard).findByRole("button", {
      name: "Update & Relaunch",
    });
    expect(applyBtn).toBeInTheDocument();
    await user.click(applyBtn);
    expect(
      await within(updatesCard).findByText(/Applied v1\.8\.0 in place/i)
    ).toBeInTheDocument();

    // Switch to Skills tab -> Mine Patterns Now -> Draft Proposals -> Approve into Active
    await user.click(within(dialog).getByRole("button", { name: /^Skills/i }));
    expect(dialog.querySelector("select")).toBeNull();

    await user.click(
      await within(dialog).findByRole("button", { name: "Mine Patterns Now" })
    );
    const draftsCard = await within(dialog).findByLabelText(
      "Draft skill proposals"
    );
    expect(
      within(draftsCard).getByText(/Mined Architecture & Sync Playbook/i)
    ).toBeInTheDocument();

    const approveButtons = within(draftsCard).getAllByRole("button", {
      name: "Approve",
    });
    expect(approveButtons.length).toBeGreaterThanOrEqual(1);
    await user.click(approveButtons[0]);

    const libraryCard = within(dialog).getByLabelText("Skills library");
    await waitFor(() => {
      expect(
        within(libraryCard).getByText(/Mined Architecture & Sync Playbook/i)
      ).toBeInTheDocument();
    });
    expect(container.querySelector("select")).toBeNull();
  });

  it("switches CPU <-> Vulkan GPU cleanly without sticking and persists Auto-detect (Multilingual) as auto", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const selectSpy = vi.spyOn(client, "setWorkspaceTranscriptionSelection");
    const warmupSpy = vi.spyOn(client, "warmupTranscriptionModel");

    render(<App client={client} initialView="notes" />);
    await screen.findByRole("complementary", { name: "Library navigation" });

    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(dialog.querySelector("select")).toBeNull();

    const computeGroup = within(dialog).getByRole("group", {
      name: "Compute target",
    });
    const cpuBtn = within(computeGroup).getByRole("button", { name: "CPU" });
    const vulkanBtn = within(computeGroup).getByRole("button", {
      name: "Vulkan GPU",
    });

    // Starts on CPU (not falsely stuck on Vulkan even if loadedBackend reports Vulkan0)
    await waitFor(() => {
      expect(cpuBtn).toHaveClass("is-active");
      expect(vulkanBtn).not.toHaveClass("is-active");
    });

    const warmupsBefore = warmupSpy.mock.calls.length;

    // Switch CPU -> Vulkan GPU
    await user.click(vulkanBtn);
    await waitFor(() => {
      expect(vulkanBtn).toHaveClass("is-active");
      expect(cpuBtn).not.toHaveClass("is-active");
    });
    expect(selectSpy).toHaveBeenLastCalledWith(
      expect.any(String),
      expect.objectContaining({ computeTarget: "vulkan" })
    );
    expect(warmupSpy.mock.calls.length).toBeGreaterThan(warmupsBefore);

    // Switch Vulkan GPU -> CPU (must NOT remain stuck on Vulkan)
    await user.click(cpuBtn);
    await waitFor(() => {
      expect(cpuBtn).toHaveClass("is-active");
      expect(vulkanBtn).not.toHaveClass("is-active");
    });
    expect(selectSpy).toHaveBeenLastCalledWith(
      expect.any(String),
      expect.objectContaining({ computeTarget: "cpu_only" })
    );

    // Switch Speech Language to English, then back to Auto-detect (Multilingual)
    const langTrigger = within(dialog).getByRole("button", {
      name: "Primary speech language",
    });
    await user.click(langTrigger);
    await user.click(
      await within(dialog).findByRole("option", { name: "English" })
    );
    await waitFor(() => {
      expect(langTrigger).toHaveTextContent(/English/i);
    });

    await user.click(langTrigger);
    await user.click(
      await within(dialog).findByRole("option", {
        name: "Auto-detect (Multilingual)",
      })
    );
    await waitFor(() => {
      expect(langTrigger).toHaveTextContent(/Auto-detect \(Multilingual\)/i);
    });
    expect(selectSpy).toHaveBeenLastCalledWith(
      expect.any(String),
      expect.objectContaining({ languageHint: null })
    );

    // Subsequent compute toggle must preserve Auto-detect (languageHint: null)
    await user.click(vulkanBtn);
    await waitFor(() => {
      expect(vulkanBtn).toHaveClass("is-active");
    });
    expect(langTrigger).toHaveTextContent(/Auto-detect \(Multilingual\)/i);
    expect(selectSpy).toHaveBeenLastCalledWith(
      expect.any(String),
      expect.objectContaining({ computeTarget: "vulkan", languageHint: null })
    );
  });

  it("supports Harness Memory UI in Skills -> Memory sub-tab (confirm/ignore cards, vocabulary + self-heal, project context) with zero native <select>", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const boot = await client.bootstrapWorkbench();
    await client.upsertHarnessVocab({
      workspaceId: boot.activeWorkspaceId,
      wrongVariant: "way land",
      canonicalTerm: "Wayland",
      status: "pending_card",
    });
    await client.upsertHarnessVocab({
      workspaceId: boot.activeWorkspaceId,
      wrongVariant: "kuber netes",
      canonicalTerm: "Kubernetes",
      status: "pending_card",
    });

    const { container } = render(<App client={client} initialView="notes" />);
    await screen.findByRole("complementary", { name: "Library navigation" });

    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(dialog).getByRole("button", { name: /^Skills/i }));
    await user.click(within(dialog).getByRole("tab", { name: /^Memory/i }));
    expect(dialog.querySelector("select")).toBeNull();

    // 1. Confirm & Ignore Pending Memory Cards
    const cardsCard = await within(dialog).findByLabelText(
      "Pending memory cards"
    );
    expect(within(cardsCard).getByText("way land")).toBeInTheDocument();
    expect(within(cardsCard).getByText("kuber netes")).toBeInTheDocument();

    const waylandCardEl = within(cardsCard)
      .getByText("way land")
      .closest(".vh-skill-card") as HTMLElement;
    await user.click(
      within(waylandCardEl).getByRole("button", { name: "Confirm & Heal" })
    );
    await waitFor(() => {
      expect(within(cardsCard).queryByText("way land")).not.toBeInTheDocument();
    });

    const vocabCard = within(dialog).getByLabelText("Workspace vocabulary");
    expect(within(vocabCard).getByText(/way land → Wayland/)).toBeInTheDocument();

    const k8sCardEl = within(cardsCard)
      .getByText("kuber netes")
      .closest(".vh-skill-card") as HTMLElement;
    await user.click(within(k8sCardEl).getByRole("button", { name: "Ignore" }));
    await waitFor(() => {
      expect(
        within(cardsCard).queryByText("kuber netes")
      ).not.toBeInTheDocument();
    });

    // 2. Add Vocabulary term & run 1-Click Self-Heal
    await user.type(
      within(vocabCard).getByLabelText("Wrong variant"),
      "quickshell"
    );
    await user.type(
      within(vocabCard).getByLabelText("Canonical term"),
      "Quickshell"
    );
    await user.click(
      within(vocabCard).getByRole("button", { name: "Add Term" })
    );
    const addedVocabRow = (
      await within(vocabCard).findByText(/quickshell → Quickshell/)
    ).closest(".vh-model-row") as HTMLElement;
    await user.click(
      within(addedVocabRow).getByRole("button", { name: "1-Click Self-Heal" })
    );
    expect(
      await within(dialog).findByText(/Healed \d+ occurrence|No unhealed matches found/i)
    ).toBeInTheDocument();

    // 3. Link a Project Context source via GlassSelect (zero native <select>)
    const ctxCard = within(dialog).getByLabelText("Linked project context");
    await user.click(
      within(ctxCard).getByRole("button", { name: "Context source type" })
    );
    await user.click(
      await within(ctxCard).findByRole("option", { name: "Note" })
    );
    await user.type(
      within(ctxCard).getByLabelText("Context source label"),
      "Architecture Brief"
    );
    await user.type(
      within(ctxCard).getByLabelText("Context note content"),
      "PipeWire null-audio-sink architecture reference"
    );
    await user.click(
      within(ctxCard).getByRole("button", { name: "Add Context" })
    );
    expect(
      await within(ctxCard).findByText("Architecture Brief")
    ).toBeInTheDocument();
    expect(container.querySelector("select")).toBeNull();
  });

  it("debounces transcript typing without killing audio playback or losing characters", async () => {
    const playSpy = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pauseSpy = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => {});
    try {
      const user = userEvent.setup();
      const client = createInMemoryIpcClient();
      const updateBlockSpy = vi.spyOn(client, "updateTranscriptBlockText");
      const getDetailSpy = vi.spyOn(client, "getCaptureDetail");

      render(<App client={client} initialView="notes" />);

      const lensBar = await screen.findByRole("tablist", {
        name: "Note view lenses",
      });
      await waitFor(() => {
        expect(screen.getByRole("button", { name: "Play" })).toBeEnabled();
      });

      // Start audio playback
      await user.click(screen.getByRole("button", { name: "Play" }));
      expect(
        await screen.findByRole("button", { name: "Pause" })
      ).toBeInTheDocument();

      // Switch to Transcript lens and type continuously into the first block
      await user.click(within(lensBar).getByRole("tab", { name: /Transcript/i }));
      const firstBlock = (
        await screen.findAllByLabelText(/Spoken turn by/i)
      )[0] as HTMLTextAreaElement;
      const detailCallsBefore = getDetailSpy.mock.calls.length;

      await user.click(firstBlock);
      await user.type(firstBlock, " verified");

      // Optimistic local state preserves every character and never kills playback
      expect(firstBlock.value).toMatch(/ verified$/);
      expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
      expect(updateBlockSpy.mock.calls.length).toBeLessThan(9);

      // Blur flushes debounced save without calling openCapture / getCaptureDetail
      await user.tab();
      await waitFor(() => {
        expect(updateBlockSpy).toHaveBeenCalled();
      });
      const lastSavedText =
        updateBlockSpy.mock.calls[updateBlockSpy.mock.calls.length - 1][1];
      expect(lastSavedText).toMatch(/ verified$/);
      expect(getDetailSpy.mock.calls.length).toBe(detailCallsBefore);
      expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
    } finally {
      playSpy.mockRestore();
      pauseSpy.mockRestore();
    }
  });

  it("supports v1.8 Editable CRM/Project Hub (+ Project, inline edit Project/Person, Refresh Brief, and Note-header Project link chip) with zero native <select>", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} initialView="notes" />);

    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });

    // 1. Quick-create a project via + Project in Sidebar
    await user.click(within(sidebar).getByRole("tab", { name: "Projects" }));
    await user.click(within(sidebar).getByRole("button", { name: "+ Project" }));
    await user.type(
      within(sidebar).getByLabelText("New project name"),
      "Atlas Platform"
    );
    await user.click(within(sidebar).getByRole("button", { name: "Add" }));

    const projectCard = await screen.findByLabelText("Project Atlas Platform");
    expect(projectCard).toBeInTheDocument();

    // 2. Inline edit Project status (GlassSelect) and description
    await user.click(within(projectCard).getByRole("button", { name: "Edit" }));
    expect(container.querySelector("select")).toBeNull();
    await user.click(
      within(projectCard).getByRole("button", { name: "Project status" })
    );
    await user.click(
      await within(projectCard).findByRole("option", { name: "At risk" })
    );
    await user.type(
      within(projectCard).getByLabelText("Description"),
      "Core Wayland voice pipeline"
    );
    await user.click(within(projectCard).getByRole("button", { name: "Save" }));

    expect(
      await within(projectCard).findByText("Core Wayland voice pipeline")
    ).toBeInTheDocument();
    expect(within(projectCard).getByText("At risk")).toBeInTheDocument();

    // 3. Link active note to Atlas Platform from Note header Project GlassSelect
    const projectSelectTrigger = await screen.findByRole("button", {
      name: "Link note to project",
    });
    await user.click(projectSelectTrigger);
    await user.click(
      await screen.findByRole("option", { name: "Atlas Platform" })
    );
    await waitFor(() => {
      expect(projectSelectTrigger).toHaveTextContent("Atlas Platform");
    });

    // 4. Refresh Brief aggregates status and linked notes
    await user.click(
      within(projectCard).getByRole("button", { name: "Refresh Brief" })
    );
    expect(
      await within(projectCard).findByText(/Status: at_risk/i)
    ).toBeInTheDocument();

    // 5. Quick-create & inline edit a Person in Persons tab
    await user.click(within(sidebar).getByRole("tab", { name: "Persons" }));
    await user.click(within(sidebar).getByRole("button", { name: "+ Person" }));
    await user.type(
      within(sidebar).getByLabelText("New person name"),
      "Elena Voss"
    );
    await user.click(within(sidebar).getByRole("button", { name: "Add" }));

    const personCard = await screen.findByLabelText("Person Elena Voss");
    await user.click(within(personCard).getByRole("button", { name: "Edit" }));
    await user.type(
      within(personCard).getByLabelText("Role / Org"),
      "Staff Architect · Acme"
    );
    await user.type(
      within(personCard).getByLabelText("Email"),
      "elena@acme.dev"
    );
    await user.click(within(personCard).getByRole("button", { name: "Save" }));

    expect(
      await within(personCard).findByText(
        /Staff Architect · Acme · elena@acme\.dev/i
      )
    ).toBeInTheDocument();
    expect(container.querySelector("select")).toBeNull();
  });

  it("shows a 6-second Undo toast on note deletion and restores the note immediately on Undo", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const deleteSpy = vi.spyOn(client, "deleteCapture");
    render(<App client={client} initialView="notes" />);

    await screen.findByLabelText("Recording metadata");
    const originalTitle = screen.getByRole("heading", { level: 2 }).textContent;

    await user.click(
      screen.getByRole("button", { name: "Note actions and deletion" })
    );
    await user.click(
      await screen.findByRole("menuitem", { name: /Delete note & audio/i })
    );
    await user.click(
      await screen.findByRole("menuitem", { name: /Confirm permanent delete/i })
    );

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 2 }).textContent).not.toBe(
        originalTitle
      );
    });
    expect(deleteSpy).not.toHaveBeenCalled();

    const undoBtn = await screen.findByRole("button", { name: "Undo" });
    await user.click(undoBtn);

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 2 }).textContent).toBe(
        originalTitle
      );
    });
    expect(await screen.findByText("Restored note.")).toBeInTheDocument();
    expect(deleteSpy).not.toHaveBeenCalled();
  });

  it("renders Mic/Sys live level meters during recording and toggles Auto-wrap meetings on Stop in Settings", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: /Record Meeting/i }));

    const meters = await screen.findByLabelText("Live audio input levels");
    expect(within(meters).getByText("Mic")).toBeInTheDocument();
    expect(within(meters).getByText("Sys")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /Finish & Transcribe/i })
    );
    await waitFor(() => {
      expect(
        screen.queryByRole("button", { name: /Finish & Transcribe/i })
      ).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(
      within(dialog).getByRole("button", { name: "Audio & Look" })
    );

    const autoWrapSwitch = await within(dialog).findByRole("switch", {
      name: "Auto-wrap meetings on Stop",
    });
    expect(autoWrapSwitch).toHaveAttribute("aria-checked", "true");

    await user.click(autoWrapSwitch);
    await waitFor(() => {
      expect(autoWrapSwitch).toHaveAttribute("aria-checked", "false");
    });
    expect(
      await within(dialog).findByText(/Auto-wrap meetings on Stop disabled/i)
    ).toBeInTheDocument();

    await user.click(autoWrapSwitch);
    await waitFor(() => {
      expect(autoWrapSwitch).toHaveAttribute("aria-checked", "true");
    });
    expect(container.querySelector("select")).toBeNull();
  });

  it("renders Settings inline inside the mainframe (zero modal backdrop, zero native <select>) and toggles tray, autostart, and auto-tag prefs", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const { container } = render(<App client={client} initialView="home" />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: "Open Settings" }));

    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(container.querySelector(".vh-settings-mainframe")).toBeInTheDocument();
    expect(container.querySelector(".vh-modal-backdrop")).toBeNull();
    expect(dialog.querySelector("select")).toBeNull();

    await user.click(
      within(dialog).getByRole("button", { name: "Audio & Look" })
    );

    const traySwitch = await within(dialog).findByRole("switch", {
      name: /Minimize to system tray on close/i,
    });
    const prevTray = traySwitch.getAttribute("aria-checked");
    await user.click(traySwitch);
    await waitFor(() => {
      expect(traySwitch).toHaveAttribute(
        "aria-checked",
        prevTray === "true" ? "false" : "true"
      );
    });

    const autostartSwitch = await within(dialog).findByRole("switch", {
      name: /Launch Voice Harness at login/i,
    });
    const prevAuto = autostartSwitch.getAttribute("aria-checked");
    await user.click(autostartSwitch);
    await waitFor(() => {
      expect(autostartSwitch).toHaveAttribute(
        "aria-checked",
        prevAuto === "true" ? "false" : "true"
      );
    });

    const autoTagSwitch = await within(dialog).findByRole("switch", {
      name: /Auto-tag & auto-classify after transcription/i,
    });
    const prevTag = autoTagSwitch.getAttribute("aria-checked");
    await user.click(autoTagSwitch);
    await waitFor(() => {
      expect(autoTagSwitch).toHaveAttribute(
        "aria-checked",
        prevTag === "true" ? "false" : "true"
      );
    });

    expect(container.querySelector("select")).toBeNull();
    // Closing inline Settings opened from Home returns cleanly to Home
    await user.click(within(dialog).getByRole("button", { name: "Close settings" }));
    expect(
      await screen.findByRole("heading", { name: "Voice Harness" })
    ).toBeInTheDocument();
  });

  it("opens custom Glassy Note Context Menu on sidebar right-click (Auto-Tag & Classify, inline new tag, project assignment) and suppresses raw browser Reload", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const autoTagSpy = vi.spyOn(client, "autoTagAndClassifyCapture");
    render(<App client={client} initialView="notes" />);

    const sidebar = await screen.findByRole("complementary", {
      name: "Library navigation",
    });

    // Global contextmenu suppression on non-input surfaces
    const rawCtxEvent = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
    });
    document.body.dispatchEvent(rawCtxEvent);
    expect(rawCtxEvent.defaultPrevented).toBe(true);

    // Right-click a sidebar note row to open the custom Glassy Note Context Menu
    const noteRow = sidebar.querySelector(".vh-tree-item") as HTMLElement | null;
    expect(noteRow).not.toBeNull();
    fireEvent.contextMenu(noteRow!);

    const ctxMenu = await waitFor(() => {
      const el = document.querySelector(".vh-context-menu") as HTMLElement | null;
      expect(el).not.toBeNull();
      return el!;
    });

    // Verify inline new tag input and project assignment section are present
    const tagInput = ctxMenu.querySelector("input");
    expect(tagInput).not.toBeNull();
    expect(ctxMenu.textContent).toMatch(/Project/i);

    // Click Auto-Tag & Classify action
    const autoTagAction = within(ctxMenu).getByText(/Auto-Tag & Classify/i);
    await user.click(autoTagAction);
    await waitFor(() => {
      expect(autoTagSpy).toHaveBeenCalledTimes(1);
    });
    expect(
      await screen.findByText(/Tagged & organized note/i)
    ).toBeInTheDocument();
  });

  it("offers Copy Notion-Ready Markdown & Open Notion in Export modal and excludes Private Notes", async () => {
    const user = userEvent.setup();
    const openSpy = vi.spyOn(window, "open").mockImplementation(() => null);
    const client = createInMemoryIpcClient();
    const notionMdSpy = vi.spyOn(client, "buildNotionReadyMarkdown");

    try {
      render(<App client={client} initialView="notes" />);

      await screen.findByRole("tablist", { name: "Note view lenses" });

      // Save a Private Note to verify it is excluded from Notion-ready Markdown
      await user.click(screen.getByRole("tab", { name: /Private/i }));
      const privateArea = await screen.findByLabelText("Private scratchpad notes");
      await user.click(privateArea);
      await user.type(privateArea, "PRIVATE_NOTION_FIREWALL_SECRET");
      await user.click(screen.getByRole("button", { name: "Save Private Note" }));

      // Open Export modal via Note overflow menu
      await user.click(
        screen.getByRole("button", { name: "Note actions and deletion" })
      );
      await user.click(
        await screen.findByRole("menuitem", { name: /Export Markdown \/ Audio/i })
      );

      const exportDialog = await screen.findByRole("dialog", {
        name: "Export archive",
      });
      const notionBtn = within(exportDialog).getByRole("button", {
        name: /Copy Notion-Ready Markdown & Open Notion/i,
      });
      expect(notionBtn).toBeInTheDocument();

      await user.click(notionBtn);
      await waitFor(() => {
        expect(notionMdSpy).toHaveBeenCalledTimes(1);
      });
      const exportResult = await notionMdSpy.mock.results[0].value;
      expect(exportResult.excludedPrivateNotes).toBe(true);
      expect(exportResult.markdown).not.toContain("PRIVATE_NOTION_FIREWALL_SECRET");
    } finally {
      openSpy.mockRestore();
    }
  });

  it("supports v2.0 Voice Harness Output virtual audio controls inside Audio & Look with zero native <select>", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const updateVoSpy = vi.spyOn(client, "updateVirtualOutputConfig");
    const { container } = render(<App client={client} initialView="home" />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(dialog).getByRole("button", { name: "Audio & Look" }));

    const voSwitch = await within(dialog).findByRole("switch", {
      name: "Enable Voice Harness Output virtual device",
    });
    expect(voSwitch).toHaveAttribute("aria-checked", "false");

    await user.click(voSwitch);
    await waitFor(() => {
      expect(updateVoSpy).toHaveBeenCalledWith(
        expect.objectContaining({ enabled: true })
      );
      expect(voSwitch).toHaveAttribute("aria-checked", "true");
    });

    const passthroughSelect = within(dialog).getByRole("button", {
      name: "Passthrough hardware output",
    });
    expect(passthroughSelect).toBeInTheDocument();
    expect(container.querySelector("select")).toBeNull();
  });

  it("supports v2.0 Encrypted Multi-Device Sync settings with Local-Only private notes default and Audio Blob Policy GlassSelect", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const configureSpy = vi.spyOn(client, "configureSync");
    const syncNowSpy = vi.spyOn(client, "runSyncNow");
    const { container } = render(<App client={client} initialView="home" />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(dialog).getByRole("button", { name: "Sync" }));

    const privateSwitch = await within(dialog).findByRole("switch", {
      name: "Include private notes in encrypted sync",
    });
    expect(privateSwitch).toHaveAttribute("aria-checked", "false");

    const blobSelect = within(dialog).getByRole("button", {
      name: "Audio blob sync policy",
    });
    expect(blobSelect.textContent).toMatch(/Text & Context Only \(Default\)/i);

    const folderInput = within(dialog).getByLabelText("Shared Sync Folder Path");
    const passInput = within(dialog).getByLabelText(/Recovery Passphrase/i);
    await user.type(folderInput, "/tmp/vh-sync-test");
    await user.type(passInput, "strong-test-passphrase");
    await user.click(within(dialog).getByRole("button", { name: "Initialize / Save Sync" }));

    await waitFor(() => {
      expect(configureSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          syncFolder: "/tmp/vh-sync-test",
          includePrivateNotes: false,
          audioBlobPolicy: "text_and_context_only",
        })
      );
    });

    const syncNowBtn = await within(dialog).findByRole("button", { name: "Sync Now" });
    await waitFor(() => expect(syncNowBtn).not.toBeDisabled());
    await user.click(syncNowBtn);
    await waitFor(() => expect(syncNowSpy).toHaveBeenCalledTimes(1));

    expect(container.querySelector("select")).toBeNull();
  });

  it("supports v2.1 Companion Pill, Live Scratchpad checklists, timestamp markers, and firewalled Private Notes", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    const boot = await client.bootstrapWorkbench();
    const { container } = render(<App client={client} initialView="home" />);

    await screen.findByRole("heading", { name: "Voice Harness" });
    // 0-FPS idle: Companion Pill is hidden until recording, transcribing, or call prompt
    expect(
      screen.queryByRole("region", { name: "Voice Harness companion pill" })
    ).not.toBeInTheDocument();

    // Verify Audio & Look tab switch toggles and persists companionPillEnabled
    await user.click(screen.getByRole("button", { name: "Open Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(dialog).getByRole("button", { name: "Audio & Look" }));
    const pillSwitch = await within(dialog).findByRole("switch", {
      name: "Floating Companion Pill during capture",
    });
    expect(pillSwitch).toHaveAttribute("aria-checked", "true");
    await user.click(pillSwitch);
    await waitFor(() =>
      expect(pillSwitch).toHaveAttribute("aria-checked", "false")
    );
    await user.click(pillSwitch);
    await waitFor(() =>
      expect(pillSwitch).toHaveAttribute("aria-checked", "true")
    );
    expect(container.querySelector("select")).toBeNull();
    await user.click(
      within(dialog).getByRole("button", { name: "Close settings" })
    );

    // Start Meeting recording -> Companion Pill appears
    await user.click(screen.getAllByRole("button", { name: /Record Meeting/i })[0]);
    const pill = await screen.findByRole("region", {
      name: "Voice Harness companion pill",
    });
    expect(
      within(pill).getByRole("button", { name: "Flag moment from pill" })
    ).toBeInTheDocument();
    expect(
      within(pill).getByRole("button", { name: "Pop out scratchpad from pill" })
    ).toBeInTheDocument();

    // Flag moment and pop out Live Scratchpad
    await user.click(
      within(pill).getByRole("button", { name: "Flag moment from pill" })
    );
    await user.click(
      within(pill).getByRole("button", { name: "Pop out scratchpad from pill" })
    );

    const scratchpad = await screen.findByRole("region", {
      name: "Live Scratchpad",
    });
    await user.click(
      within(scratchpad).getByRole("button", { name: "Checklist" })
    );
    const hybridTextarea = within(scratchpad).getByLabelText(
      "Live hybrid scratchpad"
    );
    await user.type(hybridTextarea, "\nConfirm launch window");

    const checkRow = await within(scratchpad).findByRole("checkbox", {
      name: /Follow-up/i,
    });
    expect(checkRow).toHaveAttribute("aria-checked", "false");
    await user.click(checkRow);
    await waitFor(() =>
      expect(checkRow).toHaveAttribute("aria-checked", "true")
    );

    // Switch to firewalled Private Notes tab
    await user.click(
      within(scratchpad).getByRole("tab", { name: "Private Notes" })
    );
    expect(
      within(scratchpad).getByText(
        /Local-only · Firewalled — never included in Polish, Recaps, Briefs, or Sync/i
      )
    ).toBeInTheDocument();
    const privateTextarea = within(scratchpad).getByLabelText(
      "Live private scratchpad"
    );
    expect(privateTextarea).toHaveClass("is-blurred");
    await user.click(
      within(scratchpad).getByRole("button", { name: "Reveal" })
    );
    expect(privateTextarea).not.toHaveClass("is-blurred");
    await user.type(privateTextarea, "Confidential negotiation ceiling 42k");

    // Finish & Transcribe -> pill disappears, notes & markers merge, private note stays firewalled
    await user.click(
      screen.getByRole("button", { name: /Finish & Transcribe/i })
    );
    await waitFor(() => {
      expect(
        screen.queryByRole("button", { name: /Finish & Transcribe/i })
      ).not.toBeInTheDocument();
      expect(
        screen.queryByRole("region", { name: "Voice Harness companion pill" })
      ).not.toBeInTheDocument();
    });

    const grouped = await client.listGroupedArchive({
      workspaceId: boot.activeWorkspaceId,
    });
    const allItems = [
      ...grouped.pinned,
      ...grouped.folders.flatMap((f) => f.captures),
      ...grouped.historyGroups.flatMap((g) => g.captures),
    ];
    const createdSummary = allItems.sort((a, b) =>
      b.recordedAt.localeCompare(a.recordedAt)
    )[0];
    expect(createdSummary).toBeDefined();

    const detail = await client.getCaptureDetail(createdSummary.id);
    expect(detail.meetingNotesMd ?? "").toContain("- [x]");
    expect(detail.meetingNotesMd ?? "").toContain("Confirm launch window");
    expect(detail.meetingNotesMd ?? "").toMatch(/\[\d{2}:\d{2}\]/);
    expect(detail.meetingNotesMd ?? "").not.toContain(
      "Confidential negotiation ceiling 42k"
    );

    const savedPrivate = await client.getPrivateNote(createdSummary.id);
    expect(savedPrivate?.contentMd ?? "").toContain(
      "Confidential negotiation ceiling 42k"
    );
  });

  it("navigates from Home to Notes without mounting audio until Play is clicked", async () => {
    const playSpy = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pauseSpy = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => {});
    try {
      const user = userEvent.setup();
      const client = createInMemoryIpcClient();
      render(<App client={client} initialView="home" />);

      const notesBtn = await screen.findByRole("button", { name: "Notes" });
      await user.click(notesBtn);

      await waitFor(() => {
        expect(screen.getByRole("button", { name: "Play" })).toBeEnabled();
      });
      expect(screen.queryByLabelText("Capture audio stream")).toBeNull();

      await user.click(screen.getByRole("button", { name: "Play" }));

      const audioEl = await screen.findByLabelText("Capture audio stream");
      expect(audioEl.tagName).toBe("AUDIO");
      expect(audioEl).toHaveAttribute("preload", "none");
      await waitFor(() => {
        expect(playSpy).toHaveBeenCalled();
      });
    } finally {
      playSpy.mockRestore();
      pauseSpy.mockRestore();
    }
  });

  it("catches uncaught render errors in ErrorBoundary and renders recovery UI", () => {
    const consoleErr = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      const BrokenChild = (): JSX.Element => {
        throw new Error("Simulated notes crash");
      };

      render(
        <ErrorBoundary scope="main">
          <BrokenChild />
        </ErrorBoundary>
      );

      const alert = screen.getByRole("alert");
      expect(alert).toHaveTextContent(/Something went wrong in the main view/i);
      expect(alert).toHaveTextContent(/Simulated notes crash/i);
      expect(
        screen.getByRole("button", { name: "Reload Workspace" })
      ).toBeInTheDocument();
      expect(
        screen.getByRole("button", { name: "Copy Error Details" })
      ).toBeInTheDocument();
    } finally {
      consoleErr.mockRestore();
    }
  });
});
