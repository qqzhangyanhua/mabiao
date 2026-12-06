import { Fragment, useState } from "react";
import type {
  CatalogSortKey,
  ConversationSessionRow,
  SessionTrashEligibility,
  SessionTrashTargetRef,
} from "../types";
import type { ConversationCatalogProps } from "./type";
import {
  CATALOG_PAGE_SIZE,
  conversationCatalogEmptyCopy,
  conversationCatalogItems,
  conversationIndexIncomplete,
} from "../lib/conversationCatalogItems";
import {
  groupCatalogRowsByProject,
  isProjectGroupExpanded,
  type CatalogViewMode,
  type ConversationProjectGroup,
} from "../lib/conversationCatalogGrouping";
import { claudeRelocateCandidatesFromRows } from "../lib/claudeRelocate";
import { CATALOG_EXPORT_HEADERS } from "../lib/conversationCatalogExport";
import { isDefaultCatalogSort } from "../lib/conversationCatalogSort";
import { formatEtaRemaining } from "../lib/progressEta";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { rowTrashEligibility, sessionTrashKey } from "../lib/sessionTrash";
import { Icon } from "../icons";
import {
  CatalogSortableHead,
  ConversationCatalogRow,
  ConversationProjectGroupRow,
} from "./ConversationCatalogRow";
import { ConversationTrashToolbar } from "./ConversationTrashToolbar";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { LoadingOverlay } from "./LoadingOverlay";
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

const FAILURE_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "failed", label: "工具失败" },
] as const;

