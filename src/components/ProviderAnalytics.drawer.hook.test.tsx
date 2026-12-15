import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Filter, ProviderAnalyticsDto, UsageCallPage } from "../types";
import { ProviderAnalytics } from "./ProviderAnalytics";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: ({ option }: { option?: { series?: { type?: string }[] } }) => {
    const kind = option?.series?.[0]?.type === "pie" ? "provider-donut-chart" : "provider-trend-chart";
    return <div data-testid={kind} />;
  },
}));

const BASE_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-31T23:59:59.999Z",
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const ANALYTICS: ProviderAnalyticsDto = {
  summary: {
    provider_count: 2,
    call_count: 15,
    session_count: 4,
    total_tokens: 10000,
    cost: 6.5,
    cache_savings_usd: 1.25,
    unpriced_count: 1,
    cache_hit_rate: 0.65,
    channels: [
      {
        channel: "official",
        provider_count: 1,
        call_count: 10,
        total_tokens: 7000,
        share: 0.7,
        cost: 5.0,
        unpriced: false,
      },
      {
        channel: "relay",
        provider_count: 1,
        call_count: 5,
        total_tokens: 3000,
        share: 0.3,
        cost: 1.5,
        unpriced: true,
      },
    ],
  },
  by_provider: [
    {
      provider: "anthropic",
      display_name: "anthropic",
      channel: "official",
      call_count: 10,
      session_count: 3,
      model_count: 1,
      source_count: 1,
      input_tokens: 2000,
      output_tokens: 1000,
      cache_read_tokens: 4000,
      cache_creation_tokens: 0,
      reasoning_tokens: 0,
      total_tokens: 7000,
      share: 0.7,
      cost: 5.0,
      cache_savings_usd: 1.25,
      unpriced: false,
      cache_hit_rate: 0.667,
      ttft_ms: 820,
      tokens_per_second: 88,
      top_models: [
        {
          name: "claude-sonnet-4",
          total_tokens: 7000,
          share: 1,
          cost: 5.0,
          cache_savings_usd: 1.25,
          unpriced: false,
          priced_tokens: 7000,
        },
      ],
      sources: ["claude"],
    },
    {
      provider: "openrouter",
      display_name: "openrouter",
      channel: "relay",
      call_count: 5,
      session_count: 1,
      model_count: 1,
      source_count: 1,
      input_tokens: 2500,
      output_tokens: 500,
      cache_read_tokens: 0,
      cache_creation_tokens: 0,
      reasoning_tokens: 0,
      total_tokens: 3000,
      share: 0.3,
      cost: 1.5,
      cache_savings_usd: null,
      unpriced: true,
      cache_hit_rate: null,
      ttft_ms: 450,
      tokens_per_second: 120,
      top_models: [
        {
          name: "gpt-5",
          total_tokens: 3000,
          share: 1,
          cost: 1.5,
          cache_savings_usd: null,
          unpriced: true,
          priced_tokens: 3000,
        },
      ],
      sources: ["opencode"],
    },
  ],
  trend: [
    {
      bucket: "2026-08-14",
      total_tokens: 4000,
      total_cost: 2.5,
      total_cache_savings_usd: 0.45,
      token_values: { anthropic: 4000 },
      cost_values: { anthropic: 2.5 },
    },
    {
      bucket: "2026-08-15",
      total_tokens: 6000,
      total_cost: 4.0,
      total_cache_savings_usd: 0.8,
      token_values: { anthropic: 3000, openrouter: 3000 },
      cost_values: { anthropic: 2.5, openrouter: 1.5 },
    },
  ],
};

function callPage(provider: string): UsageCallPage {
  return {
    total: 1,
    rows: [
      {
        occurred_at: "2026-08-15T10:00:00.000Z",
        source: provider === "openrouter" ? "opencode" : "claude",
        model: provider === "openrouter" ? "gpt-5" : "claude-sonnet-4",
        provider,
        project: "/work/demo",
        session_id: `sess-${provider}`,
        input_tokens: 1000,
        output_tokens: 200,
        cache_read_tokens: 500,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: 1700,
        cost: 0.5,
        unpriced: false,
        ttft_ms: 600,
        tokens_per_second: 95,
      },
    ],
  };
}

function providerRow(label: string): HTMLTableRowElement {
  const row = screen
    .getAllByText(label)
    .map((node) => node.closest("tr"))
    .find((node): node is HTMLTableRowElement => node instanceof HTMLTableRowElement);
  if (!row) {
    throw new Error(`missing provider row ${label}`);
  }
  return row;
}

