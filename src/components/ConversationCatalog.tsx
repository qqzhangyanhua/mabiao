import type {
  CatalogSortKey,
  ConversationIndexProgressDto,
  ConversationPage,
  ConversationSessionRow,
  SortDir,
} from "../types";
import {
  CATALOG_PAGE_SIZE,
  conversationCatalogEmptyCopy,
  conversationCatalogItems,
  conversationIndexIncomplete,
} from "../lib/conversationCatalogItems";
import { CATALOG_EXPORT_HEADERS } from "../lib/conversationCatalogExport";
import { isDefaultCatalogSort } from "../lib/conversationCatalogSort";
import { formatEtaRemaining } from "../lib/progressEta";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { ConversationCatalogRow } from "./ConversationCatalogRow";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { LoadingOverlay } from "./LoadingOverlay";
import { SortArrow } from "./SessionTableParts";
import { Pagination } from "./Pagination";
import { Spinner } from "./Spinner";
import { ToolNameFilter } from "./ToolNameFilter";
import { Button } from "./ui/Button";
import { SearchField } from "./ui/Field";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

const SORT_COLUMNS: { column: CatalogSortKey; label: string; ariaLabel: string; className?: string }[] = [
  { column: "tokens", label: "token", ariaLabel: "按 Token 排序" },
  { column: "cost", label: "费用", ariaLabel: "按费用排序" },
  { column: "speed", label: "速度", ariaLabel: "按出字速度排序", className: "timing-col-head" },
  { column: "ttft", label: "首字", ariaLabel: "按首字耗时排序", className: "timing-col-head" },
];

function SortableHead({
  label,
  column,
  sortBy,
  sortDir,
  ariaLabel,
  className,
  sortExplicit,
  onSort,
}: {
  label: string;
  column: CatalogSortKey;
  sortBy: CatalogSortKey;
  sortDir: SortDir;
  ariaLabel: string;
  className?: string;
  sortExplicit: boolean;
  onSort: (column: CatalogSortKey) => void;
}) {
  const active = sortExplicit && sortBy === column;
  return (
    <th
      className={className}
      aria-sort={active ? (sortDir === "asc" ? "ascending" : "descending") : "none"}
    >
      <button type="button" className="sort-th" aria-label={ariaLabel} onClick={() => onSort(column)}>
        {label}
        <SortArrow active={active} dir={sortDir} />
      </button>
    </th>
  );
}

const FAILURE_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "failed", label: "工具失败" },
] as const;

