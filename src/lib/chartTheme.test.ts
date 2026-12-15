import { describe, expect, it } from "vitest";
import type { ProviderRow, ProviderTrendPoint } from "../types";
import { openDimensionColor } from "./chartColors";
import {
  areaTrendOption,
  donutOption,
  donutTooltipPosition,
  providerDonutOption,
  providerDonutSlices,
  providerStackedTrendOption,
  providerTrendSeries,
} from "./chartTheme";

const wideTooltip = {
  contentSize: [220, 48],
  viewSize: [160, 160],
};

describe("donutTooltipPosition", () => {
  it("keeps the box to the right of a left-side hover", () => {
    const [x, y] = donutTooltipPosition([20, 40], null, null, null, wideTooltip);
    expect(x).toBe(32);
    expect(y).toBeGreaterThanOrEqual(0);
  });

  it("does not flip left when the box is wider than the chart", () => {
    const [x] = donutTooltipPosition([30, 80], null, null, null, wideTooltip);
    expect(x).toBeGreaterThan(30);
  });

  it("clamps vertically inside the chart", () => {
    const [, yTop] = donutTooltipPosition([40, 4], null, null, null, wideTooltip);
    expect(yTop).toBe(0);
    const [, yBottom] = donutTooltipPosition([40, 158], null, null, null, wideTooltip);
    expect(yBottom + 48).toBeLessThanOrEqual(160);
  });
});

describe("donutOption tooltip", () => {
  it("appends to body and prefers the right side so panel overflow cannot clip names", () => {
    const option = donutOption([
      { name: "cursor-grok-4.6-high-fast", value: 971_668_192, color: "#8b6cff" },
    ]);
    expect(option.tooltip).toMatchObject({
      trigger: "item",
      appendTo: "body",
      confine: false,
      position: donutTooltipPosition,
    });
  });

  it("formats the full model name and share", () => {
    const option = donutOption([{ name: "claude-4.5-sonnet", value: 10, color: "#3b82f6" }]);
    const tooltip = option.tooltip;
    if (!tooltip || Array.isArray(tooltip) || typeof tooltip.formatter !== "function") {
      throw new Error("expected a tooltip formatter");
    }
    const format = tooltip.formatter as (
      params: { name: string; value: number; percent: number },
      ticket: string,
    ) => string;
    expect(
      format({ name: "cursor-grok-4.6-high-fast", value: 971_668_192, percent: 19.3 }, ""),
    ).toBe("cursor-grok-4.6-high-fast<br/>971.67M (19.3%)");
  });
});

describe("areaTrendOption tooltip", () => {
  it("formats grouped USD and sub-cent 4-decimal USD in series point tooltip", () => {
    const option = areaTrendOption([
      {
        bucket: "2026-08-01",
        total_tokens: 1_000,
        input_tokens: 800,
        output_tokens: 200,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        cost: 94_502.41,
        cache_savings_usd: null,
      },
      {
        bucket: "2026-08-02",
        total_tokens: 100,
        input_tokens: 80,
        output_tokens: 20,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        cost: 0.0031,
        cache_savings_usd: null,
      },
    ]);
    const tooltip = option.tooltip;
    if (!tooltip || Array.isArray(tooltip) || typeof tooltip.formatter !== "function") {
      throw new Error("expected a tooltip formatter");
    }
    const format = tooltip.formatter as (params: { dataIndex: number }[], ticket: string) => string;
    expect(format([{ dataIndex: 0 }], "")).toContain("费用 $94,502.41");
    expect(format([{ dataIndex: 1 }], "")).toContain("费用 $0.0031");
  });
});

function makeProviderRow(overrides: Partial<ProviderRow> & { provider: string }): ProviderRow {
  const { provider, ...rest } = overrides;
  return {
    provider,
    display_name: provider || "（未标注）",
    channel: provider ? "official" : "unlabeled",
    call_count: 10,
    session_count: 2,
    model_count: 1,
    source_count: 1,
    input_tokens: 1000,
    output_tokens: 200,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: 1200,
    share: 0.5,
    cost: 2,
    cache_savings_usd: null,
    unpriced: false,
    cache_hit_rate: null,
    ttft_ms: null,
    tokens_per_second: null,
    top_models: [],
    sources: [],
    ...rest,
  };
}

describe("provider trend and donut charts", () => {
  const providers: ProviderRow[] = [
    makeProviderRow({ provider: "xai", total_tokens: 600, share: 0.6, cost: 3.0 }),
    makeProviderRow({ provider: "google", total_tokens: 300, share: 0.3, cost: 1.0 }),
    makeProviderRow({ provider: "", channel: "unlabeled", total_tokens: 100, share: 0.1, cost: null, unpriced: true }),
  ];

  it("shares hash-locked colors between trend series and donut slices", () => {
    const series = providerTrendSeries(providers);
    const tokenSlices = providerDonutSlices(providers, "tokens");
    expect(series.map((item) => item.color)).toEqual(
      providers.map((row) => openDimensionColor("provider", row.provider || row.display_name)),
    );
    expect(tokenSlices.map((item) => item.color)).toEqual(series.map((item) => item.color));
    expect(tokenSlices.map((item) => Number(item.share.toFixed(2)))).toEqual([0.6, 0.3, 0.1]);

    const costSlices = providerDonutSlices(providers, "cost");
    expect(costSlices.map((item) => item.key)).toEqual(["xai", "google"]);
    expect(costSlices.map((item) => item.share)).toEqual([0.75, 0.25]);
  });

  it("rounds the top visible stacked bar segment per bucket", () => {
    const trend: ProviderTrendPoint[] = [
      {
        bucket: "2026-08-14",
        total_tokens: 500,
        total_cost: 2.0,
        token_values: { xai: 500 },
        cost_values: { xai: 2.0 },
      },
      {
        bucket: "2026-08-15",
        total_tokens: 400,
        total_cost: 2.0,
        token_values: { xai: 100, google: 300 },
        cost_values: { xai: 1.0, google: 1.0 },
      },
    ];
    const option = providerStackedTrendOption(trend, providers, "tokens", "light");
    const series = option.series as { data: unknown[] }[];
    // Bucket 0 only has xai (series 0), so series 0 bucket 0 gets rounded corners
    expect(series[0].data[0]).toEqual({ value: 500, itemStyle: { borderRadius: [6, 6, 0, 0] } });
    // Bucket 1 has xai + google (series 1 on top), so series 0 bucket 1 stays plain and series 1 bucket 1 is rounded
    expect(series[0].data[1]).toBe(100);
    expect(series[1].data[1]).toEqual({ value: 300, itemStyle: { borderRadius: [6, 6, 0, 0] } });
  });

  it("formats provider donut tooltip according to metric", () => {
    const costSlices = providerDonutSlices(providers, "cost");
    const option = providerDonutOption(costSlices, "cost", "light");
    const tooltip = option.tooltip;
    if (!tooltip || Array.isArray(tooltip) || typeof tooltip.formatter !== "function") {
      throw new Error("expected donut tooltip formatter");
    }
    const format = tooltip.formatter as (
      params: { name: string; value: number; percent: number },
      ticket: string,
    ) => string;
    expect(format({ name: "xai", value: 3, percent: 75 }, "")).toBe("xai<br/>$3.00 (75.0%)");
  });
});
