import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Multi-Provider BYOK Polish & Cross-Workspace Tasks (Issue #14)", () => {
  it("displays all 4 built-in Polish Profiles with Model-Fit tier badges and supports custom Polish Profile CRUD", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    await user.click(screen.getByRole("button", { name: "+ Polish" }));

    const picker = screen.getByRole("group", { name: "Select Polish Profile" });
    expect(
      within(picker).getByRole("button", { name: "Meeting Distill & Tasks" })
    ).toBeInTheDocument();
    expect(
      within(picker).getByRole("button", { name: "Clean Monologue" })
    ).toBeInTheDocument();
    expect(
      within(picker).getByRole("button", {
        name: "Technical ADR / Spec Draft",
      })
    ).toBeInTheDocument();
    expect(
      within(picker).getByRole("button", { name: "Journal Reflection" })
    ).toBeInTheDocument();

    // Assert exact Model-Fit tier badges
    expect(
      within(picker).getAllByText(
        "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Qwen 8B"
      ).length
    ).toBe(2);
    expect(
      within(picker).getByText("Deep Reasoning · Claude Sonnet / DeepSeek R1")
    ).toBeInTheDocument();
    expect(
      within(picker).getByText(
        "Small-Model Friendly · DeepSeek V3 / Gemini Flash / Local 8B"
      )
    ).toBeInTheDocument();

    // Create a custom Polish Profile via + Custom Profile modal tab
    await user.click(
      within(picker).getByRole("button", { name: "+ Custom Profile" })
    );

    const dialog = await screen.findByRole("dialog", {
      name: "Polish providers and profiles",
    });
    const profNameInput = within(dialog).getByLabelText("Profile name");
    await user.click(profNameInput);
    await user.paste("Linux Incident Postmortem");

    const profDescInput = within(dialog).getByLabelText("Profile description");
    await user.click(profDescInput);
    await user.paste("Root cause, timeline, and remediation tasks");

    await user.selectOptions(
      within(dialog).getByLabelText("Model-fit tier"),
      "deep_reasoning"
    );
    await user.selectOptions(
      within(dialog).getByLabelText("Default provider"),
      "deepseek"
    );
    const modelInput = within(dialog).getByLabelText("Default model");
    await user.clear(modelInput);
    await user.paste("deepseek-reasoner");

    const instrInput = within(dialog).getByLabelText("Profile instructions");
    await user.click(instrInput);
    await user.paste("Synthesize an objective Linux audio incident postmortem.");

    await user.click(
      within(dialog).getByRole("button", { name: "Save Polish Profile" })
    );

    expect(
      await within(dialog).findByText(
        'Created Polish Profile "Linux Incident Postmortem"'
      )
    ).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    // Re-open + Polish picker and verify the custom profile + Deep Reasoning badge appear
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    const updatedPicker = screen.getByRole("group", {
      name: "Select Polish Profile",
    });
    expect(
      within(updatedPicker).getByRole("button", {
        name: "Linux Incident Postmortem",
      })
    ).toBeInTheDocument();
    expect(
      within(updatedPicker).getAllByText(
        "Deep Reasoning · Claude Sonnet / DeepSeek R1"
      ).length
    ).toBe(2);
  }, 20_000);

  it("configures BYOK provider keys and endpoints across Anthropic, Gemini, DeepSeek/Chinese, and Local Ollama without echoing secrets", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Explicitly selecting Anthropic without a saved key shows a calm inline error notice
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    const picker = screen.getByRole("group", { name: "Select Polish Profile" });
    await user.selectOptions(
      within(picker).getByLabelText("Polish provider"),
      "anthropic"
    );
    await user.click(
      within(picker).getByRole("button", {
        name: "Technical ADR / Spec Draft",
      })
    );

    const alertBanner = await screen.findByRole("alert");
    expect(alertBanner).toHaveTextContent(
      "No API key connected for Anthropic"
    );

    // Open Providers & keys directly from the inline alert banner
    await user.click(
      within(alertBanner).getByRole("button", { name: "Providers & keys" })
    );

    const dialog = await screen.findByRole("dialog", {
      name: "Polish providers and profiles",
    });
    const presetGroup = within(dialog).getByRole("group", {
      name: "LLM provider presets",
    });

    // Verify Big 3, OpenRouter, Chinese presets, and Local are all present
    for (const label of [
      "Anthropic",
      "OpenAI",
      "Google Gemini",
      "OpenRouter",
      "DeepSeek",
      "Qwen / DashScope",
      "Moonshot / Kimi",
      "Zhipu / GLM",
      "MiniMax",
      "Local OpenAI-compatible",
    ]) {
      expect(
        within(presetGroup).getByRole("button", {
          name: new RegExp(`^${label}\\s`, "i"),
        })
      ).toBeInTheDocument();
    }

    // 1. Save Anthropic key — verify input clears immediately and never echoes the raw key
    const antKeySecret = "sk-ant-ui-secret-never-echo-999";
    const keyInput = within(dialog).getByLabelText(
      "Provider API key"
    ) as HTMLInputElement;
    await user.clear(keyInput);
    await user.paste(antKeySecret);
    await user.click(within(dialog).getByRole("button", { name: "Save key" }));

    expect(
      await within(dialog).findByText("Saved Anthropic key to keyring")
    ).toBeInTheDocument();
    expect(keyInput.value).toBe("");
    expect(dialog.textContent).not.toContain(antKeySecret);

    // 2. Configure Google Gemini key
    await user.click(
      within(presetGroup).getByRole("button", { name: /^Google Gemini\s/i })
    );
    const geminiKeyInput = within(dialog).getByLabelText("Provider API key");
    await user.click(geminiKeyInput);
    await user.paste("AIzaSyGeminiUiKey123");
    await user.click(within(dialog).getByRole("button", { name: "Save key" }));
    expect(
      await within(dialog).findByText("Saved Google Gemini key to keyring")
    ).toBeInTheDocument();

    // 3. Configure DeepSeek (Chinese preset) with deepseek-reasoner
    await user.click(
      within(presetGroup).getByRole("button", { name: /^DeepSeek\s/i })
    );
    expect(
      (within(dialog).getByLabelText("Provider base URL") as HTMLInputElement)
        .value
    ).toBe("https://api.deepseek.com/v1");
    const dsKeyInput = within(dialog).getByLabelText("Provider API key");
    await user.click(dsKeyInput);
    await user.paste("sk-deepseek-ui-key");
    await user.click(within(dialog).getByRole("button", { name: "Save key" }));
    await user.click(
      within(dialog).getByRole("button", { name: "deepseek-reasoner" })
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Save endpoint" })
    );
    expect(
      await within(dialog).findByText("Updated DeepSeek endpoint settings")
    ).toBeInTheDocument();

    // 4. Configure keyless Local OpenAI-compatible (Ollama & llama-server quick presets)
    await user.click(
      within(presetGroup).getByRole("button", {
        name: /^Local OpenAI-compatible\s/i,
      })
    );
    const localPresets = within(dialog).getByRole("group", {
      name: "Local server quick presets",
    });
    await user.click(
      within(localPresets).getByRole("button", { name: /llama-server/i })
    );
    expect(
      (within(dialog).getByLabelText("Provider base URL") as HTMLInputElement)
        .value
    ).toBe("http://127.0.0.1:8080/v1");
    await user.click(
      within(localPresets).getByRole("button", { name: /Ollama/i })
    );
    expect(
      (within(dialog).getByLabelText("Provider base URL") as HTMLInputElement)
        .value
    ).toBe("http://127.0.0.1:11434/v1");
    await user.click(
      within(dialog).getByLabelText("Use as active default Polish provider")
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Save endpoint" })
    );

    await user.click(within(dialog).getByRole("button", { name: "Close" }));
  }, 20_000);

  it("runs + Polish v1 and v2 incorporating Editor Notes without mutating Transcript, increments token telemetry, deduplicates tasks, and jumps across Workspace tasks", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    await client.setLlmProviderApiKey("deepseek", "sk-ds-e2e");
    await client.configureLlmProvider({
      providerId: "deepseek",
      selectedModel: "deepseek-chat",
      setAsActive: true,
    });

    // Queue structured LLM responses for v1 and v2
    client.enqueueMockLlmResponse({
      summary: "v1 summary: keep PipeWire behind a clean Rust trait.",
      contentMd: "- Isolate Linux PipeWire adapter behind AudioCaptureSource.",
      tokensUsed: 610,
      tasks: [
        {
          text: "Document PipeWire passive node contract for contributors",
          owner: "Alex",
          sourceMs: 45_000,
        },
      ],
    });
    client.enqueueMockLlmResponse({
      summary:
        "v2 summary: added Flatpak portal.app_id checklist from Editor Note.",
      contentMd:
        "- Isolate Linux PipeWire adapter.\n- Add Flatpak portal.app_id guidance.",
      tokensUsed: 740,
      tasks: [
        {
          // Duplicate of v1 open task (case + punctuation variation) -> must deduplicate!
          text: "  document pipewire passive node contract for contributors! ",
          owner: "Alex",
          sourceMs: 45_000,
        },
        {
          text: "Add Flatpak portal.app_id priority example to docs",
          owner: "Dion",
          sourceMs: 60_000,
        },
      ],
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Select a Capture with 0 initial Polish Outputs: "Open Source Wayland Audio Contract Check-in"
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

    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    // Initial seeded Engineering tokens: 3,420 + 980 = 4,400 tok
    expect(footer).toHaveTextContent("Polish: 4,400 tok");

    const transcriptTextarea = screen.getByLabelText(
      /Spoken turn by You \(Mic\)/i
    ) as HTMLTextAreaElement;
    const originalSpokenText = transcriptTextarea.value;

    // --- Run v1 ---
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    await user.click(
      screen.getByRole("button", { name: "Meeting Distill & Tasks" })
    );

    expect(
      await screen.findByRole("tab", {
        name: /Meeting Distill & Tasks · v1/i,
      })
    ).toBeInTheDocument();
    // Bottom telemetry incremented by +610 -> 5,010 tok
    expect(footer).toHaveTextContent("Polish: 5,010 tok");
    // Spoken Transcript remains untouched
    expect(transcriptTextarea.value).toBe(originalSpokenText);

    // Attach a high-priority Editor Note to block at 00:00 before running v2
    await user.click(
      screen.getByRole("button", { name: "Add Editor Note at 00:00" })
    );
    const noteInput = screen.getByLabelText("Editor Note input at 00:00");
    await user.click(noteInput);
    await user.paste("Highlight Flatpak portal.app_id matching order");
    await user.click(screen.getByRole("button", { name: "Save note" }));

    // --- Run v2 ---
    await user.click(screen.getByRole("button", { name: "+ Polish" }));
    await user.click(
      screen.getByRole("button", { name: "Meeting Distill & Tasks" })
    );

    const v2Tab = await screen.findByRole("tab", {
      name: /Meeting Distill & Tasks · v2/i,
    });
    expect(v2Tab).toBeInTheDocument();
    // Bottom telemetry incremented by +740 -> 5,750 tok
    expect(footer).toHaveTextContent("Polish: 5,750 tok");
    // Spoken Transcript is still byte-for-byte untouched
    expect(transcriptTextarea.value).toBe(originalSpokenText);

    // Verify outbound v2 prompt received both the Transcript and the Editor Note
    const recordedPrompts = client.getRecordedPolishPrompts();
    expect(recordedPrompts.length).toBe(2);
    expect(recordedPrompts[1].userPrompt).toContain(
      "AUTHORITATIVE USER EDITOR NOTES (HIGH PRIORITY INTENT):"
    );
    expect(recordedPrompts[1].userPrompt).toContain(
      "Highlight Flatpak portal.app_id matching order"
    );
    expect(recordedPrompts[1].userPrompt).toContain(originalSpokenText);

    // Inspect v2 Polish Output sibling tab, then return to Transcript
    await user.click(v2Tab);
    expect(
      await screen.findByText(
        "v2 summary: added Flatpak portal.app_id checklist from Editor Note."
      )
    ).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Transcript" }));
    expect(
      (
        screen.getByLabelText(
          /Spoken turn by You \(Mic\)/i
        ) as HTMLTextAreaElement
      ).value
    ).toBe(originalSpokenText);

    // Verify task deduplication in RightHorizonPane -> Tasks · This Capture
    const rightPane = screen.getByRole("complementary", {
      name: "Upcoming schedule and Workspace tasks",
    });
    const thisCaptureTasks = within(rightPane).getByRole("region", {
      name: "Tasks · This Capture",
    });
    expect(
      within(thisCaptureTasks).getAllByText(
        /Document PipeWire passive node contract for contributors/i
      ).length
    ).toBe(1);
    expect(
      within(thisCaptureTasks).getByText(
        "Add Flatpak portal.app_id priority example to docs"
      )
    ).toBeInTheDocument();

    // Jump to timestamp within current Capture (01:00 = 60,000 ms)
    await user.click(
      within(thisCaptureTasks).getByRole("button", { name: "Jump to 01:00" })
    );
    expect(screen.getByText(/01:00 \/ 08:00/)).toBeInTheDocument();

    // Switch to another Capture and verify our newly extracted tasks appear under Open Across Workspace,
    // and clicking a task's source link jumps straight back to that Capture and spoken second!
    await user.click(
      within(leftPane).getByRole("button", {
        name: /PipeWire Audio Routing and Wayland Scrubbing Sync/i,
      })
    );
    expect(
      await screen.findByRole("heading", {
        name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
      })
    ).toBeInTheDocument();

    const openAcrossSection = within(rightPane).getByRole("region", {
      name: "Open Across Workspace",
    });
    expect(
      within(openAcrossSection).getByText(
        "Add Flatpak portal.app_id priority example to docs"
      )
    ).toBeInTheDocument();

    const jumpBackBtn = within(openAcrossSection).getByRole("button", {
      name: /Open Source Wayland Audio Contract Check-in · 01:00/i,
    });
    await user.click(jumpBackBtn);

    expect(
      await screen.findByRole("heading", {
        name: "Open Source Wayland Audio Contract Check-in",
      })
    ).toBeInTheDocument();
    expect(screen.getByText(/01:00 \/ 08:00/)).toBeInTheDocument();
  }, 20_000);
});
