// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../../../i18n/runtime";
import { emptyReportTotals, weekDays } from "../../../lib/reportExtremeFixtures";
import { toWrappedViewModel } from "../../../lib/wrappedCopy";
import type {
  ReportCardId,
  ReportDto,
  ReportNarrativeDto,
  ReportSemanticDto,
} from "../../../types";
import type { WrappedSkinId } from "../skinRegistry";
import { renderWrappedCardSvg, renderWrappedLongPosterSvg } from "./index";

const ALL_TEN_CARDS: readonly ReportCardId[] = [
  "cover",
  "overview",
  "rhythm",
  "circadian",
  "late_night",
  "vocabulary",
  "themes",
  "debug_story",
  "human_moments",
  "persona",
];

function buildFullReportDto(overrides: Partial<ReportDto> = {}): ReportDto {
  const days = weekDays({
    "2026-08-10": 320_000,
    "2026-08-12": 1_200_000,
    "2026-08-14": 680_000,
  });
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: true,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 2_200_000, session_count: 14, cost: 8.75 },
    days,
    sources: [
      { name: "claude", pct: 64 },
      { name: "codex", pct: 36 },
    ],
    models: ["claude-sonnet-4-5", "gpt-5.1-codex"],
    insights: [],
    cursor_account: {
      total_tokens: 450_000,
      event_count: 6,
      cost: 1.9,
      models: ["gpt-5"],
    },
    wrapped: {
      top_projects: [
        {
          name: "/Users/alice/work/secret-aurora-repo",
          alias: "Project-01",
          total_tokens: 1_500_000,
          session_count: 9,
          share_pct: 68,
          cost: 5.9,
        },
        {
          name: "/Users/alice/work/internal-billing<v2>&ops",
          alias: "Project-02",
          total_tokens: 700_000,
          session_count: 5,
          share_pct: 32,
          cost: 2.85,
        },
      ],
      rhythm: {
        days: days.map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 4 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 1_000_000 ? 4 : d.total_tokens > 0 ? 2 : 0,
        })),
        months: [{ month: "2026-08", total_tokens: 2_200_000, active_days: 3 }],
        active_days: 3,
        total_days: 7,
        longest_streak: { days: 2, start_date: "2026-08-12", end_date: "2026-08-13" },
        peak_day: {
          date: "2026-08-12",
          total_tokens: 1_200_000,
          session_count: 6,
          top_source: "claude",
          level: 4,
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => (w === 2 && h === 22 ? 900_000 : 40_000)),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h >= 21 || h <= 1 ? 300_000 : 40_000)),
        peak_start_hour: 21,
        peak_end_hour: 1,
        peak_window_tokens: 1_200_000,
        peak_window_pct: 55,
        quiet_start_hour: 6,
        quiet_end_hour: 9,
        quiet_window_tokens: 120_000,
        weekday_total_tokens: 1_800_000,
        weekend_total_tokens: 400_000,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 360_000,
        weekend_daily_avg: 200_000,
        weekday_balance: "weekday_heavier",
        chronotype: "night_owl",
      },
      late_night: {
        latest_time: "03:42",
        latest_hour: 3,
        latest_minute: 42,
        calendar_date: "2026-08-13",
        logical_date: "2026-08-12",
        late_night_days: 2,
        late_night_tokens: 340_000,
        late_night_pct: 15,
        kind: "deep_grind",
        source: "claude",
        project: "/Users/alice/work/secret-aurora-repo",
        project_alias: "Project-01",
      },
      persona: {
        id: "night_architect",
        chronotype: "night_owl",
        active_days: 3,
        total_days: 7,
        longest_streak_days: 2,
        avg_tokens_per_session: 157_142,
        cache_hit_pct: 61,
        night_pct: 28,
        source_count: 2,
        project_count: 2,
        traits: [
          { kind: "active_cadence", active_days: 3, total_days: 7 },
          { kind: "longest_streak", days: 2 },
          { kind: "cache_efficiency", cache_hit_pct: 61 },
        ],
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

function buildFullSemanticDto(): ReportSemanticDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    analyzer_version: 2,
    from_cache: false,
    coverage: {
      total_sessions: 14,
      ready_sessions: 14,
      sampled_sessions: 14,
      unready_sessions: 0,
      excluded_generated_sessions: 0,
      bodyless_sources: [],
      bodyless_source_count: 0,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 45,
        kept_user_turns: 36,
        filtered_slash_commands: 5,
        filtered_template_turns: 2,
        filtered_mechanical_turns: 2,
      },
    },
    top_tools: [{ name: { baseline: "Read", privacy: "Read" }, count: 22, session_count: 8 }],
    vocabulary: {
      top_terms: [
        {
          key: "sqlite",
          text: { baseline: "SQLite", privacy: "SQLite" },
          count: 19,
          session_count: 8,
          weight_tier: 3,
        },
        {
          key: "secret-aurora-repo",
          text: { baseline: "secret-aurora-repo", privacy: "Project-01" },
          count: 12,
          session_count: 6,
          weight_tier: 2,
        },
      ],
      catchphrases: [
        {
          id: "cp-1",
          text: {
            baseline: "先把 /Users/alice/work/secret-aurora-repo 跑通",
            privacy: "先把 Project-01 跑通",
          },
          count: 7,
          session_count: 5,
        },
      ],
      ai_catchphrases: [
        {
          id: "ai_zh_ok_i_will",
          text: { baseline: "好的，我来", privacy: "好的，我来" },
          count: 12,
          session_count: 7,
        },
      ],
      frequent_prompts: [
        {
          text: { baseline: "继续", privacy: "继续" },
          kind: "nudge",
          count: 15,
          session_count: 6,
        },
        {
          text: {
            baseline: "帮我看 secret-aurora-repo",
            privacy: "帮我看 Project-01",
          },
          kind: "phrase",
          count: 4,
          session_count: 3,
        },
      ],
      slash_commands: [
        {
          command: { baseline: "/commit", privacy: "/commit" },
          count: 8,
          session_count: 5,
        },
      ],
      dialogue_habits: {
        total_user_turns: 45,
        assistant_turn_count: 40,
        nudge_turn_count: 15,
        nudge_pct: 33,
        slash_command_count: 8,
        longest_session_turns: 14,
      },
      languages: [
        { name: "Rust", count: 16, session_count: 8, share_pct: 58 },
        { name: "TypeScript", count: 12, session_count: 6, share_pct: 42 },
      ],
      prompt_style: {
        id: "detailed_architect",
        avg_prompt_chars: 142,
        median_prompt_chars: 120,
        question_pct: 34,
        polite_pct: 25,
        code_block_pct: 12,
        avg_turns_per_session: 4.5,
        kept_turn_count: 36,
      },
    },
    themes: {
      clustered_sessions: 12,
      themes: [
        {
          id: "theme-1",
          domain: "data_storage",
          session_count: 8,
          share_pct: 67,
          keywords: [
            { baseline: "SQLite", privacy: "SQLite" },
            { baseline: "secret-aurora-repo", privacy: "Project-01" },
          ],
          peak_bucket: "W2",
          peak_hour: 22,
          projects: [
            {
              name: { baseline: "secret-aurora-repo", privacy: "Project-01" },
              alias: "Project-01",
              session_count: 8,
            },
          ],
        },
      ],
      evolution_granularity: "month_week",
      evolution: [
        {
          bucket: "W1",
          total_sessions: 4,
          dominant_theme_id: "theme-1",
          dominant_domain: "data_storage",
          theme_counts: [{ theme_id: "theme-1", session_count: 4 }],
        },
        {
          bucket: "W2",
          total_sessions: 8,
          dominant_theme_id: "theme-1",
          dominant_domain: "data_storage",
          theme_counts: [{ theme_id: "theme-1", session_count: 8 }],
        },
      ],
    },
    debug_story: {
      date: "2026-08-12",
      source: "claude",
      project: { baseline: "secret-aurora-repo", privacy: "Project-01" },
      project_alias: "Project-01",
      turn_count: 11,
      error_signal_count: 4,
      verdict_id: "root_cause_hunter",
      candidate_count: 3,
      acts: [
        {
          kind: "setup",
          turn_index: 1,
          excerpt: {
            baseline: "排查 /Users/alice/work/secret-aurora-repo 报错 api_secret_token_999 <err>",
            privacy: "排查 Project-01 报错 [REDACTED] <err>",
          },
        },
        {
          kind: "twist",
          turn_index: 5,
          excerpt: {
            baseline: "日志里发现 alice@private.corp 触发并发读锁",
            privacy: "日志里发现 [EMAIL] 触发并发读锁",
          },
        },
        {
          kind: "resolution",
          turn_index: 11,
          excerpt: {
            baseline: "释放读锁后 secret-aurora-repo 测试全绿",
            privacy: "释放读锁后 Project-01 测试全绿",
          },
        },
      ],
    },
    human_moments: {
      candidate_count: 5,
      moments: [
        {
          id: "m-1",
          tag: "soul_question",
          quote: {
            baseline: "别动 /Users/alice/work/secret-aurora-repo，先把 <root & cause> 打出来！",
            privacy: "别动 Project-01，先把 <root & cause> 打出来！",
          },
          date: "2026-08-12",
          source: "claude",
          project: { baseline: "secret-aurora-repo", privacy: "Project-01" },
          project_alias: "Project-01",
        },
      ],
      meltdown_moments: [
        {
          id: "meltdown-1",
          tag: "meltdown",
          quote: {
            baseline: "改了三遍 secret-aurora-repo 还是报错，彻底破防了！",
            privacy: "改了三遍 Project-01 还是报错，彻底破防了！",
          },
          date: "2026-08-13",
          source: "codex",
          project: { baseline: "secret-aurora-repo", privacy: "Project-01" },
          project_alias: "Project-01",
        },
      ],
      meltdown_count: 3,
    },
    distilled_fingerprint: "fp-svg-1",
    distilled_pack: {
      period_key: "week:2026-08-10:2026-08-16",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      sampled_sessions: 14,
      top_terms: ["SQLite"],
      catchphrases: [],
      languages: ["Rust"],
      prompt_style: null,
      themes: [],
      evolution_granularity: "month_week",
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
}

