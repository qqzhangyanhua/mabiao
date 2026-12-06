import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import { Icon } from "../icons";
import {
  type ClaudeRelocateCandidate,
  validateRelocateTargetPath,
} from "../lib/claudeRelocate";
import { consumeEscape } from "../lib/escapeShortcut";
import { humanStatus } from "../lib/format";
import { formatTrashBytes } from "../lib/sessionTrash";
import type { ClaudeRelocatePreviewDto, ClaudeRelocateResultDto } from "../types";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export function ClaudeRelocateDialog({
  candidates,
  onClose,
  onRelocated,
}: {
  candidates: ClaudeRelocateCandidate[];
  onClose: () => void;
  onRelocated: (result: ClaudeRelocateResultDto) => void;
}) {
  const titleId = "claude-relocate-dialog-title";
  const targetInputId = "claude-relocate-target-path";
  const sourceSelectId = "claude-relocate-source-select";
  const dialogRef = useRef<HTMLDivElement>(null);
  const busyRef = useRef(false);
  const onCloseRef = useRef(onClose);

  const [selectedIndex, setSelectedIndex] = useState(0);
  const [targetPath, setTargetPath] = useState("");
  const [preview, setPreview] = useState<ClaudeRelocatePreviewDto | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const activeCandidate = candidates[selectedIndex] ?? candidates[0] ?? null;
  const sourceProjectPath = activeCandidate?.projectPath ?? "";
  const sourceStorageDir = activeCandidate?.storageDir ?? null;
  const busy = previewing || confirming;

  useEffect(() => {
    busyRef.current = busy;
    onCloseRef.current = onClose;
  });

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef.current;
    const focusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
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

  function updateTargetPath(next: string) {
    setTargetPath(next);
    setPreview(null);
    setError(null);
  }

  function updateSelectedCandidate(nextIndex: number) {
    setSelectedIndex(nextIndex);
    setPreview(null);
    setError(null);
  }

  async function pickTargetDirectory() {
    if (busy) {
      return;
    }
    try {
      const chosen = await invoke<string | null>("pick_directory", {
        title: t("选择目标项目目录"),
      });
      if (chosen) {
        updateTargetPath(chosen);
      }
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    }
  }

  async function runPreview() {
    if (!activeCandidate || busy) {
      return;
    }
    const localError = validateRelocateTargetPath(sourceProjectPath, targetPath);
    if (localError) {
      setError(t(localError));
      setPreview(null);
      return;
    }
    setPreviewing(true);
    setError(null);
    setPreview(null);
    try {
      const data = await invoke<ClaudeRelocatePreviewDto>("preview_relocate_claude_project", {
        request: {
          source_project_path: sourceProjectPath,
          target_project_path: targetPath.trim(),
          source_storage_dir: sourceStorageDir,
        },
      });
      setPreview(data);
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    } finally {
      setPreviewing(false);
    }
  }

  async function runConfirm() {
    if (!preview || busy) {
      return;
    }
    setConfirming(true);
    setError(null);
    try {
      const result = await invoke<ClaudeRelocateResultDto>("relocate_claude_project", {
        request: {
          source_project_path: preview.source_project_path,
          target_project_path: preview.target_project_path,
          source_storage_dir: preview.source_storage_dir,
          confirm_token: preview.confirm_token,
        },
      });
      onRelocated(result);
    } catch (caught: unknown) {
      setError(humanStatus(caught));
      setConfirming(false);
    }
  }

  return (
    <div
      className="conversation-summary-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !busy) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="conversation-summary-dialog claude-relocate-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <header>
          <div>
            <h3 id={titleId}>{t("迁移 Claude Code 项目会话")}</h3>
          </div>
          <Button
            variant="icon"
            disabled={busy}
            onClick={onClose}
            aria-label={t("关闭迁移项目会话弹窗")}
          >
            <Icon name="close" size={15} />
          </Button>
        </header>

        <div className="claude-relocate-body">
          <div className="claude-relocate-field">
            <label htmlFor={sourceSelectId}>{t("源项目路径")}</label>
            {candidates.length > 1 ? (
              <select
                id={sourceSelectId}
                className="claude-relocate-input"
                disabled={busy}
                value={selectedIndex}
                onChange={(event) => updateSelectedCandidate(Number(event.target.value))}
              >
                {candidates.map((item, index) => (
                  <option key={`${item.projectPath}-${item.storageDir ?? ""}`} value={index}>
                    {item.projectPath} ({t("{v0} 场会话", { v0: item.sessionCount })})
                  </option>
                ))}
              </select>
            ) : (
              <code id={sourceSelectId} className="claude-relocate-readonly-path">
                {sourceProjectPath}
              </code>
            )}
          </div>

          <div className="claude-relocate-field">
            <label htmlFor={targetInputId}>{t("目标项目绝对路径")}</label>
            <div className="claude-relocate-target-row">
              <input
                id={targetInputId}
                type="text"
                className="claude-relocate-input"
                value={targetPath}
                disabled={busy}
                placeholder={t("例如 /Users/name/new-project")}
                onChange={(event) => updateTargetPath(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !busy) {
                    event.preventDefault();
                    void runPreview();
                  }
                }}
              />
              <Button size="sm" disabled={busy} onClick={() => void pickTargetDirectory()}>
                {t("选择目录")}
              </Button>
              <Button
                size="sm"
                variant="accent"
                disabled={busy || !targetPath.trim() || !activeCandidate}
                onClick={() => void runPreview()}
              >
                {t("预览迁移")}
              </Button>
            </div>
          </div>

          {previewing ? (
            <div className="conversation-push-previewing" role="status">
              <div className="conversation-push-previewing-line">
                <Spinner size={14} />
                <span>{t("正在执行只读安全校验并生成 SHA-256 确认 Token…")}</span>
              </div>
            </div>
          ) : null}

          {preview ? (
            <div className="claude-relocate-preview">
              <dl className="session-trash-preview-stats">
                <div>
                  <dt>{t("受影响会话")}</dt>
                  <dd>{preview.affected_sessions}</dd>
                </div>
                <div>
                  <dt>{t("文件数")}</dt>
                  <dd>{preview.file_count}</dd>
                </div>
                <div>
                  <dt>{t("总体积")}</dt>
                  <dd>{formatTrashBytes(preview.total_bytes)}</dd>
                </div>
                <div>
                  <dt>{t("改键用量行")}</dt>
                  <dd>
                    {preview.usage_record_count}
                    {preview.archived_usage_record_count > 0 ? (
                      <span className="claude-relocate-archived-note">
                        {t("（含 {v0} 条已归档）", { v0: preview.archived_usage_record_count })}
                      </span>
                    ) : null}
                  </dd>
                </div>
              </dl>

              <div className="claude-relocate-paths">
                <div>
                  <span className="muted">{t("源会话目录")}</span>
                  <code className="mono">{preview.source_storage_dir}</code>
                </div>
                <div>
                  <span className="muted">{t("目标会话目录")}</span>
                  <code className="mono">{preview.target_storage_dir}</code>
                </div>
                <div>
                  <span className="muted">{t("SHA-256 确认 Token")}</span>
                  <code className="mono claude-relocate-token">{preview.confirm_token}</code>
                </div>
              </div>

              <p className="conversation-push-notice" role="note">
                {t(
                  "确认后将先留存字节级原件备份（排除在用户备份包外），重写顶层 cwd 与 sessions-index.json 并原子切换目录，随后在同一 SQLite 事务内原地改键 5 张缓存表并重建 usage_rollup（零双计）。",
                )}
              </p>

              {preview.remote_server_configured && preview.remote_fingerprint_warning ? (
                <p className="claude-relocate-remote-warning" role="note">
                  <Icon name="alertTriangle" size={14} />
                  <span>{preview.remote_fingerprint_warning}</span>
                </p>
              ) : null}
            </div>
          ) : null}

          {confirming ? (
            <div className="conversation-push-previewing" role="status">
              <div className="conversation-push-previewing-line">
                <Spinner size={14} />
                <span>{t("正在备份原件、原子切换目录并同步改键 SQLite 缓存…")}</span>
              </div>
            </div>
          ) : null}

          {error ? (
            <p className="conversation-summary-error" role="alert">
              {error}
            </p>
          ) : null}
        </div>

        <footer>
          <div className="conversation-summary-actions">
            <Button disabled={busy} onClick={onClose}>
              {t("取消")}
            </Button>
            <Button
              variant="accent"
              disabled={busy || !preview}
              onClick={() => void runConfirm()}
            >
              {t("确认迁移")}
            </Button>
          </div>
        </footer>
      </div>
    </div>
  );
}
