import type { OverviewDto, ReportDto } from "../types";

export const emptyReportTotals: OverviewDto = {
  total_tokens: 0,
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_creation_tokens: 0,
  reasoning_tokens: 0,
  session_count: 0,
  cost: null,
  cache_savings_usd: null,
  unpriced: false,
  cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
  cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 0 },
  speed_premium_usd: 0,
  speed_tier_unmet: false,
};

const WEEK_DATES = [
  "2026-08-10",
  "2026-08-11",
  "2026-08-12",
  "2026-08-13",
  "2026-08-14",
  "2026-08-15",
  "2026-08-16",
] as const;

export function weekDays(tokensByDate: Record<string, number>) {
  return WEEK_DATES.map((date) => ({ date, total_tokens: tokensByDate[date] ?? 0 }));
}

export function extremeReportDto(overrides: Partial<ReportDto> = {}): ReportDto {
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 80, session_count: 1, cost: null },
    days: weekDays({ "2026-08-12": 80 }),
    sources: [{ name: "claude", pct: 100 }],
    models: ["claude-sonnet-5"],
    insights: [
      { kind: "night_share", night_tokens: 80, total_tokens: 80, pct: 100 },
      { kind: "peak_hours", start_hour: 0, end_hour: 4 },
      { kind: "busiest_day", weekday: 2 },
      {
        kind: "top_session",
        by: "tokens",
        source: "claude",
        session_id: "only",
        project: "/proj/a",
        project_alias: "Project-01",
        cost: null,
        total_tokens: 80,
      },
    ],
    cursor_account: null,
    wrapped: {
      top_projects: [
        {
          name: "/proj/a",
          alias: "Project-01",
          total_tokens: 80,
          session_count: 1,
          share_pct: 100,
          cost: null,
        },
      ],
      rhythm: {
        days: weekDays({ "2026-08-12": 80 }).map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 1 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 0 ? 4 : 0,
        })),
        months: [{ month: "2026-08", total_tokens: 80, active_days: 1 }],
        active_days: 1,
        total_days: 7,
        longest_streak: { days: 1, start_date: "2026-08-12", end_date: "2026-08-12" },
        peak_day: {
          date: "2026-08-12",
          total_tokens: 80,
          session_count: 1,
          top_source: "claude",
          level: 4,
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => (w === 2 && h === 2 ? 80 : 0)),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 2 ? 80 : 0)),
        peak_start_hour: 0,
        peak_end_hour: 4,
        peak_window_tokens: 80,
        peak_window_pct: 100,
        quiet_start_hour: 3,
        quiet_end_hour: 6,
        quiet_window_tokens: 0,
        weekday_total_tokens: 80,
        weekend_total_tokens: 0,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 16,
        weekend_daily_avg: 0,
        weekday_balance: "weekday_heavier",
        chronotype: "night_owl",
      },
      late_night: {
        latest_time: "02:15",
        latest_hour: 2,
        latest_minute: 15,
        calendar_date: "2026-08-12",
        logical_date: "2026-08-11",
        late_night_days: 1,
        late_night_tokens: 80,
        late_night_pct: 100,
        kind: "early_inspiration",
        source: "claude",
        project: "/proj/a",
        project_alias: "Project-01",
      },
      persona: {
        id: "night_architect",
        traits: [
          { kind: "night_owl_ratio", night_pct: 100 },
          { kind: "single_source_loyalty", source: "claude", pct: 100 },
          { kind: "project_focus", project_count: 1, top_project_pct: 100 },
        ],
        active_days: 1,
        total_days: 7,
        longest_streak_days: 1,
        chronotype: "night_owl",
        avg_tokens_per_session: 80,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 1,
        night_pct: 100,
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

export type ExtremeReportCase = {
  id: string;
  label: string;
  dto: ReportDto;
};

/** 与 Rust 组合用例同一组稀疏/极端 DTO，给 reportCopy 与本机目视共用。 */
export const EXTREME_REPORT_CASES: ExtremeReportCase[] = [
  {
    id: "single-night",
    label: "单条凌晨记录（深夜 100% / 单日 / 单来源 / 无费用）",
    dto: extremeReportDto(),
  },
  {
    id: "single-day",
    label: "只有一天有数据（周四两场 / 深夜 0% / 费用为零）",
    dto: extremeReportDto({
      totals: { ...emptyReportTotals, total_tokens: 80, session_count: 2, cost: 0 },
      days: weekDays({ "2026-08-13": 80 }),
      insights: [
        { kind: "night_share", night_tokens: 0, total_tokens: 80, pct: 0 },
        { kind: "peak_hours", start_hour: 13, end_hour: 17 },
        { kind: "busiest_day", weekday: 3 },
        {
          kind: "top_session",
          by: "tokens",
          source: "claude",
          session_id: "thu-b",
          project: "/proj/a",
          cost: 0,
          total_tokens: 50,
        },
      ],
    }),
  },
];