function buildNarrativeDto(): ReportNarrativeDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    distilled_fingerprint: "fp-svg-1",
    engine_id: "codex",
    model: "",
    language: "zh-CN",
    from_cache: false,
    themes: {
      section_title: "AI 润色后的探索主线",
      evolution_summary: "从索引排查一路迈向并发稳定架构。",
      themes: [
        {
          id: "theme-1",
          title: "SQLite 并发索引攻坚",
          summary: "聚焦连接池隔离与只读缓存一致性。",
        },
      ],
    },
    highlights: {
      debug_story: {
        title: "锁冲突深夜破案实录",
        subtitle: "三幕锁定隐蔽的事务重入",
        verdict_title: "冷静根因猎手",
        verdict_summary: "用最小复现单测一次终结并发抖动。",
        acts: [
          { kind: "setup", title: "锁冲突爆发", narration: "并发刷新触发偶发死锁。" },
          { kind: "twist", title: "锁定真凶", narration: "追踪到读锁未及时释放。" },
          { kind: "resolution", title: "彻底清零", narration: "放锁再 spawn 后全量单测绿。" },
        ],
      },
      human_moments_title: "工程师名场面",
      human_moments_subtitle: "真实对话里的洞察与定力",
      human_moments: [
        {
          id: "m-1",
          badge: "一针见血",
          note: "在盲改之前先追根因，直接省下两小时弯路。",
        },
      ],
    },
    persona: {
      title: "冷静秩序架构师",
      description: "习惯先把边界切清，再把复杂留在模块内部。",
      traits: ["先写护栏再动手重构", "追根溯源不敷衍表面症状"],
      closing_quote: "把确定性写进代码，把灵感留给下一次迭代。",
    },
    call_reports: [
      { call_id: "themes_evolution", status: "success", error: null },
      { call_id: "highlights_polish", status: "success", error: null },
      { call_id: "persona_closing", status: "success", error: null },
    ],
    actual_input_tokens: 1800,
    actual_output_tokens: 600,
    actual_cost: 0.0084,
    actual_unpriced: false,
    created_at: "2026-08-17T00:00:00Z",
  };
}

