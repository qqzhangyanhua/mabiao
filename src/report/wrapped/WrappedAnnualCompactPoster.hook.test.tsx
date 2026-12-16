import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../../i18n/runtime";
import { emptyReportTotals } from "../../lib/reportExtremeFixtures";
import { buildAnnualCompactViewModel } from "../../lib/wrappedAnnualCompact";
import { toWrappedViewModel } from "../../lib/wrappedCopy";
import type { ReportDto, ReportRhythmDay, ReportSemanticDto } from "../../types";
import { WRAPPED_SKINS } from "./skinRegistry";
import { renderWrappedAnnualCompactSvg } from "./svg";
import { WrappedAnnualCompactPoster } from "./WrappedAnnualCompactPoster";

function buildYearDays(): ReportRhythmDay[] {
  const start = new Date("2026-01-01T00:00:00");
  return Array.from({ length: 120 }, (_, idx) => {
    const d = new Date(start);
    d.setDate(start.getDate() + idx);
    const yyyy = d.getFullYear();
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const dd = String(d.getDate()).padStart(2, "0");
    const active = idx % 2 === 0;
    return {
      date: `${yyyy}-${mm}-${dd}`,
      total_tokens: active ? 450_000 : 0,
      session_count: active ? 3 : 0,
      top_source: active ? "claude" : null,
      level: active ? ((idx % 4) + 1) : 0,
    };
  });
}

function makeYearDto(overrides: Partial<ReportDto> = {}): ReportDto {
  const rhythmDays = buildYearDays();
  return {
    period_kind: "year",
    offset: 0,
    is_in_progress: true,
    start_date: "2026-01-01",
    end_date: "2026-11-14",
    has_data: true,
    totals: {
      ...emptyReportTotals,
      total_tokens: 32_340_000_000,
      session_count: 348,
      cost: 128.5,
    },
    days: rhythmDays.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
    sources: [
      { name: "claude", pct: 68 },
      { name: "codex", pct: 32 },
    ],
    models: ["claude-3-7-sonnet", "gpt-5-codex"],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [
        {
          name: "/Users/dev/secret-repo",
          alias: "Project-01",
          total_tokens: 20_000_000_000,
          session_count: 200,
          share_pct: 62,
          cost: 80,
        },
      ],
      rhythm: {
        days: rhythmDays,
        months: [{ month: "2026-11", total_tokens: 32_340_000_000, active_days: 284 }],
        active_days: 284,
        total_days: 318,
        longest_streak: { days: 42, start_date: "2026-09-01", end_date: "2026-10-12" },
        peak_day: rhythmDays[0] ?? null,
      },
      annual_review: {
        quarters: [{ quarter: 1, total_tokens: 8_000_000_000, active_days: 70 }],
        comparison: null,
        leaders: [
          {
            model: { baseline: "claude-3-7-sonnet", privacy: "Model-01" },
            active_days: 210,
            total_tokens: 22_000_000_000,
            share_pct: 68,
            most_days: true,
            most_tokens: true,
          },
        ],
        marathon: {
          date: "2026-11-14",
          source: "claude",
          turn_count: 22,
          total_tokens: 1_500_000,
          duration_minutes: 95,
          project: { baseline: "/Users/dev/secret-repo", privacy: "Project-01" },
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, () => Array.from({ length: 24 }, () => 0)),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 2 ? 900_000 : 100_000)),
        peak_start_hour: 22,
        peak_end_hour: 2,
        peak_window_tokens: 1_200_000,
        peak_window_pct: 48,
        quiet_start_hour: 7,
        quiet_end_hour: 10,
        quiet_window_tokens: 100_000,
        weekday_total_tokens: 24_000_000_000,
        weekend_total_tokens: 8_340_000_000,
        weekday_days: 200,
        weekend_days: 84,
        weekday_daily_avg: 120_000_000,
        weekend_daily_avg: 99_000_000,
        weekday_balance: "weekday_heavier",
        chronotype: "night_owl",
      },
      late_night: {
        latest_time: "04:59",
        latest_hour: 4,
        latest_minute: 59,
        calendar_date: "2026-11-14",
        logical_date: "2026-11-13",
        late_night_days: 19,
        late_night_tokens: 4_000_000_000,
        late_night_pct: 12,
        kind: "deep_grind",
        source: "claude",
        project: "/Users/dev/secret-repo",
        project_alias: "Project-01",
      },
      persona: {
        id: "night_architect",
        traits: [],
        active_days: 284,
        total_days: 318,
        longest_streak_days: 42,
        chronotype: "night_owl",
        avg_tokens_per_session: 92_931_034,
        cache_hit_pct: 86,
        source_count: 2,
        model_count: 2,
        top_source: "claude",
        top_model: { baseline: "claude-3-7-sonnet", privacy: "Model-01" },
        project_count: 6,
        night_pct: 28,
        spectrum: {
          orchestration: 80,
          depth: 85,
          night_flow: 90,
          cache_craft: 86,
          cadence: 88,
        },
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "rhythm", enabled: true },
        { id: "annual_review", enabled: true },
        { id: "circadian", enabled: true },
        { id: "late_night", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
    ...overrides,
  };
}

