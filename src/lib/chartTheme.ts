import type { EChartsOption } from "echarts";
import type {
  ApplicationEfficiency,
  ApplicationTrendPoint,
  CodeVolumeDailyPoint,
  CursorSessionDailyPoint,
  NamedAmount,
  ProviderChannel,
  ProviderRow,
  ProviderTrendPoint,
  SeriesPoint,
} from "../types";
import { chartClickDataIndex } from "./chartClick";
import { formatCompact, formatUsd, formatUsdAmount } from "./format";
import type { ResolvedTheme } from "../hooks/useTheme";
import { t } from "../i18n/index";

export type ChartTheme = ResolvedTheme;

export const modelPalette = [
  "#8b6cff",
  "#3b82f6",
  "#22d3ee",
  "#64748b",
  "#f59e0b",
  "#34d399",
  "#f472b6",
];

/** 模型环图把 Top 3 之外的用量合并到这一扇区；点选时不应写入模型筛选。 */
export const MODEL_OTHER_SLICE = "其他";

const palettes: Record<
  ChartTheme,
  {
    input: string;
    output: string;
    cacheRead: string;
    cacheCreation: string;
    reasoning: string;
    axis: string;
    text: string;
    axisLabel: string;
    split: string;
    tooltipBg: string;
    tooltipBorder: string;
    tooltipText: string;
    centerValue: string;
    emptySlice: string;
  }
> = {
  dark: {
    input: "#8b6cff",
    output: "#22d3ee",
    cacheRead: "#34d399",
    cacheCreation: "#f59e0b",
    reasoning: "#f472b6",
    axis: "rgba(148, 163, 184, 0.28)",
    text: "#8b97ab",
    axisLabel: "#c9d4e5",
    split: "rgba(148, 163, 184, 0.08)",
    tooltipBg: "#121a2b",
    tooltipBorder: "rgba(255,255,255,0.08)",
    tooltipText: "#e8eef7",
    centerValue: "#f3f6fb",
    emptySlice: "rgba(148,163,184,0.18)",
  },
  light: {
    input: "#7c5cff",
    output: "#0e7490",
    cacheRead: "#047857",
    cacheCreation: "#d97706",
    reasoning: "#db2777",
    axis: "rgba(71, 85, 105, 0.25)",
    text: "#64748b",
    axisLabel: "#334155",
    split: "rgba(71, 85, 105, 0.1)",
    tooltipBg: "#ffffff",
    tooltipBorder: "rgba(15,23,42,0.1)",
    tooltipText: "#0f172a",
    centerValue: "#0f172a",
    emptySlice: "rgba(100,116,139,0.18)",
  },
};

export function chartPalette(theme: ChartTheme = "dark") {
  return palettes[theme];
}

function paletteFor(theme: ChartTheme = "dark") {
  return palettes[theme];
}

function tooltipBase(theme: ChartTheme) {
  const p = paletteFor(theme);
  return {
    backgroundColor: p.tooltipBg,
    borderColor: p.tooltipBorder,
    textStyle: { color: p.tooltipText, fontSize: 12 },
  };
}

function seriesPointTooltip(points: SeriesPoint[]) {
  return (raw: unknown): string => {
    const items = Array.isArray(raw) ? raw : [raw];
    const index = chartClickDataIndex(items[0]);
    const point = index == null ? undefined : points[index];
    if (!point) {
      return "";
    }
    const lines = [
      formatBucket(point.bucket),
      t("总量 {v0}", { v0: formatCompact(point.total_tokens) }),
      t("输入 {v0}", { v0: formatCompact(point.input_tokens) }),
      t("输出 {v0}", { v0: formatCompact(point.output_tokens) }),
      t("缓存 {v0}", { v0: formatCompact(point.cache_read_tokens + point.cache_creation_tokens) }),
      t("推理 {v0}", { v0: formatCompact(point.reasoning_tokens) }),
    ];
    if (point.cost != null) {
      lines.push(t("费用 {v0}", { v0: formatUsd(point.cost, false) }));
    }
    return lines.join("<br/>");
  };
}

