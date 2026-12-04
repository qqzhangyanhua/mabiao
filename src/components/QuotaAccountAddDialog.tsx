import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../icons";
import { humanStatus } from "../lib/format";
import { officialQuotaProviderLabel } from "../lib/overviewLayout";
import {
  addTabOptionsForProvider,
  defaultAddTabForProvider,
  nextAddTabOnProviderChange,
  providerLocalImportHint,
  providerPastePlaceholder,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  type QuotaAccountPanelDto,
  type QuotaAddTab,
  type SavedQuotaAccountDto,
} from "../lib/quotaAccountMeta";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

type CopilotDeviceStart = {
  session_id: string;
  user_code: string;
  verification_url: string;
  interval_seconds: number;
};

type CopilotDevicePoll =
  | { status: "pending"; interval_seconds: number }
  | { status: "authorized"; saved: SavedQuotaAccountDto };

type DevicePrompt = {
  sessionId: string;
  userCode: string;
  verificationUrl: string;
  intervalSeconds: number;
};

type BrowserOauthKind = "codex" | "antigravity";

type BrowserOauthStart = {
  session_id: string;
  authorize_url: string;
  redirect_uri: string;
  listening: boolean;
  paste_hint?: string | null;
};

type BrowserOauthPoll =
  | { status: "pending" }
  | { status: "authorized"; saved: SavedQuotaAccountDto };

type BrowserOauthPrompt = {
  kind: BrowserOauthKind;
  sessionId: string;
  authorizeUrl: string;
  listening: boolean;
  pasteHint: string | null;
};

const CANCELLED = "已取消设备码授权，没有保存额度账号";
const CODEX_CANCELLED = "已取消浏览器授权，没有保存额度账号";
const ANTIGRAVITY_CANCELLED = "已取消 Google 浏览器授权，没有保存额度账号";

const BROWSER_OAUTH_COMMANDS: Record<
  BrowserOauthKind,
  {
    start: string;
    poll: string;
    submit: string;
    cancel: string;
    open: string;
    cancelledMessage: string;
    callbackPlaceholder: string;
  }
> = {
  codex: {
    start: "start_codex_pkce_login",
    poll: "poll_codex_pkce_login",
    submit: "submit_codex_pkce_callback",
    cancel: "cancel_codex_pkce_login",
    open: "open_codex_pkce_login",
    cancelledMessage: CODEX_CANCELLED,
    callbackPlaceholder: "http://localhost:1455/auth/callback?code=…&state=…",
  },
  antigravity: {
    start: "start_antigravity_oauth_login",
    poll: "poll_antigravity_oauth_login",
    submit: "submit_antigravity_oauth_callback",
    cancel: "cancel_antigravity_oauth_login",
    open: "open_antigravity_oauth_login",
    cancelledMessage: ANTIGRAVITY_CANCELLED,
    callbackPlaceholder: "http://127.0.0.1:51121/oauth-callback?code=…&state=…",
  },
};

function waitSeconds(seconds: number, stopped: () => boolean): Promise<void> {
  const total = Math.max(0, seconds) * 1000;
  if (stopped() || total === 0) return Promise.resolve();
  return new Promise((resolve) => {
    const started = Date.now();
    const timer = window.setInterval(() => {
      if (stopped() || Date.now() - started >= total) {
        window.clearInterval(timer);
        resolve();
      }
    }, 200);
  });
}