const VIEW_MODE_OPTIONS = [
  { value: "list", label: "列表" },
  { value: "grouped", label: "按项目分组" },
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
  viewMode: controlledViewMode,
  onViewModeChange,
  pageSize = CATALOG_PAGE_SIZE,
  onSort,
  loadExportRows,
  onToolNames,
  onToolFailed,
  onPush,
  onOpen,
  onSummarize,
  onViewSummary,
  sources,
  trash,
  relocateNotice,
  onRelocateCandidates,
}: ConversationCatalogProps) {
  const [localViewMode, setLocalViewMode] = useState<CatalogViewMode>("list");
  const viewMode = controlledViewMode ?? localViewMode;
  const setViewMode = onViewModeChange ?? setLocalViewMode;
  const [manualOverrides, setManualOverrides] = useState<Record<string, boolean>>({});
  const [searchGroupState, setSearchGroupState] = useState<{
    query: string;
    overrides: Record<string, boolean>;
  }>({ query: "", overrides: {} });
  const activeSearchOverrides = searchGroupState.query === search ? searchGroupState.overrides : {};
  const basis = useTokenDisplayBasis();
  const { rows, total } = pageData;
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const maxTotal = Math.max(1, ...rows.map((row) => displayedTokens(row, basis)));
  const searching = search.length > 0;
  const indexIncomplete = conversationIndexIncomplete(indexProgress);
  const selectionMode = trash?.selectionMode ?? false;
  const disabledReasons = trash?.disabledSourceReasons ?? {};
  const inspectedMap = trash?.inspectedByKey ?? new Map<string, SessionTrashEligibility>();
  const activeSelection = trash?.selectedMap ?? new Map<string, SessionTrashTargetRef>();
  const columnCount = selectionMode ? 12 : 11;
  const pageEligibleRows = rows.filter(
    (row) => rowTrashEligibility(row, disabledReasons, inspectedMap).eligible,
  );
  const allPageSelected =
    pageEligibleRows.length > 0 &&
    pageEligibleRows.every((row) => activeSelection.has(sessionTrashKey(row)));
  const catalogItems = conversationCatalogItems(
    rows,
    searching,
    !sortExplicit && isDefaultCatalogSort(sortBy, sortDir),
  );
  const projectGroups = viewMode === "grouped" ? groupCatalogRowsByProject(rows) : [];
  const claudeRelocateCandidates = onRelocateCandidates ? claudeRelocateCandidatesFromRows(rows) : [];
  const emptyCopy = conversationCatalogEmptyCopy({
    searching,
    query: search,
    indexIncomplete,
    sources,
  });

  function toggleProjectGroup(group: ConversationProjectGroup) {
    const next = !isProjectGroupExpanded(group, searching, manualOverrides, activeSearchOverrides);
    if (searching) {
      setSearchGroupState({ query: search, overrides: { ...activeSearchOverrides, [group.key]: next } });
    } else {
      setManualOverrides((current) => ({ ...current, [group.key]: next }));
    }
  }

  function renderSessionRow(row: ConversationSessionRow) {
    const eligibility = rowTrashEligibility(row, disabledReasons, inspectedMap);
    return (
      <ConversationCatalogRow
        key={`${row.source}-${row.session_id}`}
        row={row}
        maxTotal={maxTotal}
        searching={searching}
        highlightQuery={search}
        selectionMode={selectionMode}
        selected={activeSelection.has(sessionTrashKey(row))}
        trashEligible={eligibility.eligible}
        trashDisabledReason={eligibility.reason}
        onToggleSelect={trash?.onToggleSelectRow}
        onOpen={onOpen}
        onSummarize={onSummarize}
        onViewSummary={onViewSummary}
      />
    );
  }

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
            ariaLabel={t("目录视图模式")}
            value={viewMode}
            options={VIEW_MODE_OPTIONS}
            onChange={setViewMode}
          />
          <Segmented
            ariaLabel={t("工具失败")}
            value={toolFailed ? "failed" : "all"}
            options={FAILURE_OPTIONS}
            onChange={(value) => onToolFailed(value === "failed")}
          />
        </div>
        <div className="conversation-catalog-actions">
          {trash ? (
            <>
              <Button
                size="sm"
                variant={selectionMode ? "accent" : "ghost"}
                onClick={trash.onToggleSelectionMode}
              >
                {selectionMode ? t("退出多选") : t("批量清理")}
              </Button>
              <Button size="sm" className="conversation-trash-entry" onClick={trash.onOpenTrash}>
                <Icon name="trash" size={14} />
                <span>{t("回收站")}</span>
                {trash.trashCount > 0 ? (
                  <span className="conversation-trash-badge">{trash.trashCount}</span>
                ) : null}
              </Button>
            </>
          ) : null}
          {onRelocateCandidates && claudeRelocateCandidates.length > 0 ? (
            <Button size="sm" onClick={() => onRelocateCandidates(claudeRelocateCandidates)}>
              {t("迁移项目会话")}
            </Button>
          ) : null}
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
      {trash && selectionMode ? (
        <ConversationTrashToolbar
          selectedCount={activeSelection.size}
          quickSelectBusy={trash.quickSelectBusy}
          quickSelectNotice={trash.quickSelectNotice}
          onQuickSelect={trash.onQuickSelectLowToken}
          onTogglePage={trash.onToggleSelectPage}
          onClear={trash.onClearSelection}
          onPreviewMove={trash.onPreviewMoveToTrash}
          onExit={trash.onToggleSelectionMode}
        />
      ) : null}
      {trash?.catalogNotice ? (
        <p className="session-trash-banner is-success" role="status">
          {trash.catalogNotice}
        </p>
      ) : null}
      {relocateNotice ? (
        <p className="session-trash-banner is-success" role="status">
          {relocateNotice}
        </p>
      ) : null}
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
                {selectionMode ? (
                  <th className="conversation-trash-check-col">
                    <input
                      type="checkbox"
                      checked={allPageSelected}
                      disabled={pageEligibleRows.length === 0}
                      aria-label={t("全选本页可清理会话")}
                      onChange={() => trash?.onToggleSelectPage()}
                    />
                  </th>
                ) : null}
                <th>{t("标题")}</th>
                <th>{t("来源")}</th>
                <th>{t("项目")}</th>
                <th>{t("模型")}</th>
                {SORT_COLUMNS.map((column) => (
                  <CatalogSortableHead
                    key={column.column}
                    {...column}
                    sortBy={sortBy}
                    sortDir={sortDir}
                    sortExplicit={sortExplicit}
                    onSort={onSort}
                  />
                ))}
                <CatalogSortableHead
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
              {viewMode === "grouped"
                ? projectGroups.map((group) => {
                    const expanded = isProjectGroupExpanded(
                      group,
                      searching,
                      manualOverrides,
                      activeSearchOverrides,
                    );
                    return (
                      <Fragment key={group.key}>
                        <ConversationProjectGroupRow
                          group={group}
                          expanded={expanded}
                          colSpan={columnCount}
                          onToggle={toggleProjectGroup}
                          onRelocateProject={
                            onRelocateCandidates
                              ? (targetGroup) =>
                                  onRelocateCandidates(claudeRelocateCandidatesFromRows(targetGroup.rows))
                              : undefined
                          }
                        />
                        {expanded ? group.rows.map(renderSessionRow) : null}
                      </Fragment>
                    );
                  })
                : catalogItems.map((item) =>
                    item.type === "heading" ? (
                      <tr key={`heading-${item.field}`} className="conversation-catalog-group-row">
                        <td colSpan={columnCount}>
                          {item.field === "title" ? t("标题命中") : t("正文命中")}
                        </td>
                      </tr>
                    ) : (
                      renderSessionRow(item.row)
                    ),
                  )}
              {rows.length === 0 ? (
                <tr>
                  <td colSpan={columnCount} className="analytics-empty">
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
