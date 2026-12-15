import { BRAND_BY_SLUG, BRAND_CHART_COLORS } from "../generated/displayIdentity";
import { activeLocale, t } from "../i18n/runtime";
import type {
  ReportChronotypeId,
  ReportCircadian,
  ReportDto,
  ReportLateNight,
  ReportLateNightKind,
  ReportPeriodKind,
  ReportRhythm,
  ReportRhythmDay,
} from "../types";
import { formatCompact, projectLabel, sourceLabel } from "./format";
import { hourLabel, SHARE_COLORS } from "./reportCopy";

const ZH_WEEKDAYS = ["一", "二", "三", "四", "五", "六", "日"] as const;
const EN_WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;

const CUSTOM_BARS_MAX_DAYS = 14;
const CUSTOM_CALENDAR_MAX_DAYS = 62;

export type WrappedKpiItem = {
  label: string;
  value: string;
};

export type WrappedRhythmLayout =
  | "week"
  | "month"
  | "year"
  | "custom_bars"
  | "custom_calendar"
  | "custom_heatmap";

export type WrappedRhythmBar = {
  key: string;
  label: string;
  tokens: number;
  tokensLabel: string;
  topSourceSlug: string | null;
  topSourceLabel: string | null;
  topSourceColor: string | null;
};

export type WrappedHeatmapCell = {
  key: string;
  date: string | null;
  inRange: boolean;
  level: number;
  tokens: number;
  topSourceSlug: string | null;
  topSourceColor: string | null;
};

export type WrappedCalendarCell = {
  key: string;
  date: string | null;
  dayNum: string;
  inRange: boolean;
  level: number;
  tokens: number;
  topSourceColor: string | null;
};

export type WrappedRhythmViewModel = {
  layout: WrappedRhythmLayout;
  title: string;
  subtitle: string;
  kpis: WrappedKpiItem[];
  streakNote: string | null;
  barsTitle: string;
  bars: WrappedRhythmBar[];
  heatmapColumns: WrappedHeatmapCell[][];
  heatmapMonthLabels: { colIndex: number; label: string }[];
  heatmapSources: { slug: string; label: string; color: string }[];
  calendarWeeks: WrappedCalendarCell[][];
  weekdayShortLabels: string[];
};

export type WrappedCircadianHour = {
  hour: number;
  tokens: number;
  ratio: number;
  isPeak: boolean;
  isQuiet: boolean;
};

export type WrappedCircadianViewModel = {
  chronotypeId: ReportChronotypeId;
  chronotypeTitle: string;
  chronotypeDescription: string;
  hourly: WrappedCircadianHour[];
  peakWindowLabel: string;
  peakShareLabel: string;
  quietWindowLabel: string;
  weekdayAvgLabel: string;
  weekendAvgLabel: string;
  weekdayRatioPct: number;
  weekendRatioPct: number;
  weekdayDays: number;
  weekendDays: number;
  weekdaySummaryNote: string;
};

export type WrappedLateNightViewModel = {
  latestTime: string;
  kind: ReportLateNightKind;
  kindBadge: string;
  kindDescription: string;
  cutoffAnnotation: string;
  kpis: WrappedKpiItem[];
  sourceSlug: string;
  sourceLabel: string;
  sourceColor: string;
  projectLabel: string | null;
};

export function sourceAccentColor(slug: string, fallbackIndex = 0): string {
  if (Object.hasOwn(BRAND_BY_SLUG, slug)) {
    const brand = BRAND_BY_SLUG[slug as keyof typeof BRAND_BY_SLUG];
    if (brand && Object.hasOwn(BRAND_CHART_COLORS, brand)) {
      return BRAND_CHART_COLORS[brand];
    }
  }
  let hash = fallbackIndex;
  for (let i = 0; i < slug.length; i += 1) {
    hash = (hash * 31 + slug.charCodeAt(i)) >>> 0;
  }
  return SHARE_COLORS[hash % SHARE_COLORS.length] ?? SHARE_COLORS[0];
}

export function chronotypeCopy(id: ReportChronotypeId): { title: string; description: string } {
  switch (id) {
    case "early_bird":
      return {
        title: t("早起鸟"),
        description: t("晨光初现时效率最高，擅长趁世界未醒先完成关键推进。"),
      };
    case "daylight_builder":
      return {
        title: t("白昼构建者"),
        description: t("日间主力推进，把最密集的 AI 协作稳稳安排在黄金工作时段。"),
      };
    case "night_owl":
      return {
        title: t("夜猫子"),
        description: t("夜色降临后进入心流，深夜与凌晨是你灵感最密集的时刻。"),
      };
    case "always_on":
      return {
        title: t("全天候在线"),
        description: t("昼夜跨度极广，几乎每个时段都能看到你与 AI 接力构建的身影。"),
      };
    default: {
      const exhausted: never = id;
      return exhausted;
    }
  }
}

