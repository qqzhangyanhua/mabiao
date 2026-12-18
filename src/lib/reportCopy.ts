import type { PosterCursorAccount, PosterStat, PosterViewModel } from "../report/posterTypes";
import { activeLocale, t } from "../i18n/runtime";
import type { ReportDto, ReportInsight, ReportPeriodKind, ReportRedactedText } from "../types";
import { formatCompact, formatTokens, formatUsdAmount, projectLabel, sourceLabel } from "./format";
import { CUSTOM_PERIOD_MAX_DAYS } from "./reportPeriod";
import { displayShareSignature } from "./sharePreference";

export const REPORT_KICKER = "码表 · 周报";
export const REPORT_TOTAL_UNIT = "本周 token";

export type InsightCopy = {
  headline: string;
  comment: string;
};

export type ReportViewOptions = {
  privacyMask?: boolean;
  hideCost?: boolean;
  signature?: string;
};

export function tokenAnalogyLabel(totalTokens: number): string {
  if (totalTokens >= 200_000) {
    const books = Math.max(1, Math.round(totalTokens / 200_000));
    return t("≈ 相当于 {count} 本《三体》的信息体量", { count: formatCompact(books) });
  }
  const pages = Math.max(1, Math.round(totalTokens / 500));
  return t("≈ 相当于 {count} 页技术文档的信息体量", { count: formatTokens(pages) });
}

const WEEKDAYS = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"] as const;
const BAR_LABELS = ["一", "二", "三", "四", "五", "六", "日"] as const;
const EN_BAR_LABELS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;
export const SHARE_COLORS = [
  "#8b6cff",
  "#3b82f6",
  "#22d3ee",
  "#f59e0b",
  "#34d399",
  "#f472b6",
  "#64748b",
] as const;

function englishDate(parts: { year: number; month: number; day: number }, withYear: boolean): string {
  const month = EN_MONTHS[parts.month - 1] ?? "";
  return withYear ? `${month} ${parts.day}, ${parts.year}` : `${month} ${parts.day}`;
}

export function inProgressAnnotation(endDate: string): string {
  return t("截至 {date}（进行中）", { date: endDate });
}

export function periodRangeLabel(
  startDate: string,
  endDate: string,
  isInProgress = false,
): string {
  const start = parseDateParts(startDate);
  const end = parseDateParts(endDate);
  if (!start || !end) {
    return "";
  }
  let base: string;
  if (activeLocale() === "en") {
    base =
      start.year === end.year
        ? `${englishDate(start, false)} – ${englishDate(end, false)}, ${start.year}`
        : `${englishDate(start, true)} – ${englishDate(end, true)}`;
  } else {
    base =
      start.year === end.year
        ? t("{v0}年{v1}月{v2}日 – {v3}月{v4}日", {
            v0: start.year,
            v1: start.month,
            v2: start.day,
            v3: end.month,
            v4: end.day,
          })
        : t("{v0}年{v1}月{v2}日 – {v3}年{v4}月{v5}日", {
            v0: start.year,
            v1: start.month,
            v2: start.day,
            v3: end.year,
            v4: end.month,
            v5: end.day,
          });
  }
  return isInProgress ? `${base} · ${inProgressAnnotation(endDate)}` : base;
}

export function periodPhrases(periodKind: ReportPeriodKind): { kicker: string; totalUnit: string } {
  if (periodKind === "month") {
    return { kicker: t("码表 · 月报"), totalUnit: t("本月 token") };
  }
  if (periodKind === "year") {
    return { kicker: t("码表 · 年报"), totalUnit: t("本年 token") };
  }
  if (periodKind === "custom") {
    return { kicker: t("码表 · 区间"), totalUnit: t("区间 token") };
  }
  return { kicker: t(REPORT_KICKER), totalUnit: t(REPORT_TOTAL_UNIT) };
}

