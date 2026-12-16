import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../../i18n/runtime";
import { emptyReportTotals, weekDays } from "../../lib/reportExtremeFixtures";
import { toWrappedViewModel } from "../../lib/wrappedCopy";
import { compactLongExcluded, filterLongPosterViewModel } from "../../lib/wrappedLongSections";
import type { ReportDto, ReportPeriodKind, ReportRhythmDay } from "../../types";
import { renderWrappedLongPosterSvg } from "./svg";
import { WrappedLongPoster } from "./WrappedLongPoster";

function buildRhythmDays(startDate: string, count: number): ReportRhythmDay[] {
  const start = new Date(`${startDate}T00:00:00`);
  return Array.from({ length: count }, (_, idx) => {
    const d = new Date(start);
    d.setDate(start.getDate() + idx);
    const yyyy = d.getFullYear();
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const dd = String(d.getDate()).padStart(2, "0");
    const active = idx % 3 === 0;
    return {
      date: `${yyyy}-${mm}-${dd}`,
      total_tokens: active ? 400_000 : 0,
      session_count: active ? 2 : 0,
      top_source: active ? "claude" : null,
      level: active ? 3 : 0,
    };
  });
}

function makeDto(options: {
  kind: ReportPeriodKind;
  startDate: string;
  endDate: string;
  dayCount: number;
  inProgress?: boolean;
  includeLateNight?: boolean;
  includeCursor?: boolean;
}): ReportDto {
  const rhythmDays = buildRhythmDays(options.startDate, options.dayCount);
  const days =
    options.kind === "week"
      ? weekDays({ [options.startDate]: 1_200_000 })
      : rhythmDays.map((d) => ({ date: d.date, total_tokens: d.total_tokens }));
  return {
    period_kind: options.kind,
    offset: 0,
    is_in_progress: options.inProgress ?? false,
    start_date: options.startDate,
    end_date: options.endDate,
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 2_400_000, session_count: 8, cost: 4.8 },
    days,
    sources: [
      { name: "claude", pct: 75 },
      { name: "codex", pct: 25 },
    ],
    models: ["claude-sonnet-5", "gpt-5"],
    insights: [],
    cursor_account:
      options.includeCursor === false
        ? null
        : {
            total_tokens: 600_000,
            event_count: 6,
            cost: 1.8,
            models: ["gpt-5"],
          },
    wrapped: {
      top_projects: [
        {
          name: "/proj/secret-mabiao",
          alias: "Project-01",
          total_tokens: 1_800_000,
          session_count: 6,
          share_pct: 75,
          cost: 3.6,
        },
      ],
      rhythm: {
        days: rhythmDays,
        months: [{ month: options.startDate.slice(0, 7), total_tokens: 2_400_000, active_days: 5 }],
        active_days: 5,
        total_days: options.dayCount,
        longest_streak: {
          days: 3,
          start_date: options.startDate,
          end_date: options.endDate,
        },
        peak_day: rhythmDays[0] ?? null,
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => (w === 1 && h === 22 ? 2_400_000 : 0)),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 22 ? 2_400_000 : 0)),
        peak_start_hour: 20,
        peak_end_hour: 24,
        peak_window_tokens: 2_400_000,
        peak_window_pct: 100,
        quiet_start_hour: 5,
        quiet_end_hour: 8,
        quiet_window_tokens: 0,
        weekday_total_tokens: 2_000_000,
        weekend_total_tokens: 400_000,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 400_000,
        weekend_daily_avg: 200_000,
        weekday_balance: "weekday_heavier",
        chronotype: "night_owl",
      },
      late_night: options.includeLateNight
        ? {
            latest_time: "03:42",
            latest_hour: 3,
            latest_minute: 42,
            calendar_date: "2026-08-12",
            logical_date: "2026-08-11",
            late_night_days: 2,
            late_night_tokens: 320_000,
            late_night_pct: 13,
            kind: "deep_grind",
            source: "claude",
            project: "/proj/secret-mabiao",
            project_alias: "Project-01",
          }
        : null,
      persona: {
        id: "night_architect",
        traits: [
          { kind: "active_cadence", active_days: 5, total_days: options.dayCount },
          { kind: "longest_streak", days: 3 },
          { kind: "peak_focus_window", start_hour: 20, end_hour: 24 },
        ],
        active_days: 5,
        total_days: options.dayCount,
        longest_streak_days: 3,
        chronotype: "night_owl",
        avg_tokens_per_session: 300_000,
        cache_hit_pct: null,
        source_count: 2,
        project_count: 1,
        night_pct: 25,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "rhythm", enabled: true },
        { id: "circadian", enabled: true },
        { id: "late_night", enabled: Boolean(options.includeLateNight) },
        { id: "persona", enabled: true },
      ],
    },
  };
}

