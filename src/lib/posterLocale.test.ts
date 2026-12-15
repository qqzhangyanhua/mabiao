import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { emptyReportTotals, EXTREME_REPORT_CASES, extremeReportDto, weekDays } from "./reportExtremeFixtures";
import { toPosterViewModel } from "./reportCopy";
import { toWorkNotesPosterViewModel } from "./workNotesPoster";
import type { WorkNotesDto } from "../types";

const HAN = /[\u4e00-\u9fff]/;

function notes(overrides: Partial<WorkNotesDto> = {}): WorkNotesDto {
  return {
    range_kind: "this_week",
    start_date: "2026-08-17",
    end_date: "2026-08-19",
    has_data: true,
    skipped_sparse: 0,
    session_count: 12,
    project_count: 4,
    active_days: 5,
    total_tokens: 1_250_000,
    headline: "把会话目录收成一张能发出去的图",
    entries: [{ title: "纪要海报", detail: "条目随内容撑高。", project: "statistics" }],
    closing: "下周把分享入口也接上。",
    extra_instructions: "",
    failed_count: 0,
    failures: [],
    actual_input_tokens: 0,
    actual_output_tokens: 0,
    actual_cost: null,
    actual_unpriced: true,
    ...overrides,
  };
}

describe("poster copy in English", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("keeps extreme report posters in English, including huge and tiny token counts", () => {
    setActiveLocale("en");
    for (const item of EXTREME_REPORT_CASES) {
      const poster = toPosterViewModel(item.dto);
      expect(poster, item.id).not.toBeNull();
      if (!poster) continue;
      expect(poster.kicker).toBe("Mabiao · Weekly");
      expect(poster.rangeLabel).toBe("Aug 10 – Aug 16, 2026");
      expect(poster.totalUnit).toBe("Tokens this week");
      expect(poster.days.map((day) => day.label)).toEqual(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
      const chrome = [
        poster.kicker,
        poster.rangeLabel,
        poster.totalUnit,
        ...poster.comments,
        ...poster.stats.flatMap((stat) => [stat.label, stat.kind === "models" ? "" : stat.value]),
      ].join("\n");
      expect(chrome, item.id).not.toMatch(HAN);
    }

    const single = toPosterViewModel(extremeReportDto());
    expect(single?.comments).toEqual([
      "You used 80 tokens this week.",
      "Every token in this period was used after midnight.",
      "The busiest hours were 00:00 to 04:00.",
    ]);
    expect(single?.stats.map((stat) => stat.label)).toEqual([
      "Busiest day",
      "Model",
      "Largest session",
    ]);
    expect(single?.stats[0]?.value).toBe("Wednesday");
    expect(single?.stats[2]?.value).toBe("80 tokens · a");

    const quiet = toPosterViewModel(
      extremeReportDto({
        insights: [
          { kind: "night_share", night_tokens: 0, total_tokens: 80, pct: 0 },
          { kind: "peak_hours", start_hour: 13, end_hour: 17 },
          { kind: "busiest_day", weekday: 3 },
          {
            kind: "top_session",
            by: "cost",
            source: "claude",
            session_id: "thu-b",
            project: "/proj/a",
            cost: 1.5,
            total_tokens: 50,
          },
        ],
      }),
    );
    expect(quiet?.comments[1]).toBe("No tokens were used after midnight in this period.");
    expect(quiet?.stats.find((stat) => stat.kind === "top_session")?.label).toBe("Most expensive session");

    const huge = toPosterViewModel(
      extremeReportDto({
        totals: { ...emptyReportTotals, total_tokens: 2_000_000_000, session_count: 1, cost: null },
        days: weekDays({ "2026-08-12": 2_000_000_000 }),
      }),
    );
    expect(huge?.totalTokensLabel).toBe("2B");
    expect(huge?.comments[0]).toBe("You used 2B tokens this week.");

    const mid = toPosterViewModel(
      extremeReportDto({
        totals: { ...emptyReportTotals, total_tokens: 1500, session_count: 1, cost: null },
        days: weekDays({ "2026-08-12": 1500 }),
      }),
    );
    expect(mid?.totalTokensLabel).toBe("1.5K");
    expect(mid?.comments[0]).toBe("You used 1.5K tokens this week.");

    const yearly = toPosterViewModel(
      extremeReportDto({
        period_kind: "year",
        is_in_progress: true,
        start_date: "2026-01-01",
        end_date: "2026-08-19",
        totals: { ...emptyReportTotals, total_tokens: 2_500_000, session_count: 10, cost: null },
        days: [
          { date: "2026-01-02", total_tokens: 500_000 },
          { date: "2026-08-19", total_tokens: 2_000_000 },
        ],
      }),
    );
    expect(yearly).not.toBeNull();
    expect(yearly?.kicker).toBe("Mabiao · Yearly");
    expect(yearly?.rangeLabel).toBe("Jan 1 – Aug 19, 2026 · Through 2026-08-19 (In progress)");
    expect(yearly?.totalUnit).toBe("Tokens this year");
    expect(yearly?.barsTitle).toBe("Monthly pace");
    expect(yearly?.comments[0]).toBe("You used 2.5M tokens this year.");
    expect(yearly?.days.map((d) => d.label)).toEqual([
      "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]);
    expect([yearly?.kicker, yearly?.rangeLabel, yearly?.totalUnit, yearly?.barsTitle, ...(yearly?.comments ?? [])].join("\n")).not.toMatch(HAN);
  });

  it("translates work-notes chrome and leaves the model text alone", () => {
    setActiveLocale("en");
    const poster = toWorkNotesPosterViewModel(notes({ skipped_sparse: 3 }));
    expect(poster?.kicker).toBe("Mabiao · This week");
    expect(poster?.rangeLabel).toBe("Aug 17 – Aug 19, 2026");
    expect(poster?.headline).toBe("把会话目录收成一张能发出去的图");
    expect(poster?.metrics.find((metric) => metric.id === "tokens")).toEqual({
      id: "tokens",
      label: "Tokens this week",
      value: "1.25M",
    });
    expect(poster?.skippedLabel).toBe("Skipped 3 sparse sessions");
    expect(poster?.metrics.map((metric) => metric.label)).toEqual([
      "Sessions",
      "Projects",
      "Active days",
      "Tokens this week",
    ]);
  });
});
