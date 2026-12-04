import type { EChartsOption, LineSeriesOption } from "echarts";
import { t } from "../i18n/index";
import type { ConversationContextSeries, ConversationContextTurn } from "../types";

const WATCH_PERCENT = 75;
const ALERT_PERCENT = 90;

type Point = [string, number | null];

/** 有上限的轮次画百分比，没有上限的轮次单独画原始 token，两套数不共用一根轴。 */
export function contextSeriesOption(series: ConversationContextSeries): EChartsOption | null {
  if (series.turns.length === 0) {
    return null;
  }
  const hasPercent = series.turns.some((turn) => turn.max_input_tokens != null);
  const hasRaw = series.turns.some((turn) => turn.max_input_tokens == null);
  const mixed = hasPercent && hasRaw;
  const lines: LineSeriesOption[] = [];
  if (hasPercent) {
    const points = series.turns.map((turn) => percentPoint(turn));
    lines.push(
      line(series, points, (turn) => turn.max_input_tokens != null, {
        yAxisIndex: mixed ? 0 : undefined,
        markLine: thresholdAndCompactionLines(series, false),
      }),
    );
  }
  if (hasRaw) {
    const points = series.turns.map((turn) => rawPoint(turn));
    lines.push(
      line(series, points, (turn) => turn.max_input_tokens == null, {
        yAxisIndex: mixed ? 1 : undefined,
        markLine: mixed ? undefined : thresholdAndCompactionLines(series, true),
      }),
    );
  }
  return {
    tooltip: { trigger: "axis" },
    grid: { left: 8, right: 16, top: 28, bottom: 8, containLabel: true },
    xAxis: { type: "time" },
    yAxis: mixed
      ? [
          { type: "value", name: "%" },
          { type: "value" },
        ]
      : { type: "value", name: hasPercent ? "%" : undefined },
    series: lines,
  };
}

function percentPoint(turn: ConversationContextTurn): Point {
  return [turn.occurred_at, turn.max_input_tokens == null ? null : (turn.percent ?? 0)];
}

function rawPoint(turn: ConversationContextTurn): Point {
  return [turn.occurred_at, turn.max_input_tokens == null ? turn.active_tokens : null];
}

function line(
  series: ConversationContextSeries,
  points: Point[],
  drawnHere: (turn: ConversationContextTurn) => boolean,
  extra: Pick<LineSeriesOption, "yAxisIndex" | "markLine">,
): LineSeriesOption {
  return {
    type: "line",
    name: t("上下文水位"),
    showSymbol: series.turns.length <= 48,
    data: points,
    markPoint: modelSwitchPoints(series, points, drawnHere),
    ...extra,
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
  drawnHere: (turn: ConversationContextTurn) => boolean,
): LineSeriesOption["markPoint"] {
  const data: Array<{ name: string; coord: [string, number] }> = [];
  for (let index = 1; index < series.turns.length; index += 1) {
    const previous = series.turns[index - 1];
    const turn = series.turns[index];
    if (!previous || !turn || previous.model === turn.model || !drawnHere(turn)) {
      continue;
    }
    const coord = points[index];
    if (!coord || coord[1] == null) {
      continue;
    }
    data.push({ name: t("切换到 {v0}", { v0: turn.model }), coord: [coord[0], coord[1]] });
  }
  if (data.length === 0) {
    return undefined;
  }
  return { data };
}
