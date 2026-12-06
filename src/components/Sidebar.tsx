import { useEffect, useState } from "react";
import { primaryModifierLabel } from "../hooks/useKeyboardShortcuts";
import { Icon } from "../icons";
import { NAV_GROUPS, shortcutKeyForView, shortcutLegend, shortcutRangeLabel } from "../lib/nav";
import { navLabel, viewTitle } from "../lib/viewTitle";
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
  onNavigate,
}: {
  view: View;
  busy: boolean;
  catalogSyncing?: boolean;
  progressPercent?: number | null;
  connected: boolean;
  partial: boolean;
  status: string;
  onNavigate: (view: View) => void;
}) {
  const [collapsed, setCollapsed] = useState(loadCollapsed);
  const syncing = busy || catalogSyncing;
  const tone = connTone(connected, syncing, partial);
  const toneTitle = t(CONN_TITLE[tone]);
  const showProgressBar = syncing && progressPercent !== null;

  useEffect(() => {
    try {
      window.localStorage.setItem(SIDEBAR_COLLAPSED_KEY, collapsed ? "1" : "0");
    } catch {
      // localStorage 不可用时忽略，仅影响下次启动是否记住折叠状态
    }
  }, [collapsed]);

  return (
    <aside className={collapsed ? "sidebar collapsed" : "sidebar"}>
      <div className="brand">
        <img src={appIcon} alt="" width={34} height={34} className="brand-logo" />
        <div className={collapsed ? "sr-only" : undefined}>
          <div className="brand-name">{t("本机用量")}</div>
          <div className="brand-meta">
            {t("Token 统计")}<span className="badge">{t("本地")}</span>
          </div>
        </div>
      </div>
      <nav className="nav">
        {NAV_GROUPS.map((group) => (
          <div className="nav-group" key={t(group.label)}>
            <div className={collapsed ? "sr-only" : "nav-group-label"}>{t(group.label)}</div>
            {group.items.map((item) => {
              const label = navLabel(item.id);
              const digit = shortcutKeyForView(item.id);
              return (
                <button
                  key={item.id}
                  className={view === item.id ? "nav-btn active" : "nav-btn"}
                  onClick={() => onNavigate(item.id)}
                  title={collapsed ? (digit ? `${label} · ${digit}` : label) : undefined}
                  aria-keyshortcuts={digit ?? undefined}
                >
                  <Icon name={item.icon} size={16} />
                  <span className={collapsed ? "sr-only" : undefined}>{label}</span>
                </button>
              );
            })}
          </div>
        ))}
      </nav>
      <button
        type="button"
        className="sidebar-collapse-btn"
        onClick={() => setCollapsed((value) => !value)}
        aria-pressed={collapsed}
        aria-label={collapsed ? t("展开侧边栏") : t("收起侧边栏")}
        title={collapsed ? t("展开侧边栏") : t("收起侧边栏")}
      >
        <Icon name="chevron" size={14} className={collapsed ? "flip" : undefined} />
        <span className={collapsed ? "sr-only" : undefined}>{t("收起")}</span>
      </button>
      {!collapsed ? (
        <div className="sidebar-foot">
          <div className="conn-card">
            <span className={liveDotClass(tone)} aria-hidden="true" />
            <div className="conn-copy">
              <div className={`conn-title ${tone}`}>{toneTitle}</div>
              <div className="conn-sub">{status}</div>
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
              ) : null}
            </div>
          </div>
          <div
            className="version"
            title={t("{v0} · {v1}K 命令面板 · {v2}, 设置 · R 刷新 · Esc 关浮层 / 返回目录 / 清空筛选", { v0: shortcutLegend(), v1: primaryModifierLabel(), v2: primaryModifierLabel() })}
          >
            {t("版本")} {__APP_VERSION__} · {primaryModifierLabel()}{t("K 命令 /")} {shortcutRangeLabel()} {t("切页")}</div>
        </div>
      ) : (
        <div className="sidebar-foot collapsed-foot">
          <span
            className={liveDotClass(tone)}
            title={`${toneTitle} · ${status}`}
            aria-label={`${toneTitle}：${status}`}
          />
        </div>
      )}
    </aside>
  );
}