export function totalsComment(
  totalTokens: number,
  periodKind: ReportPeriodKind = "week",
): string {
  const tokens = formatCompact(totalTokens);
  if (periodKind === "month") {
    return t("你这月烧掉了 {tokens} token。", { tokens });
  }
  if (periodKind === "year") {
    return t("你这一年烧掉了 {tokens} token。", { tokens });
  }
  if (periodKind === "custom") {
    return t("你这段时间烧掉了 {tokens} token。", { tokens });
  }
  return t("你这周烧掉了 {tokens} token。", { tokens });
}

export function periodStatusCopy(periodKind: ReportPeriodKind): {
  loading: string;
  failed: string;
  help: string;
  emptyHint: string;
} {
  if (periodKind === "month") {
    return {
      loading: t("正在生成月报…"),
      failed: t("月报加载失败"),
      help: t("默认打开最近已结束的自然月，也可切到「本月至今」或选任意历史月。"),
      emptyHint: t("不会生成空海报。可以改日期，或往前切到更早的周期。"),
    };
  }
  if (periodKind === "year") {
    return {
      loading: t("正在生成年报…"),
      failed: t("年报加载失败"),
      help: t("默认打开今年至今（无数据时自动回退最近有数据年份），也可切到任意历史自然年。"),
      emptyHint: t("不会生成空海报。可以切到其他年份，或改选周期。"),
    };
  }
  if (periodKind === "custom") {
    return {
      loading: t("正在生成区间报告…"),
      failed: t("区间报告加载失败"),
      help: t("起止日都含在内，可选到今天。最长 {days} 天。", { days: CUSTOM_PERIOD_MAX_DAYS }),
      emptyHint: t("不会生成空海报。可以改起止日期。"),
    };
  }
  return {
    loading: t("正在生成周报…"),
    failed: t("周报加载失败"),
    help: t("默认打开最近已结束的自然周，也可切到「本周至今」或选任意历史周。"),
    emptyHint: t("不会生成空海报。可以改日期，或往前切到更早的周期。"),
  };
}

export function weekdayLabel(weekday: number): string {
  const key = WEEKDAYS[weekday];
  return key ? t(key) : "";
}

export function hourLabel(hour: number): string {
  return `${String(hour).padStart(2, "0")}:00`;
}

export function insightCopy(
  insight: ReportInsight,
  options: ReportViewOptions = {},
): InsightCopy {
  const privacyMask = options.privacyMask === true;
  const hideCost = options.hideCost === true;
  switch (insight.kind) {
    case "night_share": {
      if (insight.night_tokens === 0) {
        return { headline: "0%", comment: t("这个周期没有在凌晨烧过 token。") };
      }
      if (insight.night_tokens === insight.total_tokens) {
        return { headline: "100%", comment: t("这个周期的 token 全是凌晨烧掉的。") };
      }
      return {
        headline: `${insight.pct}%`,
        comment: t("你 {pct}% 的 token 是在凌晨烧的。", { pct: insight.pct }),
      };
    }
    case "peak_hours": {
      const start = hourLabel(insight.start_hour);
      const end = hourLabel(insight.end_hour);
      return {
        headline: `${start} – ${end}`,
        comment: t("最活跃的时段是 {start} 到 {end}。", { start, end }),
      };
    }
    case "busiest_day": {
      const day = weekdayLabel(insight.weekday);
      return { headline: t("最忙的一天"), comment: day };
    }
    case "top_session": {
      const showCost = !hideCost && insight.by === "cost" && insight.cost != null;
      const headline = showCost ? t("最贵的一次") : t("消耗最多的一次");
      const amount = topSessionAmount(insight, hideCost);
      const quantity = showCost ? amount : t("{amount} token", { amount });
      const project = topSessionProject(insight, privacyMask);
      return {
        headline,
        comment: project ? `${quantity} · ${project}` : quantity,
      };
    }
    default: {
      const exhausted: never = insight;
      return exhausted;
    }
  }
}