function parseIsoDate(iso: string): { year: number; month: number; day: number; weekdayMon0: number } | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!match) {
    return null;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const utc = new Date(Date.UTC(year, month - 1, day));
  const weekdayMon0 = (utc.getUTCDay() + 6) % 7;
  return { year, month, day, weekdayMon0 };
}

function monthShortLabel(monthNum: number): string {
  if (activeLocale() === "en") {
    return EN_MONTHS[monthNum - 1] ?? String(monthNum);
  }
  return `${monthNum}月`;
}

function resolveRhythmLayout(periodKind: ReportPeriodKind, dayCount: number): WrappedRhythmLayout {
  if (periodKind === "year") {
    return "year";
  }
  if (periodKind === "month") {
    return "month";
  }
  if (periodKind === "week") {
    return "week";
  }
  if (dayCount <= CUSTOM_BARS_MAX_DAYS) {
    return "custom_bars";
  }
  if (dayCount <= CUSTOM_CALENDAR_MAX_DAYS) {
    return "custom_calendar";
  }
  return "custom_heatmap";
}

function rhythmTitleFor(kind: ReportPeriodKind): string {
  if (kind === "year") {
    return t("年度构建节奏");
  }
  if (kind === "month") {
    return t("月度构建节奏");
  }
  if (kind === "custom") {
    return t("周期构建节奏");
  }
  return t("本周构建节奏");
}

function padToMondayWeeks<T>(
  firstDate: string,
  items: T[],
  makePad: (key: string) => T,
): T[][] {
  const firstParsed = parseIsoDate(firstDate);
  const leadingPad = firstParsed ? firstParsed.weekdayMon0 : 0;
  const flat: T[] = [];
  for (let i = 0; i < leadingPad; i += 1) {
    flat.push(makePad(`pad-start-${i}`));
  }
  flat.push(...items);
  while (flat.length % 7 !== 0) {
    flat.push(makePad(`pad-end-${flat.length}`));
  }
  const chunks: T[][] = [];
  for (let i = 0; i < flat.length; i += 7) {
    chunks.push(flat.slice(i, i + 7));
  }
  return chunks;
}

function expandYearHeatmapDays(days: ReportRhythmDay[], startDate: string): ReportRhythmDay[] {
  const parsed = parseIsoDate(startDate);
  if (!parsed) {
    return days;
  }
  const byDate = new Map(days.map((d) => [d.date, d]));
  const startMs = Date.UTC(parsed.year, 0, 1);
  const endMs = Date.UTC(parsed.year, 11, 31);
  const fullYear: ReportRhythmDay[] = [];
  for (let ms = startMs; ms <= endMs; ms += 86_400_000) {
    const iso = new Date(ms).toISOString().slice(0, 10);
    fullYear.push(
      byDate.get(iso) ?? {
        date: iso,
        total_tokens: 0,
        session_count: 0,
        top_source: null,
        level: 0,
      },
    );
  }
  return fullYear;
}

function buildHeatmapGrid(
  dto: ReportDto,
  days: ReportRhythmDay[],
): {
  columns: WrappedHeatmapCell[][];
  monthLabels: { colIndex: number; label: string }[];
  sources: { slug: string; label: string; color: string }[];
} {
  if (days.length === 0) {
    return { columns: [], monthLabels: [], sources: [] };
  }
  const gridDays =
    dto.period_kind === "year" ? expandYearHeatmapDays(days, dto.start_date) : days;
  const activeSourceSlugs = new Set<string>();
  const cells: WrappedHeatmapCell[] = gridDays.map((day) => {
    const slug = day.top_source;
    if (slug && day.total_tokens > 0) {
      activeSourceSlugs.add(slug);
    }
    return {
      key: day.date,
      date: day.date,
      inRange: true,
      level: day.level,
      tokens: day.total_tokens,
      topSourceSlug: slug,
      topSourceColor: slug ? sourceAccentColor(slug) : null,
    };
  });

  const columns = padToMondayWeeks(gridDays[0].date, cells, (key) => ({
    key,
    date: null,
    inRange: false,
    level: 0,
    tokens: 0,
    topSourceSlug: null,
    topSourceColor: null,
  }));

  const monthLabels: { colIndex: number; label: string }[] = [];
  let lastMonthKey = "";
  columns.forEach((slice, col) => {
    const firstInRange = slice.find((cell) => cell.inRange && cell.date);
    if (firstInRange?.date) {
      const monthKey = firstInRange.date.slice(0, 7);
      if (monthKey !== lastMonthKey) {
        const monthNum = Number(firstInRange.date.slice(5, 7));
        monthLabels.push({ colIndex: col, label: monthShortLabel(monthNum) });
        lastMonthKey = monthKey;
      }
    }
  });

  // 复用 Rust 已排好序的 dto.sources 顺序，并与热力图单元格共享同一 sourceAccentColor(slug)
  const orderedSlugs: string[] = [];
  for (const slice of dto.sources) {
    if (activeSourceSlugs.has(slice.name)) {
      orderedSlugs.push(slice.name);
    }
  }
  for (const slug of activeSourceSlugs) {
    if (!orderedSlugs.includes(slug)) {
      orderedSlugs.push(slug);
    }
  }
  const sources = orderedSlugs.slice(0, 5).map((slug) => ({
    slug,
    label: sourceLabel(slug),
    color: sourceAccentColor(slug),
  }));

  return { columns, monthLabels, sources };
}

