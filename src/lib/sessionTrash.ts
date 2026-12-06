import { t } from "../i18n/index";
import type {
  ConversationSessionRow,
  SessionTrashEligibility,
  SessionTrashSkippedSummary,
  SessionTrashStatus,
  SessionTrashTargetRef,
} from "../types";

export type LowTokenPreset = {
  maxTokens: number;
  label: string;
};

export const LOW_TOKEN_PRESETS: readonly LowTokenPreset[] = [
  { maxTokens: 10_000, label: "<10k" },
  { maxTokens: 20_000, label: "<20k" },
  { maxTokens: 50_000, label: "<50k" },
  { maxTokens: 100_000, label: "<100k" },
];

export function sessionTrashKey(target: SessionTrashTargetRef): string {
  return `${target.source}\u0000${target.session_id}`;
}

export function rowTrashEligibility(
  row: Pick<ConversationSessionRow, "source" | "session_id" | "file_available">,
  disabledSourceReasons: Readonly<Record<string, string>>,
  inspectedByKey: ReadonlyMap<string, SessionTrashEligibility>,
): { eligible: boolean; reason: string | null } {
  const sourceReason = disabledSourceReasons[row.source];
  if (sourceReason) {
    return { eligible: false, reason: sourceReason };
  }
  if (!row.file_available) {
    return { eligible: false, reason: t("原始会话文件已不存在，无法移入回收站") };
  }
  const inspected = inspectedByKey.get(sessionTrashKey(row));
  if (inspected && !inspected.eligible) {
    return {
      eligible: false,
      reason: inspected.reason_text || t("该会话当前不可移入回收站"),
    };
  }
  return { eligible: true, reason: null };
}

export function toggleSessionSelection(
  current: ReadonlyMap<string, SessionTrashTargetRef>,
  target: SessionTrashTargetRef,
): Map<string, SessionTrashTargetRef> {
  const next = new Map(current);
  const key = sessionTrashKey(target);
  if (next.has(key)) {
    next.delete(key);
  } else {
    next.set(key, { source: target.source, session_id: target.session_id });
  }
  return next;
}

export function togglePageSelection(
  current: ReadonlyMap<string, SessionTrashTargetRef>,
  rows: readonly Pick<ConversationSessionRow, "source" | "session_id" | "file_available">[],
  disabledSourceReasons: Readonly<Record<string, string>>,
  inspectedByKey: ReadonlyMap<string, SessionTrashEligibility>,
): Map<string, SessionTrashTargetRef> {
  const eligibleRows = rows.filter(
    (row) => rowTrashEligibility(row, disabledSourceReasons, inspectedByKey).eligible,
  );
  const allSelected =
    eligibleRows.length > 0 && eligibleRows.every((row) => current.has(sessionTrashKey(row)));
  const next = new Map(current);
  for (const row of eligibleRows) {
    const key = sessionTrashKey(row);
    if (allSelected) {
      next.delete(key);
    } else {
      next.set(key, { source: row.source, session_id: row.session_id });
    }
  }
  return next;
}

export function formatSkippedSummary(skipped: SessionTrashSkippedSummary): string | null {
  const parts: string[] = [];
  if (skipped.active_write > 0) {
    parts.push(t("{v0} 场 60 秒内活跃写入", { v0: skipped.active_write }));
  }
  if (skipped.locked > 0) {
    parts.push(t("{v0} 场持锁会话", { v0: skipped.locked }));
  }
  if (skipped.readonly_database > 0) {
    parts.push(t("{v0} 场只读数据库来源", { v0: skipped.readonly_database }));
  }
  if (skipped.no_standalone_files > 0) {
    parts.push(t("{v0} 场无独立会话文件来源", { v0: skipped.no_standalone_files }));
  }
  if (skipped.shared_file > 0) {
    parts.push(t("{v0} 场共享源文件会话", { v0: skipped.shared_file }));
  }
  if (skipped.file_unavailable > 0) {
    parts.push(t("{v0} 场原文件缺失", { v0: skipped.file_unavailable }));
  }
  if (skipped.other > 0) {
    parts.push(t("{v0} 场其它不可操作会话", { v0: skipped.other }));
  }
  if (parts.length === 0) {
    return null;
  }
  return t("已自动跳过：{v0}", { v0: parts.join(t("、")) });
}

export function formatTrashBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 1024) {
    return `${Math.max(0, Math.round(bytes || 0))} B`;
  }
  const kb = bytes / 1024;
  if (kb < 1024) {
    return `${kb.toFixed(1)} KB`;
  }
  const mb = kb / 1024;
  if (mb < 1024) {
    return `${mb.toFixed(1)} MB`;
  }
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function trashStatusLabel(status: SessionTrashStatus): string {
  switch (status) {
    case "ready":
      return t("可恢复");
    case "moving":
      return t("上次移入中断（可恢复）");
    case "restoring":
      return t("上次恢复中断（可继续恢复）");
    case "partial_rollback":
      return t("部分回滚（可继续恢复）");
  }
}

export function formatTrashedTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return date.toLocaleString();
}
