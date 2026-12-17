import type {
  OfficialQuotaDto,
  OfficialQuotaFreshness,
  OfficialQuotaRow,
  OfficialQuotaWindow,
  QuotaExhaustDto,
  QuotaLocalEstimateDto,
  QuotaLocalEstimatePeriod,
} from "../types";
import { appCopy } from "./appCopy";
import {
  formatClock,
  formatCompact,
  formatUsdCompact,
  formatUtcClock,
  formatWindowClock,
  relativeTime,
} from "./format";
import { officialQuotaAttributionId, officialQuotaProviderLabel } from "./overviewLayout";
import { t } from "../i18n/index";

export const OFFICIAL_QUOTA_FRESHNESS_STATUS: Record<OfficialQuotaFreshness, string> = {
  official: "官方",
  stale: "已过期",
  unavailable: "暂无",
};

export type OfficialQuotaRowTone = "ok" | "warn" | "idle";

/** 徽章文案：取数失败时 freshness 仍可能是 official，不能再标「官方」。 */
export function officialQuotaStatusLabel(
  row: Pick<OfficialQuotaRow, "freshness" | "error"> & { windows: { length: number } },
): string {
  if (row.error) {
    return row.windows.length > 0 ? t("上次成功") : t("失败");
  }
  return t(OFFICIAL_QUOTA_FRESHNESS_STATUS[row.freshness]);
}

/** 行色：有 error 时 freshness=official 也不能走绿。 */
export function officialQuotaRowTone(
  row: Pick<OfficialQuotaRow, "freshness" | "error">,
): OfficialQuotaRowTone {
  if (row.error) {
    return "warn";
  }
  if (row.freshness === "official") {
    return "ok";
  }
  if (row.freshness === "stale") {
    return "warn";
  }
  return "idle";
}

/** 认得出符号的币种直接写符号，其余用代码后缀，缺币种就只给数字。 */
const CURRENCY_SYMBOLS: Record<string, string> = {
  USD: "$",
  CNY: "¥",
  EUR: "€",
  JPY: "¥",
  GBP: "£",
};

