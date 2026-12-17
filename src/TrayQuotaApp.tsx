import { LogicalSize } from "@tauri-apps/api/dpi";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { EmptyState } from "./components/EmptyState";
import { QuotaDisplayModeProvider } from "./components/QuotaDisplayMode";
import { OfficialQuotaList } from "./components/OfficialQuotaPanel";
import { Button } from "./components/ui/Button";
import { useOfficialQuotaUpdates } from "./hooks/useOfficialQuotaUpdates";
import { useQuotaRefreshFeedback } from "./hooks/useQuotaRefreshFeedback";
import { useTheme } from "./hooks/useTheme";
import { Icon } from "./icons";
import { appCopy } from "./lib/appCopy";
import { formatDisplayMoney } from "./lib/format";
import { officialQuotaEmptyCopy } from "./lib/officialQuotaDisplay";
import { visibleOfficialQuotaRows } from "./lib/overviewLayout";
import type { SwitchQuotaAccountDto } from "./lib/quotaAccountMeta";
import { readSectionOpen, writeSectionOpen } from "./lib/sectionCollapse";
import { measureTrayQuotaWindowHeight, TRAY_QUOTA_WIDTH } from "./lib/trayQuotaLayout";
import type {
  BudgetStatusDto,
  Filter,
  OfficialQuotaDto,
  OverviewDto,
  TrayQuickAction,
} from "./types";
import { useI18n, t } from "./i18n/index";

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

function todayFilter(): Filter {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  return {
    from: start.toISOString(),
    to: new Date().toISOString(),
    sources: [],
    models: [],
    projects: [],
    providers: [],
  };
}

