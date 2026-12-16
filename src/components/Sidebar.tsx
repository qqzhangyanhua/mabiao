import { useEffect, useState } from "react";
import { primaryModifierLabel } from "../hooks/useKeyboardShortcuts";
import type { ResolvedTheme } from "../hooks/useTheme";
import { Icon } from "../icons";
import {
  SIDEBAR_GROUPS,
  isAnalyticsView,
  isCursorView,
  shortcutLegend,
  type AnalyticsSubview,
  type CursorSubview,
  type SidebarEntry,
} from "../lib/nav";
import { viewTitle } from "../lib/viewTitle";
import type { View } from "../types";
import appIcon from "../../src-tauri/icons/icon.png";
import { t } from "../i18n/index";

export { viewTitle };

const SIDEBAR_COLLAPSED_KEY = "mabiao:sidebar-collapsed";

function loadCollapsed(): boolean {
  try {
    return window.localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "1";
  } catch {
    return false;
  }
}

type ConnTone = "ok" | "busy" | "partial" | "off";

const CONN_TITLE: Record<ConnTone, string> = {
  ok: "连接正常",
  busy: "正在同步",
  partial: "部分失败",
  off: "连接异常",
};

function connTone(connected: boolean, busy: boolean, partial: boolean): ConnTone {
  if (!connected) {
    return "off";
  }
  if (busy) {
    return "busy";
  }
  if (partial) {
    return "partial";
  }
  return "ok";
}

function liveDotClass(tone: ConnTone): string {
  return tone === "ok" ? "live-dot" : `live-dot ${tone}`;
}

