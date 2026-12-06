import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BehaviorPortraitDto, Filter } from "../types";
import { ApplicationAnalyticsPage } from "./ApplicationAnalyticsPage";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="application-chart" />,
}));

const FILTER: Filter = {
  from: "2026-08-01T00:00:00Z",
  to: "2026-08-15T00:00:00Z",
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const PORTRAIT: BehaviorPortraitDto = {
  active_minutes: 9,
  heatmap_minutes: Array.from({ length: 168 }, () => 0),
  busiest_weekday: 5,
  busiest_hour: 10,
  busiest_minutes: 6,
  streak_days: 3,
  session_count: 3,
  session_token_median: 50,
  session_token_p90: 330,
};

describe("来源统计行为画像分段", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
  });

  it("keeps efficiency as the default and switches to the portrait without a new sidebar entry", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_behavior_portrait") return Promise.resolve(PORTRAIT);
      return Promise.resolve(null);
    });

    render(
      <ApplicationAnalyticsPage
        analytics={null}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={FILTER}
        revision="r1"
      />,
    );

    expect(screen.getByRole("radio", { name: "效率与趋势" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    expect(screen.getAllByText("缓存命中率").length).toBeGreaterThan(0);
    expect(screen.getByText(/Cursor 为账号用量，不计入上方本机效率卡片/)).toBeTruthy();
    expect(screen.queryByText("7×24 活跃热力")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith("get_behavior_portrait", expect.anything());

    fireEvent.click(screen.getByRole("radio", { name: "行为画像与健康" }));

    expect(await screen.findByText("最忙是周六 10:00，约 6 分钟")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "7×24 活跃热力" })).toBeTruthy();
    expect(
      screen.getByText("只统计本机消耗记录，不含 Cursor 账号用量，已排除子代理会话。"),
    ).toBeTruthy();
    expect(screen.queryAllByText("缓存命中率")).toEqual([]);
    expect(screen.queryByText(/Cursor 为账号用量，不计入上方本机效率卡片/)).toBeNull();
    const values = Array.from(document.querySelectorAll(".kpi-value")).map(
      (node) => node.textContent,
    );
    expect(values).toEqual(["9m", "3", "50", "330"]);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_behavior_portrait", { filter: FILTER });
    });
    expect(invokeMock.mock.calls.some(([cmd]) => cmd === "get_application_analytics")).toBe(false);
  });
});
