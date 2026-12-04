import { t } from "../i18n/index";

export type QuotaDisplayMode = "used" | "remaining";

export type QuotaPaceVerdict = "快于匀速" | "慢于匀速" | "与匀速持平";

export type QuotaPace = {
  shownPercent: number;
  tickPercent: number;
  verdict: QuotaPaceVerdict;
  hoverKey:
    | "按时间匀速，此刻应已用 {v0}%（实际 {v1}%，{v2}）"
    | "按时间匀速，此刻应剩余 {v0}%（实际 {v1}%，{v2}）";
};

export function quotaDisplayMode(value: string | null | undefined): QuotaDisplayMode {
  return value === "remaining" ? "remaining" : "used";
}

/** 已用模式原样返回；剩余模式把已用翻成剩余并夹在 0–100。 */
export function shownQuotaPercent(usedPercent: number, mode: QuotaDisplayMode): number {
  if (mode === "used") return usedPercent;
  return Math.min(100, Math.max(0, 100 - usedPercent));
}

/**
 * 匀速刻度。`window_seconds` 和 `resets_at` 缺一就不画。
 * 快慢按已用百分比比较，两种显示口径用同一句结论。
 */
export function quotaPace(input: {
  usedPercent: number;
  windowSeconds: number | null | undefined;
  resetsAt: string | null | undefined;
  mode: QuotaDisplayMode;
  nowMs: number;
}): QuotaPace | null {
  const windowSeconds = input.windowSeconds;
  if (windowSeconds == null || windowSeconds <= 0 || !input.resetsAt) return null;
  const resetMs = Date.parse(input.resetsAt);
  if (!Number.isFinite(resetMs)) return null;
  const remainingSec = Math.min(windowSeconds, Math.max(0, (resetMs - input.nowMs) / 1000));
  const paceUsed = ((windowSeconds - remainingSec) / windowSeconds) * 100;
  const verdict: QuotaPaceVerdict =
    input.usedPercent > paceUsed + 1e-6
      ? "快于匀速"
      : input.usedPercent < paceUsed - 1e-6
        ? "慢于匀速"
        : "与匀速持平";
  const tickUsed = Math.min(100, Math.max(0, paceUsed));
  return {
    shownPercent: shownQuotaPercent(input.usedPercent, input.mode),
    tickPercent: input.mode === "remaining" ? 100 - tickUsed : tickUsed,
    verdict,
    hoverKey:
      input.mode === "remaining"
        ? "按时间匀速，此刻应剩余 {v0}%（实际 {v1}%，{v2}）"
        : "按时间匀速，此刻应已用 {v0}%（实际 {v1}%，{v2}）",
  };
}

export function quotaPaceTitle(pace: QuotaPace): string {
  return t(pace.hoverKey, {
    v0: Math.round(pace.tickPercent),
    v1: Math.round(pace.shownPercent),
    v2: t(pace.verdict),
  });
}
