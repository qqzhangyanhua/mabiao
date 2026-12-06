import { effectiveRate } from "./effectiveRate";
import {
  formatSpeedQuantilesSummary,
  formatTokens,
  formatTtftQuantilesSummary,
  projectLabel,
} from "./format";
import { displayedShare, displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";
import type { ModelLatencyBenchmark, NamedAmount, SortDir } from "../types";
import { t } from "../i18n/index";

export { formatSpeedQuantilesSummary, formatTtftQuantilesSummary, formatTokens };

export type BreakdownSortKey = "total_tokens" | "cost" | "share" | "effective_rate";
export type BreakdownChartMetric = "tokens" | "cost";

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
  basis: TokenDisplayBasis = "with_cache",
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
    const tokens = (row: NamedAmount) => displayedTokens(row, basis);
    if (sortBy === "cost") {
      if (a.cost == null && b.cost == null) {
        return tokens(b) - tokens(a);
      }
      if (a.cost == null) {
        return 1;
      }
      if (b.cost == null) {
        return -1;
      }
      const diff = sortDir === "asc" ? a.cost - b.cost : b.cost - a.cost;
      return diff !== 0 ? diff : tokens(b) - tokens(a);
    }

    if (sortBy === "effective_rate") {
      const left = effectiveRate(a).rate;
      const right = effectiveRate(b).rate;
      if (left == null && right == null) {
        return tokens(b) - tokens(a);
      }
      if (left == null) {
        return 1;
      }
      if (right == null) {
        return -1;
      }
      const diff = sortDir === "asc" ? left - right : right - left;
      return diff !== 0 ? diff : tokens(b) - tokens(a);
    }

    if (sortBy === "share") {
      const left = displayedShare(a, basis);
      const right = displayedShare(b, basis);
      const diff = sortDir === "asc" ? left - right : right - left;
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }

    const diff = sortDir === "asc" ? tokens(a) - tokens(b) : tokens(b) - tokens(a);
    return diff !== 0 ? diff : a.name.localeCompare(b.name);
  });
}