function buildCalendarWeeks(days: ReportRhythmDay[]): WrappedCalendarCell[][] {
  if (days.length === 0) {
    return [];
  }
  const cells: WrappedCalendarCell[] = days.map((day) => {
    const parsed = parseIsoDate(day.date);
    return {
      key: day.date,
      date: day.date,
      dayNum: parsed ? String(parsed.day) : day.date.slice(-2),
      inRange: true,
      level: day.level,
      tokens: day.total_tokens,
      topSourceColor: day.top_source ? sourceAccentColor(day.top_source) : null,
    };
  });
  return padToMondayWeeks(days[0].date, cells, (key) => ({
    key,
    date: null,
    dayNum: "",
    inRange: false,
    level: 0,
    tokens: 0,
    topSourceColor: null,
  }));
}

export function buildRhythmViewModel(
  dto: ReportDto,
  rhythm: ReportRhythm | null,
): WrappedRhythmViewModel | null {
  if (!rhythm) {
    return null;
  }
  const layout = resolveRhythmLayout(dto.period_kind, rhythm.days.length);
  const weekdayShortLabels = activeLocale() === "en" ? [...EN_WEEKDAYS] : [...ZH_WEEKDAYS];
  const streakDays = rhythm.longest_streak?.days ?? 0;
  const peakLabel = rhythm.peak_day
    ? `${rhythm.peak_day.date.slice(5)} · ${formatCompact(rhythm.peak_day.total_tokens)}`
    : "—";

  const kpis: WrappedKpiItem[] = [
    { label: t("活跃天数"), value: `${rhythm.active_days}/${rhythm.total_days}` },
    { label: t("最长连击"), value: t("{days} 天", { days: streakDays }) },
    { label: t("峰值单日"), value: peakLabel },
  ];

  const useMonthlyBars = layout === "year" || layout === "custom_heatmap";
  const bars: WrappedRhythmBar[] = useMonthlyBars
    ? rhythm.months.map((m) => {
        const monthNum = Number(m.month.slice(5, 7));
        return {
          key: m.month,
          label: monthShortLabel(monthNum),
          tokens: m.total_tokens,
          tokensLabel: formatCompact(m.total_tokens),
          topSourceSlug: null,
          topSourceLabel: null,
          topSourceColor: null,
        };
      })
    : rhythm.days.map((day, index) => {
        const parsed = parseIsoDate(day.date);
        const label =
          layout === "week"
            ? (weekdayShortLabels[parsed ? parsed.weekdayMon0 : index % 7] ?? "")
            : parsed
              ? String(parsed.day)
              : day.date.slice(-2);
        const slug = day.top_source;
        return {
          key: day.date,
          label,
          tokens: day.total_tokens,
          tokensLabel: formatCompact(day.total_tokens),
          topSourceSlug: slug,
          topSourceLabel: slug ? sourceLabel(slug) : null,
          topSourceColor: slug ? sourceAccentColor(slug) : null,
        };
      });

  const heatmap = useMonthlyBars
    ? buildHeatmapGrid(dto, rhythm.days)
    : { columns: [], monthLabels: [], sources: [] };
  const calendarWeeks =
    layout === "month" || layout === "custom_calendar" ? buildCalendarWeeks(rhythm.days) : [];

  return {
    layout,
    title: rhythmTitleFor(dto.period_kind),
    subtitle: t("{active}/{total} 天活跃 · 最长连击 {streak} 天", {
      active: rhythm.active_days,
      total: rhythm.total_days,
      streak: streakDays,
    }),
    kpis,
    streakNote: rhythm.longest_streak
      ? `${rhythm.longest_streak.start_date} – ${rhythm.longest_streak.end_date}`
      : null,
    barsTitle: useMonthlyBars ? t("按月节奏") : t("按天节奏"),
    bars,
    heatmapColumns: heatmap.columns,
    heatmapMonthLabels: heatmap.monthLabels,
    heatmapSources: heatmap.sources,
    calendarWeeks,
    weekdayShortLabels,
  };
}

