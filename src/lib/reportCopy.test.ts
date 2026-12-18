import { describe, expect, it } from "vitest";
import type { OverviewDto, ReportDto, ReportInsight } from "../types";
import {
  hourLabel,
  inProgressAnnotation,
  insightCopy,
  periodRangeLabel,
  periodStatusCopy,
  toPosterViewModel,
  totalsComment,
  weekdayLabel,
} from "./reportCopy";

const emptyTotals: OverviewDto = {
  total_tokens: 0,
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_creation_tokens: 0,
  reasoning_tokens: 0,
  session_count: 0,
  cost: null,
  cache_savings_usd: null,
  unpriced: false,
  cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
  cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 0 },
  speed_premium_usd: 0,
  speed_tier_unmet: false,
};

function dto(partial: Partial<ReportDto> & Pick<ReportDto, "has_data" | "totals">): ReportDto {
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    days: [],
    sources: [],
    models: [],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [],
      rhythm: null,
      circadian: null,
      late_night: null,
      persona: null,
      cards_manifest: [],
    },
    ...partial,
  };
}

describe("periodStatusCopy", () => {
  it("labels loading and failure by period kind", () => {
    expect(periodStatusCopy("week").loading).toBe("正在生成周报…");
    expect(periodStatusCopy("month").failed).toBe("月报加载失败");
    expect(periodStatusCopy("year")).toMatchObject({
      loading: "正在生成年报…",
      failed: "年报加载失败",
    });
    expect(periodStatusCopy("custom")).toMatchObject({
      loading: "正在生成区间报告…",
      failed: "区间报告加载失败",
      emptyHint: "不会生成空海报。可以改起止日期。",
    });
    expect(periodStatusCopy("custom").help).toContain("366");
  });
});

describe("periodRangeLabel", () => {
  it("omits the end year when the range stays in one year", () => {
    expect(periodRangeLabel("2026-08-10", "2026-08-16")).toBe("2026年8月10日 – 8月16日");
  });

  it("keeps both years when the range crosses New Year", () => {
    expect(periodRangeLabel("2025-12-29", "2026-01-04")).toBe("2025年12月29日 – 2026年1月4日");
  });

  it("appends in-progress annotation with end date when the period is in progress", () => {
    expect(inProgressAnnotation("2026-08-19")).toBe("截至 2026-08-19（进行中）");
    expect(periodRangeLabel("2026-01-01", "2026-08-19", true)).toBe(
      "2026年1月1日 – 8月19日 · 截至 2026-08-19（进行中）",
    );
  });
});

describe("totalsComment", () => {
  it("uses compact tokens in a second-person sentence", () => {
    expect(totalsComment(12_400_000)).toBe("你这周烧掉了 12.4M token。");
  });

  it("names the span for month, year, and custom periods", () => {
    expect(totalsComment(2_000_000, "month")).toBe("你这月烧掉了 2M token。");
    expect(totalsComment(50_000_000, "year")).toBe("你这一年烧掉了 50M token。");
    expect(totalsComment(80, "custom")).toBe("你这段时间烧掉了 80 token。");
  });
});

