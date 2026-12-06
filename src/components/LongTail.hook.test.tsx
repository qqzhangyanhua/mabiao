import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { EChartsOption } from "echarts";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BRAND_CHART_COLORS } from "../generated/displayIdentity";
import { speedHistFromSamples } from "../lib/speedHist";
import type {
  ApplicationAnalyticsDto,
  Filter,
  ModelLatencyBenchmark,
  NamedAmount,
  ProviderAnalyticsDto,
  ProviderRow,
} from "../types";
import { ApplicationAnalytics } from "./ApplicationAnalytics";
import { Breakdown } from "./Breakdown";
import { OverviewTrend } from "./OverviewTrend";
import { ProviderAnalytics } from "./ProviderAnalytics";
import { TokenDisplayBasisProvider } from "./TokenDisplayBasis";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();
const chartSink = vi.hoisted(() => ({
  lastOption: undefined as EChartsOption | undefined,
  lastClick: undefined as ((params: unknown) => void) | undefined,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: ({
    option,
    onEvents,
  }: {
    option: EChartsOption;
    onEvents?: Record<string, (params: unknown) => void>;
  }) => {
    chartSink.lastOption = option;
    chartSink.lastClick = onEvents?.click;
    return <div data-testid="chart-stub" />;
  },
}));

const FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-31T23:59:59.999Z",
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

function modelAmount(
  name: string,
  total: number,
  share: number,
  overrides: Partial<NamedAmount> = {},
): NamedAmount {
  return {
    name,
    total_tokens: total,
    share,
    non_cache_tokens: Math.round(total * 0.5),
    non_cache_share: share,
    cost: 1.0,
    cache_savings_usd: 0.1,
    unpriced: false,
    priced_tokens: total,
    ...overrides,
  };
}

function providerItem(
  name: string,
  total: number,
  share: number,
  samples: number[],
): ProviderRow {
  return {
    provider: name,
    display_name: name,
    channel: "relay",
    call_count: Math.max(1, samples.length),
    session_count: 1,
    model_count: 1,
    source_count: 1,
    input_tokens: Math.round(total * 0.5),
    output_tokens: Math.round(total * 0.2),
    cache_read_tokens: Math.round(total * 0.3),
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: total,
    share,
    non_cache_tokens: Math.round(total * 0.7),
    non_cache_share: share,
    cost: 0.5,
    cache_savings_usd: null,
    unpriced: false,
    cache_hit_rate: 0.375,
    ttft_ms: null,
    tokens_per_second: samples[0] ?? null,
    speed_hist: speedHistFromSamples(samples),
    speed_absent_reason: samples.length === 0 ? "decode_below_min" : null,
    top_models: [],
    sources: ["claude"],
  };
}

