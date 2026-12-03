import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { AUTO_REFRESH_OPTIONS } from "../hooks/usage/constants";
import type { ThemeMode } from "../hooks/useTheme";
import { Icon } from "../icons";
import type { ThemeOption } from "./type";
import { Select } from "./ui/Select";
import { ShellSettings } from "./ShellSettings";
import { t, useI18n, type LocalePreference } from "../i18n";

type TrayLabelPrefsView = {
  menu_bar_text: boolean | null;
  effective: boolean;
};

const THEME_OPTIONS: ThemeOption[] = [
  { value: "system", label: "跟随系统", icon: "monitor", note: "自动匹配系统外观" },
  { value: "light", label: "浅色", icon: "sun", note: "始终使用浅色界面" },
  { value: "dark", label: "深色", icon: "moon", note: "始终使用深色界面" },
];

const LANGUAGE_OPTIONS: { value: LocalePreference; label: string; note: string }[] = [
  { value: "system", label: "跟随系统", note: "按系统语言在简体中文和 English 之间选择" },
  { value: "zh-CN", label: "简体中文", note: "保持简体中文" },
  { value: "en", label: "English", note: "Keep English" },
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
  const { preference, setPreference } = useI18n();
  const [menuBarText, setMenuBarText] = useState<boolean | null>(null);
  useEffect(() => {
    void invoke<TrayLabelPrefsView>("get_tray_label_prefs")
      .then((view) => setMenuBarText(view.effective))
      .catch(() => undefined);
  }, []);

  async function saveMenuBarText(next: boolean) {
    try {
      const view = await invoke<TrayLabelPrefsView>("save_tray_label_prefs", {
        prefs: { menu_bar_text: next },
      });
      setMenuBarText(view.effective);
    } catch (error) {
      console.error(error);
    }
  }

  return (
    <section className="panel" id="settings-appearance">
      <div className="panel-head">
        <div>
          <h2>{t("通用")}</h2>
          <p className="panel-note">{t("外观、自动刷新与概览显示保存在本机，不写入用量缓存。")}</p>
        </div>
      </div>
      <div className="settings-rows">
        <div className="settings-block">
          <div className="settings-row-copy">
            <h3>{t("主题")}</h3>
            <p>{t("只改界面颜色，不影响统计口径。")}</p>
          </div>
          <div className="theme-choice" role="radiogroup" aria-label={t("外观主题")}>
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
                  <strong>{t(option.label)}</strong>
                  <small>{t(option.note)}</small>
                </button>
              );
            })}
          </div>
        </div>
        <div className="settings-block">
          <div className="settings-row-copy">
            <h3>{t("语言")}</h3>
            <p>{t("界面文案、日期和数字缩写会立刻切换，并在重启后保持。")}</p>
          </div>
          <div className="theme-choice" role="radiogroup" aria-label={t("界面语言")}>
            {LANGUAGE_OPTIONS.map((option) => {
              const active = preference === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  className={active ? "theme-choice-btn active" : "theme-choice-btn"}
                  onClick={() => setPreference(option.value)}
                >
                  <strong>{t(option.label)}</strong>
                  <small>{t(option.note)}</small>
                </button>
              );
            })}
          </div>
        </div>
        <div className="settings-row">
          <div className="settings-row-copy">
            <h3>{t("自动刷新")}</h3>
            <p>{t("按间隔重新摄取本机会话数据。Cursor 账号用量不在此列，可在 Cursor 页单独打开。")}</p>
          </div>
          <Select
            ariaLabel={t("自动刷新间隔")}
            value={autoRefresh}
            options={AUTO_REFRESH_OPTIONS}
            onChange={onAutoRefreshChange}
          />
        </div>
        <div className="settings-row">
          <div className="settings-row-copy">
            <h3>{t("菜单栏文字")}</h3>
            <p>{t("在菜单栏写出今日花费和最紧的一条额度。macOS 默认打开，其它系统默认关闭。")}</p>
          </div>
          <button
            type="button"
            className={["custom-quota-switch", menuBarText ? "is-on" : "is-off"].join(" ")}
            role="switch"
            aria-checked={menuBarText === true}
            aria-label={t("菜单栏文字")}
            disabled={menuBarText == null}
            onClick={() => void saveMenuBarText(menuBarText !== true)}
          >
            {menuBarText ? t("已打开") : t("已关闭")}
          </button>
        </div>
        <ShellSettings />
      </div>
    </section>
  );
}