describe("WrappedLongPoster", () => {
  afterEach(() => {
    cleanup();
    setActiveLocale("zh-CN");
  });

  it("renders all available yearly sections including in-progress badge, persona with 3 traits, heatmap, circadian, late_night, Cursor partition, and reserved slots", () => {
    const dto = makeDto({
      kind: "year",
      startDate: "2026-01-01",
      endDate: "2026-08-19",
      dayCount: 120,
      inProgress: true,
      includeLateNight: true,
      includeCursor: true,
    });
    const vm = toWrappedViewModel(dto);
    expect(vm).not.toBeNull();

    render(
      <WrappedLongPoster
        data={vm!}
        skinId="wrapped-midnight"
        slots={{
          vocabulary: <div data-testid="vocab-slot">TypeScript · Rust</div>,
          highlights: <div data-testid="highlights-slot">Debug Story Slot</div>,
        }}
      />,
    );

    const root = document.querySelector("[data-wrapped-long-poster]");
    expect(root?.getAttribute("data-wrapped-skin")).toBe("wrapped-midnight");
    expect(screen.getByText("2026 年度 AI 编程回顾")).toBeTruthy();
    expect(screen.getByText(/截至 2026-08-19（进行中）/)).toBeTruthy();
    expect(screen.getByText("深夜架构师")).toBeTruthy();
    expect(document.querySelectorAll('[data-long-section="persona"] .wc-trait')).toHaveLength(3);
    expect(document.querySelector('[data-long-section="rhythm"] [data-heatmap-mode]')).toBeTruthy();
    expect(screen.getByRole("img", { name: "24 小时径向生物钟图" })).toBeTruthy();
    expect(screen.getByText("03:42")).toBeTruthy();
    expect(screen.getByText("Cursor 账号用量")).toBeTruthy();
    expect(screen.getByText(/云端账号，不并入上方本机总量/)).toBeTruthy();
    expect(screen.getByTestId("vocab-slot")).toBeTruthy();
    expect(screen.getByTestId("highlights-slot")).toBeTruthy();
  });

  it("adapts across week, month, and custom periods and omits absent optional sections and slots", () => {
    const cases: {
      kind: ReportPeriodKind;
      startDate: string;
      endDate: string;
      dayCount: number;
      expectedLayout: string;
    }[] = [
      { kind: "week", startDate: "2026-08-10", endDate: "2026-08-16", dayCount: 7, expectedLayout: "week" },
      { kind: "month", startDate: "2026-07-01", endDate: "2026-07-31", dayCount: 31, expectedLayout: "month" },
      { kind: "custom", startDate: "2026-08-01", endDate: "2026-08-10", dayCount: 10, expectedLayout: "custom_bars" },
      { kind: "custom", startDate: "2026-06-01", endDate: "2026-07-05", dayCount: 35, expectedLayout: "custom_calendar" },
      { kind: "custom", startDate: "2026-05-01", endDate: "2026-08-01", dayCount: 93, expectedLayout: "custom_heatmap" },
    ];

    for (const c of cases) {
      cleanup();
      const dto = makeDto({
        kind: c.kind,
        startDate: c.startDate,
        endDate: c.endDate,
        dayCount: c.dayCount,
        includeLateNight: false,
        includeCursor: false,
      });
      const vm = toWrappedViewModel(dto);
      render(<WrappedLongPoster data={vm!} skinId="wrapped-terminal" />);

      expect(
        document.querySelector("[data-rhythm-layout]")?.getAttribute("data-rhythm-layout"),
      ).toBe(c.expectedLayout);
      expect(document.querySelector('[data-long-section="late_night"]')).toBeNull();
      expect(document.querySelector('[data-long-section="cursor_account"]')).toBeNull();
      expect(document.querySelector("[data-long-slot]")).toBeNull();
    }
  });

  it("enforces privacy mask with zero project-name leakage and supports English locale", () => {
    setActiveLocale("en");
    const dto = makeDto({
      kind: "month",
      startDate: "2026-07-01",
      endDate: "2026-07-31",
      dayCount: 31,
      includeLateNight: true,
      includeCursor: true,
    });
    const vm = toWrappedViewModel(dto, { privacyMask: true });
    render(<WrappedLongPoster data={vm!} skinId="wrapped-editorial" />);

    expect(screen.getByText("Monthly AI Coding Recap")).toBeTruthy();
    expect(screen.getByText("Night Architect")).toBeTruthy();
    expect(screen.getByText("Cursor account usage")).toBeTruthy();
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getAllByText("Project-01").length).toBeGreaterThanOrEqual(2);
  });

  it("filters excluded sections identically across DOM and SVG while keeping cover, analogy, brand footer, and signature", () => {
    const dto = makeDto({
      kind: "week",
      startDate: "2026-08-10",
      endDate: "2026-08-16",
      dayCount: 7,
      includeLateNight: true,
      includeCursor: true,
    });
    const vm = toWrappedViewModel(dto, { privacyMask: false, signature: "@builder" })!;
    const compactExcluded = compactLongExcluded(vm.enabledCards);
    expect(compactExcluded).toEqual(["circadian"]);

    const filtered = filterLongPosterViewModel(vm, ["circadian", "late_night", "cover"]);
    expect(filtered.enabledCards).toContain("cover");
    expect(filtered.enabledCards).not.toContain("circadian");
    expect(filtered.enabledCards).not.toContain("late_night");

    render(<WrappedLongPoster data={filtered} skinId="wrapped-midnight" />);
    expect(document.querySelector('[data-long-section="cover"]')).toBeTruthy();
    expect(document.querySelector('[data-long-section="circadian"]')).toBeNull();
    expect(document.querySelector('[data-long-section="late_night"]')).toBeNull();
    expect(screen.getByText(/≈ 相当于/)).toBeTruthy();
    expect(document.querySelector(".wc-head")?.textContent).toContain("https://mabiao.dev");
    expect(document.querySelector(".wc-head")?.textContent).toContain("@builder");
    expect(document.querySelector(".wc-foot")?.textContent).not.toContain("mabiao.dev");
    expect(document.querySelector(".wc-foot")?.textContent).not.toContain("@builder");
    expect(screen.getByText("@builder")).toBeTruthy();

    const svg = renderWrappedLongPosterSvg(filtered, "wrapped-midnight");
    expect(svg).toContain("https://mabiao.dev");
    expect(svg).toContain("@builder");
    expect(svg).toContain("≈ 相当于");
    expect(svg).not.toContain("24 小时生物钟");
    expect(svg).not.toContain("03:42");
  });
});
