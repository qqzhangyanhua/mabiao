import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { t } from "../i18n";
import { Button } from "./ui/Button";

type ShellPrefs = {
  autostart: boolean;
  check_updates: boolean;
};

type UpdateCheck = {
  current: string;
  latest: string;
  update_available: boolean;
};

type UpdateNotice = {
  result: UpdateCheck | null;
  error: string | null;
};

function messageOf(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function preferenceError(caught: unknown): string {
  const message = messageOf(caught);
  const autostart = "autostart: ";
  const updates = "check_updates: ";
  if (message.startsWith(updates)) {
    return t("检查更新设置失败：{v0}", { v0: message.slice(updates.length) });
  }
  if (message.startsWith(autostart)) {
    return t("开机自启设置失败：{v0}", { v0: message.slice(autostart.length) });
  }
  return t("开机自启设置失败：{v0}", { v0: message });
}

function statusOf(notice: UpdateNotice): string | null {
  if (notice.error) {
    return t("检查更新失败：{v0}", { v0: notice.error });
  }
  if (notice.result?.update_available) {
    return t("发现新版本 {v0}", { v0: notice.result.latest });
  }
  return null;
}

export function ShellSettings() {
  const [prefs, setPrefs] = useState<ShellPrefs | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    let alive = true;
    void invoke<ShellPrefs>("get_shell_prefs")
      .then((view) => {
        if (alive) {
          setPrefs(view);
        }
      })
      .catch((caught: unknown) => {
        if (alive) {
          setError(t("开机自启设置失败：{v0}", { v0: messageOf(caught) }));
        }
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    void listen<UpdateNotice>("shell-update", (event) => {
      if (!alive) return;
      const status = statusOf(event.payload);
      if (status) setStatus(status);
    })
      .then((stop) => {
        if (alive) unlisten = stop;
        else stop();
      })
      .catch(() => {});
    void invoke<UpdateNotice | null>("last_update_check")
      .then((notice) => {
        if (!alive || !notice) return;
        const status = statusOf(notice);
        if (status) setStatus(status);
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  async function save(next: ShellPrefs) {
    try {
      const saved = await invoke<ShellPrefs>("set_shell_prefs", { prefs: next });
      setPrefs(saved);
      setError(null);
    } catch (caught: unknown) {
      setError(preferenceError(caught));
    }
  }

  async function checkNow() {
    setChecking(true);
    setStatus(null);
    try {
      const view = await invoke<UpdateCheck>("check_for_update");
      setStatus(
        view.update_available ? t("发现新版本 {v0}", { v0: view.latest }) : t("已是最新版本"),
      );
    } catch (caught: unknown) {
      setStatus(t("检查更新失败：{v0}", { v0: messageOf(caught) }));
    } finally {
      setChecking(false);
    }
  }

  return (
    <>
      <div className="settings-row">
        <div className="settings-row-copy">
          <h3>{t("开机自启")}</h3>
          <p>{t("登录后自动打开码表。再次启动会唤醒已经打开的窗口。")}</p>
          {error ? <p role="alert">{error}</p> : null}
        </div>
        <button
          type="button"
          className={["custom-quota-switch", prefs?.autostart ? "is-on" : "is-off"].join(" ")}
          role="switch"
          aria-checked={prefs?.autostart === true}
          aria-label={t("开机自启")}
          disabled={prefs == null}
          onClick={() => {
            if (prefs) {
              void save({ ...prefs, autostart: !prefs.autostart });
            }
          }}
        >
          {prefs?.autostart ? t("已打开") : t("已关闭")}
        </button>
      </div>
      <div className="settings-row">
        <div className="settings-row-copy">
          <h3>{t("检查更新")}</h3>
          <p>{t("打开后，启动时查看有没有新版本。也可以现在查一次。")}</p>
          {status ? <p>{status}</p> : null}
        </div>
        <button
          type="button"
          className={["custom-quota-switch", prefs?.check_updates ? "is-on" : "is-off"].join(" ")}
          role="switch"
          aria-checked={prefs?.check_updates === true}
          aria-label={t("检查更新")}
          disabled={prefs == null}
          onClick={() => {
            if (prefs) {
              void save({ ...prefs, check_updates: !prefs.check_updates });
            }
          }}
        >
          {prefs?.check_updates ? t("已打开") : t("已关闭")}
        </button>
        <Button disabled={checking} onClick={() => void checkNow()}>
          {checking ? t("正在检查…") : t("立即检查")}
        </Button>
      </div>
    </>
  );
}
