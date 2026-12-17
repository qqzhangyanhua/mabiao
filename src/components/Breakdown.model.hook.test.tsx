import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { EChartsOption } from "echarts";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Filter,
  ModelLatencyBenchmark,
  ModelTrendPoint,
  NamedAmount,
  SessionPage,
  UsageCallPage,
} from "../types";
import { Breakdown } from "./Breakdown";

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
    const series = Array.isArray(option.series) ? option.series[0] : option.series;
    const data = series && "data" in series ? series.data : null;
    return <div data-testid="breakdown-chart">{JSON.stringify(data)}</div>;
  },
}));

const BASE_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-07T23:59:59.999Z",
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const MODEL_ROWS: NamedAmount[] = [
  {
    name: "claude-sonnet-4",
    total_tokens: 600,
    share: 0.6,
    cost: 2.5,
    cache_savings_usd: 0.8,
    unpriced: false,
    priced_tokens: 600,
  },
  {
    name: "deepseek-v4",
    total_tokens: 300,
    share: 0.3,
    cost: 6.0,
    cache_savings_usd: 0.1,
    unpriced: false,
    priced_tokens: 300,
  },
  {
    name: "silent-model",
    total_tokens: 100,
    share: 0.1,
    cost: null,
    cache_savings_usd: null,
    unpriced: true,
    priced_tokens: 0,
  },
];

const LATENCY_BENCHMARKS: ModelLatencyBenchmark[] = [
  {
    model: "claude-sonnet-4",
    ttft_ms: { sample_count: 4, median: 320, p95: 1400, mean: 510 },
    tokens_per_second: { sample_count: 4, median: 85, p95: 120, mean: 92 },
  },
  {
    model: "deepseek-v4",
    ttft_ms: { sample_count: 2, median: 450, p95: 600, mean: 525 },
    tokens_per_second: { sample_count: 0, median: null, p95: null, mean: null },
    speed_absent_reason: "output_below_min",
  },
  {
    model: "silent-model",
    ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
    tokens_per_second: { sample_count: 0, median: null, p95: null, mean: null },
    speed_absent_reason: "missing_stream_anchors",
  },
];

const MODEL_TREND: ModelTrendPoint[] = [
  {
    bucket: "2026-08-01",
    model_count: 2,
    total_tokens: 400,
    cost: 3.0,
    cache_savings_usd: 0.3,
  },
  {
    bucket: "2026-08-02",
    model_count: 3,
    total_tokens: 600,
    cost: 5.5,
    cache_savings_usd: 0.6,
  },
];

function modelSessionPage(model: string): SessionPage {
  return {
    total: 1,
    total_tokens: 240,
    last_ended: "2026-08-05T10:00:00.000Z",
    rows: [
      {
        session_id: `sess-${model}`,
        source: "claude",
        project: "/work/mabiao",
        model,
        total_tokens: 240,
        started_at: "2026-08-05T09:00:00.000Z",
        ended_at: "2026-08-05T10:00:00.000Z",
        source_file: `/tmp/${model}.jsonl`,
        cost: 1.2,
        unpriced: false,
        ttft_ms: 320,
        tokens_per_second: 85,
      },
    ],
  };
}

function modelCallPage(model: string): UsageCallPage {
  return {
    total: 1,
    rows: [
      {
        occurred_at: "2026-08-05T09:30:00.000Z",
        source: "claude",
        model,
        provider: "anthropic",
        project: "/work/mabiao",
        session_id: `sess-${model}`,
        input_tokens: 150,
        output_tokens: 90,
        cache_read_tokens: 50,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: 290,
        cost: 0.6,
        unpriced: false,
        ttft_ms: 320,
        tokens_per_second: 85,
      },
    ],
  };
}

function modelTableRow(name: string): HTMLTableRowElement {
  const table = document.querySelector(".breakdown-detail-panel table");
  if (!table) {
    throw new Error("missing breakdown table");
  }
  const row = within(table as HTMLElement)
    .getAllByText(name)
    .map((node) => node.closest("tr"))
    .find((node): node is HTMLTableRowElement => node instanceof HTMLTableRowElement);
  if (!row) {
    throw new Error(`missing model row ${name}`);
  }
  return row;
}

