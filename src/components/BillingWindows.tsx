import { memo, useEffect, useState } from "react";
import { formatCompact, formatHoursMinutes, formatUsd } from "../lib/format";
import type { BillingWindowDto, BillingWindowsDto } from "../types";
import { SourceIcon } from "./SourceIcon";
import { useI18n, t } from "../i18n/index";

const TICK_MS = 60_000;

export const BillingWindows = memo(function BillingWindows({
  data,
}: {
  data: BillingWindowsDto | null;
}) { useI18n();
  const [, setTick] = useState(0);
  useEffect(() => {
    const bump = () => {
      if (typeof document !== "undefined" && document.hidden) {
        return;
      }
      setTick((value) => value + 1);
    };
    const id = window.setInterval(bump, TICK_MS);
    const onVisibility = () => {
      if (!document.hidden) {
        setTick((value) => value + 1);
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  const current = data?.current ?? [];
  const hours = data?.window_hours ?? 5;

  if (current.length === 0) {
    return <span className="muted">{t("当前没有进行中的窗口")}</span>;
  }

  return (
    <ul className="billing-list">
      {current.map((window) => (
        <WindowRow key={`${window.source}-${window.start}`} window={window} hours={hours} />
      ))}
    </ul>
  );
});

function WindowRow({ window, hours }: { window: BillingWindowDto; hours: number }) {
  const remaining = liveRemainingMinutes(window);
  const elapsed = liveElapsedMinutes(window, hours);
  const span = hours * 60;
  const progress = Math.min(100, (elapsed / Math.max(span, 1)) * 100);

  return (
    <li className="billing-row">
      <SourceIcon source={window.source} size={16} />
      <strong>{window.application}</strong>
      <em>{remaining != null ? t("剩余 {v0}", { v0: formatHoursMinutes(remaining) }) : t("已结束")}</em>
      <div className="billing-bar" aria-hidden="true">
        <i style={{ width: `${progress}%` }} />
      </div>
      <div className="billing-stats">
        <span className="billing-stat">{formatCompact(window.total_tokens)}</span>
        <span className="billing-stat">{formatUsd(window.cost, window.unpriced)}</span>
        <span className="billing-stat">{formatBurn(window)}</span>
        <span className="billing-stat muted">{formatProjection(window)}</span>
      </div>
    </li>
  );
}

function liveRemainingMinutes(window: BillingWindowDto): number | null {
  if (!window.is_active) {
    return null;
  }
  return Math.max(0, (Date.parse(window.end) - Date.now()) / 60_000);
}

function liveElapsedMinutes(window: BillingWindowDto, hours: number): number {
  const elapsed = (Date.now() - Date.parse(window.start)) / 60_000;
  return Math.min(hours * 60, Math.max(0, elapsed));
}

function formatBurn(window: BillingWindowDto): string {
  if (!window.burn) {
    return "—";
  }
  const tokens = t("{v0}/分", { v0: formatCompact(Math.round(window.burn.tokens_per_minute)) });
  if (window.burn.cost_per_hour == null) {
    return tokens;
  }
  return t("{v0} · {v1}/时", { v0: tokens, v1: formatUsd(window.burn.cost_per_hour, false) });
}

function formatProjection(window: BillingWindowDto): string {
  if (!window.projection) {
    return "—";
  }
  const tokens = formatCompact(window.projection.total_tokens);
  if (window.projection.cost == null) {
    return tokens;
  }
  return `${tokens} · ${formatUsd(window.projection.cost, window.unpriced)}`;
}