describe("long-tail Other folding, pooled speedHist median, and combined #515/#516/#521 interactions", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    chartSink.lastOption = undefined;
    chartSink.lastClick = undefined;
    invokeMock.mockResolvedValue({ rows: [], total: 0, total_tokens: 0, last_ended: null });
  });

  afterEach(() => {
    cleanup();
  });

  it("folds low-share models into expandable Other with true speedHist pooled median, drawer drilldown, inline pricing, and without_cache basis", async () => {
    const rows: NamedAmount[] = [
      modelAmount("claude-sonnet-4", 50_000, 0.5, { non_cache_tokens: 20_000 }),
      modelAmount("gpt-5", 30_000, 0.3, { non_cache_tokens: 15_000 }),
      modelAmount("gemini-2.5-pro", 18_500, 0.185, { non_cache_tokens: 10_000 }),
      modelAmount("tail-steady", 700, 0.007, { non_cache_tokens: 300 }),
      modelAmount("tail-fast", 500, 0.005, { non_cache_tokens: 200 }),
      modelAmount("tail-unpriced", 300, 0.003, {
        non_cache_tokens: 150,
        cost: null,
        unpriced: true,
        priced_tokens: 0,
      }),
    ];
    const benchmarks: ModelLatencyBenchmark[] = [
      {
        model: "tail-steady",
        ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
        tokens_per_second: { sample_count: 100, median: 30, p95: 32, mean: 30 },
        speed_hist: speedHistFromSamples(Array.from({ length: 100 }, () => 30)),
      },
      {
        model: "tail-fast",
        ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
        tokens_per_second: { sample_count: 1, median: 300, p95: 300, mean: 300 },
        speed_hist: speedHistFromSamples([300]),
      },
      {
        model: "tail-unpriced",
        ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
        tokens_per_second: { sample_count: 0, median: null, p95: null, mean: null },
        speed_hist: { count: 0 },
        speed_absent_reason: "output_below_min",
      },
    ];
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_model_latency_benchmarks") {
        return Promise.resolve(benchmarks);
      }
      return Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null });
    });

    const onFilterItem = vi.fn();
    const onSetPrice = vi.fn();
    const { rerender } = render(
      <TokenDisplayBasisProvider basis="with_cache">
        <Breakdown
          title="按模型"
          icon="model"
          dimension="model"
          rows={rows}
          filter={FILTER}
          revision="r1"
          theme="dark"
          onFilterItem={onFilterItem}
          onSetPrice={onSetPrice}
        />
      </TokenDisplayBasisProvider>,
    );

    const otherRow = await waitFor(() => {
      const el = screen.getByText("其他（3 项）").closest("tr") as HTMLTableRowElement;
      expect(el.textContent).toContain("≈30 tok/s");
      return el;
    });
    expect(otherRow.getAttribute("aria-expanded")).toBe("false");
    expect(otherRow.textContent).toContain("(101次)");
    expect(otherRow.textContent).toContain("1,500");
    expect(within(otherRow).getByTitle("池化中位数 · 有效样本 101 次")).toBeTruthy();

    // Tail rows are hidden while collapsed
    const table = document.querySelector(".breakdown-detail-panel table") as HTMLElement;
    expect(within(table).queryByText("tail-unpriced")).toBeNull();

    // Clicking the Other bar (index 0 in reversed bar chart) expands Other without firing lent filter
    act(() => {
      chartSink.lastClick?.({ dataIndex: 0 });
    });
    expect(onFilterItem).not.toHaveBeenCalled();
    expect(otherRow.getAttribute("aria-expanded")).toBe("true");

    // Keyboard Enter collapses and clicking the row re-expands Other
    fireEvent.keyDown(otherRow, { key: "Enter" });
    expect(otherRow.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(otherRow);
    expect(otherRow.getAttribute("aria-expanded")).toBe("true");

    // Expanded tail items are fully accessible: inline price + #516 absent reason + drawer drilldown
    const unpricedRow = within(table).getByText("tail-unpriced").closest("tr") as HTMLTableRowElement;
    const speedCell = unpricedRow.querySelectorAll("td.timing-col")[1];
    expect(speedCell?.getAttribute("title")).toBe("输出不足 100 token，出字速度不展示");

    fireEvent.click(within(unpricedRow).getByRole("button", { name: "设置单价…" }));
    expect(onSetPrice).toHaveBeenCalledWith({ model: "tail-unpriced" });
    expect(screen.queryByRole("dialog")).toBeNull();

    fireEvent.click(unpricedRow);
    expect(await screen.findByRole("dialog", { name: "tail-unpriced" })).toBeTruthy();

    // Switching to #515 without_cache updates both BreakdownTopRankPanel and Other row totals
    rerender(
      <TokenDisplayBasisProvider basis="without_cache">
        <Breakdown
          title="按模型"
          icon="model"
          dimension="model"
          rows={rows}
          filter={FILTER}
          revision="r1"
          theme="dark"
          onFilterItem={onFilterItem}
          onSetPrice={onSetPrice}
        />
      </TokenDisplayBasisProvider>,
    );
    expect(screen.getByText("其他（3 项）").closest("tr")?.textContent).toContain("650");
    const rankList = document.querySelector(".rank-list") as HTMLElement;
    expect(rankList.textContent).toContain("20,000");
    expect(rankList.textContent).not.toContain("50,000");
  });

  it("folds low-share providers with pooled standard median and expandable legend + rows", () => {
    const providers: ProviderRow[] = [
      providerItem("anthropic", 50_000, 0.5, [90]),
      providerItem("openai", 30_000, 0.3, [85]),
      providerItem("openrouter", 18_500, 0.185, [70]),
      providerItem("relay-a", 700, 0.007, [40, 40]),
      providerItem("relay-b", 500, 0.005, [80, 80]),
      providerItem("relay-c", 300, 0.003, []),
    ];
    const analytics: ProviderAnalyticsDto = {
      summary: {
        provider_count: 6,
        call_count: 10,
        session_count: 6,
        total_tokens: 100_000,
        cost: 3,
        cache_savings_usd: null,
        unpriced_count: 0,
        cache_hit_rate: 0.4,
        channels: [],
      },
      by_provider: providers,
      trend: [
        {
          bucket: "2026-08-15",
          total_tokens: 100_000,
          total_cost: 3,
          token_values: { anthropic: 50_000, "relay-a": 700, "relay-b": 500, "relay-c": 300 },
          cost_values: {},
        },
      ],
    };

    render(
      <ProviderAnalytics
        analytics={analytics}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={FILTER}
        revision="r1"
      />,
    );

    // Trend legend Other chip expands to show folded providers
    const legendToggle = screen.getByRole("button", { name: "展开其他 3 个接口" });
    expect(legendToggle.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(legendToggle);
    expect(legendToggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("relay-a")).toBeTruthy();

    // Table Other row computes pooled standard median of [40, 40, 80, 80] => ~60 tok/s
    const table = document.querySelector(".provider-table") as HTMLElement;
    const otherRow = within(table).getByText("其他（3 项）").closest("tr") as HTMLTableRowElement;
    expect(otherRow.textContent).toContain("≈60 tok/s");
    expect(within(otherRow).getByTitle("池化中位数 · 有效样本 4 次")).toBeTruthy();

    // Expanding table Other row gives access to folded provider drawer
    fireEvent.click(otherRow);
    const relayRow = within(table).getByText("relay-c").closest("tr") as HTMLTableRowElement;
    expect(within(relayRow).getByTitle("流式时长不足 200ms，出字速度不展示")).toBeTruthy();
    fireEvent.click(relayRow);
    expect(screen.getByRole("dialog", { name: "relay-c" })).toBeTruthy();
  });

  it("expands OverviewTrend Other legend models with lent filter and inline pricing", () => {
    const models: NamedAmount[] = [
      modelAmount("claude-sonnet-4", 500, 0.5),
      modelAmount("gpt-5", 300, 0.3),
      modelAmount("gemini-2.5-pro", 150, 0.15),
      modelAmount("tail-a", 30, 0.03),
      modelAmount("tail-unpriced", 20, 0.02, { unpriced: true, cost: null, priced_tokens: 0 }),
    ];
    const onModelClick = vi.fn();
    const onSetPrice = vi.fn();

    render(
      <OverviewTrend
        trend={[]}
        models={models}
        totalTokens={1000}
        grain="day"
        theme="dark"
        onGrain={vi.fn()}
        onModelClick={onModelClick}
        onSetPrice={onSetPrice}
      />,
    );

    const toggle = screen.getByRole("button", { name: "展开其他 2 个模型" });
    expect(screen.queryByText("tail-unpriced")).toBeNull();

    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: /tail-a/ }));
    expect(onModelClick).toHaveBeenCalledWith("tail-a");

    fireEvent.click(screen.getByRole("button", { name: "设置单价…" }));
    expect(onSetPrice).toHaveBeenCalledWith({ model: "tail-unpriced" });
  });

  it("uses ADR 0028 BRAND_CHART_COLORS for ApplicationAnalytics legend swatches and folds long-tail sources", () => {
    const mkApp = (source: string, application: string, tokens: number) => ({
      source,
      application,
      metrics: {
        total_tokens: tokens,
        session_count: 1,
        cache_hit_rate: null,
        average_session_tokens: tokens,
        reasoning_share: null,
        cache_savings_usd: null,
        priced_tokens: tokens,
        cost: null,
        unpriced: false,
      },
    });
    const analytics: ApplicationAnalyticsDto = {
      summary: mkApp("claude", "Claude Code", 100_000).metrics,
      by_application: [
        mkApp("claude", "Claude Code", 60_000),
        mkApp("codex", "Codex", 30_000),
        mkApp("gemini", "Gemini CLI", 8_500),
        mkApp("pi", "Pi", 800),
        mkApp("omp", "OMP", 700),
      ],
      trend: [
        {
          bucket: "2026-08-15",
          total_tokens: 100_000,
          values: { claude: 60_000, codex: 30_000, gemini: 8_500, pi: 800, omp: 700 },
        },
      ],
      projects: [],
    };

    const { container } = render(
      <ApplicationAnalytics
        analytics={analytics}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={FILTER}
        revision="r1"
      />,
    );

    const swatches = container.querySelectorAll<HTMLElement>(".application-trend-legend .application-trend-swatch");
    // jsdom serializes hex to rgb(...)
    expect(swatches[0]?.style.background).toBeTruthy();
    // Verify exact ADR 0028 mapping via temporary element normalization
    const toCssColor = (hex: string) => {
      const probe = document.createElement("span");
      probe.style.background = hex;
      return probe.style.background;
    };
    expect(swatches[0]?.style.background).toBe(toCssColor(BRAND_CHART_COLORS.claude));
    expect(swatches[1]?.style.background).toBe(toCssColor(BRAND_CHART_COLORS.codex));
    expect(swatches[2]?.style.background).toBe(toCssColor(BRAND_CHART_COLORS.gemini));

    const otherBtn = screen.getByRole("button", { name: "展开其他 2 个来源" });
    fireEvent.click(otherBtn);
    expect(otherBtn.getAttribute("aria-expanded")).toBe("true");
    const subSwatches = container.querySelectorAll<HTMLElement>(".legend-other-list .application-trend-swatch");
    expect(subSwatches).toHaveLength(2);
    expect(subSwatches[0]?.style.background).toBe(toCssColor(BRAND_CHART_COLORS.pi));
    expect(subSwatches[1]?.style.background).toBe(toCssColor(BRAND_CHART_COLORS.omp));
  });

  it("shows exact #516 pooled speed_absent_reason tooltip on Breakdown Other row when all folded models lack valid speed samples", async () => {
    const rows: NamedAmount[] = [
      modelAmount("claude-sonnet-4", 50_000, 0.5),
      modelAmount("gpt-5", 30_000, 0.3),
      modelAmount("gemini-2.5-pro", 19_000, 0.19),
      modelAmount("tail-a", 600, 0.006),
      modelAmount("tail-b", 400, 0.004),
    ];
    const benchmarks: ModelLatencyBenchmark[] = [
      {
        model: "tail-a",
        ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
        tokens_per_second: { sample_count: 0, median: null, p95: null, mean: null },
        speed_hist: { count: 0 },
        speed_absent_reason: "output_below_min",
      },
      {
        model: "tail-b",
        ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
        tokens_per_second: { sample_count: 0, median: null, p95: null, mean: null },
        speed_hist: { count: 0 },
        speed_absent_reason: "decode_below_min",
      },
    ];
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_model_latency_benchmarks") {
        return Promise.resolve(benchmarks);
      }
      return Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null });
    });

    render(
      <Breakdown
        title="按模型"
        icon="model"
        dimension="model"
        rows={rows}
        filter={FILTER}
        revision="r2"
        theme="dark"
      />,
    );

    const otherRow = await waitFor(() => {
      const el = screen.getByText("其他（2 项）").closest("tr") as HTMLTableRowElement;
      const speedCell = el.querySelectorAll("td.timing-col")[1];
      expect(speedCell?.getAttribute("title")).toBe("流式时长不足 200ms，出字速度不展示");
      return el;
    });
    expect(otherRow.querySelectorAll("td.timing-col")[1]?.textContent).toBe("—");
  });
});
