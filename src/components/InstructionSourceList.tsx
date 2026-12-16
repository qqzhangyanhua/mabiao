import { Icon } from "../icons";
import { appCopy } from "../lib/appCopy";
import { formatBytes, formatClock } from "../lib/format";
import {
  canEditInstruction,
  canOpenInstruction,
  showsEvidenceBadge,
  showsLoadBadge,
} from "../lib/instructionAccess";
import {
  countLines,
  instructionFileId,
  otherLoadedBytesInSource,
  sourceLoadedStats,
} from "../lib/instructionSummary";
import type {
  GlobalInstructionFile,
  GlobalInstructionSourceRow,
  InstructionEvidence,
  InstructionLoadStatus,
} from "../types";
import { InstructionEditor } from "./InstructionEditor";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { useToast } from "./ui/Toast";
import { t } from "../i18n/index";

const STATUS_LABEL: Record<InstructionLoadStatus, string> = {
  loaded: "已加载",
  present_unloaded: "存在但未被加载",
  locally_invisible: "本地不可见",
  not_created: "未创建",
};

const EVIDENCE_LABEL: Record<InstructionEvidence, string> = {
  verified: "已验证",
  inferred: "推测",
  no_mechanism: "无机制",
};

export type FileListProps = {
  row: GlobalInstructionSourceRow;
  drafts: Record<string, string>;
  openPath: string | null;
  highlightedId: string | null;
  onToggle: (id: string) => void;
  onDraft: (id: string, value: string, originalContent: string) => void;
  onDiscard: (id: string) => void;
  onSaved: (id: string) => void;
  onCursorSettings: () => void;
  onOpenExternal: (path: string) => void;
};

export function SourceFiles(props: FileListProps) {
  const { row, drafts, highlightedId } = props;
  const stats = sourceLoadedStats(row);
  const dirtyInSource = row.files.filter(
    (file) => Object.prototype.hasOwnProperty.call(drafts, instructionFileId(row.source, file)),
  ).length;
  const highlighted = highlightedId === row.source;

  return (
    <section
      className={`panel instruction-source${highlighted ? " is-highlighted" : ""}`}
      data-instruction-source={row.source}
    >
      <div className="panel-head instruction-source-head">
        <h2>
          <SourceLabel source={row.source} fallback={row.application} />
        </h2>
        <div className="instruction-source-stats">
          {dirtyInSource > 0 ? (
            <em className="instruction-dirty-pill">
              {t("{v0} 份未保存", { v0: dirtyInSource })}
            </em>
          ) : null}
          {stats.loadedFiles > 0 ? (
            <span className="instruction-source-summary">
              {t("{v0} 份文件", { v0: stats.loadedFiles })} · {formatBytes(stats.loadedBytes)}
            </span>
          ) : null}
        </div>
      </div>
      <FileList {...props} />
    </section>
  );
}

export function FileList({
  row,
  drafts,
  openPath,
  highlightedId,
  onToggle,
  onDraft,
  onDiscard,
  onSaved,
  onCursorSettings,
  onOpenExternal,
}: FileListProps) {
  return (
    <ul className="instruction-list">
      {row.files.map((file) => {
        const id = instructionFileId(row.source, file);
        const isDirty = Object.prototype.hasOwnProperty.call(drafts, id);
        return (
          <InstructionRow
            key={id}
            id={id}
            source={row.source}
            file={file}
            draft={drafts[id] ?? file.content}
            isDirty={isDirty}
            open={openPath === id}
            highlighted={highlightedId === id}
            otherLoadedBytes={otherLoadedBytesInSource(row, file.display_path)}
            onToggle={() => onToggle(id)}
            onDraft={(value) => onDraft(id, value, file.content)}
            onDiscard={() => onDiscard(id)}
            onSaved={() => onSaved(id)}
            onCursorSettings={onCursorSettings}
            onOpenExternal={() => onOpenExternal(file.abs_path)}
          />
        );
      })}
    </ul>
  );
}

