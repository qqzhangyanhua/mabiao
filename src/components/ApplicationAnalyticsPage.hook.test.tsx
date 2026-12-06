import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EMPTY_BEHAVIOR_PORTRAIT } from "../lib/behaviorPortrait";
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
  ...EMPTY_BEHAVIOR_PORTRAIT,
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

const RICH_PORTRAIT: BehaviorPortraitDto = {
  ...PORTRAIT,
  index_coverage: {
    indexed_sessions: 2,
    total_sessions: 5,
    pending_sessions: 2,
    bodyless_sessions: 1,
  },
  message_histogram: {
    bins: [
      { key: "m_le_5", label: "≤ 5", count: 1, is_mode: false },
      { key: "m_6_15", label: "6–15", count: 4, is_mode: true },
      { key: "m_16_30", label: "16–30", count: 2, is_mode: false },
      { key: "m_31_60", label: "31–60", count: 0, is_mode: false },
      { key: "m_61_120", label: "61–120", count: 0, is_mode: false },
      { key: "m_gt_120", label: "> 120", count: 0, is_mode: false },
    ],
    sample_count: 7,
    median: 10,
  },
  active_duration_histogram: {
    bins: [
      { key: "d_lt_2m", label: "< 2m", count: 1, is_mode: false },
      { key: "d_2_5m", label: "2–5m", count: 2, is_mode: false },
      { key: "d_5_15m", label: "5–15m", count: 3, is_mode: true },
      { key: "d_15_30m", label: "15–30m", count: 1, is_mode: false },
      { key: "d_30_60m", label: "30–60m", count: 0, is_mode: false },
      { key: "d_ge_60m", label: "≥ 60m", count: 0, is_mode: false },
    ],
    sample_count: 7,
    median: 8,
  },
  autonomy_histogram: {
    bins: [
      { key: "a_0", label: "0", count: 1, is_mode: false },
      { key: "a_0_1", label: "0–1", count: 0, is_mode: false },
      { key: "a_1_3", label: "1–3", count: 1, is_mode: false },
      { key: "a_3_8", label: "3–8", count: 3, is_mode: true },
      { key: "a_8_20", label: "8–20", count: 0, is_mode: false },
      { key: "a_gt_20", label: "> 20", count: 0, is_mode: false },
    ],
    sample_count: 5,
    median: 4.5,
  },
  total_tool_calls: 19,
  top_tools: [
    { name: "Read", category: "read", call_count: 10, failure_count: 0, session_count: 2, share: 10 / 19 },
    { name: "Bash", category: "shell", call_count: 6, failure_count: 1, session_count: 2, share: 6 / 19 },
    { name: "mcp__github__search", category: "mcp", call_count: 3, failure_count: 0, session_count: 1, share: 3 / 19 },
  ],
  tool_categories: [
    { category: "read", call_count: 10 },
    { category: "shell", call_count: 6 },
    { category: "mcp", call_count: 3 },
  ],
  tool_trend_weeks: [
    { week: "2026-W32", total_calls: 5, categories: { read: 5 } },
    { week: "2026-W33", total_calls: 14, categories: { read: 5, shell: 6, mcp: 3 } },
  ],
  top_skills: [
    { name: "tdd", call_count: 4, session_count: 2, sources: ["claude", "codex"] },
    { name: "code-review", call_count: 2, session_count: 1, sources: ["claude"] },
  ],
  context_health: [
    {
      source: "grok",
      application: "Grok CLI",
      session_count: 2,
      indexed_session_count: 2,
      overall_score: 91,
      available_dimensions: 4,
      total_dimensions: 4,
      cache_score: 88,
      cache_hit_rate: 0.88,
      lean_start_score: 92,
      lean_start_ratio: 0.08,
      lean_start_method: "injected_snapshot",
      pace_score: 86,
      median_growth_per_turn_ratio: 0.02,
      p90_peak_fill_ratio: 0.42,
      compaction_session_rate: 0,
      reliability_score: 98,
      tool_failure_rate: 0,
      mcp_share: 0.45,
      tags: ["cache_friendly", "mcp_heavy", "steady"],
    },
    {
      source: "claude",
      application: "Claude Code",
      session_count: 2,
      indexed_session_count: 0,
      overall_score: 82,
      available_dimensions: 2,
      total_dimensions: 4,
      cache_score: null,
      cache_hit_rate: null,
      lean_start_score: 76,
      lean_start_ratio: 0.14,
      lean_start_method: "first_turn_prompt_estimate",
      pace_score: 88,
      median_growth_per_turn_ratio: 0.03,
      p90_peak_fill_ratio: 0.52,
      compaction_session_rate: 0.1,
      reliability_score: null,
      tool_failure_rate: null,
      mcp_share: null,
      tags: ["heavy_start"],
    },
    {
      source: "aider",
      application: "Aider",
      session_count: 1,
      indexed_session_count: 0,
      overall_score: null,
      available_dimensions: 0,
      total_dimensions: 4,
      cache_score: null,
      cache_hit_rate: null,
      lean_start_score: null,
      lean_start_ratio: null,
      lean_start_method: null,
      pace_score: null,
      median_growth_per_turn_ratio: null,
      p90_peak_fill_ratio: null,
      compaction_session_rate: null,
      reliability_score: null,
      tool_failure_rate: null,
      mcp_share: null,
      tags: [],
    },
  ],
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

  it("renders coverage honesty, 3x6-bin histograms with mode peaks, tools/skills, and 4-dim context health", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_behavior_portrait") return Promise.resolve(RICH_PORTRAIT);
      return Promise.resolve(null);
    });

    render(
      <ApplicationAnalyticsPage
        analytics={null}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={FILTER}
        revision="r2"
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: "行为画像与健康" }));

    // 1. Index coverage banner & non-zero honesty notice
    expect(await screen.findByText("基于已索引 2 / 5 场会话")).toBeTruthy();
    expect(screen.getByText(/待补建 2 场.*无正文来源 1 场/)).toBeTruthy();
    expect(
      screen.getByText("未索引或无正文会话不计入消息数、自主度与工具排行，绝不按 0 次工具调用估算。"),
    ).toBeTruthy();

    // 2. Three 6-bin histograms with highlighted mode peaks
    expect(screen.getByRole("heading", { name: "会话形态直方图" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "消息数分布" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "5 分钟活跃时长分布" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "自主度（工具 / 人类提问）" })).toBeTruthy();
    const modeBars = document.querySelectorAll('[data-mode="true"]');
    expect(modeBars.length).toBe(3);

    // 3. Top Tools (categories + chart), Top Skills, and 16-week trend chart
    expect(screen.getByRole("heading", { name: "全来源 Top Tools" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Top Skills" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "近 16 周工具分类趋势" })).toBeTruthy();
    expect(screen.getByText("tdd")).toBeTruthy();
    expect(screen.getByText("code-review")).toBeTruthy();
    expect(screen.getAllByTestId("application-chart").length).toBe(2);

    // 4. Context Health 4-dim scores, re-normalization, Lean start method labels, and deterministic tags
    expect(screen.getByRole("heading", { name: "来源级上下文健康" })).toBeTruthy();
    expect(screen.getByText("注入快照实测")).toBeTruthy();
    expect(screen.getByText("首轮提示估算")).toBeTruthy();
    expect(screen.getByText("基于 2/4 个可用维度重归一化")).toBeTruthy();
    expect(screen.getByText("暂无可用评分维度")).toBeTruthy();
    expect(screen.getByText(/Cache-friendly/)).toBeTruthy();
    expect(screen.getByText(/MCP-heavy/)).toBeTruthy();
    expect(screen.getByText(/Heavy start/)).toBeTruthy();

    const aiderCard = document.querySelector('[data-source="aider"]');
    expect(aiderCard?.querySelector(".portrait-health-score")?.textContent).toBe("—");
  });
});
