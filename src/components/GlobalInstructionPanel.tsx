import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { appCopy } from "../lib/appCopy";
import { formatBytes, formatClock, humanStatus } from "../lib/format";
import type {
  GlobalInstructionDto,
  GlobalInstructionFile,
  GlobalInstructionSourceRow,
  InstructionEvidence,
  InstructionLoadStatus,
} from "../types";
import { EmptyState } from "./EmptyState";
import {
  canEditInstruction,
  canOpenInstruction,
  idleSourceLabel,
  isIdleSource,
  showsEvidenceBadge,
  showsLoadBadge,
} from "../lib/instructionAccess";
import { InstructionCheckup } from "./InstructionCheckup";
import { InstructionClaudeMemory } from "./InstructionClaudeMemory";
import { InstructionCompare } from "./InstructionCompare";
import { InstructionEditor } from "./InstructionEditor";
import { InstructionInsight } from "./InstructionInsight";
import { InstructionOverlap } from "./InstructionOverlap";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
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

export function GlobalInstructionPanel() {
  const [data, setData] = useState<GlobalInstructionDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [openPath, setOpenPath] = useState<string | null>(null);
  const [openIdle, setOpenIdle] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const draftsRef = useRef(drafts);
  const selectedProjectRef = useRef<string | null>(null);
  useEffect(() => {
    draftsRef.current = drafts;
  }, [drafts]);

  const load = useCallback((force = false, project?: string | null) => {
    if (!force && Object.keys(draftsRef.current).length > 0 && project === undefined) {
      return;
    }
    setBusy(true);
    setError(null);
    const nextProject = project === undefined ? selectedProjectRef.current : project;
    invoke<GlobalInstructionDto>("get_global_instructions", { project: nextProject })
      .then((next) => {
        setData(next);
        selectedProjectRef.current = next.selected_project;
        if (force) {
          setDrafts({});
        }
      })
      .catch((err: unknown) => {
        setError(humanStatus(err));
      })
      .finally(() => {
        setBusy(false);
      });
  }, []);

  useEffect(() => {
    load();
    function onFocus() {
      load();
    }
    function onVisibility() {
      if (document.visibilityState === "visible") {
        load();
      }
    }
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [load]);

  const files = data?.sources.flatMap((row) => row.files) ?? [];

  async function openCursorSettings() {
    setActionError(null);
    try {
      await invoke("open_cursor_instruction_settings");
    } catch (err: unknown) {
      setActionError(humanStatus(err));
    }
  }

  async function openExternal(absPath: string) {
    setActionError(null);
    try {
      await invoke("open_global_instruction", { absPath });
    } catch (err: unknown) {
      setActionError(humanStatus(err));
    }
  }

  return (
    <div className="stack instruction-panel">
      <div className="instruction-toolbar">
        <p className="muted">{t("每次进入或切回应用时重新读盘，不缓存。")}</p>
        <Button type="button" variant="ghost" disabled={busy} onClick={() => load(true)}>
          {t("重新读取")}</Button>
      </div>
      {error ? <EmptyState tone="warn" title={t("读取失败")} hint={error} /> : null}
      {actionError ? <EmptyState tone="warn" title={t("无法打开")} hint={actionError} /> : null}
      {data ? <InstructionCheckup findings={data.findings} /> : null}
      {data ? <InstructionClaudeMemory repos={data.claude_memories} /> : null}
      {data ? (
        <InstructionInsight investments={data.investments} imbalances={data.imbalances} />
      ) : null}
      {data ? (
        <InstructionOverlap
          selectedProject={data.selected_project}
          projects={data.projects}
          hints={data.hints}
          onProjectChange={(project) => load(false, project)}
        />
      ) : null}
      {data ? <InstructionCompare diffs={data.cross_tool} /> : null}
      {!error && !files.length && !busy ? (
        <EmptyState
          title={t("尚未发现全局指令")}
          hint={t("已覆盖全部已支持来源。未创建与无机制不是同一回事。")}
        />
      ) : null}
      {data
        ? data.sources
            .filter((row) => !isIdleSource(row))
            .map((row) => (
              <SourceFiles
                key={row.source}
                row={row}
                drafts={drafts}
                openPath={openPath}
                onToggle={(id) => setOpenPath((current) => (current === id ? null : id))}
                onDraft={(id, value) => setDrafts((current) => ({ ...current, [id]: value }))}
                onSaved={(id) => {
                  setDrafts((current) => {
                    const next = { ...current };
                    delete next[id];
                    return next;
                  });
                  load(true);
                }}
                onCursorSettings={openCursorSettings}
                onOpenExternal={(path) => void openExternal(path)}
              />
            ))
        : null}
      {data && data.sources.some(isIdleSource) ? (
        <section className="panel instruction-idle">
          <div className="panel-head">
            <div>
              <h2>{t("未创建 / 无机制")}</h2>
              <p className="panel-note">
                {t("没有已加载或被屏蔽的指令。展开后仍可查看路径或创建白名单内的文件。")}</p>
            </div>
          </div>
          {data.sources.filter(isIdleSource).map((row) => {
            const open = openIdle === row.source;
            return (
              <div
                className={open ? "instruction-idle-source is-open" : "instruction-idle-source"}
                key={row.source}
              >
                <button
                  type="button"
                  className="instruction-idle-head"
                  onClick={() =>
                    setOpenIdle((current) => (current === row.source ? null : row.source))
                  }
                >
                  <SourceLabel source={row.source} fallback={row.application} />
                  <em className="instruction-evidence">{idleSourceLabel(row)}</em>
                </button>
                {open ? (
                  <FileList
                    row={row}
                    drafts={drafts}
                    openPath={openPath}
                    onToggle={(id) => setOpenPath((current) => (current === id ? null : id))}
                    onDraft={(id, value) =>
                      setDrafts((current) => ({ ...current, [id]: value }))
                    }
                    onSaved={(id) => {
                      setDrafts((current) => {
                        const next = { ...current };
                        delete next[id];
                        return next;
                      });
                      load(true);
                    }}
                    onCursorSettings={openCursorSettings}
                    onOpenExternal={(path) => void openExternal(path)}
                  />
                ) : null}
              </div>
            );
          })}
        </section>
      ) : null}
    </div>
  );
}

function fileId(source: string, file: GlobalInstructionFile): string {
  return `${source}:${file.display_path}`;
}

function SourceFiles({
  row,
  drafts,
  openPath,
  onToggle,
  onDraft,
  onSaved,
  onCursorSettings,
  onOpenExternal,
}: FileListProps) {
  return (
    <section className="panel instruction-source">
      <div className="panel-head">
        <h2>
          <SourceLabel source={row.source} fallback={row.application} />
        </h2>
      </div>
      <FileList
        row={row}
        drafts={drafts}
        openPath={openPath}
        onToggle={onToggle}
        onDraft={onDraft}
        onSaved={onSaved}
        onCursorSettings={onCursorSettings}
        onOpenExternal={onOpenExternal}
      />
    </section>
  );
}

type FileListProps = {
  row: GlobalInstructionSourceRow;
  drafts: Record<string, string>;
  openPath: string | null;
  onToggle: (id: string) => void;
  onDraft: (id: string, value: string) => void;
  onSaved: (id: string) => void;
  onCursorSettings: () => void;
  onOpenExternal: (path: string) => void;
};

function FileList({
  row,
  drafts,
  openPath,
  onToggle,
  onDraft,
  onSaved,
  onCursorSettings,
  onOpenExternal,
}: FileListProps) {
  return (
    <ul className="instruction-list">
      {row.files.map((file) => {
        const id = fileId(row.source, file);
        return (
          <InstructionRow
            key={id}
            file={file}
            draft={drafts[id] ?? file.content}
            open={openPath === id}
            onToggle={() => onToggle(id)}
            onDraft={(value) => onDraft(id, value)}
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
  file,
  draft,
  open,
  onToggle,
  onDraft,
  onSaved,
  onCursorSettings,
  onOpenExternal,
}: {
  file: GlobalInstructionFile;
  draft: string;
  open: boolean;
  onToggle: () => void;
  onDraft: (value: string) => void;
  onSaved: () => void;
  onCursorSettings: () => void;
  onOpenExternal: () => void;
}) {
  return (
    <li
      className={`instruction-row status-${file.load_status} evidence-${file.evidence}${open ? " is-open" : ""}`}
    >
      <div className="instruction-row-bar">
        <button type="button" className="instruction-row-head" onClick={onToggle}>
          <div className="instruction-row-title">
            <strong>{t(file.display_path)}</strong>
            {showsLoadBadge(file) || showsEvidenceBadge(file) ? (
              <span className="instruction-badges">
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
            <span>{file.kind === "directory" ? t("目录") : formatBytes(file.byte_size)}</span>
            <span>{formatClock(file.modified_at)}</span>
          </div>
          {file.note ? <p className="instruction-note">{t(file.note)}</p> : null}
        </button>
        <div className="instruction-row-action">
          {canOpenInstruction(file) ? (
            <Button type="button" variant="ghost" size="sm" onClick={onOpenExternal}>
              {t("在外部打开")}</Button>
          ) : null}
        </div>
      </div>
      {open ? (
        <div className="instruction-body">
          {file.error ? <p className="instruction-error">{appCopy(file.error)}</p> : null}
          {file.action === "cursor_settings" ? (
            <Button type="button" variant="ghost" onClick={onCursorSettings}>
              {t("在 Cursor 中打开设置")}</Button>
          ) : null}
          {file.load_status === "locally_invisible" ? (
            <p className="muted">{t("内容在账号服务端，本机无法展示。")}</p>
          ) : null}
          {file.evidence === "no_mechanism" ? (
            <p className="muted">{t("该来源没有用户级全局指令机制，不必按路径去创建文件。")}</p>
          ) : null}
          <InstructionBody
            file={file}
            draft={draft}
            onDraft={onDraft}
            onSaved={onSaved}
          />
        </div>
      ) : null}
    </li>
  );
}

function InstructionBody({
  file,
  draft,
  onDraft,
  onSaved,
}: {
  file: GlobalInstructionFile;
  draft: string;
  onDraft: (value: string) => void;
  onSaved: () => void;
}) {
  if (canEditInstruction(file)) {
    return <InstructionEditor file={file} draft={draft} onDraft={onDraft} onSaved={onSaved} />;
  }
  if (!file.content) {
    return null;
  }
  return <pre aria-label={t("{v0} 只读正文", { v0: file.display_path })}>{file.content}</pre>;
}
