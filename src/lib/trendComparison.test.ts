import type { LineSeriesOption } from "echarts";
import { describe, expect, it } from "vitest";
import type { Filter, SeriesPoint } from "../types";
import { metricTrendOption } from "./trendMetric";
import {
  alignPreviousTrendPoints,
  buildMergedTrendComparison,
  formatTrendBucketCacheHitRate,
  previousEqualRangeFilter,
  trendBucketCacheHitRate,
} from "./trendComparison";

function makePoint(
  bucket: string,
  overrides: Partial<SeriesPoint> = {},
): SeriesPoint {
  return {
    bucket,
    total_tokens: 100,
    input_tokens: 60,
    output_tokens: 40,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: 1,
    cache_savings_usd: null,
    ...overrides,
  };
}

describe("previousEqualRangeFilter", () => {
  it("returns null for open-ended filters and shifts inclusive/rolling ranges without overlap", () => {
    const openFilter: Filter = {
      from: null,
      to: null,
      sources: ["claude"],
      models: [],
      projects: [],
      providers: [],
    };
    expect(previousEqualRangeFilter(openFilter)).toBeNull();

    const inclusiveWeek: Filter = {
      from: "2026-08-08T00:00:00.000Z",
      to: "2026-08-14T23:59:59.999Z",
      sources: ["claude"],
      models: ["claude-sonnet-4"],
      projects: ["/work/app"],
      providers: ["anthropic"],
    };
    expect(previousEqualRangeFilter(inclusiveWeek)).toEqual({
      ...inclusiveWeek,
      from: "2026-08-01T00:00:00.000Z",
      to: "2026-08-07T23:59:59.999Z",
    });

    const rollingWeek: Filter = {
      ...openFilter,
      from: "2026-08-08T12:00:00.000Z",
      to: "2026-08-15T12:00:00.000Z",
    };
    expect(previousEqualRangeFilter(rollingWeek)).toEqual({
      ...rollingWeek,
      from: "2026-08-01T12:00:00.000Z",
      to: "2026-08-08T11:59:59.999Z",
    });
  });
});

describe("alignPreviousTrendPoints and dashed comparison series", () => {
  it("aligns previous day buckets with sparse zeros and renders dashed overlay in metricTrendOption", () => {
    const filter: Filter = {
      from: "2026-08-08T00:00:00.000Z",
      to: "2026-08-14T23:59:59.999Z",
      sources: [],
      models: [],
      projects: [],
      providers: [],
    };
    const prevFilter = previousEqualRangeFilter(filter)!;
    const current = [
      makePoint("2026-08-08", { total_tokens: 200 }),
      makePoint("2026-08-10", { total_tokens: 150 }),
      makePoint("2026-08-14", { total_tokens: 300 }),
    ];
    const previous = [
      makePoint("2026-08-01", { total_tokens: 120 }),
      makePoint("2026-08-07", { total_tokens: 90 }),
    ];

    const aligned = alignPreviousTrendPoints(current, previous, filter, prevFilter, "day", "total");
    expect(aligned).toEqual([
      { bucket: "2026-08-01", value: 120 },
      { bucket: "2026-08-03", value: 0 },
      { bucket: "2026-08-07", value: 90 },
    ]);

    const option = metricTrendOption(current, "total", "dark", aligned);
    const series = option.series as LineSeriesOption[];
    const primary = series.filter((item) => !item.silent);
    const splines = series.filter((item) => item.silent);
    expect(primary).toHaveLength(2);
    expect(primary[0]?.name).toBe("总量");
    expect(primary[1]?.name).toBe("上一周期");
    expect(primary[1]?.lineStyle?.type).toBe("dashed");
    expect(primary[1]?.data).toEqual([120, 0, 90]);
    expect(splines).toHaveLength(2);
    expect(splines[1]?.lineStyle?.type).toBe("dashed");
  });

  it("retains sparse previous-period buckets and aligns sub-grain windows on month grain", () => {
    const filter: Filter = {
      from: "2026-08-08T00:00:00.000Z",
      to: "2026-08-14T23:59:59.999Z",
      sources: [],
      models: [],
      projects: [],
      providers: [],
    };
    const prevFilter = previousEqualRangeFilter(filter)!;

    // 2026-08-02 (shifts to 2026-08-09) has usage in previous period while current period has none on 08-09
    const mergedDay = buildMergedTrendComparison(
      [makePoint("2026-08-08", { total_tokens: 200 })],
      [
        makePoint("2026-08-01", { total_tokens: 120 }),
        makePoint("2026-08-02", { total_tokens: 75 }),
      ],
      filter,
      prevFilter,
      "day",
      "total",
    );
    expect(mergedDay.chartPoints.map((p) => p.bucket)).toEqual(["2026-08-08", "2026-08-09"]);
    expect(mergedDay.chartPoints.map((p) => p.total_tokens)).toEqual([200, 0]);
    expect(mergedDay.previousSeries).toEqual([
      { bucket: "2026-08-01", value: 120 },
      { bucket: "2026-08-02", value: 75 },
    ]);

    // 7-day range within August with grain="month": prev 08-01..07 bucket "2026-08" maps to "2026-08"
    const mergedMonth = buildMergedTrendComparison(
      [makePoint("2026-08", { total_tokens: 500 })],
      [makePoint("2026-08", { total_tokens: 340 })],
      filter,
      prevFilter,
      "month",
      "total",
    );
    expect(mergedMonth.chartPoints.map((p) => p.bucket)).toEqual(["2026-08"]);
    expect(mergedMonth.previousSeries).toEqual([{ bucket: "2026-08", value: 340 }]);
  });
});

