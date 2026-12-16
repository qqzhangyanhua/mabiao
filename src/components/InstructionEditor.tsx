import { invoke } from "@tauri-apps/api/core";
import { useCallback, useMemo, useState } from "react";
import { Icon } from "../icons";
import { formatBytes, humanStatus } from "../lib/format";
import { countLines, fileBudget, utf8ByteLength } from "../lib/instructionSummary";
import type { GlobalInstructionFile, WriteUserFileRequest, WriteUserFileResult } from "../types";
import { InstructionBackups } from "./InstructionBackups";
import { Button } from "./ui/Button";
import { useToast } from "./ui/Toast";
import { t } from "../i18n/index";

export function InstructionEditor({
  source,
  file,
  draft,
  otherLoadedBytes = 0,
  onDraft,
  onDiscard,
  onSaved,
}: {
  source: string;
  file: GlobalInstructionFile;
  draft: string;
  otherLoadedBytes?: number;
  onDraft: (value: string) => void;
  onDiscard: () => void;
  onSaved: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const toast = useToast();
  const dirty = draft !== file.content;
  const lineCount = useMemo(() => countLines(draft), [draft]);
  const byteCount = useMemo(() => utf8ByteLength(draft), [draft]);
  const budget = useMemo(
    () => fileBudget(source, draft, otherLoadedBytes, file.load_status === "loaded"),
    [source, draft, otherLoadedBytes, file.load_status],
  );

  const save = useCallback(async () => {
    if (busy || !dirty) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const request: WriteUserFileRequest = {
        abs_path: file.abs_path,
        content: draft,
        expected_mtime: file.modified_at,
      };
      await invoke<WriteUserFileResult>("write_global_instruction", { request });
      toast.push({
        tone: "success",
        message: t("已保存 {v0}", { v0: file.display_path }),
      });
      onSaved();
    } catch (err: unknown) {
      setError(humanStatus(err));
    } finally {
      setBusy(false);
    }
  }, [busy, dirty, draft, file.abs_path, file.display_path, file.modified_at, onSaved, toast]);

  async function copyContent() {
    try {
      await navigator.clipboard.writeText(draft);
      toast.push({ tone: "success", message: t("已复制正文") });
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  }

  function handleKeyDown(event: React.KeyboardEvent<HTMLTextAreaElement>) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      void save();
    }
  }

  const budgetPercent = budget ? Math.min(100, Math.round((budget.used / budget.limit) * 100)) : 0;

  return (
    <div className="instruction-editor">
      <div className="instruction-editor-meta">
        <span className="instruction-editor-stats">
          <span>{t("{v0} 行", { v0: lineCount })}</span>
          <span>·</span>
          <span>{formatBytes(byteCount)}</span>
          {dirty ? <em className="instruction-dirty-pill">{t("未保存")}</em> : null}
        </span>
        {budget ? (
          <div className={`instruction-budget status-${budget.status}`}>
            <span className="instruction-budget-label">
              {budget.unit === "lines"
                ? t("当前 {v0} / {v1} 行（建议 ≤ {v1} 行）", {
                    v0: budget.used,
                    v1: budget.limit,
                  })
                : budget.scope === "source"
                  ? t("本来源合计 {v0} / {v1}", {
                      v0: formatBytes(budget.used),
                      v1: formatBytes(budget.limit),
                    })
                  : t("本文件 {v0} / {v1}", {
                      v0: formatBytes(budget.used),
                      v1: formatBytes(budget.limit),
                    })}
            </span>
            <span className="instruction-budget-bar" aria-hidden="true">
              <span style={{ width: `${budgetPercent}%` }} />
            </span>
          </div>
        ) : null}
      </div>
      <textarea
        className="instruction-textarea"
        value={draft}
        spellCheck={false}
        onChange={(event) => onDraft(event.target.value)}
        onKeyDown={handleKeyDown}
        aria-label={t("编辑 {v0}", { v0: file.display_path })}
      />
      <div className="instruction-editor-actions">
        <Button type="button" variant="accent" disabled={busy || !dirty} onClick={() => void save()}>
          {t("保存")}
        </Button>
        {dirty ? (
          <Button type="button" variant="ghost" disabled={busy} onClick={onDiscard}>
            <Icon name="undo" size={13} />
            <span>{t("放弃修改")}</span>
          </Button>
        ) : null}
        {draft.length > 0 ? (
          <Button type="button" variant="ghost" size="sm" onClick={() => void copyContent()}>
            <Icon name="copy" size={13} />
            <span>{t("复制正文")}</span>
          </Button>
        ) : null}
        <span className="instruction-shortcut-hint">{t("快捷键 Cmd/Ctrl + S 保存")}</span>
        {error ? <p className="instruction-error">{error}</p> : null}
      </div>
      <InstructionBackups
        key={`${file.abs_path}:${file.modified_at ?? ""}`}
        file={file}
        onRolledBack={onSaved}
      />
    </div>
  );
}
