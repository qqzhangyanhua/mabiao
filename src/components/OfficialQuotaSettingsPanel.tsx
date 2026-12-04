import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import {
  DEFAULT_OFFICIAL_QUOTA_CONFIG,
  formatAlertThresholdsInput,
  parseAlertThresholdsInput,
  persistOfficialQuotaConfig,
  saveOfficialQuotaDisplayMode,
} from "../lib/officialQuotaConfig";
import { quotaDisplayMode, type QuotaDisplayMode } from "../lib/quotaPace";
import {
  officialQuotaSettingsRefreshNote,
  officialQuotaUndetectedNote,
} from "../lib/officialQuotaDisplay";
import type { OfficialQuotaConfig, OfficialQuotaDto, OfficialQuotaHookDto } from "../types";
import { QuotaDisplayModeSwitch } from "./QuotaDisplayMode";
import { QuotaAccountPanel } from "./QuotaAccountPanel";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function OfficialQuotaSettingsPanel({
  quota,
  onQuota,
  onError,
}: {
  quota: OfficialQuotaDto | null;
  onQuota: (value: OfficialQuotaDto) => void;
  onError: (error: unknown) => void;
}) {
  const [hook, setHook] = useState<OfficialQuotaHookDto | null>(null);
  const [config, setConfig] = useState<OfficialQuotaConfig>(DEFAULT_OFFICIAL_QUOTA_CONFIG);
  const [thresholdInput, setThresholdInput] = useState("80, 100");
  const [busy, setBusy] = useState<"idle" | "refresh" | "hook" | "alerts" | "save" | "mode">("idle");
  const [drawerOpen, setDrawerOpen] = useState(false);
  const alertsEnabled = quota?.alerts_enabled ?? config.alerts_enabled;
  const displayMode = quotaDisplayMode(quota?.display_mode ?? config.display_mode);
  const undetectedNote = quota ? officialQuotaUndetectedNote(quota.undetected) : null;

  useEffect(() => {
    void invoke<OfficialQuotaHookDto>("get_official_quota_hook").then(setHook).catch(onError);
    void invoke<OfficialQuotaConfig>("get_official_quota_config")
      .then((next) => {
        setConfig(next);
        setThresholdInput(formatAlertThresholdsInput(next.alert_thresholds));
      })
      .catch(onError);
  }, [onError]);

  async function refresh() {
    setBusy("refresh");
    try {
      onQuota(await invoke<OfficialQuotaDto>("refresh_official_quota"));
    } catch (error) {
      onError(error);
    } finally {
      setBusy("idle");
    }
  }

  async function applyHook() {
    if (!hook) return;
    setBusy("hook");
    try {
      setHook(await invoke<OfficialQuotaHookDto>("apply_official_quota_hook", {
        settingsPath: hook.settings_path,
        expectedMtime: hook.modified_at,
      }));
    } catch (error) {
      onError(error);
    } finally {
      setBusy("idle");
    }
  }

  async function setDisplayMode(mode: QuotaDisplayMode) {
    setBusy("mode");
    try {
      const next = await saveOfficialQuotaDisplayMode(mode);
      setConfig((current) => ({ ...current, display_mode: next.display_mode ?? mode }));
      onQuota(next);
    } catch (error) {
      onError(error);
    } finally {
      setBusy("idle");
    }
  }

  async function toggleAlerts() {
    setBusy("alerts");
    try {
      // 原子化局部更新 alerts_enabled，不冲掉隐藏账号列表或自定义档位。
      const next = await persistOfficialQuotaConfig({ alerts_enabled: !alertsEnabled });
      setConfig(next);
      onQuota(await invoke<OfficialQuotaDto>("get_official_quota"));
    } catch (error) {
      onError(error);
    } finally {
      setBusy("idle");
    }
  }

  async function saveAlertSettings() {
    setBusy("save");
    try {
      const next = await persistOfficialQuotaConfig({
        alert_thresholds: parseAlertThresholdsInput(thresholdInput),
        reset_reminder_hours: config.reset_reminder_hours,
        reset_reminder_max_used_percent: config.reset_reminder_max_used_percent,
      });
      setConfig(next);
      setThresholdInput(formatAlertThresholdsInput(next.alert_thresholds));
    } catch (error) {
      onError(error);
    } finally {
      setBusy("idle");
    }
  }

  return (
    <section className="panel" id="settings-official-quota">
      <div className="panel-head">
        <div>
          <h2>{t("官方额度与多账号")}</h2>
          <p className="panel-note">
            {t("按账号卡片管理并查看各平台订阅限额，客户端文件保持只读。")}{quota ? ` ${officialQuotaSettingsRefreshNote(quota.stale_after_minutes)}` : ""}
          </p>
        </div>
      </div>

      <QuotaAccountPanel
        quota={quota}
        onQuota={onQuota}
        onRefreshAll={() => void refresh()}
        refreshingAll={busy === "refresh"}
        alertsEnabled={alertsEnabled}
        settingsDrawerOpen={drawerOpen}
        onToggleSettingsDrawer={() => setDrawerOpen((open) => !open)}
      />

      {undetectedNote ? <p className="panel-note">{undetectedNote}</p> : null}

      {drawerOpen ? (
        <div className="quota-settings-drawer">
          <div className="quota-settings-drawer-head">
            <strong>{t("额度告警与 Claude StatusLine Hook")}</strong>
            <QuotaDisplayModeSwitch
              mode={displayMode}
              disabled={busy !== "idle"}
              onChange={(mode) => void setDisplayMode(mode)}
            />
            <Button variant="accent" size="sm" disabled={busy !== "idle"} onClick={() => void toggleAlerts()}>
              {alertsEnabled ? t("关闭额度告警") : t("开启额度告警")}
            </Button>
          </div>
          <div className="official-quota-alert-fields">
            <label className="official-quota-alert-field">
              <span>{t("告警档位（%）")}</span>
              <input
                value={thresholdInput}
                onChange={(event) => setThresholdInput(event.target.value)}
                placeholder="80, 100"
              />
              <em>{t("默认 80、100。逗号分隔，1–100。旧配置缺字段时仍用这两档。")}</em>
            </label>
            <label className="official-quota-alert-field">
              <span>{t("重置前提醒（小时）")}</span>
              <input
                type="number"
                min={0}
                max={168}
                value={config.reset_reminder_hours}
                onChange={(event) =>
                  setConfig((current) => ({
                    ...current,
                    reset_reminder_hours: Number.parseInt(event.target.value, 10) || 0,
                  }))
                }
              />
              <em>{t("距重置不足此时长、且已用低于下方比例时提醒一次。0 表示关闭。5 小时窗不提醒。")}</em>
            </label>
            <label className="official-quota-alert-field">
              <span>{t("「还剩很多」上限（已用 %）")}</span>
              <input
                type="number"
                min={0}
                max={100}
                value={config.reset_reminder_max_used_percent}
                onChange={(event) =>
                  setConfig((current) => ({
                    ...current,
                    reset_reminder_max_used_percent: Number.parseInt(event.target.value, 10) || 0,
                  }))
                }
              />
              <em>{t("已用低于此值才提醒。默认 50。每个重置周期只弹一次。")}</em>
            </label>
            <Button disabled={busy !== "idle"} onClick={() => void saveAlertSettings()}>
              {busy === "save" ? t("保存中…") : t("保存告警设置")}
            </Button>
          </div>
          {hook ? (
            <div className="official-quota-hook">
              <p className="panel-note">
                {t("Claude 设置：")}<code>{hook.settings_path}</code>
                {hook.already_configured ? t(" · 已写入本应用 hook") : null}
                {hook.conflict ? t(" · 已有自定义 statusLine，未覆盖") : null}
              </p>
              {hook.conflict ? (
                <p className="panel-note">
                  {t("当前 command：")}<code>{hook.conflict_command}</code>
                  {t("。请自行把下面的命令接到现有 hook 里。")}</p>
              ) : null}
              <pre className="official-quota-snippet">{hook.snippet}</pre>
              <Button
                variant="accent"
                disabled={busy !== "idle" || hook.conflict || hook.already_configured}
                onClick={() => void applyHook()}
              >
                {hook.already_configured
                  ? t("已配置")
                  : hook.conflict
                    ? t("已有 hook，未写入")
                    : t("预览确认后写入")}
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
