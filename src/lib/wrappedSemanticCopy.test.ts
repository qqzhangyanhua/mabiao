import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import type {
  ReportDebugVerdictId,
  ReportDto,
  ReportHumanMomentTagId,
  ReportSemanticDto,
  ReportThemeDomainId,
} from "../types";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import { toWrappedViewModel } from "./wrappedCopy";
import {
  buildDebugStoryViewModel,
  buildHumanMomentsViewModel,
  buildThemesViewModel,
  debugVerdictCopy,
  humanMomentTagCopy,
  selectCardHumanMoments,
  themeDomainCopy,
} from "./wrappedSemanticCopy";

function fullSemanticFixture(overrides: Partial<ReportSemanticDto> = {}): ReportSemanticDto {
  return {
    period_key: "year:2026-01-01:2026-12-31",
    start_date: "2026-01-01",
    end_date: "2026-12-31",
    analyzer_version: 2,
    from_cache: false,
    coverage: {
      total_sessions: 24,
      ready_sessions: 24,
      sampled_sessions: 24,
      unready_sessions: 0,
      excluded_generated_sessions: 0,
      bodyless_sources: [],
      bodyless_source_count: 0,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 110,
        kept_user_turns: 88,
        filtered_slash_commands: 10,
        filtered_template_turns: 4,
        filtered_mechanical_turns: 8,
      },
    },
    top_tools: [{ name: { baseline: "Read", privacy: "Read" }, count: 40, session_count: 16 }],
    vocabulary: {
      top_terms: [
        {
          key: "rust",
          text: { baseline: "Rust", privacy: "Rust" },
          count: 25,
          session_count: 12,
          weight_tier: 3,
        },
        {
          key: "sqlite",
          text: { baseline: "SQLite", privacy: "SQLite" },
          count: 18,
          session_count: 9,
          weight_tier: 2,
        },
        {
          key: "react",
          text: { baseline: "React", privacy: "React" },
          count: 14,
          session_count: 8,
          weight_tier: 1,
        },
      ],
      catchphrases: [],
      languages: [{ name: "Rust", count: 25, session_count: 12, share_pct: 100 }],
      prompt_style: {
        id: "iterative_refiner",
        avg_prompt_chars: 90,
        median_prompt_chars: 82,
        question_pct: 32,
        polite_pct: 25,
        code_block_pct: 10,
        kept_turn_count: 88,
        avg_turns_per_session: 3.7,
      },
    },
    themes: {
      clustered_sessions: 24,
      themes: [
        {
          id: "theme-1",
          domain: "frontend_ui",
          session_count: 14,
          share_pct: 58,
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
              session_count: 14,
            },
          ],
        },
        {
          id: "theme-2",
          domain: "data_storage",
          session_count: 10,
          share_pct: 42,
          keywords: [
            { baseline: "SQLite", privacy: "SQLite" },
            { baseline: "FTS", privacy: "FTS" },
          ],
          peak_bucket: "Q4",
          peak_hour: 21,
          projects: [
            {
              name: { baseline: "VaultDB", privacy: "Project-02" },
              alias: "Project-02",
              session_count: 10,
            },
          ],
        },
      ],
      evolution_granularity: "quarter",
      evolution: [
        {
          bucket: "Q1",
          total_sessions: 4,
          dominant_theme_id: "theme-1",
          dominant_domain: "frontend_ui",
          theme_counts: [{ theme_id: "theme-1", session_count: 4 }],
        },
        {
          bucket: "Q2",
          total_sessions: 10,
          dominant_theme_id: "theme-1",
          dominant_domain: "frontend_ui",
          theme_counts: [{ theme_id: "theme-1", session_count: 10 }],
        },
        {
          bucket: "Q3",
          total_sessions: 3,
          dominant_theme_id: "theme-2",
          dominant_domain: "data_storage",
          theme_counts: [{ theme_id: "theme-2", session_count: 3 }],
        },
        {
          bucket: "Q4",
          total_sessions: 7,
          dominant_theme_id: "theme-2",
          dominant_domain: "data_storage",
          theme_counts: [{ theme_id: "theme-2", session_count: 7 }],
        },
      ],
    },
    debug_story: {
      date: "2026-10-12",
      source: "claude",
      project: { baseline: "SecretPhoenix", privacy: "Project-01" },
      project_alias: "Project-01",
      turn_count: 9,
      error_signal_count: 3,
      verdict_id: "marathon_debug",
      acts: [
        {
          kind: "setup",
          turn_index: 1,
          excerpt: {
            baseline: "SecretPhoenix 启动 panic，连接 192.168.10.42 超时",
            privacy: "Project-01 启动 panic，连接 [PRIVATE_IP] 超时",
          },
        },
        {
          kind: "twist",
          turn_index: 4,
          excerpt: {
            baseline: "排查 /Users/alice/.config 发现根因是旧索引锁死",
            privacy: "排查 ~/.config 发现根因是旧索引锁死",
          },
        },
        {
          kind: "resolution",
          turn_index: 9,
          excerpt: {
            baseline: "改完并发锁后单测全绿，SecretPhoenix 恢复正常",
            privacy: "改完并发锁后单测全绿，Project-01 恢复正常",
          },
        },
      ],
      candidate_count: 3,
    },
    human_moments: {
      moments: [
        {
          id: "moment-1",
          tag: "plot_twist",
          quote: {
            baseline: "绕了一大圈居然不是 SecretPhoenix 的 SQL 慢，而是缓存没命中！",
            privacy: "绕了一大圈居然不是 Project-01 的 SQL 慢，而是缓存没命中！",
          },
          date: "2026-10-13",
          source: "codex",
          project: { baseline: "SecretPhoenix", privacy: "Project-01" },
          project_alias: "Project-01",
        },
        {
          id: "moment-2",
          tag: "eureka",
          quote: {
            baseline: "太爽了！改完索引以后全套集成测试一次过！",
            privacy: "太爽了！改完索引以后全套集成测试一次过！",
          },
          date: "2026-10-14",
          source: "claude",
          project: { baseline: "VaultDB", privacy: "Project-02" },
          project_alias: "Project-02",
        },
      ],
      candidate_count: 5,
    },
    distilled_fingerprint: "a".repeat(64),
    distilled_pack: {
      period_key: "year:2026-01-01:2026-12-31",
      start_date: "2026-01-01",
      end_date: "2026-12-31",
      sampled_sessions: 24,
      top_terms: ["Rust", "SQLite", "React"],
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
    ...overrides,
  };
}