function makeSemanticDto(): ReportSemanticDto {
  return {
    period_key: "year:2026-01-01:2026-11-14",
    start_date: "2026-01-01",
    end_date: "2026-11-14",
    analyzer_version: 2,
    from_cache: true,
    coverage: {
      total_sessions: 348,
      ready_sessions: 340,
      sampled_sessions: 340,
      unready_sessions: 8,
      excluded_generated_sessions: 0,
      bodyless_sources: [],
      bodyless_source_count: 0,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 1200,
        kept_user_turns: 980,
        filtered_slash_commands: 120,
        filtered_template_turns: 40,
        filtered_mechanical_turns: 60,
      },
    },
    top_tools: [{ name: { baseline: "Bash", privacy: "Bash" }, count: 900, session_count: 240 }],
    vocabulary: {
      top_terms: [],
      catchphrases: [
        {
          id: "zh_optimize",
          text: { baseline: "帮我优化一下", privacy: "帮我优化一下" },
          count: 318,
          session_count: 140,
        },
      ],
      languages: [{ name: "Rust", count: 200, session_count: 100, share_pct: 60 }],
      prompt_style: {
        id: "detailed_architect",
        avg_prompt_chars: 142,
        median_prompt_chars: 120,
        question_pct: 25,
        polite_pct: 35,
        code_block_pct: 20,
        kept_turn_count: 980,
        avg_turns_per_session: 4.2,
      },
    },
    themes: null,
    debug_story: null,
    human_moments: null,
    distilled_fingerprint: "a".repeat(64),
    distilled_pack: {
      period_key: "year:2026-01-01:2026-11-14",
      start_date: "2026-01-01",
      end_date: "2026-11-14",
      sampled_sessions: 340,
      top_terms: [],
      catchphrases: ["帮我优化一下"],
      languages: ["Rust"],
      prompt_style: "detailed_architect",
      themes: [],
      evolution_granularity: "none",
      evolution_buckets: [],
      debug_story: null,
      human_moments: [],
      annual_dialogue: {
        sessions: 340,
        user_turns: 980,
        avg_prompt_chars: 142,
        question_pct: 25,
        polite_pct: 35,
        longest_session_turns: 22,
        top_intents: [
          { intent: "simplify", sessions: 120 },
          { intent: "investigate", sessions: 95 },
          { intent: "verify", sessions: 80 },
        ],
        recurring_phrase: { label: "帮我优化一下", turns: 318, sessions: 140 },
      },
    },
    cards_manifest: [
      { id: "vocabulary", enabled: true },
      { id: "themes", enabled: false },
      { id: "debug_story", enabled: false },
      { id: "human_moments", enabled: false },
    ],
  };
}

