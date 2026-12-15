import {
  useMemo,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { usePagedIpcQuery } from "../hooks/usePagedIpcQuery";
import { CATALOG_PAGE_SIZE } from "../lib/conversationCatalogItems";
import {
  conversationQueryFromFilter,
  conversationRangeLabel,
  conversationRangeTitle,
  conversationSourceLabel,
} from "../lib/conversationDisplay";
import { canExpandProjectSessions, rawProjectName } from "../lib/filterChips";
import { formatCost, formatTokens, projectLabel } from "../lib/format";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import type { ConversationPage, ConversationSessionRow, Filter } from "../types";
import { EmptyState } from "./EmptyState";
import { LoadingOverlay } from "./LoadingOverlay";
import { Pagination } from "./Pagination";
import { ResponseTimingCells, ResponseTimingHeaders } from "./SessionTableParts";
import { SourceLabel } from "./SourceIcon";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";

const emptyPage: ConversationPage = { rows: [], total: 0 };

export function BreakdownProjectSessions({
  titleId,
  bodyRef,
  headerActions,
  filter,
  project,
  revision,
  onOpenConversation,
  onError,
}: {
  titleId?: string;
  bodyRef?: RefObject<HTMLDivElement | null>;
  headerActions?: ReactNode;
  filter: Filter;
  project: string;
  revision: string;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const expandable = canExpandProjectSessions(project);
  const query = useMemo(
    () =>
      expandable
        ? conversationQueryFromFilter(filter, {
            projects: [rawProjectName(project)],
            page_size: CATALOG_PAGE_SIZE,
          })
        : null,
    [expandable, filter, project],
  );
  const resetKey = `${JSON.stringify(query)}\n${revision}`;
  const { page, setPage, data, loading } = usePagedIpcQuery<ConversationPage>({
    command: "get_conversation_sessions_page",
    resetKey,
    enabled: Boolean(query),
    emptyData: emptyPage,
    buildArgs: (currentPage) => ({
      query: { ...query, page: currentPage },
    }),
    onError,
  });

  const pageCount = Math.max(1, Math.ceil(data.total / CATALOG_PAGE_SIZE));
  const note = expandable
    ? t("当前筛选范围内的项目对话记录，与对话记录同一目录，按最近活动排序。点行打开对话记录。")
    : t("Cursor 账号用量无项目路径，不能下钻到本机对话记录。");

  return (
    <section className="side-drawer-content" aria-busy={loading}>
      <header className="side-drawer-head">
        <div className="side-drawer-head-top">
          <h2 id={titleId} title={project}>
            {projectLabel(project)} {t("的会话")}</h2>
          {headerActions}
        </div>
        <div className="side-drawer-head-meta">
          <p className="panel-note">{note}</p>
          {expandable && !loading ? (
            <span className="side-drawer-summary muted">{t("共")} {formatTokens(data.total)} {t("个会话")}</span>
          ) : null}
        </div>
      </header>
      <div ref={bodyRef} className="side-drawer-body">
        {!expandable ? (
          <EmptyState
            compact
            icon="cursor"
            title={t("该行没有本机会话")}
            hint={t("账号用量事件对不上本机 cwd，请到 Cursor 账号用量查看。")}
          />
        ) : (
          <>
            <LoadingOverlay
              active={loading && data.rows.length > 0}
              className="table-scroll session-metric-table"
            >
              <table>
                <thead>
                  <tr>
                    <th>{t("会话")}</th>
                    <th>{t("来源")}</th>
                    <th>{t("模型")}</th>
                    <th>Token</th>
                    <th>{t("费用")}</th>
                    <ResponseTimingHeaders averaged />
                    <th className="session-metric-range">{t("时间")}</th>
                  </tr>
                </thead>
                <tbody>
                  {data.rows.map((row) => (
                    <ProjectSessionRow
                      key={`${row.source}-${row.session_id}`}
                      row={row}
                      onOpenConversation={onOpenConversation}
                    />
                  ))}
                  {data.rows.length === 0 ? (
                    <tr>
                      <td colSpan={8} className="analytics-empty">
                        <EmptyState
                          compact
                          icon="sessions"
                          title={loading ? t("正在读取项目会话…") : t("该项目在当前筛选下没有对话记录")}
                        />
                      </td>
                    </tr>
                  ) : null}
                </tbody>
              </table>
            </LoadingOverlay>
            <Pagination
              page={page}
              pageCount={pageCount}
              totalCount={data.total}
              onPageChange={setPage}
            />
          </>
        )}
      </div>
    </section>
  );
}

function ProjectSessionRow({
  row,
  onOpenConversation,
}: {
  row: ConversationSessionRow;
  onOpenConversation?: (session: { id: string; source: string }) => void;
}) {
  const basis = useTokenDisplayBasis();
  const canOpen = Boolean(row.session_id && onOpenConversation);
  const open = (event: MouseEvent<HTMLTableRowElement> | KeyboardEvent<HTMLTableRowElement>) => {
    event.stopPropagation();
    if (canOpen) {
      onOpenConversation?.({ id: row.session_id, source: row.source });
    }
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (!canOpen) {
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      open(event);
    }
  };
  const costCell =
    row.total_tokens === 0 && row.cost == null ? "—" : formatCost(row.cost, row.unpriced);

  return (
    <tr
      className={canOpen ? "clickable" : undefined}
      tabIndex={canOpen ? 0 : undefined}
      title={canOpen ? t(SESSION_ENTRY_COPY.openConversationRowTitle) : undefined}
      aria-label={canOpen ? `${t(SESSION_ENTRY_COPY.openConversationRow)}${t("：")}${row.title}` : undefined}
      onClick={canOpen ? open : undefined}
      onKeyDown={canOpen ? onKeyDown : undefined}
    >
      <td title={row.title}>
        <div className="conversation-title-cell">
          <strong>{row.title || row.session_id}</strong>
          <span className="mono">{row.session_id}</span>
        </div>
      </td>
      <td>
        <SourceLabel source={row.source} fallback={conversationSourceLabel(row.source)} size={14} />
      </td>
      <td>
        {row.model ? (
          <ModelLabel name={row.model} size={14} />
        ) : (
          <span className="muted">{t("未标注")}</span>
        )}
      </td>
      <td>
        <strong>{formatTokens(displayedTokens(row, basis))}</strong>
      </td>
      <td>
        {costCell}
        {row.unpriced && (row.total_tokens > 0 || row.cost != null) ? (
          <span className="muted"> *</span>
        ) : null}
      </td>
      <ResponseTimingCells timing={row} />
      <td className="session-metric-range" title={conversationRangeTitle(row) || undefined}>
        {conversationRangeLabel(row)}
      </td>
    </tr>
  );
}
