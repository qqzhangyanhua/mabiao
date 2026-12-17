import { RESUME_TEMPLATES } from "../generated/displayIdentity";

const SAFE_UNQUOTED = /^[A-Za-z0-9._:/=+-]+$/;

/** 把会话 ID 或路径收成可直接粘贴到 Unix shell 的参数。 */
export function shellArg(value: string): string {
  return quoteUnix(value);
}

function quoteUnix(value: string): string {
  if (SAFE_UNQUOTED.test(value)) {
    return value;
  }
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

/** PowerShell `-LiteralPath`：单引号内把 ASCII 与 Unicode 单引号双写。 */
export function powershellLiteral(value: string): string {
  return `'${value.replace(/['\u2018\u2019\u201a\u201b]/g, (quote) => `${quote}${quote}`)}'`;
}

function powershellArg(value: string): string {
  if (SAFE_UNQUOTED.test(value)) {
    return value;
  }
  return powershellLiteral(value);
}

export type SessionResumeHint = {
  command: string | null;
  hint: string;
};

export type SessionResumeOptions = {
  cwd?: string | null;
  windows?: boolean;
  codexModelProvider?: string | null;
};

export const DEFAULT_RESUME_HINT = "在对应项目目录下执行，可直接粘贴到终端";
const MISSING_ID_HINT = "缺少会话 ID，无法生成恢复命令";
const UNSUPPORTED_HINT = "该来源暂无公开的 CLI 恢复命令，可复制会话 ID";
const UNSAFE_CHAR_HINT = "恢复参数包含不安全的控制字符";

function hasControlChars(value: string): boolean {
  return /[\0\r\n]/.test(value);
}

function isAbsoluteWorkspacePath(value: string): boolean {
  return value.startsWith("/") || value.startsWith("\\\\") || /^[A-Za-z]:[/\\]/.test(value);
}

function isResumeSlug(source: string): source is keyof typeof RESUME_TEMPLATES {
  return Object.hasOwn(RESUME_TEMPLATES, source);
}

export function prefersWindowsShell(windows = detectWindows()): boolean {
  return windows;
}

function detectWindows(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  return /Windows/i.test(navigator.userAgent);
}

export function prefixResumeCommand(
  command: string,
  cwd: string | null | undefined,
  windows = false,
): string {
  const folder = cwd?.trim() ?? "";
  if (!folder) {
    return command;
  }
  if (windows) {
    return `Set-Location -LiteralPath ${powershellLiteral(folder)}; ${command}`;
  }
  const quoted = quoteUnix(folder);
  return folder.startsWith("-") ? `cd -- ${quoted} && ${command}` : `cd ${quoted} && ${command}`;
}

export function sessionResumeHint(
  source: string,
  sessionId: string,
  options: SessionResumeOptions = {},
): SessionResumeHint {
  const id = sessionId.trim();
  if (!id) {
    return { command: null, hint: MISSING_ID_HINT };
  }
  const rawFolder = options.cwd?.trim() ?? "";
  // Antigravity 目录行的 project 字段仅存末段目录名；纯目录名不拼无效 cd，绝对路径正常前置 cd。
  const folder =
    source === "agy" && rawFolder && !hasControlChars(rawFolder) && !isAbsoluteWorkspacePath(rawFolder)
      ? ""
      : rawFolder;
  const codexProvider =
    source === "codex" ? (options.codexModelProvider?.trim() ?? "") : "";
  if (
    hasControlChars(id) ||
    (folder && hasControlChars(folder)) ||
    (codexProvider && hasControlChars(codexProvider))
  ) {
    return { command: null, hint: UNSAFE_CHAR_HINT };
  }
  const template = isResumeSlug(source) ? RESUME_TEMPLATES[source] : null;
  if (!template) {
    return { command: null, hint: UNSUPPORTED_HINT };
  }
  const windows = options.windows ?? detectWindows();
  const quoteArg = windows ? powershellArg : quoteUnix;
  const baseCommand = template.replace("{id}", quoteArg(id));
  const fullInner =
    codexProvider && baseCommand.startsWith("codex ")
      ? `codex -c ${quoteArg(`model_provider=${codexProvider}`)} ${baseCommand.slice("codex ".length)}`
      : baseCommand;
  const command = prefixResumeCommand(fullInner, folder, windows);
  return {
    command,
    hint: DEFAULT_RESUME_HINT,
  };
}
