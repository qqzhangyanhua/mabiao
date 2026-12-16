import { BRAND_BY_SLUG, BRAND_CHART_COLORS } from "../generated/displayIdentity";
import { activeLocale } from "../i18n/runtime";
import type { ReportDto, ReportRhythmDay } from "../types";
import { sourceLabel } from "./format";
import { SHARE_COLORS } from "./reportCopy";
import type { WrappedHeatmapCell, WrappedCalendarCell } from "./wrappedTemporalCopy";

export const SOURCE_LEVEL_OPACITY = [0, 0.42, 0.62, 0.82, 1] as const;

const EN_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;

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

export function parseIsoDate(
  iso: string,
): { year: number; month: number; day: number; weekdayMon0: number } | null {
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

export function monthShortLabel(monthNum: number): string {
  if (activeLocale() === "en") {
    return EN_MONTHS[monthNum - 1] ?? String(monthNum);
  }
  return `${monthNum}月`;
}

function padToMondayWeeks<T>(firstDate: string, items: T[], makePad: (key: string) => T): T[][] {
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

export function buildHeatmapGrid(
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
  const gridDays = dto.period_kind === "year" ? expandYearHeatmapDays(days, dto.start_date) : days;
  const activeSourceSlugs = new Set<string>();
  const cells: WrappedHeatmapCell[] = gridDays.map((day) => {
    const slug = day.top_source;
    if (slug && day.total_tokens > 0) {
      activeSourceSlugs.add(slug);
    }
    return {
      key: day.date,
      date: day.date,
      inRange: day.date <= dto.end_date,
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
    const firstInRange = slice.find((cell) => cell.date);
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
  const topSlugs = orderedSlugs.slice(0, 5);
  if (activeSourceSlugs.has("cursor") && !topSlugs.includes("cursor")) {
    topSlugs.push("cursor");
  }
  const sources = topSlugs.map((slug) => ({
    slug,
    label: sourceLabel(slug),
    color: sourceAccentColor(slug),
  }));

  return { columns, monthLabels, sources };
}

export function buildCalendarWeeks(days: ReportRhythmDay[]): WrappedCalendarCell[][] {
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
