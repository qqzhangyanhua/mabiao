import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { EChartsOption } from "echarts";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Filter, Grain, SeriesPoint } from "../types";
import { Trend } from "./Trend";

const chartSink = vi.hoisted(() => ({
  onEvents: undefined as Record<string, (params: unknown) => void> | undefined,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null })),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: ({
    option,
    onEvents,
  }: {
    option: EChartsOption;
    onEvents?: Record<string, (params: unknown) => void>;
  }) => {
    chartSink.onEvents = onEvents;
    const series = Array.isArray(option.series) ? option.series[0] : option.series;
    const data = series && "data" in series ? series.data : null;
    return <div data-testid="echarts-stub">{JSON.stringify(data)}</div>;
  },
}));

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

/** 推理 30 已含在输出 80 里，上报总量 230，不是 260。费用有 0 不在这组里。 */
const points: SeriesPoint[] = [
  {
    bucket: "2026-08-01",
    total_tokens: 230,
    input_tokens: 100,
    output_tokens: 80,
    cache_read_tokens: 40,
    cache_creation_tokens: 10,
    reasoning_tokens: 30,
    cost: 2,
    cache_savings_usd: null,
  },
  {
    bucket: "2026-08-15",
    total_tokens: 70,
    input_tokens: 70,
    output_tokens: 0,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: null,
    cache_savings_usd: null,
  },
  {
    bucket: "2026-08-16",
    total_tokens: 100,
    input_tokens: 40,
    output_tokens: 60,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: 4,
    cache_savings_usd: null,
  },
];

function renderTrend(options?: {
  grain?: Grain;
  setGrain?: (grain: Grain) => void;
  onRangeSelect?: (from: string, to: string) => void;
  rows?: SeriesPoint[];
}) {
  return render(
    <Trend
      grain={options?.grain ?? "day"}
      setGrain={options?.setGrain ?? (() => {})}
      points={options?.rows ?? points}
      theme="dark"
      filter={EMPTY_FILTER}
      revision="r1"
      onRangeSelect={options?.onRangeSelect}
    />,
  );
}

function rowText(bucketLabel: string): string {
  const row = screen
    .getAllByText(bucketLabel)
    .map((node) => node.closest("tr"))
    .find((item) => item != null);
  if (!row) {
    throw new Error(`missing row ${bucketLabel}`);
  }
  return row.textContent ?? "";
}

