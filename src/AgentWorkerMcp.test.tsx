import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness M5 — Agent Worker (Claude Desktop MCP & Provider API)", () => {
  it("exposes Claude Desktop MCP connector status, 7 tools, 2 resources, Copy MCP Config, and 1-click Install to Claude Desktop", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();

    const writeTextSpy = vi.fn(async (_text: string) => {});
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: writeTextSpy },
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const agentSection = within(rightPane).getByRole("region", {
      name: "Agent Worker",
    });

    await user.click(
      within(agentSection).getByRole("tab", { name: "Claude Desktop (MCP)" })
    );

    const mcpCard = await within(agentSection).findByLabelText(
      "Claude Desktop MCP connector"
    );
    expect(mcpCard).toHaveTextContent("voice-harness");
    expect(mcpCard).toHaveTextContent("Not installed");
    expect(mcpCard).toHaveTextContent("/usr/local/bin/voice-harness");
    expect(mcpCard).toHaveTextContent(
      "~/.config/Claude/claude_desktop_config.json"
    );

    // 7 MCP tools + 2 MCP resources
    const toolsList = within(mcpCard).getByRole("list", { name: "MCP tools" });
    const toolItems = within(toolsList).getAllByRole("listitem");
    expect(toolItems).toHaveLength(7);
    for (const expectedTool of [
      "list_workspaces",
      "list_captures",
      "get_capture_transcript",
      "search_archive",
      "generate_summary_and_action_items",
      "list_upcoming_calendar",
      "get_project_tracking",
    ]) {
      expect(toolsList).toHaveTextContent(expectedTool);
    }

    const resourcesList = within(mcpCard).getByRole("list", {
      name: "MCP resources",
    });
    const resourceItems = within(resourcesList).getAllByRole("listitem");
    expect(resourceItems).toHaveLength(2);
    expect(resourcesList).toHaveTextContent(
      "voice-harness://workspaces/{id}/captures"
    );
    expect(resourcesList).toHaveTextContent(
      "voice-harness://captures/{id}/transcript"
    );

    // Copy MCP Config snippet
    await user.click(
      within(mcpCard).getByRole("button", { name: "Copy MCP Config" })
    );
    expect(writeTextSpy).toHaveBeenCalledTimes(1);
    expect(writeTextSpy.mock.calls[0]?.[0]).toContain('"voice-harness"');
    expect(writeTextSpy.mock.calls[0]?.[0]).toContain('"--mcp"');
    expect(
      await within(mcpCard).findByText("Copied MCP config JSON")
    ).toBeInTheDocument();

    // Install to Claude Desktop updates status badge to Installed
    await user.click(
      within(mcpCard).getByRole("button", {
        name: "Install to Claude Desktop",
      })
    );
    expect(await within(mcpCard).findByText("Installed")).toBeInTheDocument();
    expect(
      within(mcpCard).getByText('Installed "voice-harness" to Claude Desktop')
    ).toBeInTheDocument();
  });

  it("generates non-destructive Polish Output and Tasks via Agent Worker Provider API without mutating Transcript or echoing API keys", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();

    const secretApiKey = "sk-deepseek-agent-worker-secret-9481";
    client.enqueueMockLlmResponse({
      summary: "Agent Worker distilled PipeWire trait boundary and Wayland tests.",
      contentMd:
        "## Key Decisions\n- Keep PipeWire capture behind AudioCaptureSource.",
      tokensUsed: 520,
      tasks: [
        {
          text: "Publish AudioCaptureSource trait RFC to contributors",
          owner: "Dion",
          sourceMs: 30_000,
        },
      ],
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Switch to Capture without initial Polish Outputs
    const leftPane = screen.getByRole("complementary", {
      name: "Archive and navigation",
    });
    await user.click(
      within(leftPane).getByRole("button", {
        name: /Open Source Wayland Audio Contract Check-in/i,
      })
    );
    expect(
      await screen.findByRole("heading", {
        name: "Open Source Wayland Audio Contract Check-in",
      })
    ).toBeInTheDocument();

    const transcriptTextarea = screen.getByLabelText(
      /Spoken turn by You \(Mic\)/i
    ) as HTMLTextAreaElement;
    const originalSpokenText = transcriptTextarea.value;

    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const agentSection = within(rightPane).getByRole("region", {
      name: "Agent Worker",
    });

    // Configure DeepSeek API key via Providers & keys modal from Agent Worker
    await user.click(
      within(agentSection).getByRole("button", { name: "Providers & keys" })
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Polish providers and profiles",
    });
    const presetGroup = within(dialog).getByRole("group", {
      name: "LLM provider presets",
    });
    await user.click(
      within(presetGroup).getByRole("button", { name: /^DeepSeek\s/i })
    );
    const keyInput = within(dialog).getByLabelText(
      "Provider API key"
    ) as HTMLInputElement;
    await user.click(keyInput);
    await user.paste(secretApiKey);
    await user.click(within(dialog).getByRole("button", { name: "Save key" }));
    expect(
      await within(dialog).findByText("Saved DeepSeek key to keyring")
    ).toBeInTheDocument();
    expect(keyInput.value).toBe("");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    // Ensure raw secret never leaks anywhere in DOM
    expect(document.body.textContent).not.toContain(secretApiKey);

    // Select DeepSeek + Polish Profile in Agent Worker Provider API tab and generate
    await user.selectOptions(
      within(agentSection).getByLabelText("Agent provider"),
      "deepseek"
    );
    await user.selectOptions(
      within(agentSection).getByLabelText("Agent profile"),
      "prof-meeting-distill"
    );
    expect(within(agentSection).getByLabelText("Model override")).toHaveValue(
      "deepseek-chat"
    );

    await user.click(
      within(agentSection).getByRole("button", {
        name: "Generate Summary & Action Items",
      })
    );

    // Non-destructive Polish Output tab appears in center pane
    const polishTab = await screen.findByRole("tab", {
      name: /Meeting Distill & Tasks · v1/i,
    });
    expect(polishTab).toBeInTheDocument();

    // Spoken Transcript block remains untouched
    expect(transcriptTextarea.value).toBe(originalSpokenText);

    // Verify Tasks · This Capture received extracted action item
    const tasksRegion = within(rightPane).getByRole("region", {
      name: "Tasks · This Capture",
    });
    expect(
      await within(tasksRegion).findByText(
        "Publish AudioCaptureSource trait RFC to contributors"
      )
    ).toBeInTheDocument();

    // Switch to Polish Output tab to confirm distilled summary is rendered
    await user.click(polishTab);
    expect(
      await screen.findByText(
        "Agent Worker distilled PipeWire trait boundary and Wayland tests."
      )
    ).toBeInTheDocument();

    // Secret never echoed in DOM after full flow
    expect(document.body.textContent).not.toContain(secretApiKey);
  }, 15_000);
});
