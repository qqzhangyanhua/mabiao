import type { EChartsOption, LineSeriesOption } from "echarts";
import { t } from "../i18n/index";
import type { ConversationContextSeries } from "../types";

const WATCH_PERCENT = 75;
const ALERT_PERCENT = 90;

type Point = [string, number];

/** 有任一模型没有输入上限时整图改画原始 token，不画百分比和 75/90 线。 */
export function contextSeriesOption(series: ConversationContextSeries): EChartsOption | null {
  if (series.turns.length === 0) {
    return null;
  }
  const raw = series.turns.some((turn) => turn.max_input_tokens == null);
  const points: Point[] = series.turns.map((turn) => [
    turn.occurred_at,
    raw ? turn.active_tokens : (turn.percent ?? 0),
  ]);
  const line: LineSeriesOption = {
    type: "line",
    name: t("上下文水位"),
    showSymbol: series.turns.length <= 48,
    data: points,
    markLine: thresholdAndCompactionLines(series, raw),
    markPoint: modelSwitchPoints(series, points),
  };
  return {
    tooltip: { trigger: "axis" },
    grid: { left: 8, right: 16, top: 28, bottom: 8, containLabel: true },
    xAxis: { type: "time" },
    yAxis: { type: "value", name: raw ? undefined : "%" },
    series: [line],
  };
}

function thresholdAndCompactionLines(
  series: ConversationContextSeries,
  raw: boolean,
): LineSeriesOption["markLine"] {
  const data: Array<{ yAxis?: number; xAxis?: string; name: string }> = [];
  if (!raw) {
    data.push({ yAxis: WATCH_PERCENT, name: t("预警 75%") });
    data.push({ yAxis: ALERT_PERCENT, name: t("告警 90%") });
  }
  for (const mark of series.compactions) {
    data.push({ xAxis: mark.occurred_at, name: t("压缩") });
  }
  if (data.length === 0) {
    return undefined;
  }
  return { symbol: ["none", "none"], data };
}

function modelSwitchPoints(
  series: ConversationContextSeries,
  points: Point[],
): LineSeriesOption["markPoint"] {
  const data: Array<{ name: string; coord: Point }> = [];
  for (let index = 1; index < series.turns.length; index += 1) {
    const previous = series.turns[index - 1];
    const turn = series.turns[index];
    if (!previous || !turn || previous.model === turn.model) {
      continue;
    }
    const coord = points[index];
    if (!coord) {
      continue;
    }
    data.push({ name: t("切换到 {v0}", { v0: turn.model }), coord });
  }
  if (data.length === 0) {
    return undefined;
  }
  return { data };
}
