import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Issue #11 — Interactive Transcript Editor, Editor Notes, FTS5 Search, and Workspace Export", () => {
  it("edits block text inline while preserving block start_ms/end_ms and interpolating word anchors", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const firstTurn = screen.getByLabelText(
      /Spoken turn by You \(Mic\) at 00:12/i
    ) as HTMLTextAreaElement;

    await user.clear(firstTurn);
    await user.type(
      firstTurn,
      "Updated opening turn confirming passive PipeWire tee links"
    );

    // Timestamp jump button remains anchored at 00:12 (12_000 ms)
    expect(
      screen.getByRole("button", { name: "Jump to 00:12" })
    ).toBeInTheDocument();

    const persisted = await client.getCaptureDetail("cap-pipewire-sync");
    expect(persisted.blocks[0].startMs).toBe(12_000);
    expect(persisted.blocks[0].endMs).toBe(94_000);
    expect(persisted.blocks[0].text).toBe(
      "Updated opening turn confirming passive PipeWire tee links"
    );
    expect(persisted.blocks[0].words?.length).toBe(8);
    expect(persisted.blocks[0].words?.[0].startMs).toBe(12_000);
    expect(persisted.blocks[0].words?.[7].endMs).toBe(94_000);
  });

  it("splits a block proportionally on Enter and merges adjacent blocks on Backspace at cursor offset 0", async () => {
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const sheet = screen.getByLabelText(
      "Speaker-attributed Capture-Meeting Transcript"
    );
    expect(within(sheet).getAllByRole("textbox").length).toBe(3);

    const firstTurn = screen.getByLabelText(
      /Spoken turn by You \(Mic\) at 00:12/i
    ) as HTMLTextAreaElement;

    // Place cursor after "...decisions for E1:" (offset 58) and press Enter
    const splitAt = firstTurn.value.indexOf("how we tap");
    expect(splitAt).toBeGreaterThan(10);
    firstTurn.focus();
    firstTurn.setSelectionRange(splitAt, splitAt);
    fireEvent.keyDown(firstTurn, { key: "Enter", code: "Enter" });

    // Now there should be 4 blocks in the Transcript sheet
    await screen.findByDisplayValue(
      "Let us lock the two open audio and media decisions for E1:"
    );
    const secondHalf = (await screen.findByDisplayValue(
      /^how we tap individual apps like Discord/i
    )) as HTMLTextAreaElement;

    expect(within(sheet).getAllByRole("textbox").length).toBe(4);

    const splitDetail = await client.getCaptureDetail("cap-pipewire-sync");
    expect(splitDetail.blocks.length).toBe(4);
    expect(splitDetail.blocks[0].startMs).toBe(12_000);
    expect(splitDetail.blocks[1].endMs).toBe(94_000);
    expect(splitDetail.blocks[0].endMs).toBe(splitDetail.blocks[1].startMs);
    expect(splitDetail.blocks[1].startMs).toBeGreaterThan(12_000);
    expect(splitDetail.blocks[1].startMs).toBeLessThan(94_000);

    // Place cursor at offset 0 of the second half and press Backspace to merge back
    secondHalf.focus();
    secondHalf.setSelectionRange(0, 0);
    fireEvent.keyDown(secondHalf, { key: "Backspace", code: "Backspace" });

    await screen.findByDisplayValue(
      /Let us lock the two open audio and media decisions for E1: how we tap individual apps/i
    );
    expect(within(sheet).getAllByRole("textbox").length).toBe(3);

    const mergedDetail = await client.getCaptureDetail("cap-pipewire-sync");
    expect(mergedDetail.blocks.length).toBe(3);
    expect(mergedDetail.blocks[0].startMs).toBe(12_000);
    expect(mergedDetail.blocks[0].endMs).toBe(94_000);
  });

  it("renames a speaker and merges two speakers across a Capture, updating all blocks and talk-time shares immediately", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Open speaker controls on Lea Weber's block (01:34)
    await user.click(
      screen.getByRole("button", {
        name: "Manage speaker Lea Weber at 01:34",
      })
    );

    const nameInput = screen.getByLabelText("New speaker name");
    await user.clear(nameInput);
    await user.type(nameInput, "Dr. Lea Weber");
    await user.click(screen.getByRole("button", { name: "Rename speaker" }));

    expect(
      await screen.findByLabelText(/Spoken turn by Dr\. Lea Weber at 01:34/i)
    ).toBeInTheDocument();

    // Now merge Marc Koenig (18%) into Dr. Lea Weber (44%) => Dr. Lea Weber becomes 62%
    await user.click(
      screen.getByRole("button", {
        name: "Manage speaker Marc Koenig at 06:58",
      })
    );
    const mergeSelect = screen.getByLabelText("Merge into speaker");
    await user.selectOptions(mergeSelect, "spk-lea");
    await user.click(screen.getByRole("button", { name: "Merge speaker" }));

    expect(await screen.findByText("62%")).toBeInTheDocument();
    expect(screen.queryByText("Marc Koenig")).not.toBeInTheDocument();
    expect(
      screen.getByLabelText(/Spoken turn by Dr\. Lea Weber at 06:58/i)
    ).toBeInTheDocument();
  });

  it("attaches, renders visually distinct, and removes a per-block Editor Note without altering spoken Transcript prose", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const leaTurn = screen.getByLabelText(
      /Spoken turn by Lea Weber at 01:34/i
    ) as HTMLTextAreaElement;
    const originalSpokenWords = leaTurn.value;

    await user.click(
      screen.getByRole("button", { name: "Add Editor Note at 01:34" })
    );

    const noteBox = screen.getByLabelText("Editor Note input at 01:34");
    await user.type(
      noteBox,
      "Emphasize passive link-factory tee in architectural summary"
    );
    await user.click(screen.getByRole("button", { name: "Save note" }));

    const renderedNote = await screen.findByRole("complementary", {
      name: "Editor Note at 01:34",
    });
    expect(renderedNote).toHaveTextContent("Editor Note");
    expect(renderedNote).toHaveTextContent(
      "Emphasize passive link-factory tee in architectural summary"
    );
    // Spoken Transcript textarea remains completely separate and unmodified
    expect(leaTurn.value).toBe(originalSpokenWords);
  });

  it("opens Ctrl+K full-text search across facets and jumps straight to another Capture's exact timestamp", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    // Seed an Editor Note on a different Capture to verify Editor Note search + jump
    await client.upsertEditorNote(
      "blk-u2",
      "Verify zero stdin backpressure on multi-hour recordings"
    );

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Trigger global Ctrl+K shortcut
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });

    const dialog = await screen.findByRole("dialog", {
      name: "Search Workspace",
    });
    const searchInput = within(dialog).getByLabelText(
      "Search across Workspace"
    );
    await user.type(searchInput, "backpressure");

    // Both the Editor Note hit and Transcript block hit at 01:28 (88_000 ms) appear
    const noteHitBtn = await within(dialog).findByRole("button", {
      name: /Editor Note.*Discord Sync: Worker File Paths Instead of Giant Stdin Pipes.*01:28/i,
    });
    await user.click(noteHitBtn);

    // Modal closes and workbench jumps directly to Discord Sync at 01:28 (88_000 ms)
    expect(
      screen.queryByRole("dialog", { name: "Search Workspace" })
    ).not.toBeInTheDocument();
    expect(
      await screen.findByRole("heading", {
        name: "Discord Sync: Worker File Paths Instead of Giant Stdin Pipes",
      })
    ).toBeInTheDocument();
    expect(screen.getByText(/01:28 \/ 10:40/)).toBeInTheDocument();
  });

  it("exports both the active Capture and the active Workspace with optional audio bundling", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    await user.click(screen.getByRole("button", { name: "Export" }));
    const exportDialog = await screen.findByRole("dialog", {
      name: "Export archive",
    });

    const destInput = within(exportDialog).getByLabelText("Destination folder");
    await user.clear(destInput);
    await user.type(destInput, "/tmp/vh-export-check");

    // Check Include audio file
    const includeAudioCheckbox = within(exportDialog).getByRole("checkbox", {
      name: "Include audio file",
    });
    await user.click(includeAudioCheckbox);
    expect(includeAudioCheckbox).toBeChecked();

    // 1. Export Current Capture
    await user.click(
      within(exportDialog).getByRole("button", { name: "Run export" })
    );
    const summary = await within(exportDialog).findByRole("status", {
      name: "Export summary",
    });
    expect(summary).toHaveTextContent(
      "/tmp/vh-export-check/pipewire-audio-routing-and-wayland-scrubbing-sync.md"
    );
    expect(summary).toHaveTextContent(
      "/tmp/vh-export-check/pipewire-audio-routing-and-wayland-scrubbing-sync.meta.json"
    );
    expect(summary).toHaveTextContent(
      "/tmp/vh-export-check/pipewire-audio-routing-and-wayland-scrubbing-sync.opus"
    );

    // 2. Switch to Current Workspace and export entire Workspace
    await user.click(
      within(exportDialog).getByRole("button", { name: "Current Workspace" })
    );
    await user.click(
      within(exportDialog).getByRole("button", { name: "Run export" })
    );

    const wsSummary = await within(exportDialog).findByRole("status", {
      name: "Export summary",
    });
    expect(wsSummary).toHaveTextContent("/tmp/vh-export-check/workspace.json");
    expect(wsSummary).toHaveTextContent("6 Captures exported");
  });
});
