import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Self-Learning Harness Memory, Memory Cards, Self-Healing & Project Context (Issue #15, Seam 4)", () => {
  it("detects manual proper-noun edits into pending Memory Cards, lights CompanionSeal ? badge, reviews & self-heals historical Transcripts, inspects raw tokens, and reverts in 1 click", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Seed a raw ASR misspelling ("rioku" and "rashin") across two Captures in the same Workspace:
    // 1. Historical Journal capture ("Why the Spoken Transcript Is Never Overwritten") gets "rioku"
    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(
      within(leftPane).getByRole("button", {
        name: /Why the Spoken Transcript Is Never Overwritten/i,
      })
    );
    await screen.findByRole("heading", {
      name: "Why the Spoken Transcript Is Never Overwritten",
    });

    const journalParagraphs = screen.getAllByLabelText(
      /Transcript paragraph at/i
    );
    fireEvent.change(journalParagraphs[0], {
      target: {
        value:
          "Long-term voice notes recorded on rioku stay untouched in the historical archive.",
      },
    });

    // 2. Switch back to the primary Meeting capture and introduce then manually correct "rioku" -> "Ryoku" and "rashin" -> "Rashin"
    await user.click(
      within(leftPane).getByRole("button", {
        name: /PipeWire Audio Routing and Wayland Scrubbing Sync/i,
      })
    );
    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const firstMeetingTurn = screen.getByLabelText(
      /Spoken turn by You \(Mic\) at 00:12/i
    );
    fireEvent.change(firstMeetingTurn, {
      target: {
        value:
          "We tested rioku status bar widgets and the rashin needle under Wayland.",
      },
    });
    // User manually corrects "rioku" -> "Ryoku" and "rashin" -> "Rashin"
    fireEvent.change(firstMeetingTurn, {
      target: {
        value:
          "We tested Ryoku status bar widgets and the Rashin needle under Wayland.",
      },
    });

    // CompanionSeal now displays the `?` badge for unread Memory Cards
    const badge = await screen.findByLabelText(/2 unread Memory Cards/i);
    expect(badge).toHaveTextContent("?");

    // Clicking CompanionSeal / `?` badge opens HarnessMemoryModal on the Memory Cards tab
    await user.click(badge);
    const dialog = await screen.findByRole("dialog", {
      name: "Harness Memory",
    });
    expect(dialog).toBeInTheDocument();

    // Verify Memory Cards flashcard review UI: context sentence, Play snippet, candidate pills, custom input, Ignore, and Confirm & self-heal
    const riokuCard = within(dialog).getByRole("article", {
      name: "Memory Card for rioku",
    });
    expect(
      within(riokuCard).getByText(
        /PipeWire Audio Routing and Wayland Scrubbing Sync/i
      )
    ).toBeInTheDocument();

    // Click Play snippet on the rioku card (graceful headless playback)
    await user.click(
      within(riokuCard).getByRole("button", {
        name: /Play snippet for rioku/i,
      })
    );
    expect(
      await within(dialog).findByText(/Playing snippet/i)
    ).toBeInTheDocument();

    // Ignore the "rashin" Memory Card so it marks status = 'ignored'
    const ignoreRashinBtn = within(dialog).getByRole("button", {
      name: /Ignore Memory Card for rashin/i,
    });
    await user.click(ignoreRashinBtn);

    // For "rioku", verify candidate pill + custom spelling input + Confirm & self-heal
    const ryokuPill = within(dialog).getByRole("button", {
      name: "Candidate Ryoku",
    });
    await user.click(ryokuPill);

    const canonicalInput = within(dialog).getByLabelText(
      /Canonical spelling for rioku/i
    ) as HTMLInputElement;
    expect(canonicalInput.value).toBe("Ryoku");

    await user.click(
      within(dialog).getByRole("button", {
        name: /Confirm & self-heal rioku/i,
      })
    );

    // Pending Memory Cards are now cleared and `?` badge disappears
    expect(
      await within(dialog).findByText(
        "No pending Memory Cards in this Workspace"
      )
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText(/unread Memory Cards/i)
    ).not.toBeInTheDocument();

    // Close modal and navigate to the historical Journal capture to verify 1-click self-healing!
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    await user.click(
      within(leftPane).getByRole("button", {
        name: /Why the Spoken Transcript Is Never Overwritten/i,
      })
    );
    await screen.findByRole("heading", {
      name: "Why the Spoken Transcript Is Never Overwritten",
    });

    const healedParagraph = screen.getAllByLabelText(
      /Transcript paragraph at/i
    )[0] as HTMLTextAreaElement;
    expect(healedParagraph.value).toBe(
      "Long-term voice notes recorded on Ryoku stay untouched in the historical archive."
    );

    // Healed indicator pill is visible on the block; clicking inspects raw tokens ("rioku" -> "Ryoku") and offers 1-click Revert
    const healedPill = screen.getByRole("button", {
      name: /Inspect self-healed tokens at 00:00/i,
    });
    expect(healedPill).toHaveTextContent("Healed");
    await user.click(healedPill);

    const inspectRegion = screen.getByRole("region", {
      name: /Self-healed history at 00:00/i,
    });
    expect(inspectRegion).toHaveTextContent('"rioku" -> "Ryoku"');

    // Click 1-click Revert and verify exact raw pre-healed text is restored
    await user.click(
      within(inspectRegion).getByRole("button", { name: /Revert/i })
    );

    expect(
      (
        screen.getAllByLabelText(
          /Transcript paragraph at/i
        )[0] as HTMLTextAreaElement
      ).value
    ).toBe(
      "Long-term voice notes recorded on rioku stay untouched in the historical archive."
    );
    expect(
      screen.queryByRole("button", {
        name: /Inspect self-healed tokens at 00:00/i,
      })
    ).not.toBeInTheDocument();
  });

  it("curates Vocabulary terms and attaches linked Git repo + durable notes under the 4,000-token budget while updating bottom telemetry", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.registerMockRepoFixture("~/src/cachyos-kernel", {
      branch: "feat/eevdf-lowlatency",
      commits: [
        "a1b2c3d tune PipeWire quantum floor for USB microphones",
        "e4f5g6h document CachyOS audio group realtime limits",
      ],
      glossaryMd:
        "**CachyOS**: Arch-based distribution with BORE/EEVDF kernel.\n**Rashin**: Compass mark.",
      readmeMd:
        "# CachyOS Audio Tuning\n\nLow-latency PipeWire workstation notes.\n" +
        "Line of extra documentation details for budget testing.\n".repeat(420),
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    expect(footer).toHaveTextContent("Memory: 5 vocab terms · 2 repos");

    // Open HarnessMemoryModal from the top-left Memory button
    await user.click(screen.getByRole("button", { name: /^Memory/i }));
    const dialog = await screen.findByRole("dialog", {
      name: "Harness Memory",
    });

    // Switch to Vocabulary tab and add a new active vocabulary mapping
    await user.click(
      within(dialog).getByRole("tab", { name: /^Vocabulary/i })
    );
    await user.type(
      within(dialog).getByLabelText("Spoken variant"),
      "maton"
    );
    await user.type(
      within(dialog).getByLabelText("Canonical spelling"),
      "Maton AI"
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Add term" })
    );
    expect(await within(dialog).findByText("Maton AI")).toBeInTheDocument();

    // Switch to Project Context tab and attach a Git repo + a durable note
    await user.click(
      within(dialog).getByRole("tab", { name: /^Project Context/i })
    );

    const pathInput = within(dialog).getByLabelText(
      /Repository or directory path/i
    );
    await user.type(pathInput, "~/src/cachyos-kernel");
    await user.click(
      within(dialog).getByRole("button", { name: "Attach context" })
    );

    expect(
      await within(dialog).findByText("cachyos-kernel")
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("Branch: feat/eevdf-lowlatency")
    ).toBeInTheDocument();

    // Also attach a durable user note
    await user.selectOptions(
      within(dialog).getByLabelText("Context source kind"),
      "note"
    );
    await user.type(
      within(dialog).getByLabelText("Context label"),
      "Audio hardware profile"
    );
    await user.type(
      within(dialog).getByLabelText("Durable note content"),
      "Primary studio mic is Shure MV7 over PipeWire 48 kHz."
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Attach context" })
    );

    expect(
      await within(dialog).findByText("Audio hardware profile")
    ).toBeInTheDocument();

    // Verify token budget readout strictly stays <= 4,000 tok
    const budgetReadout = within(dialog).getByLabelText("Context token usage");
    expect(budgetReadout).toHaveTextContent(/\/\s*4,000 tok/);
    const match = budgetReadout.textContent?.match(/([\d,]+)\s*\/\s*4,000 tok/);
    expect(match).not.toBeNull();
    const usedTokens = Number((match?.[1] ?? "0").replace(/,/g, ""));
    expect(usedTokens).toBeGreaterThan(0);
    expect(usedTokens).toBeLessThanOrEqual(4000);

    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    // Bottom telemetry bar reflects updated Harness Memory vocab count (5 -> 6) and context source count (2 -> 4)
    expect(footer).toHaveTextContent("Memory: 6 vocab terms · 4 repos");
  });

  it("enqueues a pending Memory Card automatically after + Polish detects a proper-noun discrepancy against the spoken Transcript", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.enqueueMockLlmResponse({
      summary:
        "Validated PipeWire low-latency capture on CachyOS without touching the desktop default sink.",
      contentMd:
        "- Benchmarked CachyOS EEVDF audio scheduling.\n- Preserved spoken Transcript.",
      tasks: [],
      tokensUsed: 540,
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Spoken block has lowercase ASR near-miss "cachyos"
    const firstTurn = screen.getByLabelText(
      /Spoken turn by You \(Mic\) at 00:12/i
    );
    fireEvent.change(firstTurn, {
      target: {
        value:
          "Testing PipeWire passive tees on cachyos with low-latency USB audio.",
      },
    });
    expect(
      screen.queryByLabelText(/unread Memory Cards/i)
    ).not.toBeInTheDocument();

    // Run + Polish -> post-polish discrepancy pass sees "cachyos" vs "CachyOS" and enqueues a pending Memory Card!
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    await user.click(
      screen.getByRole("button", { name: "Meeting Distill & Tasks" })
    );

    const badge = await screen.findByLabelText(/1 unread Memory Cards/i);
    expect(badge).toHaveTextContent("?");

    await user.click(badge);
    const dialog = await screen.findByRole("dialog", {
      name: "Harness Memory",
    });
    expect(
      within(dialog).getByRole("article", {
        name: "Memory Card for cachyos",
      })
    ).toBeInTheDocument();
  });

  it("coalesces character-by-character typing into one Memory Card and renders Markdown section headings in Polish Outputs", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.enqueueMockLlmResponse({
      summary: "Drafted ADR sections cleanly.",
      contentMd:
        "## Context\n- Passive PipeWire tees keep desktop audio untouched\n## Decision\n- Stream media via loopback HTTP 206",
      tasks: [],
      tokensUsed: 610,
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Type character-by-character over a word ("PipeWire" -> "Rashin") using userEvent.type
    const firstTurn = screen.getByLabelText(
      /Spoken turn by You \(Mic\) at 00:12/i
    ) as HTMLTextAreaElement;
    const baseSentence = firstTurn.value;
    await act(async () => {
      for (const partial of ["R", "Ra", "Ras", "Rash", "Rashi", "Rashin"]) {
        fireEvent.change(firstTurn, {
          target: {
            value: baseSentence.replace("Discord", partial),
          },
        });
      }
    });

    const cards = await client.listMemoryCards("ws-engineering");
    expect(cards.length).toBe(1);
    expect(cards[0].wrongVariant).toBe("Discord");
    expect(cards[0].canonicalTerm).toBe("Rashin");

    // Run Technical ADR / Spec Draft and switch to its sibling lens tab to verify ## headings render as <h3> headings
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    await user.click(
      screen.getByRole("button", { name: "Technical ADR / Spec Draft" })
    );
    const adrTab = await screen.findByRole("tab", {
      name: /Technical ADR \/ Spec Draft/i,
    });
    await user.click(adrTab);

    expect(
      await screen.findByRole("heading", { name: "Context" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Decision" })
    ).toBeInTheDocument();
    expect(screen.queryByText("## Context")).not.toBeInTheDocument();

    // Verify ImportMediaModal exposes explicit Capture Kind selector
    await user.click(screen.getByRole("button", { name: "Import" }));
    const importDialog = screen.getByRole("dialog", {
      name: "Import local media",
    });
    const kindSelect = within(importDialog).getByLabelText(
      "Capture Kind"
    ) as HTMLSelectElement;
    expect(kindSelect.value).toBe("");
    await user.selectOptions(kindSelect, "Capture-Meeting");
    expect(kindSelect.value).toBe("Capture-Meeting");
  });
});
