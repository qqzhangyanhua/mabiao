import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { humanStatus } from "../lib/format";
import { SETTINGS_TERMINAL_ANCHOR } from "../lib/settingsTabs";
import type { TerminalOptionDto, TerminalPrefsView } from "../types";
import { Button } from "./ui/Button";
import { Select, type SelectOption } from "./ui/Select";
import { t } from "../i18n/index";

const AUTO_VALUE = "auto";

function effectiveSummary(view: TerminalPrefsView): { text: string; warn: boolean } | null {
  if (view.preferred_terminal) {
    const selected = view.terminals.find((item) => item.id === view.preferred_terminal);
    if (selected && !selected.available) {
      return {
        text: t("当前首选终端未在本机检测到，点击「在终端中打开」前请切换为已安装项。"),
        warn: true,
      };
    }
    return null;
  }
  const effective = view.terminals.find((item) => item.id === view.effective_terminal);
  if (effective) {
    return {
      text: t("当前自动选择：{v0}", { v0: effective.label }),
      warn: false,
    };
  }
  return {
    text: t("当前未检测到可用终端，请先安装终端模拟器后重试。"),
    warn: true,
  };
}

function terminalOptions(terminals: TerminalOptionDto[]): SelectOption[] {
  return [
    { value: AUTO_VALUE, label: t("自动选择（优先已安装）") },
    ...terminals.map((item) => ({
      value: item.id,
      label: item.available ? item.label : t("{v0}（未安装）", { v0: item.label }),
    })),
  ];
}

export function TerminalSettingsPanel() {
  const [view, setView] = useState<TerminalPrefsView | null>(null);
  const [detecting, setDetecting] = useState(true);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);

  const fetchPrefs = useCallback((isLive?: () => boolean) => {
    return invoke<TerminalPrefsView>("get_terminal_prefs")
      .then((next) => {
        if (isLive && !isLive()) {
          return;
        }
        setView(next);
        setStatus((prev) => (prev?.error ? null : prev));
      })
      .catch((caught: unknown) => {
        if (isLive && !isLive()) {
          return;
        }
        setStatus({ error: true, text: humanStatus(caught) });
      })
      .finally(() => {
        if (!isLive || isLive()) {
          setDetecting(false);
        }
      });
  }, []);

  useEffect(() => {
    let live = true;
    void fetchPrefs(() => live);
    return () => {
      live = false;
    };
  }, [fetchPrefs]);

  function redetect() {
    setDetecting(true);
    void fetchPrefs();
  }

  async function selectTerminal(nextValue: string) {
    const preferredTerminal = nextValue === AUTO_VALUE ? null : nextValue;
    setSaving(true);
    setStatus(null);
    try {
      const saved = await invoke<TerminalPrefsView>("save_terminal_prefs", {
        preferredTerminal,
      });
      setView(saved);
      setStatus({ text: t("终端偏好已保存") });
    } catch (caught: unknown) {
      setStatus({ error: true, text: humanStatus(caught) });
    } finally {
      setSaving(false);
    }
  }

  const summary = view ? effectiveSummary(view) : null;
  const selectValue = view?.preferred_terminal ?? AUTO_VALUE;
  const options = view ? terminalOptions(view.terminals) : [];

  return (
    <section className="panel" id={SETTINGS_TERMINAL_ANCHOR}>
      <div className="panel-head">
        <div>
          <h2>{t("会话终端")}</h2>
          <p className="panel-note">
            {t("选择在对话详情点击「在终端中打开」时使用的终端模拟器。自动探测本机可用项，设置保存在本机。")}
          </p>
        </div>
        <div className="row-actions">
          <Button disabled={detecting || saving} onClick={redetect}>
            {detecting ? t("正在探测…") : t("重新探测")}
          </Button>
        </div>
      </div>

      {status ? (
        <p
          className={status.error ? "panel-note snapshot-error" : "panel-note preset-message"}
          role={status.error ? "alert" : "status"}
        >
          {status.text}
        </p>
      ) : null}

      {view ? (
        <div className="settings-rows">
          <div className="settings-row">
            <div className="settings-row-copy">
              <h3>{t("首选终端")}</h3>
              {summary ? (
                <p className={summary.warn ? "snapshot-error" : undefined}>{summary.text}</p>
              ) : null}
              {view.platform === "windows" ? (
                <p>{t("Windows 会自动识别 WSL 会话并通过 wsl.exe 透传发行版与工作目录。")}</p>
              ) : null}
            </div>
            <Select
              ariaLabel={t("首选终端")}
              value={selectValue}
              options={options}
              translate={false}
              disabled={detecting || saving}
              onChange={(nextValue) => void selectTerminal(nextValue)}
            />
          </div>

          <div className="terminal-detect-grid">
            {view.terminals.map((item) => (
              <div className="terminal-detect-item" key={item.id}>
                <div className="terminal-detect-copy">
                  <strong>{item.label}</strong>
                  {item.manual_paste_required ? (
                    <small>{t("打开目录并复制命令")}</small>
                  ) : null}
                </div>
                {item.available ? (
                  <span className="health-state ok">{t("已安装")}</span>
                ) : (
                  <span className="health-state">{t("未安装")}</span>
                )}
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </section>
  );
}
