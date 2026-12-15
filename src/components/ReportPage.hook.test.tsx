import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { bindInvokeQueue, resolveAct } from "../lib/conversationHookTestSupport";
import { emptyReportTotals, weekDays } from "../lib/reportExtremeFixtures";
import type { ReportDto } from "../types";
import { ReportPage } from "./ReportPage";

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === "undefined") {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
});

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const queue = bindInvokeQueue(invokeMock);

function sampleReport(overrides: Partial<ReportDto> = {}): ReportDto {
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 1_200_000, session_count: 4, cost: 2.5 },
    days: weekDays({ "2026-08-12": 1_200_000 }),
    sources: [{ name: "claude", pct: 100 }],
    models: ["claude-sonnet-5"],
    insights: [
      { kind: "night_share", night_tokens: 120_000, total_tokens: 1_200_000, pct: 10 },
      { kind: "peak_hours", start_hour: 14, end_hour: 18 },
      { kind: "busiest_day", weekday: 2 },
      {
        kind: "top_session",
        by: "cost",
        source: "claude",
        session_id: "s1",
        project: "/proj/mabiao",
        cost: 2.5,
        total_tokens: 1_200_000,
      },
    ],
    cursor_account: null,
    ...overrides,
  };
}

describe("ReportPage", () => {
  afterEach(() => {
    cleanup();
    queue.reset();
    localStorage.clear();
  });

  it("loads last completed week by default and toggles week-to-date with in-progress annotation", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);

    expect(invokeMock).toHaveBeenCalledWith("get_report", {
      period: { kind: "week", offset: 0 },
    });
    await resolveAct(initial, sampleReport());
    expect(screen.getAllByText("2026年8月10日 – 8月16日")).toHaveLength(2);
    expect(screen.queryByText(/进行中/)).toBeNull();

    const currentWeek = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("button", { name: "本周至今" }));
    expect(invokeMock).toHaveBeenLastCalledWith("get_report", {
      period: { kind: "week", offset: 0, include_current: true },
    });
    await resolveAct(
      currentWeek,
      sampleReport({
        is_in_progress: true,
        start_date: "2026-08-17",
        end_date: "2026-08-19",
      }),
    );

    expect(screen.getAllByText(/截至 2026-08-19（进行中）/)).toHaveLength(2);
  });

  it("opens yearly report in YTD mode by default and shows fallback notice when backend lands on a prior year", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    const yearly = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("radio", { name: "年报" }));
    expect(invokeMock).toHaveBeenLastCalledWith("get_report", {
      period: { kind: "year", offset: 0, include_current: true },
    });

    await resolveAct(
      yearly,
      sampleReport({
        period_kind: "year",
        offset: 1,
        is_in_progress: false,
        start_date: "2024-01-01",
        end_date: "2024-12-31",
        days: [{ date: "2024-05-01", total_tokens: 1_200_000 }],
      }),
    );

    expect(screen.getByText("今年尚无消耗记录，已自动切至最近有记录的年份")).toBeTruthy();
    expect(screen.getAllByText("2024年1月1日 – 12月31日")).toHaveLength(2);
    expect(screen.getByText("按月节奏")).toBeTruthy();

    // Stepping to an earlier year uses the fallback offset (1 -> 2 = 2023)
    const earlierYear = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("button", { name: "更早一年" }));
    expect(invokeMock).toHaveBeenLastCalledWith("get_report", {
      period: { kind: "year", offset: 2 },
    });
    await resolveAct(earlierYear, sampleReport({ period_kind: "year", offset: 2, has_data: false }));
    expect(screen.getByText("这个周期没有消耗记录")).toBeTruthy();
  });
});