export function toPosterViewModel(
  dto: ReportDto,
  options: ReportViewOptions = {},
): PosterViewModel | null {
  if (!dto.has_data) {
    return null;
  }
  const privacyMask = options.privacyMask === true;
  const hideCost = options.hideCost === true;
  const comments = [totalsComment(dto.totals.total_tokens, dto.period_kind)];
  const night = dto.insights.find((insight) => insight.kind === "night_share");
  const peak = dto.insights.find((insight) => insight.kind === "peak_hours");
  const busiest = dto.insights.find((insight) => insight.kind === "busiest_day");
  const topSession = dto.insights.find((insight) => insight.kind === "top_session");
  if (night) {
    comments.push(insightCopy(night, options).comment);
  }
  if (peak) {
    comments.push(insightCopy(peak, options).comment);
  }
  const stats: PosterStat[] = [];
  if (busiest) {
    const copy = insightCopy(busiest, options);
    stats.push({ kind: "busiest_day", label: copy.headline, value: copy.comment });
  }
  const models = resolvedModels(dto.models, dto.wrapped?.models, privacyMask);
  if (models.length > 0) {
    stats.push({
      kind: "models",
      label: modelRankLabel(models.length),
      value: models.join(" · "),
      items: models,
    });
  }
  if (topSession) {
    const copy = insightCopy(topSession, options);
    stats.push({
      kind: "top_session",
      label: copy.headline,
      value: copy.comment,
      amount: topSessionAmount(topSession, hideCost),
      project: topSessionProject(topSession, privacyMask),
    });
  }
  const phrases = periodPhrases(dto.period_kind);
  const { days, barsTitle, barsAriaLabel } = posterBars(dto);
  return {
    kicker: phrases.kicker,
    rangeLabel: periodRangeLabel(dto.start_date, dto.end_date, dto.is_in_progress),
    signature: displayShareSignature(options.signature),
    totalTokensLabel: formatCompact(dto.totals.total_tokens),
    totalUnit: phrases.totalUnit,
    totalCostLabel:
      !hideCost && dto.totals.cost != null && dto.totals.cost > 0
        ? formatUsdAmount(dto.totals.cost)
        : null,
    comments,
    days,
    barsTitle,
    barsAriaLabel,
    sources: dto.sources
      .filter((slice) => slice.pct >= 0)
      .map((slice, index) => ({
        label: sourceLabel(slice.name),
        pct: slice.pct,
        color: SHARE_COLORS[index % SHARE_COLORS.length] ?? SHARE_COLORS[0],
      })),
    stats,
    cursorAccount: cursorAccountCopy(dto.cursor_account, options),
  };
}

export function cursorAccountCopy(
  row: ReportDto["cursor_account"],
  options: ReportViewOptions = {},
): PosterCursorAccount | null {
  if (row == null || row.total_tokens <= 0) {
    return null;
  }
  const privacyMask = options.privacyMask === true;
  const hideCost = options.hideCost === true;
  const tokensLabel = formatCompact(row.total_tokens);
  const costLabel = !hideCost && row.cost != null && row.cost > 0 ? formatUsdAmount(row.cost) : null;
  const named = resolvedModels(row.models, row.redacted_models, privacyMask);
  const costPart = costLabel ? t("（{cost}）", { cost: costLabel }) : "";
  return {
    tokensLabel,
    costLabel,
    modelsLabel: named.length > 0 ? named.join(" · ") : null,
    note: t("云端账号，不并入上方本机总量"),
    line: t("Cursor 账号另有 {tokens} token{cost}，云端口径，未并入上方。", {
      tokens: tokensLabel,
      cost: costPart,
    }),
  };
}

function topSessionAmount(
  insight: Extract<ReportInsight, { kind: "top_session" }>,
  hideCost = false,
): string {
  if (!hideCost && insight.by === "cost" && insight.cost != null) {
    return formatUsdAmount(insight.cost);
  }
  return formatCompact(insight.total_tokens);
}

function topSessionProject(
  insight: Extract<ReportInsight, { kind: "top_session" }>,
  privacyMask: boolean,
): string | null {
  if (privacyMask) {
    const alias = insight.project_alias?.trim();
    return alias ? alias : null;
  }
  const project = insight.project?.trim();
  return project ? projectLabel(project) : null;
}