export function areaTrendOption(points: SeriesPoint[], theme: ChartTheme = "dark"): EChartsOption {
  const p = paletteFor(theme);
  const showSymbol = points.length <= 48;
  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
      formatter: seriesPointTooltip(points),
    },
    legend: {
      data: [t("输入 Token"), t("输出 Token")],
      top: 0,
      right: 32,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: p.text, fontSize: 11 },
    },
    grid: { left: 8, right: 8, top: 30, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      boundaryGap: false,
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      axisLine: { show: false },
      axisTick: { show: false },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (v: number) => formatCompact(v),
      },
    },
    series: [
      {
        name: t("输入 Token"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol,
        cursor: "pointer",
        data: points.map((point) => point.input_tokens),
        lineStyle: { width: 2.4, color: p.input },
        itemStyle: { color: p.input },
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
      {
        name: t("输出 Token"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol,
        cursor: "pointer",
        data: points.map((point) => point.output_tokens),
        lineStyle: { width: 2.4, color: p.output },
        itemStyle: { color: p.output },
        areaStyle: {
          color: {
            type: "linear",
            x: 0,
            y: 0,
            x2: 0,
            y2: 1,
            colorStops: [
              { offset: 0, color: "rgba(34,211,238,0.32)" },
              { offset: 1, color: "rgba(34,211,238,0.02)" },
            ],
          },
        },
      },
    ],
  };
}

export function cursorSessionDailyOption(
  points: CursorSessionDailyPoint[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
    },
    legend: {
      data: [t("会话数"), t("轮次数")],
      top: 0,
      right: 32,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: p.text, fontSize: 11 },
    },
    grid: { left: 8, right: 8, top: 30, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      boundaryGap: false,
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      axisLine: { show: false },
      axisTick: { show: false },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (v: number) => formatCompact(v),
      },
    },
    series: [
      {
        name: t("会话数"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol: true,
        data: points.map((point) => point.session_count),
        lineStyle: { width: 2.4, color: p.input },
        itemStyle: { color: p.input },
      },
      {
        name: t("轮次数"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol: true,
        data: points.map((point) => point.turn_count),
        lineStyle: { width: 2.4, color: p.output },
        itemStyle: { color: p.output },
      },
    ],
  };
}

export function codeVolumeDailyOption(
  points: CodeVolumeDailyPoint[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
    },
    legend: {
      data: [t("新增行"), t("删除行"), t("AI 生成行")],
      top: 0,
      right: 32,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: p.text, fontSize: 11 },
    },
    grid: { left: 8, right: 8, top: 30, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      boundaryGap: false,
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      axisLine: { show: false },
      axisTick: { show: false },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (v: number) => formatCompact(v),
      },
    },
    series: [
      {
        name: t("新增行"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol: true,
        data: points.map((point) => point.lines_added),
        lineStyle: { width: 2.4, color: p.input },
        itemStyle: { color: p.input },
      },
      {
        name: t("删除行"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol: true,
        data: points.map((point) => point.lines_deleted),
        lineStyle: { width: 2.4, color: p.output },
        itemStyle: { color: p.output },
      },
      {
        name: t("AI 生成行"),
        type: "line",
        smooth: 0.35,
        symbol: "circle",
        symbolSize: 7,
        showSymbol: true,
        data: points.map((point) => point.composer_lines_added),
        lineStyle: { width: 2.4, color: "#f59e0b" },
        itemStyle: { color: "#f59e0b" },
      },
    ],
  };
}

export function barTrendOption(points: SeriesPoint[], theme: ChartTheme = "dark"): EChartsOption {
  const p = paletteFor(theme);
  return {
    tooltip: { ...tooltipBase(theme), trigger: "axis" },
    grid: { left: 8, right: 8, top: 16, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (v: number) => formatCompact(v),
      },
    },
    series: [
      {
        type: "bar",
        name: "token",
        data: points.map((point) => point.total_tokens),
        barMaxWidth: 28,
        itemStyle: {
          color: {
            type: "linear",
            x: 0,
            y: 0,
            x2: 0,
            y2: 1,
            colorStops: [
              { offset: 0, color: "#8b6cff" },
              { offset: 1, color: "#3b82f6" },
            ],
          },
          borderRadius: [6, 6, 0, 0],
        },
      },
    ],
  };
}

export function applicationStackedTrendOption(
  points: ApplicationTrendPoint[],
  applications: ApplicationEfficiency[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
      axisPointer: { type: "shadow" },
    },
    legend: { show: false },
    grid: { left: 8, right: 18, top: 16, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      name: "Token",
      nameTextStyle: { color: p.text, fontSize: 11 },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (value: number) => formatCompact(value),
      },
    },
    series: applications.map((application, index) => ({
      name: application.application,
      type: "bar",
      stack: "applications",
      barMaxWidth: 38,
      emphasis: { focus: "series" },
      itemStyle: {
        color: modelPalette[index % modelPalette.length],
        borderRadius: index === applications.length - 1 ? [5, 5, 0, 0] : 0,
      },
      data: points.map((point) => point.values[application.source] ?? 0),
    })),
  };
}