describe("按模型耗时分位数、抽屉下钻与拆分表排序检索", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    chartSink.lastOption = undefined;
    chartSink.lastClick = undefined;
    invokeMock.mockImplementation((cmd, args) => {
      if (cmd === "get_model_latency_benchmarks") {
        return Promise.resolve(LATENCY_BENCHMARKS);
      }
      if (cmd === "get_model_trend") {
        return Promise.resolve(MODEL_TREND);
      }
      if (cmd === "get_sessions_page") {
        const model =
          (args as { filter?: Filter } | undefined)?.filter?.models?.[0] ?? "claude-sonnet-4";
        return Promise.resolve(modelSessionPage(model));
      }
      if (cmd === "get_usage_calls_page") {
        const model =
          (args as { filter?: Filter } | undefined)?.filter?.models?.[0] ?? "claude-sonnet-4";
        return Promise.resolve(modelCallPage(model));
      }
      if (cmd === "get_ccusage_daily_json") {
        return Promise.resolve('{"daily":[],"totals":{}}');
      }
      if (cmd === "export_json") {
        return Promise.resolve(true);
      }
      return Promise.resolve({ rows: [], total: 0 });
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("displays TTFT and TPS median/P95/mean with placeholder for zero-sample models", async () => {
    render(
      <Breakdown
        title="按模型"
        icon="model"
        rows={MODEL_ROWS}
        showVendorIcon
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_model_latency_benchmarks", {
        filter: BASE_FILTER,
      });
    });

    const sonnetRow = await waitFor(() => {
      const row = modelTableRow("claude-sonnet-4");
      expect(row.textContent).toContain("≈320ms / ≈1.4s / ≈510ms");
      return row;
    });
    expect(sonnetRow.textContent).toContain("≈85 / ≈120 / ≈92 tok/s");
    expect(sonnetRow.textContent).toContain("(4次)");

    const silentRow = modelTableRow("silent-model");
    expect(silentRow.textContent).not.toContain("0ms");
    expect(silentRow.textContent).not.toContain("0 tok/s");
    expect(within(silentRow).getAllByText("—").length).toBeGreaterThanOrEqual(2);
    const silentSpeed = silentRow.querySelectorAll("td.timing-col")[1];
    expect(silentSpeed?.getAttribute("title")).toBe(
      "这次调用没有首字或流式锚点，无法拆出出字速度",
    );
  });

  it("supports keyword instant filter, Token/cost/share header sort, and chart metric switch", async () => {
    render(
      <Breakdown
        title="按模型"
        icon="model"
        rows={MODEL_ROWS}
        showVendorIcon
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_model_latency_benchmarks", {
        filter: BASE_FILTER,
      });
    });

    // 默认按 Token 倒序，柱状图底部到顶部反转对应 [100, 300, 600]
    expect(screen.getByTestId("breakdown-chart").textContent).toBe("[100,300,600]");

    // 切换柱状图指标到「费用」
    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    expect(screen.getByTestId("breakdown-chart").textContent).toBe("[0,6,2.5]");

    // 点击表头「费用」按费用降序排列（deepseek-v4 $6.0 > claude-sonnet-4 $2.5 > silent-model null）
    fireEvent.click(screen.getByRole("button", { name: /费用/ }));
    const tbody = document.querySelector(".breakdown-detail-panel tbody") as HTMLElement;
    const orderedAfterCostDesc = within(tbody)
      .getAllByRole("row")
      .map((row) => row.textContent ?? "");
    expect(orderedAfterCostDesc[0]).toContain("deepseek-v4");
    expect(orderedAfterCostDesc[1]).toContain("claude-sonnet-4");
    expect(orderedAfterCostDesc[2]).toContain("silent-model");

    // 点击表头「占比」切换排序
    fireEvent.click(screen.getByRole("button", { name: /占比/ }));
    fireEvent.click(screen.getByRole("button", { name: /占比/ }));
    const orderedAfterShareAsc = within(tbody)
      .getAllByRole("row")
      .map((row) => row.textContent ?? "");
    expect(orderedAfterShareAsc[0]).toContain("silent-model");

    // 关键词即时过滤
    const searchInput = screen.getByRole("searchbox", { name: "搜索模型" });
    fireEvent.change(searchInput, { target: { value: "deepseek" } });
    expect(within(tbody).getAllByRole("row")).toHaveLength(1);
    expect(within(tbody).getByText("deepseek-v4")).toBeTruthy();
  });

  it("opens right-side drawer on model row click with sessions, call details, and ccusage JSON export", async () => {
    const onOpenConversation = vi.fn();
    render(
      <Breakdown
        title="按模型"
        icon="model"
        rows={MODEL_ROWS}
        showVendorIcon
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
        onOpenConversation={onOpenConversation}
      />,
    );

    const sonnetRow = modelTableRow("claude-sonnet-4");
    fireEvent.click(sonnetRow);

    const drawer = await screen.findByRole("dialog", { name: "claude-sonnet-4" });
    expect(drawer.getAttribute("aria-modal")).toBe("true");
    expect(await within(drawer).findByText("sess-claude-sonnet-4")).toBeTruthy();
    expect(await within(drawer).findByText("anthropic")).toBeTruthy();

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "get_sessions_page",
        expect.objectContaining({
          filter: { ...BASE_FILTER, models: ["claude-sonnet-4"] },
        }),
      );
      expect(invokeMock).toHaveBeenCalledWith(
        "get_usage_calls_page",
        expect.objectContaining({
          filter: { ...BASE_FILTER, models: ["claude-sonnet-4"] },
        }),
      );
    });

    // 在抽屉内导出日报兼容 JSON（ccusage daily）
    fireEvent.click(within(drawer).getByRole("button", { name: "导出 ccusage" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_ccusage_daily_json", {
        filter: { ...BASE_FILTER, models: ["claude-sonnet-4"] },
      });
      expect(invokeMock).toHaveBeenCalledWith(
        "export_json",
        expect.objectContaining({
          defaultName: "claude-sonnet-4-ccusage-daily.json",
        }),
      );
    });

    // 点击会话行跳转对话详情
    fireEvent.click(within(drawer).getByRole("row", { name: /打开对话记录.*sess-claude-sonnet-4/ }));
    expect(onOpenConversation).toHaveBeenCalledWith({
      id: "sess-claude-sonnet-4",
      source: "claude",
    });

    // 切到下一模型（deepseek-v4）
    fireEvent.click(within(drawer).getByRole("button", { name: "下一模型" }));
    expect(await screen.findByRole("dialog", { name: "deepseek-v4" })).toBeTruthy();
    expect(await screen.findByText("sess-deepseek-v4")).toBeTruthy();

    // 关闭抽屉并还原焦点
    fireEvent.click(screen.getByTestId("model-detail-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(modelTableRow("deepseek-v4"));
  });

  it("keeps cache savings KPI scoped to model view and resets search/drawer state when switching to project view", async () => {
    const { rerender } = render(
      <Breakdown
        title="按模型"
        icon="model"
        dimension="model"
        rows={MODEL_ROWS}
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_model_latency_benchmarks", {
        filter: BASE_FILTER,
      });
    });
    expect(screen.getByText("缓存省钱估算")).toBeTruthy();

    fireEvent.change(screen.getByRole("searchbox", { name: "搜索模型" }), {
      target: { value: "claude" },
    });
    fireEvent.click(modelTableRow("claude-sonnet-4"));
    expect(await screen.findByRole("dialog", { name: "claude-sonnet-4" })).toBeTruthy();

    rerender(
      <Breakdown
        title="按项目"
        icon="project"
        dimension="project"
        rows={[
          {
            name: "/work/mabiao",
            total_tokens: 500,
            share: 1,
            cost: 1.2,
            cache_savings_usd: null,
            unpriced: false,
            priced_tokens: 500,
          },
        ]}
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    expect(screen.queryByText("缓存省钱估算")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索项目" }).value).toBe("");
    expect(screen.getAllByText("mabiao").length).toBeGreaterThan(0);
  });

  it("renders 2+3 KPI sparklines, clickable unpriced diagnosis card, and interactive Top 6 rank rows", async () => {
    const onOpenUnpricedDiagnosis = vi.fn();
    render(
      <Breakdown
        title="按模型"
        icon="model"
        dimension="model"
        rows={MODEL_ROWS}
        showVendorIcon
        filter={BASE_FILTER}
        revision="r1"
        theme="light"
        onOpenUnpricedDiagnosis={onOpenUnpricedDiagnosis}
      />,
    );

    await waitFor(() => {
      expect(document.querySelectorAll(".breakdown-kpis-model svg.spark")).toHaveLength(4);
    });
    expect(document.querySelectorAll(".breakdown-kpis-primary .kpi")).toHaveLength(2);
    expect(document.querySelectorAll(".breakdown-kpis-secondary .kpi")).toHaveLength(3);

    const unpricedBtn = screen.getByRole("button", { name: /单价未配置.*1 项/ });
    expect(unpricedBtn.querySelector(".breakdown-unpriced-pill-label")?.textContent).toBe(
      "查看全库诊断",
    );
    fireEvent.click(unpricedBtn);
    expect(onOpenUnpricedDiagnosis).toHaveBeenCalledTimes(1);

    // 未传入 onFilterItem 时，点击 Top 6 中的排行项可直接打开右侧模型详情抽屉
    const rankList = document.querySelector(".rank-list") as HTMLElement;
    expect(rankList.className).not.toContain("has-price-action");
    const topRankBtn = within(rankList).getByRole("button", { name: "deepseek-v4" });
    fireEvent.click(topRankBtn);
    expect(await screen.findByRole("dialog", { name: "deepseek-v4" })).toBeTruthy();
    expect(topRankBtn.className).toContain("is-selected");
  });

  it("triggers lent filter from Top rank items and opens inline pricing without opening the row drawer", async () => {
    const onFilterItem = vi.fn();
    const onSetPrice = vi.fn();
    render(
      <Breakdown
        title="按模型"
        icon="model"
        dimension="model"
        rows={MODEL_ROWS}
        showVendorIcon
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
        onFilterItem={onFilterItem}
        onSetPrice={onSetPrice}
      />,
    );

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_model_latency_benchmarks", {
        filter: BASE_FILTER,
      });
    });

    // Clicking Top rank model name triggers lent filter with origin="rank", and Top 6 exposes inline pricing in its own column
    const rankList = document.querySelector(".rank-list") as HTMLElement;
    expect(rankList.className).toContain("has-price-action");
    fireEvent.click(within(rankList).getByRole("button", { name: "claude-sonnet-4" }));
    expect(onFilterItem).toHaveBeenCalledWith("claude-sonnet-4", "rank");
    const rankPriceButtons = within(rankList).getAllByRole("button", { name: "设置单价…" });
    expect(rankPriceButtons).toHaveLength(3);
    fireEvent.click(rankPriceButtons[2]);
    expect(onSetPrice).toHaveBeenCalledWith({ model: "silent-model" });
    onSetPrice.mockClear();

    // Clicking a bar on the breakdown chart triggers lent filter with origin="chart" (reversed order: index 0 = silent-model)
    chartSink.lastClick?.({ dataIndex: 0 });
    expect(onFilterItem).toHaveBeenCalledWith("silent-model", "chart");

    // Clicking inline "设置单价…" on unpriced model row triggers onSetPrice without opening drawer
    const silentRow = modelTableRow("silent-model");
    fireEvent.click(within(silentRow).getByRole("button", { name: "设置单价…" }));
    expect(onSetPrice).toHaveBeenCalledWith({ model: "silent-model" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
