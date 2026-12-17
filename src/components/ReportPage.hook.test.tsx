import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { bindInvokeQueue, resolveAct } from "../lib/conversationHookTestSupport";
import { emptyReportTotals, weekDays } from "../lib/reportExtremeFixtures";
import { loadSharePreference } from "../lib/sharePreference";
import type { ReportDto, ReportSemanticDto, ReportSemanticProgressDto } from "../types";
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
const capturePosterMock = vi.hoisted(() =>
  vi
    .fn<(node: HTMLElement, options?: { backdropColor?: string | null }) => Promise<string>>()
    .mockResolvedValue("data:image/png;base64,ZmFrZQ=="),
);
const copyReportImageMock = vi.hoisted(() =>
  vi.fn<(dataUrl: string) => Promise<void>>().mockResolvedValue(undefined),
);
const exportImageMock = vi.hoisted(() =>
  vi.fn<(filename: string, dataUrl: string) => Promise<boolean>>().mockResolvedValue(true),
);
const exportSvgMock = vi.hoisted(() =>
  vi.fn<(filename: string, content: string) => Promise<boolean>>().mockResolvedValue(true),
);
const exportReportPngBatchMock = vi.hoisted(() =>
  vi
    .fn<
      (
        periodTag: string,
        files: { filename: string; dataUrl: string }[],
      ) => Promise<{ directory: string; file_count: number } | null>
    >()
    .mockResolvedValue({
      directory: "/tmp/mabiao-report-2026-08-10-20261215-213000-abc123",
      file_count: 5,
    }),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("../report/capturePoster", () => ({
  capturePoster: (node: HTMLElement, options?: { backdropColor?: string | null }) =>
    options ? capturePosterMock(node, options) : capturePosterMock(node),
}));

vi.mock("../lib/copyReportImage", () => ({
  copyReportImage: (dataUrl: string) => copyReportImageMock(dataUrl),
}));

vi.mock("../lib/exportFile", () => ({
  exportImage: (filename: string, dataUrl: string) => exportImageMock(filename, dataUrl),
  exportSvg: (filename: string, content: string) => exportSvgMock(filename, content),
  exportReportPngBatch: (
    periodTag: string,
    files: { filename: string; dataUrl: string }[],
  ) => exportReportPngBatchMock(periodTag, files),
}));

const queue = bindInvokeQueue(invokeMock);

function sampleReport(overrides: Partial<ReportDto> = {}): ReportDto {
  const days = weekDays({ "2026-08-12": 1_200_000 });
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 1_200_000, session_count: 4, cost: 2.5 },
    days,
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
      rhythm: {
        days: days.map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 4 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 0 ? 4 : 0,
        })),
        months: [{ month: "2026-08", total_tokens: 1_200_000, active_days: 1 }],
        active_days: 1,
        total_days: 7,
        longest_streak: { days: 1, start_date: "2026-08-12", end_date: "2026-08-12" },
        peak_day: {
          date: "2026-08-12",
          total_tokens: 1_200_000,
          session_count: 4,
          top_source: "claude",
          level: 4,
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => (w === 2 && h === 15 ? 1_200_000 : 0)),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 15 ? 1_200_000 : 0)),
        peak_start_hour: 14,
        peak_end_hour: 18,
        peak_window_tokens: 1_200_000,
        peak_window_pct: 100,
        quiet_start_hour: 3,
        quiet_end_hour: 6,
        quiet_window_tokens: 0,
        weekday_total_tokens: 1_200_000,
        weekend_total_tokens: 0,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 240_000,
        weekend_daily_avg: 0,
        weekday_balance: "weekday_heavier",
        chronotype: "daylight_builder",
      },
      late_night: null,
      persona: {
        id: "focused_craftsman",
        traits: [
          { kind: "single_source_loyalty", source: "claude", pct: 100 },
          { kind: "project_focus", project_count: 1, top_project_pct: 100 },
          { kind: "peak_focus_window", start_hour: 14, end_hour: 18 },
        ],
        active_days: 1,
        total_days: 7,
        longest_streak_days: 1,
        chronotype: "daylight_builder",
        avg_tokens_per_session: 300_000,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 1,
        night_pct: 10,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "rhythm", enabled: true },
        { id: "circadian", enabled: true },
        { id: "late_night", enabled: false },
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
    capturePosterMock.mockClear();
    copyReportImageMock.mockClear();
    exportImageMock.mockClear();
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

    // 无凌晨记录时 late_night 隐藏，故事流为 5 张卡：cover / overview / rhythm / circadian / persona
    fireEvent.keyDown(document, { key: " " });
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "rhythm",
    );
    expect(screen.getByText("本周构建节奏")).toBeTruthy();

    fireEvent.keyDown(document, { key: "ArrowRight" });
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "circadian",
    );
    expect(screen.getByText("白昼构建者")).toBeTruthy();

    fireEvent.keyDown(document, { key: "ArrowRight" });
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "persona",
    );
    expect(screen.getByText("专注匠人")).toBeTruthy();

    // 超出卡片数量的 0 不拦截全局视图快捷键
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
          rhythm: null,
          circadian: null,
          late_night: null,
          persona: null,
          cards_manifest: [
            { id: "cover", enabled: false },
            { id: "overview", enabled: false },
            { id: "rhythm", enabled: false },
            { id: "circadian", enabled: false },
            { id: "late_night", enabled: false },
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

  it("renders yearly heatmap color-mode toggle, 24h circadian SVG, and conditional late_night clock with 0ms privacy mask", async () => {
    const base = sampleReport();
    const initial = queue.enqueue<ReportDto>("get_report");
    const openDay = vi.fn();
    render(<ReportPage onOpenDay={openDay} />);
    await resolveAct(
      initial,
      sampleReport({
        period_kind: "year",
        start_date: "2026-01-01",
        end_date: "2026-08-19",
        wrapped: {
          ...base.wrapped,
          late_night: {
            latest_time: "03:42",
            latest_hour: 3,
            latest_minute: 42,
            calendar_date: "2026-08-12",
            logical_date: "2026-08-11",
            late_night_days: 3,
            late_night_tokens: 240_000,
            late_night_pct: 20,
            kind: "deep_grind",
            source: "claude",
            project: "/proj/secret-mabiao",
            project_alias: "Project-01",
          },
          cards_manifest: [
            { id: "cover", enabled: true },
            { id: "overview", enabled: true },
            { id: "rhythm", enabled: true },
            { id: "circadian", enabled: true },
            { id: "late_night", enabled: true },
            { id: "persona", enabled: true },
          ],
        },
      }),
    );

    // 切到第 3 卡 rhythm：年报热力图支持「经典色阶 / 按主力来源」切换并展示连击区间
    fireEvent.click(screen.getByRole("tab", { name: "3. 节奏" }));
    expect(document.querySelector("[data-rhythm-layout]")?.getAttribute("data-rhythm-layout")).toBe(
      "year",
    );
    expect(screen.getByText("2026-08-12 – 2026-08-12")).toBeTruthy();
    expect(document.querySelector("[data-heatmap-mode]")?.getAttribute("data-heatmap-mode")).toBe(
      "classic",
    );
    fireEvent.click(screen.getByRole("radio", { name: "按主力来源" }));
    expect(document.querySelector("[data-heatmap-mode]")?.getAttribute("data-heatmap-mode")).toBe(
      "source",
    );

    fireEvent.click(screen.getByRole("button", { name: "打开 2026-08-12 工作时间线" }));
    expect(openDay).toHaveBeenCalledWith("2026-08-12", expect.objectContaining({
      card: "rhythm", sourceMode: true,
    }));
    // 切到第 4 卡 circadian：渲染手写 24 小时径向 SVG（无 ECharts）
    fireEvent.click(screen.getByRole("tab", { name: "4. 生物钟" }));
    expect(screen.getByRole("img", { name: "24 小时径向生物钟图" })).toBeTruthy();

    // 切到第 5 卡 late_night：巨幅电子时钟 + 05:00 归属前一夜标注 + 一键隐私打码
    fireEvent.click(screen.getByRole("tab", { name: "5. 深夜时刻" }));
    expect(screen.getByText("03:42")).toBeTruthy();
    expect(screen.getByText(/按 05:00 逻辑编码日切分/)).toBeTruthy();
    expect(screen.getByText("secret-mabiao")).toBeTruthy();

    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getByText("Project-01")).toBeTruthy();
  });

  it("switches across all four views without refetching, supports multi-aspect Card Gallery per-card copy/save, Long Poster copy/save, and disables actions on empty periods", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    const callsAfterLoad = invokeMock.mock.calls.length;

    // 顶部视图切换条提供全部四项
    expect(screen.getByRole("radio", { name: "故事流" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "卡片墙" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "浓缩长图" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "经典海报" })).toBeTruthy();

    // 切到卡片墙：不重新请求后端，仅渲染 cards_manifest 启用的 5 张卡
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(invokeMock.mock.calls.length).toBe(callsAfterLoad);
    expect(loadSharePreference().viewMode).toBe("gallery");
    expect(document.querySelectorAll("[data-wrapped-card]")).toHaveLength(5);

    // 切换画幅 1:1 / 16:9 并持久化到本机偏好
    fireEvent.click(screen.getByRole("radio", { name: "1:1 方图" }));
    expect(loadSharePreference().galleryAspect).toBe("1:1");
    expect(
      [...document.querySelectorAll("[data-wrapped-card]")].every(
        (node) => node.getAttribute("data-wrapped-aspect") === "1:1",
      ),
    ).toBe(true);

    fireEvent.click(screen.getByRole("radio", { name: "16:9 横版" }));
    expect(loadSharePreference().galleryAspect).toBe("16:9");

    // 卡片墙单卡复制与另存 PNG
    fireEvent.click(screen.getByRole("button", { name: "复制「总览」PNG" }));
    await vi.waitFor(() => {
      expect(copyReportImageMock).toHaveBeenCalledTimes(1);
    });
    expect(capturePosterMock).toHaveBeenLastCalledWith(
      document.querySelector('[data-wrapped-card="overview"]'),
    );

    fireEvent.click(screen.getByRole("button", { name: "另存「编程人格」PNG" }));
    await vi.waitFor(() => {
      expect(exportImageMock).toHaveBeenCalledWith(
        "码表报告-2026-08-10-persona.png",
        "data:image/png;base64,ZmFrZQ==",
      );
    });

    // 切到浓缩长图：同样不重新请求后端，共享皮肤与 0ms 隐私打码，支持复制与另存
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(invokeMock.mock.calls.length).toBe(callsAfterLoad);
    expect(loadSharePreference().viewMode).toBe("long");
    expect(document.querySelector("[data-wrapped-long-poster]")).toBeTruthy();
    expect(screen.getByText("secret-mabiao")).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: "终端绿" }));
    expect(
      document.querySelector("[data-wrapped-long-poster]")?.getAttribute("data-wrapped-skin"),
    ).toBe("wrapped-terminal");

    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    expect(invokeMock.mock.calls.length).toBe(callsAfterLoad);
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getAllByText("Project-01").length).toBeGreaterThanOrEqual(1);

    fireEvent.click(screen.getByRole("button", { name: "复制长图" }));
    await vi.waitFor(() => {
      expect(copyReportImageMock).toHaveBeenCalledTimes(2);
    });
    expect(capturePosterMock).toHaveBeenLastCalledWith(
      document.querySelector("[data-wrapped-long-poster]"),
    );

    fireEvent.click(screen.getByRole("button", { name: "另存 PNG" }));
    await vi.waitFor(() => {
      expect(exportImageMock).toHaveBeenCalledWith(
        "码表报告-2026-08-10-长图.png",
        "data:image/png;base64,ZmFrZQ==",
      );
    });

    // 空周期下浓缩长图禁用复制与另存，卡片墙无任何可点击导出动作
    const emptyReq = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("button", { name: "更早一周" }));
    await resolveAct(
      emptyReq,
      sampleReport({
        offset: 1,
        has_data: false,
        wrapped: {
          top_projects: [],
          rhythm: null,
          circadian: null,
          late_night: null,
          persona: null,
          cards_manifest: [
            { id: "cover", enabled: false },
            { id: "overview", enabled: false },
            { id: "rhythm", enabled: false },
            { id: "circadian", enabled: false },
            { id: "late_night", enabled: false },
            { id: "persona", enabled: false },
          ],
        },
      }),
    );

    expect(screen.getByText("这个周期没有消耗记录")).toBeTruthy();
    expect(document.querySelector("[data-wrapped-long-poster]")).toBeNull();
    expect(screen.getByRole("button", { name: "复制长图" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("button", { name: "另存 PNG" }).hasAttribute("disabled")).toBe(true);

    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(document.querySelector("[data-wrapped-card]")).toBeNull();
    expect(screen.queryByRole("button", { name: /复制.*PNG/ })).toBeNull();
    expect(screen.getByRole("button", { name: "复制配文" }).hasAttribute("disabled")).toBe(true);
    expect(screen.queryByRole("button", { name: /另存/ })).toBeNull();
  });

  it("enriches Story Deck, Gallery, and Long Poster with vocabulary card asynchronously and supports interactive term details + privacy mask", async () => {
    const sampleSemantic: ReportSemanticDto = {
      period_key: "week:2026-08-10:2026-08-16",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      analyzer_version: 2,
      from_cache: false,
      coverage: {
        total_sessions: 8,
        ready_sessions: 7,
        sampled_sessions: 7,
        unready_sessions: 1,
        excluded_generated_sessions: 1,
        bodyless_sources: ["aider"],
        bodyless_source_count: 1,
        is_sampled: false,
        sample_cap: 3000,
        filter_summary: {
          total_user_turns: 30,
          kept_user_turns: 22,
          filtered_slash_commands: 3,
          filtered_template_turns: 1,
          filtered_mechanical_turns: 4,
        },
      },
      top_tools: [{ name: { baseline: "Read", privacy: "Read" }, count: 12, session_count: 6 }],
      vocabulary: {
        top_terms: [
          {
            key: "rust",
            text: { baseline: "Rust", privacy: "Rust" },
            count: 15,
            session_count: 6,
            weight_tier: 3,
          },
          {
            key: "secret-mabiao",
            text: { baseline: "secret-mabiao", privacy: "Project-01" },
            count: 9,
            session_count: 4,
            weight_tier: 2,
          },
          {
            key: "sqlite",
            text: { baseline: "SQLite", privacy: "SQLite" },
            count: 7,
            session_count: 3,
            weight_tier: 1,
          },
        ],
        catchphrases: [
          {
            id: "zh_help_look",
            text: { baseline: "帮我看看", privacy: "帮我看看" },
            count: 6,
            session_count: 4,
          },
        ],
        languages: [{ name: "Rust", count: 15, session_count: 6, share_pct: 100 }],
        prompt_style: {
          id: "curious_explorer",
          avg_prompt_chars: 68,
          median_prompt_chars: 54,
          question_pct: 55,
          polite_pct: 30,
          code_block_pct: 10,
          kept_turn_count: 22,
          avg_turns_per_session: 3.1,
        },
      },
      themes: null,
      debug_story: null,
      human_moments: null,
      distilled_fingerprint: "0".repeat(64),
      distilled_pack: {
        period_key: "week:2026-08-10:2026-08-16",
        start_date: "2026-08-10",
        end_date: "2026-08-16",
        sampled_sessions: 7,
        top_terms: ["Rust", "Project-01", "SQLite"],
        catchphrases: ["帮我看看"],
        languages: ["Rust"],
        prompt_style: "curious_explorer",
        themes: [],
        evolution_granularity: "none",
        evolution_buckets: [],
        debug_story: null,
        human_moments: [],
      },
      cards_manifest: [
        { id: "vocabulary", enabled: true },
        { id: "themes", enabled: false },
        { id: "debug_story", enabled: false },
        { id: "human_moments", enabled: false },
      ],
    };

    const reportReq = queue.enqueue<ReportDto>("get_report");
    const semanticStartReq = queue.enqueue<ReportSemanticProgressDto>("start_report_semantic");
    render(<ReportPage />);

    // Stage 1 秒开，不等待 Stage 2
    await resolveAct(reportReq, sampleReport());
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "cover",
    );

    // Stage 2 完成后启用 vocabulary 卡片并展示非阻塞覆盖率轻提示
    await resolveAct(semanticStartReq, {
      run_id: 1,
      period_key: sampleSemantic.period_key,
      status: "done",
      done: 7,
      total: 7,
      error: "",
      result: sampleSemantic,
    });
    expect(document.querySelector("[data-semantic-hint]")?.textContent).toContain("Aider");
    expect(document.querySelector("[data-semantic-hint]")?.textContent).toContain("1 场会话尚未完成正文索引");

    // 切到故事流「高频词」卡，点击技术词查看频次与跨会话数
    fireEvent.click(screen.getByRole("tab", { name: /高频词/ }));
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "vocabulary",
    );
    expect(document.querySelector("[data-vocab-term-detail]")?.textContent).toContain(
      "提及 15 次 · 跨 6 场会话",
    );

    const projectTermBtn = document.querySelector<HTMLButtonElement>(
      '[data-vocab-term="secret-mabiao"]',
    );
    expect(projectTermBtn?.textContent).toContain("secret-mabiao");
    fireEvent.click(projectTermBtn!);
    expect(document.querySelector("[data-vocab-term-detail]")?.textContent).toContain(
      "提及 9 次 · 跨 4 场会话",
    );

    // 开启隐私打码：0ms 切换为 Project-01，无真实项目名泄漏
    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    expect(document.querySelector('[data-vocab-term="secret-mabiao"]')?.textContent).toContain(
      "Project-01",
    );
    expect(document.querySelector("[data-vocab-term-detail]")?.textContent).toContain("Project-01");
    expect(document.querySelector("[data-vocab-term-detail]")?.textContent).not.toContain(
      "secret-mabiao",
    );

    // 卡片墙包含 vocabulary 卡片，且静态卡片不保留词云交互选中框与单条详情条
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    const galleryVocab = document.querySelector('[data-gallery-card="vocabulary"]');
    expect(galleryVocab).not.toBeNull();
    expect(galleryVocab?.querySelector("[data-vocab-term-detail]")).toBeNull();
    expect(galleryVocab?.querySelector(".wc-vocab-chip.is-selected")).toBeNull();

    // 浓缩长图包含 vocabulary 区块
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(document.querySelector('[data-long-slot="vocabulary"]')).not.toBeNull();
    expect(document.querySelector('[data-long-vocabulary="true"]')).not.toBeNull();
  });

  it("gracefully hides vocabulary card across Story Deck, Gallery, and Long Poster when bodyless or insufficient", async () => {
    const emptySemantic: ReportSemanticDto = {
      period_key: "week:2026-08-10:2026-08-16",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      analyzer_version: 2,
      from_cache: false,
      coverage: {
        total_sessions: 0,
        ready_sessions: 0,
        sampled_sessions: 0,
        unready_sessions: 0,
        excluded_generated_sessions: 0,
        bodyless_sources: ["warp"],
        bodyless_source_count: 1,
        is_sampled: false,
        sample_cap: 3000,
        filter_summary: {
          total_user_turns: 0,
          kept_user_turns: 0,
          filtered_slash_commands: 0,
          filtered_template_turns: 0,
          filtered_mechanical_turns: 0,
        },
      },
      top_tools: [],
      vocabulary: null,
      themes: null,
      debug_story: null,
      human_moments: null,
      distilled_fingerprint: "0".repeat(64),
      distilled_pack: {
        period_key: "week:2026-08-10:2026-08-16",
        start_date: "2026-08-10",
        end_date: "2026-08-16",
        sampled_sessions: 0,
        top_terms: [],
        catchphrases: [],
        languages: [],
        prompt_style: null,
        themes: [],
        evolution_granularity: "none",
        evolution_buckets: [],
        debug_story: null,
        human_moments: [],
      },
      cards_manifest: [
        { id: "vocabulary", enabled: false },
        { id: "themes", enabled: false },
        { id: "debug_story", enabled: false },
        { id: "human_moments", enabled: false },
      ],
    };

    const reportReq = queue.enqueue<ReportDto>("get_report");
    const semanticStartReq = queue.enqueue<ReportSemanticProgressDto>("start_report_semantic");
    render(<ReportPage />);

    await resolveAct(reportReq, sampleReport());
    await resolveAct(semanticStartReq, {
      run_id: 2,
      period_key: emptySemantic.period_key,
      status: "done",
      done: 0,
      total: 0,
      error: "",
      result: emptySemantic,
    });

    expect(document.querySelector("[data-semantic-hint]")?.textContent).toContain("Warp");
    expect(screen.queryByRole("tab", { name: /高频词/ })).toBeNull();

    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(document.querySelector('[data-gallery-card="vocabulary"]')).toBeNull();

    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(document.querySelector('[data-long-slot="vocabulary"]')).toBeNull();
  });

  it("polls get_report_semantic_progress while running and calls cancel_report_semantic when switching period mid-scan", async () => {
    vi.useFakeTimers();
    try {
      const reportReq = queue.enqueue<ReportDto>("get_report");
      const semanticStartReq = queue.enqueue<ReportSemanticProgressDto>("start_report_semantic");
      render(<ReportPage />);

      await resolveAct(reportReq, sampleReport());
      await resolveAct(semanticStartReq, {
        run_id: 7,
        period_key: "week:2026-08-10:2026-08-16",
        status: "running",
        done: 3,
        total: 10,
        error: "",
        result: null,
      });

      expect(document.querySelector("[data-semantic-progress]")?.textContent).toContain("(3/10)");

      // 定时触发轮询进度更新
      const pollReq = queue.enqueue<ReportSemanticProgressDto>("get_report_semantic_progress");
      await vi.advanceTimersByTimeAsync(250);
      await resolveAct(pollReq, {
        run_id: 7,
        period_key: "week:2026-08-10:2026-08-16",
        status: "running",
        done: 6,
        total: 10,
        error: "",
        result: null,
      });
      expect(document.querySelector("[data-semantic-progress]")?.textContent).toContain("(6/10)");

      // 扫描未完成时切换周期：应立即调用 cancel_report_semantic 中断旧周期扫描
      const nextReportReq = queue.enqueue<ReportDto>("get_report");
      const cancelReq = queue.enqueue<ReportSemanticProgressDto>("cancel_report_semantic");
      fireEvent.click(screen.getByRole("button", { name: "更早一周" }));
      await resolveAct(cancelReq, {
        run_id: 7,
        period_key: "week:2026-08-10:2026-08-16",
        status: "cancelled",
        done: 6,
        total: 10,
        error: "",
        result: null,
      });
      expect(queue.calls.some((call) => call.cmd === "cancel_report_semantic")).toBe(true);
      await resolveAct(nextReportReq, sampleReport({ offset: 1, has_data: false }));
    } finally {
      vi.useRealTimers();
    }
  });

  it("renders themes, debug_story (with Story Deck progressive act reveal), and human_moments across Story Deck, Gallery, and Long Poster with 0ms privacy mask", async () => {
    const richSemantic: ReportSemanticDto = {
      period_key: "year:2026-01-01:2026-12-31",
      start_date: "2026-01-01",
      end_date: "2026-12-31",
      analyzer_version: 2,
      from_cache: false,
      coverage: {
        total_sessions: 16,
        ready_sessions: 16,
        sampled_sessions: 16,
        unready_sessions: 0,
        excluded_generated_sessions: 0,
        bodyless_sources: [],
        bodyless_source_count: 0,
        is_sampled: false,
        sample_cap: 3000,
        filter_summary: {
          total_user_turns: 60,
          kept_user_turns: 50,
          filtered_slash_commands: 4,
          filtered_template_turns: 2,
          filtered_mechanical_turns: 4,
        },
      },
      top_tools: [],
      vocabulary: {
        top_terms: [
          {
            key: "rust",
            text: { baseline: "Rust", privacy: "Rust" },
            count: 12,
            session_count: 6,
            weight_tier: 3,
          },
          {
            key: "react",
            text: { baseline: "React", privacy: "React" },
            count: 10,
            session_count: 5,
            weight_tier: 2,
          },
          {
            key: "sqlite",
            text: { baseline: "SQLite", privacy: "SQLite" },
            count: 8,
            session_count: 4,
            weight_tier: 1,
          },
        ],
        catchphrases: [],
        languages: [{ name: "Rust", count: 12, session_count: 6, share_pct: 100 }],
        prompt_style: {
          id: "iterative_refiner",
          avg_prompt_chars: 72,
          median_prompt_chars: 60,
          question_pct: 30,
          polite_pct: 20,
          code_block_pct: 10,
          kept_turn_count: 50,
          avg_turns_per_session: 3.1,
        },
      },
      themes: {
        clustered_sessions: 16,
        themes: [
          {
            id: "theme-1",
            domain: "frontend_ui",
            session_count: 10,
            share_pct: 63,
            keywords: [
              { baseline: "React", privacy: "React" },
              { baseline: "SecretPhoenix", privacy: "Project-01" },
            ],
            peak_bucket: "Q2",
            peak_hour: 15,
            projects: [
              {
                name: { baseline: "SecretPhoenix", privacy: "Project-01" },
                alias: "Project-01",
                session_count: 10,
              },
            ],
          },
          {
            id: "theme-2",
            domain: "data_storage",
            session_count: 6,
            share_pct: 37,
            keywords: [{ baseline: "SQLite", privacy: "SQLite" }],
            peak_bucket: "Q4",
            peak_hour: 21,
            projects: [],
          },
        ],
        evolution_granularity: "quarter",
        evolution: [
          {
            bucket: "Q1",
            total_sessions: 3,
            dominant_theme_id: "theme-1",
            dominant_domain: "frontend_ui",
            theme_counts: [{ theme_id: "theme-1", session_count: 3 }],
          },
          {
            bucket: "Q2",
            total_sessions: 7,
            dominant_theme_id: "theme-1",
            dominant_domain: "frontend_ui",
            theme_counts: [{ theme_id: "theme-1", session_count: 7 }],
          },
          {
            bucket: "Q3",
            total_sessions: 2,
            dominant_theme_id: "theme-2",
            dominant_domain: "data_storage",
            theme_counts: [{ theme_id: "theme-2", session_count: 2 }],
          },
          {
            bucket: "Q4",
            total_sessions: 4,
            dominant_theme_id: "theme-2",
            dominant_domain: "data_storage",
            theme_counts: [{ theme_id: "theme-2", session_count: 4 }],
          },
        ],
      },
      debug_story: {
        date: "2026-08-12",
        source: "claude",
        project: { baseline: "SecretPhoenix", privacy: "Project-01" },
        project_alias: "Project-01",
        turn_count: 6,
        error_signal_count: 2,
        verdict_id: "root_cause_hunter",
        acts: [
          {
            kind: "setup",
            turn_index: 1,
            excerpt: {
              baseline: "SecretPhoenix 启动时 192.168.1.9 连接超时报错",
              privacy: "Project-01 启动时 [PRIVATE_IP] 连接超时报错",
            },
          },
          {
            kind: "twist",
            turn_index: 3,
            excerpt: {
              baseline: "排查日志发现根因是缓存锁顺序反了",
              privacy: "排查日志发现根因是缓存锁顺序反了",
            },
          },
          {
            kind: "resolution",
            turn_index: 6,
            excerpt: {
              baseline: "调整加锁顺序后 SecretPhoenix 全量单测通过",
              privacy: "调整加锁顺序后 Project-01 全量单测通过",
            },
          },
        ],
        candidate_count: 2,
      },
      human_moments: {
        moments: [
          {
            id: "moment-1",
            tag: "eureka",
            quote: {
              baseline: "太爽了！SecretPhoenix 改完索引全套测试一次过！",
              privacy: "太爽了！Project-01 改完索引全套测试一次过！",
            },
            date: "2026-08-13",
            source: "codex",
            project: { baseline: "SecretPhoenix", privacy: "Project-01" },
            project_alias: "Project-01",
          },
        ],
        candidate_count: 2,
      },
      distilled_fingerprint: "b".repeat(64),
      distilled_pack: {
        period_key: "year:2026-01-01:2026-12-31",
        start_date: "2026-01-01",
        end_date: "2026-12-31",
        sampled_sessions: 16,
        top_terms: ["Rust", "React", "SQLite"],
        catchphrases: [],
        languages: ["Rust"],
        prompt_style: "iterative_refiner",
        themes: [],
        evolution_granularity: "quarter",
        evolution_buckets: [],
        debug_story: null,
        human_moments: [],
      },
      cards_manifest: [
        { id: "vocabulary", enabled: true },
        { id: "themes", enabled: true },
        { id: "debug_story", enabled: true },
        { id: "human_moments", enabled: true },
      ],
    };

    const reportReq = queue.enqueue<ReportDto>("get_report");
    const semanticStartReq = queue.enqueue<ReportSemanticProgressDto>("start_report_semantic");
    render(<ReportPage />);

    await resolveAct(reportReq, sampleReport());
    fireEvent.click(screen.getByRole("tab", { name: /编程人格/ }));
    await resolveAct(semanticStartReq, {
      run_id: 9,
      period_key: richSemantic.period_key,
      status: "done",
      done: 16,
      total: 16,
      error: "",
      result: richSemantic,
    });

    expect(screen.getByRole("tab", { name: /编程人格/ }).getAttribute("aria-selected")).toBe("true");
    // 1) 故事流「探索方向」卡 + 演进时间轴
    fireEvent.click(screen.getByRole("tab", { name: /探索方向/ }));
    expect(document.querySelector('[data-wrapped-card="themes"]')).not.toBeNull();
    expect(document.querySelector('[data-themes-evolution="quarter"]')).not.toBeNull();
    expect(document.querySelector('[data-wrapped-card="themes"]')?.textContent).toContain(
      "SecretPhoenix",
    );

    // 2) 故事流「排障三幕剧」卡：初始仅展示第一幕，逐幕揭晓后才展示第二幕、第三幕与收官短评
    fireEvent.click(screen.getByRole("tab", { name: /排障三幕剧/ }));
    expect(document.querySelectorAll("[data-debug-act]").length).toBe(1);
    expect(document.querySelector('[data-debug-act="setup"]')).not.toBeNull();
    expect(document.querySelector('[data-debug-verdict="true"]')).toBeNull();

    fireEvent.click(document.querySelector<HTMLButtonElement>("[data-debug-reveal-next]")!);
    expect(document.querySelectorAll("[data-debug-act]").length).toBe(2);
    expect(document.querySelector('[data-debug-act="twist"]')).not.toBeNull();

    fireEvent.click(document.querySelector<HTMLButtonElement>("[data-debug-reveal-next]")!);
    expect(document.querySelectorAll("[data-debug-act]").length).toBe(3);
    expect(document.querySelector('[data-debug-act="resolution"]')).not.toBeNull();
    expect(document.querySelector('[data-debug-verdict="true"]')).not.toBeNull();

    // 3) 故事流「人类高光」卡 + 0ms 实时隐私打码切换
    fireEvent.click(screen.getByRole("tab", { name: /人类高光/ }));
    expect(document.querySelector('[data-wrapped-card="human_moments"]')?.textContent).toContain(
      "SecretPhoenix",
    );
    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    expect(document.querySelector('[data-wrapped-card="human_moments"]')?.textContent).toContain(
      "Project-01",
    );
    expect(
      document.querySelector('[data-wrapped-card="human_moments"]')?.textContent,
    ).not.toContain("SecretPhoenix");

    // 4) 卡片墙：3 张新卡全部就绪且排障三幕剧默认展开全部 3 幕（含隐私打码）
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(document.querySelector('[data-gallery-card="themes"]')).not.toBeNull();
    const galleryDebug = document.querySelector('[data-gallery-card="debug_story"]');
    expect(galleryDebug).not.toBeNull();
    expect(galleryDebug?.querySelectorAll("[data-debug-act]").length).toBe(3);
    expect(galleryDebug?.textContent).not.toContain("SecretPhoenix");
    expect(galleryDebug?.textContent).not.toContain("192.168.1.9");
    expect(document.querySelector('[data-gallery-card="human_moments"]')).not.toBeNull();

    // 5) 浓缩长图：渲染 themes、debug_story 与 human_moments 区块并遵守隐私打码
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(document.querySelector('[data-long-slot="highlights"]')).not.toBeNull();
    expect(document.querySelector('[data-long-themes="true"]')).not.toBeNull();
    expect(document.querySelector('[data-long-debug-story="true"]')).not.toBeNull();
    expect(document.querySelector('[data-long-human-moments="true"]')).not.toBeNull();
    expect(document.querySelector('[data-long-slot="highlights"]')?.textContent).not.toContain(
      "SecretPhoenix",
    );
  });

  it("exports vector SVG across Story Deck, Card Gallery, and Long Poster (not Classic) and honors privacy mask", async () => {
    exportSvgMock.mockClear();
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    // 1) 故事流导出矢量 SVG（开启隐私打码）
    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    fireEvent.click(screen.getByRole("tab", { name: /总览/ }));
    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toBe("已保存 SVG");
    });
    expect(exportSvgMock).toHaveBeenCalledTimes(1);
    const [storyFilename, storySvg] = exportSvgMock.mock.calls[0];
    expect(storyFilename).toBe("码表报告-2026-08-10-overview.svg");
    expect(storySvg).toContain("<svg ");
    expect(storySvg).toContain("Project-01");
    expect(storySvg).not.toContain("secret-mabiao");

    // 2) 卡片墙单卡导出矢量 SVG（承接当前画幅与皮肤）
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    fireEvent.click(screen.getByRole("radio", { name: "1:1 方图" }));
    fireEvent.click(screen.getByRole("radio", { name: "终端绿" }));
    fireEvent.click(screen.getByRole("button", { name: "导出「编程人格」SVG" }));
    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toBe("已保存 SVG");
    });
    expect(exportSvgMock).toHaveBeenCalledTimes(2);
    const [galleryFilename, gallerySvg] = exportSvgMock.mock.calls[1];
    expect(galleryFilename).toBe("码表报告-2026-08-10-persona.svg");
    expect(gallerySvg).toContain('viewBox="0 0 720 720"');
    expect(gallerySvg).toContain('data-wrapped-skin="wrapped-terminal"');

    // 3) 浓缩长图导出矢量 SVG
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toBe("已保存 SVG");
    });
    expect(exportSvgMock).toHaveBeenCalledTimes(3);
    const [longFilename, longSvg] = exportSvgMock.mock.calls[2];
    expect(longFilename).toBe("码表报告-2026-08-10-长图.svg");
    expect(longSvg).toContain('data-wrapped-long-poster="true"');
    expect(longSvg).not.toContain("secret-mabiao");

    // 4) 经典海报不提供 SVG 导出，维持 PNG 路线
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    expect(screen.queryByRole("button", { name: /SVG/ })).toBeNull();
  });

  it("exports a selected statistics-only subset without costs or project names", async () => {
    exportReportPngBatchMock.mockClear();
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(screen.getByText("secret-mabiao")).toBeTruthy();
    fireEvent.click(screen.getByLabelText("只分享统计"));
    expect(screen.queryByText("secret-mabiao")).toBeNull();
    expect(document.querySelector(".wc-hero-cost")).toBeNull();
    fireEvent.click(screen.getByLabelText("选择导出「节奏」"));
    fireEvent.click(screen.getByRole("button", { name: "导出已选 3 张 (PNG)" }));
    await vi.waitFor(() => expect(exportReportPngBatchMock).toHaveBeenCalledTimes(1));
    expect(exportReportPngBatchMock.mock.calls[0][1].map((f) => f.filename)).toEqual([
      "01-cover.png", "02-overview.png", "03-circadian.png",
    ]);
  });

  it("batch exports only enabled Gallery cards as sequential PNGs, locks controls while running, and disables on empty periods", async () => {
    exportReportPngBatchMock.mockClear();
    capturePosterMock.mockClear();

    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    const batchButton = screen.getByRole("button", { name: "批量导出全部卡片 (PNG)" });
    expect(batchButton.hasAttribute("disabled")).toBe(false);

    // 挂起第一次光栅化，验证导出期间锁定周期、视图、皮肤、隐私与画幅控件
    let releaseFirst!: (value: string) => void;
    capturePosterMock.mockImplementationOnce(
      () =>
        new Promise<string>((resolve) => {
          releaseFirst = resolve;
        }),
    );

    fireEvent.click(batchButton);

    await vi.waitFor(() => {
      expect(screen.getByRole("radio", { name: "故事流" }).hasAttribute("disabled")).toBe(true);
    });
    expect(screen.getByRole("switch", { name: "隐私打码" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("radio", { name: "终端绿" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("radio", { name: "1:1 方图" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("button", { name: "更早一周" }).hasAttribute("disabled")).toBe(true);

    releaseFirst("data:image/png;base64,Zmlyc3Q=");

    await vi.waitFor(() => {
      expect(exportReportPngBatchMock).toHaveBeenCalledTimes(1);
    });
    const [periodTag, files] = exportReportPngBatchMock.mock.calls[0];
    expect(periodTag).toBe("2026-08-10");
    // 仅导出当前周期 cards_manifest 启用的 5 张卡，且按 01-cover.png … 顺序命名（不包含未启用的 late_night）
    expect(files.map((f) => f.filename)).toEqual([
      "01-cover.png",
      "02-overview.png",
      "03-rhythm.png",
      "04-circadian.png",
      "05-persona.png",
    ]);

    // 导出完成后展示目标子目录反馈并解锁控件
    await vi.waitFor(() => {
      expect(
        screen.getByRole("status").textContent,
      ).toContain("/tmp/mabiao-report-2026-08-10-20261215-213000-abc123");
    });
    expect(screen.getByRole("radio", { name: "故事流" }).hasAttribute("disabled")).toBe(false);

    // 切到空周期后，批量导出按钮被禁用
    const emptyReq = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("button", { name: "更早一周" }));
    await resolveAct(
      emptyReq,
      sampleReport({
        offset: 1,
        has_data: false,
        wrapped: {
          top_projects: [],
          rhythm: null,
          circadian: null,
          late_night: null,
          persona: null,
          cards_manifest: [
            { id: "cover", enabled: false },
            { id: "overview", enabled: false },
            { id: "rhythm", enabled: false },
            { id: "circadian", enabled: false },
            { id: "late_night", enabled: false },
            { id: "persona", enabled: false },
          ],
        },
      }),
    );

    expect(
      screen.getByRole("button", { name: "批量导出全部卡片 (PNG)" }).hasAttribute("disabled"),
    ).toBe(true);
  });

  it("exposes Brief (简版) across week and year modes with adaptive rhythm visuals, PNG copy/save, and SVG export", async () => {
    exportSvgMock.mockClear();
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    // 周报下直接支持「简版」，自动渲染柱状节律图与 mabiao.dev 页脚
    const compactRadio = screen.getByRole("radio", { name: "简版" });
    expect(compactRadio).toBeTruthy();
    fireEvent.click(compactRadio);
    expect(document.querySelector("[data-wrapped-annual-compact]")).toBeTruthy();
    expect(screen.getByText("本周 AI 协作档案")).toBeTruthy();
    expect(document.querySelector('[data-compact-rhythm-mode="bars"]')).toBeTruthy();
    expect(document.querySelector(".wab-head-group")?.textContent).toContain(
      "https://mabiao.dev",
    );
    expect(document.querySelector(".wab-foot")?.textContent).not.toContain("mabiao.dev");
    expect(loadSharePreference().viewMode).toBe("compact");

    // 导出周报简版 SVG
    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(exportSvgMock).toHaveBeenCalledWith(
        "码表报告-2026-08-10-简版.svg",
        expect.stringContaining('data-wrapped-annual-compact="true"'),
      );
      expect(screen.getByRole("status").textContent).toContain("已保存 SVG");
      expect(screen.getByRole("radio", { name: "年报" }).hasAttribute("disabled")).toBe(false);
    });

    // 切到年报后保持「简版」并切换为全年热力图
    const yearly = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("radio", { name: "年报" }));
    await resolveAct(
      yearly,
      sampleReport({
        period_kind: "year",
        start_date: "2026-01-01",
        end_date: "2026-12-16",
        is_in_progress: true,
      }),
    );

    expect(document.querySelector("[data-wrapped-annual-compact]")).toBeTruthy();
    expect(screen.getByText("2026 REWIND")).toBeTruthy();
    expect(screen.getByText("年度 AI 协作档案")).toBeTruthy();
    expect(document.querySelector('[data-compact-rhythm-mode="heatmap"]')).toBeTruthy();

    // 复制简版 PNG
    fireEvent.click(screen.getByRole("button", { name: "复制简版" }));
    await vi.waitFor(() => {
      expect(copyReportImageMock).toHaveBeenCalledTimes(1);
    });
    expect(capturePosterMock).toHaveBeenLastCalledWith(
      document.querySelector("[data-wrapped-annual-compact]"),
    );

    // 另存简版 PNG
    fireEvent.click(screen.getByRole("button", { name: "另存 PNG" }));
    await vi.waitFor(() => {
      expect(exportImageMock).toHaveBeenCalledWith(
        "码表报告-2026-简版.png",
        "data:image/png;base64,ZmFrZQ==",
      );
    });

    // 导出年报简版矢量 SVG
    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(exportSvgMock).toHaveBeenCalledWith(
        "码表报告-2026-简版.svg",
        expect.stringContaining('data-wrapped-annual-compact="true"'),
      );
      expect(screen.getByRole("status").textContent).toContain("已保存 SVG");
      expect(screen.getByRole("radio", { name: "周报" }).hasAttribute("disabled")).toBe(false);
    });

    // 切回周报时保留「简版」并自动切回周报柱状图
    const backToWeek = queue.enqueue<ReportDto>("get_report");
    fireEvent.click(screen.getByRole("radio", { name: "周报" }));
    await resolveAct(backToWeek, sampleReport());
    expect(screen.getByText("本周 AI 协作档案")).toBeTruthy();
    expect(document.querySelector('[data-compact-rhythm-mode="bars"]')).toBeTruthy();
  });

  it("supports Long Poster section presets/toggles synced to SVG and persists optional personal handle across views", async () => {
    exportSvgMock.mockClear();
    const base = sampleReport();
    const richReport = sampleReport({
      wrapped: {
        ...base.wrapped,
        metrics: {
          cost_leaders: [],
          response_speed: [],
        },
        cards_manifest: [
          ...base.wrapped.cards_manifest.slice(0, 2),
          { id: "cost_cache", enabled: true },
          ...base.wrapped.cards_manifest.slice(2),
        ],
      },
    });
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, richReport);

    // 1) 开篇卡自带趣味体量类比，网址放在页头、页脚不放网址
    const coverText = document.querySelector('[data-wrapped-card="cover"]')?.textContent ?? "";
    expect(coverText).toContain("≈ 相当于");
    expect(document.querySelector('[data-wrapped-card="cover"] .wc-head')?.textContent).toContain(
      "https://mabiao.dev",
    );
    expect(
      document.querySelector('[data-wrapped-card="cover"] .wc-foot')?.textContent,
    ).not.toContain("mabiao.dev");

    // 2) 输入可选个人署名：0ms 立即出现在页头（故事流/长图/简版/经典海报）并持久化，清空后不占位
    const callsBefore = invokeMock.mock.calls.length;
    const sigInput = screen.getByLabelText("个人署名（可选）");
    fireEvent.change(sigInput, { target: { value: "@dev_alice" } });
    expect(invokeMock.mock.calls.length).toBe(callsBefore);
    expect(loadSharePreference().signature).toBe("@dev_alice");
    expect(document.querySelector('[data-wrapped-card="cover"] .wc-head')?.textContent).toContain(
      "@dev_alice",
    );
    expect(
      document.querySelector('[data-wrapped-card="cover"] .wc-foot')?.textContent,
    ).not.toContain("@dev_alice");

    // 3) 切到浓缩长图：支持「精简分享」预设与单板块切换，并同步作用于矢量 SVG
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(document.querySelector('[data-long-toolbar="true"]')).toBeTruthy();
    expect(document.querySelector('[data-long-section="cost_cache"]')).toBeTruthy();
    expect(document.querySelector("#wrapped-long-poster .wc-head")?.textContent).toContain(
      "@dev_alice",
    );

    fireEvent.click(screen.getByRole("button", { name: "精简分享" }));
    expect(document.querySelector('[data-long-section="cost_cache"]')).toBeNull();
    expect(document.querySelector('[data-long-section="rhythm"]')).toBeTruthy();

    // 单独再取消「生物钟」
    fireEvent.click(screen.getByRole("button", { name: "生物钟" }));
    expect(document.querySelector('[data-long-section="circadian"]')).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toBe("已保存 SVG");
      expect(screen.getByRole("button", { name: "清空署名" }).hasAttribute("disabled")).toBe(false);
    });
    const [, longSvg] = exportSvgMock.mock.calls[0];
    expect(longSvg).toContain("https://mabiao.dev");
    expect(longSvg).toContain("@dev_alice");
    expect(longSvg).not.toContain("费用与缓存");
    expect(longSvg).not.toContain("24 小时生物钟");

    // 点「全部板块」恢复全部板块
    fireEvent.click(screen.getByRole("button", { name: "全部板块" }));
    expect(document.querySelector('[data-long-section="cost_cache"]')).toBeTruthy();
    expect(document.querySelector('[data-long-section="circadian"]')).toBeTruthy();

    // 清空署名后从经典海报和长图中彻底移除
    fireEvent.click(screen.getByRole("button", { name: "清空署名" }));
    expect(loadSharePreference().signature).toBe("");
    expect(document.querySelector("#wrapped-long-poster")?.textContent).not.toContain("@dev_alice");
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    expect(document.querySelector("#report-poster")?.textContent).not.toContain("@dev_alice");
  });

  it("shows stats-only checkbox only in Gallery, enforces global 0ms Hide Cost across all views & SVG, and redacts private model names", async () => {
    exportSvgMock.mockClear();
    const base = sampleReport();
    const reportWithPrivateModels = sampleReport({
      models: ["http://10.0.0.8:8000/secret-mabiao-v2"],
      cursor_account: {
        total_tokens: 500_000,
        event_count: 5,
        cost: 1.5,
        models: ["secret-mabiao-cursor@corp.internal"],
        redacted_models: [
          { baseline: "secret-mabiao-cursor@corp.internal", privacy: "Project-01-cursor@[INTERNAL_HOST]" },
        ],
      },
      wrapped: {
        ...base.wrapped,
        models: [
          { baseline: "http://10.0.0.8:8000/secret-mabiao-v2", privacy: "[URL]" },
        ],
        metrics: {
          cost_leaders: [],
          response_speed: [],
        },
        cards_manifest: [
          ...base.wrapped.cards_manifest.slice(0, 2),
          { id: "cost_cache", enabled: true },
          ...base.wrapped.cards_manifest.slice(2),
        ],
      },
    });
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, reportWithPrivateModels);

    // 1) 非卡片墙视图绝不渲染「只分享统计」假开关
    expect(screen.queryByLabelText("只分享统计")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    expect(screen.queryByLabelText("只分享统计")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    expect(screen.queryByLabelText("只分享统计")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    expect(screen.getByLabelText("只分享统计")).toBeTruthy();

    // 2) 开启「隐藏费用」：0ms 隐藏全部金额与费用卡，且持久化偏好
    fireEvent.click(screen.getByRole("radio", { name: "故事流" }));
    expect(screen.getByRole("tab", { name: /费用与缓存/ })).toBeTruthy();
    expect(document.querySelector(".wc-hero-cost")?.textContent).toBe("$2.50");

    const callsBefore = invokeMock.mock.calls.length;
    fireEvent.click(screen.getByRole("switch", { name: "隐藏费用" }));
    expect(invokeMock.mock.calls.length).toBe(callsBefore);
    expect(loadSharePreference().hideCost).toBe(true);
    expect(document.querySelector(".wc-hero-cost")).toBeNull();
    expect(screen.queryByRole("tab", { name: /费用与缓存/ })).toBeNull();

    // 总览卡无费用、Cursor 账号无费用
    fireEvent.click(screen.getByRole("tab", { name: /总览/ }));
    expect(document.querySelector('[data-wrapped-card="overview"]')?.textContent).not.toContain("$");

    // 隐私打码同步脱敏 wrapped.models 与 cursor_account.redacted_models
    fireEvent.click(screen.getByRole("switch", { name: "隐私打码" }));
    const overviewText = document.querySelector('[data-wrapped-card="overview"]')?.textContent ?? "";
    expect(overviewText).not.toContain("10.0.0.8");
    expect(overviewText).not.toContain("corp.internal");
    expect(overviewText).toContain("[URL]");

    // 浓缩长图 SVG 同样零费用、零私有模型名
    fireEvent.click(screen.getByRole("radio", { name: "浓缩长图" }));
    fireEvent.click(screen.getByRole("button", { name: "导出矢量 SVG" }));
    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toBe("已保存 SVG");
      expect(screen.getByRole("radio", { name: "经典海报" }).hasAttribute("disabled")).toBe(false);
    });
    const [, longSvg] = exportSvgMock.mock.calls[0];
    expect(longSvg).not.toContain("$2.50");
    expect(longSvg).not.toContain("$1.50");
    expect(longSvg).not.toContain("10.0.0.8");

    // 经典海报：隐藏总费用、Cursor 费用，最贵会话降级为消耗最多的一次（Token 口径）
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    const classicText = document.querySelector("#report-poster")?.textContent ?? "";
    expect(classicText).not.toContain("$2.50");
    expect(classicText).not.toContain("$1.50");
    expect(classicText).toContain("消耗最多的一次");
    expect(classicText).toContain("1.2M token");
    expect(classicText).not.toContain("10.0.0.8");
  });

  it("strips interactive controls and expands all 3 debug acts during static PNG export in Story Deck", async () => {
    const base = sampleReport();
    const yearlyReport = sampleReport({
      period_kind: "year",
      start_date: "2026-01-01",
      end_date: "2026-08-19",
      wrapped: {
        ...base.wrapped,
      },
    });
    const richSemantic: ReportSemanticDto = {
      period_key: "year:2026-01-01:2026-08-19",
      start_date: "2026-01-01",
      end_date: "2026-08-19",
      analyzer_version: 2,
      from_cache: false,
      coverage: {
        total_sessions: 8,
        ready_sessions: 8,
        sampled_sessions: 8,
        unready_sessions: 0,
        excluded_generated_sessions: 0,
        bodyless_sources: [],
        bodyless_source_count: 0,
        is_sampled: false,
        sample_cap: 3000,
        filter_summary: {
          total_user_turns: 20,
          kept_user_turns: 18,
          filtered_slash_commands: 1,
          filtered_template_turns: 0,
          filtered_mechanical_turns: 1,
        },
      },
      top_tools: [],
      vocabulary: {
        top_terms: [
          { key: "rust", text: { baseline: "Rust", privacy: "Rust" }, count: 12, session_count: 5, weight_tier: 3 },
        ],
        catchphrases: [],
        languages: [{ name: "Rust", count: 12, session_count: 5, share_pct: 100 }],
        prompt_style: {
          id: "iterative_refiner",
          avg_prompt_chars: 60,
          median_prompt_chars: 50,
          question_pct: 30,
          polite_pct: 20,
          code_block_pct: 10,
          kept_turn_count: 18,
          avg_turns_per_session: 3,
        },
      },
      themes: null,
      debug_story: {
        date: "2026-08-12",
        source: "claude",
        project: { baseline: "secret-mabiao", privacy: "Project-01" },
        project_alias: "Project-01",
        turn_count: 6,
        error_signal_count: 2,
        verdict_id: "root_cause_hunter",
        candidate_count: 1,
        acts: [
          { kind: "setup", turn_index: 1, excerpt: { baseline: "第一幕起因", privacy: "第一幕起因" } },
          { kind: "twist", turn_index: 3, excerpt: { baseline: "第二幕转折", privacy: "第二幕转折" } },
          { kind: "resolution", turn_index: 6, excerpt: { baseline: "第三幕破局", privacy: "第三幕破局" } },
        ],
      },
      human_moments: null,
      distilled_fingerprint: "c".repeat(64),
      distilled_pack: {
        period_key: "year:2026-01-01:2026-08-19",
        start_date: "2026-01-01",
        end_date: "2026-08-19",
        sampled_sessions: 8,
        top_terms: ["Rust"],
        catchphrases: [],
        languages: ["Rust"],
        prompt_style: "iterative_refiner",
        themes: [],
        evolution_granularity: "none",
        evolution_buckets: [],
        debug_story: null,
        human_moments: [],
      },
      cards_manifest: [
        { id: "vocabulary", enabled: true },
        { id: "themes", enabled: false },
        { id: "debug_story", enabled: true },
        { id: "human_moments", enabled: false },
      ],
    };

    const reportReq = queue.enqueue<ReportDto>("get_report");
    const semanticReq = queue.enqueue<ReportSemanticProgressDto>("start_report_semantic");
    render(<ReportPage />);
    await resolveAct(reportReq, yearlyReport);
    await resolveAct(semanticReq, {
      run_id: 11,
      period_key: richSemantic.period_key,
      status: "done",
      done: 8,
      total: 8,
      error: "",
      result: richSemantic,
    });

    // 1) 排障三幕剧：预览态仅显示第 1 幕 + 揭晓按钮；截图瞬间必须展开全部 3 幕且移除按钮
    fireEvent.click(screen.getByRole("tab", { name: /排障三幕剧/ }));
    expect(document.querySelectorAll("[data-debug-act]").length).toBe(1);
    expect(document.querySelector("[data-debug-reveal-controls]")).not.toBeNull();

    let capturedDebugSnapshot: { acts: number; hasControls: boolean; hasVerdict: boolean } | null = null;
    capturePosterMock.mockImplementationOnce((node) => {
      capturedDebugSnapshot = {
        acts: node.querySelectorAll("[data-debug-act]").length,
        hasControls: node.querySelector("[data-debug-reveal-controls]") !== null,
        hasVerdict: node.querySelector("[data-debug-verdict]") !== null,
      };
      return Promise.resolve("data:image/png;base64,ZmFrZQ==");
    });
    fireEvent.click(screen.getByRole("button", { name: "复制当前卡" }));
    await vi.waitFor(() => expect(copyReportImageMock).toHaveBeenCalledTimes(1));
    expect(capturedDebugSnapshot).toEqual({ acts: 3, hasControls: false, hasVerdict: true });

    // 2) 年报热力图：预览态有着色切换按钮；截图瞬间必须隐藏 .wc-mode-toggle
    fireEvent.click(screen.getByRole("tab", { name: /节奏/ }));
    expect(document.querySelector(".wc-mode-toggle")).not.toBeNull();

    let capturedHeatmapHasToggle: boolean | null = null;
    capturePosterMock.mockImplementationOnce((node) => {
      capturedHeatmapHasToggle = node.querySelector(".wc-mode-toggle") !== null;
      return Promise.resolve("data:image/png;base64,ZmFrZQ==");
    });
    fireEvent.click(screen.getByRole("button", { name: "复制当前卡" }));
    await vi.waitFor(() => expect(copyReportImageMock).toHaveBeenCalledTimes(2));
    expect(capturedHeatmapHasToggle).toBe(false);
    // 导出结束后恢复交互按钮
    expect(document.querySelector(".wc-mode-toggle")).not.toBeNull();
  });

  it("supports Morning Mist skin, PNG outer frame backdrop, 3:4 gallery aspect, quick highlight selection, and copyable social caption", async () => {
    const writeTextMock = vi.fn<(text: string) => Promise<void>>().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: writeTextMock },
    });

    const base = sampleReport();
    const reportWithMetrics = sampleReport({
      wrapped: {
        ...base.wrapped,
        metrics: { cost_leaders: [], response_speed: [] },
        cards_manifest: [
          ...base.wrapped.cards_manifest.slice(0, 2),
          { id: "cost_cache", enabled: true },
          ...base.wrapped.cards_manifest.slice(2),
        ],
      },
    });
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, reportWithMetrics);

    // 1) 切换「晨雾浅色」皮肤并开启「PNG 外框衬底」
    fireEvent.click(screen.getByRole("radio", { name: "晨雾浅色" }));
    expect(loadSharePreference().wrappedSkinId).toBe("wrapped-daylight");
    expect(document.querySelector('[data-wrapped-skin="wrapped-daylight"]')).toBeTruthy();

    fireEvent.click(screen.getByLabelText("PNG 外框衬底"));
    expect(loadSharePreference().pngBackdrop).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "复制当前卡" }));
    await vi.waitFor(() => {
      expect(capturePosterMock).toHaveBeenLastCalledWith(
        document.querySelector('[data-wrapped-card="cover"]'),
        { backdropColor: "#e4edf7" },
      );
      expect(screen.getByRole("status").textContent).toBe("已复制，可以去聊天窗口粘贴了");
      expect(screen.getByRole("button", { name: "复制配文" }).hasAttribute("disabled")).toBe(false);
    });

    // 2) 一键「复制配文」遵循隐藏费用与个人署名
    fireEvent.change(screen.getByLabelText("个人署名（可选）"), {
      target: { value: "@coder_x" },
    });
    fireEvent.click(screen.getByRole("switch", { name: "隐藏费用" }));
    fireEvent.click(screen.getByRole("button", { name: "复制配文" }));
    await vi.waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledTimes(1);
      expect(screen.getByRole("status").textContent).toBe("已复制配文，可直接粘贴分享");
    });
    const caption = writeTextMock.mock.calls[0]?.[0] ?? "";
    expect(caption).toContain("本周 AI 编程回顾");
    expect(caption).toContain("@coder_x");
    expect(caption).toContain("https://mabiao.dev/");
    expect(caption).not.toContain("$2.50");

    // 3) 卡片墙支持 3:4 社媒画幅、精选导出快捷预设与未选卡片视觉淡化
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    fireEvent.click(screen.getByRole("radio", { name: "3:4 社媒" }));
    expect(loadSharePreference().galleryAspect).toBe("3:4");
    expect(document.querySelector('[data-gallery-aspect="3:4"]')).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "精选导出" }));
    expect(
      document.querySelector('[data-gallery-card="circadian"]')?.getAttribute("data-gallery-selected"),
    ).toBe("false");
    expect(document.querySelector('[data-gallery-card="circadian"]')?.className).toContain(
      "is-excluded",
    );

    fireEvent.click(screen.getByRole("button", { name: "全选" }));
    expect(
      document.querySelector('[data-gallery-card="circadian"]')?.getAttribute("data-gallery-selected"),
    ).toBe("true");

    // 卡片墙开启「只分享统计」后，复制配文同步隐藏模型名与费用
    fireEvent.click(screen.getByLabelText("只分享统计"));
    fireEvent.click(screen.getByRole("button", { name: "复制配文" }));
    await vi.waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledTimes(2);
    });
    const statsCaption = writeTextMock.mock.calls[1]?.[0] ?? "";
    expect(statsCaption).not.toContain("claude-sonnet-5");
    expect(statsCaption).not.toContain("$2.50");
  });

  it("supports collapsible Zen inspector mode, Gallery-to-Story card focus, direction-aware Story navigation, and skin-reactive stage ambiance", async () => {
    const initial = queue.enqueue<ReportDto>("get_report");
    render(<ReportPage />);
    await resolveAct(initial, sampleReport());

    const pageRoot = document.querySelector(".report-page");
    const stage = document.querySelector(".report-page-stage");
    expect(pageRoot?.getAttribute("data-inspector-open")).toBe("true");
    expect(stage?.getAttribute("data-stage-skin")).toBe("wrapped-midnight");

    // 1) 收起 / 展开左侧配置栏进入沉浸式展陈模式
    fireEvent.click(screen.getByRole("button", { name: "收起配置栏" }));
    expect(pageRoot?.getAttribute("data-inspector-open")).toBe("false");
    expect(pageRoot?.className).toContain("is-inspector-collapsed");
    fireEvent.click(screen.getByRole("button", { name: "展开配置栏" }));
    expect(pageRoot?.getAttribute("data-inspector-open")).toBe("true");

    // 2) 故事流方向感知切换与章节头同步
    fireEvent.click(screen.getByRole("button", { name: "下一张卡片" }));
    expect(document.querySelector(".report-story-card-slot")?.className).toContain("is-dir-next");
    expect(document.querySelector(".report-story-chapter-name")?.textContent).toBe("总览");
    fireEvent.click(screen.getByRole("button", { name: "上一张卡片" }));
    expect(document.querySelector(".report-story-card-slot")?.className).toContain("is-dir-prev");
    expect(document.querySelector(".report-story-chapter-name")?.textContent).toBe("开篇");

    // 3) 皮肤与经典风格联动舞台环境光属性
    fireEvent.click(screen.getByRole("radio", { name: "画报白纸" }));
    expect(stage?.getAttribute("data-stage-skin")).toBe("wrapped-editorial");
    fireEvent.click(screen.getByRole("radio", { name: "经典海报" }));
    expect(stage?.getAttribute("data-stage-skin")).toBe("classic-dark-analytics");
    fireEvent.click(screen.getByRole("radio", { name: "浅色磨砂" }));
    expect(stage?.getAttribute("data-stage-skin")).toBe("classic-light-glass");

    // 4) 卡片墙单卡快捷聚焦至故事流对应卡片
    fireEvent.click(screen.getByRole("radio", { name: "卡片墙" }));
    fireEvent.click(screen.getByRole("button", { name: "在故事流查看「生物钟」" }));
    expect(loadSharePreference().viewMode).toBe("story");
    expect(document.querySelector("[data-wrapped-card]")?.getAttribute("data-wrapped-card")).toBe(
      "circadian",
    );
  });
});