function inCyclicWindow(hour: number, start: number, len: number): boolean {
  for (let offset = 0; offset < len; offset += 1) {
    if ((start + offset) % 24 === hour) {
      return true;
    }
  }
  return false;
}

function weekdayBalanceCopy(circadian: ReportCircadian): string {
  switch (circadian.weekday_balance) {
    case "weekday_only":
      return t("周期仅含工作日");
    case "weekend_only":
      return t("周期仅含周末");
    case "weekday_heavier":
      return t("工作日更密集（{wd} 天 vs 周末 {we} 天）", {
        wd: circadian.weekday_days,
        we: circadian.weekend_days,
      });
    case "weekend_heavier":
      return t("周末更密集（{we} 天 vs 工作日 {wd} 天）", {
        we: circadian.weekend_days,
        wd: circadian.weekday_days,
      });
    case "balanced":
      return t("工作日与周末节奏接近");
    default: {
      const exhausted: never = circadian.weekday_balance;
      return exhausted;
    }
  }
}

export function buildCircadianViewModel(
  circadian: ReportCircadian | null,
): WrappedCircadianViewModel | null {
  if (!circadian) {
    return null;
  }
  const chronotype = chronotypeCopy(circadian.chronotype);
  const maxHourTokens = Math.max(...circadian.hourly_tokens, 1);
  const hourly: WrappedCircadianHour[] = circadian.hourly_tokens.slice(0, 24).map((tokens, hour) => ({
    hour,
    tokens,
    ratio: tokens > 0 ? tokens / maxHourTokens : 0,
    isPeak: inCyclicWindow(hour, circadian.peak_start_hour, 4),
    isQuiet: inCyclicWindow(hour, circadian.quiet_start_hour, 3),
  }));

  const maxAvg = Math.max(circadian.weekday_daily_avg, circadian.weekend_daily_avg, 1);
  const weekdayRatioPct =
    circadian.weekday_daily_avg > 0
      ? Math.max(8, Math.round((circadian.weekday_daily_avg / maxAvg) * 100))
      : 0;
  const weekendRatioPct =
    circadian.weekend_daily_avg > 0
      ? Math.max(8, Math.round((circadian.weekend_daily_avg / maxAvg) * 100))
      : 0;

  return {
    chronotypeId: circadian.chronotype,
    chronotypeTitle: chronotype.title,
    chronotypeDescription: chronotype.description,
    hourly,
    peakWindowLabel: `${hourLabel(circadian.peak_start_hour)} – ${hourLabel(circadian.peak_end_hour)}`,
    peakShareLabel: t("占 {pct}% 消耗", { pct: circadian.peak_window_pct }),
    quietWindowLabel: `${hourLabel(circadian.quiet_start_hour)} – ${hourLabel(circadian.quiet_end_hour)}`,
    weekdayAvgLabel: formatCompact(circadian.weekday_daily_avg),
    weekendAvgLabel: formatCompact(circadian.weekend_daily_avg),
    weekdayRatioPct,
    weekendRatioPct,
    weekdayDays: circadian.weekday_days,
    weekendDays: circadian.weekend_days,
    weekdaySummaryNote: weekdayBalanceCopy(circadian),
  };
}

export function buildLateNightViewModel(
  lateNight: ReportLateNight | null,
  privacyMask: boolean,
): WrappedLateNightViewModel | null {
  if (!lateNight) {
    return null;
  }
  const isDeepGrind = lateNight.kind === "deep_grind";
  const resolvedProject = privacyMask
    ? lateNight.project_alias?.trim() || null
    : lateNight.project?.trim()
      ? projectLabel(lateNight.project)
      : null;

  return {
    latestTime: lateNight.latest_time,
    kind: lateNight.kind,
    kindBadge: isDeepGrind ? t("深夜连轴转") : t("凌晨早醒灵感"),
    kindDescription: isDeepGrind
      ? t("会话从前一夜跨午夜一路延续至此，沉浸式拉满。")
      : t("并非通宵连轴转，而是在凌晨新起的早醒灵感会话。"),
    cutoffAnnotation: t("按 05:00 逻辑编码日切分 · 归属 {logical} 夜（实际 {calendar}）", {
      logical: lateNight.logical_date,
      calendar: lateNight.calendar_date,
    }),
    kpis: [
      { label: t("熬夜总天数"), value: t("{days} 夜", { days: lateNight.late_night_days }) },
      { label: t("凌晨占比"), value: `${lateNight.late_night_pct}%` },
      { label: t("凌晨消耗"), value: formatCompact(lateNight.late_night_tokens) },
    ],
    sourceSlug: lateNight.source,
    sourceLabel: sourceLabel(lateNight.source),
    sourceColor: sourceAccentColor(lateNight.source),
    projectLabel: resolvedProject,
  };
}
