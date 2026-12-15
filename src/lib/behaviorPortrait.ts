import type { EChartsOption } from "echarts";
import { t } from "../i18n/index";
import type {
  BehaviorHistogramDto,
  BehaviorPortraitDto,
  BehaviorToolCategory,
  BehaviorToolWeekDto,
  BehaviorTopToolDto,
  ContextHealthTag,
} from "../types";
import { chartClickDataIndex } from "./chartClick";
import { chartPalette, type ChartTheme } from "./chartTheme";
import { formatCompact, formatPercent, formatTokens } from "./format";

export const TOOL_CATEGORY_ORDER: readonly BehaviorToolCategory[] = [
  "read",
  "write",
  "search",
  "shell",
  "web",
  "agent",
  "plan",
  "mcp",
  "other",
] as const;

export const TOOL_CATEGORY_META: Record<
  BehaviorToolCategory,
  { labelKey: string; color: string }
> = {
  read: { labelKey: "读取", color: "#60a5fa" },
  write: { labelKey: "写入", color: "#34d399" },
  search: { labelKey: "搜索", color: "#22d3ee" },
  shell: { labelKey: "终端", color: "#f59e0b" },
  web: { labelKey: "网络", color: "#38bdf8" },
  agent: { labelKey: "代理", color: "#a78bfa" },
  plan: { labelKey: "规划", color: "#f472b6" },
  mcp: { labelKey: "MCP", color: "#fb7185" },
  other: { labelKey: "其他", color: "#94a3b8" },
};

export type HealthTagTone = "good" | "warn" | "info";

export const HEALTH_TAG_META: Record<
  ContextHealthTag,
  { labelKey: string; english: string; tone: HealthTagTone }
> = {
  cache_friendly: { labelKey: "缓存友好", english: "Cache-friendly", tone: "good" },
  cache_misses: { labelKey: "缓存偏低", english: "Cache misses", tone: "warn" },
  heavy_start: { labelKey: "起手偏重", english: "Heavy start", tone: "warn" },
  mcp_heavy: { labelKey: "MCP 偏重", english: "MCP-heavy", tone: "info" },
  fills_fast: { labelKey: "增长过快", english: "Fills fast", tone: "warn" },
  runs_near_full: { labelKey: "常近满窗", english: "Runs near full", tone: "warn" },
  compacts: { labelKey: "频繁压缩", english: "Compacts", tone: "info" },
  steady: { labelKey: "执行稳定", english: "Steady", tone: "good" },
  flaky: { labelKey: "工具易错", english: "Flaky", tone: "warn" },
};

function emptyHistogram(bins: readonly [string, string][]): BehaviorHistogramDto {
  return {
    bins: bins.map(([key, label]) => ({ key, label, count: 0, is_mode: false })),
    sample_count: 0,
    median: null,
  };
}

export const EMPTY_BEHAVIOR_PORTRAIT: BehaviorPortraitDto = {
  active_minutes: 0,
  heatmap_minutes: Array.from({ length: 168 }, () => 0),
  busiest_weekday: null,
  busiest_hour: null,
  busiest_minutes: 0,
  streak_days: 0,
  session_count: 0,
  session_token_median: null,
  session_token_p90: null,
  index_coverage: {
    indexed_sessions: 0,
    total_sessions: 0,
    bodyless_sessions: 0,
    pending_sessions: 0,
  },
  message_histogram: emptyHistogram([
    ["m_le_5", "≤ 5"],
    ["m_6_15", "6–15"],
    ["m_16_30", "16–30"],
    ["m_31_60", "31–60"],
    ["m_61_120", "61–120"],
    ["m_gt_120", "> 120"],
  ]),
  active_duration_histogram: emptyHistogram([
    ["d_lt_2m", "< 2m"],
    ["d_2_5m", "2–5m"],
    ["d_5_15m", "5–15m"],
    ["d_15_30m", "15–30m"],
    ["d_30_60m", "30–60m"],
    ["d_ge_60m", "≥ 60m"],
  ]),
  autonomy_histogram: emptyHistogram([
    ["a_0", "0"],
    ["a_0_1", "0–1"],
    ["a_1_3", "1–3"],
    ["a_3_8", "3–8"],
    ["a_8_20", "8–20"],
    ["a_gt_20", "> 20"],
  ]),
  total_tool_calls: 0,
  top_tools: [],
  tool_categories: [],
  tool_trend_weeks: [],
  top_skills: [],
  context_health: [],
};

export function toolCategoryLabel(category: BehaviorToolCategory): string {
  const meta = TOOL_CATEGORY_META[category];
  return category === "mcp" ? "MCP" : t(meta.labelKey);
}