export function Sidebar({
  view,
  busy,
  catalogSyncing = false,
  progressPercent = null,
  connected,
  partial,
  status,
  theme = "dark",
  onToggleTheme,
  onOpenPalette,
  onNavigate,
}: {
  view: View;
  busy: boolean;
  catalogSyncing?: boolean;
  progressPercent?: number | null;
  connected: boolean;
  partial: boolean;
  status: string;
  theme?: ResolvedTheme;
  onToggleTheme?: () => void;
  onOpenPalette?: () => void;
  onNavigate: (view: View) => void;
}) {
  const [collapsed, setCollapsed] = useState(loadCollapsed);
  const [lastAnalytics, setLastAnalytics] = useState<AnalyticsSubview>(() =>
    isAnalyticsView(view) ? view : "trend",
  );
  const [lastCursor, setLastCursor] = useState<CursorSubview>(() =>
    isCursorView(view) ? view : "cursor",
  );

  if (isAnalyticsView(view) && view !== lastAnalytics) {
    setLastAnalytics(view);
  }
  if (isCursorView(view) && view !== lastCursor) {
    setLastCursor(view);
  }

  const syncing = busy || catalogSyncing;
  const tone = connTone(connected, syncing, partial);
  const toneTitle = t(CONN_TITLE[tone]);
  const showProgressBar = syncing && progressPercent !== null;
  const modLabel = primaryModifierLabel();

  useEffect(() => {
    try {
      window.localStorage.setItem(SIDEBAR_COLLAPSED_KEY, collapsed ? "1" : "0");
    } catch {
      // localStorage 不可用时忽略
    }
  }, [collapsed]);

  function handleEntryClick(entry: SidebarEntry) {
    if (entry.id === "analytics") {
      onNavigate(lastAnalytics);
      return;
    }
    if (entry.id === "cursor-hub") {
      onNavigate(lastCursor);
      return;
    }
    onNavigate(entry.targetView);
  }

  return (
    <aside className={collapsed ? "sidebar collapsed" : "sidebar"}>
      <div className="sidebar-drag-strip" data-tauri-drag-region />
      <div className="brand" data-tauri-drag-region>
        <img src={appIcon} alt="" width={28} height={28} className="brand-logo" />
        <div className={collapsed ? "sr-only" : "brand-copy"}>
          <div className="brand-name">{t("码表")}</div>
          <div className="brand-meta">Mabiao</div>
        </div>
        {!collapsed ? (
          <button
            type="button"
            className="sidebar-collapse-icon"
            onClick={() => setCollapsed(true)}
            aria-pressed={collapsed}
            aria-label={t("收起侧边栏")}
            title={t("收起侧边栏")}
          >
            <Icon name="panelLeft" size={15} />
          </button>
        ) : null}
      </div>

      {onOpenPalette ? (
        <button
          type="button"
          className="sidebar-search-trigger"
          onClick={onOpenPalette}
          aria-label={t("打开命令面板")}
          title={`${t("打开命令面板")} (${modLabel}K)`}
        >
          <Icon name="search" size={14} />
          <span className={collapsed ? "sr-only" : "sidebar-search-text"}>{t("搜索或跳转…")}</span>
          {!collapsed ? <kbd className="sidebar-kbd">{modLabel}K</kbd> : null}
        </button>
      ) : null}

      <nav className="nav" aria-label={t("主导航")}>
        {SIDEBAR_GROUPS.map((group) => (
          <div className="nav-group" key={group.label}>
            <div className={collapsed ? "sr-only" : "nav-group-label"}>{t(group.label)}</div>
            {group.items.map((item) => {
              const label = t(item.label);
              const active = item.matches(view);
              return (
                <button
                  key={item.id}
                  type="button"
                  className={active ? "nav-btn active" : "nav-btn"}
                  aria-current={active ? "page" : undefined}
                  onClick={() => handleEntryClick(item)}
                  title={collapsed ? (item.shortcut ? `${label} · ${item.shortcut}` : label) : undefined}
                  aria-keyshortcuts={item.shortcut ?? undefined}
                >
                  <span className="nav-btn-icon" aria-hidden="true">
                    <Icon name={item.icon} size={15} />
                  </span>
                  <span className={collapsed ? "sr-only" : "nav-btn-label"}>{label}</span>
                  {!collapsed && item.shortcut ? (
                    <span className="nav-btn-key" aria-hidden="true">
                      {item.shortcut}
                    </span>
                  ) : null}
                </button>
              );
            })}
          </div>
        ))}
      </nav>

      {collapsed ? (
        <div className="sidebar-foot collapsed-foot">
          <button
            type="button"
            className="sidebar-foot-icon-btn"
            onClick={() => setCollapsed(false)}
            aria-pressed={collapsed}
            aria-label={t("展开侧边栏")}
            title={t("展开侧边栏")}
          >
            <Icon name="panelLeft" size={15} />
          </button>
          {onToggleTheme ? (
            <button
              type="button"
              className="sidebar-foot-icon-btn"
              onClick={onToggleTheme}
              aria-label={theme === "dark" ? t("切换浅色模式") : t("切换深色模式")}
              title={theme === "dark" ? t("切换浅色模式") : t("切换深色模式")}
            >
              <Icon name={theme === "dark" ? "sun" : "moon"} size={14} />
            </button>
          ) : null}
          <span
            className={liveDotClass(tone)}
            title={`${toneTitle} · ${status}`}
            aria-label={`${toneTitle}：${status}`}
          />
        </div>
      ) : (
        <div className="sidebar-foot">
          <div className="conn-bar" title={`${toneTitle} · ${status}`}>
            <span className={liveDotClass(tone)} aria-hidden="true" />
            <div className="conn-copy">
              <div className="conn-line">
                <span className={`conn-title ${tone}`}>{toneTitle}</span>
                <span
                  className="version-tag"
                  title={t("{v0} · {v1}K 命令面板 · {v2}, 设置 · R 刷新 · Esc 关浮层 / 返回目录 / 清空筛选", {
                    v0: shortcutLegend(),
                    v1: modLabel,
                    v2: modLabel,
                  })}
                >
                  v{__APP_VERSION__}
                </span>
              </div>
              {showProgressBar ? (
                <div
                  className="conn-progress"
                  role="progressbar"
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={Math.round(progressPercent)}
                >
                  <span
                    className="conn-progress-fill"
                    style={{ width: `${progressPercent.toFixed(1)}%` }}
                  />
                </div>
              ) : (
                <div className="conn-sub">{status}</div>
              )}
            </div>
            {onToggleTheme ? (
              <button
                type="button"
                className="sidebar-foot-icon-btn"
                onClick={onToggleTheme}
                aria-label={theme === "dark" ? t("切换浅色模式") : t("切换深色模式")}
                title={theme === "dark" ? t("切换浅色模式") : t("切换深色模式")}
              >
                <Icon name={theme === "dark" ? "sun" : "moon"} size={14} />
              </button>
            ) : null}
          </div>
        </div>
      )}
    </aside>
  );
}