describe("trendBucketCacheHitRate", () => {
  it("returns placeholder when cache is absent or denominator is zero, and percentage otherwise", () => {
    const noCache = makePoint("2026-08-01", {
      input_tokens: 100,
      cache_read_tokens: 0,
      cache_creation_tokens: 0,
    });
    expect(trendBucketCacheHitRate(noCache)).toBeNull();
    expect(formatTrendBucketCacheHitRate(noCache)).toBe("—");

    const zeroDenom = makePoint("2026-08-02", {
      input_tokens: 0,
      cache_read_tokens: 0,
      cache_creation_tokens: 50,
    });
    expect(trendBucketCacheHitRate(zeroDenom)).toBeNull();
    expect(formatTrendBucketCacheHitRate(zeroDenom)).toBe("—");

    const writeOnlyWithInput = makePoint("2026-08-03", {
      input_tokens: 80,
      cache_read_tokens: 0,
      cache_creation_tokens: 20,
    });
    expect(trendBucketCacheHitRate(writeOnlyWithInput)).toBe(0);
    expect(formatTrendBucketCacheHitRate(writeOnlyWithInput)).toBe("0.0%");

    const normalHit = makePoint("2026-08-04", {
      input_tokens: 60,
      cache_read_tokens: 40,
      cache_creation_tokens: 0,
    });
    expect(trendBucketCacheHitRate(normalHit)).toBeCloseTo(0.4, 6);
    expect(formatTrendBucketCacheHitRate(normalHit)).toBe("40.0%");
  });

  it("caps a bucket strictly below 1 at 99.9% and shows 100.0% only at exactly 1", () => {
    const almost = makePoint("2026-08-05", {
      input_tokens: 4,
      cache_read_tokens: 9996,
      cache_creation_tokens: 1,
    });
    expect(formatTrendBucketCacheHitRate(almost)).toBe("99.9%");

    const nearer = makePoint("2026-08-06", {
      input_tokens: 1,
      cache_read_tokens: 9999,
      cache_creation_tokens: 0,
    });
    expect(formatTrendBucketCacheHitRate(nearer)).toBe("99.9%");

    const exact = makePoint("2026-08-07", {
      input_tokens: 0,
      cache_read_tokens: 100,
      cache_creation_tokens: 1,
    });
    expect(formatTrendBucketCacheHitRate(exact)).toBe("100.0%");
  });
});
