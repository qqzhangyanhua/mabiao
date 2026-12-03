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
