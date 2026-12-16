import { useTickingNow } from "../hooks/useTickingNow";
import {
  OFFICIAL_QUOTA_EXHAUST_TITLE,
  OFFICIAL_QUOTA_LOCAL_ESTIMATE_NOTE,
  officialQuotaAmountLabel,
  officialQuotaExhaustLabel,
  officialQuotaLocalEstimateLabel,
  officialQuotaResetLabel,
  officialQuotaShowsReset,
} from "../lib/officialQuotaDisplay";
import { quotaPace, quotaPaceTitle, shownQuotaPercent } from "../lib/quotaPace";
import type { OfficialQuotaWindow } from "../types";
import { t } from "../i18n/index";
import { appCopy } from "../lib/appCopy";
import { useQuotaDisplayMode } from "./QuotaDisplayMode";

/**
 * 一组额度窗口的画法：有百分比就画进度条、只有金额就报金额。
 * 纯余额只写剩余金额和币种，不画反过来的进度条，也不写「重置时间未知」。
 */
export function OfficialQuotaWindows({
  provider = "",
  windows,
  compactReset = false,
  showLocalEstimate = true,
}: {
  provider?: string;
  windows: OfficialQuotaWindow[];
  compactReset?: boolean;
  showLocalEstimate?: boolean;
}) {
  const nowMs = useTickingNow();
  const mode = useQuotaDisplayMode();
  const estimates = showLocalEstimate
    ? windows.map((window) => officialQuotaLocalEstimateLabel(window.local_estimate))
    : [];
  const hasLocalEstimate = estimates.some((item) => item != null);
  return (
    <div className="official-quota-windows">
      {windows.map((window, index) => {
        const percent = window.used_percent;
        const pace =
          percent == null
            ? null
            : quotaPace({
                usedPercent: percent,
                windowSeconds: window.window_seconds,
                resetsAt: window.resets_at,
                mode,
                nowMs,
              });
        const shown = percent == null ? null : (pace?.shownPercent ?? shownQuotaPercent(percent, mode));
        const paceTitle = pace ? quotaPaceTitle(pace) : undefined;
        const amount = officialQuotaAmountLabel(window);
        const exhaust = officialQuotaExhaustLabel(window.exhaust, nowMs, compactReset);
        const reset = officialQuotaShowsReset(window)
          ? officialQuotaResetLabel(provider, window.resets_at, compactReset)
          : null;
        const estimate = estimates[index] ?? null;
        const urgencyTone =
          percent == null
            ? ""
            : percent >= 90
              ? "tone-danger"
              : percent >= 70
                ? "tone-warn"
                : "tone-ok";
        return (
          <div
            className={exhaust ? "official-quota-window has-exhaust" : "official-quota-window"}
            key={`${window.kind}:${window.currency ?? ""}:${index}`}
          >
            <span title={appCopy(window.label)}>{appCopy(window.label)}</span>
            <strong className={urgencyTone || undefined} title={paceTitle}>
              {shown == null
                ? (amount ?? "—")
                : mode === "remaining"
                  ? t("剩 {v0}%", { v0: shown.toFixed(0) })
                  : `${shown.toFixed(0)}%`}
            </strong>
            {shown == null ? null : (
              <div
                className={pace ? "billing-bar has-pace" : "billing-bar"}
                title={paceTitle}
                aria-hidden="true"
              >
                <i
                  className={urgencyTone || undefined}
                  style={{ width: `${Math.min(100, Math.max(0, shown))}%` }}
                />
                {pace ? (
                  <span className="quota-pace-tick" style={{ left: `${pace.tickPercent}%` }} />
                ) : null}
              </div>
            )}
            {reset ? (
              <span className="muted" title={reset.title}>
                {reset.text}
              </span>
            ) : null}
            {percent != null && amount ? (
              <span className="muted official-quota-amount">{amount}</span>
            ) : null}
            {exhaust ? (
              <span className="muted official-quota-exhaust" title={t(OFFICIAL_QUOTA_EXHAUST_TITLE)}>
                {exhaust}
              </span>
            ) : null}
            {estimate ? (
              <span
                className={
                  estimate.period === "previous"
                    ? "muted official-quota-estimate is-previous"
                    : "muted official-quota-estimate"
                }
                data-quota-local-estimate={estimate.period}
                title={estimate.title}
              >
                {estimate.text}
              </span>
            ) : null}
          </div>
        );
      })}
      {hasLocalEstimate ? (
        <span className="muted official-quota-estimate-note">
          {t(OFFICIAL_QUOTA_LOCAL_ESTIMATE_NOTE)}
        </span>
      ) : null}
    </div>
  );
}
