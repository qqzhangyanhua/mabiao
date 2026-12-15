import type { EChartsOption } from "echarts";
import type { SeriesPoint } from "../types";
import { chartClickDataIndex } from "./chartClick";
import { chartPalette, formatBucket, type ChartTheme } from "./chartTheme";
import { deltaPct, formatCompact, formatUsd, formatUsdCompact } from "./format";
import { applyMonotoneSplineLines } from "./monotoneSpline";
import { displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";
import { cacheTokens } from "./trendStats";
import { t } from "../i18n/index";

export const TREND_METRICS = [
  { value: "total", label: "总量" },
  { value: "input", label: "输入" },
  { value: "output", label: "输出" },
  { value: "cache", label: "缓存" },
  { value: "cost", label: "费用" },
] as const;

export type TrendMetric = (typeof TREND_METRICS)[number]["value"];

/** 总量跟随桌面口径。缓存是读与创建之和。费用 null 是未知，0 是已知零。 */
export function metricValue(
  point: SeriesPoint,
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): number | null {
  switch (metric) {
    case "total":
      return displayedTokens(point, basis);
    case "input":
      return point.input_tokens;
    case "output":
      return point.output_tokens;
    case "cache":
      return cacheTokens(point);
    case "cost":
      return point.cost;
  }
}

/** 分母是有数据的桶。费用里 null 不算，0 算。空日历档不在 points 里，不参与。 */
export function metricMean(
  points: SeriesPoint[],
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): number | null {
  let sum = 0;
  let count = 0;
  for (const point of points) {
    const value = metricValue(point, metric, basis);
    if (value == null) {
      continue;
    }
    sum += value;
    count += 1;
  }
  if (count === 0) {
    return null;
  }
  return sum / count;
}

/** 平手留更早的桶，与 summarizeTrend 的 `>` 一致。未知费用不参与。 */
export function metricPeak(
  points: SeriesPoint[],
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): { bucket: string; value: number } | null {
  let peak: { bucket: string; value: number } | null = null;
  for (const point of points) {
    const value = metricValue(point, metric, basis);
    if (value == null) {
      continue;
    }
    if (peak == null || value > peak.value) {
      peak = { bucket: point.bucket, value };
    }
  }
  return peak;
}

export type MetricTableRow = {
  point: SeriesPoint;
  share: number | null;
  periodDelta: number | null;
};

/** 占比和环比只数有数据的桶。费用 null 跳过；0 保留。环比不看日历空档。 */
export function metricTableRows(
  points: SeriesPoint[],
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): MetricTableRow[] {
  let knownSum = 0;
  for (const point of points) {
    const value = metricValue(point, metric, basis);
    if (value != null) {
      knownSum += value;
    }
  }
  let previous: number | null = null;
  return points.map((point) => {
    const value = metricValue(point, metric, basis);
    if (value == null) {
      return { point, share: null, periodDelta: null };
    }
    const periodDelta = previous == null ? null : deltaPct(value, previous);
    previous = value;
    const share = knownSum === 0 ? 0 : (value / knownSum) * 100;
    return { point, share, periodDelta };
  });
}

export function metricTableRowsNewestFirst(
  points: SeriesPoint[],
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): MetricTableRow[] {
  return [...metricTableRows(points, metric, basis)].reverse();
}

const METRIC_SERIES_NAME: Record<TrendMetric, string> = {
  total: "总量",
  input: "输入",
  output: "输出",
  cache: "缓存",
  cost: "费用",
};

function metricTooltip(
  points: SeriesPoint[],
  metric: TrendMetric,
  previousSeries?: readonly { bucket: string; value: number | null }[],
  basis: TokenDisplayBasis = "with_cache",
) {
  return (raw: unknown): string => {
    const items = Array.isArray(raw) ? raw : [raw];
    const index = chartClickDataIndex(items[0]);
    const point = index == null ? undefined : points[index];
    if (!point) {
      return "";
    }
    const lines = [
      formatBucket(point.bucket),
      t("总量 {v0}", { v0: formatCompact(displayedTokens(point, basis)) }),
      t("输入 {v0}", { v0: formatCompact(point.input_tokens) }),
      t("输出 {v0}", { v0: formatCompact(point.output_tokens) }),
      t("缓存 {v0}", { v0: formatCompact(cacheTokens(point)) }),
      t("推理 {v0}", { v0: formatCompact(point.reasoning_tokens) }),
    ];
    if (metric === "cost") {
      lines.push(t("费用 {v0}", { v0: formatUsd(point.cost, point.cost == null) }));
    }
    const prev = index == null ? undefined : previousSeries?.[index];
    if (prev) {
      const formattedPrev =
        prev.value == null
          ? "—"
          : metric === "cost"
            ? formatUsd(prev.value, false)
            : formatCompact(prev.value);
      lines.push(t("上一周期 ({v0}) {v1}", { v0: formatBucket(prev.bucket), v1: formattedPrev }));
    }
    return lines.join("<br/>");
  };
}

/** 使用统计画当前指标线，可选叠加紧邻上一等长周期虚线。费用用 null 断开，0 画在 0。 */
export function metricTrendOption(
  points: SeriesPoint[],
  metric: TrendMetric,
  theme: ChartTheme = "dark",
  previousSeries?: readonly { bucket: string; value: number | null }[],
  basis: TokenDisplayBasis = "with_cache",
): EChartsOption {
  const palette = chartPalette(theme);
  const name = t(METRIC_SERIES_NAME[metric]);
  const showSymbol = points.length <= 48;
  const hasPrevious = Boolean(previousSeries && previousSeries.length > 0);
  const legendNames = hasPrevious ? [name, t("上一周期")] : [name];
  return applyMonotoneSplineLines({
    tooltip: {
      backgroundColor: palette.tooltipBg,
      borderColor: palette.tooltipBorder,
      textStyle: { color: palette.tooltipText, fontSize: 12 },
      trigger: "axis",
      formatter: metricTooltip(points, metric, previousSeries, basis),
    },
    legend: {
      data: legendNames,
      top: 0,
      right: 32,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: palette.text, fontSize: 11 },
    },
    grid: { left: 8, right: 8, top: 30, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      boundaryGap: false,
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: palette.axis } },
      axisTick: { show: false },
      axisLabel: { color: palette.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      axisLine: { show: false },
      axisTick: { show: false },
      splitLine: { lineStyle: { color: palette.split } },
      axisLabel: {
        color: palette.text,
        fontSize: 11,
        formatter: (value: number) =>
          metric === "cost" ? formatUsdCompact(value, false) : formatCompact(value),
      },
    },
    series: [
      {
        name,
        type: "line",
        smooth: false,
        symbol: "circle",
        symbolSize: 7,
        showSymbol,
        cursor: "pointer",
        connectNulls: false,
        data: points.map((point) => metricValue(point, metric, basis)),
        lineStyle: { width: 2.4, color: palette.input },
        itemStyle: { color: palette.input },
        areaStyle: {
          color: {
            type: "linear",
            x: 0,
            y: 0,
            x2: 0,
            y2: 1,
            colorStops: [
              { offset: 0, color: "rgba(139,108,255,0.38)" },
              { offset: 1, color: "rgba(139,108,255,0.02)" },
            ],
          },
        },
      },
      ...(previousSeries && previousSeries.length > 0
        ? [
            {
              name: t("上一周期"),
              type: "line" as const,
              smooth: false,
              symbol: "circle",
              symbolSize: 5,
              showSymbol,
              connectNulls: false,
              data: previousSeries.map((item) => item.value),
              lineStyle: { width: 1.8, type: "dashed" as const, color: palette.text },
              itemStyle: { color: palette.text },
            },
          ]
        : []),
    ],
  });
}
