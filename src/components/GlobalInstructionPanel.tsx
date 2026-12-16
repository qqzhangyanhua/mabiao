import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import { formatBytes, humanStatus } from "../lib/format";
import { idleSourceLabel } from "../lib/instructionAccess";
import {
  filterInstructionSources,
  instructionFileId,
  summarizeInstructions,
  type CheckupTarget,
  type InstructionFilterMode,
  type InstructionTab,
} from "../lib/instructionSummary";
import type { GlobalInstructionDto } from "../types";
import { EmptyState } from "./EmptyState";
import { InstructionCheckup } from "./InstructionCheckup";
import { InstructionClaudeMemory } from "./InstructionClaudeMemory";
import { InstructionCompare } from "./InstructionCompare";
import { InstructionInsight } from "./InstructionInsight";
import { InstructionOverlap } from "./InstructionOverlap";
import { FileList, SourceFiles } from "./InstructionSourceList";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

type LoadOptions = {
  force?: boolean;
  preserveDrafts?: boolean;
  project?: string | null;
};

const FILTER_OPTIONS: ReadonlyArray<{ value: InstructionFilterMode; label: string }> = [
  { value: "all", label: "全部" },
  { value: "loaded", label: "已生效" },
  { value: "attention", label: "需关注" },
  { value: "idle", label: "未创建·无机制" },
];

