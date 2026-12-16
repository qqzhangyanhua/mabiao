import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { instructionLineDiff, type InstructionDiffKind } from "../lib/instructionDiff";
import { formatBytes, formatClock, humanStatus } from "../lib/format";
import type {
  GlobalInstructionFile,
  InstructionBackupEntry,
  RollbackInstructionRequest,
  WriteUserFileResult,
} from "../types";
import { Button } from "./ui/Button";
import { Select } from "./ui/Select";
import { useToast } from "./ui/Toast";
import { t } from "../i18n/index";

export function InstructionBackups({
  file,
  onRolledBack,
}: {
  file: GlobalInstructionFile;
  onRolledBack: () => void;
}) {
  const [entries, setEntries] = useState<InstructionBackupEntry[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [backupText, setBackupText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const toast = useToast();

  useEffect(() => {
    let cancelled = false;
    invoke<InstructionBackupEntry[]>("list_global_instruction_backups", {
      absPath: file.abs_path,
    })
      .then((next) => {
        if (!cancelled) {
          setEntries(next);
          setSelected(null);
          setBackupText(null);
          setError(null);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(humanStatus(err));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [file.abs_path, file.modified_at]);

  async function choose(id: string) {
    setSelected(id);
    setBackupText(null);
    setError(null);
    setBusy(true);
    try {
      const text = await invoke<string>("read_global_instruction_backup", {
        absPath: file.abs_path,
        backupId: id,
      });
      setBackupText(text);
    } catch (err: unknown) {
      setError(humanStatus(err));
    } finally {
      setBusy(false);
    }
  }

  async function rollback() {
    if (!selected) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const request: RollbackInstructionRequest = {
        abs_path: file.abs_path,
        backup_id: selected,
        expected_mtime: file.modified_at,
      };
      await invoke<WriteUserFileResult>("rollback_global_instruction", { request });
      setSelected(null);
      setBackupText(null);
      toast.push({
        tone: "success",
        message: t("已回滚 {v0}", { v0: file.display_path }),
      });
      onRolledBack();
    } catch (err: unknown) {
      setError(humanStatus(err));
    } finally {
      setBusy(false);
    }
  }

  const selectedEntry = entries.find((entry) => entry.id === selected);

  return (
    <div className="instruction-backups">
      <div className="instruction-backups-bar">
        <div className="instruction-backups-heading">
          <strong>{t("历史备份（{v0}）", { v0: entries.length })}</strong>
          <span className="instruction-note">
            {t("最近 5 份写前备份。回滚仍会校验修改时间，并再备份当前正文。")}
          </span>
        </div>
        {entries.length === 0 ? (
          <span className="muted">{t("还没有备份。")}</span>
        ) : (
          <div className="instruction-backups-controls">
            <Select
              value={selected ?? ""}
              options={entries.map((entry) => ({
                value: entry.id,
                label: `${formatClock(entry.created_at)} · ${formatBytes(entry.byte_size)}`,
              }))}
              ariaLabel={t("选择备份")}
              displayLabel={
                selectedEntry
                  ? `${formatClock(selectedEntry.created_at)} · ${formatBytes(selectedEntry.byte_size)}`
                  : t("选择备份")
              }
              align="left"
              onChange={(id) => void choose(id)}
            />
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={busy || !selected || backupText === null}
              onClick={() => void rollback()}
            >
              {t("回滚")}
            </Button>
          </div>
        )}
      </div>
      {error ? <p className="instruction-error">{error}</p> : null}
      {backupText !== null ? (
        <div className="instruction-diff-wrap">
          <p className="instruction-diff-legend">
            {t("回滚差异：- 当前正文，+ 备份正文（回滚后）")}
          </p>
          <pre className="instruction-diff" aria-label={t("备份与当前正文的差异")}>
            {instructionLineDiff(file.content, backupText).map((line, index) => (
              <span key={`${line.kind}:${index}`} className={`instruction-diff-${line.kind}`}>
                {diffMark(line.kind)}
                {line.text}
                {"\n"}
              </span>
            ))}
          </pre>
        </div>
      ) : null}
    </div>
  );
}

function diffMark(kind: InstructionDiffKind): string {
  if (kind === "add") {
    return "+ ";
  }
  if (kind === "remove") {
    return "- ";
  }
  return "  ";
}
