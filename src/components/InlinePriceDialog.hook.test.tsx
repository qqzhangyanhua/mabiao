import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { StatefulUsageBackendFake } from "../hooks/usage/usageBackendFake";
import { UsageViewController } from "../hooks/usage/usageViewController";
import type { PriceEntry, PriceTable, UnpricedGroupDto } from "../types";
import { InlinePriceDialog } from "./InlinePriceDialog";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

const SNAPSHOT_TARGET: PriceEntry = {
  model: "gpt-4o",
  provider: null,
  input: 3 / 1_000_000,
  output: 15 / 1_000_000,
  cache_read: 0.3 / 1_000_000,
  cache_creation: 3.75 / 1_000_000,
  origin: "snapshot",
};

const UNPRICED_GROUP: UnpricedGroupDto = {
  model: "silent-model",
  provider: "openrouter",
  sources: ["codex"],
  total_tokens: 500_000,
  record_count: 2,
  reason: "pricable",
  candidate: SNAPSHOT_TARGET,
};

describe("InlinePriceDialog", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "list_alias_targets") {
        return Promise.resolve([SNAPSHOT_TARGET]);
      }
      if (cmd === "get_unpriced_diagnosis") {
        return Promise.resolve([UNPRICED_GROUP]);
      }
      return Promise.resolve([]);
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("loads existing user prices, supports alias mapping from snapshot candidate, saves without clobbering, and immediately refreshes active view costs", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.state.records.push({
      occurred_at: "2026-08-15T10:00:00.000Z",
      source: "codex",
      model: "silent-model",
      provider: "openrouter",
      project: "/app",
      session_id: "sess-unpriced",
      tokens: 1_000_000,
    });
    const controller = new UsageViewController({
      backend,
      initialView: "model",
      initialPreset: "all",
    });
    await controller.refreshActiveView();
    expect(controller.getSnapshot().models.find((m) => m.name === "silent-model")?.unpriced).toBe(
      true,
    );

    const onClose = vi.fn();
    render(
      <InlinePriceDialog
        target={{ model: "silent-model", provider: "openrouter" }}
        loadPrices={controller.loadPrices}
        onSavePrices={controller.savePrices}
        onClose={onClose}
      />,
    );

    const dialog = await screen.findByRole("dialog", { name: /设置单价.*silent-model/ });
    expect(dialog.getAttribute("aria-modal")).toBe("true");

    // Snapshot candidate one-click alias prefill
    fireEvent.click(await screen.findByRole("button", { name: "映射为别名（推荐）" }));
    expect(screen.getByDisplayValue("gpt-4o")).toBeTruthy();
    expect(screen.getByText(/目标单价（只读）/)).toBeTruthy();

    // Switch to manual rate so fake backend computes cost directly ($4 / 1M input)
    fireEvent.click(screen.getByRole("button", { name: "手工单价" }));
    fireEvent.change(screen.getByLabelText("输入 / 1M"), { target: { value: "4" } });

    fireEvent.click(screen.getByRole("button", { name: "保存并刷新" }));

    await waitFor(() => {
      expect(onClose).toHaveBeenCalledTimes(1);
    });

    // Existing prices preserved + new entry added + active model view immediately refreshed
    const savedNames = controller.getSnapshot().prices.prices.map((row) => row.model);
    expect(savedNames).toContain("claude-opus-4");
    expect(savedNames).toContain("silent-model");
    const refreshedModel = controller
      .getSnapshot()
      .models.find((m) => m.name === "silent-model");
    expect(refreshedModel?.unpriced).toBe(false);
    expect(refreshedModel?.cost).toBeCloseTo(4, 6);
  });

  it("saves alias mapping cleanly and closes on Escape in capture phase", async () => {
    const existing: PriceTable = {
      prices: [
        {
          model: "claude-opus-4",
          provider: null,
          input: 15 / 1_000_000,
          output: 75 / 1_000_000,
          cache_read: 0,
          cache_creation: 0,
        },
      ],
    };
    const savePrices = vi.fn(() => Promise.resolve());
    const onClose = vi.fn();

    render(
      <InlinePriceDialog
        target={{ model: "silent-model" }}
        loadPrices={() => Promise.resolve(existing)}
        onSavePrices={savePrices}
        onClose={onClose}
      />,
    );

    await screen.findByRole("button", { name: "映射为别名（推荐）" });
    fireEvent.click(screen.getByRole("button", { name: "映射为别名（推荐）" }));
    fireEvent.click(screen.getByRole("button", { name: "保存并刷新" }));

    await waitFor(() => {
      expect(savePrices).toHaveBeenCalledWith({
        prices: [
          existing.prices[0],
          {
            model: "silent-model",
            provider: null,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_creation: 0,
            alias_of: "gpt-4o",
          },
        ],
      });
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("consumes Escape in capture phase to close without leaking to window listeners", async () => {
    const onClose = vi.fn();
    render(
      <InlinePriceDialog
        target={{ model: "silent-model" }}
        loadPrices={() => Promise.resolve({ prices: [] })}
        onSavePrices={() => Promise.resolve()}
        onClose={onClose}
      />,
    );
    await screen.findByRole("dialog", { name: /设置单价.*silent-model/ });

    const leaked = vi.fn();
    const onWindowKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        leaked();
      }
    };
    window.addEventListener("keydown", onWindowKey);
    try {
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(onClose).toHaveBeenCalledTimes(1);
      expect(leaked).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", onWindowKey);
    }
  });
});