describe("insightCopy", () => {
  it("uses token zeros rather than rounded percent for night share extremes", () => {
    const none: ReportInsight = { kind: "night_share", night_tokens: 0, total_tokens: 100, pct: 0 };
    const all: ReportInsight = {
      kind: "night_share",
      night_tokens: 100,
      total_tokens: 100,
      pct: 100,
    };
    const mid: ReportInsight = {
      kind: "night_share",
      night_tokens: 43,
      total_tokens: 100,
      pct: 43,
    };
    expect(insightCopy(none).comment).toBe("这个周期没有在凌晨烧过 token。");
    expect(insightCopy(all).comment).toBe("这个周期的 token 全是凌晨烧掉的。");
    expect(insightCopy(mid)).toEqual({
      headline: "43%",
      comment: "你 43% 的 token 是在凌晨烧的。",
    });
  });

  it("formats peak hours as a closed-open clock range, including midnight wrap", () => {
    expect(insightCopy({ kind: "peak_hours", start_hour: 22, end_hour: 2 })).toEqual({
      headline: "22:00 – 02:00",
      comment: "最活跃的时段是 22:00 到 02:00。",
    });
    expect(hourLabel(0)).toBe("00:00");
  });

  it("maps weekday 0-6 to 周一 through 周日", () => {
    expect(weekdayLabel(0)).toBe("周一");
    expect(weekdayLabel(6)).toBe("周日");
    expect(insightCopy({ kind: "busiest_day", weekday: 2 })).toEqual({
      headline: "最忙的一天",
      comment: "周三",
    });
  });

  it("labels the top session by cost or tokens and omits empty project names", () => {
    const priced = insightCopy({
      kind: "top_session",
      by: "cost",
      source: "claude",
      session_id: "s1",
      project: "/proj/a",
      cost: 4.2,
      total_tokens: 20,
    });
    expect(priced).toEqual({
      headline: "最贵的一次",
      comment: "$4.20 · a",
    });
    const homePath = insightCopy({
      kind: "top_session",
      by: "cost",
      source: "claude",
      session_id: "s1",
      project: "/Users/zhangyanhua/Al/TradingAgents-CN",
      cost: 953.64,
      total_tokens: 20,
    });
    expect(homePath).toEqual({
      headline: "最贵的一次",
      comment: "$953.64 · TradingAgents-CN",
    });
    const tokens = insightCopy({
      kind: "top_session",
      by: "tokens",
      source: "codex",
      session_id: "s2",
      project: "  ",
      cost: null,
      total_tokens: 12_000,
    });
    expect(tokens).toEqual({
      headline: "消耗最多的一次",
      comment: "12K token",
    });
  });

  it("formats a zero-cost top session as tokens without placeholders", () => {
    const copy = insightCopy({
      kind: "top_session",
      by: "tokens",
      source: "codex",
      session_id: "s0",
      project: null,
      cost: 0,
      total_tokens: 80,
    });
    expect(copy).toEqual({
      headline: "消耗最多的一次",
      comment: "80 token",
    });
    expect(`${copy.headline}${copy.comment}`).not.toMatch(/暂无数据|——|未命名会话|\$0/);
  });

  it("never emits placeholder copy", () => {
    const copies = [
      insightCopy({ kind: "night_share", night_tokens: 0, total_tokens: 0, pct: 0 }),
      insightCopy({
        kind: "top_session",
        by: "cost",
        source: "claude",
        session_id: "s",
        project: null,
        cost: null,
        total_tokens: 0,
      }),
    ];
    for (const copy of copies) {
      expect(`${copy.headline}${copy.comment}`).not.toMatch(/暂无数据|——|未命名会话/);
    }
  });
});