export const providerTrendPalette = [
  "#8b6cff",
  "#22d3ee",
  "#34d399",
  "#3b82f6",
  "#f59e0b",
  "#f472b6",
];

const PROVIDER_UNLABELED_COLOR = "#94a3b8";
const PROVIDER_OTHER_COLOR = "#64748b";
const MAX_PROVIDER_TREND_SERIES = 6;

export type ProviderTrendMetric = "tokens" | "cost";

export type ProviderTrendSeriesItem = {
  key: string;
  label: string;
  color: string;
  isOther: boolean;
  channel?: ProviderChannel;
  provider?: string;
};

export type ProviderDonutSlice = {
  key: string;
  label: string;
  color: string;
  value: number;
  share: number;
  isOther: boolean;
  provider?: string;
  channel?: ProviderChannel;
};

/** 拆出接口趋势堆叠图与用量分布环图共用的图例与系列：前 6 个独立着色，未标注用中性灰，其余归入「其他接口」。 */
export function providerTrendSeries(providers: readonly ProviderRow[]): ProviderTrendSeriesItem[] {
  const top = providers.slice(0, MAX_PROVIDER_TREND_SERIES);
  let paletteIndex = 0;
  const items: ProviderTrendSeriesItem[] = top.map((row) => {
    const color =
      row.channel === "unlabeled"
        ? PROVIDER_UNLABELED_COLOR
        : providerTrendPalette[paletteIndex++ % providerTrendPalette.length];
    return {
      key: row.provider,
      label: row.display_name,
      color,
      isOther: false,
      channel: row.channel,
      provider: row.provider,
    };
  });
  if (providers.length > MAX_PROVIDER_TREND_SERIES) {
    items.push({
      key: "__other__",
      label: t("其他 {v0} 个接口", { v0: providers.length - MAX_PROVIDER_TREND_SERIES }),
      color: PROVIDER_OTHER_COLOR,
      isOther: true,
    });
  }
  return items;
}

/** 拆出接口用量分布环图扇区，颜色与趋势图一一对应。 */
export function providerDonutSlices(
  providers: readonly ProviderRow[],
  metric: ProviderTrendMetric,
): ProviderDonutSlice[] {
  const seriesItems = providerTrendSeries(providers);
  const byKey = new Map(providers.map((row) => [row.provider, row]));
  const topKeys = new Set(seriesItems.filter((item) => !item.isOther).map((item) => item.key));

  const raw = seriesItems.map((item) => {
    if (!item.isOther) {
      const row = byKey.get(item.key);
      const value = row ? (metric === "cost" ? (row.cost ?? 0) : row.total_tokens) : 0;
      return { ...item, value };
    }
    let value = 0;
    for (const row of providers) {
      if (!topKeys.has(row.provider)) {
        value += metric === "cost" ? (row.cost ?? 0) : row.total_tokens;
      }
    }
    return { ...item, value };
  });

  const total = raw.reduce((sum, item) => sum + Math.max(0, item.value), 0);
  return raw
    .filter((item) => item.value > 0)
    .map((item) => ({
      key: item.key,
      label: item.label,
      color: item.color,
      value: item.value,
      share: total > 0 ? item.value / total : 0,
      isOther: item.isOther,
      provider: item.provider,
      channel: item.channel,
    }));
}

export function providerDonutOption(
  slices: readonly ProviderDonutSlice[],
  metric: ProviderTrendMetric,
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  const hasData = slices.some((item) => item.value > 0);
  const data = hasData
    ? slices.filter((item) => item.value > 0)
    : [{ key: "__empty__", label: t("暂无"), value: 1, color: p.emptySlice, share: 0, isOther: true }];

  return {
    tooltip: hasData
      ? {
          ...tooltipBase(theme),
          trigger: "item",
          appendTo: "body",
          confine: false,
          position: donutTooltipPosition,
          extraCssText: "max-width:280px;white-space:normal;word-break:break-word;",
          formatter: (raw: unknown): string => {
            if (typeof raw !== "object" || raw == null || !("name" in raw) || !("value" in raw)) {
              return "";
            }
            const { name, value } = raw;
            const percent = "percent" in raw && typeof raw.percent === "number" ? raw.percent : 0;
            if (typeof name !== "string" || typeof value !== "number") {
              return "";
            }
            const formatted = metric === "cost" ? formatUsdAmount(value) : formatCompact(value);
            return `${name}<br/>${formatted} (${percent.toFixed(1)}%)`;
          },
        }
      : { show: false },
    series: [
      {
        type: "pie",
        radius: ["58%", "84%"],
        center: ["50%", "50%"],
        padAngle: data.length > 1 ? 1.5 : 0,
        avoidLabelOverlap: false,
        label: { show: false },
        labelLine: { show: false },
        silent: !hasData,
        emphasis: {
          scale: true,
          scaleSize: 4,
        },
        data: data.map((item) => ({
          name: item.isOther ? item.label : t(item.label),
          value: item.value,
          itemStyle: { color: item.color, borderRadius: data.length > 1 ? 4 : 0 },
        })),
      },
    ],
  };
}

