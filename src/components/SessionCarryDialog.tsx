import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import { Icon } from "../icons";
import { consumeEscape } from "../lib/escapeShortcut";
import { humanStatus } from "../lib/format";
import type {
  SessionCarryPreviewDto,
  SessionCarryResultDto,
  SessionCarryTargetOptionDto,
} from "../types";
import {
  SessionCarryPreviewCard,
  SessionCarryResultCard,
  SessionCarryTargetList,
} from "./SessionCarryPanels";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export interface SessionCarryDialogProps {
  source: string;
  sessionId: string;
  onClose: () => void;
}

export function SessionCarryDialog({
  source,
  sessionId,
  onClose,
}: SessionCarryDialogProps) {
  const titleId = "session-carry-dialog-title";
  const dialogRef = useRef<HTMLDivElement>(null);
  const executingRef = useRef(false);
  const onCloseRef = useRef(onClose);
  const previewSeqRef = useRef(0);

  const [targets, setTargets] = useState<SessionCarryTargetOptionDto[]>([]);
  const [loadingTargets, setLoadingTargets] = useState(true);
  const [selectedTarget, setSelectedTarget] = useState<string | null>(null);
  const [preview, setPreview] = useState<SessionCarryPreviewDto | null>(null);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [result, setResult] = useState<SessionCarryResultDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [previewRefreshTick, setPreviewRefreshTick] = useState(0);

  useEffect(() => {
    executingRef.current = executing;
    onCloseRef.current = onClose;
  });

  useEffect(() => {
    let active = true;
    void invoke<SessionCarryTargetOptionDto[]>("list_session_carry_targets", { source })
      .then((list) => {
        if (!active) {
          return;
        }
        const firstAvailable = list.find((item) => item.available)?.target ?? null;
        setTargets(list);
        setSelectedTarget(firstAvailable);
        setLoadingPreview(firstAvailable !== null);
      })
      .catch((caught: unknown) => {
        if (active) {
          setError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (active) {
          setLoadingTargets(false);
        }
      });
    return () => {
      active = false;
    };
  }, [source, sessionId]);

  useEffect(() => {
    if (!selectedTarget || result) {
      return;
    }
    const reqSeq = ++previewSeqRef.current;
    void invoke<SessionCarryPreviewDto>("preview_session_carry", {
      source,
      sessionId,
      target: selectedTarget,
    })
      .then((next) => {
        if (previewSeqRef.current === reqSeq) {
          setPreview(next);
          setError(null);
        }
      })
      .catch((caught: unknown) => {
        if (previewSeqRef.current === reqSeq) {
          setPreview(null);
          setError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (previewSeqRef.current === reqSeq) {
          setLoadingPreview(false);
        }
      });
  }, [source, sessionId, selectedTarget, result, previewRefreshTick]);

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef.current;
    const focusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), select, input:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );
    const initial =
      focusable().find((control) => !control.classList.contains("icon-btn")) ?? focusable()[0];
    initial?.focus();

    function onKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event)) {
        if (!executingRef.current) {
          onCloseRef.current();
        }
        return;
      }
      if (event.key !== "Tab") {
        return;
      }
      const controls = focusable();
      if (controls.length === 0) {
        event.preventDefault();
        dialog?.focus();
        return;
      }
      const first = controls[0];
      const last = controls[controls.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      previousFocus?.focus();
    };
  }, []);

  function selectTarget(target: string) {
    if (executing || target === selectedTarget) {
      return;
    }
    setResult(null);
    setPreview(null);
    setError(null);
    setLoadingPreview(true);
    setSelectedTarget(target);
  }

  function confirmCarry() {
    if (!preview || executingRef.current) {
      return;
    }
    executingRef.current = true;
    setExecuting(true);
    setError(null);
    void invoke<SessionCarryResultDto>("execute_session_carry", {
      source,
      sessionId,
      target: preview.target,
      expectedSourceFingerprint: preview.source_fingerprint,
    })
      .then((outcome) => {
        setResult(outcome);
      })
      .catch((caught: unknown) => {
        setError(humanStatus(caught));
      })
      .finally(() => {
        executingRef.current = false;
        setExecuting(false);
      });
  }

  function resetToPicker() {
    if (executing) {
      return;
    }
    setResult(null);
    setPreview(null);
    setError(null);
    setLoadingPreview(selectedTarget !== null);
    setPreviewRefreshTick((tick) => tick + 1);
  }

  function retryPreview() {
    if (executing || !selectedTarget) {
      return;
    }
    setPreview(null);
    setError(null);
    setLoadingPreview(true);
    setPreviewRefreshTick((tick) => tick + 1);
  }

  const confirmLabel = executing
    ? t("正在流转…")
    : preview?.already_carried_session_id
      ? t("复用已流转会话")
      : preview?.target_mode === "opencode_cli"
        ? t("确认通过 OpenCode CLI 导入")
        : t("确认流转");

  return (
    <div
      className="conversation-summary-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !executing) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="conversation-summary-dialog session-carry-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <header>
          <div>
            <h3 id={titleId}>{t("跨工具会话流转")}</h3>
            <p className="session-carry-subtitle">
              {t("把当前对话主干带到另一个 AI 工具继续工作；源会话全程只读零改动。")}
            </p>
          </div>
          <Button
            variant="icon"
            disabled={executing}
            onClick={onClose}
            aria-label={t("关闭")}
          >
            <Icon name="close" size={15} />
          </Button>
        </header>

        {result ? (
          <SessionCarryResultCard result={result} />
        ) : (
          <>
            <div className="session-carry-section">
              <span className="session-carry-section-label">{t("选择目标工具")}</span>
              {loadingTargets ? (
                <div className="session-carry-loading">
                  <Spinner size={13} />
                  <span>{t("正在检测可用目标工具…")}</span>
                </div>
              ) : targets.length === 0 ? (
                <p className="session-carry-note">{t("当前来源暂无可用的流转目标")}</p>
              ) : (
                <SessionCarryTargetList
                  targets={targets}
                  selectedTarget={selectedTarget}
                  disabled={executing}
                  onSelect={selectTarget}
                />
              )}
            </div>

            {loadingPreview ? (
              <div className="session-carry-loading">
                <Spinner size={13} />
                <span>{t("正在分析会话并生成流转预览…")}</span>
              </div>
            ) : null}

            {preview ? <SessionCarryPreviewCard preview={preview} /> : null}
          </>
        )}

        {error ? (
          <p className="session-carry-error" role="alert">
            {error}
          </p>
        ) : null}

        <footer className="session-carry-footer">
          {result ? (
            <>
              <Button variant="ghost" onClick={resetToPicker}>
                {t("流转到其他工具")}
              </Button>
              <Button variant="accent" onClick={onClose}>
                {t("完成")}
              </Button>
            </>
          ) : (
            <>
              <Button variant="ghost" disabled={executing} onClick={onClose}>
                {t("取消")}
              </Button>
              {selectedTarget && error && !loadingPreview && !preview ? (
                <Button variant="ghost" disabled={executing} onClick={retryPreview}>
                  {t("重新预览")}
                </Button>
              ) : null}
              <Button
                variant="accent"
                disabled={executing || loadingTargets || loadingPreview || !preview}
                onClick={confirmCarry}
              >
                {executing ? <Spinner size={12} /> : null}
                {confirmLabel}
              </Button>
            </>
          )}
        </footer>
      </div>
    </div>
  );
}
