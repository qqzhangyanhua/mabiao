import type { WorkNotesRange, WorkNotesRangeKind } from "../types";
import { parseDateValue, toDateValue } from "./calendar";
import { inclusiveDayCount, mondayOf, shiftDateValue, todayDateValue } from "./reportPeriod";
import { t } from "../i18n/index";

export { todayDateValue };

export const WORK_NOTES_CUSTOM_MAX_DAYS = 31;

export function thisWeekStartDate(today = new Date()): string {
  return toDateValue(mondayOf(today));
}

export function thisMonthStartDate(today = new Date()): string {
  return toDateValue(new Date(today.getFullYear(), today.getMonth(), 1));
}

export function clampWorkNotesCustomRange(
  from: string,
  to: string,
  today = new Date(),
  edited: "from" | "to" = "to",
): { from: string; to: string } {
  const todayValue = todayDateValue(today);
  let fromValue = parseDateValue(from) ? from : todayValue;
  let toValue = parseDateValue(to) ? to : todayValue;
  if (fromValue > todayValue) {
    fromValue = todayValue;
  }
  if (toValue > todayValue) {
    toValue = todayValue;
  }
  if (fromValue > toValue) {
    const swap = fromValue;
    fromValue = toValue;
    toValue = swap;
  }
  const count = inclusiveDayCount(fromValue, toValue) ?? 1;
  if (count <= WORK_NOTES_CUSTOM_MAX_DAYS) {
    return { from: fromValue, to: toValue };
  }
  if (edited === "from") {
    fromValue = shiftDateValue(toValue, -(WORK_NOTES_CUSTOM_MAX_DAYS - 1)) ?? fromValue;
    return { from: fromValue, to: toValue };
  }
  let nextTo = shiftDateValue(fromValue, WORK_NOTES_CUSTOM_MAX_DAYS - 1) ?? toValue;
  if (nextTo > todayValue) {
    nextTo = todayValue;
    fromValue = shiftDateValue(nextTo, -(WORK_NOTES_CUSTOM_MAX_DAYS - 1)) ?? fromValue;
  }
  return { from: fromValue, to: nextTo };
}

function earlierDate(a: string, b: string): string {
  return a < b ? a : b;
}

export function workNotesCustomPickerBounds(
  from: string,
  to: string,
  today = new Date(),
): { fromMin: string; fromMax: string; toMin: string; toMax: string } {
  const todayValue = todayDateValue(today);
  const earliestFrom = shiftDateValue(to, -(WORK_NOTES_CUSTOM_MAX_DAYS - 1)) ?? to;
  const latestTo = shiftDateValue(from, WORK_NOTES_CUSTOM_MAX_DAYS - 1) ?? from;
  return {
    fromMin: earliestFrom,
    fromMax: earlierDate(to, todayValue),
    toMin: from,
    toMax: earlierDate(latestTo, todayValue),
  };
}

export function workNotesRangePayload(
  kind: WorkNotesRangeKind,
  customFrom: string,
  customTo: string,
): WorkNotesRange {
  if (kind === "custom") {
    return { kind, from: customFrom, to: customTo };
  }
  return { kind };
}

export function workNotesRangeKindLabel(kind: WorkNotesRangeKind): string {
  if (kind === "today") {
    return t("今天");
  }
  if (kind === "this_month") {
    return t("本月");
  }
  if (kind === "custom") {
    return t("区间");
  }
  return t("本周");
}

export function workNotesHistoryDateLabel(start: string, end: string): string {
  const from = parseDateValue(start);
  const to = parseDateValue(end);
  if (!from || !to) {
    return start === end ? start : t("{v0} 至 {v1}", { v0: start, v1: end });
  }
  const fromText = t("{v0}月{v1}日", { v0: from.getMonth() + 1, v1: from.getDate() });
  const toText = t("{v0}月{v1}日", { v0: to.getMonth() + 1, v1: to.getDate() });
  if (start === end) {
    return fromText;
  }
  if (from.getFullYear() !== to.getFullYear()) {
    return t("{v0}年{v1} – {v2}年{v3}", { v0: from.getFullYear(), v1: fromText, v2: to.getFullYear(), v3: toText });
  }
  return `${fromText} – ${toText}`;
}

export function workNotesRangeCopy(kind: WorkNotesRangeKind): {
  help: string;
  emptyHint: string;
} {
  if (kind === "today") {
    return {
      help: t("今天 00:00 到此刻。"),
      emptyHint: t("换一段时间再试，或先去对话记录确认有正文。"),
    };
  }
  if (kind === "this_month") {
    return {
      help: t("本月 1 号 00:00 到此刻。"),
      emptyHint: t("换一段时间再试，或先去对话记录确认有正文。"),
    };
  }
  if (kind === "custom") {
    return {
      help: t("自选起止日，含首尾两天，最长 {v0} 天，不能选到未来。", { v0: WORK_NOTES_CUSTOM_MAX_DAYS }),
      emptyHint: t("可以改起止日期，或先去对话记录确认有正文。"),
    };
  }
  return {
    help: t("本周一 00:00 到此刻。"),
    emptyHint: t("选一段时间后点生成。区间内的对话会交给本机 Codex 总结。"),
  };
}