function providerPointValue(
  point: ProviderTrendPoint,
  item: ProviderTrendSeriesItem,
  topKeys: ReadonlySet<string>,
  metric: ProviderTrendMetric,
): number {
  const map = metric === "cost" ? point.cost_values : point.token_values;
  if (!item.isOther) {
    return map[item.key] ?? 0;
  }
  let sum = 0;
  for (const [key, value] of Object.entries(map)) {
    if (!topKeys.has(key)) {
      sum += value;
    }
  }
  return sum;
}

export function providerStackedTrendOption(
  points: ProviderTrendPoint[],
  providers: ProviderRow[],
  metric: ProviderTrendMetric,
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  const seriesItems = providerTrendSeries(providers);
  const topKeys = new Set(seriesItems.filter((item) => !item.isOther).map((item) => item.key));
  const formatVal = (v: number) => (metric === "cost" ? formatUsdAmount(v) : formatCompact(v));

  const matrix = seriesItems.map((item) =>
    points.map((point) => providerPointValue(point, item, topKeys, metric)),
  );
  const topVisibleSeries = points.map((_, bucketIndex) => {
    for (let seriesIndex = seriesItems.length - 1; seriesIndex >= 0; seriesIndex -= 1) {
      if ((matrix[seriesIndex]?.[bucketIndex] ?? 0) > 0) {
        return seriesIndex;
      }
    }
    return -1;
  });

  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
      axisPointer: { type: "shadow" },
      formatter: (raw: unknown): string => {
        const items = Array.isArray(raw) ? raw : [raw];
        const index = chartClickDataIndex(items[0]);
        const point = index == null ? undefined : points[index];
        if (!point) {
          return "";
        }
        const totalLine =
          metric === "cost"
            ? t("合计 {v0}", { v0: point.total_cost == null ? "—" : formatUsdAmount(point.total_cost) })
            : t("合计 {v0}", { v0: formatCompact(point.total_tokens) });
        const lines = [formatBucket(point.bucket), totalLine];
        for (const item of seriesItems) {
          const val = providerPointValue(point, item, topKeys, metric);
          if (val <= 0) {
            continue;
          }
          const dot = `<span style="display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:6px;background:${item.color}"></span>`;
          lines.push(`${dot}${t(item.label)}: ${formatVal(val)}`);
        }
        return lines.join("<br/>");
      },
    },
    legend: { show: false },
    grid: { left: 8, right: 14, top: 22, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      data: points.map((point) => formatBucket(point.bucket)),
      axisLine: { lineStyle: { color: p.axis } },
      axisTick: { show: false },
      axisLabel: { color: p.text, fontSize: 11 },
    },
    yAxis: {
      type: "value",
      name: metric === "cost" ? t("费用 (USD)") : "Token",
      nameTextStyle: { color: p.text, fontSize: 11 },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (value: number) =>
          metric === "cost" ? (value === 0 ? "$0" : formatUsdAmount(value)) : formatCompact(value),
      },
    },
    series: seriesItems.map((item, seriesIndex) => ({
      name: t(item.label),
      type: "bar",
      stack: "providers",
      barMaxWidth: 34,
      emphasis: { focus: "series" },
      itemStyle: {
        color: item.color,
      },
      data: matrix[seriesIndex].map((value, bucketIndex) =>
        topVisibleSeries[bucketIndex] === seriesIndex && value > 0
          ? { value, itemStyle: { borderRadius: [6, 6, 0, 0] } }
          : value,
      ),
    })),
  };
}