function parseSvgStrict(svg: string): SVGSVGElement {
  expect(svg.startsWith("<svg ")).toBe(true);
  expect(svg.endsWith("</svg>")).toBe(true);
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  expect(doc.querySelector("parsererror")).toBeNull();
  const root = doc.documentElement;
  expect(root.tagName.toLowerCase()).toBe("svg");
  expect(root.getAttribute("xmlns")).toBe("http://www.w3.org/2000/svg");
  const viewBox = root.getAttribute("viewBox");
  expect(viewBox).toMatch(/^0 0 \d+(\.\d+)? \d+(\.\d+)?$/);
  return root as unknown as SVGSVGElement;
}

describe("pure TS Wrapped SVG generator", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("renders valid parseable SVG for all 10 cards (across aspects) and the long poster", () => {
    const vm = toWrappedViewModel(buildFullReportDto(), { privacyMask: false }, buildFullSemanticDto());
    expect(vm).not.toBeNull();
    expect(vm!.enabledCards).toEqual(ALL_TEN_CARDS);

    for (const cardId of ALL_TEN_CARDS) {
      const svg = renderWrappedCardSvg(vm!, cardId, "wrapped-midnight");
      const root = parseSvgStrict(svg);
      expect(root.getAttribute("data-wrapped-card")).toBe(cardId);
      expect(root.getAttribute("data-wrapped-skin")).toBe("wrapped-midnight");
    }

    // 多画幅 3:4 / 1:1 / 16:9 同样输出合法 SVG
    const social = parseSvgStrict(renderWrappedCardSvg(vm!, "cover", "wrapped-daylight", "3:4"));
    expect(social.getAttribute("viewBox")).toBe("0 0 600 800");
    const square = parseSvgStrict(renderWrappedCardSvg(vm!, "cover", "wrapped-editorial", "1:1"));
    expect(square.getAttribute("viewBox")).toBe("0 0 720 720");
    const wide = parseSvgStrict(renderWrappedCardSvg(vm!, "overview", "wrapped-terminal", "16:9"));
    expect(wide.getAttribute("viewBox")).toBe("0 0 960 540");

    // 浓缩长图
    const longSvg = renderWrappedLongPosterSvg(vm!, "wrapped-midnight");
    const longRoot = parseSvgStrict(longSvg);
    expect(longRoot.getAttribute("data-wrapped-long-poster")).toBe("true");
    expect(longSvg).toContain("MABIAO");
  });

  it("applies all 4 Wrapped skin palettes accurately", () => {
    const vm = toWrappedViewModel(buildFullReportDto(), { privacyMask: false }, buildFullSemanticDto())!;
    const expectations: Record<WrappedSkinId, { bg: string; accent: string }> = {
      "wrapped-midnight": { bg: "#080c1c", accent: "#8b6cff" },
      "wrapped-daylight": { bg: "#f4f7fb", accent: "#2563eb" },
      "wrapped-editorial": { bg: "#f8f4ec", accent: "#c2410c" },
      "wrapped-terminal": { bg: "#060d09", accent: "#34d399" },
    };

    for (const [skinId, colors] of Object.entries(expectations) as [
      WrappedSkinId,
      { bg: string; accent: string },
    ][]) {
      const cardSvg = renderWrappedCardSvg(vm, "cover", skinId);
      parseSvgStrict(cardSvg);
      expect(cardSvg).toContain(colors.bg);
      expect(cardSvg).toContain(colors.accent);

      const longSvg = renderWrappedLongPosterSvg(vm, skinId);
      parseSvgStrict(longSvg);
      expect(longSvg).toContain(colors.bg);
      expect(longSvg).toContain(colors.accent);
    }

    // 终端绿包含 > 前缀
    const terminalSvg = renderWrappedCardSvg(vm, "cover", "wrapped-terminal");
    expect(terminalSvg).toContain("&gt; ");
  });

  it("supports zh-CN and en bilingual copy with in-progress annotation", () => {
    setActiveLocale("zh-CN");
    const zhVm = toWrappedViewModel(buildFullReportDto(), { privacyMask: false }, buildFullSemanticDto())!;
    const zhLong = renderWrappedLongPosterSvg(zhVm, "wrapped-editorial");
    parseSvgStrict(zhLong);
    expect(zhLong).toContain("截至 2026-08-16（进行中）");
    expect(zhLong).toContain("编程人格");
    expect(zhLong).toContain("核心指标");

    setActiveLocale("en");
    const enVm = toWrappedViewModel(buildFullReportDto(), { privacyMask: false }, buildFullSemanticDto())!;
    const enLong = renderWrappedLongPosterSvg(enVm, "wrapped-editorial");
    parseSvgStrict(enLong);
    expect(enLong).toContain("Through 2026-08-16 (In progress)");
    expect(enLong).toContain("Coding Persona");
    expect(enLong).toContain("Core metrics");
  });

  it("leaks zero real project names, user paths, or sensitive snippets when privacy mask is enabled", () => {
    const vm = toWrappedViewModel(buildFullReportDto(), { privacyMask: true }, buildFullSemanticDto())!;
    const forbidden = [
      "secret-aurora-repo",
      "internal-billing",
      "/Users/alice",
      "api_secret_token_999",
      "alice@private.corp",
    ];

    const outputs = [
      renderWrappedLongPosterSvg(vm, "wrapped-midnight"),
      ...ALL_TEN_CARDS.map((cardId) => renderWrappedCardSvg(vm, cardId, "wrapped-midnight")),
    ];

    for (const svg of outputs) {
      parseSvgStrict(svg);
      for (const secret of forbidden) {
        expect(svg).not.toContain(secret);
      }
    }

    // 匿名代号与脱敏标记正常出现
    expect(outputs[0]).toContain("Project-01");
    expect(outputs[0]).toContain("[REDACTED]");
  });

  it("renders Stage 3 narrative overlay copy into both single cards and long poster SVG", () => {
    const vm = toWrappedViewModel(
      buildFullReportDto(),
      { privacyMask: true },
      buildFullSemanticDto(),
      buildNarrativeDto(),
    )!;
    expect(vm.narrativeApplied).toBe(true);

    const themesSvg = renderWrappedCardSvg(vm, "themes", "wrapped-midnight");
    const debugSvg = renderWrappedCardSvg(vm, "debug_story", "wrapped-midnight");
    const momentsSvg = renderWrappedCardSvg(vm, "human_moments", "wrapped-midnight");
    const personaSvg = renderWrappedCardSvg(vm, "persona", "wrapped-midnight");
    const longSvg = renderWrappedLongPosterSvg(vm, "wrapped-midnight");

    for (const svg of [themesSvg, debugSvg, momentsSvg, personaSvg, longSvg]) {
      parseSvgStrict(svg);
    }

    expect(themesSvg).toContain("AI 润色后的探索主线");
    expect(themesSvg).toContain("SQLite 并发索引攻坚");
    expect(debugSvg).toContain("锁冲突深夜破案实录");
    expect(debugSvg).toContain("冷静根因猎手");
    expect(momentsSvg).toContain("工程师名场面");
    expect(momentsSvg).toContain("一针见血");
    expect(momentsSvg).toContain("破防候选 3 条");
    expect(momentsSvg).toContain("彻底破防了");
    expect(personaSvg).toContain("冷静秩序架构师");
    expect(personaSvg).toContain("把确定性写进代码，把灵感留给下一次迭代。");

    expect(longSvg).toContain("冷静秩序架构师");
    expect(longSvg).toContain("把确定性写进代码，把灵感留给下一次迭代。");
    expect(longSvg).toContain("SQLite 并发索引攻坚");
    expect(longSvg).toContain("锁冲突深夜破案实录");
    expect(longSvg).toContain("一针见血");
    expect(longSvg).toContain("用户破防瞬间");
    expect(longSvg).toContain("破防候选 3 条");
    expect(longSvg).toContain("彻底破防了");
    expect(longSvg).not.toContain("secret-aurora-repo");
  });

  it("renders yearly heatmap and monthly calendar rhythm layouts into valid SVG", () => {
    const yearDto = buildFullReportDto({
      period_kind: "year",
      start_date: "2026-01-01",
      end_date: "2026-12-31",
      is_in_progress: false,
    });
    const yearVm = toWrappedViewModel(yearDto, { privacyMask: false })!;
    const yearRhythm = renderWrappedCardSvg(yearVm, "rhythm", "wrapped-terminal");
    parseSvgStrict(yearRhythm);
    expect(yearRhythm).toContain("data-rhythm-layout=\"year\"");

    const monthDto = buildFullReportDto({
      period_kind: "month",
      start_date: "2026-08-01",
      end_date: "2026-08-31",
      is_in_progress: false,
    });
    const monthVm = toWrappedViewModel(monthDto, { privacyMask: false })!;
    const monthRhythm = renderWrappedCardSvg(monthVm, "rhythm", "wrapped-editorial");
    parseSvgStrict(monthRhythm);
    expect(monthRhythm).toContain("data-rhythm-layout=\"month\"");
  });

  it("rejects disabled cards and clamps share-bar segment widths without negative rects", () => {
    const base = buildFullReportDto();
    const disabledDto = buildFullReportDto({
      sources: [
        { name: "claude", pct: 99 },
        { name: "codex", pct: 1 },
        { name: "gemini", pct: 0 },
        { name: "grok", pct: 1 },
      ],
      wrapped: {
        ...base.wrapped,
        cards_manifest: base.wrapped.cards_manifest.map((entry) =>
          entry.id === "late_night" ? { ...entry, enabled: false } : entry,
        ),
      },
    });
    const vm = toWrappedViewModel(disabledDto, { privacyMask: false })!;
    expect(() => renderWrappedCardSvg(vm, "late_night", "wrapped-midnight")).toThrow();

    const overviewSvg = renderWrappedCardSvg(vm, "overview", "wrapped-midnight");
    const root = parseSvgStrict(overviewSvg);
    const rects = [...root.querySelectorAll("rect")];
    expect(rects.every((r) => Number(r.getAttribute("width") ?? "0") >= 0)).toBe(true);
  });
});
