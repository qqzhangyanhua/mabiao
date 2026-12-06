import { parseDateValue, toDateValue } from "./calendar";
import type { WorkSegment, WorkTimelineDto } from "../types";
import { t } from "../i18n/index";

export type TimelineSpan = "day" | "week";

export function shiftTimelineDay(day: string, delta: number): string {
  const date = parseDateValue(day) ?? new Date();
  date.setDate(date.getDate() + delta);
  return toDateValue(date);
}

/** 含锚点在内、向前连续 7 个本地日历日，从早到晚。 */
export function weekDaysEnding(day: string): string[] {
  return Array.from({ length: 7 }, (_, index) => shiftTimelineDay(day, index - 6));
}

/** 当天片段费用合计。没有任何金额时返回 null。 */
export function timelineDayCost(segments: readonly WorkSegment[]): number | null {
  const costs = segments.flatMap((segment) => (segment.cost == null ? [] : [segment.cost]));
  if (costs.length === 0) {
    return null;
  }
  return costs.reduce((sum, cost) => sum + cost, 0);
}

/** 按片段开始时刻的本地小时汇总，供当日 Token / 费用走势。不足两个点时不画。 */
export function timelineDaySparks(segments: readonly WorkSegment[]): {
  tokens: number[];
  cost: number[];
} {
  const tokens = Array.from({ length: 24 }, () => 0);
  const cost = Array.from({ length: 24 }, () => 0);
  let priced = false;
  for (const segment of segments) {
    const hour = new Date(segment.start).getHours();
    if (!Number.isInteger(hour) || hour < 0 || hour > 23) {
      continue;
    }
    tokens[hour] += segment.total_tokens;
    if (segment.cost != null) {
      priced = true;
      cost[hour] += segment.cost;
    }
  }
  return {
    tokens: sparkWindow(tokens),
    cost: priced ? sparkWindow(cost) : [],
  };
}

function sparkWindow(values: number[]): number[] {
  const start = values.findIndex((value) => value !== 0);
  if (start < 0) {
    return [];
  }
  let end = values.length - 1;
  while (end > start && values[end] === 0) {
    end -= 1;
  }
  const window = values.slice(start, end + 1);
  return window.length >= 2 ? window : [0, window[0] ?? 0];
}

export const TIMELINE_EXPORT_HEADERS = [
  "日期",
  "来源",
  "会话 ID",
  "项目",
  "模型",
  "开始",
  "结束",
  "Token",
  "费用",
  "未定价",
] as const;

export function timelineExportRows(
  days: readonly { day: string; segments: readonly WorkSegment[] }[],
): (string | number)[][] {
  return days.flatMap(({ day, segments }) =>
    segments.map((segment) => [
      day,
      segment.source,
      segment.session_id,
      segment.project,
      segment.model,
      segment.start,
      segment.end,
      segment.total_tokens,
      segment.cost ?? "",
      segment.unpriced ? t("是") : t("否"),
    ]),
  );
}

export function anchorTimeline(days: readonly WorkTimelineDto[], day: string): WorkTimelineDto | null {
  return days.find((item) => item.day === day) ?? days[days.length - 1] ?? null;
}
