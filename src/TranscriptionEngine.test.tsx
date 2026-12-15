import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { createInMemoryIpcClient } from "./lib/ipc";

describe("Voice Harness E1 — Unified Transcription Engine & Serial Job Queue (Seam 4)", () => {
  it("displays Class A / B / C hardware recommendations, Handy & Hugging Face shared GGUF cache, and 1-click model download", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    client.setMockHardwareProfile({
      cpuModel: "AMD Ryzen 7 PRO 4750U",
      logicalCores: 16,
      availableRamMib: 12_288,
      totalRamMib: 16_384,
      hasAvx2: true,
      hasAvx512: false,
      hasVulkan: false,
      vulkanDeviceName: null,
    });

    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    // Open Transcription Engine modal from quiet bottom telemetry bar button
    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    await user.click(within(footer).getByRole("button", { name: "Engine" }));

    const dialog = await screen.findByRole("dialog", {
      name: "Transcription engine and model queue",
    });

    // 1. Hardware Class B recommendation
    const hwSection = within(dialog).getByRole("region", {
      name: "Hardware tier recommendation",
    });
    expect(within(hwSection).getByText("Class B")).toBeInTheDocument();
    expect(
      within(hwSection).getByText(/parakeet-ultra-Q8_0 \(706 MiB\)/i)
    ).toBeInTheDocument();
    expect(within(hwSection).getByText("AVX2")).toBeInTheDocument();

    // 2. Discovered Handy & Hugging Face shared-cache models + bundled Silero VAD v6.2
    const catalogSection = within(dialog).getByRole("region", {
      name: "Discovered local GGUF speech models",
    });
    expect(
      within(catalogSection).getByText("Ready · Bundled")
    ).toBeInTheDocument();
    expect(
      within(catalogSection).getAllByText("Ready · Shared cache").length
    ).toBeGreaterThanOrEqual(2);
    expect(
      within(catalogSection).getByText(
        /com\.pais\.handy\/models\/parakeet-ultra-Q8_0\.gguf/i
      )
    ).toBeInTheDocument();
    expect(
      within(catalogSection).getAllByText("Word Timestamps").length
    ).toBeGreaterThanOrEqual(3);
    expect(within(catalogSection).getByText("CC-BY-4.0")).toBeInTheDocument();
    expect(within(catalogSection).getByText("OpenMDW-1.1")).toBeInTheDocument();

    // 3. 1-click download of Nemotron 3 Diarization transitions to Ready · Local
    await user.click(
      within(catalogSection).getByRole("button", {
        name: "Download Nemotron 3 Diarization",
      })
    );
    expect(
      await within(dialog).findByText(
        /Verified SHA-256 and saved Nemotron-3-Diarization-Q8_0\.gguf/i
      )
    ).toBeInTheDocument();
    expect(
      within(catalogSection).getByText("Ready · Local")
    ).toBeInTheDocument();

    // Close and verify Class A hardware profile grading on re-open
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    client.setMockHardwareProfile({
      cpuModel: "Intel Core i5-8250U",
      logicalCores: 8,
      availableRamMib: 4_096,
      totalRamMib: 8_192,
      hasAvx2: true,
      hasAvx512: false,
      hasVulkan: false,
      vulkanDeviceName: null,
    });

    await user.click(screen.getByRole("button", { name: "Transcribe" }));
    const reopened = await screen.findByRole("dialog", {
      name: "Transcription engine and model queue",
    });
    expect(within(reopened).getByText("Class A")).toBeInTheDocument();
    expect(
      within(reopened).getByText(/Cloud STT or compact Nano Q8_0/i)
    ).toBeInTheDocument();
  });

  it("switches between local GGUF (CPU-only / Vulkan) and Cloud STT, yields during active recording, runs serial queue, and updates bottom telemetry", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    await user.click(within(footer).getByRole("button", { name: "Engine" }));

    const dialog = await screen.findByRole("dialog", {
      name: "Transcription engine and model queue",
    });

    // 1. Default local GGUF CPU-only queue run updates bottom telemetry bar to CPU 34.2x RTF · 684 MiB
    const cpuRadio = within(dialog).getByRole("radio", { name: "CPU-only" });
    expect(cpuRadio).toHaveAttribute("aria-checked", "true");

    await user.click(
      within(dialog).getByRole("button", {
        name: "Transcribe active Capture",
      })
    );

    expect(footer).toHaveTextContent(
      "Model: parakeet-ultra-Q8_0 · Q8_0 (CPU)"
    );
    expect(footer).toHaveTextContent("CPU 34.2x RTF · 684 MiB");

    // 2. Verify live-recording yield behavior in serial job queue
    client.setMockRecordingActive(true);
    await user.click(
      within(dialog).getByRole("button", {
        name: "Transcribe active Capture",
      })
    );
    expect(
      await within(dialog).findByText(
        /yielding CPU until live recording stops/i
      )
    ).toBeInTheDocument();
    client.setMockRecordingActive(false);

    // 3. Configure per-Capture override to Cloud STT (Groq Whisper), save key, and run queue
    await user.click(
      within(dialog).getByRole("button", { name: "This Capture override" })
    );
    await user.click(
      within(dialog).getByRole("radio", { name: "Cloud STT API" })
    );

    await user.selectOptions(
      within(dialog).getByLabelText("Cloud STT provider"),
      "deepgram"
    );
    await user.type(
      within(dialog).getByLabelText("Cloud STT API key"),
      "dg-secret-key-123"
    );
    await user.click(within(dialog).getByRole("button", { name: "Save key" }));

    await user.click(
      within(dialog).getByRole("button", {
        name: "Transcribe active Capture",
      })
    );

    // Bottom telemetry bar reflects Cloud STT model and RTF/RAM readout
    expect(footer).toHaveTextContent("Model: Deepgram · nova-3");
    expect(footer).toHaveTextContent("Cloud 46.8x RTF · 64 MiB");

    // Recent jobs list displays succeeded status
    const recentJobs = within(dialog).getByLabelText("Recent jobs");
    expect(
      within(recentJobs).getAllByText("succeeded").length
    ).toBeGreaterThanOrEqual(2);
  });

  it("tailors Best / Fast / Accurate model recommendations and FLEURS grades to spoken languages and hardware tier", async () => {
    const user = userEvent.setup();
    const client = createInMemoryIpcClient();
    render(<App client={client} />);

    await screen.findByRole("heading", {
      name: "PipeWire Audio Routing and Wayland Scrubbing Sync",
    });

    const footer = screen.getByRole("contentinfo", {
      name: "Engine telemetry and keyboard shortcuts",
    });
    await user.click(within(footer).getByRole("button", { name: "Engine" }));

    const dialog = await screen.findByRole("dialog", {
      name: "Transcription engine and model queue",
    });

    // Add German (de) to Spoken languages
    const langGroup = within(dialog).getByRole("group", {
      name: "Spoken language selection",
    });
    await user.click(
      within(langGroup).getByRole("button", { name: "German (de)" })
    );

    const recList = within(dialog).getByLabelText(
      "Recommended models for system and languages"
    );
    // English-only Parakeet Unified must NOT be recommended when German is selected
    expect(
      within(recList).queryByText("Parakeet Unified English 0.6B")
    ).not.toBeInTheDocument();
    // Multilingual German+English picks and FLEURS grades appear
    expect(
      within(recList).getAllByText(/de: A/i).length
    ).toBeGreaterThanOrEqual(1);

    // Expand full 30+ handy-models catalog and filter to compatible languages
    const catalogSection = within(dialog).getByRole("region", {
      name: "Discovered local GGUF speech models",
    });
    await user.click(
      within(catalogSection).getByRole("button", {
        name: /All catalog models/i,
      })
    );
    expect(
      within(catalogSection).getByText("Canary 180M Flash")
    ).toBeInTheDocument();

    await user.click(
      within(catalogSection).getByRole("button", {
        name: "Compatible languages only",
      })
    );
    expect(
      within(catalogSection).queryByText("Parakeet Unified English 0.6B")
    ).not.toBeInTheDocument();
  });
});

