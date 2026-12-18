import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import type { ReportChronotypeId, ReportDto, ReportRhythmDay } from "../types";
import { toPosterViewModel } from "./reportCopy";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import {
  chronotypeCopy,
  personaCopy,
  personaTraitCopy,
  toWrappedViewModel,
} from "./wrappedCopy";

function buildDenseDays(startIso: string, count: number, activeMap: Record<number, { tokens: number; source: string; level: number }>): ReportRhythmDay[] {
  const [y, m, d] = startIso.split("-").map(Number);
  const start = new Date(Date.UTC(y, m - 1, d));
  const out: ReportRhythmDay[] = [];
  for (let i = 0; i < count; i += 1) {
    const dt = new Date(start.getTime() + i * 86_400_000);
    const iso = dt.toISOString().slice(0, 10);
    const active = activeMap[i];
    out.push({
      date: iso,
      total_tokens: active?.tokens ?? 0,
      session_count: active ? 2 : 0,
      top_source: active?.source ?? null,
      level: active?.level ?? 0,
    });
  }
  return out;
}

function sampleWrappedReport(overrides: Partial<ReportDto> = {}): ReportDto {
  const yearDays = buildDenseDays("2026-01-01", 231, {
    10: { tokens: 2_000_000, source: "claude", level: 2 },
    11: { tokens: 4_000_000, source: "codex", level: 3 },
    12: { tokens: 6_500_000, source: "claude", level: 4 },
  });
  return {
    period_kind: "year",
    offset: 0,
    is_in_progress: true,
    start_date: "2026-01-01",
    end_date: "2026-08-19",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 12_500_000, session_count: 42, cost: 38.4 },
    days: yearDays.map((day) => ({ date: day.date, total_tokens: day.total_tokens })),
    sources: [
      { name: "claude", pct: 65 },
      { name: "codex", pct: 35 },
    ],
    models: ["claude-sonnet-5", "gpt-5"],
    insights: [
      { kind: "night_share", night_tokens: 3_500_000, total_tokens: 12_500_000, pct: 28 },
      { kind: "peak_hours", start_hour: 22, end_hour: 2 },
      { kind: "busiest_day", weekday: 4 },
      {
        kind: "top_session",
        by: "cost",
        source: "claude",
        session_id: "s-secret",
        project: "/Users/alice/secret-core-api",
        project_alias: "Project-01",
        cost: 12.8,
        total_tokens: 4_000_000,
      },
    ],
    cursor_account: {
      total_tokens: 900_000,
      event_count: 14,
      cost: 4.5,
      models: ["claude-4-sonnet"],
    },
    wrapped: {
      top_projects: [
        {
          name: "/Users/alice/secret-core-api",
          alias: "Project-01",
          total_tokens: 8_000_000,
          session_count: 25,
          share_pct: 64,
          cost: 24.0,
        },
        {
          name: "/Users/alice/billing-engine",
          alias: "Project-02",
          total_tokens: 4_500_000,
          session_count: 17,
          share_pct: 36,
          cost: 14.4,
        },
      ],
      rhythm: {
        days: yearDays,
        months: Array.from({ length: 12 }, (_, idx) => ({
          month: `2026-${String(idx + 1).padStart(2, "0")}`,
          total_tokens: idx === 0 ? 12_500_000 : 0,
          active_days: idx === 0 ? 3 : 0,
        })),
        active_days: 3,
        total_days: 231,
        longest_streak: { days: 3, start_date: "2026-01-11", end_date: "2026-01-13" },
        peak_day: yearDays[12],
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => {
            if (w === 1 && h === 23) return 7_000_000;
            if (w === 5 && h === 1) return 5_500_000;
            return 0;
          }),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) =>
          h === 23 ? 7_000_000 : h === 1 ? 5_500_000 : 0,
        ),
        peak_start_hour: 22,
        peak_end_hour: 2,
        peak_window_tokens: 12_500_000,
        peak_window_pct: 100,
        quiet_start_hour: 4,
        quiet_end_hour: 7,
        quiet_window_tokens: 0,
        weekday_total_tokens: 7_000_000,
        weekend_total_tokens: 5_500_000,
        weekday_days: 165,
        weekend_days: 66,
        weekday_daily_avg: 42_424,
        weekend_daily_avg: 83_333,
        weekday_balance: "weekend_heavier",
        chronotype: "night_owl",
      },
      late_night: {
        latest_time: "03:42",
        latest_hour: 3,
        latest_minute: 42,
        calendar_date: "2026-01-13",
        logical_date: "2026-01-12",
        late_night_days: 2,
        late_night_tokens: 3_000_000,
        late_night_pct: 24,
        kind: "deep_grind",
        source: "claude",
        project: "/Users/alice/secret-core-api",
        project_alias: "Project-01",
      },
      persona: {
        id: "night_architect",
        traits: [
          { kind: "night_owl_ratio", night_pct: 28 },
          { kind: "longest_streak", days: 3 },
          { kind: "chronotype", chronotype: "night_owl" },
        ],
        active_days: 3,
        total_days: 231,
        longest_streak_days: 3,
        chronotype: "night_owl",
        avg_tokens_per_session: 297_619,
        cache_hit_pct: 82,
        source_count: 2,
        project_count: 2,
        night_pct: 28,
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
    ...overrides,
  };
}

