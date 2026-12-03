import { LogicalSize } from "@tauri-apps/api/dpi";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { EmptyState } from "./components/EmptyState";
import { OfficialQuotaList } from "./components/OfficialQuotaPanel";
import { Button } from "./components/ui/Button";
import { useOfficialQuotaUpdates } from "./hooks/useOfficialQuotaUpdates";
import { useTheme } from "./hooks/useTheme";
import { Icon } from "./icons";
import { formatUsd, setDisplayCurrency } from "./lib/format";
import { applyProviderRefresh } from "./lib/officialQuotaRefresh";
import { officialQuotaEmptyCopy } from "./lib/officialQuotaDisplay";
import { visibleOfficialQuotaRows } from "./lib/overviewLayout";
import { readSectionOpen, writeSectionOpen } from "./lib/sectionCollapse";
import {
  measureTrayQuotaWindowHeight,
  TRAY_QUOTA_WIDTH,
} from "./lib/trayQuotaLayout";
import type { OfficialQuotaDto, TrayQuickAction, TraySummaryDto } from "./types";

const TRAY_QUOTA_SECTION_ID = "tray-official-quota";

const TRAY_QUICK_ACTIONS: ReadonlyArray<{
  action: TrayQuickAction;
  label: string;
  icon: "overview" | "clock" | "chat";
}> = [
  { action: "show_main", label: "打开主窗口", icon: "overview" },
  { action: "today_work_timeline", label: "今日工作时间线", icon: "clock" },
  { action: "recent_conversation", label: "最近对话记录", icon: "chat" },
];

export default function TrayQuotaApp() {
  useTheme();
  const [quota, setQuota] = useState<OfficialQuotaDto | null>(null);
  const [summary, setSummary] = useState<TraySummaryDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [arrangeTick, setArrangeTick] = useState(0);
  const [open, setOpen] = useState(() => readSectionOpen(TRAY_QUOTA_SECTION_ID, true));
  const [busyProviders, setBusyProviders] = useState<ReadonlySet<string>>(() => new Set());
  const panelRef = useRef<HTMLElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const summarySeqRef = useRef(0);
  useOfficialQuotaUpdates(setQuota);

  function applySummary(next: TraySummaryDto | null) {
    if (next?.budget_status) {
      setDisplayCurrency({
        symbol: next.budget_status.display_currency_symbol,
        rate: next.budget_status.display_currency_rate,
      });
    }
    setSummary(next);
  }

  function triggerQuickAction(action: TrayQuickAction) {
    void getCurrentWebviewWindow()
      .hide()
      .catch(() => undefined);
    void invoke("open_from_tray", { action }).catch((cause: unknown) => {
      setError(cause instanceof Error ? cause.message : String(cause));
    });
  }

  // 面板空间小，不方便像主窗口那样先弹一句「还要等 N 分钟」再让用户决定要不要硬刷——
  // 点了就是要现在就试一次，所以这里走跳过退避冷却的强制刷新。
  async function refreshProvider(provider: string) {
    setBusyProviders((prev) => {
      const next = new Set(prev);
      next.add(provider);
      return next;
    });
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
        provider,
      });
      setQuota((current) => applyProviderRefresh(current, next, provider));
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusyProviders((prev) => {
        const next = new Set(prev);
        next.delete(provider);
        return next;
      });
    }
  }

  function toggleOpen() {
    setOpen((prev) => {
      const next = !prev;
      writeSectionOpen(TRAY_QUOTA_SECTION_ID, next);
      return next;
    });
  }

  useEffect(() => {
    document.documentElement.classList.add("tray-popup");
    let disposed = false;

    async function fetchSummary() {
      const ticket = ++summarySeqRef.current;
      try {
        const nextSummary = await invoke<TraySummaryDto | null>("get_tray_summary");
        if (!disposed && ticket === summarySeqRef.current && nextSummary) {
          applySummary(nextSummary);
        }
      } catch {
        /* summary is optional in older test stubs */
      }
    }

    async function load() {
      try {
        const nextQuota = await invoke<OfficialQuotaDto>("get_official_quota");
        if (!disposed) {
          setQuota(nextQuota);
          setError(null);
        }
      } catch (cause) {
        if (!disposed) {
          setError(cause instanceof Error ? cause.message : String(cause));
        }
      }
      await fetchSummary();
    }

    void load();
    let unlisten: (() => void) | undefined;
    let unlistenSummary: (() => void) | undefined;
    void listen<OfficialQuotaDto>("tray-quota-shown", (event) => {
      if (disposed) {
        return;
      }
      setQuota(event.payload);
      setError(null);
      void fetchSummary();
    }).then((fn) => {
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
    });
    void listen<TraySummaryDto>("tray-summary-updated", (event) => {
      if (disposed) {
        return;
      }
      summarySeqRef.current += 1;
      applySummary(event.payload);
    }).then((fn) => {
      if (disposed) {
        fn();
        return;
      }
      unlistenSummary = fn;
    });

    function onKey(event: KeyboardEvent) {
      if (event.key === "Escape") {
        void getCurrentWebviewWindow().hide();
      }
    }
    window.addEventListener("keydown", onKey);

    return () => {
      disposed = true;
      unlisten?.();
      unlistenSummary?.();
      window.removeEventListener("keydown", onKey);
      document.documentElement.classList.remove("tray-popup");
    };
  }, []);

  const rows = useMemo(
    () => (quota ? visibleOfficialQuotaRows(quota.rows, quota.hidden_providers) : []),
    [quota],
  );

  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (!panel) {
      return;
    }
    const body = bodyRef.current;
    const height = measureTrayQuotaWindowHeight({
      panelScrollHeight: panel.scrollHeight,
      bodyScrollHeight: body?.scrollHeight ?? 0,
      bodyClientHeight: body?.clientHeight ?? 0,
    });
    void getCurrentWebviewWindow()
      .setSize(new LogicalSize(TRAY_QUOTA_WIDTH, height))
      .catch(() => undefined);
  }, [rows, error, arrangeTick, open, summary]);

  const collapsedSummary = error
    ? "读取失败"
    : quota
      ? rows.length > 0
        ? `${rows.length} 个账号`
        : "所选账号均已隐藏"
      : "正在读取…";

  return (
    <div className="tray-quota-app">
      <article
        ref={panelRef}
        className={["panel", "official-quota-panel", "collapsible-section", open ? "is-open" : "is-collapsed"].join(
          " ",
        )}
      >
        {summary ? <TraySummaryStrip summary={summary} /> : null}
        <div className="panel-head collapsible-head">
          <div className="official-quota-heading">
            <h2>官方额度</h2>
            {open ? (
              <span className="muted official-quota-refresh-hint">
                拖动排序 · 点标题折叠 · 图标强制刷新
              </span>
            ) : null}
          </div>
          <div className="collapsible-actions">
            {open ? null : <span className="muted collapsible-summary">{collapsedSummary}</span>}
            <Button
              variant="icon"
              className="collapsible-toggle"
              aria-expanded={open}
              aria-label={open ? "收起官方额度" : "展开官方额度"}
              title={open ? "收起" : "展开"}
              onClick={toggleOpen}
            >
              <Icon name="chevron" size={13} className="caret" />
            </Button>
          </div>
        </div>
        {open ? (
          <div ref={bodyRef} className="tray-quota-body">
            {error ? (
              <EmptyState compact icon="clock" title="无法读取官方额度" hint={error} />
            ) : rows.length === 0 ? (
              <EmptyState compact icon="clock" {...officialQuotaEmptyCopy(quota)} />
            ) : (
              <OfficialQuotaList
                rows={rows}
                staleAfterMinutes={quota?.stale_after_minutes}
                compactReset
                arrangeable
                busyProviders={busyProviders}
                onRefresh={(provider) => void refreshProvider(provider)}
                onArrange={() => setArrangeTick((tick) => tick + 1)}
              />
            )}
          </div>
        ) : null}
        <footer className="tray-quota-actions" aria-label="快捷入口">
          {TRAY_QUICK_ACTIONS.map((item) => (
            <Button
              key={item.action}
              size="sm"
              className="tray-quota-action-btn"
              onClick={() => triggerQuickAction(item.action)}
            >
              <Icon name={item.icon} size={12} />
              <span>{item.label}</span>
            </Button>
          ))}
        </footer>
      </article>
    </div>
  );
}

