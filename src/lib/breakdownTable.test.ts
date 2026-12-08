import { describe, expect, it } from "vitest";
import type { Filter, LatencyQuantiles, ModelTrendPoint, NamedAmount } from "../types";
import {
  breakdownChartHeight,
  buildBreakdownExport,
  filterAndSortBreakdownRows,
  formatSpeedQuantilesSummary,
  formatTtftQuantilesSummary,
  modelKpiSparks,
  modelSparkGrain,
  nextBreakdownSort,
} from "./breakdownTable";

const ROWS: NamedAmount[] = [
  { name: "claude-sonnet-4", total_tokens: 500, share: 0.5, cost: 2.0, cache_savings_usd: null, unpriced: false, priced_tokens: 500 },
  { name: "gpt-5", total_tokens: 300, share: 0.3, cost: 6.0, cache_savings_usd: null, unpriced: false, priced_tokens: 300 },
  { name: "unknown-local", total_tokens: 200, share: 0.2, cost: null, cache_savings_usd: null, unpriced: true, priced_tokens: 0 },
];

describe("breakdownTable filter, sort, and latency formatting", () => {
  it("filters instantaneously by model name or project label/path", () => {
    expect(
      filterAndSortBreakdownRows(ROWS, "sonnet", false, "total_tokens", "desc").map((r) => r.name),
    ).toEqual(["claude-sonnet-4"]);

    const projectRows: NamedAmount[] = [
      { name: "/Users/dev/workspace/mabiao", total_tokens: 400, share: 0.8, cost: 1, cache_savings_usd: null, unpriced: false, priced_tokens: 400 },
      { name: "/Users/dev/workspace/other", total_tokens: 100, share: 0.2, cost: 0.2, cache_savings_usd: null, unpriced: false, priced_tokens: 100 },
    ];
    expect(
      filterAndSortBreakdownRows(projectRows, "MABIAO", true, "total_tokens", "desc").map(
        (r) => r.name,
      ),
    ).toEqual(["/Users/dev/workspace/mabiao"]);
  });

  it("sorts by total_tokens, cost, and share while keeping null costs last", () => {
    expect(
      filterAndSortBreakdownRows(ROWS, "", false, "cost", "desc").map((r) => r.name),
    ).toEqual(["gpt-5", "claude-sonnet-4", "unknown-local"]);

    expect(
      filterAndSortBreakdownRows(ROWS, "", false, "cost", "asc").map((r) => r.name),
    ).toEqual(["claude-sonnet-4", "gpt-5", "unknown-local"]);

    expect(
      filterAndSortBreakdownRows(ROWS, "", false, "share", "asc").map((r) => r.name),
    ).toEqual(["unknown-local", "gpt-5", "claude-sonnet-4"]);

    expect(nextBreakdownSort("total_tokens", "desc", "total_tokens")).toEqual({
      sortBy: "total_tokens",
      sortDir: "asc",
    });
    expect(nextBreakdownSort("total_tokens", "asc", "cost")).toEqual({
      sortBy: "cost",
      sortDir: "desc",
    });
  });

  it("formats TTFT and speed quantiles and uses placeholder when sample_count is 0", () => {
    const empty: LatencyQuantiles = { sample_count: 0, mean: null, median: null, p95: null };
    expect(formatTtftQuantilesSummary(empty)).toBe("—");
    expect(formatSpeedQuantilesSummary(empty)).toBe("—");
    expect(formatTtftQuantilesSummary(undefined)).toBe("—");
    expect(formatSpeedQuantilesSummary(undefined)).toBe("—");

    const ttft: LatencyQuantiles = { sample_count: 5, mean: 400, median: 300, p95: 1200 };
    expect(formatTtftQuantilesSummary(ttft)).toBe("≈300ms / ≈1.2s / ≈400ms");

    const speed: LatencyQuantiles = { sample_count: 5, mean: 240, median: 200, p95: 450 };
    expect(formatSpeedQuantilesSummary(speed)).toBe("≈200 / ≈450 / ≈240 tok/s");
  });

  it("sorts effective rate by priced tokens and keeps a missing rate last", () => {
    const rows: NamedAmount[] = [
      { name: "full", total_tokens: 1_000_000, share: 0.5, cost: 6, cache_savings_usd: null, unpriced: false, priced_tokens: 1_000_000 },
      { name: "partial", total_tokens: 1_000_000, share: 0.5, cost: 4, cache_savings_usd: null, unpriced: true, priced_tokens: 500_000 },
      { name: "none", total_tokens: 100, share: 0, cost: null, cache_savings_usd: null, unpriced: true, priced_tokens: 0 },
    ];
    expect(filterAndSortBreakdownRows(rows, "", false, "effective_rate", "desc").map((row) => row.name)).toEqual([
      "partial",
      "full",
      "none",
    ]);
    expect(filterAndSortBreakdownRows(rows, "", false, "effective_rate", "asc").map((row) => row.name)).toEqual([
      "full",
      "partial",
      "none",
    ]);
  });

  it("exports the blended rate text the model table shows", () => {
    const rows: NamedAmount[] = [
      {
        name: "partial",
        total_tokens: 1_000_000,
        share: 1,
        cost: 2,
        cache_savings_usd: null,
        unpriced: true,
        priced_tokens: 500_000,
      },
    ];
    const table = buildBreakdownExport(rows, true, new Map());
    expect(table.headers[4]).toBe("综合 $/1M");
    expect(table.rows[0]?.[4]).toBe("$4.00*");
    expect(buildBreakdownExport(rows, false, new Map()).headers).not.toContain("综合 $/1M");
  });

  it("picks hour grain for short windows and derives 4 model KPI sparklines", () => {
    const base: Filter = {
      from: "2026-08-01T00:00:00.000Z",
      to: "2026-08-01T23:59:59.000Z",
      sources: [],
      models: [],
      projects: [],
      providers: [],
    };
    expect(modelSparkGrain(base)).toBe("hour");
    expect(modelSparkGrain({ ...base, to: "2026-08-08T00:00:00.000Z" })).toBe("day");
    expect(modelSparkGrain({ ...base, from: null, to: null })).toBe("day");

    const single: ModelTrendPoint[] = [
      { bucket: "2026-08-01", model_count: 2, total_tokens: 100, cost: 1, cache_savings_usd: 0.2 },
    ];
    expect(modelKpiSparks(single)).toEqual({});

    const series: ModelTrendPoint[] = [
      { bucket: "2026-08-01", model_count: 2, total_tokens: 100, cost: 1.5, cache_savings_usd: 0.2 },
      { bucket: "2026-08-02", model_count: 4, total_tokens: 350, cost: null, cache_savings_usd: null },
    ];
    expect(modelKpiSparks(series)).toEqual({
      models: [2, 4],
      tokens: [100, 350],
      cost: [1.5, 0],
      savings: [0.2, 0],
    });
    expect(
      modelKpiSparks(series.map((p) => ({ ...p, cost: null, cache_savings_usd: null }))),
    ).toEqual({
      models: [2, 4],
      tokens: [100, 350],
      cost: undefined,
      savings: undefined,
    });

    expect(breakdownChartHeight(2)).toBe(230);
    expect(breakdownChartHeight(6)).toBe(308);
    expect(breakdownChartHeight(20)).toBe(520);
  });
});
