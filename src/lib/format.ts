import { DISPLAY_NAMES } from "../generated/displayIdentity";
import { activeLocale, t } from "../i18n/runtime";
import type { Filter, Grain, LatencyQuantiles } from "../types";
import { appCopy } from "./appCopy";
import { bucketToDateRange, parseDateValue } from "./calendar";

export function humanStatus(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  if (/ipc|webview|transformCallback|not allowed|unavailable|Cannot read/i.test(text)) {
    return t("IPC 未连通");
  }
  return appCopy(text);
}

const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;

function numberLocale(): string {
  return activeLocale() === "en" ? "en-US" : "zh-CN";
}

export function formatTokens(n: number): string {
  return n.toLocaleString(numberLocale());
}

export function formatCompact(n: number): string {
  const abs = Math.abs(n);
  const thousand = activeLocale() === "en" ? 1_000 : 10_000;
  if (abs >= 1_000_000_000) {
    return `${trimNum(n / 1_000_000_000)}B`;
  }
  if (abs >= 1_000_000) {
    return `${trimNum(n / 1_000_000)}M`;
  }
  if (abs >= thousand) {
    return `${trimNum(n / 1_000)}K`;
  }
  return n.toLocaleString(numberLocale());
}

function trimNum(n: number): string {
  return n
    .toFixed(2)
    .replace(/\.00$/, "")
    .replace(/(\.\d)0$/, "$1");
}

const USD_COMPACT_THRESHOLD = 100_000;

const USD_DECIMALS_2 = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

const USD_DECIMALS_4 = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 4,
  maximumFractionDigits: 4,
});

const USD_COMPACT_1 = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 1,
});

const USD_COMPACT_2 = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 2,
});

const COMPACT_USD_UNITS = [
  { divisor: 1_000, suffix: "K" },
  { divisor: 1_000_000, suffix: "M" },
  { divisor: 1_000_000_000, suffix: "B" },
] as const;

export function formatUsd(n: number | null, unpriced: boolean): string {
  if (n == null) {
    return unpriced ? "—" : "$0.00";
  }
  return formatUsdAmount(n);
}

/** 展示汇率打开时用换算后的金额和符号。`converted` 优先，没有就乘 `usd`。存储和百分比仍用美元。 */
export function formatDisplayMoney(
  converted: number | null | undefined,
  usd: number | null,
  unpriced: boolean,
  fx: number | null | undefined,
  symbol: string | null | undefined,
): string {
  if (fx != null && fx > 0) {
    const amount = converted != null ? converted : usd == null ? null : usd * fx;
    if (amount == null) {
      return formatUsd(null, unpriced);
    }
    return `${(symbol ?? "").trim()}${amount.toFixed(2)}`;
  }
  return formatUsd(usd, unpriced);
}

/** 金额本身：0 或绝对值满 1 分用两位，非零且不足 1 分用四位，带 en-US 千分位。不处理 null / 未配置。 */
export function formatUsdAmount(n: number): string {
  if (n === 0) {
    return "$0.00";
  }
  const abs = Math.abs(n);
  const sign = n < 0 ? "-" : "";
  const formatter = abs >= 0.01 ? USD_DECIMALS_2 : USD_DECIMALS_4;
  return `${sign}$${formatter.format(abs)}`;
}

/** 指标大字美元金额：低于 $100,000 用标准千分位，达到及以上按 K / M / B 紧凑缩写。 */
export function formatUsdCompact(n: number | null, unpriced: boolean): string {
  if (n == null) {
    return unpriced ? "—" : "$0.00";
  }
  const abs = Math.abs(n);
  if (abs < USD_COMPACT_THRESHOLD || !Number.isFinite(abs)) {
    return formatUsdAmount(n);
  }
  const sign = n < 0 ? "-" : "";
  let unitIndex = abs >= 1_000_000_000 ? 2 : abs >= 1_000_000 ? 1 : 0;
  let scaled = abs / COMPACT_USD_UNITS[unitIndex].divisor;
  let maxFractionDigits = scaled >= 100 ? 1 : 2;
  const factor = 10 ** maxFractionDigits;
  if (unitIndex < COMPACT_USD_UNITS.length - 1 && Math.round(scaled * factor) / factor >= 1000) {
    unitIndex += 1;
    scaled = abs / COMPACT_USD_UNITS[unitIndex].divisor;
    maxFractionDigits = scaled >= 100 ? 1 : 2;
  }
  const formatter = maxFractionDigits === 1 ? USD_COMPACT_1 : USD_COMPACT_2;
  return `${sign}$${formatter.format(scaled)}${COMPACT_USD_UNITS[unitIndex].suffix}`;
}