function InstructionRow({
  id,
  source,
  file,
  draft,
  isDirty,
  open,
  highlighted,
  otherLoadedBytes,
  onToggle,
  onDraft,
  onDiscard,
  onSaved,
  onCursorSettings,
  onOpenExternal,
}: {
  id: string;
  source: string;
  file: GlobalInstructionFile;
  draft: string;
  isDirty: boolean;
  open: boolean;
  highlighted: boolean;
  otherLoadedBytes: number;
  onToggle: () => void;
  onDraft: (value: string) => void;
  onDiscard: () => void;
  onSaved: () => void;
  onCursorSettings: () => void;
  onOpenExternal: () => void;
}) {
  const toast = useToast();
  const lines = file.kind === "file" && file.content ? countLines(file.content) : 0;
  const canCreate = file.load_status === "not_created" && canEditInstruction(file);

  async function copyPath() {
    try {
      await navigator.clipboard.writeText(file.abs_path || file.display_path);
      toast.push({ tone: "success", message: t("已复制路径") });
    } catch {
      // Clipboard may be unavailable.
    }
  }

  return (
    <li
      data-instruction-id={id}
      className={`instruction-row status-${file.load_status} evidence-${file.evidence}${open ? " is-open" : ""}${highlighted ? " is-highlighted" : ""}`}
    >
      <div className="instruction-row-bar">
        <button
          type="button"
          className="instruction-row-head"
          aria-expanded={open}
          onClick={onToggle}
        >
          <div className="instruction-row-title">
            <Icon
              name="chevronRight"
              size={14}
              className={open ? "instruction-chevron is-open" : "instruction-chevron"}
            />
            <strong>{t(file.display_path)}</strong>
            {isDirty || showsLoadBadge(file) || showsEvidenceBadge(file) ? (
              <span className="instruction-badges">
                {isDirty ? <em className="instruction-dirty-pill">{t("未保存")}</em> : null}
                {showsLoadBadge(file) ? (
                  <em className="instruction-status">{t(STATUS_LABEL[file.load_status])}</em>
                ) : null}
                {showsEvidenceBadge(file) ? (
                  <em className="instruction-evidence">{t(EVIDENCE_LABEL[file.evidence])}</em>
                ) : null}
              </span>
            ) : null}
          </div>
          <div className="instruction-row-meta">
            {lines > 0 ? <span>{t("{v0} 行", { v0: lines })}</span> : null}
            <span>{file.kind === "directory" ? t("目录") : formatBytes(file.byte_size)}</span>
            <span>{formatClock(file.modified_at)}</span>
          </div>
          {file.note ? <p className="instruction-note">{t(file.note)}</p> : null}
        </button>
        <div className="instruction-row-action">
          {file.abs_path ? (
            <Button
              type="button"
              variant="icon"
              size="sm"
              aria-label={t("复制路径")}
              title={t("复制路径")}
              onClick={() => void copyPath()}
            >
              <Icon name="copy" size={13} />
            </Button>
          ) : null}
          {canCreate && !open ? (
            <Button type="button" variant="ghost" size="sm" onClick={onToggle}>
              <Icon name="plus" size={12} />
              <span>{t("创建")}</span>
            </Button>
          ) : canOpenInstruction(file) ? (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              title={t("在外部打开")}
              onClick={onOpenExternal}
            >
              <Icon name="externalLink" size={12} />
              <span>{t("在外部打开")}</span>
            </Button>
          ) : null}
        </div>
      </div>
      {open ? (
        <div className="instruction-body">
          {file.error ? <p className="instruction-error">{appCopy(file.error)}</p> : null}
          {file.action === "cursor_settings" ? (
            <Button type="button" variant="ghost" onClick={onCursorSettings}>
              <Icon name="externalLink" size={13} />
              <span>{t("在 Cursor 中打开设置")}</span>
            </Button>
          ) : null}
          {file.load_status === "locally_invisible" ? (
            <p className="muted">{t("内容在账号服务端，本机无法展示。")}</p>
          ) : null}
          {file.evidence === "no_mechanism" ? (
            <p className="muted">{t("该来源没有用户级全局指令机制，不必按路径去创建文件。")}</p>
          ) : null}
          <InstructionBody
            source={source}
            file={file}
            draft={draft}
            otherLoadedBytes={otherLoadedBytes}
            onDraft={onDraft}
            onDiscard={onDiscard}
            onSaved={onSaved}
          />
        </div>
      ) : null}
    </li>
  );
}

function InstructionBody({
  source,
  file,
  draft,
  otherLoadedBytes,
  onDraft,
  onDiscard,
  onSaved,
}: {
  source: string;
  file: GlobalInstructionFile;
  draft: string;
  otherLoadedBytes: number;
  onDraft: (value: string) => void;
  onDiscard: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  if (canEditInstruction(file)) {
    return (
      <InstructionEditor
        source={source}
        file={file}
        draft={draft}
        otherLoadedBytes={otherLoadedBytes}
        onDraft={onDraft}
        onDiscard={onDiscard}
        onSaved={onSaved}
      />
    );
  }
  if (!file.content) {
    return null;
  }

  async function copyReadonly() {
    try {
      await navigator.clipboard.writeText(file.content);
      toast.push({ tone: "success", message: t("已复制正文") });
    } catch {
      // Clipboard may be unavailable.
    }
  }

  return (
    <div className="instruction-readonly">
      <div className="instruction-readonly-bar">
        <span>
          {t("{v0} 行", { v0: countLines(file.content) })} · {formatBytes(file.byte_size)}
        </span>
        <Button type="button" variant="ghost" size="sm" onClick={() => void copyReadonly()}>
          <Icon name="copy" size={12} />
          <span>{t("复制正文")}</span>
        </Button>
      </div>
      <pre aria-label={t("{v0} 只读正文", { v0: file.display_path })}>{file.content}</pre>
    </div>
  );
}
