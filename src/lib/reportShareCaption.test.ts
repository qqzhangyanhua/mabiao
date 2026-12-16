import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import { buildReportShareCaption } from "./reportShareCaption";
import { toWrappedViewModel } from "./wrappedCopy";
import type { ReportDto, ReportSemanticDto } from "../types";

function sampleDto(): ReportDto {
  const days = weekDays({ "2026-08-12": 1_200_000, "2026-08-13": 800_000 });
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 2_000_000, session_count: 6, cost: 4.25 },
    days,
    sources: [{ name: "claude", pct: 100 }],
    models: ["http://10.0.0.8:8000/private-sonnet"],
    insights: [],
    cursor_account: null,
    wrapped: {
      models: [{ baseline: "http://10.0.0.8:8000/private-sonnet", privacy: "[URL]" }],
      top_projects: [
        {
          name: "/Users/dev/secret-repo",
          alias: "Project-01",
          total_tokens: 2_000_000,
          session_count: 6,
          share_pct: 100,
          cost: 4.25,
        },
      ],
      rhythm: {
        days: days.map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 3 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 0 ? 3 : 0,
        })),
        months: [{ month: "2026-08", total_tokens: 2_000_000, active_days: 2 }],
        active_days: 2,
        total_days: 7,
        longest_streak: { days: 2, start_date: "2026-08-12", end_date: "2026-08-13" },
        peak_day: null,
      },
      circadian: null,
      late_night: {
        latest_time: "03:18",
        latest_hour: 3,
        latest_minute: 18,
        calendar_date: "2026-08-13",
        logical_date: "2026-08-12",
        late_night_days: 1,
        late_night_tokens: 400_000,
        late_night_pct: 20,
        kind: "deep_grind",
        source: "claude",
        project: "/Users/dev/secret-repo",
        project_alias: "Project-01",
      },
      persona: {
        id: "night_architect",
        traits: [],
        active_days: 2,
        total_days: 7,
        longest_streak_days: 2,
        chronotype: "night_owl",
        avg_tokens_per_session: 333_333,
        cache_hit_pct: 72,
        source_count: 1,
        project_count: 1,
        night_pct: 20,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "rhythm", enabled: true },
        { id: "late_night", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
  };
}

function sampleSemantic(): ReportSemanticDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    analyzer_version: 2,
    from_cache: true,
    coverage: {
      total_sessions: 6,
      ready_sessions: 6,
      sampled_sessions: 6,
      unready_sessions: 0,
      excluded_generated_sessions: 0,
      bodyless_sources: [],
      bodyless_source_count: 0,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 12,
        kept_user_turns: 12,
        filtered_slash_commands: 0,
        filtered_template_turns: 0,
        filtered_mechanical_turns: 0,
      },
    },
    top_tools: [],
    vocabulary: {
      top_terms: [
        { key: "rust", text: { baseline: "Rust", privacy: "Rust" }, count: 8, session_count: 4, weight_tier: 3 },
      ],
      catchphrases: [
        {
          id: "c1",
          text: { baseline: "帮我看下 secret-repo", privacy: "帮我看下 Project-01" },
          count: 5,
          session_count: 3,
        },
      ],
      languages: [{ name: "Rust", count: 8, session_count: 4, share_pct: 100 }],
      prompt_style: {
        id: "concise_commander",
        avg_prompt_chars: 38,
        median_prompt_chars: 32,
        question_pct: 20,
        polite_pct: 10,
        code_block_pct: 15,
        kept_turn_count: 12,
        avg_turns_per_session: 2,
      },
    },
    themes: null,
    debug_story: null,
    human_moments: null,
    distilled_fingerprint: "a".repeat(64),
    distilled_pack: {
      period_key: "week:2026-08-10:2026-08-16",
      start_date: "2026-08-10",
      end_date: "2026-08-16",
      sampled_sessions: 6,
      top_terms: ["Rust"],
      catchphrases: ["帮我看下 Project-01"],
      languages: ["Rust"],
      prompt_style: "concise_commander",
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
}

describe("buildReportShareCaption", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("returns null when period has no data", () => {
    const empty = { ...sampleDto(), has_data: false };
    expect(
      buildReportShareCaption(empty, null, { privacyMask: false, hideCost: false }),
    ).toBeNull();
  });

  it("builds a rich zh-CN social caption and respects hideCost, privacyMask, statsOnly, and signature", () => {
    const dto = sampleDto();
    const semantic = sampleSemantic();

    const fullWrapped = toWrappedViewModel(dto, { privacyMask: false, hideCost: false }, semantic)!;
    const full = buildReportShareCaption(dto, fullWrapped, {
      privacyMask: false,
      hideCost: false,
      signature: "@yanhua",
    })!;
    expect(full).toContain("本周 AI 编程回顾");
    expect(full).toContain("2M tokens");
    expect(full).toContain("≈ 相当于");
    expect(full).toContain("$4.25");
    expect(full).toContain("深夜架构师");
    expect(full).toContain("最晚时刻 03:18");
    expect(full).toContain("高频口头禅「帮我看下 secret-repo」");
    expect(full).toContain("@yanhua");
    expect(full).toContain("https://mabiao.dev/");
    expect(full).not.toContain("/Users/dev/secret-repo");

    // 隐私打码 + 隐藏费用：去除金额并脱敏私有模型名与口头禅
    const maskedWrapped = toWrappedViewModel(dto, { privacyMask: true, hideCost: true }, semantic)!;
    const masked = buildReportShareCaption(dto, maskedWrapped, {
      privacyMask: true,
      hideCost: true,
    })!;
    expect(masked).not.toContain("$4.25");
    expect(masked).not.toContain("10.0.0.8");
    expect(masked).not.toContain("secret-repo");
    expect(masked).toContain("[URL]");
    expect(masked).toContain("帮我看下 Project-01");
    expect(masked).not.toContain("@yanhua");

    // 只分享统计：隐藏费用、模型与对话口头禅
    const statsOnly = buildReportShareCaption(dto, fullWrapped, {
      privacyMask: false,
      hideCost: false,
      statsOnly: true,
    })!;
    expect(statsOnly).not.toContain("$4.25");
    expect(statsOnly).not.toContain("private-sonnet");
    expect(statsOnly).not.toContain("高频口头禅");
    expect(statsOnly).toContain("主力工具：Claude Code（100%）");
  });

  it("produces clean English copy with zero Han characters", () => {
    setActiveLocale("en");
    const dto = sampleDto();
    const wrapped = toWrappedViewModel(dto, { privacyMask: true, hideCost: true })!;
    const caption = buildReportShareCaption(dto, wrapped, {
      privacyMask: true,
      hideCost: true,
      signature: "@alice",
    })!;
    expect(caption).toContain("Weekly AI Coding Recap");
    expect(caption).toContain("#Mabiao #AICoding · @alice · https://mabiao.dev/");
    expect(caption).not.toMatch(/[\u4e00-\u9fff]/);
  });
});
