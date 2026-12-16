import type { Locale } from "../i18n/locale";

/** 来源卡上的用量与会话数。没有消耗记录时仍写出会话场数。 */
export function sourceStatLabel(
  row: {
    total_tokens: number;
    record_count: number;
    session_count?: number;
  },
  locale: Locale = "zh-CN",
): string {
  const records =
    locale === "en"
      ? row.record_count === 1
        ? "1 record"
        : `${row.record_count} records`
      : `${row.record_count} 条`;
  const usage = `${formatTokens(row.total_tokens)} token · ${records}`;
  const sessions = row.session_count ?? 0;
  if (sessions <= 0) return usage;
  const sessionText = locale === "en" ? (sessions === 1 ? "1 session" : `${sessions} sessions`) : `${sessions} 场`;
  return `${usage} · ${sessionText}`;
}

export function formatTokens(value: number): string {
  const abs = Math.abs(value);
  if (abs >= 1e9) return `${(value / 1e9).toFixed(2)}B`;
  if (abs >= 1e6) return `${(value / 1e6).toFixed(2)}M`;
  if (abs >= 1e3) return `${(value / 1e3).toFixed(1)}K`;
  return String(value);
}

/** 字符数按当前语言分组，不复用 token 的 K/M/B。 */
export function formatChars(value: number, locale: Locale = "zh-CN"): string {
  const tag = locale === "en" ? "en-US" : "zh-CN";
  const unit = locale === "en" ? "characters" : "字符";
  return `${value.toLocaleString(tag)} ${unit}`;
}

export function formatTtft(ms: number | null | undefined): string {
  if (ms == null) return "—";
  const rounded = Math.round(ms);
  if (!Number.isFinite(rounded) || rounded < 1) return "—";
  if (rounded < 1000) return `≈${rounded}ms`;
  return `≈${(ms / 1000).toFixed(1)}s`;
}

export function formatTokensPerSecond(speed: number | null | undefined): string {
  const rounded = Math.round(speed ?? 0);
  if (!Number.isFinite(rounded) || rounded < 1) return "—";
  return `≈${rounded} tok/s`;
}

export function formatPercent(value: number): string {
  return `${(value * 100).toFixed(value < 0.1 ? 1 : 0)}%`;
}

/**
 * 缓存命中率专用。固定 1 位小数。
 * 严格小于 1 时，凡是 0 位或 1 位小数会收成 100 的值都停在 99.9%。
 */
export function formatCacheHitRate(value: number): string {
  if (!(value < 1)) {
    return `${(value * 100).toFixed(1)}%`;
  }
  const percent = value * 100;
  if (percent.toFixed(0) === "100" || percent.toFixed(1) === "100.0") {
    return "99.9%";
  }
  return `${percent.toFixed(1)}%`;
}

const EN_DATE_FORMAT = new Intl.DateTimeFormat("en-US", {
  year: "numeric",
  month: "short",
  day: "numeric",
});

const EN_DATETIME_FORMAT = new Intl.DateTimeFormat("en-US", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false,
});

/** 相对「最后活动」：今天 / N 天前 / 本地日期。 */
export function formatRelativeDay(
  value: string | null,
  now: Date = new Date(),
  locale: Locale = "zh-CN",
): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "—";
  const start = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  const then = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  const days = Math.round((start - then) / 86_400_000);
  if (locale === "en") {
    if (days <= 0) return "Today";
    if (days === 1) return "Yesterday";
    if (days < 14) return `${days} days ago`;
    return EN_DATE_FORMAT.format(date);
  }
  if (days <= 0) return "今天";
  if (days === 1) return "昨天";
  if (days < 14) return `${days} 天前`;
  return formatDateTime(value).slice(0, 10);
}

/** 每 token 单价：避免 `1.25e-7` 这种科学计数。 */
export function formatUnitPrice(value: number): string {
  if (value === 0) return "0";
  return value.toFixed(12).replace(/\.?0+$/, "");
}

export function formatCost(value: number): string {
  if (value === 0) return "$0";
  return Math.abs(value) >= 1 ? `$${value.toFixed(2)}` : `$${value.toFixed(4)}`;
}

/** 本地时间。中文 `YYYY-MM-DD HH:mm`，英文 `MM/DD/YYYY, HH:mm`。空值显示「—」。 */
export function formatDateTime(value: string | null, locale: Locale = "zh-CN"): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "—";
  if (locale === "en") {
    return EN_DATETIME_FORMAT.format(date);
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
