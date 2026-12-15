import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import { Icon } from "../icons";
import { conversationSourceLabel } from "../lib/conversationDisplay";
import { consumeEscape } from "../lib/escapeShortcut";
import { formatTokens, humanStatus } from "../lib/format";
import { formatTrashBytes } from "../lib/sessionTrash";
import type {
  MoveSessionsToTrashResult,
  SessionTrashPreviewDto,
  SessionTrashTargetRef,
} from "../types";
import { SourceLabel } from "./SourceIcon";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export function SessionTrashPreviewDialog({
  targets,
  onClose,
  onMoved,
}: {
  targets: SessionTrashTargetRef[];
  onClose: () => void;
  onMoved: (result: MoveSessionsToTrashResult) => void;
}) {
  const titleId = "session-trash-preview-dialog-title";
  const dialogRef = useRef<HTMLDivElement>(null);
  const busyRef = useRef(false);
  const onCloseRef = useRef(onClose);
  const targetsKey = JSON.stringify(targets);
  const [previewState, setPreviewState] = useState<{
    key: string;
    data: SessionTrashPreviewDto | null;
    error: string | null;
  } | null>(null);
  const [moving, setMoving] = useState(false);
  const [moveError, setMoveError] = useState<string | null>(null);

  const currentPreview = previewState?.key === targetsKey ? previewState : null;
  const preview = currentPreview?.data ?? null;
  const loading = currentPreview === null;
  const error = moveError ?? currentPreview?.error ?? null;

  useEffect(() => {
    busyRef.current = moving;
    onCloseRef.current = onClose;
  });

  useEffect(() => {
    let cancelled = false;
    void invoke<SessionTrashPreviewDto>("preview_move_sessions_to_trash", { targets })
      .then((data) => {
        if (!cancelled) {
          setPreviewState({ key: targetsKey, data, error: null });
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setPreviewState({ key: targetsKey, data: null, error: humanStatus(caught) });
        }
      });
    return () => {
      cancelled = true;
    };
    // targets 与 targetsKey 同源，仅目标列表变动时重新预览。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [targetsKey]);

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef.current;
    const focusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );
    focusable().find((control) => !control.classList.contains("icon-btn"))?.focus();

    function onKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event)) {
        if (!busyRef.current) {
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

  async function confirmMove() {
    if (!preview || preview.eligible.length === 0) {
      return;
    }
    setMoving(true);
    setMoveError(null);
    try {
      const confirmedTargets: SessionTrashTargetRef[] = preview.eligible.map((item) => ({
        source: item.source,
        session_id: item.session_id,
      }));
      const result = await invoke<MoveSessionsToTrashResult>("move_sessions_to_trash", {
        targets: confirmedTargets,
      });
      onMoved(result);
    } catch (caught: unknown) {
      setMoveError(humanStatus(caught));
      setMoving(false);
    }
  }

  const eligibleCount = preview?.eligible.length ?? 0;

  return (
    <div
      className="conversation-summary-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !moving) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="conversation-summary-dialog session-trash-preview-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <header>
          <div>
            <h3 id={titleId}>{t("预览移入回收站")}</h3>
          </div>
          <Button
            variant="icon"
            disabled={moving}
            onClick={onClose}
            aria-label={t("关闭移入回收站预览")}
          >
            <Icon name="close" size={15} />
          </Button>
        </header>

        {loading ? (
          <div className="conversation-push-previewing" role="status">
            <div className="conversation-push-previewing-line">
              <Spinner size={14} />
              <span>{t("正在重新校验目标文件与活跃写入状态…")}</span>
            </div>
          </div>
        ) : null}

        {preview ? (
          <div className="session-trash-preview-body">
            <dl className="session-trash-preview-stats">
              <div>
                <dt>{t("将移入会话")}</dt>
                <dd>{eligibleCount}</dd>
              </div>
              <div>
                <dt>{t("文件/目录数")}</dt>
                <dd>{preview.total_files}</dd>
              </div>
              <div>
                <dt>{t("占用空间")}</dt>
                <dd>{formatTrashBytes(preview.total_bytes)}</dd>
              </div>
              <div>
                <dt>{t("历史 Token")}</dt>
                <dd>{formatTokens(preview.total_tokens)}</dd>
              </div>
            </dl>

            {preview.by_source.length > 0 ? (
              <div className="session-trash-source-breakdown">
                <h4>{t("按来源分布")}</h4>
                <div className="session-trash-source-chips">
                  {preview.by_source.map((item) => (
                    <span key={item.source} className="session-trash-source-chip">
                      <SourceLabel
                        source={item.source}
                        fallback={conversationSourceLabel(item.source)}
                      />
                      <strong>{t("{v0} 场", { v0: item.count })}</strong>
                      <span className="muted">{formatTrashBytes(item.total_bytes)}</span>
                    </span>
                  ))}
                </div>
              </div>
            ) : null}

            <p className="conversation-push-notice" role="note">
              {t(
                "历史消耗记录将按归档语义完整保留，不影响统计总账；移入回收站完全可逆，随时可一键恢复。",
              )}
            </p>

            {eligibleCount === 0 ? (
              <p className="conversation-summary-hint">
                {t("没有可移入回收站的会话，请调整选择后重试。")}
              </p>
            ) : (
              <div className="session-trash-preview-list">
                <h4>{t("将移入以下会话（{v0}）", { v0: eligibleCount })}</h4>
                <ul>
                  {preview.eligible.map((item) => (
                    <li key={`${item.source}-${item.session_id}`}>
                      <span className="session-trash-item-title" title={item.title}>
                        {item.title || item.session_id}
                      </span>
                      <span className="muted">
                        {conversationSourceLabel(item.source)} · {formatTokens(item.total_tokens)} ·{" "}
                        {formatTrashBytes(item.total_bytes)}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            )}

            {preview.skipped.length > 0 ? (
              <div className="conversation-push-issues">
                <h4>{t("已自动跳过，不会移动（{v0}）", { v0: preview.skipped.length })}</h4>
                <ul>
                  {preview.skipped.map((item) => (
                    <li key={`${item.source}-${item.session_id}`}>
                      <span className="conversation-push-issue-title" title={item.title}>
                        {item.title || item.session_id}
                      </span>
                      <span className="muted">{item.reason_text}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        ) : null}

        {moving ? (
          <div className="conversation-push-previewing" role="status">
            <div className="conversation-push-previewing-line">
              <Spinner size={14} />
              <span>{t("正在移入回收站…")}</span>
            </div>
          </div>
        ) : null}

        {error ? (
          <p className="conversation-summary-error" role="alert">
            {error}
          </p>
        ) : null}

        <footer>
          <div className="conversation-summary-actions">
            <Button disabled={moving} onClick={onClose}>
              {t("取消")}
            </Button>
            <Button
              variant="accent"
              disabled={loading || moving || eligibleCount === 0}
              onClick={() => void confirmMove()}
            >
              {t("确认移入回收站（{v0} 场）", { v0: eligibleCount })}
            </Button>
          </div>
        </footer>
      </div>
    </div>
  );
}
