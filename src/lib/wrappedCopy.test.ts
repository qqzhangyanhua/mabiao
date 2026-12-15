import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import type { ReportDto } from "../types";
import { toPosterViewModel } from "./reportCopy";
import { emptyReportTotals, weekDays } from "./reportExtremeFixtures";
import { personaCopy, personaTraitCopy, toWrappedViewModel } from "./wrappedCopy";

function sampleWrappedReport(overrides: Partial<ReportDto> = {}): ReportDto {
  return {
    period_kind: "year",
    offset: 0,
    is_in_progress: true,
    start_date: "2026-01-01",
    end_date: "2026-08-19",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 12_500_000, session_count: 42, cost: 38.4 },
    days: weekDays({ "2026-08-12": 6_000_000, "2026-08-14": 6_500_000 }),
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
      persona: {
        id: "night_architect",
        traits: [
          { kind: "night_owl_ratio", night_pct: 28 },
          { kind: "source_diversity", source_count: 2, top_source: "claude", top_source_pct: 65 },
          { kind: "project_focus", project_count: 2, top_project_pct: 64 },
        ],
        active_days: 2,
        total_days: 7,
        avg_tokens_per_session: 297_619,
        cache_hit_pct: 82,
        source_count: 2,
        project_count: 2,
        night_pct: 28,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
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
            persona: null,
            cards_manifest: [
              { id: "cover", enabled: false },
              { id: "overview", enabled: false },
              { id: "persona", enabled: false },
            ],
          },
        }),
      ),
    ).toBeNull();
  });

  it("maps bilingual copy, active sources, in-progress badge, and isolated Cursor account partition", () => {
    const dto = sampleWrappedReport();
    const zhVm = toWrappedViewModel(dto);
    expect(zhVm).not.toBeNull();
    expect(zhVm?.enabledCards).toEqual(["cover", "overview", "persona"]);
    expect(zhVm?.inProgressLabel).toBe("截至 2026-08-19（进行中）");
    expect(zhVm?.cover.title).toBe("2026 年度 AI 编程回顾");
    expect(zhVm?.cover.sources.map((s) => s.slug)).toEqual(["claude", "codex"]);
    expect(zhVm?.overview.projects.map((p) => p.label)).toEqual([
      "secret-core-api",
      "billing-engine",
    ]);
    expect(zhVm?.overview.cursorAccount?.tokensLabel).toBe("900K");
    expect(zhVm?.overview.cursorAccount?.note).toContain("不并入");
    expect(zhVm?.persona.title).toBe("深夜架构师");
    expect(zhVm?.persona.traits).toHaveLength(3);
    expect(zhVm?.persona.footerTag).toContain("secret-core-api");

    setActiveLocale("en");
    const enVm = toWrappedViewModel(dto);
    expect(enVm?.inProgressLabel).toBe("Through 2026-08-19 (In progress)");
    expect(enVm?.cover.title).toBe("2026 Year in AI Coding");
    expect(enVm?.persona.title).toBe("Night Architect");
    expect(enVm?.persona.traits[0]).toContain("28%");
  });

  it("eliminates every real project name from both Story Deck 3 cards and Classic 8 posters when privacyMask is enabled", () => {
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
    expect(maskedWrapped?.persona.footerTag).toBe("头号项目 · Project-01");

    const topSessionStat = maskedClassic?.stats.find((s) => s.kind === "top_session");
    expect(topSessionStat?.project).toBe("Project-01");
    expect(topSessionStat?.value).toBe("$12.80 · Project-01");
  });

  it("never falls back to real project name when project_alias is missing under privacyMask", () => {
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
    });
    const masked = toPosterViewModel(dto, { privacyMask: true });
    expect(JSON.stringify(masked)).not.toContain("top-secret");
    const topSession = masked?.stats.find((stat) => stat.kind === "top_session");
    expect(topSession?.project).toBeNull();
    expect(topSession?.value).toBe("$5.00");
  });

  it("maps every persona ID and trait variant in both Chinese and English", () => {
    const ids = [
      "night_architect",
      "polyglot_orchestrator",
      "deep_diver",
      "cache_alchemist",
      "sprint_builder",
      "focused_craftsman",
    ] as const;
    const traits = [
      { kind: "active_cadence", active_days: 6, total_days: 7 },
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
      for (const trait of traits) {
        expect(personaTraitCopy(trait).length).toBeGreaterThan(0);
      }
    }
  });
});
