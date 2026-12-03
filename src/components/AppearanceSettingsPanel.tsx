import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { AUTO_REFRESH_OPTIONS } from "../hooks/usage/constants";
import type { ThemeMode } from "../hooks/useTheme";
import { Icon } from "../icons";
import type { TrayConfig } from "../types";
import type { ThemeOption } from "./type";
import { Select } from "./ui/Select";

const THEME_OPTIONS: ThemeOption[] = [
  { value: "system", label: "跟随系统", icon: "monitor", note: "自动匹配系统外观" },
  { value: "light", label: "浅色", icon: "sun", note: "始终使用浅色界面" },
  { value: "dark", label: "深色", icon: "moon", note: "始终使用深色界面" },
];

export function AppearanceSettingsPanel({
  themeMode,
  autoRefresh,
  onThemeModeChange,
  onAutoRefreshChange,
}: {
  themeMode: ThemeMode;
  autoRefresh: string;
  onThemeModeChange: (mode: ThemeMode) => void;
  onAutoRefreshChange: (value: string) => void;
}) {
  const [showTrayTitle, setShowTrayTitle] = useState(true);
  const [savingTray, setSavingTray] = useState(false);
  const userToggledRef = useRef(false);

  useEffect(() => {
    let active = true;
    void invoke<TrayConfig>("get_tray_config")
      .then((cfg) => {
        if (active && !userToggledRef.current && cfg && typeof cfg.show_tray_title === "boolean") {
          setShowTrayTitle(cfg.show_tray_title);
        }
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  async function toggleTrayTitle() {
    userToggledRef.current = true;
    const next = !showTrayTitle;
    setShowTrayTitle(next);
    setSavingTray(true);
    try {
      const saved = await invoke<TrayConfig>("save_tray_config", {
        config: { show_tray_title: next },
      });
      if (saved && typeof saved.show_tray_title === "boolean") {
        setShowTrayTitle(saved.show_tray_title);
      }
    } catch {
      setShowTrayTitle(!next);
    } finally {
      setSavingTray(false);
    }
  }

  return (
    <section className="panel" id="settings-appearance">
      <div className="panel-head">
        <div>
          <h2>通用</h2>
          <p className="panel-note">外观、菜单栏文字、自动刷新与概览显示保存在本机，不写入用量缓存。</p>
        </div>
      </div>
      <div className="settings-rows">
        <div className="settings-block">
          <div className="settings-row-copy">
            <h3>主题</h3>
            <p>只改界面颜色，不影响统计口径。</p>
          </div>
          <div className="theme-choice" role="radiogroup" aria-label="外观主题">
            {THEME_OPTIONS.map((option) => {
              const active = themeMode === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  className={active ? "theme-choice-btn active" : "theme-choice-btn"}
                  onClick={() => onThemeModeChange(option.value)}
                >
                  <Icon name={option.icon} size={16} />
                  <strong>{option.label}</strong>
                  <small>{option.note}</small>
                </button>
              );
            })}
          </div>
        </div>
        <div className="settings-row">
          <div className="settings-row-copy">
            <h3>菜单栏文字</h3>
            <p>在托盘图标旁显示今日花费与最紧额度摘要（macOS 默认开启，关闭后仅保留图标与悬停提示）。</p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={showTrayTitle}
            aria-label="菜单栏文字"
            disabled={savingTray}
            className={["custom-quota-switch", showTrayTitle ? "is-on" : "is-off"].join(" ")}
            onClick={() => void toggleTrayTitle()}
          >
            {showTrayTitle ? "已开启" : "已关闭"}
          </button>
        </div>
        <div className="settings-row">
          <div className="settings-row-copy">
            <h3>自动刷新</h3>
            <p>按间隔重新摄取本机会话数据。Cursor 账号用量不在此列，可在 Cursor 页单独打开。</p>
          </div>
          <Select
            ariaLabel="自动刷新间隔"
            value={autoRefresh}
            options={AUTO_REFRESH_OPTIONS}
            onChange={onAutoRefreshChange}
          />
        </div>
      </div>
    </section>
  );
}
