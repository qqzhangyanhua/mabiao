import type { Filter, Grain } from "../types";

/** 本机会话查询。`empty` 是选中了但和顶栏没有交集，不能沿用上一桶。 */
export type TrendBucketSessionQuery = { status: "ready"; filter: Filter } | { status: "empty" };

const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;
const HOUR = /^(\d{4}-\d{2}-\d{2})T(\d{2})$/;
const WEEK = /^(\d{4})-W(\d{2})$/;
const MONTH = /^(\d{4})-(\d{2})$/;
const DAY_MS = 86_400_000;

/**
 * 趋势桶按存储用的 UTC 字面前缀取边界，再和顶栏 `from` / `to` 求交。
 * 不能用无时区的 `new Date("YYYY-MM-DDTHH:00:00")`，那是本地时区。
 * 显式下钻仍走 `bucketToDateRange`，不经过这里。
 */
export function trendBucketSessionFilter(
  filter: Filter,
  grain: Grain,
  bucket: string,
): TrendBucketSessionQuery | null {
  const bounds = utcBucketBounds(grain, bucket);
  if (!bounds) {
    return null;
  }
  const clipped = clipBounds(bounds, filter.from, filter.to);
  if (clipped === "empty") {
    return { status: "empty" };
  }
  return { status: "ready", filter: { ...filter, from: clipped.from, to: clipped.to } };
}

function utcBucketBounds(grain: Grain, bucket: string): { from: string; to: string } | null {
  if (grain === "hour") {
    const match = HOUR.exec(bucket);
    if (!match || !isUtcDay(match[1])) {
      return null;
    }
    const hour = Number(match[2]);
    if (hour > 23) {
      return null;
    }
    return {
      from: `${match[1]}T${match[2]}:00:00.000Z`,
      to: `${match[1]}T${match[2]}:59:59.999Z`,
    };
  }
  if (grain === "day") {
    if (!isUtcDay(bucket)) {
      return null;
    }
    return { from: `${bucket}T00:00:00.000Z`, to: `${bucket}T23:59:59.999Z` };
  }
  if (grain === "week") {
    const match = WEEK.exec(bucket);
    if (!match) {
      return null;
    }
    const week = Number(match[2]);
    if (week < 1 || week > 53) {
      return null;
    }
    return isoWeekBounds(Number(match[1]), week);
  }
  const match = MONTH.exec(bucket);
  if (!match) {
    return null;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  if (month < 1 || month > 12) {
    return null;
  }
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const day = String(last).padStart(2, "0");
  return {
    from: `${match[1]}-${match[2]}-01T00:00:00.000Z`,
    to: `${match[1]}-${match[2]}-${day}T23:59:59.999Z`,
  };
}

function isUtcDay(value: string): boolean {
  const match = DAY.exec(value);
  if (!match) {
    return false;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const utc = new Date(Date.UTC(year, month - 1, day));
  return (
    utc.getUTCFullYear() === year && utc.getUTCMonth() === month - 1 && utc.getUTCDate() === day
  );
}

/** ISO 周：含 1 月 4 日的那周是第 1 周，周一起始，边界用 UTC。 */
function isoWeekBounds(isoYear: number, week: number): { from: string; to: string } {
  const jan4 = Date.UTC(isoYear, 0, 4);
  const jan4Dow = new Date(jan4).getUTCDay() || 7;
  const monday = jan4 - (jan4Dow - 1) * DAY_MS + (week - 1) * 7 * DAY_MS;
  const sunday = monday + 6 * DAY_MS;
  return {
    from: `${utcDay(monday)}T00:00:00.000Z`,
    to: `${utcDay(sunday)}T23:59:59.999Z`,
  };
}

function utcDay(ms: number): string {
  const date = new Date(ms);
  const year = date.getUTCFullYear();
  const month = String(date.getUTCMonth() + 1).padStart(2, "0");
  const day = String(date.getUTCDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function clipBounds(
  bounds: { from: string; to: string },
  filterFrom: string | null,
  filterTo: string | null,
): { from: string; to: string } | "empty" {
  let from = bounds.from;
  let to = bounds.to;
  let fromMs = Date.parse(from);
  let toMs = Date.parse(to);
  if (filterFrom) {
    const ms = Date.parse(filterFrom);
    if (!Number.isNaN(ms)) {
      if (ms > toMs) {
        return "empty";
      }
      if (ms > fromMs) {
        from = filterFrom;
        fromMs = ms;
      }
    }
  }
  if (filterTo) {
    const ms = Date.parse(filterTo);
    if (!Number.isNaN(ms)) {
      if (ms < fromMs) {
        return "empty";
      }
      if (ms < toMs) {
        to = filterTo;
        toMs = ms;
      }
    }
  }
  if (fromMs > toMs) {
    return "empty";
  }
  return { from, to };
}
