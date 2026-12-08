import { effectiveRate } from "./effectiveRate";
import {
  formatSpeedQuantilesSummary,
  formatTokens,
  formatTtftQuantilesSummary,
  projectLabel,
} from "./format";
import type {
  Filter,
  Grain,
  ModelLatencyBenchmark,
  ModelTrendPoint,
  NamedAmount,
  SortDir,
} from "../types";
import { t } from "../i18n/index";

export { formatSpeedQuantilesSummary, formatTtftQuantilesSummary, formatTokens };

export type BreakdownSortKey = "total_tokens" | "cost" | "share" | "effective_rate";
export type BreakdownChartMetric = "tokens" | "cost";

export type ModelKpiSparks = {
  models?: number[];
  tokens?: number[];
  cost?: number[];
  savings?: number[];
};

const TWO_DAYS_MS = 48 * 60 * 60 * 1000;

/** 根据筛选区间长度选择模型趋势微折线粒度：48 小时内按小时，否则按天。 */
export function modelSparkGrain(filter?: Filter): Grain {
  if (!filter?.from || !filter?.to) {
    return "day";
  }
  const fromMs = Date.parse(filter.from);
  const toMs = Date.parse(filter.to);
  if (Number.isFinite(fromMs) && Number.isFinite(toMs) && toMs >= fromMs && toMs - fromMs <= TWO_DAYS_MS) {
    return "hour";
  }
  return "day";
}

/** 从按时间桶汇总的模型趋势推导顶部 4 张主 KPI 的微折线。 */
export function modelKpiSparks(points: readonly ModelTrendPoint[]): ModelKpiSparks {
  if (points.length < 2) {
    return {};
  }
  const models = points.map((point) => point.model_count);
  const tokens = points.map((point) => point.total_tokens);
  const hasCost = points.some((point) => point.cost != null);
  const cost = hasCost ? points.map((point) => point.cost ?? 0) : undefined;
  const hasSavings = points.some((point) => point.cache_savings_usd != null);
  const savings = hasSavings ? points.map((point) => point.cache_savings_usd ?? 0) : undefined;
  return { models, tokens, cost, savings };
}

export function breakdownChartHeight(rowCount: number): number {
  return Math.max(230, Math.min(520, rowCount * 40 + 68));
}

export function buildBreakdownExport(
  visibleRows: readonly NamedAmount[],
  isModelView: boolean,
  latencyByModel: ReadonlyMap<string, ModelLatencyBenchmark>,
): { headers: string[]; rows: (string | number)[][] } {
  const headers = isModelView
    ? [
        t("名称"),
        t("占比"),
        "Token",
        t("费用"),
        t("综合 $/1M"),
        t("缓存省钱"),
        t("首字耗时(P50/P95/均值)"),
        t("首字样本数"),
        t("出字速度(P50/P95/均值)"),
        t("速度样本数"),
      ]
    : [t("名称"), t("占比"), "Token", t("费用")];

  const rows = visibleRows.map((row) => {
    const base: (string | number)[] = [
      !isModelView ? projectLabel(row.name) : row.name,
      `${(row.share * 100).toFixed(1)}%`,
      row.total_tokens,
      row.cost ?? "",
    ];
    if (isModelView) {
      const bench = latencyByModel.get(row.name);
      base.push(
        effectiveRate(row).text,
        row.cache_savings_usd ?? "",
        formatTtftQuantilesSummary(bench?.ttft_ms),
        bench?.ttft_ms.sample_count ?? 0,
        formatSpeedQuantilesSummary(bench?.tokens_per_second),
        bench?.tokens_per_second.sample_count ?? 0,
      );
    }
    return base;
  });

  return { headers, rows };
}

export function nextBreakdownSort(
  currentKey: BreakdownSortKey,
  currentDir: SortDir,
  clickedKey: BreakdownSortKey,
): { sortBy: BreakdownSortKey; sortDir: SortDir } {
  if (currentKey === clickedKey) {
    return {
      sortBy: currentKey,
      sortDir: currentDir === "desc" ? "asc" : "desc",
    };
  }
  return {
    sortBy: clickedKey,
    sortDir: "desc",
  };
}

export function filterAndSortBreakdownRows(
  rows: readonly NamedAmount[],
  search: string,
  isProjectView: boolean,
  sortBy: BreakdownSortKey,
  sortDir: SortDir,
): NamedAmount[] {
  const needle = search.trim().toLowerCase();
  const filtered = needle
    ? rows.filter((row) => {
        if (row.name.toLowerCase().includes(needle)) {
          return true;
        }
        return isProjectView && projectLabel(row.name).toLowerCase().includes(needle);
      })
    : [...rows];

  return filtered.sort((a, b) => {
    if (sortBy === "cost") {
      if (a.cost == null && b.cost == null) {
        return b.total_tokens - a.total_tokens;
      }
      if (a.cost == null) {
        return 1;
      }
      if (b.cost == null) {
        return -1;
      }
      const diff = sortDir === "asc" ? a.cost - b.cost : b.cost - a.cost;
      return diff !== 0 ? diff : b.total_tokens - a.total_tokens;
    }

    if (sortBy === "effective_rate") {
      const left = effectiveRate(a).rate;
      const right = effectiveRate(b).rate;
      if (left == null && right == null) {
        return b.total_tokens - a.total_tokens;
      }
      if (left == null) {
        return 1;
      }
      if (right == null) {
        return -1;
      }
      const diff = sortDir === "asc" ? left - right : right - left;
      return diff !== 0 ? diff : b.total_tokens - a.total_tokens;
    }

    if (sortBy === "share") {
      const diff = sortDir === "asc" ? a.share - b.share : b.share - a.share;
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }

    const diff =
      sortDir === "asc" ? a.total_tokens - b.total_tokens : b.total_tokens - a.total_tokens;
    return diff !== 0 ? diff : a.name.localeCompare(b.name);
  });
}
