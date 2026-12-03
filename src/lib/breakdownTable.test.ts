import { describe, expect, it } from "vitest";
import type { LatencyQuantiles, NamedAmount } from "../types";
import {
  filterAndSortBreakdownRows,
  formatSpeedQuantilesSummary,
  formatTtftQuantilesSummary,
  nextBreakdownSort,
} from "./breakdownTable";

const ROWS: NamedAmount[] = [
  { name: "claude-sonnet-4", total_tokens: 500, share: 0.5, cost: 2.0, cache_savings_usd: null, unpriced: false },
  { name: "gpt-5", total_tokens: 300, share: 0.3, cost: 6.0, cache_savings_usd: null, unpriced: false },
  { name: "unknown-local", total_tokens: 200, share: 0.2, cost: null, cache_savings_usd: null, unpriced: true },
];

describe("breakdownTable filter, sort, and latency formatting", () => {
  it("filters instantaneously by model name or project label/path", () => {
    expect(
      filterAndSortBreakdownRows(ROWS, "sonnet", false, "total_tokens", "desc").map((r) => r.name),
    ).toEqual(["claude-sonnet-4"]);

    const projectRows: NamedAmount[] = [
      { name: "/Users/dev/workspace/mabiao", total_tokens: 400, share: 0.8, cost: 1, cache_savings_usd: null, unpriced: false },
      { name: "/Users/dev/workspace/other", total_tokens: 100, share: 0.2, cost: 0.2, cache_savings_usd: null, unpriced: false },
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
});
