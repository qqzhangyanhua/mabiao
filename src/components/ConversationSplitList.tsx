import type { RefObject } from "react";
import { Icon } from "../icons";
import { conversationKey } from "../lib/conversationCache";
import { formatCompact, formatUsd, projectLabel, relativeTime } from "../lib/format";
import { HighlightedSnippet } from "../lib/highlightMatch";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import type { ConversationPage, ConversationSessionRow } from "../types";
import { EmptyState } from "./EmptyState";
import { Pagination } from "./Pagination";
import { SourceIcon } from "./SourceIcon";
import { Spinner } from "./Spinner";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

const FAILURE_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "failed", label: "工具失败" },
] as const;

export function ConversationSplitList({
  searchInput,
  onSearchInput,
  search,
  searchInputRef,
  toolFailed,
  onToolFailed,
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

  return (
    <aside className="panel conversation-split-master" aria-label={t("本地会话目录")}>
      <div className="conversation-split-search-bar">
        <label className="search-field conversation-split-search">
          <Icon name="search" size={14} />
          <input
            ref={searchInputRef}
            type="search"
            value={searchInput}
            onChange={(event) => onSearchInput(event.target.value)}
            placeholder={t("搜索标题、正文、来源、项目、模型、ID 或时间")}
            aria-label={t("搜索对话记录")}
          />
        </label>
        <div className="conversation-split-subbar">
          <Segmented
            ariaLabel={t("工具失败")}
            value={toolFailed ? "failed" : "all"}
            options={FAILURE_OPTIONS}
            onChange={(value) => onToolFailed(value === "failed")}
          />
          <Button size="sm" onClick={onPush}>
            {t("推送")}
          </Button>
          <span className="muted conversation-split-count">
            {total}
            {loading ? <Spinner size={11} /> : null}
          </span>
        </div>
      </div>

      <div className="conversation-master-list" role="listbox" aria-label={t("本地会话目录")}>
        {error && rows.length === 0 ? (
          <EmptyState compact icon="alertTriangle" tone="warn" title={t("无法加载对话目录")} hint={error} />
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
            return (
              <button
                key={key}
                type="button"
                role="option"
                aria-selected={active}
                className={active ? "conversation-master-item is-active" : "conversation-master-item"}
                onClick={() => onSelect(row)}
              >
                <div className="conversation-master-top">
                  <SourceIcon source={row.source} size={15} />
                  <strong className="conversation-master-title">{row.title || row.session_id}</strong>
                  <time className="conversation-master-time">{relativeTime(row.ended_at)}</time>
                </div>
                <div className="conversation-master-meta">
                  <span className="conversation-master-project">{projectLabel(row.project)}</span>
                  {row.model ? <span className="conversation-master-model">{row.model}</span> : null}
                </div>
                <div className="conversation-master-foot">
                  <span className="conversation-master-num">{formatCompact(tokens)}</span>
                  {row.cost != null ? (
                    <span className="conversation-master-cost">{formatUsd(row.cost, row.unpriced)}</span>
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
      </div>
    </aside>
  );
}
