import type { PosterCursorAccount, PosterStat, PosterViewModel } from "../report/posterTypes";
import { activeLocale, t } from "../i18n/runtime";
import type { ReportDto, ReportInsight, ReportPeriodKind } from "../types";
import { formatCompact, formatUsdAmount, projectLabel, sourceLabel } from "./format";
import { CUSTOM_PERIOD_MAX_DAYS } from "./reportPeriod";

export const REPORT_KICKER = "码表 · 周报";
export const REPORT_TOTAL_UNIT = "本周 token";

export type InsightCopy = {
  headline: string;
  comment: string;
};

const WEEKDAYS = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"] as const;
const BAR_LABELS = ["一", "二", "三", "四", "五", "六", "日"] as const;
const EN_BAR_LABELS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;
const SHARE_COLORS = [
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

export function periodRangeLabel(startDate: string, endDate: string): string {
  const start = parseDateParts(startDate);
  const end = parseDateParts(endDate);
  if (!start || !end) {
    return "";
  }
  if (activeLocale() === "en") {
    if (start.year === end.year) {
      return `${englishDate(start, false)} – ${englishDate(end, false)}, ${start.year}`;
    }
    return `${englishDate(start, true)} – ${englishDate(end, true)}`;
  }
  if (start.year === end.year) {
    return t("{v0}年{v1}月{v2}日 – {v3}月{v4}日", { v0: start.year, v1: start.month, v2: start.day, v3: end.month, v4: end.day });
  }
  return t("{v0}年{v1}月{v2}日 – {v3}年{v4}月{v5}日", { v0: start.year, v1: start.month, v2: start.day, v3: end.year, v4: end.month, v5: end.day });
}

function periodPhrases(periodKind: ReportPeriodKind): {
  kicker: string;
  totalUnit: string;
  burned: "week" | "month" | "custom";
} {
  if (periodKind === "month") {
    return { kicker: t("码表 · 月报"), totalUnit: t("本月 token"), burned: "month" };
  }
  if (periodKind === "custom") {
    return { kicker: t("码表 · 区间"), totalUnit: t("区间 token"), burned: "custom" };
  }
  return { kicker: t(REPORT_KICKER), totalUnit: t(REPORT_TOTAL_UNIT), burned: "week" };
}

export function totalsComment(
  totalTokens: number,
  periodKind: ReportPeriodKind = "week",
): string {
  const tokens = formatCompact(totalTokens);
  const burned = periodPhrases(periodKind).burned;
  if (burned === "month") {
    return t("你这月烧掉了 {tokens} token。", { tokens });
  }
  if (burned === "custom") {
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
      help: t("选已经结束的自然月。点一天即取该月；进行中的一个月不可选。"),
      emptyHint: t("不会生成空海报。可以改日期，或往前切到更早的周期。"),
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
    help: t("选已经结束的自然周。点一天即取该周；进行中的一周不可选。"),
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

export function insightCopy(insight: ReportInsight): InsightCopy {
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
      const headline = insight.by === "cost" ? t("最贵的一次") : t("消耗最多的一次");
      const amount = topSessionAmount(insight);
      const quantity =
        insight.by === "cost" && insight.cost != null ? amount : t("{amount} token", { amount });
      const project = topSessionProject(insight);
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

export function toPosterViewModel(dto: ReportDto): PosterViewModel | null {
  if (!dto.has_data) {
    return null;
  }
  const comments = [totalsComment(dto.totals.total_tokens, dto.period_kind)];
  const night = dto.insights.find((insight) => insight.kind === "night_share");
  const peak = dto.insights.find((insight) => insight.kind === "peak_hours");
  const busiest = dto.insights.find((insight) => insight.kind === "busiest_day");
  const topSession = dto.insights.find((insight) => insight.kind === "top_session");
  if (night) {
    comments.push(insightCopy(night).comment);
  }
  if (peak) {
    comments.push(insightCopy(peak).comment);
  }
  const stats: PosterStat[] = [];
  if (busiest) {
    const copy = insightCopy(busiest);
    stats.push({ kind: "busiest_day", label: copy.headline, value: copy.comment });
  }
  const models = namedModels(dto.models);
  if (models.length > 0) {
    stats.push({
      kind: "models",
      label: modelRankLabel(models.length),
      value: models.join(" · "),
      items: models,
    });
  }
  if (topSession) {
    const copy = insightCopy(topSession);
    stats.push({
      kind: "top_session",
      label: copy.headline,
      value: copy.comment,
      amount: topSessionAmount(topSession),
      project: topSessionProject(topSession),
    });
  }
  const phrases = periodPhrases(dto.period_kind);
  return {
    kicker: phrases.kicker,
    rangeLabel: periodRangeLabel(dto.start_date, dto.end_date),
    totalTokensLabel: formatCompact(dto.totals.total_tokens),
    totalUnit: phrases.totalUnit,
    totalCostLabel:
      dto.totals.cost != null && dto.totals.cost > 0 ? formatUsdAmount(dto.totals.cost) : null,
    comments,
    days: dto.days.map((day, index) => ({
      label: barLabel(dto, day.date, index),
      tokens: day.total_tokens,
    })),
    sources: dto.sources.map((slice, index) => ({
      label: sourceLabel(slice.name),
      pct: slice.pct,
      color: SHARE_COLORS[index % SHARE_COLORS.length] ?? SHARE_COLORS[0],
    })),
    stats,
    cursorAccount: cursorAccountCopy(dto.cursor_account),
  };
}

function cursorAccountCopy(row: ReportDto["cursor_account"]): PosterCursorAccount | null {
  if (row == null || row.total_tokens <= 0) {
    return null;
  }
  const tokensLabel = formatCompact(row.total_tokens);
  const costLabel = row.cost != null && row.cost > 0 ? formatUsdAmount(row.cost) : null;
  const named = namedModels(row.models);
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

function topSessionAmount(insight: Extract<ReportInsight, { kind: "top_session" }>): string {
  if (insight.by === "cost" && insight.cost != null) {
    return formatUsdAmount(insight.cost);
  }
  return formatCompact(insight.total_tokens);
}

function topSessionProject(insight: Extract<ReportInsight, { kind: "top_session" }>): string | null {
  const project = insight.project?.trim();
  return project ? projectLabel(project) : null;
}

function namedModels(models: string[]): string[] {
  return models.filter((name) => name !== "" && name !== "（未标注）");
}

function modelRankLabel(count: number): string {
  if (count <= 1) {
    return t("模型");
  }
  return t("模型 Top {count}", { count });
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