describe("Trend metric switch", () => {
  afterEach(() => {
    chartSink.onEvents = undefined;
    cleanup();
  });

  it("defaults to reported total tokens and explains the cursor account overlay", () => {
    renderTrend();

    expect(screen.getByRole("radio", { name: "总量" }).getAttribute("aria-checked")).toBe("true");
    expect(
      document.querySelector(".panel-head-actions")?.querySelector('[aria-label="趋势指标"]'),
    ).not.toBeNull();
    expect(screen.getByTestId("echarts-stub").textContent).toBe("[230,70,100]");
    expect(screen.queryByText("260")).toBeNull();
    const total = screen.getByText("区间总 Token").closest("article");
    expect(total?.querySelector(".kpi-value")?.textContent).toBe("400");
    const mean = screen.getByText("平均每天 Token").closest("article");
    expect(mean?.querySelector(".kpi-value")?.textContent).toBe("133");
    const peak = screen.getByText("峰值时段").closest("article");
    expect(peak?.querySelector(".kpi-value")?.textContent).toBe("230");
    expect(peak?.textContent).toContain("08-01");
    const cost = screen.getByText("区间已知费用").closest("article");
    expect(cost?.querySelector(".kpi-value")?.textContent).toBe("$6.00");
    expect(rowText("08-01")).toContain("230");
    expect(rowText("08-01")).toContain("50");
    expect(rowText("08-01")).not.toContain("260");
    expect(rowText("08-16")).toContain("25.0%");
    expect(rowText("08-16")).toContain("↑ 42.9% vs 上一有数据日");
    expect(screen.getByRole("columnheader", { name: "占比" })).toBeTruthy();
    expect(screen.getByText(/趋势叠加 Cursor 账号用量/)).toBeTruthy();
    expect(screen.getByText(/账号部分只跟随时间和模型筛选/)).toBeTruthy();
    expect(screen.getByText(/本机部分跟随当前全部筛选/)).toBeTruthy();
  });

  it("switches share, mean, peak, and the chart without changing grain or the selected bucket", () => {
    const setGrain = vi.fn();
    const onRangeSelect = vi.fn();
    renderTrend({ setGrain, onRangeSelect });

    fireEvent.click(screen.getByText("08-15").closest("tr") as HTMLElement);
    expect(screen.getByText("08-15").closest("tr")?.getAttribute("aria-selected")).toBe("true");

    fireEvent.click(screen.getByRole("radio", { name: "费用" }));

    expect(setGrain).not.toHaveBeenCalled();
    expect(onRangeSelect).not.toHaveBeenCalled();
    expect(screen.getByText("08-15").closest("tr")?.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByTestId("echarts-stub").textContent).toBe("[2,null,4]");
    expect(
      screen.getByText("区间总 Token").closest("article")?.querySelector(".kpi-value")?.textContent,
    ).toBe("400");
    expect(
      screen.getByText("区间已知费用").closest("article")?.querySelector(".kpi-value")?.textContent,
    ).toBe("$6.00");
    const mean = screen.getByText("平均每天费用").closest("article");
    expect(mean?.querySelector(".kpi-value")?.textContent).toBe("$3.00");
    const peak = screen.getByText("峰值时段").closest("article");
    expect(peak?.querySelector(".kpi-value")?.textContent).toBe("$4.00");
    expect(peak?.textContent).toContain("08-16");
    expect(rowText("08-16")).toContain("66.7%");
    expect(rowText("08-16")).toContain("↑ 100.0% vs 上一有数据日");
    expect(rowText("08-16")).toContain("$4.00");
    expect(rowText("08-15")).toContain("—");
    expect(rowText("08-15")).not.toContain("0.0%");
    expect(rowText("08-15")).not.toContain("$0.00");
    expect(rowText("08-01")).toContain("33.3%");
    expect(rowText("08-01")).toContain("$2.00");

    fireEvent.click(screen.getByRole("radio", { name: "缓存" }));
    expect(screen.getByTestId("echarts-stub").textContent).toBe("[50,0,0]");
    expect(onRangeSelect).not.toHaveBeenCalled();
  });

  it("shows a missing cost card and missing cost mean when every price is unknown", () => {
    renderTrend({
      rows: [
        { ...points[0], bucket: "2026-08-01", cost: null },
        { ...points[1], bucket: "2026-08-02", cost: null },
      ],
    });

    const cost = screen.getByText("区间已知费用").closest("article");
    expect(cost?.querySelector(".kpi-value")?.textContent).toBe("—");
    expect(cost?.textContent).not.toContain("$0.00");

    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    expect(
      screen.getByText("平均每天费用").closest("article")?.querySelector(".kpi-value")?.textContent,
    ).toBe("—");
    expect(
      screen.getByText("峰值时段").closest("article")?.querySelector(".kpi-value")?.textContent,
    ).toBe("—");
    expect(screen.getByTestId("echarts-stub").textContent).toBe("[null,null]");
  });

  it("keeps hour, day, week, and month grains and selects a chart point without drilling", () => {
    const grains: Grain[] = [];
    const onRangeSelect = vi.fn();
    renderTrend({
      setGrain: (grain) => {
        grains.push(grain);
      },
      onRangeSelect,
    });

    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    fireEvent.click(screen.getByRole("radio", { name: "按时" }));
    fireEvent.click(screen.getByRole("radio", { name: "按日" }));
    fireEvent.click(screen.getByRole("radio", { name: "按周" }));
    fireEvent.click(screen.getByRole("radio", { name: "按月" }));
    expect(grains).toEqual(["hour", "day", "week", "month"]);

    act(() => {
      chartSink.onEvents?.click?.({ dataIndex: 0 });
    });
    expect(onRangeSelect).not.toHaveBeenCalled();
    expect(screen.getByText("08-01").closest("tr")?.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText(/点击数据点查看该时段的本机会话/)).toBeTruthy();
  });
});
