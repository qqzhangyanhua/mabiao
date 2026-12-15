import type { EChartsOption, LineSeriesOption } from "echarts";
import { t } from "../i18n/index";
import type { ConversationContextSeries, ConversationContextTurn } from "../types";
import { formatCompact } from "./format";

const WATCH_PERCENT = 75;
const ALERT_PERCENT = 90;
const WATCH_TURNS = 5;
const ALERT_TURNS = 2;

export type ContextHeadroomKind =
  | "estimated"
  | "at_limit"
  | "no_growth_sample"
  | "unknown_window";

export type ContextHeadroomTone = "ok" | "watch" | "alert" | "muted";

export type ContextHeadroom = {
  kind: ContextHeadroomKind;
  tone: ContextHeadroomTone;
  model: string;
  currentTokens: number;
  maxInputTokens: number | null;
  currentPercent: number | null;
  remainingTokens: number | null;
  medianGrowthTokens: number | null;
  growthSampleCount: number;
  estimatedTurns: number | null;
  belowOneTurn: boolean;
};

export type ContextHeadroomDisplay = {
  badge: string;
  detail: string;
  tone: ContextHeadroomTone;
};

/**
 * 基于本会话相邻轮次正增长的中位数与当前模型 `max_input_tokens` 推算触顶轮数。
 * 窗口未知或无正增长样本时不臆造轮数。
 */
export function computeContextHeadroom(
  series: ConversationContextSeries,
): ContextHeadroom | null {
  const lastTurn = series.turns[series.turns.length - 1];
  if (!lastTurn) {
    return null;
  }
  const currentTokens =
    Number.isFinite(lastTurn.active_tokens) && lastTurn.active_tokens > 0
      ? lastTurn.active_tokens
      : 0;
  const maxInputTokens =
    lastTurn.max_input_tokens != null &&
    Number.isFinite(lastTurn.max_input_tokens) &&
    lastTurn.max_input_tokens > 0
      ? lastTurn.max_input_tokens
      : null;

  const positiveDeltas: number[] = [];
  for (let index = 1; index < series.turns.length; index += 1) {
    const previous = series.turns[index - 1];
    const current = series.turns[index];
    if (!previous || !current) {
      continue;
    }
    const delta = current.active_tokens - previous.active_tokens;
    if (Number.isFinite(delta) && delta > 0) {
      positiveDeltas.push(delta);
    }
  }
  const medianGrowthTokens = medianPositive(positiveDeltas);
  const growthSampleCount = positiveDeltas.length;

  if (maxInputTokens === null) {
    return {
      kind: "unknown_window",
      tone: "muted",
      model: lastTurn.model,
      currentTokens,
      maxInputTokens: null,
      currentPercent: null,
      remainingTokens: null,
      medianGrowthTokens,
      growthSampleCount,
      estimatedTurns: null,
      belowOneTurn: false,
    };
  }

  const currentPercent = (currentTokens / maxInputTokens) * 100;
  const remainingTokens = Math.max(0, maxInputTokens - currentTokens);

  if (remainingTokens <= 0) {
    return {
      kind: "at_limit",
      tone: "alert",
      model: lastTurn.model,
      currentTokens,
      maxInputTokens,
      currentPercent,
      remainingTokens: 0,
      medianGrowthTokens,
      growthSampleCount,
      estimatedTurns: 0,
      belowOneTurn: false,
    };
  }

  if (medianGrowthTokens === null) {
    return {
      kind: "no_growth_sample",
      tone: percentTone(currentPercent),
      model: lastTurn.model,
      currentTokens,
      maxInputTokens,
      currentPercent,
      remainingTokens,
      medianGrowthTokens: null,
      growthSampleCount: 0,
      estimatedTurns: null,
      belowOneTurn: false,
    };
  }

  const rawTurns = remainingTokens / medianGrowthTokens;
  const belowOneTurn = rawTurns < 1;
  const estimatedTurns = belowOneTurn ? 0 : Math.floor(rawTurns);
  const tone: ContextHeadroomTone =
    belowOneTurn || currentPercent >= ALERT_PERCENT || estimatedTurns <= ALERT_TURNS
      ? "alert"
      : currentPercent >= WATCH_PERCENT || estimatedTurns <= WATCH_TURNS
        ? "watch"
        : "ok";

  return {
    kind: "estimated",
    tone,
    model: lastTurn.model,
    currentTokens,
    maxInputTokens,
    currentPercent,
    remainingTokens,
    medianGrowthTokens,
    growthSampleCount,
    estimatedTurns,
    belowOneTurn,
  };
}

export function formatContextHeadroom(headroom: ContextHeadroom): ContextHeadroomDisplay {
  const medianText =
    headroom.medianGrowthTokens != null
      ? formatCompact(Math.round(headroom.medianGrowthTokens))
      : null;

  if (headroom.kind === "estimated") {
    const remainingText = formatCompact(headroom.remainingTokens ?? 0);
    return {
      badge: headroom.belowOneTurn
        ? t("不足 1 轮触顶")
        : t("约剩 {v0} 轮触顶", { v0: headroom.estimatedTurns ?? 0 }),
      detail: t("剩余 {v0} tok · 中位增长 +{v1}/轮", {
        v0: remainingText,
        v1: medianText ?? "0",
      }),
      tone: headroom.tone,
    };
  }

  if (headroom.kind === "at_limit") {
    return {
      badge: t("已触顶"),
      detail: medianText
        ? t("剩余 0 tok · 中位增长 +{v0}/轮", { v0: medianText })
        : t("剩余 0 tok"),
      tone: headroom.tone,
    };
  }

  if (headroom.kind === "no_growth_sample") {
    return {
      badge: t("剩余 {v0} tok", { v0: formatCompact(headroom.remainingTokens ?? 0) }),
      detail: t("暂无正增长样本"),
      tone: headroom.tone,
    };
  }

  const activeText = formatCompact(headroom.currentTokens);
  return {
    badge: t("模型输入上限未知"),
    detail: medianText
      ? t("当前水位 {v0} tok · 中位增长 +{v1}/轮", { v0: activeText, v1: medianText })
      : t("当前水位 {v0} tok", { v0: activeText }),
    tone: headroom.tone,
  };
}

function medianPositive(values: number[]): number | null {
  if (values.length === 0) {
    return null;
  }
  const sorted = [...values].sort((left, right) => left - right);
  const middle = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) {
    return sorted[middle] ?? null;
  }
  const left = sorted[middle - 1];
  const right = sorted[middle];
  return left != null && right != null ? (left + right) / 2 : null;
}

function percentTone(percent: number): ContextHeadroomTone {
  if (percent >= ALERT_PERCENT) {
    return "alert";
  }
  if (percent >= WATCH_PERCENT) {
    return "watch";
  }
  return "ok";
}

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
