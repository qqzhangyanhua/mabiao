import { bucketToDateRange, pad2 } from "./calendar";
import { formatCacheHitRate, overviewCacheHitRate } from "./format";
import { metricValue, type TrendMetric } from "./trendMetric";
import type { TokenDisplayBasis } from "./tokenDisplayBasis";
import type { Filter, Grain, SeriesPoint } from "../types";

export type AlignedPreviousPoint = {
  bucket: string;
  value: number | null;
};

export type MergedTrendComparison = {
  chartPoints: SeriesPoint[];
  previousSeries: AlignedPreviousPoint[];
};

const DAY_MS = 86_400_000;

export function previousEqualRangeFilter(filter: Filter): Filter | null {
  if (!filter.from || !filter.to) {
    return null;
  }
  const fromMs = Date.parse(filter.from);
  const toMs = Date.parse(filter.to);
  if (Number.isNaN(fromMs) || Number.isNaN(toMs) || toMs <= fromMs) {
    return null;
  }
  const inclusiveCandidate = toMs - fromMs + 1;
  const windowMs = inclusiveCandidate % 1000 === 0 ? inclusiveCandidate : toMs - fromMs;
  return {
    ...filter,
    from: new Date(fromMs - windowMs).toISOString(),
    to: new Date(fromMs - 1).toISOString(),
  };
}

function formatUtcDay(date: Date): string {
  return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}-${pad2(date.getUTCDate())}`;
}

function isoWeekStringFromUtcDate(date: Date): string {
  const target = new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()));
  const dayNum = target.getUTCDay() || 7;
  target.setUTCDate(target.getUTCDate() + 4 - dayNum);
  const yearStart = new Date(Date.UTC(target.getUTCFullYear(), 0, 1));
  const weekNo = Math.ceil(((target.getTime() - yearStart.getTime()) / DAY_MS + 1) / 7);
  return `${target.getUTCFullYear()}-W${pad2(weekNo)}`;
}

function bucketStartUtcMs(bucket: string, grain: Grain): number | null {
  if (grain === "hour") {
    const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2})$/.exec(bucket);
    if (!match) return null;
    return Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]), Number(match[4]));
  }
  if (grain === "day") {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(bucket);
    if (!match) return null;
    return Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  }
  if (grain === "week") {
    const range = bucketToDateRange("week", bucket);
    if (!range) return null;
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(range.from);
    if (!match) return null;
    return Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  }
  const monthMatch = /^(\d{4})-(\d{2})$/.exec(bucket);
  if (!monthMatch) return null;
  return Date.UTC(Number(monthMatch[1]), Number(monthMatch[2]) - 1, 1);
}

function formatUtcMsAsBucket(ms: number, grain: Grain): string {
  const date = new Date(ms);
  if (grain === "hour") {
    return `${formatUtcDay(date)}T${pad2(date.getUTCHours())}`;
  }
  if (grain === "day") {
    return formatUtcDay(date);
  }
  if (grain === "week") {
    return isoWeekStringFromUtcDate(date);
  }
  return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}`;
}

function shiftPreviousBucketToCurrent(
  prevBucket: string,
  prevFromMs: number,
  shiftMs: number,
  grain: Grain,
): string {
  const rawStart = bucketStartUtcMs(prevBucket, grain);
  if (rawStart == null) {
    return prevBucket;
  }
  const clampedStart = Number.isNaN(prevFromMs) ? rawStart : Math.max(rawStart, prevFromMs);
  return formatUtcMsAsBucket(clampedStart + shiftMs, grain);
}

function shiftCurrentBucketToPrevious(
  curBucket: string,
  curFromMs: number,
  shiftMs: number,
  grain: Grain,
): string {
  const rawStart = bucketStartUtcMs(curBucket, grain);
  if (rawStart == null) {
    return curBucket;
  }
  const clampedStart = Number.isNaN(curFromMs) ? rawStart : Math.max(rawStart, curFromMs);
  return formatUtcMsAsBucket(clampedStart - shiftMs, grain);
}

export function buildMergedTrendComparison(
  currentPoints: SeriesPoint[],
  previousPoints: SeriesPoint[],
  filter: Filter,
  previousFilter: Filter,
  grain: Grain,
  metric: TrendMetric,
  basis: TokenDisplayBasis = "with_cache",
): MergedTrendComparison {
  const fromMs = filter.from ? Date.parse(filter.from) : NaN;
  const prevFromMs = previousFilter.from ? Date.parse(previousFilter.from) : NaN;
  const shiftMs =
    !Number.isNaN(fromMs) && !Number.isNaN(prevFromMs) && fromMs > prevFromMs
      ? fromMs - prevFromMs
      : DAY_MS;

  const currentMap = new Map<string, SeriesPoint>();
  for (const point of currentPoints) {
    currentMap.set(point.bucket, point);
  }

  const prevByTarget = new Map<string, { labels: string[]; sum: number; hasKnown: boolean }>();
  for (const prev of previousPoints) {
    const targetBucket = shiftPreviousBucketToCurrent(prev.bucket, prevFromMs, shiftMs, grain);
    const val = metricValue(prev, metric, basis);
    const entry = prevByTarget.get(targetBucket) ?? { labels: [], sum: 0, hasKnown: false };
    if (!entry.labels.includes(prev.bucket)) {
      entry.labels.push(prev.bucket);
    }
    if (val != null) {
      entry.sum += val;
      entry.hasKnown = true;
    }
    prevByTarget.set(targetBucket, entry);
  }

  const allCurrentCostsUnknown =
    metric === "cost" && currentPoints.length > 0 && currentPoints.every((p) => p.cost == null);
  const allPrevCostsUnknown =
    metric === "cost" && previousPoints.length > 0 && previousPoints.every((p) => p.cost == null);

  const mergedBuckets = [
    ...new Set([...currentMap.keys(), ...prevByTarget.keys()]),
  ].sort();

  const chartPoints: SeriesPoint[] = [];
  const previousSeries: AlignedPreviousPoint[] = [];

  for (const bucket of mergedBuckets) {
    const cur = currentMap.get(bucket);
    chartPoints.push(
      cur ?? {
        bucket,
        total_tokens: 0,
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        cost: allCurrentCostsUnknown ? null : 0,
        cache_savings_usd: null,
      },
    );

    const prev = prevByTarget.get(bucket);
    if (prev) {
      previousSeries.push({
        bucket: prev.labels.join("+"),
        value: prev.hasKnown ? prev.sum : null,
      });
    } else {
      previousSeries.push({
        bucket: shiftCurrentBucketToPrevious(bucket, fromMs, shiftMs, grain),
        value: allPrevCostsUnknown ? null : 0,
      });
    }
  }

  return { chartPoints, previousSeries };
}

export function alignPreviousTrendPoints(
  currentPoints: SeriesPoint[],
  previousPoints: SeriesPoint[],
  filter: Filter,
  previousFilter: Filter,
  grain: Grain,
  metric: TrendMetric,
): AlignedPreviousPoint[] {
  return buildMergedTrendComparison(
    currentPoints,
    previousPoints,
    filter,
    previousFilter,
    grain,
    metric,
  ).previousSeries;
}

export function trendBucketCacheHitRate(point: SeriesPoint): number | null {
  return overviewCacheHitRate(
    point.cache_read_tokens,
    point.cache_creation_tokens,
    point.input_tokens,
  );
}

export function formatTrendBucketCacheHitRate(point: SeriesPoint): string {
  const rate = trendBucketCacheHitRate(point);
  return rate == null ? "—" : formatCacheHitRate(rate);
}
