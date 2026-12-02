import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { EChartsOption, LineSeriesOption } from "echarts";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Filter, SeriesPoint } from "../types";
import { Trend } from "./Trend";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();
const chartSink = vi.hoisted(() => ({
  lastOption: undefined as EChartsOption | undefined,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: ({ option }: { option: EChartsOption }) => {
    chartSink.lastOption = option;
    const series = (Array.isArray(option.series) ? option.series : [option.series]).filter(
      Boolean,
    ) as LineSeriesOption[];
    return (
      <div data-testid="trend-chart">
        {JSON.stringify(series.map((s) => ({ name: s.name, data: s.data })))}
      </div>
    );
  },
}));

const WEEK_FILTER: Filter = {
  from: "2026-08-08T00:00:00.000Z",
  to: "2026-08-14T23:59:59.999Z",
  sources: ["claude"],
  models: [],
  projects: [],
  providers: [],
};

const CURRENT_POINTS: SeriesPoint[] = [
  {
    bucket: "2026-08-08",
    total_tokens: 240,
    input_tokens: 100,
    output_tokens: 90,
    cache_read_tokens: 40,
    cache_creation_tokens: 10,
    reasoning_tokens: 0,
    cost: 1.5,
    cache_savings_usd: 0.36,
  },
  {
    bucket: "2026-08-09",
    total_tokens: 120,
    input_tokens: 80,
    output_tokens: 40,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: 0.8,
    cache_savings_usd: 0,
  },
  {
    bucket: "2026-08-10",
    total_tokens: 90,
    input_tokens: 0,
    output_tokens: 40,
    cache_read_tokens: 0,
    cache_creation_tokens: 50,
    reasoning_tokens: 0,
    cost: 0.5,
    cache_savings_usd: 0,
  },
];

const PREVIOUS_POINTS: SeriesPoint[] = [
  {
    bucket: "2026-08-01",
    total_tokens: 180,
    input_tokens: 100,
    output_tokens: 80,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: 1.1,
    cache_savings_usd: 0,
  },
  {
    bucket: "2026-08-03",
    total_tokens: 60,
    input_tokens: 40,
    output_tokens: 20,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: 0.4,
    cache_savings_usd: 0,
  },
];

describe("Trend previous equal-length period comparison and cache hit rate column", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    chartSink.lastOption = undefined;
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_trend") {
        return Promise.resolve(PREVIOUS_POINTS);
      }
      return Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null });
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders cache savings KPI, cache hit rate column with proper zero/missing guardrails, and overlays previous period curve on toggle", async () => {
    render(
      <Trend
        grain="day"
        setGrain={() => {}}
        points={CURRENT_POINTS}
        theme="dark"
        filter={WEEK_FILTER}
        revision="r1"
      />,
    );

    // 缓存省钱估算 KPI 卡片
    const savingsCard = screen.getByText("缓存省钱估算").closest("article");
    expect(savingsCard?.querySelector(".kpi-value")?.textContent).toBe("$0.36");

    // 表格包含「缓存命中率」列
    expect(screen.getByRole("columnheader", { name: "缓存命中率" })).toBeTruthy();

    const tbody = document.querySelector(".usage-trend tbody") as HTMLElement;
    const rows = within(tbody).getAllByRole("row");
    // 最新在上：08-10 (分母 0 -> —), 08-09 (无缓存口径 -> —), 08-08 (40 / 140 = 28.6%)
    expect(within(rows[0]).getAllByRole("cell")[0]?.textContent).toContain("08-10");
    expect(within(rows[0]).getAllByRole("cell")[6]?.textContent).toBe("—");
    expect(within(rows[1]).getAllByRole("cell")[0]?.textContent).toContain("08-09");
    expect(within(rows[1]).getAllByRole("cell")[6]?.textContent).toBe("—");
    expect(within(rows[2]).getAllByRole("cell")[0]?.textContent).toContain("08-08");
    expect(within(rows[2]).getAllByRole("cell")[6]?.textContent).toBe("28.6%");

    // 默认未开启上一周期对比
    const toggleBtn = screen.getByRole("button", { name: "对比上一周期" });
    expect(toggleBtn.getAttribute("aria-pressed")).toBe("false");
    expect(invokeMock).not.toHaveBeenCalledWith("get_trend", expect.anything());

    // 开启对比上一周期
    fireEvent.click(toggleBtn);
    expect(toggleBtn.getAttribute("aria-pressed")).toBe("true");

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_trend", {
        filter: {
          ...WEEK_FILTER,
          from: "2026-08-01T00:00:00.000Z",
          to: "2026-08-07T23:59:59.999Z",
        },
        grain: "day",
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("trend-chart").textContent).toContain('"name":"上一周期"');
      expect(screen.getByTestId("trend-chart").textContent).toContain("[180,0,60]");
    });
  });

  it("disables previous period toggle when filter has no bounded time range", () => {
    render(
      <Trend
        grain="day"
        setGrain={() => {}}
        points={CURRENT_POINTS}
        theme="dark"
        filter={{ ...WEEK_FILTER, from: null, to: null }}
        revision="r1"
      />,
    );

    const toggleBtn = screen.getByRole<HTMLButtonElement>("button", { name: "对比上一周期" });
    expect(toggleBtn.disabled).toBe(true);
  });
});