export function formatQuotaAmount(value: number, currency: string | null): string {
  // 小数位跟着量级走：$0.42 要看得见分，$1234 不需要。
  const digits = Math.abs(value) < 100 ? 2 : 0;
  const text = value.toLocaleString("en-US", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
  if (!currency) {
    return text;
  }
  const symbol = CURRENCY_SYMBOLS[currency.toUpperCase()];
  return symbol ? `${symbol}${text}` : `${text} ${currency.toUpperCase()}`;
}

export const OFFICIAL_QUOTA_EXHAUST_TITLE = "按最近两次官方快照估计，不是官方给出的时间";

export const OFFICIAL_QUOTA_LOCAL_ESTIMATE_NOTE = "仅基于本机调用估算，多设备共用偏低";

export type OfficialQuotaLocalEstimateDisplay = {
  period: QuotaLocalEstimatePeriod;
  text: string;
  title: string;
};

/** 格式化估值对应的固定周期范围；同日省略结束日期，跨日保留两端日期时间。 */
export function formatQuotaEstimatePeriod(windowStart: string, windowEnd: string): string {
  const start = new Date(windowStart);
  const end = new Date(windowEnd);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) {
    return `${windowStart}–${windowEnd}`;
  }
  const sameDay =
    start.getFullYear() === end.getFullYear() &&
    start.getMonth() === end.getMonth() &&
    start.getDate() === end.getDate();
  if (sameDay) {
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${formatWindowClock(windowStart)}–${pad(end.getHours())}:${pad(end.getMinutes())}`;
  }
  return `${formatWindowClock(windowStart)}–${formatWindowClock(windowEnd)}`;
}

/** 固定窗口本机整窗吞吐与等效 API 标价估算行的统一展示文案与归属提示。 */
export function officialQuotaLocalEstimateLabel(
  estimate: QuotaLocalEstimateDto | null | undefined,
): OfficialQuotaLocalEstimateDisplay | null {
  if (!estimate || !Number.isFinite(estimate.estimated_window_tokens) || estimate.estimated_window_tokens <= 0) {
    return null;
  }
  const tokens = formatCompact(estimate.estimated_window_tokens);
  const usd =
    estimate.estimated_api_usd != null &&
    Number.isFinite(estimate.estimated_api_usd) &&
    estimate.estimated_api_usd >= 0
      ? formatUsdCompact(estimate.estimated_api_usd, false)
      : null;
  const periodLabel = formatQuotaEstimatePeriod(estimate.window_start, estimate.window_end);
  const partial = estimate.partial_pricing === true;

  if (estimate.period === "previous") {
    const text = usd
      ? t("上期（{v0}）整窗 ≈ {v1} tokens · ≈ {v2} API 标价", {
          v0: periodLabel,
          v1: tokens,
          v2: usd,
        })
      : t("上期（{v0}）整窗 ≈ {v1} tokens", { v0: periodLabel, v1: tokens });
    const title = partial
      ? t(
          "来源周期（{v0}）· 新窗口尚不足 5% 或暂无本机消耗，暂对照上期有效估值 · 含未定价模型，标价偏低 · 仅基于本机调用估算，多设备共用偏低",
          { v0: periodLabel },
        )
      : t(
          "来源周期（{v0}）· 新窗口尚不足 5% 或暂无本机消耗，暂对照上期有效估值 · 仅基于本机调用估算，多设备共用偏低",
          { v0: periodLabel },
        );
    return { period: "previous", text, title };
  }

  const text = usd
    ? t("整窗 ≈ {v0} tokens · ≈ {v1} API 标价", { v0: tokens, v1: usd })
    : t("整窗 ≈ {v0} tokens", { v0: tokens });
  const localTokens = formatCompact(estimate.local_tokens);
  const percent = Number.isFinite(estimate.used_percent)
    ? String(Math.round(estimate.used_percent * 10) / 10)
    : "—";
  const title = partial
    ? t(
        "当前周期（{v0}）· 本机 {v1} tokens ÷ {v2}% · 含未定价模型，标价偏低 · 仅基于本机调用估算，多设备共用偏低",
        { v0: periodLabel, v1: localTokens, v2: percent },
      )
    : t(
        "当前周期（{v0}）· 本机 {v1} tokens ÷ {v2}% · 仅基于本机调用估算，多设备共用偏低",
        { v0: periodLabel, v1: localTokens, v2: percent },
      );
  return { period: "current", text, title };
}

/** Copilot 高级请求按 GitHub 文档每月 1 日 00:00:00 UTC 重置，不是本机时区日切。 */
export const COPILOT_RESET_TITLE =
  "GitHub 官方按 UTC 零点重置（每月 1 日 00:00:00 UTC），不是本机时区日切";

/** 行标题用 Rust 已经拼好的 `application`。不追加「当前本机」。 */
export function officialQuotaRowTitle(
  row: Pick<OfficialQuotaRow, "application"> & {
    provider?: string;
    base_provider?: string | null;
    account_label?: string | null;
    is_active_local?: boolean;
  },
): string {
  return row.application;
}

export function officialQuotaResetLabel(
  provider: string,
  resetsAt: string | null,
  compact = false,
): { text: string; title?: string } {
  if (!resetsAt) {
    return { text: t("重置时间未知") };
  }
  const slug = officialQuotaAttributionId({ provider });
  if (slug === "copilot") {
    return {
      text: t("重置 {v0}", { v0: formatUtcClock(resetsAt, compact) }),
      title: t(COPILOT_RESET_TITLE),
    };
  }
  return {
    text: t("重置 {v0}", { v0: compact ? formatWindowClock(resetsAt) : formatClock(resetsAt) }),
    title: formatClock(resetsAt),
  };
}

export function officialQuotaExhaustLabel(
  exhaust: QuotaExhaustDto | null | undefined,
  nowMs = Date.now(),
  compact = false,
): string | null {
  if (!exhaust) {
    return null;
  }
  if (exhaust.kind === "exhausted") {
    return t("已打满");
  }
  if (exhaust.kind === "will_not_hit") {
    return t("本窗估计打不满");
  }
  if (!exhaust.at) {
    return null;
  }
  const at = Date.parse(exhaust.at);
  if (Number.isNaN(at)) {
    return null;
  }
  if (at <= nowMs) {
    return t("预计已撞线");
  }
  return t("预计 {v0} 撞线", { v0: formatExhaustClock(exhaust.at, nowMs, compact) });
}

function formatExhaustClock(iso: string, nowMs: number, compact: boolean): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) {
    return iso;
  }
  const now = new Date(nowMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  const sameDay =
    at.getFullYear() === now.getFullYear() &&
    at.getMonth() === now.getMonth() &&
    at.getDate() === now.getDate();
  if (sameDay) {
    return `${pad(at.getHours())}:${pad(at.getMinutes())}`;
  }
  if (compact) {
    return formatWindowClock(iso);
  }
  return `${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/**
 * 进度条旁边那行金额：`已用 $19 / 共 $50`。
 *
 * 缺上限时降级成只报已用——充值制的站点常常只认已用，那一行仍然有用。
 * 两个都没有返回 null，界面就不画这一行。
 */
export function officialQuotaAmountLabel(
  window: Pick<OfficialQuotaWindow, "used_amount" | "limit_amount" | "currency"> & {
    remaining_amount?: number | null;
  },
): string | null {
  const used = window.used_amount;
  const limit = window.limit_amount;
  const currency = window.currency;
  if (used != null && limit != null) {
    return t("已用 {v0} / 共 {v1}", { v0: formatQuotaAmount(used, currency), v1: formatQuotaAmount(limit, currency) });
  }
  if (used != null) {
    return t("已用 {v0}", { v0: formatQuotaAmount(used, currency) });
  }
  if (limit != null) {
    return t("共 {v0}", { v0: formatQuotaAmount(limit, currency) });
  }
  if (window.remaining_amount != null) {
    return t("剩余 {v0}", { v0: formatQuotaAmount(window.remaining_amount, currency) });
  }
  return null;
}

export function officialQuotaAgeLabel(capturedAt: string | null, now = Date.now()): string | null {
  if (!capturedAt) {
    return null;
  }
  if (Number.isNaN(Date.parse(capturedAt))) {
    return null;
  }
  return relativeTime(capturedAt, now);
}

/** 格式化账号最近一次切换时间（对应卡片「切换时间：2026/12/14 10:30」）。 */
export function formatLastSwitchedAt(
  iso: string | null | undefined,
): { text: string; title: string } | null {
  if (!iso) {
    return null;
  }
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) {
    return null;
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  const compact = `${parsed.getFullYear()}/${pad(parsed.getMonth() + 1)}/${pad(parsed.getDate())} ${pad(parsed.getHours())}:${pad(parsed.getMinutes())}`;
  return {
    text: t("切换时间：{v0}", { v0: compact }),
    title: formatClock(iso),
  };
}

/** 格式化 Antigravity / Google One AI 可用积分余额（如「可用 AI 积分：0」）。 */
export function formatAvailableCredits(credits: number | null | undefined): string | null {
  if (credits == null || !Number.isFinite(credits) || credits < 0) {
    return null;
  }
  const rounded = Math.round(credits * 100) / 100;
  const numberText = Number.isInteger(rounded)
    ? rounded.toLocaleString("en-US")
    : rounded.toLocaleString("en-US", { maximumFractionDigits: 2 });
  return t("可用 AI 积分：{v0}", { v0: numberText });
}

export function officialQuotaFreshnessTitle(
  freshness: OfficialQuotaFreshness,
  capturedAt: string | null,
  staleAfterMinutes: number,
  error: string | null = null,
  hasWindows = false,
): string {
  const clock = capturedAt ? formatClock(capturedAt) : null;
  if (error) {
    if (hasWindows) {
      return clock ? t("上次取数失败，显示 {v0} 的缓存", { v0: clock }) : t("上次取数失败，显示缓存数字");
    }
    return t("取数失败，暂无可用缓存");
  }
  if (freshness === "unavailable") {
    return t("尚未取到官方额度");
  }
  if (freshness === "official") {
    return clock
      ? t("官方快照，{v0} 更新。{v1} 分钟内视为新鲜", { v0: clock, v1: staleAfterMinutes })
      : t("官方快照，{v0} 分钟内视为新鲜", { v0: staleAfterMinutes });
  }
  return clock
    ? t("本地缓存超过 {v0} 分钟未更新（{v1}）。已过期指缓存超时，不是额度用完", { v0: staleAfterMinutes, v1: clock })
    : t("本地缓存超过 {v0} 分钟未更新。已过期指缓存超时，不是额度用完", { v0: staleAfterMinutes });
}

export function officialQuotaRefreshHint(staleAfterMinutes: number): string {
  return t("菜单栏每 5 分钟自动刷新 · 超过 {v0} 分钟未更新标为过期（指缓存）", { v0: staleAfterMinutes });
}

export function officialQuotaSettingsRefreshNote(staleAfterMinutes: number): string {
  return t("打开总览或点「刷新额度」时取数；菜单栏每 5 分钟自动再刷。超过 {v0} 分钟未更新标为过期，仍显示上次数字。", { v0: staleAfterMinutes });
}

/** 缺凭证时跳到对应设置锚点。自定义提供商和内置账号不在同一块。 */
export function officialQuotaSettingsAnchor(provider: string): string {
  return provider.startsWith("custom:") ? "settings-custom-quota" : "settings-official-quota";
}

/** 纯余额没有重置时刻。不写「重置时间未知」，免得读成坏数据。 */
export function officialQuotaShowsReset(window: {
  kind: string;
  used_percent: number | null;
  resets_at: string | null;
  remaining_amount?: number | null;
}): boolean {
  if (window.resets_at) {
    return true;
  }
  if (window.kind === "balance") {
    return false;
  }
  return !(window.remaining_amount != null && window.used_percent == null);
}

export function officialQuotaUndetectedNote(undetected: string[]): string | null {
  if (undetected.length === 0) {
    return null;
  }
  const names = undetected.map((id) => officialQuotaProviderLabel(id)).join(t("、"));
  return t("未检测到本机登录态、暂不显示：{v0}。登录对应客户端后会自动出现。", { v0: names });
}

export function officialQuotaEmptyCopy(data: OfficialQuotaDto | null): {
  title: string;
  hint: string;
} {
  if (!data) {
    return { title: t("正在读取官方额度…"), hint: t("先显示上次缓存，再后台刷新") };
  }
  const undetected = officialQuotaUndetectedNote(data.undetected);
  if (undetected) {
    return { title: t("暂无已登录的官方额度账号"), hint: undetected };
  }
  return { title: t("所选账号均已隐藏"), hint: t("在「配置显示」里打开要看的账号") };
}

export type OfficialQuotaPlanKind = "flagship" | "bronze" | "paid" | "free";

/** Ultra / SuperGrok Heavy 金色，Pro 青铜，其余付费铂金，Free 压暗。 */
export function officialQuotaPlanKind(plan: string): OfficialQuotaPlanKind {
  const key = plan.trim().toLowerCase();
  if (key === "ultra" || key === "supergrok heavy") {
    return "flagship";
  }
  if (key === "pro") {
    return "bronze";
  }
  if (key === "free" || key === "x basic") {
    return "free";
  }
  return "paid";
}

export function officialQuotaPlanClass(plan: string): string {
  return `official-quota-plan is-${officialQuotaPlanKind(plan)}`;
}

export type OfficialQuotaNotice =
  | { kind: "todo"; text: string }
  | {
      kind: "error";
      summary: string;
      detail: string;
      canRetryInline: boolean;
    };

/** 是否为退避冷却拦截提示（点「强制重试」可跳过冷却立即请求）。 */
export function isOfficialQuotaCooldownError(error: string | null | undefined): boolean {
  if (!error) {
    return false;
  }
  return /后自动重试|retry automatically in/i.test(error);
}

/** 是否属于可通过重新授权或重新导入凭证恢复的错误/待办。 */
export function needsOfficialQuotaRecovery(row: {
  todo: string | null;
  error: string | null;
}): boolean {
  if (row.todo) {
    return true;
  }
  if (!row.error || isOfficialQuotaCooldownError(row.error)) {
    return false;
  }
  return /登录|凭证|过期|失效|加密|验证|重新授权|重新导入|401|expired|unauthorized/i.test(
    row.error,
  );
}

/** 首页与托盘额度行底通知：待办直出，报错按有无缓存窗口收敛为简短说明与可展开原文。 */
export function officialQuotaNotice(row: {
  todo: string | null;
  error: string | null;
  windows: { length: number };
}): OfficialQuotaNotice | null {
  if (row.todo) {
    return { kind: "todo", text: appCopy(row.todo) };
  }
  if (row.error) {
    const hasWindows = row.windows.length > 0;
    const cooldown = isOfficialQuotaCooldownError(row.error);
    return {
      kind: "error",
      summary: cooldown
        ? hasWindows
          ? t("冷却中，当前展示上次缓存")
          : t("冷却中，暂未重新请求")
        : hasWindows
          ? t("刷新失败，当前展示上次缓存")
          : t("取数失败"),
      detail: appCopy(row.error),
      canRetryInline: !hasWindows,
    };
  }
  return null;
}
