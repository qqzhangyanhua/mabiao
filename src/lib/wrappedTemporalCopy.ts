import { sourceAccentColor, buildHeatmapGrid, buildCalendarWeeks, parseIsoDate, monthShortLabel } from "./wrappedHeatmap";
export { sourceAccentColor } from "./wrappedHeatmap";
import { activeLocale, t } from "../i18n/runtime";
import type {
  ReportChronotypeId,
  ReportCircadian,
  ReportDto,
  ReportLateNight,
  ReportLateNightKind,
  ReportPeriodKind,
  ReportRhythm,
} from "../types";
import { formatCompact, projectLabel, sourceLabel } from "./format";
import { hourLabel } from "./reportCopy";

const ZH_WEEKDAYS = ["一", "二", "三", "四", "五", "六", "日"] as const;
const EN_WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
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

export type WrappedDaySourceItem = {
  slug: string;
  label: string;
  tokens: number;
  tokensLabel: string;
};

export type WrappedHeatmapSourceItem = {
  slug: string;
  label: string;
  color: string;
  hasTopDay: boolean;
};

export type WrappedRhythmBar = {
  future?: boolean;
  key: string;
  label: string;
  tokens: number;
  tokensLabel: string;
  topSourceSlug: string | null;
  topSourceLabel: string | null;
  topSourceColor: string | null;
  sources?: WrappedDaySourceItem[];
};