function TraySummaryStrip({ summary }: { summary: TraySummaryDto }) {
  const budget = summary.budget_status;
  const hasMonthly = budget.monthly_budget != null && budget.monthly_budget > 0;
  const pct = budget.percent_used ?? null;
  const tone = pct != null && pct >= 100 ? "danger" : pct != null && pct >= 80 ? "warn" : "ok";
  const width = pct != null ? Math.min(100, Math.max(0, pct)) : 0;

  return (
    <div className="tray-summary-strip" aria-label="今日花费与预算进度">
      <div className="tray-summary-row">
        <span className="tray-summary-spend">
          <span className="muted">今日花费</span>
          <strong>
            {formatUsd(summary.today_cost, summary.today_unpriced)}
            {summary.today_unpriced && summary.today_cost != null ? "*" : ""}
          </strong>
        </span>
        {hasMonthly ? (
          <span className="tray-summary-budget-meta">
            本月 {formatUsd(budget.month_to_date_cost, budget.unpriced)} /{" "}
            {formatUsd(budget.monthly_budget, false)}
            {pct != null ? `（${pct.toFixed(0)}%）` : ""}
          </span>
        ) : (
          <span className="tray-summary-budget-meta">
            本月 {formatUsd(budget.month_to_date_cost, budget.unpriced)}
          </span>
        )}
      </div>
      {hasMonthly ? (
        <div
          className="tray-budget-bar"
          role="progressbar"
          aria-label="本月预算进度"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(width)}
        >
          <i className={`tray-budget-bar-fill ${tone}`} style={{ width: `${width}%` }} />
        </div>
      ) : null}
    </div>
  );
}
