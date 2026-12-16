import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { renderWrappedCardSvg, renderWrappedLongPosterSvg } from "../report/wrapped/svg";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import { toWrappedViewModel } from "./wrappedCopy";
import { buildVocabularyViewModel, semanticCoverageHint } from "./wrappedVocabularyCopy";
import type { ReportDto, ReportSemanticDto } from "../types";

function sampleSemantic(overrides: Partial<ReportSemanticDto> = {}): ReportSemanticDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    analyzer_version: 2,
    from_cache: false,
    coverage: {
      total_sessions: 12,
      ready_sessions: 10,
      sampled_sessions: 10,
      unready_sessions: 2,
      excluded_generated_sessions: 1,
      bodyless_sources: ["aider"],
      bodyless_source_count: 1,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 45,
        kept_user_turns: 32,
        filtered_slash_commands: 5,
        filtered_template_turns: 2,
        filtered_mechanical_turns: 6,
      },
    },
    top_tools: [{ name: { baseline: "Read", privacy: "Read" }, count: 18, session_count: 8 }],
    vocabulary: {
      top_terms: [
        {
          key: "rust",
          text: { baseline: "Rust", privacy: "Rust" },
          count: 14,
          session_count: 7,
          weight_tier: 3,
        },
        {
          key: "apollo",
          text: { baseline: "apollo", privacy: "Project-01" },
          count: 9,
          session_count: 5,
          weight_tier: 2,
        },
        {
          key: "sqlite",
          text: { baseline: "SQLite", privacy: "SQLite" },
          count: 6,
          session_count: 4,
          weight_tier: 1,
        },
      ],
      catchphrases: [
        {
          id: "zh_help_look",
          text: { baseline: "帮我看看", privacy: "帮我看看" },
          count: 8,
          session_count: 5,
        },
      ],
      ai_catchphrases: [
        {
          id: "ai_zh_ok_i_will",
          text: { baseline: "好的，我来", privacy: "好的，我来" },
          count: 11,
          session_count: 6,
        },
      ],
      frequent_prompts: [
        {
          text: { baseline: "继续", privacy: "继续" },
          kind: "nudge",
          count: 19,
          session_count: 8,
        },
        {
          text: { baseline: "优化 apollo 样式", privacy: "优化 Project-01 样式" },
          kind: "phrase",
          count: 4,
          session_count: 3,
        },
      ],
      slash_commands: [
        {
          command: { baseline: "/commit", privacy: "/commit" },
          count: 9,
          session_count: 5,
        },
      ],
      dialogue_habits: {
        total_user_turns: 45,
        assistant_turn_count: 42,
        nudge_turn_count: 12,
        nudge_pct: 27,
        slash_command_count: 5,
        longest_session_turns: 18,
      },
      languages: [
        { name: "Rust", count: 14, session_count: 7, share_pct: 60 },
        { name: "TypeScript", count: 9, session_count: 5, share_pct: 40 },
      ],
      prompt_style: {
        id: "curious_explorer",
        avg_prompt_chars: 74,
        median_prompt_chars: 62,
        question_pct: 52,
        polite_pct: 35,
        code_block_pct: 12,
        kept_turn_count: 32,
        avg_turns_per_session: 3.2,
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
      sampled_sessions: 10,
      top_terms: ["Rust", "Project-01", "SQLite"],
      catchphrases: ["帮我看看"],
      languages: ["Rust", "TypeScript"],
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
    ...overrides,
  };
}

function minimalReportDto(): ReportDto {
  const days = weekDays({ "2026-08-12": 200_000 });
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 200_000, session_count: 4 },
    days,
    sources: [{ name: "claude", pct: 100 }],
    models: ["claude-sonnet-5"],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [],
      rhythm: null,
      circadian: null,
      late_night: null,
      persona: {
        id: "focused_craftsman",
        traits: [],
        active_days: 1,
        total_days: 7,
        longest_streak_days: 1,
        chronotype: "daylight_builder",
        avg_tokens_per_session: 50_000,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 1,
        night_pct: 0,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
  };
}