function fullReportDto(): ReportDto {
  const days = weekDays({ "2026-10-12": 320_000 });
  return {
    period_kind: "year",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-01-01",
    end_date: "2026-12-31",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 320_000, session_count: 24 },
    days,
    sources: [{ name: "claude", pct: 100 }],
    models: ["claude-sonnet-5"],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [],
      rhythm: {
        days: days.map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 1 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 0 ? 4 : 0,
        })),
        months: [{ month: "2026-10", total_tokens: 320_000, active_days: 1 }],
        active_days: 1,
        total_days: 7,
        longest_streak: { days: 1, start_date: "2026-10-12", end_date: "2026-10-12" },
        peak_day: {
          date: "2026-10-12",
          total_tokens: 320_000,
          session_count: 1,
          top_source: "claude",
          level: 4,
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, () => Array<number>(24).fill(0)),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 15 ? 320_000 : 0)),
        peak_start_hour: 14,
        peak_end_hour: 18,
        peak_window_tokens: 320_000,
        peak_window_pct: 100,
        quiet_start_hour: 3,
        quiet_end_hour: 6,
        quiet_window_tokens: 0,
        weekday_total_tokens: 320_000,
        weekend_total_tokens: 0,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 64_000,
        weekend_daily_avg: 0,
        weekday_balance: "weekday_only",
        chronotype: "daylight_builder",
      },
      late_night: {
        latest_time: "02:35",
        latest_hour: 2,
        latest_minute: 35,
        calendar_date: "2026-10-12",
        logical_date: "2026-10-11",
        late_night_days: 1,
        late_night_tokens: 50_000,
        late_night_pct: 15,
        kind: "deep_grind",
        source: "claude",
        project: "/Users/alice/work/SecretPhoenix",
        project_alias: "Project-01",
      },
      persona: {
        id: "focused_craftsman",
        traits: [],
        active_days: 1,
        total_days: 7,
        longest_streak_days: 1,
        chronotype: "daylight_builder",
        avg_tokens_per_session: 13_333,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 2,
        night_pct: 15,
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
  };
}

