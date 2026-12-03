import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Filter, SeriesPoint } from "../types";
import { Trend } from "./Trend";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve({ rows: [], total: 0, total_tokens: 0, last_ended: null })),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="trend-chart" />,
}));

const openFilter: Filter = {
  from: null,
  to: null,
  sources: ["codex"],
  models: ["gpt-5.1"],
  projects: ["mabiao"],
  providers: ["openai"],
};

const FIRST_SCREEN_POINT: SeriesPoint = {
  bucket: "2026-08-01",
  total_tokens: 5_000_000,
  input_tokens: 3_000_000,
  output_tokens: 2_000_000,
  cache_read_tokens: 0,
  cache_creation_tokens: 0,
  reasoning_tokens: 0,
  cost: 1_254_321.5,
  cache_savings_usd: null,
};

describe("Trend first-screen structure", () => {
  afterEach(() => {
    cleanup();
  });

  it("shows five summary cards, ten detail columns, the first data row, and a trend chart", () => {
    render(
      <Trend
        grain="day"
        setGrain={() => {}}
        points={[FIRST_SCREEN_POINT]}
        theme="dark"
        filter={openFilter}
        revision="r1"
      />,
    );

    expect(
      [...document.querySelectorAll(".usage-trend .trend-kpis .kpi-label")].map(
        (node) => node.textContent,
      ),
    ).toEqual(["区间总 Token", "区间已知费用", "缓存省钱估算", "平均每天 Token", "峰值时段"]);

    const peak = screen.getByText("峰值时段").closest("article");
    expect(peak?.textContent).toContain("08-01");

    const detailTable = document.querySelector(".usage-trend .table-scroll table");
    expect(
      [...(detailTable?.querySelectorAll("thead th") ?? [])].map((cell) => cell.textContent),
    ).toEqual([
      "时间",
      "占比",
      "总量",
      "输入",
      "输出",
      "缓存",
      "缓存命中率",
      "推理",
      "费用",
      "环比",
    ]);

    expect(detailTable?.querySelector("tbody tr")?.textContent).toContain("08-01");
    const chart = document.querySelector(".usage-trend .trend-chart");
    expect(chart).not.toBeNull();
    expect(chart?.getAttribute("style") ?? "").not.toContain("320");
  });
});
