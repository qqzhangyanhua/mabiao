import { describe, expect, it } from "vitest";
import type { OverviewDto } from "../types";
import { costComposition } from "./costComposition";

const palette = {
  input: "#input",
  output: "#output",
  cacheRead: "#read",
  cacheCreation: "#write",
  reasoning: "#premium",
};

function overview(partial: Partial<OverviewDto> = {}): OverviewDto {
  return {
    total_tokens: 0,
    input_tokens: 0,
    output_tokens: 0,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    session_count: 0,
    cost: null,
    cache_savings_usd: null,
    unpriced: true,
    cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
    cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 1 },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
    ...partial,
  };
}

describe("costComposition", () => {
  it("splits standard buckets, a positive speed premium, and native lump cost", () => {
    const mix = costComposition(
      overview({
        cost: 53,
        unpriced: false,
        speed_premium_usd: 22,
        cost_breakdown: { input: 12, output: 12, cache_read: 0, cache_creation: 0 },
        cost_sources: { native: 9, user: 33, snapshot: 11, unpriced_records: 0 },
      }),
      palette,
    );
    expect(mix.kind).toBe("slices");
    if (mix.kind !== "slices") {
      return;
    }
    expect(mix.slices.map((slice) => slice.key)).toEqual([
      "input",
      "output",
      "cache_read",
      "cache_creation",
      "speed_premium",
      "native",
    ]);
    expect(mix.slices.map((slice) => slice.label)).toEqual([
      "输入",
      "输出",
      "缓存读",
      "缓存写",
      "加速溢价",
      "原生整笔费用（未拆口径）",
    ]);
    expect(mix.slices.reduce((sum, slice) => sum + slice.amount, 0)).toBe(55);
    expect(mix.total).toBe(55);
    expect(mix.slices.every((slice) => slice.amount >= 0)).toBe(true);
    expect(mix.slices.find((slice) => slice.key === "speed_premium")?.amount).toBe(22);
  });

  it("keeps a sub-cent speed premium so the slices still add up", () => {
    const mix = costComposition(
      overview({
        cost: 1.00005,
        unpriced: false,
        speed_premium_usd: 0.00005,
        cost_breakdown: { input: 1, output: 0, cache_read: 0, cache_creation: 0 },
        cost_sources: { native: null, user: 1, snapshot: null, unpriced_records: 0 },
      }),
      palette,
    );
    expect(mix.kind).toBe("slices");
    if (mix.kind !== "slices") {
      return;
    }
    expect(mix.slices.some((slice) => slice.key === "speed_premium")).toBe(true);
    expect(mix.slices.reduce((sum, slice) => sum + slice.amount, 0)).toBeCloseTo(1.00005, 8);
  });

  it("omits a zero premium and a zero native lump", () => {
    const mix = costComposition(
      overview({
        cost: 4,
        unpriced: false,
        speed_premium_usd: 0,
        cost_breakdown: { input: 2, output: 2, cache_read: null, cache_creation: null },
        cost_sources: { native: null, user: 4, snapshot: null, unpriced_records: 0 },
      }),
      palette,
    );
    expect(mix.kind).toBe("slices");
    if (mix.kind !== "slices") {
      return;
    }
    expect(mix.slices.map((slice) => slice.key)).toEqual([
      "input",
      "output",
      "cache_read",
      "cache_creation",
    ]);
    expect(mix.total).toBe(4);
  });

  it("is empty when every priced part is missing", () => {
    expect(costComposition(overview(), palette)).toEqual({ kind: "empty" });
  });

  it("shows one native block when the only priced money is a lump", () => {
    const mix = costComposition(
      overview({
        cost: 9,
        unpriced: false,
        speed_premium_usd: 0,
        cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
        cost_sources: { native: 9, user: null, snapshot: null, unpriced_records: 0 },
      }),
      palette,
    );
    expect(mix).toEqual({
      kind: "native_only",
      amount: 9,
      label: "原生整笔费用（未拆口径）",
      color: "#94a3b8",
    });
  });
});