export type WrappedHeatmapCell = {
  key: string;
  date: string | null;
  inRange: boolean;
  level: number;
  tokens: number;
  topSourceSlug: string | null;
  topSourceColor: string | null;
  sources: WrappedDaySourceItem[];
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
  sourceMode?: boolean;
  onSourceModeChange?: (mode: boolean) => void;
  openDay?: (date: string) => void;
  layout: WrappedRhythmLayout;
  title: string;
  subtitle: string;
  kpis: WrappedKpiItem[];
  streakNote: string | null;
  barsTitle: string;
  bars: WrappedRhythmBar[];
  heatmapColumns: WrappedHeatmapCell[][];
  heatmapMonthLabels: { colIndex: number; label: string }[];
  heatmapSources: WrappedHeatmapSourceItem[];
  cursorHeatmapOverlay?: boolean;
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
  cardPill: string;
  latestTime: string;
  dateContextLabel: string;
  kind: ReportLateNightKind;
  kindBadge: string;
  storyHeadline: string;
  kindDescription: string;
  cutoffAnnotation: string;
  kpis: WrappedKpiItem[];
  sourceSlug: string;
  sourceLabel: string;
  sourceColor: string;
  projectLabel: string | null;
};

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
          future: m.month > dto.end_date.slice(0, 7),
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
        const daySources: WrappedDaySourceItem[] =
          day.sources && day.sources.length > 0
            ? day.sources
                .filter((item) => item.total_tokens > 0)
                .map((item) => ({
                  slug: item.source,
                  label: sourceLabel(item.source),
                  tokens: item.total_tokens,
                  tokensLabel: formatCompact(item.total_tokens),
                }))
            : slug && day.total_tokens > 0
              ? [
                  {
                    slug,
                    label: sourceLabel(slug),
                    tokens: day.total_tokens,
                    tokensLabel: formatCompact(day.total_tokens),
                  },
                ]
              : [];
        return {
          key: day.date,
          label,
          tokens: day.total_tokens,
          tokensLabel: formatCompact(day.total_tokens),
          topSourceSlug: slug,
          topSourceLabel: slug ? sourceLabel(slug) : null,
          topSourceColor: slug ? sourceAccentColor(slug) : null,
          sources: daySources,
        };
      });

  const heatmapDays = rhythm.heatmap_days?.length ? rhythm.heatmap_days : rhythm.days;
  const cursorHeatmapOverlay = Boolean(rhythm.heatmap_days?.length);
  const heatmap = useMonthlyBars
    ? buildHeatmapGrid(dto, heatmapDays)
    : { columns: [], monthLabels: [], sources: [] };
  const calendarWeeks =
    layout === "month" || layout === "custom_calendar" ? buildCalendarWeeks(heatmapDays) : [];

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
    barsTitle: layout === "year" && dto.is_in_progress
      ? t("按月节奏") + " · " + t("截至 {date}", { date: dto.end_date })
      : useMonthlyBars ? t("按月节奏") : t("按天节奏"),
    bars,
    heatmapColumns: heatmap.columns,
    heatmapMonthLabels: heatmap.monthLabels,
    heatmapSources: heatmap.sources,
    cursorHeatmapOverlay,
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
  periodKind: ReportPeriodKind = "week",
): WrappedLateNightViewModel | null {
  if (!lateNight) {
    return null;
  }
  const srcLabel = sourceLabel(lateNight.source);
  const isYear = periodKind === "year";
  const resolvedProject = privacyMask
    ? lateNight.project_alias?.trim() || null
    : lateNight.project?.trim()
      ? projectLabel(lateNight.project)
      : null;

  let cardPill: string;
  let kindBadge: string;
  let storyHeadline: string;
  let kpis: WrappedKpiItem[];
  let cutoffAnnotation: string;

  switch (lateNight.kind) {
    case "deep_grind":
      cardPill = isYear ? t("年度黄金时刻 · 不眠") : t("深夜最晚时刻");
      kindBadge = t("深夜连轴转");
      storyHeadline = t("万籁俱寂的深夜，你与 {source} 还在并肩攻坚。", { source: srcLabel });
      kpis = [
        { label: t("不眠之夜"), value: t("{days} 夜", { days: lateNight.late_night_days }) },
        { label: t("凌晨占比"), value: `${lateNight.late_night_pct}%` },
        { label: t("凌晨消耗"), value: formatCompact(lateNight.late_night_tokens) },
      ];
      cutoffAnnotation = t(
        "按 05:00 逻辑编码日切分 · 归属 {logical} 夜（实际 {calendar}），不改动核心每日汇总。",
        {
          logical: lateNight.logical_date,
          calendar: lateNight.calendar_date,
        },
      );
      break;
    case "early_inspiration":
      cardPill = isYear ? t("年度黄金时刻 · 破晓") : t("破晓灵感时刻");
      kindBadge = t("凌晨早醒灵感");
      storyHeadline = t("当城市还在沉睡，你已经开始了新的开发任务。");
      kpis = [
        { label: t("破晓早启"), value: t("{days} 天", { days: lateNight.late_night_days }) },
        { label: t("凌晨占比"), value: `${lateNight.late_night_pct}%` },
        { label: t("破晓消耗"), value: formatCompact(lateNight.late_night_tokens) },
      ];
      cutoffAnnotation = t(
        "按 05:00 逻辑编码日切分 · 归属 {logical} 夜（实际 {calendar}），不改动核心每日汇总。",
        {
          logical: lateNight.logical_date,
          calendar: lateNight.calendar_date,
        },
      );
      break;
    case "golden_dawn":
      cardPill = isYear ? t("年度黄金时刻 · 晨光") : t("黄金心流时刻");
      kindBadge = t("清晨第一行代码");
      storyHeadline = t("晨光初现、世界刚醒，你已敲下当天的第一轮思绪。");
      kpis = [
        { label: t("晨间活跃"), value: t("{days} 天", { days: lateNight.late_night_days }) },
        { label: t("晨间占比"), value: `${lateNight.late_night_pct}%` },
        { label: t("晨间消耗"), value: formatCompact(lateNight.late_night_tokens) },
      ];
      cutoffAnnotation = t(
        "全年无 00:00–04:59 熬夜记录 · 作息规律稳健，按本地日历时刻提取黄金瞬间。",
      );
      break;
    case "golden_peak":
      cardPill = isYear ? t("年度黄金时刻 · 心流") : t("黄金心流时刻");
      kindBadge = t("巅峰心流时刻");
      storyHeadline = t("这是全年心流最澎湃的一刻，创造力在此达到顶峰。");
      kpis = [
        { label: t("同频天数"), value: t("{days} 天", { days: lateNight.late_night_days }) },
        { label: t("时段占比"), value: `${lateNight.late_night_pct}%` },
        { label: t("时段消耗"), value: formatCompact(lateNight.late_night_tokens) },
      ];
      cutoffAnnotation = t(
        "全年无 00:00–04:59 熬夜记录 · 作息规律稳健，按本地日历时刻提取黄金瞬间。",
      );
      break;
    default: {
      const exhausted: never = lateNight.kind;
      return exhausted;
    }
  }

  return {
    cardPill,
    latestTime: lateNight.latest_time,
    dateContextLabel: `${lateNight.calendar_date} · ${srcLabel}`,
    kind: lateNight.kind,
    kindBadge,
    storyHeadline,
    kindDescription: storyHeadline,
    cutoffAnnotation,
    kpis,
    sourceSlug: lateNight.source,
    sourceLabel: srcLabel,
    sourceColor: sourceAccentColor(lateNight.source),
    projectLabel: resolvedProject,
  };
}
