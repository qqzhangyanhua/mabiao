import {
  acctProviderSlug,
  OFFICIAL_QUOTA_PROVIDER_IDS,
  officialQuotaProviderLabel,
  type OfficialQuotaProviderId,
} from "./overviewLayout";
import type { SegmentedOption } from "../components/ui/Segmented";
import type { OfficialQuotaDto } from "../types";
import { t } from "../i18n/index";

export type QuotaAccountSource = "local_snapshot" | "profile_dir" | "oauth";

export type QuotaAccountDto = {
  id: string;
  provider: string;
  name: string;
  hint: string;
  source: QuotaAccountSource;
  profile_dir?: string | null;
  enabled: boolean;
  last_switched_at?: string | null;
};

export type QuotaAccountPanelDto = {
  accounts: QuotaAccountDto[];
};

export type SavedQuotaAccountDto = {
  saved_id: string;
  enabled: boolean;
  panel: QuotaAccountPanelDto;
};

export type SwitchQuotaAccountDto = {
  switched_id: string;
  provider: string;
  account_name: string;
  target_path: string;
  previous_account_id?: string | null;
  auto_saved_previous: boolean;
  backed_up_original: boolean;
  note: string;
  panel: QuotaAccountPanelDto;
  quota: OfficialQuotaDto;
};

export type QuotaAddTab = "oauth" | "local" | "paste" | "profile";

/** 常用多账号提供方排在前面，集合与 `OFFICIAL_QUOTA_PROVIDER_IDS` 完全一致。 */
export const QUOTA_ACCOUNT_PROVIDER_ORDER: readonly OfficialQuotaProviderId[] = [
  "codex",
  "claude",
  "copilot",
  "cursor",
  "grok",
  "antigravity",
  "droid",
  "opencode",
  "devin",
];

export function supportsOauthAdd(provider: string): boolean {
  return provider === "codex" || provider === "copilot" || provider === "antigravity";
}

/** 支持一键原地切换当前登录态的提供方（纯 JSON CLI 凭证或 macOS AGY 钥匙串）。 */
export function supportsInPlaceSwitch(provider: string): boolean {
  return (
    provider === "codex" ||
    provider === "claude" ||
    provider === "grok" ||
    provider === "opencode" ||
    provider === "cursor" ||
    provider === "antigravity"
  );
}

/** 支持基于隔离目录（`--user-data-dir`）直接多开桌面端 IDE 实例的提供方。 */
export function supportsIsolatedIdeLaunch(provider: string): boolean {
  return provider === "cursor" || provider === "antigravity" || provider === "devin";
}

export function switchActionLabel(provider: string): string {
  if (provider === "cursor") return t("切换 CLI");
  if (provider === "antigravity") return t("切换 AGY");
  return t("设为当前");
}

export function switchActionTooltip(provider: string, providerLabel?: string): string {
  if (provider === "cursor") {
    return t("切换 cursor-agent CLI 登录态（不改动 Cursor 桌面端 state.vscdb）");
  }
  if (provider === "antigravity") {
    return t("切换 AGY / Antigravity 系统凭据与本地回退文件（不改动桌面端 state.vscdb）");
  }
  return t("切换 {v0} 当前本机登录态（自动备份原凭证）", {
    v0: providerLabel ?? officialQuotaProviderLabel(provider),
  });
}

function shellQuote(value: string): string {
  if (/^[A-Za-z0-9/._:-]+$/.test(value)) {
    return value;
  }
  return `'${value.replace(/'/g, `'"'"'`)}'`;
}

function detectMacPlatform(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  return /mac/i.test(navigator.platform || navigator.userAgent || "");
}

/** 生成隔离目录对应的可复制启动命令（IDE 走 `--user-data-dir`，CLI 走环境变量）。 */
export function isolatedLaunchCommand(
  provider: string,
  profileDir: string,
  isMac = detectMacPlatform(),
): string | null {
  const dir = profileDir.trim();
  if (!dir) return null;
  const quoted = shellQuote(dir);
  switch (provider) {
    case "cursor":
      return isMac
        ? `open -n -a Cursor --args --user-data-dir ${quoted}`
        : `cursor --user-data-dir ${quoted}`;
    case "antigravity":
      return isMac
        ? `open -n -a Antigravity --args --user-data-dir ${quoted}`
        : `antigravity --user-data-dir ${quoted}`;
    case "devin":
      return isMac
        ? `open -n -a Windsurf --args --user-data-dir ${quoted}`
        : `windsurf --user-data-dir ${quoted}`;
    case "codex":
      return `CODEX_HOME=${quoted} codex`;
    case "claude":
      return `CLAUDE_CONFIG_DIR=${quoted} claude`;
    case "grok":
      return `GROK_HOME=${quoted} grok`;
    case "opencode":
      return `OPENCODE_DATA_DIR=${quoted} opencode`;
    default:
      return null;
  }
}