export function QuotaAccountAddDialog({
  initialProvider,
  onSaved,
  onClose,
}: {
  initialProvider: string;
  onSaved: (panel: QuotaAccountPanelDto) => Promise<void> | void;
  onClose: () => void;
}) {
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  const [provider, setProvider] = useState<string>(initialProvider);
  const [tab, setTab] = useState<QuotaAddTab>(() => defaultAddTabForProvider(initialProvider));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [aliasName, setAliasName] = useState("");
  const [pasteContent, setPasteContent] = useState("");
  const [profileName, setProfileName] = useState("");
  const [profileDir, setProfileDir] = useState("");
  const [device, setDevice] = useState<DevicePrompt | null>(null);
  const [browserAuth, setBrowserAuth] = useState<BrowserOauthPrompt | null>(null);
  const [callbackUrl, setCallbackUrl] = useState("");
  const [copiedCode, setCopiedCode] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);

  const mountedRef = useRef(true);
  const stopRef = useRef(false);
  const sessionRef = useRef<string | null>(null);
  const kindRef = useRef<"copilot" | BrowserOauthKind | null>(null);
  const pasteInFlight = useRef(false);
  const closeRef = useRef(onClose);
  const authActive = device !== null || browserAuth !== null;
  const occupied = busy || authActive;

  useEffect(() => {
    closeRef.current = onClose;
  });

  function cleanupPendingAuth() {
    const sessionId = sessionRef.current;
    const kind = kindRef.current;
    stopRef.current = true;
    sessionRef.current = null;
    kindRef.current = null;
    if (!sessionId) return;
    if (kind === "codex" || kind === "antigravity") {
      void invoke(BROWSER_OAUTH_COMMANDS[kind].cancel, { sessionId });
      return;
    }
    void invoke("cancel_copilot_device_login", { sessionId });
  }

  useEffect(() => {
    mountedRef.current = true;
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialogRef.current?.focus();
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        cleanupPendingAuth();
        closeRef.current();
      }
    }
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      mountedRef.current = false;
      document.removeEventListener("keydown", onKeyDown, true);
      cleanupPendingAuth();
      previousFocus?.focus();
    };
  }, []);

  function handleClose() {
    cleanupPendingAuth();
    onClose();
  }

  function selectProvider(next: string) {
    if (occupied || next === provider) return;
    setProvider(next);
    setTab((current) => nextAddTabOnProviderChange(current, next));
    setError(null);
  }

  async function finishSave(nextPanel: QuotaAccountPanelDto) {
    await onSaved(nextPanel);
    if (mountedRef.current) {
      closeRef.current();
    }
  }

  async function runAction(action: () => Promise<QuotaAccountPanelDto>) {
    setBusy(true);
    setError(null);
    try {
      const next = await action();
      await finishSave(next);
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    } finally {
      if (mountedRef.current) {
        setBusy(false);
      }
    }
  }

  function optionalName(): string | null {
    const trimmed = aliasName.trim();
    return trimmed.length > 0 ? trimmed : null;
  }

  function importCurrentLocal() {
    void runAction(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("import_local_quota_account", {
        provider,
        name: optionalName(),
      });
      return saved.panel;
    });
  }

  async function pickAndImportFile() {
    setBusy(true);
    setError(null);
    try {
      const picked = await invoke<string | null>("pick_quota_credential_file", {
        title: t("选择 {v0} 登录凭证文件", { v0: officialQuotaProviderLabel(provider) }),
      });
      if (!picked || !mountedRef.current) return;
      const saved = await invoke<SavedQuotaAccountDto>("import_quota_account_path", {
        provider,
        path: picked,
        name: optionalName(),
      });
      await finishSave(saved.panel);
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    } finally {
      if (mountedRef.current) {
        setBusy(false);
      }
    }
  }

  function importPastedContent() {
    void runAction(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("import_quota_account_json", {
        provider,
        content: pasteContent,
        name: optionalName(),
      });
      return saved.panel;
    });
  }

  async function browseProfileDir() {
    setBusy(true);
    setError(null);
    try {
      const picked = await invoke<string | null>("pick_directory", {
        title: t("选择 {v0} 配置目录", { v0: officialQuotaProviderLabel(provider) }),
      });
      if (picked && mountedRef.current) {
        setProfileDir(picked);
      }
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    } finally {
      if (mountedRef.current) {
        setBusy(false);
      }
    }
  }

  function submitProfileDir() {
    void runAction(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("save_profile_dir_account", {
        request: {
          id: null,
          provider,
          name: profileName,
          profile_dir: profileDir,
        },
      });
      return saved.panel;
    });
  }

  async function copyText(text: string, kind: "code" | "url") {
    try {
      await navigator.clipboard.writeText(text);
      if (!mountedRef.current) return;
      if (kind === "code") setCopiedCode(true);
      else setCopiedUrl(true);
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    }
  }

  async function openVerification(sessionId: string) {
    try {
      await invoke("open_copilot_device_verification", { sessionId });
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    }
  }

  async function cancelDevice() {
    stopRef.current = true;
    const sessionId = sessionRef.current;
    sessionRef.current = null;
    kindRef.current = null;
    setDevice(null);
    setCopiedCode(false);
    setError(CANCELLED);
    if (!sessionId) return;
    try {
      await invoke("cancel_copilot_device_login", { sessionId });
    } catch {
      // 会话已结束视为取消成功。
    }
  }

  async function openBrowserAuth(kind: BrowserOauthKind, sessionId: string) {
    try {
      await invoke(BROWSER_OAUTH_COMMANDS[kind].open, { sessionId });
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    }
  }

  async function cancelBrowserAuth() {
    stopRef.current = true;
    const sessionId = sessionRef.current;
    const kind = kindRef.current;
    const authKind: BrowserOauthKind =
      kind === "antigravity" || browserAuth?.kind === "antigravity" ? "antigravity" : "codex";
    sessionRef.current = null;
    kindRef.current = null;
    setBrowserAuth(null);
    setCallbackUrl("");
    setCopiedUrl(false);
    setError(BROWSER_OAUTH_COMMANDS[authKind].cancelledMessage);
    if (!sessionId) return;
    try {
      await invoke(BROWSER_OAUTH_COMMANDS[authKind].cancel, { sessionId });
    } catch {
      // 会话已结束视为取消成功。
    }
  }

  async function submitBrowserCallback() {
    const sessionId = sessionRef.current;
    const kind = kindRef.current;
    if (!sessionId || (kind !== "codex" && kind !== "antigravity") || pasteInFlight.current) {
      return;
    }
    pasteInFlight.current = true;
    setError(null);
    try {
      const saved = await invoke<SavedQuotaAccountDto>(BROWSER_OAUTH_COMMANDS[kind].submit, {
        sessionId,
        callbackUrl,
      });
      stopRef.current = true;
      sessionRef.current = null;
      kindRef.current = null;
      if (mountedRef.current) {
        setBrowserAuth(null);
        setCallbackUrl("");
      }
      await finishSave(saved.panel);
    } catch (cause) {
      if (mountedRef.current) {
        setError(humanStatus(cause));
      }
    } finally {
      pasteInFlight.current = false;
    }
  }

  async function beginBrowserLogin(kind: BrowserOauthKind) {
    const cmds = BROWSER_OAUTH_COMMANDS[kind];
    stopRef.current = false;
    setBusy(true);
    setError(null);
    setCallbackUrl("");
    setCopiedUrl(false);
    try {
      const started = await invoke<BrowserOauthStart>(cmds.start);
      if (stopRef.current || !mountedRef.current) {
        await invoke(cmds.cancel, { sessionId: started.session_id });
        return;
      }
      sessionRef.current = started.session_id;
      kindRef.current = kind;
      setBrowserAuth({
        kind,
        sessionId: started.session_id,
        authorizeUrl: started.authorize_url,
        listening: started.listening,
        pasteHint: started.paste_hint ?? null,
      });
      void openBrowserAuth(kind, started.session_id);
      if (!started.listening) return;
      while (!stopRef.current) {
        await waitSeconds(1, () => stopRef.current);
        if (stopRef.current) return;
        if (pasteInFlight.current) continue;
        let polled: BrowserOauthPoll;
        try {
          polled = await invoke<BrowserOauthPoll>(cmds.poll, {
            sessionId: started.session_id,
          });
        } catch (cause) {
          if (stopRef.current) return;
          if (pasteInFlight.current) continue;
          throw cause;
        }
        if (stopRef.current) return;
        if (pasteInFlight.current) continue;
        if (polled.status === "authorized") {
          sessionRef.current = null;
          kindRef.current = null;
          if (mountedRef.current) {
            setBrowserAuth(null);
            setCallbackUrl("");
          }
          await finishSave(polled.saved.panel);
          return;
        }
      }
    } catch (cause) {
      if (!stopRef.current && mountedRef.current) {
        sessionRef.current = null;
        kindRef.current = null;
        setBrowserAuth(null);
        const next = humanStatus(cause);
        setError((current) => (current && next.includes(t("已经结束")) ? current : next));
      }
    } finally {
      if (mountedRef.current) {
        setBusy(false);
      }
    }
  }

  async function beginDeviceLogin() {
    stopRef.current = false;
    setBusy(true);
    setError(null);
    setCopiedCode(false);
    try {
      const started = await invoke<CopilotDeviceStart>("start_copilot_device_login");
      if (stopRef.current || !mountedRef.current) {
        await invoke("cancel_copilot_device_login", { sessionId: started.session_id });
        return;
      }
      sessionRef.current = started.session_id;
      kindRef.current = "copilot";
      let interval = started.interval_seconds;
      setDevice({
        sessionId: started.session_id,
        userCode: started.user_code,
        verificationUrl: started.verification_url,
        intervalSeconds: interval,
      });
      void openVerification(started.session_id);
      while (!stopRef.current) {
        await waitSeconds(interval, () => stopRef.current);
        if (stopRef.current) return;
        let polled: CopilotDevicePoll;
        try {
          polled = await invoke<CopilotDevicePoll>("poll_copilot_device_login", {
            sessionId: started.session_id,
          });
        } catch (cause) {
          if (stopRef.current) return;
          throw cause;
        }
        if (stopRef.current) return;
        if (polled.status === "authorized") {
          sessionRef.current = null;
          kindRef.current = null;
          if (mountedRef.current) {
            setDevice(null);
            setCopiedCode(false);
          }
          await finishSave(polled.saved.panel);
          return;
        }
        interval = polled.interval_seconds;
        if (mountedRef.current) {
          setDevice((current) => (current ? { ...current, intervalSeconds: interval } : current));
        }
      }
    } catch (cause) {
      if (!stopRef.current && mountedRef.current) {
        sessionRef.current = null;
        kindRef.current = null;
        setDevice(null);
        setError(humanStatus(cause));
      }
    } finally {
      if (mountedRef.current) {
        setBusy(false);
      }
    }
  }

  const providerName = officialQuotaProviderLabel(provider);

  return (
    <div
      className="conversation-summary-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !occupied) {
          handleClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="conversation-summary-dialog quota-account-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <header>
          <div>
            <h3 id={titleId}>{t("添加")} {providerName} {t("额度账号")}</h3>
            <p className="muted quota-account-dialog-sub">
              {t("只读监控额度，不修改原客户端登录态；同一账号重复导入会自动更新。")}</p>
          </div>
          <Button variant="icon" onClick={handleClose} aria-label={t("关闭添加额度账号")}>
            <Icon name="close" size={15} />
          </Button>
        </header>

        <div className="quota-provider-pills" role="radiogroup" aria-label={t("选择提供方")}>
          {QUOTA_ACCOUNT_PROVIDER_ORDER.map((id) => {
            const active = id === provider;
            return (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={active}
                disabled={occupied}
                className={active ? "quota-provider-pill is-active" : "quota-provider-pill"}
                onClick={() => selectProvider(id)}
              >
                <SourceLabel source={id} fallback={officialQuotaProviderLabel(id)} size={14} />
              </button>
            );
          })}
        </div>

        <Segmented
          ariaLabel={t("添加方式")}
          value={tab}
          options={addTabOptionsForProvider(provider)}
          disabled={occupied}
          onChange={(next) => {
            setError(null);
            setTab(next);
          }}
        />

        {tab === "oauth" && (provider === "codex" || provider === "antigravity") ? (
          <div className="quota-add-section">
            {!browserAuth ? (
              <>
                <p className="panel-note">
                  {provider === "codex"
                    ? t("通过 OpenAI 官方浏览器授权登录新账号，自动保存独立会话并支持自动续期。添加第 2 个账号时，可在点击后复制授权链接到浏览器无痕窗口登录，避免串号。")
                    : t("使用本机已安装 Antigravity 的 OAuth 客户端发起 Google 浏览器登录，自动保存独立刷新令牌并支持自动续期（不改动桌面端 state.vscdb）。添加多个 Google 账号时可复制授权链接到无痕窗口登录。")}
                </p>
                <div className="row-actions">
                  <Button
                    variant="accent"
                    disabled={occupied}
                    onClick={() => void beginBrowserLogin(provider)}
                  >
                    {provider === "codex" ? t("打开浏览器授权登录") : t("打开 Google 浏览器授权")}
                  </Button>
                </div>
              </>
            ) : (
              <div className="device-login quota-oauth-progress">
                <p className="panel-note">
                  {browserAuth.listening
                    ? t("正在等待浏览器完成登录… 授权成功后会自动保存并关闭此窗口。")
                    : browserAuth.pasteHint}
                </p>
                <div className="quota-url-copy-row">
                  <input
                    value={browserAuth.authorizeUrl}
                    readOnly
                    aria-label={t("授权链接")}
                  />
                  <Button onClick={() => void copyText(browserAuth.authorizeUrl, "url")}>
                    {copiedUrl ? t("已复制链接") : t("复制链接（无痕窗口用）")}
                  </Button>
                </div>
                <div className="row-actions">
                  <Button
                    variant="accent"
                    onClick={() => void openBrowserAuth(browserAuth.kind, browserAuth.sessionId)}
                  >
                    {t("重新打开授权页面")}</Button>
                  <Button onClick={() => void cancelBrowserAuth()}>{t("取消")}</Button>
                </div>
                <details className="quota-callback-Collapse" open={!browserAuth.listening}>
                  <summary>{t("浏览器没有自动跳回？手动粘贴回调链接")}</summary>
                  <div className="quota-callback-body">
                    <input
                      value={callbackUrl}
                      aria-label={t("回调链接")}
                      placeholder={BROWSER_OAUTH_COMMANDS[browserAuth.kind].callbackPlaceholder}
                      onChange={(event) => setCallbackUrl(event.target.value)}
                    />
                    <Button
                      variant="accent"
                      disabled={callbackUrl.trim() === ""}
                      onClick={() => void submitBrowserCallback()}
                    >
                      {t("使用回调链接")}</Button>
                  </div>
                </details>
              </div>
            )}
          </div>
        ) : null}

        {tab === "oauth" && provider === "copilot" ? (
          <div className="quota-add-section">
            {!device ? (
              <>
                <p className="panel-note">
                  {t("使用 GitHub 设备码授权登录 Copilot 账号，不占用本地端口、不改动编辑器登录态。")}</p>
                <div className="row-actions">
                  <Button variant="accent" disabled={occupied} onClick={() => void beginDeviceLogin()}>
                    {t("获取设备验证码并登录")}</Button>
                </div>
              </>
            ) : (
              <div className="device-login quota-oauth-progress">
                <p className="panel-note">
                  {t("在 GitHub 验证页输入下方一次性验证码（每")} {device.intervalSeconds} {t("秒自动检查一次）：")}</p>
                <code className="device-code" aria-label={t("设备验证码")}>
                  {device.userCode}
                </code>
                <div className="row-actions">
                  <Button variant="accent" onClick={() => void copyText(device.userCode, "code")}>
                    {copiedCode ? t("已复制验证码") : t("复制验证码")}
                  </Button>
                  <Button onClick={() => void openVerification(device.sessionId)}>
                    {t("打开验证页面")}</Button>
                  <Button onClick={() => void cancelDevice()}>{t("取消")}</Button>
                </div>
              </div>
            )}
          </div>
        ) : null}

        {tab === "local" ? (
          <div className="quota-add-section">
            <p className="panel-note">{providerLocalImportHint(provider)}</p>
            <label className="field">
              <span className="field-label">{t("备注名称（可选）")}</span>
              <input
                value={aliasName}
                disabled={occupied}
                aria-label={t("备注名称")}
                placeholder={t("留空则自动使用邮箱或账号标识，例如：主力号 / 工作号")}
                onChange={(event) => setAliasName(event.target.value)}
              />
            </label>
            <div className="row-actions">
              <Button variant="accent" disabled={occupied} onClick={importCurrentLocal}>
                {t("导入当前本机登录")}</Button>
              <Button disabled={occupied} onClick={() => void pickAndImportFile()}>
                {t("选择凭证文件导入…")}</Button>
            </div>
          </div>
        ) : null}

        {tab === "paste" ? (
          <div className="quota-add-section">
            <p className="panel-note">
              {t("直接粘贴已有的凭证 JSON 或单行令牌即可添加账号，无需在终端反复切号。")}</p>
            <label className="field">
              <span className="field-label">{t("备注名称（可选）")}</span>
              <input
                value={aliasName}
                disabled={occupied}
                aria-label={t("备注名称")}
                placeholder={t("留空则自动使用邮箱或账号标识")}
                onChange={(event) => setAliasName(event.target.value)}
              />
            </label>
            <label className="field">
              <span className="field-label">{t("凭证内容")}</span>
              <textarea
                rows={5}
                className="quota-paste-textarea"
                value={pasteContent}
                disabled={occupied}
                aria-label={t("凭证内容")}
                placeholder={providerPastePlaceholder(provider)}
                spellCheck={false}
                onChange={(event) => setPasteContent(event.target.value)}
              />
            </label>
            <div className="row-actions">
              <Button
                variant="accent"
                disabled={occupied || pasteContent.trim() === ""}
                onClick={importPastedContent}
              >
                {t("导入凭证")}</Button>
            </div>
          </div>
        ) : null}

        {tab === "profile" ? (
          <div className="quota-add-section">
            <p className="panel-note">
              {t("适合已通过环境变量（如")} <code>CODEX_HOME</code>{t("）按独立目录维护多账号的场景；只登记目录路径，不复制密钥。")}</p>
            <label className="field">
              <span className="field-label">{t("名称")}</span>
              <input
                value={profileName}
                disabled={occupied}
                aria-label={t("隔离目录名称")}
                placeholder={t("例如：工作号 / 个人号")}
                onChange={(event) => setProfileName(event.target.value)}
              />
            </label>
            <label className="field">
              <span className="field-label">{t("配置目录")}</span>
              <div className="quota-dir-picker-row">
                <input
                  value={profileDir}
                  disabled={occupied}
                  aria-label={t("配置目录")}
                  placeholder={t("绝对路径，或点击右侧选择目录")}
                  onChange={(event) => setProfileDir(event.target.value)}
                />
                <Button disabled={occupied} onClick={() => void browseProfileDir()}>
                  {t("选择目录…")}</Button>
              </div>
            </label>
            <div className="row-actions">
              <Button
                variant="accent"
                disabled={occupied}
                onClick={submitProfileDir}
              >
                {t("添加隔离目录")}</Button>
            </div>
          </div>
        ) : null}

        {error ? <p className="panel-note tone-danger">{t(error)}</p> : null}
      </div>
    </div>
  );
}
