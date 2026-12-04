import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PriceEntry, UnpricedGroupDto } from "../types";
import { UnpricedDiagnosisPanel } from "./UnpricedDiagnosisPanel";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const candidate: PriceEntry = {
  model: "gpt-4o",
  provider: null,
  input: 3 / 1_000_000,
  output: 15 / 1_000_000,
  cache_read: 0.3 / 1_000_000,
  cache_creation: 3.75 / 1_000_000,
  input_above_200k: 6 / 1_000_000,
  origin: "snapshot",
};

const group: UnpricedGroupDto = {
  model: "my-gpt",
  provider: "openrouter",
  sources: ["codex"],
  total_tokens: 100,
  record_count: 1,
  reason: "pricable",
  candidate,
};

describe("UnpricedDiagnosisPanel", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
  });

  it("prefills an alias draft or a hand-written draft and does not apply everything", async () => {
    invokeMock.mockResolvedValue([group]);
    const onChange = vi.fn();
    render(
      <UnpricedDiagnosisPanel prices={{ prices: [] }} onChange={onChange} onPrefillHighlight={vi.fn()} />,
    );

    fireEvent.click(await screen.findByRole("button", { name: "映射为别名（推荐）" }));
    expect(onChange).toHaveBeenLastCalledWith({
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
    });
    expect(
      screen.getByText("已把 my-gpt 预填成别名草稿，尚未写入价目文件。请核对后点保存。"),
    ).toBeTruthy();
    expect(screen.queryByRole("button", { name: /全部套用/ })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "预填手改" }));
    expect(onChange).toHaveBeenLastCalledWith({
      prices: [
        {
          model: "my-gpt",
          provider: "openrouter",
          input: candidate.input,
          output: candidate.output,
          cache_read: candidate.cache_read,
          cache_creation: candidate.cache_creation,
          input_above_200k: candidate.input_above_200k,
        },
      ],
    });
    expect(
      screen.getByText("已把 my-gpt 的单价预填成手工草稿，尚未写入价目文件。请核对后点保存。"),
    ).toBeTruthy();
  });
});