/** 指标卡片美元展示与悬停提示：发生紧凑缩写时把精确千分位金额拼进悬停提示。 */
export function formatUsdKpi(
  n: number | null,
  unpriced: boolean,
  extraTitle?: string,
): { value: string; title: string | undefined } {
  const value = formatUsdCompact(n, unpriced);
  const exact =
    n != null && Number.isFinite(n) && Math.abs(n) >= USD_COMPACT_THRESHOLD
      ? formatUsdAmount(n)
      : undefined;
  const title = [exact, extraTitle].filter(Boolean).join(" · ") || undefined;
  return { value, title };
}

export function formatCost(n: number | null, unpriced: boolean): string {
  if (unpriced && n == null) {
    return "—";
  }
  if (n == null) {
    return "0";
  }
  return USD_DECIMALS_4.format(n === 0 ? 0 : n);
}

export function deltaPct(current: number, previous: number | null): number | null {
  if (previous == null) {
    return null;
  }
  if (previous === 0) {
    return current === 0 ? 0 : null;
  }
  return ((current - previous) / previous) * 100;
}

export function formatDelta(
  pct: number | null,
  vsLabel = t("上期"),
): { text: string; tone: "up" | "down" | "flat" } | null {
  if (pct == null) {
    return null;
  }
  const vs = t(vsLabel);
  if (Math.abs(pct) < 0.05) {
    return { text: t("持平 vs {vs}", { vs }), tone: "flat" };
  }
  const arrow = pct > 0 ? "↑" : "↓";
  return {
    text: t("{arrow} {pct}% vs {vs}", { arrow, pct: Math.abs(pct).toFixed(1), vs }),
    tone: pct > 0 ? "up" : "down",
  };
}

function isDisplaySlug(source: string): source is keyof typeof DISPLAY_NAMES {
  return Object.hasOwn(DISPLAY_NAMES, source);
}

export function weeklyCountLabel(source: string, count: number): string {
  if (source === "cursor") {
    return t("共 {count} 条事件", { count });
  }
  return t("共 {count} 个会话", { count });
}

export function sourceLabel(source: string): string {
  return isDisplaySlug(source) ? DISPLAY_NAMES[source] : source;
}

export function sourceFilterOptions(usageSources: string[]): string[] {
  const sources = new Set(usageSources);
  sources.add("cursor");
  return [...sources].sort();
}

