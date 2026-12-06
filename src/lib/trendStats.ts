import type { SeriesPoint } from "../types";
import type { TrendStats, TrendTableRow } from "./type";
import { deltaPct } from "./format";
import { displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";

export type { TrendStats, TrendTableRow };

export function cacheTokens(point: SeriesPoint): number {
  return point.cache_read_tokens + point.cache_creation_tokens;
}

export function summarizeTrend(
  points: SeriesPoint[],
  basis: TokenDisplayBasis = "with_cache",
): TrendStats {
  if (points.length === 0) {
    return {
      totalTokens: 0,
      hasCost: false,
      totalCost: 0,
      hasCacheSavings: false,
      totalCacheSavings: 0,
      bucketAvg: 0,
      peak: null,
      sparkTokens: [],
      sparkCost: [],
      sparkCacheSavings: [],
      maxTotal: 1,
    };
  }

  let totalTokens = 0;
  let totalCost = 0;
  let hasCost = false;
  let totalCacheSavings = 0;
  let hasCacheSavings = false;
  let peak = points[0];
  const amount = (point: SeriesPoint) => displayedTokens(point, basis);
  const sparkTokens: number[] = [];
  const sparkCost: number[] = [];
  const sparkCacheSavings: number[] = [];

  for (const point of points) {
    const tokens = amount(point);
    totalTokens += tokens;
    sparkTokens.push(tokens);
    sparkCost.push(point.cost ?? 0);
    sparkCacheSavings.push(point.cache_savings_usd ?? 0);
    if (point.cost != null) {
      hasCost = true;
      totalCost += point.cost;
    }
    if (point.cache_savings_usd != null) {
      hasCacheSavings = true;
      totalCacheSavings += point.cache_savings_usd;
    }
    if (tokens > amount(peak)) {
      peak = point;
    }
  }

  return {
    totalTokens,
    hasCost,
    totalCost,
    hasCacheSavings,
    totalCacheSavings,
    bucketAvg: totalTokens / points.length,
    peak,
    sparkTokens,
    sparkCost,
    sparkCacheSavings,
    maxTotal: Math.max(1, amount(peak)),
  };
}

export function trendTableRows(points: SeriesPoint[]): TrendTableRow[] {
  const { totalTokens } = summarizeTrend(points);
  const denom = Math.max(totalTokens, 1);
  return points.map((point, chronologicalIndex) => {
    const previous = chronologicalIndex > 0 ? points[chronologicalIndex - 1] : undefined;
    return {
      point,
      chronologicalIndex,
      shareOfTotal: (point.total_tokens / denom) * 100,
      periodDelta: previous ? deltaPct(point.total_tokens, previous.total_tokens) : null,
    };
  });
}

/** 明细表按时间倒序，最新 bucket 在上；环比相对上一有数据桶，不是日历上一档。 */
export function trendTableRowsNewestFirst(points: SeriesPoint[]): TrendTableRow[] {
  return [...trendTableRows(points)].reverse();
}