function TraySpendBar({ onReady }: { onReady: () => void }) {
  const [today, setToday] = useState<number | null>(null);
  const [unpriced, setUnpriced] = useState(false);
  const [budget, setBudget] = useState<BudgetStatusDto | null>(null);
  useEffect(() => {
    let alive = true;
    void invoke<OverviewDto | null>("get_overview", { filter: todayFilter() })
      .then((overview) => {
        if (!alive || !overview) {
          return;
        }
        setToday(overview.cost);
        setUnpriced(overview.unpriced);
      })
      .catch(() => undefined)
      .finally(() => {
        if (alive) {
          onReady();
        }
      });
    void invoke<BudgetStatusDto | null>("get_budget_status")
      .then((status) => {
        if (alive && status) {
          setBudget(status);
        }
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [onReady]);
  const percent = budget?.percent_used ?? null;
  const width = percent == null ? 0 : Math.min(100, Math.max(0, percent));
  const budgetTone =
    percent == null ? "ok" : percent >= 90 ? "danger" : percent >= 75 ? "warn" : "ok";
  return (
    <div className="tray-spend">
      <div className="tray-spend-hero">
        <div className="tray-spend-metric">
          <span className="tray-spend-label">{t("今日")}</span>
          <strong className="tray-spend-value">
            {formatDisplayMoney(null, today, unpriced, budget?.display_fx, budget?.display_symbol)}
          </strong>
        </div>
        <div className="tray-spend-metric is-right">
          <span className="tray-spend-label">{t("本月预算")}</span>
          <strong className={`tray-spend-value tone-${budgetTone}`}>
            {percent != null ? `${percent.toFixed(0)}%` : t("未设置")}
          </strong>
        </div>
      </div>
      <div className="billing-bar" aria-hidden="true">
        <i className={`tone-${budgetTone}`} style={{ width: `${width}%` }} />
      </div>
    </div>
  );
}

export default function TrayQuotaApp() {
  useI18n();
  useTheme();
  const [quota, setQuota] = useState<OfficialQuotaDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [arrangeTick, setArrangeTick] = useState(0);
  const [open, setOpen] = useState(() => readSectionOpen(TRAY_QUOTA_SECTION_ID, true));
  const [arranging, setArranging] = useState(false);
  const [busyProvider, setBusyProvider] = useState<string | null>(null);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [switchBanner, setSwitchBanner] = useState<SwitchQuotaAccountDto | null>(null);
  const [launchNotice, setLaunchNotice] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const { feedback: refreshFeedback, flash: flashRefreshFeedback } = useQuotaRefreshFeedback();
  const [spendTick, setSpendTick] = useState(0);
  const markSpendReady = useCallback(() => {
    setSpendTick((tick) => tick + 1);
  }, []);
  const panelRef = useRef<HTMLElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  useOfficialQuotaUpdates(setQuota);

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
    setBusyProvider(provider);
    setActionError(null);
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
        provider,
      });
      setQuota(next);
      setError(null);
      const updated = next.rows.find((row) => row.provider === provider);
      flashRefreshFeedback(provider, updated && (updated.error || updated.todo) ? "error" : "ok");
    } catch (cause) {
      flashRefreshFeedback(provider, "error");
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusyProvider(null);
    }
  }

  async function switchAccount(id: string) {
    if (switchingId !== null || launchingId !== null) return;
    setSwitchingId(id);
    setLaunchNotice(null);
    setActionError(null);
    try {
      const outcome = await invoke<SwitchQuotaAccountDto>("switch_quota_account", { id });
      setQuota(outcome.quota);
      setSwitchBanner(outcome);
    } catch (cause) {
      setActionError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSwitchingId(null);
    }
  }

  async function launchInstance(id: string) {
    if (switchingId !== null || launchingId !== null) return;
    setLaunchingId(id);
    setSwitchBanner(null);
    setActionError(null);
    try {
      const message = await invoke<string>("launch_quota_account_instance", { id });
      setLaunchNotice(message);
    } catch (cause) {
      setActionError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLaunchingId(null);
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

    async function load() {
      try {
        setQuota(await invoke<OfficialQuotaDto>("get_official_quota"));
        setError(null);
      } catch (cause) {
        setError(cause instanceof Error ? cause.message : String(cause));
      }
    }

    void load();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<OfficialQuotaDto>("tray-quota-shown", (event) => {
      setQuota(event.payload);
      setError(null);
    }).then((fn) => {
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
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
  }, [rows, error, arrangeTick, open, spendTick, switchBanner, launchNotice, actionError]);

  const collapsedSummary = error
    ? t("读取失败")
    : quota
      ? rows.length > 0
        ? t("{v0} 个账号", { v0: rows.length })
        : t("所选账号均已隐藏")
      : t("正在读取…");

  return (
    <div className={arranging ? "tray-quota-app is-arranging" : "tray-quota-app"}>
      <article
        ref={panelRef}
        className={[
          "panel",
          "official-quota-panel",
          "collapsible-section",
          open ? "is-open" : "is-collapsed",
        ].join(" ")}
      >
        <TraySpendBar onReady={markSpendReady} />
        <div className="panel-head collapsible-head">
          <div className="official-quota-heading">
            <h2>{t("官方额度")}</h2>
            {open && arranging ? (
              <span className="muted official-quota-refresh-hint">
                {t("拖动排序 · 点标题折叠 · 图标强制刷新")}</span>
            ) : null}
          </div>
          <div className="collapsible-actions">
            {open && rows.length > 1 ? (
              <Button
                variant="text"
                className="tray-arrange-btn"
                onClick={() => setArranging((prev) => !prev)}
              >
                {arranging ? t("完成排序") : t("调整排序")}
              </Button>
            ) : null}
            {open ? null : <span className="muted collapsible-summary">{collapsedSummary}</span>}
            <Button
              variant="icon"
              className="collapsible-toggle"
              aria-expanded={open}
              aria-label={open ? t("收起官方额度") : t("展开官方额度")}
              title={open ? t("收起") : t("展开")}
              onClick={toggleOpen}
            >
              <Icon name="chevron" size={13} className="caret" />
            </Button>
          </div>
        </div>
        {open ? (
          <div ref={bodyRef} className="tray-quota-body">
            {switchBanner ? (
              <div className="tray-switch-banner" role="status">
                <span>{appCopy(switchBanner.note)}</span>
                <div className="tray-switch-banner-actions">
                  {switchBanner.previous_account_id ? (
                    <Button
                      size="sm"
                      disabled={switchingId !== null || launchingId !== null}
                      onClick={() => {
                        if (switchBanner.previous_account_id) {
                          void switchAccount(switchBanner.previous_account_id);
                        }
                      }}
                    >
                      {t("切回上一个")}
                    </Button>
                  ) : null}
                  <Button
                    variant="icon"
                    className="tray-switch-dismiss"
                    aria-label={t("关闭提示")}
                    onClick={() => setSwitchBanner(null)}
                  >
                    <Icon name="close" size={11} />
                  </Button>
                </div>
              </div>
            ) : null}
            {launchNotice ? (
              <div className="tray-switch-banner" role="status">
                <span>{appCopy(launchNotice)}</span>
                <Button
                  variant="icon"
                  className="tray-switch-dismiss"
                  aria-label={t("关闭提示")}
                  onClick={() => setLaunchNotice(null)}
                >
                  <Icon name="close" size={11} />
                </Button>
              </div>
            ) : null}
            {actionError ? (
              <div className="tray-switch-banner is-error" role="alert">
                <span>{appCopy(actionError)}</span>
                <Button
                  variant="icon"
                  className="tray-switch-dismiss"
                  aria-label={t("关闭提示")}
                  onClick={() => setActionError(null)}
                >
                  <Icon name="close" size={11} />
                </Button>
              </div>
            ) : null}
            {error ? (
              <EmptyState compact icon="clock" title={t("无法读取官方额度")} hint={error} />
            ) : rows.length === 0 ? (
              <EmptyState compact icon="clock" {...officialQuotaEmptyCopy(quota)} />
            ) : (
              <QuotaDisplayModeProvider mode={quota?.display_mode}>
                <OfficialQuotaList
                  rows={rows}
                  staleAfterMinutes={quota?.stale_after_minutes}
                  compactReset
                  arrangeable
                  showLocalEstimate={false}
                  busyProvider={busyProvider}
                  switchingAccountId={switchingId}
                  launchingAccountId={launchingId}
                  refreshFeedback={refreshFeedback}
                  onRefresh={(provider) => void refreshProvider(provider)}
                  onSwitchAccount={arranging ? undefined : (id) => void switchAccount(id)}
                  onLaunchInstance={arranging ? undefined : (id) => void launchInstance(id)}
                  onArrange={() => setArrangeTick((tick) => tick + 1)}
                />
              </QuotaDisplayModeProvider>
            )}
          </div>
        ) : null}
        <footer className="tray-quota-actions" aria-label={t("快捷入口")}>
          {TRAY_QUICK_ACTIONS.map((item) => (
            <Button
              key={item.action}
              size="sm"
              className="tray-quota-action-btn"
              onClick={() => triggerQuickAction(item.action)}
            >
              <Icon name={item.icon} size={12} />
              <span>{t(item.label)}</span>
            </Button>
          ))}
        </footer>
      </article>
    </div>
  );
}
