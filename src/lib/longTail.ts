import type {
  ModelLatencyBenchmark,
  NamedAmount,
  ProviderRow,
  SpeedAbsentReason,
  SpeedHist,
} from "../types";
import { mergeSpeedHists, pooledSpeedMedian } from "./speedHist";
import { displayedShare, displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";

export const DEFAULT_LONG_TAIL_MAX_VISIBLE = 8;
export const DEFAULT_LONG_TAIL_MIN_SHARE = 0.01;
export const DEFAULT_LONG_TAIL_MIN_HEAD = 3;
export const DEFAULT_LONG_TAIL_MIN_TAIL_COUNT = 2;

export type LongTailFoldOptions = {
  maxVisible?: number;
  minShare?: number;
  minHead?: number;
  minTailCount?: number;
};

export type FoldedList<T> = {
  head: T[];
  tail: T[];
};

const ABSENT_REASON_PRIORITY: readonly SpeedAbsentReason[] = [
  "failed_or_cancelled",
  "source_without_first_token_anchor",
  "missing_stream_anchors",
  "decode_below_min",
  "reasoning_only",
  "output_below_min",
  "above_speed_cap",
];

/**
 * 将低占比或超出可见上限的长尾条目折叠进 `tail`；
 * 仅当长尾条目数达到 `minTailCount`（默认 2）时才折叠，避免把单个条目包成无意义的 Other。
 */
export function foldLongTail<T>(
  items: readonly T[],
  getShare: (item: T) => number,
  options: LongTailFoldOptions = {},
): FoldedList<T> {
  const maxVisible = options.maxVisible ?? DEFAULT_LONG_TAIL_MAX_VISIBLE;
  const minShare = options.minShare ?? DEFAULT_LONG_TAIL_MIN_SHARE;
  const minHead = Math.min(options.minHead ?? DEFAULT_LONG_TAIL_MIN_HEAD, maxVisible);
  const minTailCount = Math.max(1, options.minTailCount ?? DEFAULT_LONG_TAIL_MIN_TAIL_COUNT);

  const head: T[] = [];
  const tail: T[] = [];
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (head.length < maxVisible && (head.length < minHead || getShare(item) >= minShare)) {
      head.push(item);
    } else {
      tail.push(item);
    }
  }
  if (tail.length < minTailCount) {
    return { head: [...items], tail: [] };
  }
  return { head, tail };
}

/** 按出现次数取主缺值原因，次数并列时遵循 Rust `SpeedAbsentReason` 优先级。 */
export function pooledSpeedAbsentReason(
  reasons: readonly (SpeedAbsentReason | null | undefined)[],
): SpeedAbsentReason | null {
  const counts = new Map<SpeedAbsentReason, number>();
  for (const reason of reasons) {
    if (reason) {
      counts.set(reason, (counts.get(reason) ?? 0) + 1);
    }
  }
  let best: SpeedAbsentReason | null = null;
  let bestCount = 0;
  for (const reason of ABSENT_REASON_PRIORITY) {
    const count = counts.get(reason) ?? 0;
    if (count > bestCount) {
      best = reason;
      bestCount = count;
    }
  }
  return best;
}

export type BreakdownOtherSummary = {
  count: number;
  total_tokens: number;
  non_cache_tokens: number;
  shown_tokens: number;
  share: number;
  non_cache_share: number;
  shown_share: number;
  cost: number | null;
  cache_savings_usd: number | null;
  unpriced: boolean;
  priced_tokens: number;
  speed_hist: SpeedHist;
  speed_median: number | null;
  speed_sample_count: number;
  speed_absent_reason: SpeedAbsentReason | null;
};