describe("接口统计独立视图与右侧抽屉", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((_cmd, args) => {
      const filter = (args as { filter?: Filter } | undefined)?.filter;
      const provider = filter?.providers?.[0] ?? "anthropic";
      return Promise.resolve(callPage(provider));
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders 4 KPI sparklines, unpriced diagnosis + channel band, trend + donut charts, and filters rows by channel click", () => {
    const onOpenUnpricedDiagnosis = vi.fn();
    render(
      <ProviderAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
        onOpenUnpricedDiagnosis={onOpenUnpricedDiagnosis}
      />,
    );

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();
    expect(screen.getByText("官方 1 · 中转 1")).toBeTruthy();
    expect(document.querySelectorAll(".provider-kpis .kpi")).toHaveLength(4);
    expect(document.querySelectorAll(".provider-kpis svg.spark")).toHaveLength(4);
    expect(screen.getByTestId("provider-trend-chart")).toBeTruthy();
    expect(screen.getByTestId("provider-donut-chart")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "接口用量分布" })).toBeTruthy();

    // 第二行左侧单价未配置诊断卡可点击跳转全库诊断
    const unpricedBtn = screen.getByRole("button", { name: /单价未配置.*1 项/ });
    fireEvent.click(unpricedBtn);
    expect(onOpenUnpricedDiagnosis).toHaveBeenCalledTimes(1);

    // 明细表包含调用数、Token 用量、缓存命中、速度、首字与费用
    const anthropicTr = providerRow("anthropic");
    expect(within(anthropicTr).getByText("10")).toBeTruthy();
    expect(within(anthropicTr).getByText("7,000")).toBeTruthy();
    expect(within(anthropicTr).getByText("66.7%")).toBeTruthy();
    expect(within(anthropicTr).getByText("≈88 tok/s")).toBeTruthy();
    expect(within(anthropicTr).getByText("≈820ms")).toBeTruthy();
    expect(within(anthropicTr).getByText("$5.00")).toBeTruthy();

    // 点击中转占比卡片，联动过滤下方接口表
    const relayCard = screen.getByRole("button", { name: /中转.*30\.0%/ });
    fireEvent.click(relayCard);
    expect(relayCard.getAttribute("aria-pressed")).toBe("true");
    const tbodyRows = screen.getAllByRole("row").slice(1);
    expect(tbodyRows).toHaveLength(1);
    expect(within(tbodyRows[0]).getByText("openrouter")).toBeTruthy();

    // 再次点击取消渠道筛选
    fireEvent.click(relayCard);
    expect(screen.getAllByRole("row").slice(1)).toHaveLength(2);
  });

  it("hides unpriced card when unpriced_count is 0 and opens drawer from donut legend click", async () => {
    const pricedOnly: ProviderAnalyticsDto = {
      ...ANALYTICS,
      summary: { ...ANALYTICS.summary, unpriced_count: 0 },
    };
    render(
      <ProviderAnalytics
        analytics={pricedOnly}
        grain="day"
        setGrain={vi.fn()}
        theme="light"
        filter={BASE_FILTER}
        revision="r1"
      />,
    );

    expect(screen.queryByText("单价未配置")).toBeNull();
    const donutItem = screen.getByRole("button", { name: /openrouter.*30\.0%/ });
    fireEvent.click(donutItem);
    expect(screen.getByRole("dialog", { name: "openrouter" })).toBeTruthy();
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "get_usage_calls_page",
        expect.objectContaining({
          filter: { ...BASE_FILTER, providers: ["openrouter"] },
        }),
      );
    });
  });

  it("opens right drawer on row click with model breakdown and scoped calls, supports prev/next and global filter", async () => {
    const onApplyGlobalProvider = vi.fn();
    const onOpenConversation = vi.fn();
    render(
      <ProviderAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
        onApplyGlobalProvider={onApplyGlobalProvider}
        onOpenConversation={onOpenConversation}
      />,
    );

    const anthropicRow = providerRow("anthropic");
    fireEvent.click(anthropicRow);

    const drawer = screen.getByRole("dialog", { name: "anthropic" });
    expect(drawer.getAttribute("aria-modal")).toBe("true");
    expect(within(drawer).getByText("claude-sonnet-4")).toBeTruthy();
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "get_usage_calls_page",
        expect.objectContaining({
          filter: { ...BASE_FILTER, providers: ["anthropic"] },
        }),
      );
    });

    fireEvent.click(within(drawer).getByRole("button", { name: "设为全局筛选" }));
    expect(onApplyGlobalProvider).toHaveBeenCalledWith("anthropic");

    // 切到下一个接口（openrouter）
    const nextBtn = screen.getByRole<HTMLButtonElement>("button", { name: "下一接口" });
    fireEvent.click(nextBtn);
    expect(screen.getByRole("dialog", { name: "openrouter" })).toBeTruthy();
    await waitFor(() => {
      expect(invokeMock).toHaveBeenLastCalledWith(
        "get_usage_calls_page",
        expect.objectContaining({
          filter: { ...BASE_FILTER, providers: ["openrouter"] },
        }),
      );
    });

    // 点遮罩关闭抽屉并还原焦点到最后查看的行
    fireEvent.click(screen.getByTestId("provider-detail-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(providerRow("openrouter"));
  });

  it("opens inline price settings from model breakdown rows inside the provider drawer", () => {
    const onSetPrice = vi.fn();
    render(
      <ProviderAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
        onSetPrice={onSetPrice}
      />,
    );

    fireEvent.click(providerRow("openrouter"));
    const drawer = screen.getByRole("dialog", { name: "openrouter" });
    fireEvent.click(within(drawer).getByRole("button", { name: "设置单价…" }));
    expect(onSetPrice).toHaveBeenCalledWith({ model: "gpt-5", provider: "openrouter" });
  });
});