describe("toWrappedViewModel & privacyMask", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("returns null on empty periods or when no cards are enabled", () => {
    expect(
      toWrappedViewModel(
        sampleWrappedReport({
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
      ),
    ).toBeNull();
  });

  it("maps bilingual copy for all 6 consumption cards, rhythm heatmap, circadian clock, late night cutoff, and persona traits", () => {
    const dto = sampleWrappedReport();
    const zhVm = toWrappedViewModel(dto);
    expect(zhVm).not.toBeNull();
    expect(zhVm?.enabledCards).toEqual([
      "cover",
      "overview",
      "rhythm",
      "circadian",
      "late_night",
      "persona",
    ]);
    expect(zhVm?.inProgressLabel).toBe("截至 2026-08-19（进行中）");
    expect(zhVm?.cover.title).toBe("2026 年度 AI 编程回顾");
    expect(zhVm?.cover.sources.map((s) => s.slug)).toEqual(["claude", "codex"]);
    expect(zhVm?.overview.projects.map((p) => p.label)).toEqual([
      "secret-core-api",
      "billing-engine",
    ]);
    expect(zhVm?.overview.cursorAccount?.tokensLabel).toBe("900K");
    expect(zhVm?.overview.cursorAccount?.note).toContain("不并入");
    expect(zhVm?.overview.longKpis.map((item) => item.label)).toEqual([
      "会话数",
      "活跃天数",
      "最长连击",
      "单场均值",
    ]);

    // rhythm（年报：固定完整 53×7 热力图 + 12 个月柱状）
    expect(zhVm?.rhythm?.layout).toBe("year");
    expect(zhVm?.rhythm?.bars).toHaveLength(12);
    expect(zhVm?.rhythm?.heatmapColumns.length).toBe(53);
    expect(zhVm?.rhythm?.heatmapSources.map((s) => s.slug)).toEqual(["claude", "codex"]);
    expect(zhVm?.rhythm?.streakNote).toBe("2026-01-11 – 2026-01-13");

    // 即使年初 YTD 只有 3 天，年报热力图也固定展开为 53×7 且热力图单元格与图例同色
    const janYtdDays = buildDenseDays("2026-01-01", 3, {
      0: { tokens: 100, source: "custom_alpha", level: 2 },
      1: { tokens: 200, source: "custom_beta", level: 4 },
    });
    const janYtdVm = toWrappedViewModel(
      sampleWrappedReport({
        start_date: "2026-01-01",
        end_date: "2026-01-03",
        days: janYtdDays.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
        sources: [
          { name: "custom_beta", pct: 67 },
          { name: "custom_alpha", pct: 33 },
        ],
        wrapped: {
          ...dto.wrapped,
          rhythm: {
            ...dto.wrapped.rhythm!,
            days: janYtdDays,
            active_days: 2,
            total_days: 3,
          },
        },
      }),
    );
    expect(janYtdVm?.rhythm?.heatmapColumns.length).toBe(53);
    const legendAlpha = janYtdVm?.rhythm?.heatmapSources.find((s) => s.slug === "custom_alpha");
    const cellAlpha = janYtdVm?.rhythm?.heatmapColumns
      .flat()
      .find((c) => c.topSourceSlug === "custom_alpha");
    expect(legendAlpha?.color).toBe(cellAlpha?.topSourceColor);

    // 超过 5 个 >=3% 来源时不截断热力图图例，<3% 来源从热力图图例隐藏但保留在来源占比中
    const manySourcesVm = toWrappedViewModel(
      sampleWrappedReport({
        start_date: "2026-01-01",
        end_date: "2026-01-07",
        sources: [
          { name: "codex", pct: 38 },
          { name: "grok", pct: 25 },
          { name: "agy", pct: 15 },
          { name: "omp", pct: 10 },
          { name: "factory", pct: 6 },
          { name: "claude", pct: 4 },
          { name: "opencode", pct: 2 },
          { name: "dsh", pct: 0 },
        ],
        wrapped: {
          ...dto.wrapped,
          rhythm: {
            ...dto.wrapped.rhythm!,
            days: [
              { date: "2026-01-01", total_tokens: 400, session_count: 1, top_source: "codex", level: 4 },
              { date: "2026-01-02", total_tokens: 250, session_count: 1, top_source: "grok", level: 3 },
              { date: "2026-01-03", total_tokens: 150, session_count: 1, top_source: "agy", level: 3 },
              { date: "2026-01-04", total_tokens: 100, session_count: 1, top_source: "omp", level: 2 },
              { date: "2026-01-05", total_tokens: 60, session_count: 1, top_source: "factory", level: 2 },
              {
                date: "2026-01-06",
                total_tokens: 40,
                session_count: 1,
                top_source: "claude",
                sources: [
                  { source: "claude", total_tokens: 35 },
                  { source: "opencode", total_tokens: 4 },
                  { source: "dsh", total_tokens: 1 },
                ],
                level: 1,
              },
            ],
            active_days: 6,
            total_days: 7,
          },
        },
      }),
    );
    expect(manySourcesVm?.rhythm?.heatmapSources.map((s) => s.slug)).toEqual([
      "codex",
      "grok",
      "agy",
      "omp",
      "factory",
      "claude",
    ]);
    expect(manySourcesVm?.overview.sources.find((s) => s.slug === "opencode")?.pctLabel).toBe("2%");
    expect(manySourcesVm?.overview.sources.find((s) => s.slug === "dsh")?.pctLabel).toBe("<1%");

    // circadian
    expect(zhVm?.circadian?.chronotypeTitle).toBe("夜猫子");
    expect(zhVm?.circadian?.hourly).toHaveLength(24);
    expect(zhVm?.circadian?.peakWindowLabel).toBe("22:00 – 02:00");
    expect(zhVm?.circadian?.quietWindowLabel).toBe("04:00 – 07:00");

    // late_night（05:00 归属前一夜显式口径）
    expect(zhVm?.lateNight?.latestTime).toBe("03:42");
    expect(zhVm?.lateNight?.kindBadge).toBe("深夜连轴转");
    expect(zhVm?.lateNight?.cutoffAnnotation).toContain("05:00");
    expect(zhVm?.lateNight?.cutoffAnnotation).toContain("2026-01-12");
    expect(zhVm?.lateNight?.projectLabel).toBe("secret-core-api");

    // persona（融合活跃天数、最长连击、迷你节奏条、作息特质）
    expect(zhVm?.persona.title).toBe("深夜架构师");
    expect(zhVm?.persona.chronotypeTitle).toBe("夜猫子");
    expect(zhVm?.persona.kpis.some((k) => k.label === "最长连击" && k.value === "3 天")).toBe(true);
    expect(zhVm?.persona.kpis.some((k) => k.label === "活跃天数" && k.value === "3/231")).toBe(true);
    expect(zhVm?.persona.traits).toHaveLength(3);
    expect(zhVm?.persona.footerTag).toContain("secret-core-api");

    setActiveLocale("en");
    const enVm = toWrappedViewModel(dto);
    expect(enVm?.inProgressLabel).toBe("Through 2026-08-19 (In progress)");
    expect(enVm?.cover.title).toBe("2026 Year in AI Coding");
    expect(enVm?.circadian?.chronotypeTitle).toBe("Night Owl");
    expect(enVm?.lateNight?.kindBadge).toBe("Deep Grind");
    expect(enVm?.lateNight?.cutoffAnnotation).toContain("05:00");
    expect(enVm?.persona.title).toBe("Night Architect");
    expect(enVm?.persona.chronotypeTitle).toBe("Night Owl");
    expect(enVm?.persona.traits[0]).toContain("28%");
  });

  it("adapts rhythm layout across week, month, year, and custom ranges (bars / calendar / heatmap) and hides late_night when disabled", () => {
    const base = sampleWrappedReport();

    // 1. 周报：7 天柱状 + 每日主力来源；关闭 late_night 时不占页
    const weekDense = buildDenseDays("2026-08-10", 7, {
      0: { tokens: 100, source: "claude", level: 2 },
      2: { tokens: 300, source: "codex", level: 4 },
    });
    const weekDto = sampleWrappedReport({
      period_kind: "week",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      days: weekDense.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
      wrapped: {
        ...base.wrapped,
        rhythm: {
          days: weekDense,
          months: [{ month: "2026-08", total_tokens: 400, active_days: 2 }],
          active_days: 2,
          total_days: 7,
          longest_streak: { days: 1, start_date: "2026-08-12", end_date: "2026-08-12" },
          peak_day: weekDense[2],
        },
        late_night: null,
        cards_manifest: [
          { id: "cover", enabled: true },
          { id: "overview", enabled: true },
          { id: "rhythm", enabled: true },
          { id: "circadian", enabled: true },
          { id: "late_night", enabled: false },
          { id: "persona", enabled: true },
        ],
      },
    });
    const weekVm = toWrappedViewModel(weekDto);
    expect(weekVm?.enabledCards).toEqual(["cover", "overview", "rhythm", "circadian", "persona"]);
    expect(weekVm?.lateNight).toBeNull();
    expect(weekVm?.rhythm?.layout).toBe("week");
    expect(weekVm?.rhythm?.bars).toHaveLength(7);
    expect(weekVm?.rhythm?.bars[0]?.topSourceSlug).toBe("claude");
    expect(weekVm?.rhythm?.bars[2]?.topSourceSlug).toBe("codex");

    // 2. 月报：当月日历矩阵 + 按天柱状
    const monthDense = buildDenseDays("2026-08-01", 31, {
      4: { tokens: 500, source: "claude", level: 4 },
    });
    const monthVm = toWrappedViewModel(
      sampleWrappedReport({
        period_kind: "month",
        start_date: "2026-08-01",
        end_date: "2026-08-31",
        days: monthDense.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
        wrapped: {
          ...base.wrapped,
          rhythm: {
            days: monthDense,
            months: [{ month: "2026-08", total_tokens: 500, active_days: 1 }],
            active_days: 1,
            total_days: 31,
            longest_streak: { days: 1, start_date: "2026-08-05", end_date: "2026-08-05" },
            peak_day: monthDense[4],
          },
        },
      }),
    );
    expect(monthVm?.rhythm?.layout).toBe("month");
    expect(monthVm?.rhythm?.calendarWeeks.length).toBeGreaterThanOrEqual(5);
    expect(monthVm?.rhythm?.bars).toHaveLength(31);

    // 3. 自定义区间：10 天 -> custom_bars；30 天 -> custom_calendar；90 天 -> custom_heatmap
    const custom10 = buildDenseDays("2026-08-01", 10, { 1: { tokens: 200, source: "claude", level: 4 } });
    const custom30 = buildDenseDays("2026-07-15", 30, { 2: { tokens: 200, source: "claude", level: 4 } });
    const custom90 = buildDenseDays("2026-05-01", 90, { 5: { tokens: 200, source: "codex", level: 4 } });
    for (const [days, expectedLayout] of [
      [custom10, "custom_bars"],
      [custom30, "custom_calendar"],
      [custom90, "custom_heatmap"],
    ] as const) {
      const vm = toWrappedViewModel(
        sampleWrappedReport({
          period_kind: "custom",
          start_date: days[0].date,
          end_date: days[days.length - 1].date,
          days: days.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
          wrapped: {
            ...base.wrapped,
            rhythm: {
              days,
              months: [
                { month: "2026-05", total_tokens: 200, active_days: 1 },
                { month: "2026-06", total_tokens: 0, active_days: 0 },
                { month: "2026-07", total_tokens: 0, active_days: 0 },
              ],
              active_days: 1,
              total_days: days.length,
              longest_streak: { days: 1, start_date: days[0].date, end_date: days[0].date },
              peak_day: days[0],
            },
          },
        }),
      );
      expect(vm?.rhythm?.layout).toBe(expectedLayout);
    }
  });

  it("eliminates every real project name from all Story Deck 6 cards (including late_night) and Classic 8 posters when privacyMask is enabled", () => {
    const dto = sampleWrappedReport();
    const maskedWrapped = toWrappedViewModel(dto, { privacyMask: true });
    const maskedClassic = toPosterViewModel(dto, { privacyMask: true });

    expect(maskedWrapped).not.toBeNull();
    expect(maskedClassic).not.toBeNull();

    const wrappedJson = JSON.stringify(maskedWrapped);
    const classicJson = JSON.stringify(maskedClassic);

    for (const leaked of ["secret-core-api", "billing-engine", "alice"]) {
      expect(wrappedJson).not.toContain(leaked);
      expect(classicJson).not.toContain(leaked);
    }

    expect(maskedWrapped?.overview.projects.map((p) => p.label)).toEqual([
      "Project-01",
      "Project-02",
    ]);
    expect(maskedWrapped?.lateNight?.projectLabel).toBe("Project-01");
    expect(maskedWrapped?.persona.footerTag).toBe("头号项目 · Project-01");

    const topSessionStat = maskedClassic?.stats.find((s) => s.kind === "top_session");
    expect(topSessionStat?.project).toBe("Project-01");
    expect(topSessionStat?.value).toBe("$12.80 · Project-01");
  });

  it("never falls back to real project name when project_alias is missing under privacyMask (classic & late_night)", () => {
    const base = sampleWrappedReport();
    const dto = sampleWrappedReport({
      insights: [
        {
          kind: "top_session",
          by: "cost",
          source: "claude",
          session_id: "s1",
          project: "/Users/alice/top-secret",
          project_alias: null,
          cost: 5.0,
          total_tokens: 1000,
        },
      ],
      wrapped: {
        ...base.wrapped,
        late_night: {
          ...base.wrapped.late_night!,
          kind: "early_inspiration",
          project: "/Users/alice/midnight-secret",
          project_alias: null,
        },
      },
    });
    const maskedClassic = toPosterViewModel(dto, { privacyMask: true });
    const maskedWrapped = toWrappedViewModel(dto, { privacyMask: true });
    expect(JSON.stringify(maskedClassic)).not.toContain("top-secret");
    expect(JSON.stringify(maskedWrapped)).not.toContain("midnight-secret");
    const topSession = maskedClassic?.stats.find((stat) => stat.kind === "top_session");
    expect(topSession?.project).toBeNull();
    expect(topSession?.value).toBe("$5.00");
    expect(maskedWrapped?.lateNight?.projectLabel).toBeNull();
    expect(maskedWrapped?.lateNight?.kindBadge).toBe("凌晨早醒灵感");
  });

  it("maps every persona ID, chronotype ID, and trait variant in both Chinese and English", () => {
    const ids = [
      "night_architect",
      "polyglot_orchestrator",
      "deep_diver",
      "cache_alchemist",
      "sprint_builder",
      "focused_craftsman",
    ] as const;
    const chronotypes: readonly ReportChronotypeId[] = [
      "early_bird",
      "daylight_builder",
      "night_owl",
      "always_on",
    ];
    const traits = [
      { kind: "active_cadence", active_days: 6, total_days: 7 },
      { kind: "longest_streak", days: 5 },
      { kind: "chronotype", chronotype: "early_bird" as const },
      { kind: "night_owl_ratio", night_pct: 32 },
      { kind: "peak_focus_window", start_hour: 14, end_hour: 18 },
      { kind: "source_diversity", source_count: 3, top_source: "claude", top_source_pct: 55 },
      { kind: "single_source_loyalty", source: "codex", pct: 100 },
      { kind: "cache_efficiency", cache_hit_pct: 88 },
      { kind: "session_depth", avg_tokens: 600_000, session_count: 10 },
      { kind: "project_focus", project_count: 3, top_project_pct: 70 },
    ] as const;

    for (const locale of ["zh-CN", "en"] as const) {
      setActiveLocale(locale);
      for (const id of ids) {
        const copy = personaCopy(id);
        expect(copy.title.length).toBeGreaterThan(0);
        expect(copy.description.length).toBeGreaterThan(0);
      }
      for (const chronotype of chronotypes) {
        const copy = chronotypeCopy(chronotype);
        expect(copy.title.length).toBeGreaterThan(0);
        expect(copy.description.length).toBeGreaterThan(0);
      }
      for (const trait of traits) {
        expect(personaTraitCopy(trait).length).toBeGreaterThan(0);
      }
    }

    expect(weekDays({ "2026-08-10": 10 })).toHaveLength(7);
  });
});
