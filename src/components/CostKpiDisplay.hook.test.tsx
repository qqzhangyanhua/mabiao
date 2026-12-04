import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { defaultOverviewLayout } from "../lib/overviewLayout";
import type { Filter, NamedAmount, OverviewDto, SeriesPoint } from "../types";
import { Breakdown } from "./Breakdown";
import { Overview } from "./Overview";
import { Trend } from "./Trend";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve({ rows: [], total: 0 })),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="echarts-stub" />,
}));

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

function makeOverview(cost: number | null, unpriced = false): OverviewDto {
  return {
    total_tokens: 1_000_000,
    input_tokens: 600_000,
    output_tokens: 400_000,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    session_count: 10,
    cost,
    cache_savings_usd: null,
    unpriced,
    cost_breakdown: {
      input: cost != null ? cost * 0.4 : null,
      output: cost != null ? cost * 0.6 : null,
      cache_read: null,
      cache_creation: null,
    },
    cost_sources: {
      native: null,
      user: cost,
      snapshot: null,
      unpriced_records: unpriced ? 1 : 0,
    },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
  };
}

describe("KPI USD compact formatting and exact hover tooltips", () => {
  afterEach(() => {
    cleanup();
  });

  it("compacts Overview cost KPI >= $100,000 while keeping exact grouped USD in title and status bar", () => {
    render(
      <Overview
        overview={makeOverview(125_432.1)}
        billingWindows={null}
        officialQuota={null}
        cursorAccountUsage={null}
        previous={null}
        trend={[]}
        heatmap={[]}
        heatmapRange={{ from: "2026-08-01", to: "2026-08-07" }}
        models={[]}
        projects={[]}
        sessions={[]}
        grain="day"
        preset="7"
        updatedAt={null}
        live={false}
        theme="dark"
        onGrain={() => {}}
        onOpenConversations={() => {}}
        onOpenCursor={() => {}}
        layout={defaultOverviewLayout()}
        onLayoutChange={() => {}}
        onHiddenOfficialProvidersChange={() => {}}
        detectedSources={[]}
        onOfficialQuota={() => {}}
        onQuotaError={() => {}}
      />,
    );

    const kpiLabel = screen.getByText("总费用估算");
    const card = kpiLabel.closest("article, button");
    expect(card).not.toBeNull();
    expect(card?.querySelector(".kpi-value")?.textContent).toBe("$125.4K");
    const title = card?.getAttribute("title") ?? "";
    expect(title).toContain("$125,432.10");
    expect(title).toContain("输入 $50,172.84");
    expect(screen.getByText("$125,432.10")).toBeTruthy();
  });

  it("divides Overview daily average by 7 days for last_week even with sparse trend buckets", () => {
    render(
      <Overview
        overview={{ ...makeOverview(50), total_tokens: 700_000 }}
        billingWindows={null}
        officialQuota={null}
        cursorAccountUsage={null}
        previous={null}
        trend={[
          {
            bucket: "2026-08-03",
            total_tokens: 700_000,
            input_tokens: 400_000,
            output_tokens: 300_000,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            reasoning_tokens: 0,
            cost: 50,
            cache_savings_usd: null,
          },
        ]}
        heatmap={[]}
        heatmapRange={{ from: "2026-08-01", to: "2026-08-07" }}
        models={[]}
        projects={[]}
        sessions={[]}
        grain="day"
        preset="last_week"
        updatedAt={null}
        live={false}
        theme="dark"
        onGrain={() => {}}
        onOpenConversations={() => {}}
        onOpenCursor={() => {}}
        layout={defaultOverviewLayout()}
        onLayoutChange={() => {}}
        onHiddenOfficialProvidersChange={() => {}}
        detectedSources={[]}
        onOfficialQuota={() => {}}
        onQuotaError={() => {}}
      />,
    );

    const dailyCard = screen.getByText("日均 Token 使用量").closest("article, button");
    expect(dailyCard?.querySelector(".kpi-value")?.textContent).toBe("100K");
  });

  it("formats Breakdown cost KPI with compact abbreviation >= $100,000 and exact hover title", () => {
    const rows: NamedAmount[] = [
      {
        name: "claude-opus-4",
        total_tokens: 1_000_000,
        share: 1,
        cost: 125_432.1,
        cache_savings_usd: null,
        unpriced: false,
        priced_tokens: 1_000_000,
      },
    ];
    render(<Breakdown title="按模型统计" icon="model" rows={rows} theme="dark" />);

    const card = screen.getByText("合计费用").closest("article, button");
    expect(card).not.toBeNull();
    expect(card?.querySelector(".kpi-value")?.textContent).toBe("$125.4K");
    expect(card?.getAttribute("title")).toBe("$125,432.10");
    expect(screen.getByText("125,432.1000")).toBeTruthy();
  });

  it("formats Breakdown cost KPI < $100,000 with en-US grouping and no raw ungrouped dollar string", () => {
    const rows: NamedAmount[] = [
      {
        name: "claude-opus-4",
        total_tokens: 500_000,
        share: 1,
        cost: 94_502.41,
        cache_savings_usd: null,
        unpriced: false,
        priced_tokens: 500_000,
      },
    ];
    render(<Breakdown title="按模型统计" icon="model" rows={rows} theme="dark" />);

    const card = screen.getByText("合计费用").closest("article, button");
    expect(card?.querySelector(".kpi-value")?.textContent).toBe("$94,502.41");
    expect(card?.getAttribute("title")).toBeNull();
  });

  it("compacts Trend total cost KPI >= $100,000 with exact hover title and grouped table cells", () => {
    const points: SeriesPoint[] = [
      {
        bucket: "2026-08-01",
        total_tokens: 5_000_000,
        input_tokens: 3_000_000,
        output_tokens: 2_000_000,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        cost: 1_254_321.5,
        cache_savings_usd: null,
      },
    ];
    render(
      <Trend
        grain="day"
        setGrain={() => {}}
        points={points}
        theme="dark"
        filter={EMPTY_FILTER}
        revision="r1"
      />,
    );

    const card = screen.getByText("区间已知费用").closest("article, button");
    expect(card).not.toBeNull();
    expect(card?.querySelector(".kpi-value")?.textContent).toBe("$1.25M");
    expect(card?.getAttribute("title")).toBe("$1,254,321.50");
    expect(screen.getByText("$1,254,321.50")).toBeTruthy();
  });
});
