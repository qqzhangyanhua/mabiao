import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PriceEntry, PriceTable } from "../types";
import { PriceConfigPanel } from "./PriceConfigPanel";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

const target: PriceEntry = {
  model: "gpt-4o",
  provider: null,
  input: 3 / 1_000_000,
  output: 15 / 1_000_000,
  cache_read: 0.3 / 1_000_000,
  cache_creation: 3.75 / 1_000_000,
  input_above_200k: 6 / 1_000_000,
};

function renderPanel(prices: PriceTable, targets: PriceEntry[] | null = [target]) {
  const onChange = vi.fn();
  const view = render(
    <PriceConfigPanel prices={prices} targets={targets} onChange={onChange} onSave={vi.fn()} />,
  );
  return { onChange, ...view };
}

describe("PriceConfigPanel", () => {
  afterEach(() => {
    cleanup();
  });

  it("warns when an alias target is missing and shows read-only rates when it resolves", () => {
    const { rerender, onChange } = renderPanel({
      prices: [
        {
          model: "my-gpt",
          provider: "openrouter",
          input: 0,
          output: 0,
          cache_read: 0,
          cache_creation: 0,
          alias_of: "missing-model",
        },
      ],
    });
    expect(screen.getByText("目标不存在，这条别名不会计价")).toBeTruthy();

    rerender(
      <PriceConfigPanel
        prices={{
          prices: [
            {
              model: "my-gpt",
              provider: "openrouter",
              input: 0,
              output: 0,
              cache_read: 0,
              cache_creation: 0,
              alias_of: "gpt-4o",
            },
          ],
        }}
        targets={[target]}
        onChange={onChange}
        onSave={vi.fn()}
      />,
    );
    expect(screen.getByText(/目标单价（只读）/)).toBeTruthy();
    expect(screen.queryByText("目标不存在，这条别名不会计价")).toBeNull();
    expect(screen.getByText(/输入 >200k/)).toBeTruthy();
  });

  it("opens the advanced editor when those rates were prefilled", () => {
    const { container } = renderPanel({
      prices: [
        {
          model: "my-gpt",
          provider: "openrouter",
          input: 3 / 1_000_000,
          output: 0,
          cache_read: 0,
          cache_creation: 0,
          input_above_200k: 6 / 1_000_000,
        },
      ],
    });
    const details = container.querySelector("details");
    expect(details?.hasAttribute("open")).toBe(true);
    expect(screen.getByLabelText("输入 >200k / 1M")).toBeTruthy();
  });

  it("clears hand-written rates when switching a row to alias mode", () => {
    const { onChange } = renderPanel({
      prices: [
        {
          model: "my-gpt",
          provider: "openrouter",
          input: 5,
          output: 4,
          cache_read: 3,
          cache_creation: 2,
          input_above_200k: 1,
        },
      ],
    });
    fireEvent.click(screen.getByRole("button", { name: "映射为别名" }));
    expect(onChange).toHaveBeenCalledWith({
      prices: [
        {
          model: "my-gpt",
          provider: "openrouter",
          input: 0,
          output: 0,
          cache_read: 0,
          cache_creation: 0,
          alias_of: "",
        },
      ],
    });
  });
});