export function summarizeBreakdownOther(
  tail: readonly NamedAmount[],
  latencyByModel?: ReadonlyMap<string, ModelLatencyBenchmark>,
  basis: TokenDisplayBasis = "with_cache",
): BreakdownOtherSummary {
  let totalTokens = 0;
  let nonCacheTokens = 0;
  let shownTokens = 0;
  let share = 0;
  let nonCacheShare = 0;
  let shownShare = 0;
  let costSum = 0;
  let hasCost = false;
  let savingsSum = 0;
  let hasSavings = false;
  let unpriced = false;
  let pricedTokens = 0;

  for (const row of tail) {
    totalTokens += row.total_tokens;
    nonCacheTokens += displayedTokens(row, "without_cache");
    shownTokens += displayedTokens(row, basis);
    share += row.share;
    nonCacheShare += displayedShare(row, "without_cache");
    shownShare += displayedShare(row, basis);
    if (row.cost != null) {
      costSum += row.cost;
      hasCost = true;
    }
    if (row.cache_savings_usd != null) {
      savingsSum += row.cache_savings_usd;
      hasSavings = true;
    }
    if (row.unpriced) {
      unpriced = true;
    }
    pricedTokens += row.priced_tokens;
  }

  const speedHist = latencyByModel
    ? mergeSpeedHists(tail.map((row) => latencyByModel.get(row.name)?.speed_hist))
    : { count: 0 };
  const speedSampleCount = speedHist.count ?? 0;
  const speedMedian = pooledSpeedMedian(speedHist);
  const speedAbsentReason =
    speedSampleCount > 0 || !latencyByModel
      ? null
      : pooledSpeedAbsentReason(tail.map((row) => latencyByModel.get(row.name)?.speed_absent_reason));

  return {
    count: tail.length,
    total_tokens: totalTokens,
    non_cache_tokens: nonCacheTokens,
    shown_tokens: shownTokens,
    share,
    non_cache_share: nonCacheShare,
    shown_share: shownShare,
    cost: hasCost ? costSum : null,
    cache_savings_usd: hasSavings ? savingsSum : null,
    unpriced,
    priced_tokens: pricedTokens,
    speed_hist: speedHist,
    speed_median: speedMedian,
    speed_sample_count: speedSampleCount,
    speed_absent_reason: speedAbsentReason,
  };
}

export type ProviderOtherSummary = {
  count: number;
  call_count: number;
  session_count: number;
  model_count: number;
  total_tokens: number;
  non_cache_tokens: number;
  shown_tokens: number;
  share: number;
  non_cache_share: number;
  shown_share: number;
  cache_hit_rate: number | null;
  cost: number | null;
  unpriced: boolean;
  speed_hist: SpeedHist;
  speed_median: number | null;
  speed_sample_count: number;
  speed_absent_reason: SpeedAbsentReason | null;
};

export function summarizeProviderOther(
  tail: readonly ProviderRow[],
  basis: TokenDisplayBasis = "with_cache",
): ProviderOtherSummary {
  let callCount = 0;
  let sessionCount = 0;
  let modelCount = 0;
  let totalTokens = 0;
  let nonCacheTokens = 0;
  let shownTokens = 0;
  let share = 0;
  let nonCacheShare = 0;
  let shownShare = 0;
  let inputTokens = 0;
  let cacheReadTokens = 0;
  let cacheCreationTokens = 0;
  let costSum = 0;
  let hasCost = false;
  let unpriced = false;

  for (const row of tail) {
    callCount += row.call_count;
    sessionCount += row.session_count;
    modelCount += row.model_count;
    totalTokens += row.total_tokens;
    nonCacheTokens += displayedTokens(row, "without_cache");
    shownTokens += displayedTokens(row, basis);
    share += row.share;
    nonCacheShare += displayedShare(row, "without_cache");
    shownShare += displayedShare(row, basis);
    inputTokens += row.input_tokens;
    cacheReadTokens += row.cache_read_tokens;
    cacheCreationTokens += row.cache_creation_tokens;
    if (row.cost != null) {
      costSum += row.cost;
      hasCost = true;
    }
    if (row.unpriced) {
      unpriced = true;
    }
  }

  const cacheHitDenom = inputTokens + cacheReadTokens;
  const cacheHitRate =
    cacheReadTokens + cacheCreationTokens > 0 && cacheHitDenom > 0
      ? cacheReadTokens / cacheHitDenom
      : null;

  const speedHist = mergeSpeedHists(tail.map((row) => row.speed_hist));
  const speedSampleCount = speedHist.count ?? 0;
  const speedMedian = pooledSpeedMedian(speedHist);
  const speedAbsentReason =
    speedSampleCount > 0
      ? null
      : pooledSpeedAbsentReason(tail.map((row) => row.speed_absent_reason));

  return {
    count: tail.length,
    call_count: callCount,
    session_count: sessionCount,
    model_count: modelCount,
    total_tokens: totalTokens,
    non_cache_tokens: nonCacheTokens,
    shown_tokens: shownTokens,
    share,
    non_cache_share: nonCacheShare,
    shown_share: shownShare,
    cache_hit_rate: cacheHitRate,
    cost: hasCost ? costSum : null,
    unpriced,
    speed_hist: speedHist,
    speed_median: speedMedian,
    speed_sample_count: speedSampleCount,
    speed_absent_reason: speedAbsentReason,
  };
}
