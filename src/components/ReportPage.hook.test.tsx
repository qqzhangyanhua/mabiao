import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { bindInvokeQueue, resolveAct } from "../lib/conversationHookTestSupport";
import { emptyReportTotals, weekDays } from "../lib/reportExtremeFixtures";
import { loadSharePreference } from "../lib/sharePreference";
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
        project: "/proj/secret-mabiao",
        project_alias: "Project-01",
        cost: 2.5,
        total_tokens: 1_200_000,
      },
    ],
    cursor_account: {
      total_tokens: 500_000,
      event_count: 5,
      cost: 1.5,
      models: ["gpt-5"],
    },
    wrapped: {
      top_projects: [
        {
          name: "/proj/secret-mabiao",
          alias: "Project-01",
          total_tokens: 1_200_000,
          session_count: 4,
          share_pct: 100,
          cost: 2.5,
        },
      ],
      persona: {
        id: "focused_craftsman",
        traits: [
          { kind: "single_source_loyalty", source: "claude", pct: 100 },
          { kind: "project_focus", project_count: 1, top_project_pct: 100 },
          { kind: "peak_focus_window", start_hour: 14, end_hour: 18 },
        ],
        active_days: 1,
        total_days: 7,
        avg_tokens_per_session: 300_000,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 1,
        night_pct: 10,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
    ...overrides,
  };
}

describe("ReportPage", () => {
  afterEach(() => {
    cleanup();
    queue.reset();
    localStorage.clear();
  });

  it("defaults to Story Deck on first visit, supports keyboard/click card navigation, and toggles week-to-date", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);

    expect(invokeMock).toHaveBeenCalledWith("get_report", {
      period: { kind: "week", offset: 0 },
    });
    await resolveAct(initial, sampleReport());

    // 默认进入故事流（第 1 卡：cover）
    const card = document.querySelector("[data-wrapped-card]");
    expect(card?.getAttribute("data-wrapped-card")).toBe("cover");
    expect(card?.getAttribute("data-wrapped-skin")).toBe("wrapped-midnight");
    expect(screen.getByText("本周 AI 编程回顾")).toBeTruthy();

    // 键盘 → / Space / ← / 1-3 翻页；聚焦按钮上按 Space 不劫持，超范围数字键不拦截全局快捷键
    fireEvent.keyDown(document, { key: "ArrowRight" });
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "overview",
    );
    expect(screen.getByText("secret-mabiao")).toBeTruthy();
    expect(screen.getByText("Cursor 账号用量")).toBeTruthy();

    // 在交互控件（隐私开关）上按 Space 不翻页
    const privacySwitch = screen.getByRole("switch", { name: "隐私打码" });
    const spaceOnSwitch = new KeyboardEvent("keydown", {
      key: " ",
      bubbles: true,
      cancelable: true,
    });
    fireEvent(privacySwitch, spaceOnSwitch);
    expect(spaceOnSwitch.defaultPrevented).toBe(false);
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "overview",
    );

    fireEvent.keyDown(document, { key: " " });
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "persona",
    );
    expect(screen.getByText("专注匠人")).toBeTruthy();

    // 超出卡片数量的 4 / 0 不拦截全局视图快捷键
    const outOfRangeDigit = new KeyboardEvent("keydown", {
      key: "0",
      bubbles: true,
      cancelable: true,
    });
    fireEvent(document, outOfRangeDigit);
    expect(outOfRangeDigit.defaultPrevented).toBe(false);
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "persona",
    );

    const digitEvent = new KeyboardEvent("keydown", {
      key: "1",
      bubbles: true,
      cancelable: true,
    });
    fireEvent(document, digitEvent);
    expect(digitEvent.defaultPrevented).toBe(true);
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "cover",
    );

    // 切换本周至今并呈现进行中标注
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

  it("switches 3 Wrapped skins and toggles 0ms privacy mask across Story Deck and Classic Poster without refetching", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    // 切换皮肤到画报白纸、终端绿并持久化偏好
    fireEvent.click(screen.getByRole("radio", { name: "画报白纸" }));
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-skin")).toBe(
      "wrapped-editorial",
    );
    fireEvent.click(screen.getByRole("radio", { name: "终端绿" }));
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-skin")).toBe(
      "wrapped-terminal",
    );
    expect(loadSharePreference().wrappedSkinId).toBe("wrapped-terminal");

    // 切到 overview 卡，默认显示真实项目名
    fireEvent.click(screen.getByRole("tab", { name: "2. 总览" }));
    expect(screen.getByText("secret-mabiao")).toBeTruthy();

    // 开启一键隐私打码：0ms 切换为 Project-01，不重新请求后端
    const callsBefore = invokeMock.mock.calls.length;
    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    expect(invokeMock.mock.calls.length).toBe(callsBefore);
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getByText("Project-01")).toBeTruthy();
    expect(loadSharePreference().privacyMask).toBe(true);

    // 切换到经典海报：同样即时生效且不重新请求后端
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    expect(invokeMock.mock.calls.length).toBe(callsBefore);
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getByText("$2.50 · Project-01")).toBeTruthy();
    expect(loadSharePreference().viewMode).toBe("classic");
  });

  it("opens yearly report in YTD mode, renders 12 monthly bars in Classic view, and disables export on empty periods", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    // 先切到经典海报验证年报 12 月柱状
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));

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

    // 切回故事流并切到空周期：不渲染故事流卡片，且禁用导出按钮
    fireEvent.click(screen.getByRole("radio", { name: "故事流" }));
    const earlierYear = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("button", { name: "更早一年" }));
    expect(invokeMock).toHaveBeenLastCalledWith("get_report", {
      period: { kind: "year", offset: 2 },
    });
    await resolveAct(
      earlierYear,
      sampleReport({
        period_kind: "year",
        offset: 2,
        has_data: false,
        wrapped: {
          top_projects: [],
          persona: null,
          cards_manifest: [
            { id: "cover", enabled: false },
            { id: "overview", enabled: false },
            { id: "persona", enabled: false },
          ],
        },
      }),
    );
    expect(screen.getByText("这个周期没有消耗记录")).toBeTruthy();
    expect(document.querySelector("[data-wrapped-card]")).toBeNull();
    expect(screen.getByRole("button", { name: "复制当前卡" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("button", { name: "另存 PNG" }).hasAttribute("disabled")).toBe(true);
  });
});