describe("toPosterViewModel", () => {
  it("returns null when the period has no usage records", () => {
    expect(toPosterViewModel(dto({ has_data: false, totals: emptyTotals }))).toBeNull();
  });

  it("maps totals to the poster and omits the cost row when unpriced", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 12_400_000, session_count: 3, cost: null },
      }),
    );
    expect(poster).toMatchObject({
      kicker: "码表 · 周报",
      rangeLabel: "2026年8月10日 – 8月16日",
      totalTokensLabel: "12.4M",
      totalUnit: "本周 token",
      totalCostLabel: null,
      comments: ["你这周烧掉了 12.4M token。"],
      days: [],
      sources: [],
      stats: [],
    });
  });

  it("formats native cost with formatUsdAmount", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 100, session_count: 1, cost: 18.6 },
      }),
    );
    expect(poster?.totalCostLabel).toBe("$18.60");
  });

  it("maps a custom period to 区间 copy and day-of-month bar labels", () => {
    const poster = toPosterViewModel(
      dto({
        period_kind: "custom",
        start_date: "2026-08-01",
        end_date: "2026-08-13",
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 2 },
        days: [
          { date: "2026-08-01", total_tokens: 10 },
          { date: "2026-08-13", total_tokens: 70 },
        ],
      }),
    );
    expect(poster).toMatchObject({
      kicker: "码表 · 区间",
      totalUnit: "区间 token",
      comments: ["你这段时间烧掉了 80 token。"],
      days: [
        { label: "1", tokens: 10 },
        { label: "13", tokens: 70 },
      ],
    });
  });

  it("maps a month period to 月报 copy and day-of-month bar labels", () => {
    const poster = toPosterViewModel(
      dto({
        period_kind: "month",
        start_date: "2026-07-01",
        end_date: "2026-07-31",
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 2_000_000, session_count: 4, cost: 3 },
        days: [
          { date: "2026-07-01", total_tokens: 10 },
          { date: "2026-07-02", total_tokens: 0 },
        ],
      }),
    );
    expect(poster).toMatchObject({
      kicker: "码表 · 月报",
      totalUnit: "本月 token",
      comments: ["你这月烧掉了 2M token。"],
      days: [
        { label: "1", tokens: 10 },
        { label: "2", tokens: 0 },
      ],
    });
  });

  it("maps seven daily bars with short weekday labels and keeps zero-token days", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        days: [
          { date: "2026-08-10", total_tokens: 10 },
          { date: "2026-08-11", total_tokens: 0 },
          { date: "2026-08-12", total_tokens: 50 },
          { date: "2026-08-13", total_tokens: 0 },
          { date: "2026-08-14", total_tokens: 20 },
          { date: "2026-08-15", total_tokens: 0 },
          { date: "2026-08-16", total_tokens: 0 },
        ],
      }),
    );
    expect(poster?.days).toEqual([
      { label: "一", tokens: 10 },
      { label: "二", tokens: 0 },
      { label: "三", tokens: 50 },
      { label: "四", tokens: 0 },
      { label: "五", tokens: 20 },
      { label: "六", tokens: 0 },
      { label: "日", tokens: 0 },
    ]);
  });

  it("puts busiest day into the stats row as a weekday name", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        insights: [{ kind: "busiest_day", weekday: 2 }],
      }),
    );
    expect(poster?.stats).toEqual([
      { kind: "busiest_day", label: "最忙的一天", value: "周三" },
    ]);
  });

  it("maps a single source as one 100% share slice with the source label", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        sources: [{ name: "claude", pct: 100 }],
      }),
    );
    expect(poster?.sources).toEqual([{ label: "Claude Code", pct: 100, color: "#8b6cff" }]);
  });

  it("maps multiple sources using DTO integer percents without recomputing", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 100, session_count: 3 },
        sources: [
          { name: "claude", pct: 50 },
          { name: "codex", pct: 30 },
          { name: "grok", pct: 20 },
        ],
      }),
    );
    expect(poster?.sources).toEqual([
      { label: "Claude Code", pct: 50, color: "#8b6cff" },
      { label: "Codex", pct: 30, color: "#3b82f6" },
      { label: "Grok CLI", pct: 20, color: "#22d3ee" },
    ]);
  });

  it("keeps active sub-1% sources in poster slices when integer pct rounds to 0", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 1000, session_count: 2 },
        sources: [
          { name: "agy", pct: 100 },
          { name: "claude", pct: 0 },
        ],
      }),
    );
    expect(poster?.sources).toEqual([
      { label: "Antigravity", pct: 100, color: "#8b6cff" },
      { label: "Claude Code", pct: 0, color: "#3b82f6" },
    ]);
  });

  it("labels a single model as 模型 without Top 1", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        models: ["claude-sonnet-5"],
      }),
    );
    expect(poster?.stats).toEqual([
      {
        kind: "models",
        label: "模型",
        value: "claude-sonnet-5",
        items: ["claude-sonnet-5"],
      },
    ]);
  });

  it("drops unlabeled models from the rank and does not print 未标注", () => {
    const mixed = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 3 },
        models: ["（未标注）", "opus", ""],
      }),
    );
    expect(mixed?.stats).toEqual([
      { kind: "models", label: "模型", value: "opus", items: ["opus"] },
    ]);
    const none = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        models: ["（未标注）", ""],
      }),
    );
    expect(none?.stats.some((stat) => stat.kind === "models")).toBe(false);
    expect(JSON.stringify(none?.stats)).not.toContain("未标注");
  });

  it("joins two models as 模型 Top 2 and three as 模型 Top 3", () => {
    const two = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 2 },
        models: ["opus", "gpt-5"],
      }),
    );
    expect(two?.stats).toEqual([
      { kind: "models", label: "模型 Top 2", value: "opus · gpt-5", items: ["opus", "gpt-5"] },
    ]);
    const three = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 3 },
        models: ["opus", "gpt-5", "grok-4"],
      }),
    );
    expect(three?.stats).toEqual([
      {
        kind: "models",
        label: "模型 Top 3",
        value: "opus · gpt-5 · grok-4",
        items: ["opus", "gpt-5", "grok-4"],
      },
    ]);
  });

  it("puts the model rank after busiest day in the stats row", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        models: ["opus"],
        insights: [{ kind: "busiest_day", weekday: 2 }],
      }),
    );
    expect(poster?.stats).toEqual([
      { kind: "busiest_day", label: "最忙的一天", value: "周三" },
      { kind: "models", label: "模型", value: "opus", items: ["opus"] },
    ]);
  });

  it("puts the top session into the stats row after models", () => {
    const priced = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1, cost: 4.2 },
        models: ["opus"],
        insights: [
          { kind: "busiest_day", weekday: 2 },
          {
            kind: "top_session",
            by: "cost",
            source: "claude",
            session_id: "s1",
            project: "/proj/a",
            cost: 4.2,
            total_tokens: 20,
          },
        ],
      }),
    );
    expect(priced?.stats).toEqual([
      { kind: "busiest_day", label: "最忙的一天", value: "周三" },
      { kind: "models", label: "模型", value: "opus", items: ["opus"] },
      {
        kind: "top_session",
        label: "最贵的一次",
        value: "$4.20 · a",
        amount: "$4.20",
        project: "a",
      },
    ]);

    const tokens = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        insights: [
          {
            kind: "top_session",
            by: "tokens",
            source: "codex",
            session_id: "s0",
            project: null,
            cost: 0,
            total_tokens: 80,
          },
        ],
      }),
    );
    expect(tokens?.stats).toEqual([
      {
        kind: "top_session",
        label: "消耗最多的一次",
        value: "80 token",
        amount: "80",
        project: null,
      },
    ]);
  });

  it("keeps model and top-session kinds when busiest_day is missing", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 12_400_000, session_count: 1 },
        models: ["opus", "gpt-5"],
        insights: [
          {
            kind: "top_session",
            by: "tokens",
            source: "codex",
            session_id: "s0",
            project: "/proj/a",
            cost: null,
            total_tokens: 12_400_000,
          },
        ],
      }),
    );
    expect(poster?.stats).toEqual([
      { kind: "models", label: "模型 Top 2", value: "opus · gpt-5", items: ["opus", "gpt-5"] },
      {
        kind: "top_session",
        label: "消耗最多的一次",
        value: "12.4M token · a",
        amount: "12.4M",
        project: "a",
      },
    ]);
  });

  it("omits the models slot when every model is unlabeled and keeps other kinds", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        models: ["（未标注）", ""],
        insights: [
          { kind: "busiest_day", weekday: 2 },
          {
            kind: "top_session",
            by: "tokens",
            source: "codex",
            session_id: "s0",
            project: null,
            cost: 0,
            total_tokens: 80,
          },
        ],
      }),
    );
    expect(poster?.stats).toEqual([
      { kind: "busiest_day", label: "最忙的一天", value: "周三" },
      {
        kind: "top_session",
        label: "消耗最多的一次",
        value: "80 token",
        amount: "80",
        project: null,
      },
    ]);
  });

  it("appends night-share and peak-hours comments, including 0% and 100%", () => {
    const none = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 100, session_count: 1 },
        insights: [
          { kind: "night_share", night_tokens: 0, total_tokens: 100, pct: 0 },
          { kind: "peak_hours", start_hour: 9, end_hour: 13 },
        ],
      }),
    );
    expect(none?.comments).toEqual([
      "你这周烧掉了 100 token。",
      "这个周期没有在凌晨烧过 token。",
      "最活跃的时段是 09:00 到 13:00。",
    ]);

    const all = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 40, session_count: 1 },
        insights: [
          { kind: "night_share", night_tokens: 40, total_tokens: 40, pct: 100 },
          { kind: "peak_hours", start_hour: 22, end_hour: 2 },
        ],
      }),
    );
    expect(all?.comments).toEqual([
      "你这周烧掉了 40 token。",
      "这个周期的 token 全是凌晨烧掉的。",
      "最活跃的时段是 22:00 到 02:00。",
    ]);
  });

  it("maps Cursor account usage to a separate poster slot without touching comments", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        cursor_account: {
          total_tokens: 1_200_000,
          event_count: 4,
          cost: 3.2,
          models: ["gpt-5", "（未标注）"],
        },
      }),
    );
    expect(poster?.comments).toEqual(["你这周烧掉了 80 token。"]);
    expect(poster?.cursorAccount).toEqual({
      tokensLabel: "1.2M",
      costLabel: "$3.20",
      modelsLabel: "gpt-5",
      note: "云端账号，不并入上方本机总量",
      line: "Cursor 账号另有 1.2M token（$3.20），云端口径，未并入上方。",
    });
  });

  it("maps a year period to 12 monthly bars, 年报 copy, and in-progress range label", () => {
    const poster = toPosterViewModel(
      dto({
        period_kind: "year",
        is_in_progress: true,
        start_date: "2026-01-01",
        end_date: "2026-08-19",
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 150, session_count: 3 },
        days: [
          { date: "2026-01-05", total_tokens: 40 },
          { date: "2026-01-20", total_tokens: 10 },
          { date: "2026-08-19", total_tokens: 100 },
        ],
      }),
    );
    expect(poster).toMatchObject({
      kicker: "码表 · 年报",
      rangeLabel: "2026年1月1日 – 8月19日 · 截至 2026-08-19（进行中）",
      totalUnit: "本年 token",
      barsTitle: "按月节奏",
      comments: ["你这一年烧掉了 150 token。"],
    });
    expect(poster?.days).toEqual([
      { label: "1月", tokens: 50 },
      { label: "2月", tokens: 0 },
      { label: "3月", tokens: 0 },
      { label: "4月", tokens: 0 },
      { label: "5月", tokens: 0 },
      { label: "6月", tokens: 0 },
      { label: "7月", tokens: 0 },
      { label: "8月", tokens: 100 },
      { label: "9月", tokens: 0 },
      { label: "10月", tokens: 0 },
      { label: "11月", tokens: 0 },
      { label: "12月", tokens: 0 },
    ]);
  });

  it("aggregates long custom ranges (>62 days, up to 366 days) into monthly bars", () => {
    const longDays = [];
    const cursor = new Date(2025, 7, 19);
    const end = new Date(2026, 7, 19);
    while (cursor <= end) {
      const y = cursor.getFullYear();
      const m = String(cursor.getMonth() + 1).padStart(2, "0");
      const d = String(cursor.getDate()).padStart(2, "0");
      const date = `${y}-${m}-${d}`;
      longDays.push({
        date,
        total_tokens: date === "2025-08-19" ? 20 : date === "2026-01-01" ? 50 : date === "2026-08-19" ? 30 : 0,
      });
      cursor.setDate(cursor.getDate() + 1);
    }
    expect(longDays).toHaveLength(366);
    const poster = toPosterViewModel(
      dto({
        period_kind: "custom",
        is_in_progress: true,
        start_date: "2025-08-19",
        end_date: "2026-08-19",
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 100, session_count: 3 },
        days: longDays,
      }),
    );
    expect(poster?.barsTitle).toBe("按月节奏");
    expect(poster?.days).toHaveLength(13);
    expect(poster?.days[0]).toEqual({ label: "25/8", tokens: 20 });
    expect(poster?.days[5]).toEqual({ label: "26/1", tokens: 50 });
    expect(poster?.days[12]).toEqual({ label: "8月", tokens: 30 });
  });

  it("omits the Cursor slot when the period has no account tokens", () => {
    const poster = toPosterViewModel(
      dto({
        has_data: true,
        totals: { ...emptyTotals, total_tokens: 80, session_count: 1 },
        cursor_account: {
          total_tokens: 0,
          event_count: 0,
          cost: null,
          models: [],
        },
      }),
    );
    expect(poster?.cursorAccount).toBeNull();
  });
});
