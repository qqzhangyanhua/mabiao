import { useTickingNow } from "../hooks/useTickingNow";
import {
  OFFICIAL_QUOTA_EXHAUST_TITLE,
  officialQuotaAmountLabel,
  officialQuotaExhaustLabel,
  officialQuotaResetLabel,
  officialQuotaShowsReset,
} from "../lib/officialQuotaDisplay";
import type { OfficialQuotaWindow } from "../types";
import { t } from "../i18n/index";
import { appCopy } from "../lib/appCopy";

/**
 * 一组额度窗口的画法：有百分比就画进度条、只有金额就报金额。
 * 纯余额只写剩余金额和币种，不画反过来的进度条，也不写「重置时间未知」。
 */
export function OfficialQuotaWindows({
  provider = "",
  windows,
  compactReset = false,
}: {
  provider?: string;
  windows: OfficialQuotaWindow[];
  compactReset?: boolean;
}) {
  const nowMs = useTickingNow();
  return (
    <div className="official-quota-windows">
      {windows.map((window, index) => {
        const percent = window.used_percent;
        const amount = officialQuotaAmountLabel(window);
        const exhaust = officialQuotaExhaustLabel(window.exhaust, nowMs, compactReset);
        const reset = officialQuotaShowsReset(window)
          ? officialQuotaResetLabel(provider, window.resets_at, compactReset)
          : null;
        return (
          <div
            className={exhaust ? "official-quota-window has-exhaust" : "official-quota-window"}
            key={`${window.kind}:${window.currency ?? ""}:${index}`}
          >
            <span title={appCopy(window.label)}>{appCopy(window.label)}</span>
            <strong>{percent == null ? (amount ?? "—") : `${percent.toFixed(0)}%`}</strong>
            {percent == null ? null : (
              <div className="billing-bar" aria-hidden="true">
                <i style={{ width: `${Math.min(100, Math.max(0, percent))}%` }} />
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
          </div>
        );
      })}
    </div>
  );
}
