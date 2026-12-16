import { invoke } from "@tauri-apps/api/core";
import { useState, type MouseEvent } from "react";
import { Icon } from "../icons";
import { humanStatus } from "../lib/format";
import { DEFAULT_RESUME_HINT, sessionResumeHint } from "../lib/sessionResume";
import type {
  CodexProviderResolutionDto,
  OpenTerminalResultDto,
  SessionResumeDto,
} from "../types";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

function codexProviderMessage(
  resolution: CodexProviderResolutionDto | null | undefined,
): { text: string; warn: boolean } | null {
  if (!resolution) {
    return null;
  }
  if (resolution.status === "overridden") {
    return {
      text: t("已自动附加 -c model_provider={v0}（当前默认供应商：{v1}）", {
        v0: resolution.rollout_provider,
        v1: resolution.current_provider,
      }),
      warn: false,
    };
  }
  if (resolution.status === "unavailable") {
    return {
      text: t(
        "该会话原供应商为 {v0}，当前默认为 {v1} 且原供应商未在 Codex 配置中启用，恢复可能触发供应商不匹配",
        {
          v0: resolution.rollout_provider,
          v1: resolution.current_provider,
        },
      ),
      warn: true,
    };
  }
  return null;
}

export function SessionResumeCommand({
  source,
  sessionId,
  cwd,
  resume,
}: {
  source: string;
  sessionId: string;
  cwd?: string | null;
  resume?: SessionResumeDto | null;
}) {
  const sessionKey = `${source}:${sessionId}:${cwd ?? ""}:${resume?.command ?? ""}`;
  const [seenKey, setSeenKey] = useState(sessionKey);
  const [copied, setCopied] = useState(false);
  const [opening, setOpening] = useState(false);
  const [openFeedback, setOpenFeedback] = useState<{ text: string; error?: boolean } | null>(null);
  const [latestLaunch, setLatestLaunch] = useState<OpenTerminalResultDto | null>(null);

  if (seenKey !== sessionKey) {
    setSeenKey(sessionKey);
    setCopied(false);
    setOpening(false);
    setOpenFeedback(null);
    setLatestLaunch(null);
  }

  const fallbackHint = sessionResumeHint(source, sessionId, { cwd });
  const command = latestLaunch?.command ?? (resume !== undefined && resume !== null ? resume.command : fallbackHint.command);
  const unavailableReason =
    resume !== undefined && resume !== null
      ? (resume.unavailable_reason ?? fallbackHint.hint)
      : fallbackHint.hint;
  const providerNotice = codexProviderMessage(latestLaunch?.codex_provider ?? resume?.codex_provider);

  async function copyCommand(event: MouseEvent<HTMLButtonElement>) {
    event.stopPropagation();
    if (!command) {
      return;
    }
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }

  async function openInTerminal(event: MouseEvent<HTMLButtonElement>) {
    event.stopPropagation();
    if (!command || opening) {
      return;
    }
    setOpening(true);
    setOpenFeedback(null);
    try {
      const result = await invoke<OpenTerminalResultDto>("open_session_in_terminal", {
        source,
        sessionId,
        cwd: cwd ?? null,
      });
      setLatestLaunch(result);
      if (result.manual_paste_required) {
        try {
          await navigator.clipboard.writeText(result.command);
        } catch {
          // 剪贴板不可用时仍保留命令框供手动复制。
        }
        setOpenFeedback({
          text: t("已打开 {v0}，恢复命令已复制到剪贴板，请直接粘贴执行", {
            v0: result.terminal_name,
          }),
        });
      } else {
        setOpenFeedback({
          text: t("已在 {v0} 中打开", { v0: result.terminal_name }),
        });
      }
    } catch (caught: unknown) {
      setOpenFeedback({ error: true, text: humanStatus(caught) });
    } finally {
      setOpening(false);
    }
  }

  return (
    <div className="session-resume">
      <div className="session-resume-label">
        <span>{t("恢复会话")}</span>
        {command && source !== "agy" ? (
          <em>{t("在对应项目目录下执行，可直接粘贴或一键在终端打开")}</em>
        ) : null}
      </div>
      {command ? (
        <>
          <div className="session-resume-cmd">
            <code title={command}>{command}</code>
            <div className="session-resume-actions">
              <Button
                variant="icon"
                className={copied ? "table-icon-btn is-copied" : "table-icon-btn"}
                onClick={copyCommand}
                title={copied ? t("已复制") : t("复制恢复命令")}
                aria-label={copied ? t("已复制恢复命令") : t("复制恢复命令")}
              >
                <Icon name={copied ? "check" : "copy"} size={12} />
              </Button>
              <Button
                size="sm"
                variant="accent"
                className="session-resume-open-btn"
                disabled={opening}
                onClick={openInTerminal}
              >
                <Icon name="terminal" size={12} />
                {opening ? t("正在打开…") : t("在终端中打开")}
              </Button>
            </div>
          </div>
          {providerNotice ? (
            <p
              className={
                providerNotice.warn ? "session-resume-note is-warn" : "session-resume-note"
              }
            >
              {providerNotice.text}
            </p>
          ) : null}
          {openFeedback ? (
            <p
              className={
                openFeedback.error
                  ? "session-resume-status is-error"
                  : "session-resume-status"
              }
              role={openFeedback.error ? "alert" : "status"}
            >
              {openFeedback.text}
            </p>
          ) : null}
        </>
      ) : (
        <p className="session-resume-empty muted">{t(unavailableReason || DEFAULT_RESUME_HINT)}</p>
      )}
    </div>
  );
}
