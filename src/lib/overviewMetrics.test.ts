import { describe, expect, it } from "vitest";
import type { OverviewDto } from "../types";
import { deriveOverviewMetrics } from "./overviewMetrics";

function overview(partial: Partial<OverviewDto> = {}): OverviewDto {
  return {
    total_tokens: 10_000,
    input_tokens: 4,
    output_tokens: 0,
    cache_read_tokens: 9996,
    cache_creation_tokens: 1,
    reasoning_tokens: 0,
    session_count: 1,
    cost: null,
    cache_savings_usd: null,
    unpriced: false,
    cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
    cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 0 },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
    ...partial,
  };
}

const emptyWindow = { data: overview(), previous: null, trend: [], grain: "day" as const, preset: "7" };

describe("deriveOverviewMetrics cost tier notice", () => {
  it("shows the speed premium and the unmet-tier notice on the cost KPI line", () => {
    const metrics = deriveOverviewMetrics({
      ...emptyWindow,
      data: overview({
        cost: 53,
        speed_premium_usd: 22,
        speed_tier_unmet: true,
        cost_breakdown: { input: 11, output: 11, cache_read: 0, cache_creation: 0 },
        cost_sources: { native: 9, user: 33, snapshot: 11, unpriced_records: 0 },
      }),
    });
    expect(metrics.costExtraLine).toContain("加速溢价 $22.00");
    expect(metrics.costExtraLine).toContain("加速档位未命中溢价单价");
    expect(metrics.costKpi.title).toContain("加速溢价 $22.00");
    expect(metrics.costKpi.title).toContain("加速档位未命中溢价单价");
  });

  it("omits the premium and the unmet notice when neither applies", () => {
    const metrics = deriveOverviewMetrics({
      ...emptyWindow,
      data: overview({
        cost: 4,
        speed_premium_usd: 0,
        speed_tier_unmet: false,
        cost_breakdown: { input: 2, output: 2, cache_read: 0, cache_creation: 0 },
        cost_sources: { native: null, user: 4, snapshot: null, unpriced_records: 0 },
      }),
    });
    expect(metrics.costExtraLine).not.toContain("加速溢价");
    expect(metrics.costExtraLine).not.toContain("加速档位未命中溢价单价");
  });
});

describe("deriveOverviewMetrics cache hit display", () => {
  it("caps the KPI and status bar below 1 at 99.9% and shows 100.0% only at exactly 1", () => {
    const almost = deriveOverviewMetrics(emptyWindow);
    expect(almost.cacheHitKpiValue).toBe("99.9%");
    expect(almost.cacheHitRateLabel).toBe("99.9%");

    const nearer = deriveOverviewMetrics({
      ...emptyWindow,
      data: overview({ input_tokens: 1, cache_read_tokens: 9999, cache_creation_tokens: 0 }),
    });
    expect(nearer.cacheHitKpiValue).toBe("99.9%");
    expect(nearer.cacheHitRateLabel).toBe("99.9%");

    const exact = deriveOverviewMetrics({
      ...emptyWindow,
      data: overview({ input_tokens: 0, cache_read_tokens: 100, cache_creation_tokens: 1 }),
    });
    expect(exact.cacheHitKpiValue).toBe("100.0%");
    expect(exact.cacheHitRateLabel).toBe("100.0%");
  });

  it("keeps 无法计算 on the KPI and — on the status bar when the rate cannot be computed", () => {
    const none = deriveOverviewMetrics({
      ...emptyWindow,
      data: overview({ input_tokens: 0, cache_read_tokens: 0, cache_creation_tokens: 10 }),
    });
    expect(none.cacheHitKpiValue).toBe("无法计算");
    expect(none.cacheHitRateLabel).toBe("—");
  });
});