export function defaultAddTabForProvider(provider: string): QuotaAddTab {
  return supportsOauthAdd(provider) ? "oauth" : "local";
}

export function nextAddTabOnProviderChange(currentTab: QuotaAddTab, nextProvider: string): QuotaAddTab {
  if (currentTab === "oauth" && !supportsOauthAdd(nextProvider)) {
    return "local";
  }
  if (currentTab === "local" && supportsOauthAdd(nextProvider)) {
    return "oauth";
  }
  return currentTab;
}

export function addTabOptionsForProvider(provider: string): SegmentedOption<QuotaAddTab>[] {
  const oauthLabel = provider === "copilot" ? t("设备码登录") : t("浏览器登录");
  const base: SegmentedOption<QuotaAddTab>[] = [
    { value: "local", label: t("本机 / 文件") },
    { value: "paste", label: t("粘贴凭证") },
    { value: "profile", label: t("隔离目录") },
  ];
  return supportsOauthAdd(provider)
    ? [{ value: "oauth", label: oauthLabel }, ...base]
    : base;
}

export function accountSourceLabel(source: string, provider: string): string {
  if (source === "oauth" && provider === "codex") return t("浏览器授权");
  if (source === "oauth" && provider === "antigravity") return t("Google 授权");
  if (source === "oauth") return t("设备码授权");
  if (source === "profile_dir") return t("隔离目录");
  if (source === "local_snapshot") return t("导入凭证");
  return t("额度账号");
}

export function builtinQuotaProviderOf(row: {
  provider: string;
  base_provider?: string | null;
}): OfficialQuotaProviderId | null {
  const candidate = row.base_provider ?? acctProviderSlug(row.provider) ?? row.provider;
  return (OFFICIAL_QUOTA_PROVIDER_IDS as readonly string[]).includes(candidate)
    ? (candidate as OfficialQuotaProviderId)
    : null;
}

export function providerLocalImportHint(provider: string): string {
  switch (provider) {
    case "codex":
      return t("读取当前 ~/.codex/auth.json，或直接选择已备份的 auth.json 文件（不改动原文件）。");
    case "claude":
      return t("读取当前 ~/.claude/.credentials.json，或选择备份的 .credentials.json 文件。");
    case "copilot":
      return t("读取编辑器 Copilot 或 gh CLI 当前登录，也可选择 apps.json / hosts.yml。");
    case "grok":
      return t("读取当前 ~/.grok/auth.json，或选择其他账号的 auth.json 文件。");
    case "droid":
      return t("读取本机 Droid 登录态，或选择已导出的 auth.json 文件。");
    case "antigravity":
      return t("读取当前 Antigravity 登录态，或选择对应目录中的 state.vscdb。");
    case "cursor":
      return t("读取当前 Cursor 客户端登录态，或选择对应 globalStorage 下的 state.vscdb。");
    case "opencode":
      return t("读取当前 OpenCode 登录态，或选择 auth.json 文件。");
    case "devin":
      return t("读取当前 Devin / Windsurf 客户端登录态，或选择对应 state.vscdb。");
    default:
      return t("读取当前 {v0} 本机登录，或选择对应凭证文件。", { v0: officialQuotaProviderLabel(provider) });
  }
}

export function providerPastePlaceholder(provider: string): string {
  switch (provider) {
    case "codex":
      return t("粘贴 auth.json 全文、{\"access_token\":\"...\",\"refresh_token\":\"...\"}，或批量数组 [{...}, {...}]");
    case "claude":
      return t("粘贴 .credentials.json 全文、{\"accessToken\":\"...\",\"refreshToken\":\"...\"} 或单行 OAuth 令牌");
    case "copilot":
      return t("粘贴 apps.json、hosts.yml 内容，或 gho_... / ghu_... 单行令牌");
    case "grok":
      return t("粘贴 ~/.grok/auth.json 全文");
    case "antigravity":
      return t("粘贴 {\"access_token\":\"...\",\"refresh_token\":\"...\",\"email\":\"...\"}");
    case "droid":
      return t("粘贴 ~/.factory/auth.json 全文，例如 {\"access_token\":\"...\",\"refresh_token\":\"...\"}");
    case "cursor":
      return t("粘贴 {\"sessionToken\":\"user_xxx%3A%3A...\"} 或单行会话令牌");
    default:
      return t("粘贴凭证 JSON 或单行访问令牌");
  }
}
