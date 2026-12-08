import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { defaultOverviewLayout } from "../lib/overviewLayout";
import type {
  ApplicationAnalyticsDto,
  Filter,
  OverviewDto,
  ProviderAnalyticsDto,
} from "../types";
import { ApplicationAnalytics } from "./ApplicationAnalytics";
import { Overview } from "./Overview";
import { ProviderAnalytics } from "./ProviderAnalytics";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve({ rows: [], total: 0 })),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="echarts-stub" />,
}));

const BASE_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-07T23:59:59.999Z",
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

describe("Cache savings USD display across Overview, Application, and Provider views", () => {
  afterEach(() => {
    cleanup();
  });

  it("shows cache savings estimate in Overview KPI and status bar", () => {
    const overview: OverviewDto = {
      total_tokens: 500_000,
      input_tokens: 200_000,
      output_tokens: 100_000,
      cache_read_tokens: 200_000,
      cache_creation_tokens: 0,
      reasoning_tokens: 0,
      session_count: 5,
      cost: 3.2,
      cache_savings_usd: 1.44,
      unpriced: false,
      cost_breakdown: { input: 1.2, output: 1.8, cache_read: 0.2, cache_creation: null },
      cost_sources: { native: null, user: 3.2, snapshot: null, unpriced_records: 0 },
      speed_premium_usd: 0,
      speed_tier_unmet: false,
    };

    render(
      <Overview
        overview={overview}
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

    const cacheHitCard = screen.getByText("缓存命中率").closest("article");
    expect(cacheHitCard?.textContent).toContain("缓存省钱估算 $1.44");
    expect(document.querySelector(".status-bar")?.textContent).toContain("省钱 $1.44");
  });

  it("shows cache savings card and per-source column in ApplicationAnalytics", () => {
    const analytics: ApplicationAnalyticsDto = {
      summary: {
        total_tokens: 1000,
        session_count: 3,
        cache_hit_rate: 0.5,
        average_session_tokens: 333,
        reasoning_share: 0.1,
        cache_savings_usd: 2.75,
        priced_tokens: 1000,
        cost: null,
        unpriced: false,
      },
      by_application: [
        {
          source: "claude",
          application: "Claude Code",
          metrics: {
            total_tokens: 800,
            session_count: 2,
            cache_hit_rate: 0.6,
            average_session_tokens: 400,
            reasoning_share: 0.1,
            cache_savings_usd: 2.75,
            priced_tokens: 800,
            cost: null,
            unpriced: false,
          },
        },
        {
          source: "unknown-cli",
          application: "Unknown CLI",
          metrics: {
            total_tokens: 200,
            session_count: 1,
            cache_hit_rate: null,
            average_session_tokens: 200,
            reasoning_share: null,
            cache_savings_usd: null,
            priced_tokens: 0,
            cost: null,
            unpriced: true,
          },
        },
      ],
      trend: [],
      projects: [],
    };

    render(
      <ApplicationAnalytics
        analytics={analytics}
        grain="day"
        setGrain={() => {}}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
      />,
    );

    const savingsCard = screen.getByText("缓存省钱估算").closest("article");
    expect(savingsCard?.querySelector(".kpi-value")?.textContent).toBe("$2.75");
    expect(screen.getByRole("columnheader", { name: "缓存省钱" })).toBeTruthy();

    const efficiencyBody = screen
      .getByRole("columnheader", { name: "缓存省钱" })
      .closest("table")
      ?.querySelector("tbody") as HTMLElement;
    const claudeRow = within(efficiencyBody).getByText("Claude Code").closest("tr") as HTMLElement;
    expect(claudeRow.textContent).toContain("$2.75");
    const unknownRow = within(efficiencyBody).getByText("Unknown CLI").closest("tr") as HTMLElement;
    expect(within(unknownRow).getAllByText("—").length).toBeGreaterThanOrEqual(1);
  });

  it("shows cache savings KPI card and drawer metric in ProviderAnalytics", async () => {
    const analytics: ProviderAnalyticsDto = {
      summary: {
        provider_count: 1,
        call_count: 8,
        session_count: 2,
        total_tokens: 5000,
        cost: 4.2,
        cache_savings_usd: 0.95,
        unpriced_count: 0,
        cache_hit_rate: 0.5,
        channels: [],
      },
      by_provider: [
        {
          provider: "anthropic",
          display_name: "anthropic",
          channel: "official",
          call_count: 8,
          session_count: 2,
          model_count: 1,
          source_count: 1,
          input_tokens: 2000,
          output_tokens: 1000,
          cache_read_tokens: 2000,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 5000,
          share: 1,
          cost: 4.2,
          cache_savings_usd: 0.95,
          unpriced: false,
          cache_hit_rate: 0.5,
          ttft_ms: 400,
          tokens_per_second: 90,
          top_models: [],
          sources: ["claude"],
        },
      ],
      trend: [],
    };

    render(
      <ProviderAnalytics
        analytics={analytics}
        grain="day"
        setGrain={() => {}}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
      />,
    );

    const kpiCard = screen.getByText("缓存省钱估算").closest("article");
    expect(kpiCard?.querySelector(".kpi-value")?.textContent).toBe("$0.95");

    const providerTable = screen.getByRole("table");
    const providerRow = within(providerTable).getByText("anthropic").closest("tr") as HTMLElement;
    fireEvent.click(providerRow);
    const drawer = await screen.findByRole("dialog", { name: "anthropic" });
    expect(within(drawer).getByText("$0.95")).toBeTruthy();
  });
});
