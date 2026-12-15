import { describe, expect, it } from "vitest";
import type {
  ReportDto,
  ReportNarrativeDto,
  ReportSemanticDto,
} from "../types";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import { toWrappedViewModel } from "./wrappedCopy";

function sampleReportDto(): ReportDto {
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 1_234_567, session_count: 14, cost: 6.42 },
    days: weekDays({ "2026-08-12": 1_234_567 }),
    sources: [
      { name: "codex", pct: 70 },
      { name: "claude", pct: 30 },
    ],
    models: ["gpt-5.1-codex", "claude-sonnet-4-5"],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [
        {
          name: "/Users/alice/secret-app",
          alias: "Project-01",
          total_tokens: 900_000,
          share_pct: 73,
          session_count: 10,
          cost: 4.8,
        },
      ],
      rhythm: null,
      circadian: null,
      late_night: null,
      persona: {
        id: "focused_craftsman",
        chronotype: "night_owl",
        active_days: 5,
        total_days: 7,
        longest_streak_days: 4,
        avg_tokens_per_session: 88_183,
        cache_hit_pct: 42,
        night_pct: 28,
        source_count: 2,
        project_count: 1,
        traits: [
          { kind: "active_cadence", active_days: 5, total_days: 7 },
          { kind: "longest_streak", days: 4 },
        ],
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
  };
}

function sampleSemanticDto(): ReportSemanticDto {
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
        total_user_turns: 40,
        kept_user_turns: 32,
        filtered_slash_commands: 4,
        filtered_template_turns: 2,
        filtered_mechanical_turns: 2,
      },
    },
    top_tools: [],
    vocabulary: null,
    themes: {
      clustered_sessions: 10,
      themes: [
        {
          id: "theme-1",
          domain: "data_storage",
          session_count: 7,
          share_pct: 70,
          keywords: [{ baseline: "SQLite", privacy: "SQLite" }],
          peak_bucket: "W2",
          peak_hour: 22,
          projects: [
            {
              name: { baseline: "secret-app", privacy: "Project-01" },
              alias: "Project-01",
              session_count: 7,
            },
          ],
        },
      ],
      evolution_granularity: "month_week",
      evolution: [
        {
          bucket: "W2",
          total_sessions: 7,
          dominant_theme_id: "theme-1",
          dominant_domain: "data_storage",
          theme_counts: [{ theme_id: "theme-1", session_count: 7 }],
        },
      ],
    },
    debug_story: {
      date: "2026-08-12",
      source: "codex",
      project: { baseline: "secret-app", privacy: "Project-01" },
      project_alias: "Project-01",
      turn_count: 11,
      error_signal_count: 4,
      verdict_id: "root_cause_hunter",
      candidate_count: 3,
      acts: [
        {
          kind: "setup",
          turn_index: 1,
          excerpt: { baseline: "原始起因", privacy: "原始起因" },
        },
        {
          kind: "twist",
          turn_index: 5,
          excerpt: { baseline: "原始转折", privacy: "原始转折" },
        },
        {
          kind: "resolution",
          turn_index: 11,
          excerpt: { baseline: "原始破局", privacy: "原始破局" },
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
            baseline: "先别急着改，把根因打印出来看看",
            privacy: "先别急着改，把根因打印出来看看",
          },
          date: "2026-08-12",
          source: "codex",
          project: { baseline: "secret-app", privacy: "Project-01" },
          project_alias: "Project-01",
        },
      ],
    },
    distilled_fingerprint: "fp-1",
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
      { id: "themes", enabled: true },
      { id: "debug_story", enabled: true },
      { id: "human_moments", enabled: true },
    ],
  };
}

