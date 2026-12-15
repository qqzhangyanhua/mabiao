import { providerChannelLabel } from "./format";
import { displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";
import type {
  ProviderChannel,
  ProviderChannelSummary,
  ProviderRow,
  ProviderTrendPoint,
  SortDir,
} from "../types";

export type ProviderChannelFilter = "all" | ProviderChannel;

export type ProviderSortKey =
  | "total_tokens"
  | "share"
  | "cost"
  | "call_count"
  | "session_count"
  | "cache_hit_rate"
  | "tokens_per_second"
  | "ttft_ms"
  | "display_name";

export type ProviderKpiSparks = {
  providers?: number[];
  tokens?: number[];
  cost?: number[];
  savings?: number[];
};

/** 从按时间桶汇总的趋势数据推导 4 张顶部主 KPI 的微折线。不足 2 个时间桶时不画线。 */
export function providerKpiSparks(trend: readonly ProviderTrendPoint[]): ProviderKpiSparks {
  if (trend.length < 2) {
    return {};
  }
  const providers = trend.map(
    (point) => Object.values(point.token_values).filter((value) => value > 0).length,
  );
  const tokens = trend.map((point) => point.total_tokens);
  const hasCost = trend.some((point) => point.total_cost != null);
  const cost = hasCost ? trend.map((point) => point.total_cost ?? 0) : undefined;
  const hasSavings = trend.some((point) => point.total_cache_savings_usd != null);
  const savings = hasSavings
    ? trend.map((point) => point.total_cache_savings_usd ?? 0)
    : undefined;
  return { providers, tokens, cost, savings };
}

function nullableNumberCompare(a: number | null, b: number | null, dir: SortDir): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  return dir === "asc" ? a - b : b - a;
}

function compareProviderColumn(
  left: ProviderRow,
  right: ProviderRow,
  sortBy: ProviderSortKey,
  sortDir: SortDir,
  basis: TokenDisplayBasis,
): number {
  switch (sortBy) {
    case "display_name":
      return sortDir === "asc"
        ? left.display_name.localeCompare(right.display_name)
        : right.display_name.localeCompare(left.display_name);
    case "call_count":
      return sortDir === "asc"
        ? left.call_count - right.call_count
        : right.call_count - left.call_count;
    case "session_count":
      return sortDir === "asc"
        ? left.session_count - right.session_count
        : right.session_count - left.session_count;
    case "share":
      return sortDir === "asc" ? left.share - right.share : right.share - left.share;
    case "cost":
      return nullableNumberCompare(left.cost, right.cost, sortDir);
    case "cache_hit_rate":
      return nullableNumberCompare(left.cache_hit_rate, right.cache_hit_rate, sortDir);
    case "tokens_per_second":
      return nullableNumberCompare(left.tokens_per_second, right.tokens_per_second, sortDir);
    case "ttft_ms":
      return nullableNumberCompare(left.ttft_ms, right.ttft_ms, sortDir);
    case "total_tokens": {
      const leftTokens = displayedTokens(left, basis);
      const rightTokens = displayedTokens(right, basis);
      return sortDir === "asc" ? leftTokens - rightTokens : rightTokens - leftTokens;
    }
  }
}

export function filterAndSortProviders(
  rows: readonly ProviderRow[],
  channelFilter: ProviderChannelFilter,
  search: string,
  sortBy: ProviderSortKey,
  sortDir: SortDir,
  basis: TokenDisplayBasis = "with_cache",
): ProviderRow[] {
  const query = search.trim().toLowerCase();
  const filtered = rows.filter((row) => {
    if (channelFilter !== "all" && row.channel !== channelFilter) {
      return false;
    }
    if (!query) {
      return true;
    }
    if (
      row.display_name.toLowerCase().includes(query) ||
      row.provider.toLowerCase().includes(query) ||
      providerChannelLabel(row.channel).includes(query)
    ) {
      return true;
    }
    return (
      row.top_models.some((model) => model.name.toLowerCase().includes(query)) ||
      row.sources.some((source) => source.toLowerCase().includes(query))
    );
  });

  return [...filtered].sort((left, right) => {
    const cmp = compareProviderColumn(left, right, sortBy, sortDir, basis);
    if (cmp !== 0) {
      return cmp;
    }
    return (
      displayedTokens(right, basis) - displayedTokens(left, basis) ||
      left.display_name.localeCompare(right.display_name)
    );
  });
}

export function channelCountSubtitle(channels: readonly ProviderChannelSummary[]): string | undefined {
  if (channels.length === 0) {
    return undefined;
  }
  return channels
    .map((item) => `${providerChannelLabel(item.channel)} ${item.provider_count}`)
    .join(" · ");
}

export function nextProviderSort(
  currentKey: ProviderSortKey,
  currentDir: SortDir,
  clickedKey: ProviderSortKey,
): { sortBy: ProviderSortKey; sortDir: SortDir } {
  if (currentKey === clickedKey) {
    return { sortBy: clickedKey, sortDir: currentDir === "desc" ? "asc" : "desc" };
  }
  const defaultDir: SortDir =
    clickedKey === "display_name" || clickedKey === "ttft_ms" ? "asc" : "desc";
  return { sortBy: clickedKey, sortDir: defaultDir };
}