export function breakdownBarOption(
  labels: string[],
  values: number[],
  theme: ChartTheme = "dark",
  metric: "tokens" | "cost" = "tokens",
): EChartsOption {
  const p = paletteFor(theme);
  return {
    tooltip: {
      ...tooltipBase(theme),
      trigger: "axis",
      axisPointer: { type: "shadow" },
      valueFormatter:
        metric === "cost"
          ? (value) => (typeof value === "number" ? formatUsdAmount(value) : String(value ?? ""))
          : (value) => (typeof value === "number" ? formatCompact(value) : String(value ?? "")),
    },
    grid: { left: 10, right: 28, top: 10, bottom: 34, containLabel: true },
    xAxis: {
      type: "value",
      name: metric === "cost" ? t("费用 (USD)") : t("Token 用量"),
      nameLocation: "middle",
      nameGap: 24,
      nameTextStyle: { color: p.text, fontSize: 11.5 },
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (v: number) =>
          metric === "cost" ? (v === 0 ? "$0" : formatUsdAmount(v)) : formatCompact(v),
      },
    },
    yAxis: {
      type: "category",
      data: labels,
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { color: p.axisLabel, fontSize: 12.5 },
    },
    series: [
      {
        type: "bar",
        data: values,
        barMaxWidth: 18,
        cursor: "pointer",
        itemStyle: {
          color: {
            type: "linear",
            x: 0,
            y: 0,
            x2: 1,
            y2: 0,
            colorStops: [
              { offset: 0, color: "#8b5cf6" },
              { offset: 1, color: "#22d3ee" },
            ],
          },
          borderRadius: [0, 9, 9, 0],
        },
      },
    ],
  };
}

const DONUT_TOOLTIP_GAP = 12;

export type DonutTooltipSize = {
  contentSize: number[];
  viewSize: number[];
};

/**
 * 环图只有 160px。ECharts 默认会按图表宽度把 tooltip 翻到指针左侧，
 * 再被 `.panel { overflow: hidden }` 裁掉长模型名。始终放到指针右侧（图例一侧），
 * 并由 `appendTo: "body"` 脱出裁切容器。
 */
export function donutTooltipPosition(
  point: number[],
  _params: unknown,
  _el: unknown,
  _rect: unknown,
  size: DonutTooltipSize,
): [number, number] {
  const pointerX = point[0] ?? 0;
  const pointerY = point[1] ?? 0;
  const tooltipH = size.contentSize[1] ?? 0;
  const viewH = size.viewSize[1] ?? 0;
  const x = pointerX + DONUT_TOOLTIP_GAP;
  let y = pointerY - tooltipH / 2;
  if (y < 0) {
    y = 0;
  } else if (y + tooltipH > viewH) {
    y = Math.max(0, viewH - tooltipH);
  }
  return [x, y];
}

function donutItemTooltip(raw: unknown): string {
  if (typeof raw !== "object" || raw == null || !("name" in raw) || !("value" in raw)) {
    return "";
  }
  const { name, value } = raw;
  const percent = "percent" in raw && typeof raw.percent === "number" ? raw.percent : 0;
  if (typeof name !== "string" || typeof value !== "number") {
    return "";
  }
  const shown = name === "其他" || name === "暂无" ? t(name) : name;
  return `${shown}<br/>${formatCompact(value)} (${percent.toFixed(1)}%)`;
}

export function donutOption(
  items: { name: string; value: number; color: string }[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = paletteFor(theme);
  const hasData = items.some((item) => item.value > 0);
  const slices = hasData
    ? items.filter((item) => item.value > 0)
    : [{ name: t("暂无"), value: 1, color: p.emptySlice }];
  return {
    tooltip: hasData
      ? {
          ...tooltipBase(theme),
          trigger: "item",
          appendTo: "body",
          confine: false,
          position: donutTooltipPosition,
          extraCssText: "max-width:280px;white-space:normal;word-break:break-word;",
          formatter: donutItemTooltip,
        }
      : { show: false },
    series: [
      {
        type: "pie",
        radius: ["52%", "78%"],
        center: ["50%", "50%"],
        avoidLabelOverlap: false,
        label: { show: false },
        labelLine: { show: false },
        silent: !hasData,
        data: slices.map((item) => ({
          name: item.name,
          value: item.value,
          itemStyle: { color: item.color, borderWidth: 0 },
        })),
      },
    ],
  };
}

export function modelSlices(rows: NamedAmount[]): { name: string; value: number; color: string }[] {
  const top = rows.slice(0, 3);
  const rest = rows.slice(3);
  const items = top.map((row, i) => ({
    name: row.name,
    value: row.total_tokens,
    color: modelPalette[i] ?? "#64748b",
  }));
  const restTotal = rest.reduce((sum, row) => sum + row.total_tokens, 0);
  if (restTotal > 0) {
    items.push({ name: MODEL_OTHER_SLICE, value: restTotal, color: modelPalette[3] ?? "#64748b" });
  }
  return items;
}

export function formatBucket(bucket: string): string {
  if (/^\d{4}-\d{2}-\d{2}T\d{2}$/.test(bucket)) {
    return `${bucket.slice(5, 10)} ${bucket.slice(11, 13)}:00`;
  }
  if (/^\d{4}-\d{2}-\d{2}$/.test(bucket)) {
    return bucket.slice(5);
  }
  return bucket;
}