export function GlobalInstructionPanel() {
  const [data, setData] = useState<GlobalInstructionDto | null>(null);
  const [hasLoaded, setHasLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  const [tab, setTab] = useState<InstructionTab>("files");
  const [query, setQuery] = useState("");
  const [filterMode, setFilterMode] = useState<InstructionFilterMode>("all");
  const [openPath, setOpenPath] = useState<string | null>(null);
  const [openIdle, setOpenIdle] = useState<string | null>(null);
  const [highlightedId, setHighlightedId] = useState<string | null>(null);
  const [focusedMemoryPath, setFocusedMemoryPath] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [confirmReload, setConfirmReload] = useState(false);

  const draftsRef = useRef(drafts);
  const selectedProjectRef = useRef<string | null>(null);
  const requestSeqRef = useRef(0);
  const highlightTimerRef = useRef<number | null>(null);

  useEffect(() => {
    draftsRef.current = drafts;
  }, [drafts]);

  useEffect(() => {
    return () => {
      if (highlightTimerRef.current !== null) {
        window.clearTimeout(highlightTimerRef.current);
      }
    };
  }, []);

  const load = useCallback((options: LoadOptions = {}) => {
    const { force = false, preserveDrafts = false, project } = options;
    if (
      !force &&
      !preserveDrafts &&
      Object.keys(draftsRef.current).length > 0 &&
      project === undefined
    ) {
      return;
    }
    const seq = ++requestSeqRef.current;
    setBusy(true);
    setError(null);
    const nextProject = project === undefined ? selectedProjectRef.current : project;
    invoke<GlobalInstructionDto>("get_global_instructions", { project: nextProject })
      .then((next) => {
        if (seq !== requestSeqRef.current) {
          return;
        }
        setData(next);
        setHasLoaded(true);
        selectedProjectRef.current = next.selected_project;
        if (force && !preserveDrafts) {
          setDrafts({});
          setConfirmReload(false);
        } else if (preserveDrafts) {
          setDrafts((current) => pruneMatchingDrafts(current, next));
        }
      })
      .catch((err: unknown) => {
        if (seq !== requestSeqRef.current) {
          return;
        }
        setError(humanStatus(err));
        setHasLoaded(true);
      })
      .finally(() => {
        if (seq === requestSeqRef.current) {
          setBusy(false);
        }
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

  const summary = useMemo(
    () => (data ? summarizeInstructions(data, drafts) : null),
    [data, drafts],
  );

  const filtered = useMemo(() => {
    if (!data) {
      return { active: [], idle: [] };
    }
    return filterInstructionSources(data.sources, query, filterMode, data.findings);
  }, [data, filterMode, query]);

  const handleDraft = useCallback((id: string, value: string, originalContent: string) => {
    setDrafts((current) => {
      if (value === originalContent) {
        if (!Object.prototype.hasOwnProperty.call(current, id)) {
          return current;
        }
        const next = { ...current };
        delete next[id];
        return next;
      }
      return { ...current, [id]: value };
    });
  }, []);

  const handleDiscard = useCallback((id: string) => {
    setDrafts((current) => {
      if (!Object.prototype.hasOwnProperty.call(current, id)) {
        return current;
      }
      const next = { ...current };
      delete next[id];
      return next;
    });
  }, []);

  const handleSaved = useCallback(
    (id: string) => {
      setDrafts((current) => {
        const next = { ...current };
        delete next[id];
        return next;
      });
      load({ preserveDrafts: true });
    },
    [load],
  );

  const handleReloadClick = useCallback(() => {
    if (Object.keys(draftsRef.current).length > 0) {
      setConfirmReload(true);
      return;
    }
    load({ force: true });
  }, [load]);

  const flashHighlight = useCallback((targetId: string) => {
    setHighlightedId(targetId);
    if (highlightTimerRef.current !== null) {
      window.clearTimeout(highlightTimerRef.current);
    }
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightedId(null);
      highlightTimerRef.current = null;
    }, 1800);
  }, []);

  const handleLocate = useCallback(
    (target: CheckupTarget) => {
      if (target.kind === "memory") {
        setTab("checkup");
        setFocusedMemoryPath(target.displayPath);
        window.requestAnimationFrame(() => {
          document
            .getElementById("instruction-claude-memory")
            ?.scrollIntoView?.({ behavior: "smooth", block: "nearest" });
        });
        return;
      }
      setTab("files");
      setQuery("");
      setFilterMode("all");
      if (target.isIdle) {
        setOpenIdle(target.source);
      }
      if (target.kind === "file") {
        setOpenPath(target.id);
        flashHighlight(target.id);
        window.requestAnimationFrame(() => {
          const el = document.querySelector(`[data-instruction-id="${escapeAttr(target.id)}"]`);
          el?.scrollIntoView?.({ behavior: "smooth", block: "center" });
        });
      } else {
        flashHighlight(target.source);
        window.requestAnimationFrame(() => {
          const el = document.querySelector(
            `[data-instruction-source="${escapeAttr(target.source)}"]`,
          );
          el?.scrollIntoView?.({ behavior: "smooth", block: "center" });
        });
      }
    },
    [flashHighlight],
  );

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

  const analysisCount = data
    ? data.imbalances.length + data.cross_tool.length + data.hints.length
    : 0;
  const hasFilters = query.trim().length > 0 || filterMode !== "all";

  return (
    <div className="stack instruction-panel">
      <section className="panel instruction-hero">
        <div className="instruction-hero-top">
          <div className="instruction-kpi-strip">
            <div className="instruction-kpi">
              <span className="instruction-kpi-label">{t("已生效来源")}</span>
              <strong>
                {summary ? `${summary.loadedSources} / ${summary.totalSources}` : "—"}
              </strong>
            </div>
            <div className="instruction-kpi">
              <span className="instruction-kpi-label">{t("已加载文件")}</span>
              <strong>{summary ? summary.loadedFiles : "—"}</strong>
            </div>
            <div className="instruction-kpi">
              <span className="instruction-kpi-label">{t("已加载总计")}</span>
              <strong>{summary ? formatBytes(summary.totalLoadedBytes) : "—"}</strong>
            </div>
            <button
              type="button"
              className={`instruction-kpi is-clickable${
                summary && summary.findingsTotal > 0
                  ? summary.urgentFindings > 0
                    ? " is-danger"
                    : " is-warn"
                  : " is-ok"
              }`}
              onClick={() => setTab("checkup")}
            >
              <span className="instruction-kpi-label">{t("体检状态")}</span>
              <strong>
                {!summary
                  ? "—"
                  : summary.findingsTotal === 0
                    ? t("全部正常")
                    : t("{v0} 项待关注", { v0: summary.findingsTotal })}
              </strong>
            </button>
          </div>
          <div className="instruction-toolbar-actions">
            {summary && summary.dirtyCount > 0 ? (
              <span className="instruction-dirty-pill">
                {t("{v0} 份未保存", { v0: summary.dirtyCount })}
              </span>
            ) : null}
            <Button type="button" variant="ghost" disabled={busy} onClick={handleReloadClick}>
              <Icon name="refresh" size={13} className={busy ? "instruction-spin" : undefined} />
              <span>{t("重新读取")}</span>
            </Button>
          </div>
        </div>
        <div className="instruction-hero-bottom">
          <div
            className="seg instruction-tabs"
            role="tablist"
            aria-label={t("全局指令视图切换")}
          >
            <button
              type="button"
              role="tab"
              aria-selected={tab === "files"}
              className={tab === "files" ? "seg-btn active" : "seg-btn"}
              onClick={() => setTab("files")}
            >
              <span>{t("指令文件")}</span>
              {summary ? (
                <span className="instruction-tab-badge">{summary.loadedFiles}</span>
              ) : null}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "checkup"}
              className={tab === "checkup" ? "seg-btn active" : "seg-btn"}
              onClick={() => setTab("checkup")}
            >
              <span>{t("体检与记忆")}</span>
              {summary && summary.findingsTotal + summary.memoryRepos > 0 ? (
                <span
                  className={`instruction-tab-badge${
                    summary.urgentFindings > 0
                      ? " is-danger"
                      : summary.findingsTotal > 0
                        ? " is-warn"
                        : ""
                  }`}
                >
                  {summary.findingsTotal > 0 ? summary.findingsTotal : summary.memoryRepos}
                </span>
              ) : null}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "analysis"}
              className={tab === "analysis" ? "seg-btn active" : "seg-btn"}
              onClick={() => setTab("analysis")}
            >
              <span>{t("对比与用量")}</span>
              {analysisCount > 0 ? (
                <span className="instruction-tab-badge">{analysisCount}</span>
              ) : null}
            </button>
          </div>
          <p className="muted">{t("每次进入或切回应用时重新读盘，不缓存。")}</p>
        </div>
      </section>

      {confirmReload && summary && summary.dirtyCount > 0 ? (
        <div className="instruction-banner is-warn" role="alert">
          <div className="instruction-banner-body">
            <Icon name="alertTriangle" size={15} />
            <span>
              {t("还有 {v0} 份未保存修改，重新读取将丢弃这些草稿。", { v0: summary.dirtyCount })}
            </span>
          </div>
          <div className="instruction-banner-actions">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => setConfirmReload(false)}
            >
              {t("取消")}
            </Button>
            <Button
              type="button"
              variant="accent"
              size="sm"
              onClick={() => load({ force: true })}
            >
              {t("放弃草稿并重读")}
            </Button>
          </div>
        </div>
      ) : null}

      {error ? <EmptyState tone="warn" title={t("读取失败")} hint={error} /> : null}
      {actionError ? (
        <div className="instruction-banner is-danger" role="alert">
          <div className="instruction-banner-body">
            <Icon name="alertTriangle" size={15} />
            <span>
              {t("无法打开")}：{actionError}
            </span>
          </div>
          <Button
            type="button"
            variant="icon"
            size="sm"
            aria-label={t("关闭提示")}
            onClick={() => setActionError(null)}
          >
            <Icon name="close" size={13} />
          </Button>
        </div>
      ) : null}

      {!hasLoaded && busy && !error ? (
        <section className="panel instruction-loading">
          <Icon name="refresh" size={15} className="instruction-spin" />
          <span>{t("正在扫描全局指令…")}</span>
        </section>
      ) : null}

      {data && tab === "files" ? (
        <>
          {summary && summary.urgentFindings > 0 ? (
            <div className="instruction-banner is-danger">
              <div className="instruction-banner-body">
                <Icon name="alertTriangle" size={15} />
                <span>
                  {t("发现 {v0} 项高优先级体检异常，可能存在指令静默失效或截断。", {
                    v0: summary.urgentFindings,
                  })}
                </span>
              </div>
              <Button type="button" variant="ghost" size="sm" onClick={() => setTab("checkup")}>
                {t("查看体检")}
              </Button>
            </div>
          ) : null}

          <div className="instruction-filter-bar">
            <div className="instruction-search-box">
              <Icon name="search" size={14} />
              <input
                type="search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={t("搜索来源、路径或指令正文…")}
                aria-label={t("搜索来源、路径或指令正文…")}
              />
              {query ? (
                <button
                  type="button"
                  className="instruction-search-clear"
                  aria-label={t("清空搜索")}
                  onClick={() => setQuery("")}
                >
                  <Icon name="close" size={12} />
                </button>
              ) : null}
            </div>
            <div className="instruction-filter-pills" role="group">
              {FILTER_OPTIONS.map((option) => (
                <button
                  key={option.value}
                  type="button"
                  className={
                    filterMode === option.value
                      ? "instruction-filter-pill active"
                      : "instruction-filter-pill"
                  }
                  onClick={() => setFilterMode(option.value)}
                >
                  {t(option.label)}
                </button>
              ))}
            </div>
          </div>

          {filtered.active.length === 0 && filtered.idle.length === 0 ? (
            <EmptyState
              title={t("未找到匹配的全局指令")}
              hint={t("尝试调整搜索词或切换状态筛选。")}
              action={
                hasFilters ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      setQuery("");
                      setFilterMode("all");
                    }}
                  >
                    {t("重置筛选")}
                  </Button>
                ) : undefined
              }
            />
          ) : null}

          {filtered.active.length === 0 && filtered.idle.length > 0 && !hasFilters ? (
            <EmptyState
              compact
              title={t("未加载任何已生效的全局指令")}
              hint={t("展开下方的「未创建 / 无机制」即可按白名单路径创建，或切到其他标签查看。")}
            />
          ) : null}

          {filtered.active.map((row) => (
            <SourceFiles
              key={row.source}
              row={row}
              drafts={drafts}
              openPath={openPath}
              highlightedId={highlightedId}
              onToggle={(id) => setOpenPath((current) => (current === id ? null : id))}
              onDraft={handleDraft}
              onDiscard={handleDiscard}
              onSaved={handleSaved}
              onCursorSettings={openCursorSettings}
              onOpenExternal={(path) => void openExternal(path)}
            />
          ))}

          {filtered.idle.length > 0 ? (
            <section className="panel instruction-idle">
              <div className="panel-head">
                <div>
                  <div className="instruction-section-title">
                    <h2>{t("未创建 / 无机制")}</h2>
                    <span className="instruction-count-pill">{filtered.idle.length}</span>
                  </div>
                  <p className="panel-note">
                    {t("没有已加载或被屏蔽的指令。展开后仍可查看路径或创建白名单内的文件。")}
                  </p>
                </div>
              </div>
              <div className="instruction-idle-grid">
                {filtered.idle.map((row) => {
                  const open = openIdle === row.source;
                  return (
                    <div
                      className={
                        open ? "instruction-idle-source is-open" : "instruction-idle-source"
                      }
                      key={row.source}
                      data-instruction-source={row.source}
                    >
                      <button
                        type="button"
                        className="instruction-idle-head"
                        aria-expanded={open}
                        onClick={() =>
                          setOpenIdle((current) => (current === row.source ? null : row.source))
                        }
                      >
                        <span className="instruction-idle-name">
                          <Icon
                            name="chevronRight"
                            size={13}
                            className={open ? "instruction-chevron is-open" : "instruction-chevron"}
                          />
                          <SourceLabel source={row.source} fallback={row.application} />
                        </span>
                        <em className="instruction-evidence">{idleSourceLabel(row)}</em>
                      </button>
                      {open ? (
                        <FileList
                          row={row}
                          drafts={drafts}
                          openPath={openPath}
                          highlightedId={highlightedId}
                          onToggle={(id) => setOpenPath((current) => (current === id ? null : id))}
                          onDraft={handleDraft}
                          onDiscard={handleDiscard}
                          onSaved={handleSaved}
                          onCursorSettings={openCursorSettings}
                          onOpenExternal={(path) => void openExternal(path)}
                        />
                      ) : null}
                    </div>
                  );
                })}
              </div>
            </section>
          ) : null}
        </>
      ) : null}

      {data && tab === "checkup" ? (
        <>
          <InstructionCheckup
            findings={data.findings}
            sources={data.sources}
            onLocate={handleLocate}
          />
          <InstructionClaudeMemory
            key={focusedMemoryPath ?? "default"}
            repos={data.claude_memories}
            focusedDisplayPath={focusedMemoryPath}
          />
        </>
      ) : null}

      {data && tab === "analysis" ? (
        <>
          <InstructionInsight investments={data.investments} imbalances={data.imbalances} />
          <InstructionOverlap
            selectedProject={data.selected_project}
            projects={data.projects}
            hints={data.hints}
            onProjectChange={(project) => load({ preserveDrafts: true, project })}
          />
          <InstructionCompare diffs={data.cross_tool} />
        </>
      ) : null}
    </div>
  );
}

function pruneMatchingDrafts(
  current: Record<string, string>,
  next: GlobalInstructionDto,
): Record<string, string> {
  if (Object.keys(current).length === 0) {
    return current;
  }
  const contentById = new Map<string, string>();
  for (const row of next.sources) {
    for (const file of row.files) {
      contentById.set(instructionFileId(row.source, file), file.content);
    }
  }
  let changed = false;
  const pruned: Record<string, string> = {};
  for (const [id, draft] of Object.entries(current)) {
    if (contentById.get(id) === draft) {
      changed = true;
    } else {
      pruned[id] = draft;
    }
  }
  return changed ? pruned : current;
}

function escapeAttr(value: string): string {
  if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
    return CSS.escape(value);
  }
  return value.replace(/["\\]/g, "\\$&");
}
