import { describe, expect, it } from "vitest";
import type { PriceEntry, PriceTable, UnpricedGroupDto } from "../types";
import {
  canInlinePriceModel,
  matchUnpricedCandidate,
  removeInlinePrice,
  resolveInlinePriceDraft,
  upsertInlinePrice,
} from "./inlinePrice";

const EXISTING_TABLE: PriceTable = {
  prices: [
    {
      model: "claude-opus-4",
      provider: null,
      input: 15 / 1_000_000,
      output: 75 / 1_000_000,
      cache_read: 1.5 / 1_000_000,
      cache_creation: 18.75 / 1_000_000,
    },
    {
      model: "my-proxy-model",
      provider: "openrouter",
      input: 0,
      output: 0,
      cache_read: 0,
      cache_creation: 0,
      alias_of: "gpt-4o",
    },
  ],
};

describe("inlinePrice pure helpers", () => {
  it("rejects empty or unlabeled model names", () => {
    expect(canInlinePriceModel("claude-sonnet-4")).toBe(true);
    expect(canInlinePriceModel("")).toBe(false);
    expect(canInlinePriceModel("   ")).toBe(false);
    expect(canInlinePriceModel("（未标注）")).toBe(false);
  });

  it("resolves existing user entry or seeds a fresh draft and upserts without clobbering unrelated prices", () => {
    const existing = resolveInlinePriceDraft(EXISTING_TABLE, {
      model: "my-proxy-model",
      provider: "openrouter",
    });
    expect(existing.existingIndex).toBe(1);
    expect(existing.entry.alias_of).toBe("gpt-4o");

    const fresh = resolveInlinePriceDraft(EXISTING_TABLE, {
      model: "deepseek-v4",
      provider: null,
    });
    expect(fresh.existingIndex).toBeNull();
    expect(fresh.entry).toEqual({
      model: "deepseek-v4",
      provider: null,
      input: 0,
      output: 0,
      cache_read: 0,
      cache_creation: 0,
    });

    const added = upsertInlinePrice(
      EXISTING_TABLE,
      { ...fresh.entry, input: 1 / 1_000_000, output: 2 / 1_000_000 },
      fresh.existingIndex,
    );
    expect(added.prices).toHaveLength(3);
    expect(added.prices[0]?.model).toBe("claude-opus-4");
    expect(added.prices[1]?.model).toBe("my-proxy-model");
    expect(added.prices[2]?.model).toBe("deepseek-v4");

    // Updating an existing entry replaces in place and normalizes alias rows
    const updated = upsertInlinePrice(
      added,
      { ...existing.entry, alias_of: "claude-opus-4", input: 99 },
      existing.existingIndex,
    );
    expect(updated.prices).toHaveLength(3);
    expect(updated.prices[1]).toMatchObject({
      model: "my-proxy-model",
      provider: "openrouter",
      input: 0,
      alias_of: "claude-opus-4",
    });

    const removed = removeInlinePrice(updated, 1);
    expect(removed.prices.map((row) => row.model)).toEqual(["claude-opus-4", "deepseek-v4"]);
  });

  it("matches the best pricable snapshot candidate by model and preferred provider", () => {
    const candA: PriceEntry = {
      model: "gpt-4o",
      provider: null,
      input: 3 / 1_000_000,
      output: 15 / 1_000_000,
      cache_read: 0,
      cache_creation: 0,
      origin: "snapshot",
    };
    const candB: PriceEntry = {
      model: "gpt-4o-mini",
      provider: null,
      input: 0.15 / 1_000_000,
      output: 0.6 / 1_000_000,
      cache_read: 0,
      cache_creation: 0,
      origin: "snapshot",
    };
    const groups: UnpricedGroupDto[] = [
      {
        model: "custom-gpt",
        provider: "relay-a",
        sources: ["codex"],
        total_tokens: 100,
        record_count: 1,
        reason: "pricable",
        candidate: candA,
      },
      {
        model: "custom-gpt",
        provider: "relay-b",
        sources: ["codex"],
        total_tokens: 50,
        record_count: 1,
        reason: "pricable",
        candidate: candB,
      },
    ];

    expect(
      matchUnpricedCandidate(groups, { model: "custom-gpt", provider: "relay-b" })?.candidate?.model,
    ).toBe("gpt-4o-mini");
    expect(
      matchUnpricedCandidate(groups, { model: "custom-gpt", provider: null })?.candidate?.model,
    ).toBe("gpt-4o");
  });
});