afterEach(() => {
  setActiveLocale("zh-CN");
});

describe("wrappedSemanticCopy (themes, debug_story, human_moments)", () => {
  it("assembles all 10 cards in canonical order and honors independent manifest toggles", () => {
    const vm = toWrappedViewModel(fullReportDto(), { privacyMask: false }, fullSemanticFixture());
    expect(vm?.enabledCards).toEqual([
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
    ]);

    const partial = fullSemanticFixture({
      debug_story: null,
      human_moments: null,
      cards_manifest: [
        { id: "vocabulary", enabled: true },
        { id: "themes", enabled: true },
        { id: "debug_story", enabled: false },
        { id: "human_moments", enabled: false },
      ],
    });
    const partialVm = toWrappedViewModel(fullReportDto(), { privacyMask: false }, partial);
    expect(partialVm?.enabledCards).not.toContain("debug_story");
    expect(partialVm?.enabledCards).not.toContain("human_moments");
    expect(partialVm?.enabledCards).toContain("themes");
  });

  it("switches baseline and privacy-masked fields at 0ms without leaking real names or IPs", () => {
    const semantic = fullSemanticFixture();

    const themesPlain = buildThemesViewModel(semantic, false);
    const themesMasked = buildThemesViewModel(semantic, true);
    expect(themesPlain?.themes[0].projects[0].label).toBe("SecretPhoenix");
    expect(themesPlain?.themes[0].keywords).toContain("SecretPhoenix");
    expect(themesMasked?.themes[0].projects[0].label).toBe("Project-01");
    expect(themesMasked?.themes[0].keywords).toContain("Project-01");
    expect(JSON.stringify(themesMasked)).not.toContain("SecretPhoenix");

    const debugPlain = buildDebugStoryViewModel(semantic, false);
    const debugMasked = buildDebugStoryViewModel(semantic, true);
    expect(debugPlain?.projectLabel).toBe("SecretPhoenix");
    expect(debugMasked?.projectLabel).toBe("Project-01");
    expect(JSON.stringify(debugMasked)).not.toContain("SecretPhoenix");
    expect(JSON.stringify(debugMasked)).not.toContain("192.168.10.42");
    expect(JSON.stringify(debugMasked)).not.toContain("/Users/alice");

    const momentsPlain = buildHumanMomentsViewModel(semantic, false);
    const momentsMasked = buildHumanMomentsViewModel(semantic, true);
    expect(momentsPlain?.moments[0].quote).toContain("SecretPhoenix");
    expect(momentsMasked?.moments[0].quote).toContain("Project-01");
    expect(JSON.stringify(momentsMasked)).not.toContain("SecretPhoenix");
  });

  it("omits evolution timeline when granularity is none and renders bilingual zh-CN / en copy", () => {
    const weekSemantic = fullSemanticFixture({
      themes: {
        ...fullSemanticFixture().themes!,
        evolution_granularity: "none",
        evolution: [],
      },
    });
    const weekThemes = buildThemesViewModel(weekSemantic, false);
    expect(weekThemes?.evolutionTitle).toBeNull();
    expect(weekThemes?.evolution).toEqual([]);

    setActiveLocale("en");
    const enThemes = buildThemesViewModel(fullSemanticFixture(), false);
    const enDebug = buildDebugStoryViewModel(fullSemanticFixture(), false);
    const enMoments = buildHumanMomentsViewModel(fullSemanticFixture(), false);
    expect(enThemes?.title).toBe("Themes & Evolution");
    expect(enThemes?.evolutionTitle).toBe("Quarterly evolution (Q1–Q4)");
    expect(enDebug?.title).toBe("3-Act Debug Story");
    expect(enDebug?.acts.map((a) => a.title)).toEqual(["Setup", "Twist", "Breakthrough"]);
    expect(enMoments?.title).toBe("Human Moments");

    const domains: ReportThemeDomainId[] = [
      "frontend_ui",
      "backend_api",
      "data_storage",
      "systems_performance",
      "testing_quality",
      "debugging_ops",
      "devops_build",
      "ai_workflow",
      "architecture_refactor",
      "general_engineering",
    ];
    for (const domain of domains) {
      expect(themeDomainCopy(domain).title.length).toBeGreaterThan(0);
    }
    const verdicts: ReportDebugVerdictId[] = [
      "marathon_debug",
      "root_cause_hunter",
      "clean_breakthrough",
      "late_night_rescue",
    ];
    for (const verdict of verdicts) {
      expect(debugVerdictCopy(verdict).title.length).toBeGreaterThan(0);
    }
    const tags: ReportHumanMomentTagId[] = [
      "eureka",
      "plot_twist",
      "soul_question",
      "strict_constraint",
      "humorous_banter",
      "meltdown",
    ];
    for (const tag of tags) {
      expect(humanMomentTagCopy(tag).badge.length).toBeGreaterThan(0);
    }
  });

  it("maps meltdown moments with bilingual count, 0ms privacy switch, and meltdown-only card support", () => {
    const meltdownItem = {
      id: "meltdown-1",
      tag: "meltdown" as const,
      quote: {
        baseline: "改了三遍 SecretPhoenix 还是报错，我彻底破防了！",
        privacy: "改了三遍 Project-01 还是报错，我彻底破防了！",
      },
      date: "2026-10-15",
      source: "codex",
      project: { baseline: "SecretPhoenix", privacy: "Project-01" },
      project_alias: "Project-01",
    };

    const mixedSemantic = fullSemanticFixture({
      human_moments: {
        ...fullSemanticFixture().human_moments!,
        meltdown_moments: [meltdownItem],
        meltdown_count: 4,
      },
    });
    const plain = buildHumanMomentsViewModel(mixedSemantic, false)!;
    const masked = buildHumanMomentsViewModel(mixedSemantic, true)!;
    expect(plain.meltdowns).toHaveLength(1);
    expect(plain.meltdownCount).toBe(4);
    expect(plain.meltdownCountLabel).toBe("破防候选 4 条");
    expect(plain.meltdowns[0].badge).toBe("破防瞬间");
    expect(plain.meltdowns[0].quote).toContain("SecretPhoenix");
    expect(masked.meltdowns[0].quote).toContain("Project-01");
    expect(JSON.stringify(masked)).not.toContain("SecretPhoenix");

    const cardSelection = selectCardHumanMoments(plain);
    expect(cardSelection).toHaveLength(3);
    expect(cardSelection.some((item) => item.tag === "meltdown")).toBe(true);

    // 仅含破防瞬间（无一般高光）时卡片依然启用，并切换为破防标题
    const meltdownOnlySemantic = fullSemanticFixture({
      human_moments: {
        moments: [],
        meltdown_moments: [meltdownItem],
        meltdown_count: 2,
        candidate_count: 2,
      },
    });
    const meltdownOnly = buildHumanMomentsViewModel(meltdownOnlySemantic, false)!;
    expect(meltdownOnly.title).toBe("用户破防瞬间");
    expect(meltdownOnly.moments).toEqual([]);
    expect(meltdownOnly.meltdowns).toHaveLength(1);
    expect(selectCardHumanMoments(meltdownOnly)).toHaveLength(1);

    setActiveLocale("en");
    const enOnly = buildHumanMomentsViewModel(meltdownOnlySemantic, false)!;
    expect(enOnly.title).toBe("Meltdown moments");
    expect(enOnly.meltdownCountLabel).toBe("Possible vents · 2");
    expect(enOnly.meltdowns[0].badge).toBe("Meltdown");
  });
});