function sampleNarrativeDto(overrides: Partial<ReportNarrativeDto> = {}): ReportNarrativeDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    distilled_fingerprint: "fp-1",
    engine_id: "codex",
    model: "",
    language: "zh-CN",
    from_cache: false,
    themes: {
      section_title: "AI 润色后的探索主线",
      evolution_summary: "从索引排查逐步迈向并发稳定性重构。",
      themes: [
        {
          id: "theme-1",
          title: "SQLite 并发索引攻坚",
          summary: "聚焦缓存一致性与读写连接池隔离。",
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
    ...overrides,
  };
}

describe("applyNarrativeOverlay via toWrappedViewModel", () => {
  it("overlays only text slots and keeps every deterministic number intact", () => {
    const report = sampleReportDto();
    const semantic = sampleSemanticDto();
    const base = toWrappedViewModel(report, { privacyMask: false }, semantic, null);
    const overlaid = toWrappedViewModel(
      report,
      { privacyMask: false },
      semantic,
      sampleNarrativeDto(),
    );

    expect(base).not.toBeNull();
    expect(overlaid).not.toBeNull();
    if (!base || !overlaid) return;

    expect(base.narrativeApplied).toBe(false);
    expect(base.persona.closingQuote).toBeNull();

    // 1. 全部确定性数字与元信息严格原封不动
    expect(overlaid.narrativeApplied).toBe(true);
    expect(overlaid.cover).toEqual(base.cover);
    expect(overlaid.overview).toEqual(base.overview);
    expect(overlaid.persona.kpis).toEqual(base.persona.kpis);
    expect(overlaid.persona.rhythmBars).toEqual(base.persona.rhythmBars);
    expect(overlaid.persona.footerTag).toEqual(base.persona.footerTag);
    expect(overlaid.themes?.clusteredNote).toBe(base.themes?.clusteredNote);
    expect(overlaid.themes?.themes[0]?.sessionCount).toBe(7);
    expect(overlaid.themes?.themes[0]?.sharePct).toBe(70);
    expect(overlaid.themes?.evolution[0]?.totalSessions).toBe(7);
    expect(overlaid.debugStory?.statsLabel).toBe(base.debugStory?.statsLabel);
    expect(overlaid.debugStory?.candidateNote).toBe(base.debugStory?.candidateNote);
    expect(overlaid.debugStory?.acts.map((a) => a.turnBadge)).toEqual(
      base.debugStory?.acts.map((a) => a.turnBadge),
    );
    // 人类发言原话 quote 与日期来源保持原样
    expect(overlaid.humanMoments?.moments[0]?.quote).toBe(base.humanMoments?.moments[0]?.quote);
    expect(overlaid.humanMoments?.moments[0]?.date).toBe(base.humanMoments?.moments[0]?.date);

    // 2. 润色文案精确落位
    expect(overlaid.themes?.title).toBe("AI 润色后的探索主线");
    expect(overlaid.themes?.subtitle).toBe("从索引排查逐步迈向并发稳定性重构。");
    expect(overlaid.themes?.themes[0]?.title).toBe("SQLite 并发索引攻坚");
    expect(overlaid.themes?.evolution[0]?.dominantTitle).toBe("SQLite 并发索引攻坚");
    expect(overlaid.debugStory?.title).toBe("锁冲突深夜破案实录");
    expect(overlaid.debugStory?.verdict.title).toBe("冷静根因猎手");
    expect(overlaid.debugStory?.acts[2]?.excerpt).toBe("放锁再 spawn 后全量单测绿。");
    expect(overlaid.humanMoments?.title).toBe("工程师名场面");
    expect(overlaid.humanMoments?.moments[0]?.badge).toBe("一针见血");
    expect(overlaid.humanMoments?.moments[0]?.note).toBe(
      "在盲改之前先追根因，直接省下两小时弯路。",
    );
    expect(overlaid.persona.title).toBe("冷静秩序架构师");
    expect(overlaid.persona.traits).toEqual(["先写护栏再动手重构", "追根溯源不敷衍表面症状"]);
    expect(overlaid.persona.closingQuote).toBe("把确定性写进代码，把灵感留给下一次迭代。");
  });

  it("falls back independently per failed call without breaking unaffected sections", () => {
    const report = sampleReportDto();
    const semantic = sampleSemanticDto();
    const base = toWrappedViewModel(report, { privacyMask: false }, semantic, null);
    const partial = toWrappedViewModel(
      report,
      { privacyMask: false },
      semantic,
      sampleNarrativeDto({
        highlights: null,
        call_reports: [
          { call_id: "themes_evolution", status: "success", error: null },
          { call_id: "highlights_polish", status: "fallback", error: "raw stderr boom" },
          { call_id: "persona_closing", status: "success", error: null },
        ],
      }),
    );

    expect(base).not.toBeNull();
    expect(partial).not.toBeNull();
    if (!base || !partial) return;

    // Call 2 失败：debugStory 与 humanMoments 完整回退纯本地确定性文案
    expect(partial.debugStory).toEqual(base.debugStory);
    expect(partial.humanMoments).toEqual(base.humanMoments);
    // Call 1 与 Call 3 仍正常叠加
    expect(partial.themes?.title).toBe("AI 润色后的探索主线");
    expect(partial.persona.title).toBe("冷静秩序架构师");
  });
});