export function ConversationCatalog({
  searchInput,
  onSearchInput,
  search,
  page,
  onPage,
  pageData,
  loading,
  error,
  indexProgress,
  indexProgressVisible = true,
  indexEtaSeconds = null,
  toolNames,
  toolNameOptions,
  toolFailed,
  sortBy,
  sortDir,
  sortExplicit,
  onSort,
  loadExportRows,
  onToolNames,
  onToolFailed,
  onPush,
  onOpen,
  onSummarize,
  onViewSummary,
  sources,
}: {
  searchInput: string;
  onSearchInput: (value: string) => void;
  search: string;
  page: number;
  onPage: (page: number) => void;
  pageData: ConversationPage;
  loading: boolean;
  error: string | null;
  indexProgress: ConversationIndexProgressDto | null;
  indexProgressVisible?: boolean;
  indexEtaSeconds?: number | null;
  toolNames: string[];
  toolNameOptions: string[];
  toolFailed: boolean;
  sortBy: CatalogSortKey;
  sortDir: SortDir;
  sortExplicit: boolean;
  onSort: (column: CatalogSortKey) => void;
  loadExportRows: () => Promise<(string | number)[][]>;
  onToolNames: (names: string[]) => void;
  onToolFailed: (failed: boolean) => void;
  onPush: () => void;
  onOpen: (row: ConversationSessionRow) => void;
  onSummarize: (row: ConversationSessionRow) => void;
  onViewSummary: (row: ConversationSessionRow) => void;
  sources: string[];
}) {
  const { rows, total } = pageData;
  const pageCount = Math.max(1, Math.ceil(total / CATALOG_PAGE_SIZE));
  const maxTotal = Math.max(1, ...rows.map((row) => row.total_tokens));
  const searching = search.length > 0;
  const indexIncomplete = conversationIndexIncomplete(indexProgress);
  const catalogItems = conversationCatalogItems(
    rows,
    searching,
    !sortExplicit && isDefaultCatalogSort(sortBy, sortDir),
  );
  const emptyCopy = conversationCatalogEmptyCopy({
    searching,
    query: search,
    indexIncomplete,
    sources,
  });

  return (
    <section className="panel conversation-catalog">
      <div className="panel-head conversation-catalog-head">
        <div>
          <h2>{t("本地会话目录")}</h2>
          <p className="panel-note">{t(SESSION_ENTRY_COPY.conversationCatalogNote)}</p>
        </div>
        <div className="conversation-catalog-filters">
          <SearchField
            value={searchInput}
            onChange={onSearchInput}
            placeholder={t("搜索标题、正文、来源、项目、模型、ID 或时间")}
            ariaLabel={t("搜索对话记录")}
          />
          <ToolNameFilter options={toolNameOptions} selected={toolNames} onChange={onToolNames} />
          <Segmented
            ariaLabel={t("工具失败")}
            value={toolFailed ? "failed" : "all"}
            options={FAILURE_OPTIONS}
            onChange={(value) => onToolFailed(value === "failed")}
          />
        </div>
        <div className="conversation-catalog-actions">
          <ExportButton
            label={t("导出目录")}
            filename={t("对话目录")}
            headers={CATALOG_EXPORT_HEADERS.map((header) => t(header))}
            getRows={loadExportRows}
          />
          <Button size="sm" onClick={onPush}>
            {t("推送")}</Button>
          <span className="muted conversation-total">
            {t("共")} {total} {t("条")}{loading ? (
              <span className="inline-loading">
                <Spinner size={12} />
                {t("加载中…")}</span>
            ) : null}
          </span>
        </div>
      </div>
      {indexProgressVisible && indexProgress && indexIncomplete ? (
        <p className="conversation-index-progress" role="status">
          {t("正文索引补建中")} {indexProgress.indexed} / {indexProgress.total}
          {indexEtaSeconds !== null ? ` · ${formatEtaRemaining(indexEtaSeconds)}` : null}
          {searching ? t("。未就绪会话只搜标题，结果可能不全。") : t("。未就绪会话目前只搜标题。")}
        </p>
      ) : null}

      {error && rows.length === 0 ? (
        <div role="alert">
          <EmptyState icon="alertTriangle" tone="warn" title={t("无法加载对话目录")} hint={error} />
        </div>
      ) : (
        <LoadingOverlay
          active={loading && rows.length > 0}
          className="table-scroll conversation-table-scroll"
        >
          <table className="conversation-table">
            <thead>
              <tr>
                <th>{t("标题")}</th>
                <th>{t("来源")}</th>
                <th>{t("项目")}</th>
                <th>{t("模型")}</th>
                {SORT_COLUMNS.map((column) => (
                  <SortableHead
                    key={column.column}
                    {...column}
                    sortBy={sortBy}
                    sortDir={sortDir}
                    sortExplicit={sortExplicit}
                    onSort={onSort}
                  />
                ))}
                <SortableHead
                  label={t("起止")}
                  column="ended_at"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  sortExplicit={sortExplicit}
                  ariaLabel={t("按结束时间排序")}
                  onSort={onSort}
                />
                <th>{t("能力")}</th>
                <th>{t("状态")}</th>
              </tr>
            </thead>
            <tbody>
              {catalogItems.map((item) =>
                item.type === "heading" ? (
                  <tr key={`heading-${item.field}`} className="conversation-catalog-group-row">
                    <td colSpan={11}>{item.field === "title" ? t("标题命中") : t("正文命中")}</td>
                  </tr>
                ) : (
                  <ConversationCatalogRow
                    key={`${item.row.source}-${item.row.session_id}`}
                    row={item.row}
                    maxTotal={maxTotal}
                    searching={searching}
                    highlightQuery={search}
                    onOpen={onOpen}
                    onSummarize={onSummarize}
                    onViewSummary={onViewSummary}
                  />
                ),
              )}
              {rows.length === 0 ? (
                <tr>
                  <td colSpan={11} className="analytics-empty">
                    {loading ? (
                      <EmptyState icon="chat" title={t("正在加载对话目录…")} />
                    ) : (
                      <EmptyState icon="chat" title={emptyCopy.title} hint={t(emptyCopy.hint)} />
                    )}
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </LoadingOverlay>
      )}
      <Pagination page={page} pageCount={pageCount} totalCount={total} onPageChange={onPage} />
    </section>
  );
}