describe("WrappedAnnualCompactPoster", () => {
  afterEach(() => {
    cleanup();
    setActiveLocale("zh-CN");
  });

  it("renders all annual brief sections with real Stage 1 + Stage 2 metrics and 0ms privacy masking", () => {
    const dto = makeYearDto();
    const semantic = makeSemanticDto();
    const wrapped = toWrappedViewModel(dto, { privacyMask: false }, semantic, null)!;
    const compact = buildAnnualCompactViewModel(dto, wrapped, semantic, { privacyMask: false })!;

    const { rerender } = render(
      <WrappedAnnualCompactPoster data={compact} skinId="wrapped-midnight" />,
    );

    expect(screen.getByText("2026 REWIND")).toBeTruthy();
    expect(screen.getByText("年度 AI 协作档案")).toBeTruthy();
    expect(screen.getByText("LOCAL-FIRST · 本机生成")).toBeTruthy();
    expect(screen.getByText("32.34B")).toBeTruthy();
    expect(screen.getByText("深夜架构师")).toBeTruthy();
    expect(screen.getByText("NIGHT ARCHITECT")).toBeTruthy();
    expect(screen.getByText("claude-3-7-sonnet")).toBeTruthy();
    expect(screen.getByText("04:59")).toBeTruthy();
    expect(screen.getByText("#重构")).toBeTruthy();
    expect(screen.getByText("#排障")).toBeTruthy();
    expect(screen.getByText("#测试")).toBeTruthy();
    expect(screen.getByText("「帮我优化一下」")).toBeTruthy();
    expect(screen.getByText("86%")).toBeTruthy();
    expect(screen.getByText("142 字")).toBeTruthy();
    expect(screen.getByText("最长连续 42 天")).toBeTruthy();

    // 隐私打码 0ms 切换：隐藏真实模型名并展示「已脱敏」徽章
    const maskedWrapped = toWrappedViewModel(dto, { privacyMask: true }, semantic, null)!;
    const maskedCompact = buildAnnualCompactViewModel(dto, maskedWrapped, semantic, {
      privacyMask: true,
    })!;
    rerender(<WrappedAnnualCompactPoster data={maskedCompact} skinId="wrapped-midnight" />);

    expect(screen.getByText("LOCAL-FIRST · 已脱敏")).toBeTruthy();
    expect(screen.queryByText("claude-3-7-sonnet")).toBeNull();
    expect(screen.getByText("Model-01")).toBeTruthy();
  });

  it("gracefully falls back when Stage 2 semantic data is absent and renders valid pure-vector SVG across all skins", () => {
    const dto = makeYearDto();
    const wrapped = toWrappedViewModel(dto, { privacyMask: false }, null, null)!;
    const compact = buildAnnualCompactViewModel(dto, wrapped, null, { privacyMask: false })!;

    expect(compact.languageHabits.primaryValue).toBe("secret-repo");
    expect(compact.efficiency.detail2Value).toBe("$128.50");

    for (const skin of WRAPPED_SKINS) {
      const svg = renderWrappedAnnualCompactSvg(compact, skin.id);
      expect(svg.startsWith("<svg ")).toBe(true);
      expect(svg.endsWith("</svg>")).toBe(true);
      expect(svg).toContain(`data-wrapped-skin="${skin.id}"`);
      expect(svg).toContain("32.34B");
      expect(svg).toContain("04:59");
      expect(svg).toContain("86%");
    }

    // 英文切换同样无中文残留
    setActiveLocale("en");
    const wrappedEn = toWrappedViewModel(dto, { privacyMask: false }, null, null)!;
    const compactEn = buildAnnualCompactViewModel(dto, wrappedEn, null, { privacyMask: false })!;
    expect(compactEn.title).toBe("Annual AI Collaboration Archive");
    expect(compactEn.partners.title).toBe("Top Partners");
  });

  it("renders adaptive Brief posters for week, month, and custom periods with bar charts, mabiao.dev brand, and optional personal signature", () => {
    const base = makeYearDto();
    const weekDays = base.wrapped.rhythm!.days.slice(0, 7).map((day, idx) => ({
      ...day,
      date: `2026-08-${String(10 + idx).padStart(2, "0")}`,
      total_tokens: idx === 2 ? 950_000 : idx % 2 === 0 ? 320_000 : 0,
    }));
    const weekDto = makeYearDto({
      period_kind: "week",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      is_in_progress: false,
      days: weekDays.map((d) => ({ date: d.date, total_tokens: d.total_tokens })),
      wrapped: {
        ...base.wrapped,
        annual_review: undefined,
        rhythm: {
          ...base.wrapped.rhythm!,
          days: weekDays,
          active_days: 4,
          total_days: 7,
          longest_streak: { days: 2, start_date: "2026-08-10", end_date: "2026-08-11" },
        },
      },
    });
    const weekWrapped = toWrappedViewModel(weekDto, { privacyMask: false, signature: "@yanhua" })!;
    const weekCompact = buildAnnualCompactViewModel(weekDto, weekWrapped, null, {
      privacyMask: false,
      signature: "@yanhua",
    })!;

    expect(weekCompact.rewindBadge).toBe("08.10–08.16");
    expect(weekCompact.title).toBe("本周 AI 协作档案");
    expect(weekCompact.rhythm.heatmapColumns).toEqual([]);
    expect(weekCompact.rhythm.bars).toHaveLength(7);
    expect(weekCompact.signature).toBe("@yanhua");
    expect(weekCompact.footer.leftMeta).not.toContain("mabiao.dev");
    expect(weekCompact.footer.leftMeta).toContain("MABIAO");
    expect(weekCompact.footer.rightMeta).not.toContain("@yanhua");

    render(<WrappedAnnualCompactPoster data={weekCompact} skinId="wrapped-midnight" />);
    expect(document.querySelector(".wab-topbar")?.textContent).toContain("https://mabiao.dev");
    expect(document.querySelector(".wab-topbar")?.textContent).toContain("@yanhua");
    expect(document.querySelector(".wab-foot")?.textContent).not.toContain("mabiao.dev");
    expect(document.querySelector(".wab-foot")?.textContent).not.toContain("@yanhua");
    expect(screen.getByText("08.10–08.16")).toBeTruthy();
    expect(screen.getByText("本周 AI 协作档案")).toBeTruthy();
    expect(screen.getByText("本周活跃节律")).toBeTruthy();
    expect(screen.getByText("@yanhua")).toBeTruthy();
    expect(document.querySelector('[data-compact-rhythm-mode="bars"]')).toBeTruthy();
    expect(document.querySelector('[data-compact-rhythm-mode="heatmap"]')).toBeNull();

    const weekSvg = renderWrappedAnnualCompactSvg(weekCompact, "wrapped-midnight");
    const weekDoc = new DOMParser().parseFromString(weekSvg, "image/svg+xml");
    expect(weekDoc.querySelector("parsererror")).toBeNull();
    expect(weekSvg).toContain("https://mabiao.dev");
    expect(weekSvg).toContain("@yanhua");
    expect(weekSvg).toContain("950K");

    // 月报与自定义周期同样支持简版
    const monthDto = makeYearDto({
      period_kind: "month",
      start_date: "2026-07-01",
      end_date: "2026-07-31",
      is_in_progress: false,
    });
    const monthWrapped = toWrappedViewModel(monthDto, { privacyMask: false })!;
    const monthCompact = buildAnnualCompactViewModel(monthDto, monthWrapped, null, {
      privacyMask: false,
    })!;
    expect(monthCompact.rewindBadge).toBe("2026.07");
    expect(monthCompact.title).toBe("月度 AI 协作档案");
    expect(monthCompact.rhythm.bars.length).toBeGreaterThan(0);

    const customDto = makeYearDto({
      period_kind: "custom",
      start_date: "2026-06-01",
      end_date: "2026-06-15",
      is_in_progress: false,
    });
    const customWrapped = toWrappedViewModel(customDto, { privacyMask: false })!;
    const customCompact = buildAnnualCompactViewModel(customDto, customWrapped, null, {
      privacyMask: false,
    })!;
    expect(customCompact.rewindBadge).toBe("06.01–06.15");
    expect(customCompact.title).toBe("周期 AI 协作档案");
  });

  it("hides fallback cost when hideCost is enabled, deduplicates English card subtitles, prevents SVG header/title overlap, and wraps long quotes across lines", () => {
    const dto = makeYearDto();
    const wrapped = toWrappedViewModel(dto, { privacyMask: false, hideCost: true }, null, null)!;
    const compact = buildAnnualCompactViewModel(dto, wrapped, null, {
      privacyMask: false,
      hideCost: true,
    })!;
    expect(compact.efficiency.detail2Value).not.toContain("$");
    expect(compact.efficiency.detail2Label).toBe("覆盖项目");

    // 英文模式：DOM 与 SVG 不重复渲染与主标题相同的英文副标题，且顶栏标题截断不撞上右侧徽章
    setActiveLocale("en");
    const wrappedEn = toWrappedViewModel(dto, { privacyMask: true, hideCost: true }, null, null)!;
    const longQuote =
      "Even at 4 AM, every response in the terminal turns ideas into reality while keeping local compute clean, fast, and verifiable across an entire year of shipping.";
    const compactEn = buildAnnualCompactViewModel(dto, wrappedEn, null, {
      privacyMask: true,
      hideCost: true,
    })!;
    compactEn.footer.quote = longQuote;

    render(<WrappedAnnualCompactPoster data={compactEn} skinId="wrapped-midnight" />);
    expect(screen.queryByText("TOP PARTNERS")).toBeNull();
    expect(screen.queryByText("LANGUAGE HABITS")).toBeNull();
    expect(screen.queryByText("COOPERATION EFFICIENCY")).toBeNull();
    expect(screen.queryByText("ANNUAL ACTIVITY RHYTHM")).toBeNull();

    const svgEn = renderWrappedAnnualCompactSvg(compactEn, "wrapped-midnight");
    expect(svgEn).not.toContain(">TOP PARTNERS<");
    expect(svgEn).not.toContain(">LANGUAGE HABITS<");
    expect(svgEn).not.toContain(">COOPERATION EFFICIENCY<");
    expect(svgEn).not.toContain(">ANNUAL ACTIVITY RHYTHM<");

    // 长金句应通过多个 <tspan> 折行展示，不再被单行强截断
    const quoteTspans = svgEn.match(/<tspan /g) ?? [];
    expect(quoteTspans.length).toBeGreaterThanOrEqual(2);
    expect(svgEn).toContain("Even at 4 AM");
    expect(svgEn).toContain("verifiable");
  });
});