export function projectLabel(path: string): string {
  if (!path) {
    return t("未标注");
  }
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

export function shortId(id: string): string {
  return id.length > 12 ? `${id.slice(0, 8)}…` : id;
}

export function relativeTime(iso: string, now = Date.now()): string {
  const parsed = Date.parse(iso);
  if (Number.isNaN(parsed)) {
    return iso;
  }
  const mins = Math.max(0, Math.floor((now - parsed) / 60000));
  if (mins < 1) {
    return t("刚刚");
  }
  if (mins < 60) {
    return mins === 1 ? t("1 分钟前") : t("{count} 分钟前", { count: mins });
  }
  const hours = Math.floor(mins / 60);
  if (hours < 24) {
    return hours === 1 ? t("1 小时前") : t("{count} 小时前", { count: hours });
  }
  const days = Math.floor(hours / 24);
  return days === 1 ? t("1 天前") : t("{count} 天前", { count: days });
}

export function formatWindowClock(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) {
    return iso;
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  const clock = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (activeLocale() === "en") {
    return `${EN_MONTHS[d.getMonth()]} ${d.getDate()}, ${clock}`;
  }
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${clock}`;
}

export function formatHoursMinutes(totalMinutes: number): string {
  const mins = Math.max(0, Math.round(totalMinutes));
  const hours = Math.floor(mins / 60);
  const minutes = mins % 60;
  if (hours <= 0) {
    return `${minutes}m`;
  }
  return `${hours}h ${minutes}m`;
}

export function formatDuration(from: string | null, to: string | null): string | null {
  if (!from || !to) {
    return null;
  }
  const start = Date.parse(from);
  const end = Date.parse(to);
  if (Number.isNaN(start) || Number.isNaN(end) || end <= start) {
    return null;
  }
  return formatHoursMinutes((end - start) / 60_000);
}

export function formatRatio(value: number | null, digits = 1): string {
  if (value == null || Number.isNaN(value)) {
    return "—";
  }
  return value.toFixed(digits);
}

/** 与使用统计页 `cache_hit_rate` 同口径：cache_read / (input + cache_read)。分母为 0 时为 null。 */
export function cacheHitRate(cacheReadTokens: number, inputTokens: number): number | null {
  const denominator = inputTokens + cacheReadTokens;
  if (denominator <= 0) {
    return null;
  }
  return cacheReadTokens / denominator;
}

/**
 * 总览缓存命中率，与 Rust `domain::cache_hit_rate` 同口径：
 * `cache_read / (input + cache_read)`。
 * 读、写都是 0 时视为该筛选范围内没有缓存口径，返回 null（界面「无法计算」，不是 0%）。
 */
export function overviewCacheHitRate(
  cacheReadTokens: number,
  cacheCreationTokens: number,
  inputTokens: number,
): number | null {
  if (cacheReadTokens <= 0 && cacheCreationTokens <= 0) {
    return null;
  }
  return cacheHitRate(cacheReadTokens, inputTokens);
}

export function formatPercent(value: number | null): string {
  if (value == null || Number.isNaN(value)) {
    return "—";
  }
  return `${(value * 100).toFixed(1)}%`;
}

/**
 * 1 位小数的命中率百分数，不含 `%`。
 * 真实值严格小于 1 时，四舍五入不得进位成 `100.0`（最高 `99.9`）。
 */
function cacheHitPercentText(value: number): string {
  if (!(value < 1)) {
    return (value * 100).toFixed(1);
  }
  const shown = (value * 100).toFixed(1);
  return shown === "100.0" ? "99.9" : shown;
}

/** 来源页命中率：没有缓存口径时显示「无法计算」，不要 0%。 */
export function formatCacheHitRate(value: number | null): string {
  if (value == null || Number.isNaN(value)) {
    return t("无法计算");
  }
  return `${cacheHitPercentText(value)}%`;
}

/** 趋势导出「缓存命中率%」列。空值由调用方留空。 */
export function cacheHitPercentPoints(value: number): number {
  return Number(cacheHitPercentText(value));
}

export function formatBytes(n: number): string {
  return `${n.toLocaleString(numberLocale())} B`;
}

export function formatClock(iso: string | null): string {
  if (!iso) {
    return "—";
  }
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) {
    return iso;
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  const clock = `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
  if (activeLocale() === "en") {
    return `${EN_MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()} ${clock}`;
  }
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${clock}`;
}

/** 按 UTC 钟面格式化，用于官方按 UTC 重置的额度窗。 */
export function formatUtcClock(iso: string, compact = false): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) {
    return iso;
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  const clock = `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
  if (compact) {
    return `${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${clock} UTC`;
  }
  return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${clock}:${pad(d.getUTCSeconds())} UTC`;
}

export const RANGE_PRESET_OPTIONS = [
  { value: "today", label: "今天" },
  { value: "yesterday", label: "昨天" },
  { value: "7", label: "近 7 天" },
  { value: "last_week", label: "上周" },
  { value: "30", label: "近 30 天" },
  { value: "month", label: "本月" },
  { value: "last_month", label: "上月" },
  { value: "90", label: "近 90 天" },
  { value: "all", label: "全部历史" },
  { value: "custom", label: "自定义区间" },
] as const;

export const MAX_ROLLING_HOURS = 8760;

export type NamedRangePreset = (typeof RANGE_PRESET_OPTIONS)[number]["value"];
export type RollingHoursPreset = `last:${number}h`;
export type RangePreset = NamedRangePreset | RollingHoursPreset;

export function parseRollingHoursPreset(preset: string): number | null {
  const match = /^last:(\d+)h$/i.exec(preset.trim());
  if (!match) {
    return null;
  }
  const hours = Number(match[1]);
  if (!Number.isSafeInteger(hours) || hours < 1 || hours > MAX_ROLLING_HOURS) {
    return null;
  }
  return hours;
}

export function rollingHoursPreset(hours: number): RollingHoursPreset {
  return `last:${hours}h`;
}

const RANGE_PRESET_LABEL_MAP: ReadonlyMap<string, string> = new Map(
  RANGE_PRESET_OPTIONS.map((option) => [option.value, option.label]),
);

export function rangePresetLabel(preset: string): string {
  const rollingHours = parseRollingHoursPreset(preset);
  if (rollingHours !== null) {
    return t("最近 {v0} 小时", { v0: rollingHours });
  }
  const found = RANGE_PRESET_LABEL_MAP.get(preset);
  return found ? t(found) : preset;
}

const DIRECT_RANGE_LABEL_PRESETS = new Set<NamedRangePreset>([
  "today",
  "yesterday",
  "last_week",
  "month",
  "last_month",
  "all",
]);

const DIRECT_RANGE_LABELS: ReadonlyMap<string, string> = new Map(
  RANGE_PRESET_OPTIONS.filter((option) => DIRECT_RANGE_LABEL_PRESETS.has(option.value)).map(
    (option) => [option.value, option.label],
  ),
);

export function formatRangeLabel(filter: Filter, preset: string): string {
  const rollingHours = parseRollingHoursPreset(preset);
  if (rollingHours !== null) {
    return t("最近 {v0} 小时", { v0: rollingHours });
  }
  const direct = DIRECT_RANGE_LABELS.get(preset);
  if (direct) {
    return t(direct);
  }
  if (!filter.from || !filter.to) {
    return t(DIRECT_RANGE_LABELS.get("all") ?? "全部历史");
  }
  return `${filter.from.slice(0, 10)} ~ ${filter.to.slice(0, 10)}`;
}

const OFFICIAL_PROVIDERS = new Set([
  "official",
  "anthropic",
  "openai",
  "google",
  "gemini",
  "xai",
  "grok",
  "codex_local_access",
  "deepseek",
  "deepseek-official",
  "moonshot",
  "kimi",
  "qwen",
  "meta",
  "mistral",
  "cognition",
  "warp",
  "copilot",
  "github-copilot",
]);

export function providerChannelKind(name: string): "official" | "relay" | "unlabeled" {
  const trimmed = name.trim();
  if (!trimmed || trimmed === "（未标注）") {
    return "unlabeled";
  }
  return OFFICIAL_PROVIDERS.has(trimmed.toLowerCase()) ? "official" : "relay";
}

export function providerChannelLabel(channel: "official" | "relay" | "unlabeled"): string {
  if (channel === "official") return t("官方");
  if (channel === "relay") return t("中转");
  return t("未标注");
}

export function providerChannel(name: string): string {
  return providerChannelLabel(providerChannelKind(name));
}

export type CallRangePreset = "follow" | "today" | "3" | "7" | "custom";

function localDayStart(year: number, month: number, day: number): Date {
  return new Date(year, month, day, 0, 0, 0, 0);
}

function localDayEnd(year: number, month: number, day: number): Date {
  return new Date(year, month, day, 23, 59, 59, 999);
}

export function rangeFromPreset(
  preset: string,
  now = new Date(),
): { from: string | null; to: string | null } {
  const rollingHours = parseRollingHoursPreset(preset);
  if (rollingHours !== null) {
    const to = new Date(now.getTime());
    const from = new Date(to.getTime() - rollingHours * 3600 * 1000);
    return { from: from.toISOString(), to: to.toISOString() };
  }
  if (/^\d+$/.test(preset)) {
    const days = Number(preset);
    if (days > 0) {
      const to = new Date(now.getTime());
      const from = new Date(to.getTime() - days * 24 * 3600 * 1000);
      return { from: from.toISOString(), to: to.toISOString() };
    }
  }
  if (preset === "today") {
    const from = localDayStart(now.getFullYear(), now.getMonth(), now.getDate());
    return { from: from.toISOString(), to: now.toISOString() };
  }
  if (preset === "yesterday") {
    const year = now.getFullYear();
    const month = now.getMonth();
    const day = now.getDate() - 1;
    return {
      from: localDayStart(year, month, day).toISOString(),
      to: localDayEnd(year, month, day).toISOString(),
    };
  }
  if (preset === "last_week") {
    const year = now.getFullYear();
    const month = now.getMonth();
    const fromMonday = (now.getDay() + 6) % 7;
    const thisMondayDate = now.getDate() - fromMonday;
    return {
      from: localDayStart(year, month, thisMondayDate - 7).toISOString(),
      to: localDayEnd(year, month, thisMondayDate - 1).toISOString(),
    };
  }
  if (preset === "month") {
    const from = localDayStart(now.getFullYear(), now.getMonth(), 1);
    return { from: from.toISOString(), to: now.toISOString() };
  }
  if (preset === "last_month") {
    const year = now.getFullYear();
    const month = now.getMonth();
    return {
      from: localDayStart(year, month - 1, 1).toISOString(),
      to: localDayEnd(year, month, 0).toISOString(),
    };
  }
  return { from: null, to: null };
}

/** 把两个 `yyyy-mm-dd` 日期输入换算成覆盖全天的 ISO 起止时间。 */
export function customRangeFilter(
  from: string,
  to: string,
): { from: string | null; to: string | null } {
  const fromDate = new Date(`${from}T00:00:00`);
  const toDate = new Date(`${to}T23:59:59.999`);
  if (Number.isNaN(fromDate.getTime()) || Number.isNaN(toDate.getTime())) {
    return { from: null, to: null };
  }
  return { from: fromDate.toISOString(), to: toDate.toISOString() };
}

/** 把趋势 bucket 换成覆盖该时段的筛选，保留来源 / 模型等维度。 */
export function filterForBucket(filter: Filter, grain: Grain, bucket: string): Filter | null {
  if (grain === "hour") {
    const match = /^(\d{4}-\d{2}-\d{2})T(\d{2})$/.exec(bucket);
    if (!match) {
      return null;
    }
    const hour = Number(match[2]);
    if (hour > 23 || !parseDateValue(match[1])) {
      return null;
    }
    const fromDate = new Date(`${match[1]}T${match[2]}:00:00`);
    const toDate = new Date(`${match[1]}T${match[2]}:59:59.999`);
    if (Number.isNaN(fromDate.getTime()) || Number.isNaN(toDate.getTime())) {
      return null;
    }
    return { ...filter, from: fromDate.toISOString(), to: toDate.toISOString() };
  }
  const days = bucketToDateRange(grain, bucket);
  if (!days) {
    return null;
  }
  const range = customRangeFilter(days.from, days.to);
  if (!range.from || !range.to) {
    return null;
  }
  return { ...filter, from: range.from, to: range.to };
}

export function callRangeWindow(
  preset: CallRangePreset,
  customFrom: string,
  customTo: string,
): { from: string | null; to: string | null } {
  if (preset === "follow") {
    return { from: null, to: null };
  }
  if (preset !== "custom") {
    return rangeFromPreset(preset);
  }
  if (!customFrom || !customTo) {
    return rangeFromPreset("7");
  }
  const range = customRangeFilter(customFrom, customTo);
  return range.from && range.to ? range : rangeFromPreset("7");
}

export function filterWithCallRange(
  filter: Filter,
  preset: CallRangePreset,
  customFrom: string,
  customTo: string,
): Filter {
  if (preset === "follow") {
    return filter;
  }
  const range = callRangeWindow(preset, customFrom, customTo);
  return { ...filter, from: range.from, to: range.to };
}

export function previousFilter(filter: Filter, preset: string): Filter | null {
  const isPositiveDays = /^\d+$/.test(preset) && Number(preset) > 0;
  const isRollingHours = parseRollingHoursPreset(preset) !== null;
  if (
    !isPositiveDays &&
    !isRollingHours &&
    preset !== "custom" &&
    preset !== "today" &&
    preset !== "yesterday" &&
    preset !== "last_week" &&
    preset !== "month" &&
    preset !== "last_month"
  ) {
    return null;
  }
  if (!filter.from || !filter.to) {
    return null;
  }
  const from = Date.parse(filter.from);
  const to = Date.parse(filter.to);
  if (Number.isNaN(from) || Number.isNaN(to) || to <= from) {
    return null;
  }
  if (preset === "yesterday") {
    const start = new Date(from);
    const day = start.getDate() - 1;
    return {
      ...filter,
      from: localDayStart(start.getFullYear(), start.getMonth(), day).toISOString(),
      to: localDayEnd(start.getFullYear(), start.getMonth(), day).toISOString(),
    };
  }
  if (preset === "last_week") {
    const start = new Date(from);
    const fromMonday = (start.getDay() + 6) % 7;
    const mondayDate = start.getDate() - fromMonday;
    return {
      ...filter,
      from: localDayStart(start.getFullYear(), start.getMonth(), mondayDate - 7).toISOString(),
      to: localDayEnd(start.getFullYear(), start.getMonth(), mondayDate - 1).toISOString(),
    };
  }
  if (preset === "last_month") {
    const start = new Date(from);
    return {
      ...filter,
      from: localDayStart(start.getFullYear(), start.getMonth() - 1, 1).toISOString(),
      to: localDayEnd(start.getFullYear(), start.getMonth(), 0).toISOString(),
    };
  }
  return {
    ...filter,
    from: new Date(from - (to - from)).toISOString(),
    to: filter.from,
  };
}

/** 概览「日均 Token 使用量」分母天数：命名时间预设按日历周期，其它按趋势桶兜底。 */
export function presetPeriodDays(
  preset: string,
  grain: Grain,
  bucketCount: number,
  now = new Date(),
): number {
  if (preset === "today" || preset === "yesterday") {
    return 1;
  }
  if (preset === "month") {
    return Math.max(now.getDate(), 1);
  }
  if (preset === "last_month") {
    return Math.max(new Date(now.getFullYear(), now.getMonth(), 0).getDate(), 1);
  }
  const rollingHours = parseRollingHoursPreset(preset);
  if (rollingHours !== null) {
    return Math.max(rollingHours / 24, 1);
  }
  if (/^\d+$/.test(preset)) {
    const days = Number(preset);
    if (days > 0) {
      return days;
    }
  }
  if (preset === "last_week") {
    return 7;
  }
  if (grain === "week") {
    return Math.max(bucketCount * 7, 1);
  }
  if (grain === "month") {
    return Math.max(bucketCount * 30, 1);
  }
  if (grain === "hour") {
    return Math.max(bucketCount / 24, 1);
  }
  return Math.max(bucketCount, 1);
}

/** 上一周期日均 Token 分母天数：上月环比按上上个自然月真实天数计算。 */
export function previousPresetPeriodDays(
  preset: string,
  grain: Grain,
  bucketCount: number,
  now = new Date(),
): number {
  if (preset === "last_month") {
    return Math.max(new Date(now.getFullYear(), now.getMonth() - 1, 0).getDate(), 1);
  }
  return presetPeriodDays(preset, grain, bucketCount, now);
}

export const RESPONSE_TIMING_HEADER_HINT =
  "基于本机会话事件时间戳估算，非网络层实测；证据不足或输出过短时显示 —";

export function formatTtft(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) {
    return "—";
  }
  const roundedMs = Math.round(ms);
  if (roundedMs < 1) {
    return "—";
  }
  if (roundedMs < 1000) {
    return `≈${roundedMs}ms`;
  }
  return `≈${(ms / 1000).toFixed(1)}s`;
}

function roundedTpsPrefix(tps: number | null | undefined): string | null {
  if (tps === null || tps === undefined || !Number.isFinite(tps) || tps <= 0) {
    return null;
  }
  const rounded = Math.round(tps);
  if (rounded < 1) {
    return null;
  }
  return `≈${rounded}`;
}

export function formatTokensPerSecond(tps: number | null | undefined): string {
  const prefix = roundedTpsPrefix(tps);
  return prefix ? `${prefix} tok/s` : "—";
}

export function formatTtftQuantilesSummary(quantiles?: LatencyQuantiles | null): string {
  if (!quantiles || quantiles.sample_count <= 0) {
    return "—";
  }
  return `${formatTtft(quantiles.median)} / ${formatTtft(quantiles.p95)} / ${formatTtft(quantiles.mean)}`;
}

export function formatSpeedQuantilesSummary(quantiles?: LatencyQuantiles | null): string {
  if (!quantiles || quantiles.sample_count <= 0) {
    return "—";
  }
  const p50 = roundedTpsPrefix(quantiles.median) ?? "—";
  const p95 = roundedTpsPrefix(quantiles.p95) ?? "—";
  const mean = roundedTpsPrefix(quantiles.mean) ?? "—";
  return `${p50} / ${p95} / ${mean} tok/s`;
}
