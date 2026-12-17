import { useEffect, useRef, type RefObject } from "react";
import { Icon } from "../icons";
import { conversationKey } from "../lib/conversationCache";
import { conversationIndexIncomplete } from "../lib/conversationCatalogItems";
import { conversationWorkNotesSummaries } from "../lib/conversationDisplay";
import { formatCompact, formatUsd, projectLabel, relativeTime } from "../lib/format";
import { HighlightedSnippet } from "../lib/highlightMatch";
import { formatEtaRemaining } from "../lib/progressEta";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import type {
  CatalogSortKey,
  ConversationIndexProgressDto,
  ConversationPage,
  ConversationSessionRow,
  SortDir,
} from "../types";
import { EmptyState } from "./EmptyState";
import { Pagination } from "./Pagination";
import { SourceIcon } from "./SourceIcon";
import { Spinner } from "./Spinner";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

const SPLIT_SORT_OPTIONS: readonly { value: CatalogSortKey; label: string }[] = [
  { value: "ended_at", label: "最新" },
  { value: "tokens", label: "Token" },
  { value: "cost", label: "按费用" },
];

export function ConversationSplitList({
  searchInput,
  onSearchInput,
  search,
  searchInputRef,
  toolFailed,
  onToolFailed,
  sortBy = "ended_at",
  sortDir = "desc",
  sortExplicit = false,
  onSort,
  indexProgress = null,
  indexProgressVisible = false,
  indexEtaSeconds = null,
  page,
  pageSize,
  pageData,
  loading,
  error,
  selectedKey,
  onPage,
  onSelect,
  onPush,
}: {
  searchInput: string;
  onSearchInput: (value: string) => void;
  search: string;
  searchInputRef?: RefObject<HTMLInputElement | null>;
  toolFailed: boolean;
  onToolFailed: (value: boolean) => void;
  sortBy?: CatalogSortKey;
  sortDir?: SortDir;
  sortExplicit?: boolean;
  onSort?: (column: CatalogSortKey) => void;
  indexProgress?: ConversationIndexProgressDto | null;
  indexProgressVisible?: boolean;
  indexEtaSeconds?: number | null;
  page: number;
  pageSize: number;
  pageData: ConversationPage;
  loading: boolean;
  error: string | null;
  selectedKey: string | null;
  onPage: (page: number) => void;
  onSelect: (session: ConversationSessionRow) => void;
  onPush: () => void;
}) {
  const basis = useTokenDisplayBasis();
  const { rows, total } = pageData;
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const activeItemRef = useRef<HTMLButtonElement | null>(null);
  const indexIncomplete = conversationIndexIncomplete(indexProgress);
  const indexRatio =
    indexProgress && indexProgress.total > 0
      ? Math.min(100, Math.round((indexProgress.indexed / indexProgress.total) * 100))
      : 0;

  useEffect(() => {
    if (!selectedKey) {
      return;
    }
    activeItemRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [selectedKey]);

  return (
    <aside className="panel conversation-split-master" aria-label={t("本地会话目录")}>
      <div className="conversation-split-search-bar">
        <div className="conversation-split-search-row">
          <label className="search-field conversation-split-search">
            <Icon name="search" size={13} />
            <input
              ref={searchInputRef}
              type="search"
              value={searchInput}
              onChange={(event) => onSearchInput(event.target.value)}
              placeholder={t("搜索标题、正文、来源、项目、模型、ID 或时间")}
              aria-label={t("搜索对话记录")}
            />
            {searchInput ? (
              <button
                type="button"
                className="conversation-split-clear"
                aria-label={t("清空搜索词")}
                title={t("清空搜索词")}
                onClick={() => onSearchInput("")}
              >
                <Icon name="close" size={11} />
              </button>
            ) : (
              <kbd className="conversation-split-kbd" aria-hidden="true">
                /
              </kbd>
            )}
          </label>
          <Button size="sm" className="conversation-split-push" onClick={onPush}>
            {t("推送")}
          </Button>
        </div>
        <div className="conversation-split-subbar">
          {onSort ? (
            <div className="conversation-split-sort" role="group" aria-label={t("排序方式")}>
              {SPLIT_SORT_OPTIONS.map((option) => {
                const active =
                  option.value === sortBy && (sortExplicit || option.value === "ended_at");
                return (
                  <button
                    key={option.value}
                    type="button"
                    aria-pressed={active}
                    className={
                      active ? "conversation-split-chip is-active" : "conversation-split-chip"
                    }
                    onClick={() => onSort(option.value)}
                  >
                    <span>{option.value === "tokens" ? "Token" : t(option.label)}</span>
                    {active && sortExplicit ? (
                      <span className="conversation-split-dir" aria-hidden="true">
                        {sortDir === "asc" ? "↑" : "↓"}
                      </span>
                    ) : null}
                  </button>
                );
              })}
            </div>
          ) : null}
          <button
            type="button"
            aria-pressed={toolFailed}
            className={
              toolFailed
                ? "conversation-split-chip is-warn is-active"
                : "conversation-split-chip"
            }
            onClick={() => onToolFailed(!toolFailed)}
          >
            {t("工具失败")}
          </button>
          <span className="muted conversation-split-count">
            {total}
            {loading ? <Spinner size={11} /> : null}
          </span>
        </div>
      </div>

      {indexProgressVisible && indexProgress && indexIncomplete ? (
        <div className="conversation-split-index-bar" role="status">
          <div className="conversation-split-index-copy">
            <span>
              {t("索引补建 {v0}/{v1}", {
                v0: indexProgress.indexed,
                v1: indexProgress.total,
              })}
            </span>
            {indexEtaSeconds !== null ? (
              <span className="muted">{formatEtaRemaining(indexEtaSeconds)}</span>
            ) : null}
          </div>
          <span className="conversation-split-index-track" aria-hidden="true">
            <i style={{ width: `${indexRatio}%` }} />
          </span>
        </div>
      ) : null}

      <div className="conversation-master-list" role="listbox" aria-label={t("本地会话目录")}>
        {error && rows.length === 0 ? (
          <EmptyState
            compact
            icon="alertTriangle"
            tone="warn"
            title={t("无法加载对话目录")}
            hint={error}
          />
        ) : rows.length === 0 ? (
          <EmptyState
            compact
            icon="chat"
            title={loading ? t("正在加载对话目录…") : t("暂无会话")}
          />
        ) : (
          rows.map((row) => {
            const key = conversationKey(row);
            const active = key === selectedKey;
            const tokens = displayedTokens(row, basis);
            const hasSummary = conversationWorkNotesSummaries(row).length > 0;
            const project = row.canonical_project?.trim() || row.project;
            return (
              <button
                key={key}
                ref={active ? activeItemRef : undefined}
                type="button"
                role="option"
                aria-selected={active}
                className={
                  active ? "conversation-master-item is-active" : "conversation-master-item"
                }
                onClick={() => onSelect(row)}
              >
                <div className="conversation-master-top">
                  <SourceIcon source={row.source} size={15} />
                  <strong className="conversation-master-title">
                    {row.title || row.session_id}
                  </strong>
                  <time className="conversation-master-time">{relativeTime(row.ended_at)}</time>
                </div>
                <div className="conversation-master-meta">
                  <span className="conversation-master-project">{projectLabel(project)}</span>
                  {row.model ? <span className="conversation-master-model">{row.model}</span> : null}
                </div>
                <div className="conversation-master-foot">
                  <span className="conversation-master-num">{formatCompact(tokens)}</span>
                  {row.cost != null ? (
                    <span className="conversation-master-cost">
                      {formatUsd(row.cost, row.unpriced)}
                    </span>
                  ) : null}
                  {row.branch_count ? (
                    <span className="conversation-master-tag is-branch">
                      {t("{v0} 个分支", { v0: row.branch_count })}
                    </span>
                  ) : null}
                  {row.subagent_count ? (
                    <span className="conversation-master-tag">
                      {t("{v0} 个子代理", { v0: row.subagent_count })}
                    </span>
                  ) : null}
                  {hasSummary ? (
                    <span className="conversation-master-tag is-summary" title={t("工作纪要摘要")}>
                      <Icon name="notes" size={10} />
                      {t("工作纪要")}
                    </span>
                  ) : null}
                  {row.generated_by_work_notes ? (
                    <span className="conversation-status status-generated">{t("码表生成")}</span>
                  ) : null}
                  {!row.file_available ? (
                    <span className="conversation-master-warn" title={t("原始文件不可用")}>
                      <Icon name="alertTriangle" size={12} />
                    </span>
                  ) : null}
                </div>
                {search && row.match_snippet ? (
                  <p className="conversation-match-snippet">
                    <HighlightedSnippet text={row.match_snippet} query={search} />
                  </p>
                ) : null}
              </button>
            );
          })
        )}
      </div>

      <div className="conversation-split-pager">
        <Pagination page={page} pageCount={pageCount} totalCount={total} onPageChange={onPage} />
        <p className="conversation-split-shortcuts" aria-hidden="true">
          <span>J/K</span>
          <span>/</span>
          <span>[</span>
          <span>Z</span>
        </p>
      </div>
    </aside>
  );
}