describe("wrappedVocabularyCopy", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("keeps annual intent counts and user phrasing alongside the optional AI note", () => {
    const report: ReportDto = { ...minimalReportDto(), period_kind: "year" };
    const semantic = sampleSemantic();
    semantic.distilled_pack.annual_dialogue = {
      sessions: 10,
      user_turns: 32,
      avg_prompt_chars: 74,
      question_pct: 52,
      polite_pct: 35,
      longest_session_turns: 14,
      recurring_phrase: { label: "帮我看看", sessions: 5, turns: 8 },
      top_intents: [{ intent: "review", sessions: 5 }, { intent: "verify", sessions: 3 }],
    };
    const base = toWrappedViewModel(report, { privacyMask: true }, semantic)!;
    expect(base.persona.traits).toContain("追问探索型 · 问句占 52%");
    expect(base.persona.traits).toContain("「帮我看看」这类说法 · 5/10 场会话");
    expect(base.persona.traits.join(" ")).not.toContain("好的，我来");
    expect(base.vocabulary?.intentSummary).toBe("检查与确认 5 场 · 补测或跑测试 3 场");
    expect(base.vocabulary?.terms).toEqual([]);
    const note = "你常请 AI 先看一眼，再让它跑测试。";
    const withNote = (language_habits: string) =>
      toWrappedViewModel(report, { privacyMask: true }, semantic, {
        period_key: semantic.period_key,
        start_date: report.start_date,
        end_date: report.end_date,
        distilled_fingerprint: semantic.distilled_fingerprint,
        engine_id: "codex",
        model: "",
        language: "zh-CN",
        from_cache: false,
        themes: null,
        highlights: null,
        persona: { title: "验收官", description: "注重验证", traits: ["核对细节"], closing_quote: "", language_habits },
        call_reports: [],
        actual_input_tokens: 0,
        actual_output_tokens: 0,
        actual_cost: null,
        actual_unpriced: true,
        created_at: "2026-08-16T00:00:00Z",
      })!;
    const enhanced = withNote(note);
    expect(enhanced.persona.traits.slice(0, 2)).toEqual(base.persona.traits);
    expect(enhanced.vocabulary?.promptStyle.description).toBe(note);
    expect(withNote("你说了 999 次").vocabulary).toEqual(base.vocabulary);
    for (const svg of [
      renderWrappedCardSvg(enhanced, "vocabulary", "wrapped-midnight"),
      renderWrappedLongPosterSvg(enhanced, "wrapped-midnight"),
    ]) {
      expect(svg).toContain(note);
      expect(svg).toContain("检查与确认 5 场");
      expect(svg).not.toContain("高频技术词");
      expect(svg).not.toContain("apollo");
    }
    setActiveLocale("en");
    const en = toWrappedViewModel(report, {}, semantic)!;
    expect(en.vocabulary?.intentSummary).toBe("Review in 5 chats · Test changes in 3 chats");
    expect(en.persona.traits).toContain("Curious Explorer · 52% questions");
  });

  it("maps bilingual vocabulary view model and switches privacy fields without leaks", () => {
    const semantic = sampleSemantic();
    const zhVm = buildVocabularyViewModel(semantic, false);
    expect(zhVm).not.toBeNull();
    expect(zhVm?.title).toBe("高频词与口头禅");
    expect(zhVm?.promptStyle.title).toBe("追问探索型");
    expect(zhVm?.terms[1]?.label).toBe("apollo");
    expect(zhVm?.terms[0]?.detailLabel).toBe("提及 14 次 · 跨 7 场会话");
    expect(zhVm?.filteredNote).toContain("13");

    const maskedVm = buildVocabularyViewModel(semantic, true);
    expect(maskedVm?.terms[1]?.label).toBe("Project-01");
    expect(maskedVm?.terms.some((term) => term.label.includes("apollo"))).toBe(false);
    expect(maskedVm?.aiCatchphrases[0]?.label).toBe("好的，我来");
    expect(maskedVm?.frequentPrompts[0]?.label).toBe("继续");
    expect(maskedVm?.frequentPrompts[1]?.label).toBe("优化 Project-01 样式");
    expect(maskedVm?.slashCommands[0]?.command).toBe("/commit");
    expect(maskedVm?.dialogueHabits?.longestSessionTurns).toBe(18);
    expect(maskedVm?.promptStyle.kpis[2]?.value).toBe("18 轮");

    setActiveLocale("en");
    const enVm = buildVocabularyViewModel(semantic, true);
    expect(enVm?.title).toBe("Vocabulary & Catchphrases");
    expect(enVm?.promptStyle.title).toBe("Curious Explorer");
    expect(enVm?.terms[0]?.detailLabel).toBe("14 mentions · across 7 sessions");
    expect(enVm?.terms[1]?.label).toBe("Project-01");
    expect(enVm?.promptStyle.kpis[2]?.value).toBe("18 turns");
  });

  it("hides vocabulary card cleanly when manifest disables it or sample is insufficient", () => {
    expect(buildVocabularyViewModel(null, false)).toBeNull();
    expect(
      buildVocabularyViewModel(
        sampleSemantic({
          vocabulary: null,
          cards_manifest: [{ id: "vocabulary", enabled: false }],
        }),
        false,
      ),
    ).toBeNull();

    const wrappedWithout = toWrappedViewModel(minimalReportDto(), {}, null);
    expect(wrappedWithout?.enabledCards).toEqual(["cover", "overview", "persona"]);
    expect(wrappedWithout?.vocabulary).toBeNull();

    const wrappedWith = toWrappedViewModel(minimalReportDto(), {}, sampleSemantic());
    expect(wrappedWith?.enabledCards).toEqual(["cover", "overview", "vocabulary", "persona"]);
    expect(wrappedWith?.vocabulary).not.toBeNull();
  });

  it("builds non-blocking coverage hints for sampled, unready, bodyless, and empty periods", () => {
    const hint = semanticCoverageHint(sampleSemantic());
    expect(hint).toContain("2 场会话尚未完成正文索引");
    expect(hint).toContain("Aider");

    const sampledEmpty = sampleSemantic({
      vocabulary: null,
      cards_manifest: [{ id: "vocabulary", enabled: false }],
      coverage: {
        ...sampleSemantic().coverage,
        ready_sessions: 3200,
        sampled_sessions: 3000,
        unready_sessions: 0,
        bodyless_sources: [],
        bodyless_source_count: 0,
        is_sampled: true,
      },
    });
    const sampledHint = semanticCoverageHint(sampledEmpty);
    expect(sampledHint).toContain("3200");
    expect(sampledHint).toContain("3000");
    expect(sampledHint).toContain("已自动隐藏高频词卡片");

    setActiveLocale("en");
    expect(semanticCoverageHint(sampledEmpty)).toContain("Stratified sample of 3000 from 3200");
  });
});