export function namedModels(models: string[]): string[] {
  return models.filter((name) => name !== "" && name !== "（未标注）");
}

export function resolvedModels(
  rawModels: string[],
  redactedModels: ReportRedactedText[] | undefined,
  privacyMask: boolean,
): string[] {
  if (redactedModels && redactedModels.length > 0) {
    return namedModels(redactedModels.map((item) => (privacyMask ? item.privacy : item.baseline)));
  }
  return namedModels(rawModels);
}

function modelRankLabel(count: number): string {
  if (count <= 1) {
    return t("模型");
  }
  return t("模型 Top {count}", { count });
}

const CUSTOM_MONTHLY_BAR_THRESHOLD_DAYS = 62;

function monthBarLabel(year: number, month: number, includeYear: boolean): string {
  const shortYear = String(year).slice(-2);
  if (activeLocale() === "en") {
    const mon = EN_MONTHS[month - 1] ?? String(month);
    return includeYear ? `${mon} '${shortYear}` : mon;
  }
  return includeYear ? `${shortYear}/${month}` : `${month}月`;
}

function yearMonthlyBars(dto: ReportDto): PosterViewModel["days"] {
  const totals = new Array<number>(12).fill(0);
  for (const day of dto.days) {
    const parts = parseDateParts(day.date);
    if (parts && parts.month >= 1 && parts.month <= 12) {
      totals[parts.month - 1] += day.total_tokens;
    }
  }
  return totals.map((tokens, index) => ({
    label: monthBarLabel(0, index + 1, false),
    tokens,
  }));
}

function customMonthlyBars(dto: ReportDto): PosterViewModel["days"] {
  const buckets = new Map<string, { year: number; month: number; tokens: number }>();
  for (const day of dto.days) {
    const parts = parseDateParts(day.date);
    if (!parts) {
      continue;
    }
    const key = `${parts.year}-${String(parts.month).padStart(2, "0")}`;
    const existing = buckets.get(key);
    if (existing) {
      existing.tokens += day.total_tokens;
    } else {
      buckets.set(key, { year: parts.year, month: parts.month, tokens: day.total_tokens });
    }
  }
  const entries = [...buckets.values()];
  const spansMultipleYears =
    entries.length > 0 && entries[0].year !== entries[entries.length - 1].year;
  return entries.map((entry, index) => ({
    label: monthBarLabel(
      entry.year,
      entry.month,
      spansMultipleYears && (index === 0 || entry.month === 1),
    ),
    tokens: entry.tokens,
  }));
}

export function posterBars(dto: ReportDto): {
  days: PosterViewModel["days"];
  barsTitle: string;
  barsAriaLabel: string;
} {
  if (dto.period_kind === "year") {
    return {
      days: dto.days.length > 0 ? yearMonthlyBars(dto) : [],
      barsTitle: t("按月节奏"),
      barsAriaLabel: t("按月消耗"),
    };
  }
  if (dto.period_kind === "custom" && dto.days.length > CUSTOM_MONTHLY_BAR_THRESHOLD_DAYS) {
    return {
      days: customMonthlyBars(dto),
      barsTitle: t("按月节奏"),
      barsAriaLabel: t("按月消耗"),
    };
  }
  return {
    days: dto.days.map((day, index) => ({
      label: barLabel(dto, day.date, index),
      tokens: day.total_tokens,
    })),
    barsTitle: t("按天节奏"),
    barsAriaLabel: t("按天消耗"),
  };
}

function barLabel(dto: ReportDto, date: string, index: number): string {
  if (dto.period_kind === "week") {
    if (activeLocale() === "en") {
      return EN_BAR_LABELS[index] ?? "";
    }
    return BAR_LABELS[index] ?? "";
  }
  const parts = parseDateParts(date);
  return parts ? String(parts.day) : "";
}

function parseDateParts(value: string): { year: number; month: number; day: number } | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) {
    return null;
  }
  return {
    year: Number(match[1]),
    month: Number(match[2]),
    day: Number(match[3]),
  };
}