export function healthTagLabel(tag: ContextHealthTag): string {
  return t(HEALTH_TAG_META[tag].labelKey);
}

export function healthScoreTone(score: number | null): "good" | "mid" | "warn" | "none" {
  if (score == null || !Number.isFinite(score)) {
    return "none";
  }
  if (score >= 75) return "good";
  if (score >= 50) return "mid";
  return "warn";
}

export function topToolsBarOption(
  tools: BehaviorTopToolDto[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = chartPalette(theme);
  const ordered = [...tools].reverse();
  return {
    tooltip: {
      backgroundColor: p.tooltipBg,
      borderColor: p.tooltipBorder,
      textStyle: { color: p.tooltipText, fontSize: 12 },
      trigger: "axis",
      axisPointer: { type: "shadow" },
      formatter: (raw: unknown): string => {
        const items = Array.isArray(raw) ? raw : [raw];
        const index = chartClickDataIndex(items[0]);
        const row = index == null ? undefined : ordered[index];
        if (!row) {
          return "";
        }
        const lines = [
          row.name,
          `${t("分类")}：${toolCategoryLabel(row.category)}`,
          `${t("调用次数")}：${formatTokens(row.call_count)} (${formatPercent(row.share)})`,
          `${t("涉及会话")}：${formatTokens(row.session_count)}`,
        ];
        if (row.failure_count > 0) {
          lines.push(`${t("失败次数")}：${formatTokens(row.failure_count)}`);
        }
        return lines.join("<br/>");
      },
    },
    grid: { left: 8, right: 24, top: 8, bottom: 8, containLabel: true },
    xAxis: {
      type: "value",
      splitLine: { lineStyle: { color: p.split } },
      axisLabel: {
        color: p.text,
        fontSize: 11,
        formatter: (value: number) => formatCompact(value),
      },
    },
    yAxis: {
      type: "category",
      data: ordered.map((row) => row.name),
      axisLine: { show: false },
      axisTick: { show: false },
      axisLabel: { color: p.axisLabel, fontSize: 12 },
    },
    series: [
      {
        type: "bar",
        barMaxWidth: 16,
        data: ordered.map((row) => ({
          value: row.call_count,
          itemStyle: {
            color: TOOL_CATEGORY_META[row.category].color,
            borderRadius: [0, 6, 6, 0],
          },
        })),
      },
    ],
  };
}

export function toolCategoryTrendOption(
  weeks: BehaviorToolWeekDto[],
  activeCategories: readonly BehaviorToolCategory[],
  theme: ChartTheme = "dark",
): EChartsOption {
  const p = chartPalette(theme);
  const categories = activeCategories.length > 0 ? activeCategories : TOOL_CATEGORY_ORDER;
  return {
    tooltip: {
      backgroundColor: p.tooltipBg,
      borderColor: p.tooltipBorder,
      textStyle: { color: p.tooltipText, fontSize: 12 },
      trigger: "axis",
      axisPointer: { type: "shadow" },
      formatter: (raw: unknown): string => {
        const items = Array.isArray(raw) ? raw : [raw];
        const index = chartClickDataIndex(items[0]);
        const week = index == null ? undefined : weeks[index];
        if (!week) {
          return "";
        }
        const lines = [
          week.week,
          `${t("调用次数")}：${formatTokens(week.total_calls)}`,
        ];
        for (const category of categories) {
          const count = week.categories[category] ?? 0;
          if (count <= 0) {
            continue;
          }
          const color = TOOL_CATEGORY_META[category].color;
          const dot = `<span style="display:inline-block;width:8px;height:8px;border-radius:2px;margin-right:6px;background:${color}"></span>`;
          lines.push(`${dot}${toolCategoryLabel(category)}: ${formatTokens(count)}`);
        }
        return lines.join("<br/>");
      },
    },
    legend: { show: false },
    grid: { left: 8, right: 16, top: 14, bottom: 8, containLabel: true },
    xAxis: {
      type: "category",
      data: weeks.map((week) => week.week.replace(/^\d{4}-/, "")),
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
        formatter: (value: number) => formatCompact(value),
      },
    },
    series: categories.map((category, index) => ({
      name: toolCategoryLabel(category),
      type: "bar",
      stack: "tools",
      barMaxWidth: 28,
      emphasis: { focus: "series" },
      itemStyle: {
        color: TOOL_CATEGORY_META[category].color,
        borderRadius: index === categories.length - 1 ? [4, 4, 0, 0] : 0,
      },
      data: weeks.map((week) => week.categories[category] ?? 0),
    })),
  };
}
