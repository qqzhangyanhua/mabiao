import { invoke } from "@tauri-apps/api/core";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { formatBucket } from "../lib/chartTheme";
import {
  formatCost,
  formatTokens,
  humanStatus,
  projectLabel,
  relativeTime,
  sourceLabel,
} from "../lib/format";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { trendBucketSessionFilter } from "../lib/trendBucketSessionFilter";
import type { Filter, Grain, SessionPage, SessionRow } from "../types";
import { EmptyState } from "./EmptyState";
import { LoadingOverlay } from "./LoadingOverlay";
import { Pagination } from "./Pagination";
import { ResponseTimingCells, ResponseTimingHeaders, SessionIdCell } from "./SessionTableParts";
import { SourceLabel } from "./SourceIcon";
import { SearchField } from "./ui/Field";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";

const PAGE_SIZE = 20;
const TABLE_COLUMNS = 9;
const emptyPage: SessionPage = { rows: [], total: 0, total_tokens: 0, last_ended: null };

function bucketHeading(grain: Grain, bucket: string): string {
  return grain === "day" ? bucket : formatBucket(bucket);
}

function sessionScopeCopy(
  searching: boolean,
  total: number,
  tokens: number,
): { note: string; summary: string } {
  const counts = t("{v0} 个 · {v1} Token", { v0: formatTokens(total), v1: formatTokens(tokens) });
  const tail = t("按最近活动倒序。Cursor 账号用量不在此列。点行打开对话记录。");
  if (!searching) {
    return { note: t("这是该时段的全部本机会话，{v0}", { v0: tail }), summary: t("本机共 {v0}", { v0: counts }) };
  }
  return {
    note: t("当前匹配 {v0} 个本机会话，{v1} Token。{v2}", { v0: formatTokens(total), v1: formatTokens(tokens), v2: tail }),
    summary: t("本机当前匹配 {v0}", { v0: counts }),
  };
}

export function TrendBucketSessions({
  titleId,
  bodyRef,
  headerActions,
  filter,
  grain,
  bucket,
  revision,
  initialSearch = "",
  initialPage = 1,
  onListState,
  onSettled,
  onOpenConversation,
  onError,
}: {
  titleId?: string;
  bodyRef?: RefObject<HTMLDivElement | null>;
  headerActions?: ReactNode;
  filter: Filter;
  grain: Grain;
  bucket: string | null;
  revision: string;
  initialSearch?: string;
  initialPage?: number;
  onListState?: (state: { search: string; page: number }) => void;
  onSettled?: () => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const basis = useTokenDisplayBasis();
  const sessionQuery = useMemo(
    () => (bucket ? trendBucketSessionFilter(filter, grain, bucket) : null),
    [bucket, filter, grain],
  );
  const resetKey = JSON.stringify({
    bucket,
    revision,
    grain,
    status: sessionQuery?.status ?? "closed",
    filter: sessionQuery?.status === "ready" ? sessionQuery.filter : null,
  });
  const [page, setPage] = useState(initialPage);
  const [search, setSearch] = useState(initialSearch);
  const [seenKey, setSeenKey] = useState(resetKey);
  const requestKey = `${resetKey}\n${page}\n${search}`;
  const [seenRequest, setSeenRequest] = useState(requestKey);
  const [data, setData] = useState<SessionPage>(emptyPage);
  const [loading, setLoading] = useState(sessionQuery?.status === "ready");
  const [error, setError] = useState<string | null>(null);
  const generationRef = useRef(0);

  if (seenKey !== resetKey) {
    setSeenKey(resetKey);
    setSeenRequest(`${resetKey}\n1\n`);
    setPage(1);
    setSearch("");
    setData(emptyPage);
    setError(null);
    setLoading(sessionQuery?.status === "ready");
  } else if (seenRequest !== requestKey) {
    setSeenRequest(requestKey);
    setData(emptyPage);
    setError(null);
    setLoading(sessionQuery?.status === "ready");
  }

  useEffect(() => {
    onListState?.({ search, page });
  }, [onListState, page, search]);

  useEffect(() => {
    if (sessionQuery?.status !== "ready") {
      generationRef.current += 1;
      onSettled?.();
      return;
    }
    const generation = ++generationRef.current;
    const query = sessionQuery.filter;
    const trimmed = search.trim();
    invoke<SessionPage>("get_sessions_page", {
      filter: query,
      page,
      pageSize: PAGE_SIZE,
      ...(trimmed ? { search: trimmed } : {}),
    })
      .then((next) => {
        if (generation !== generationRef.current) {
          return;
        }
        setData(next);
        setLoading(false);
        onSettled?.();
      })
      .catch((caught: unknown) => {
        if (generation !== generationRef.current) {
          return;
        }
        setData(emptyPage);
        setError(humanStatus(caught));
        setLoading(false);
        onError?.(caught);
        onSettled?.();
      });
    return () => {
      generationRef.current += 1;
    };
  }, [onError, onSettled, page, revision, search, sessionQuery]);

  if (!bucket) {
    return null;
  }

  const pageCount = Math.max(1, Math.ceil(data.total / PAGE_SIZE));
  const heading = t("{v0} 的本机会话", { v0: bucketHeading(grain, bucket) });
  const searching = search.trim().length > 0;
  const settled = !loading && !error;
  const scope = sessionScopeCopy(searching, data.total, displayedTokens(data, basis));
  const note =
    searching && !settled
      ? t("按当前搜索匹配本机会话。按最近活动倒序。Cursor 账号用量不在此列。点行打开对话记录。")
      : t(scope.note);
  const emptyTitle = error
    ? t("加载失败")
    : loading
      ? t("正在读取会话…")
      : searching
        ? t("没有匹配的本机会话")
        : t("该时段没有本机会话");
  const emptyHint = error
    ? error
    : loading
      ? undefined
      : searching
        ? t("换个会话、项目、模型、来源或源文件再试。")
        : t("Cursor 账号用量不在此列。");

  return (
    <section className="side-drawer-content" aria-busy={loading}>
      <header className="side-drawer-head">
        <div className="side-drawer-head-top">
          <h2 id={titleId}>{heading}</h2>
          {headerActions}
        </div>
        <div className="side-drawer-head-meta">
          <p className="panel-note">{note}</p>
          {!loading && !error ? (
            <span className="side-drawer-summary muted">{scope.summary}</span>
          ) : null}
        </div>
      </header>
      <div className="side-drawer-search">
        <SearchField
          value={search}
          onChange={(value) => {
            setSearch(value);
            setPage(1);
          }}
          placeholder={t("会话、项目、模型、来源或源文件")}
          ariaLabel={t("搜索本时段会话")}
        />
      </div>
      <div ref={bodyRef} className="trend-session-panel side-drawer-body">
        <LoadingOverlay
          active={loading && data.rows.length > 0}
          className="table-scroll session-metric-table"
        >
          <table>
            <thead>
              <tr>
                <th>{t("会话")}</th>
                <th>{t("来源")}</th>
                <th>{t("项目")}</th>
                <th>{t("模型")}</th>
                <th>Token</th>
                <th>{t("费用")}</th>
                <ResponseTimingHeaders averaged />
                <th className="session-metric-range">{t("最近活动")}</th>
              </tr>
            </thead>
            <tbody>
              {data.rows.map((row) => (
                <TrendSessionRow
                  key={`${row.source}-${row.session_id}`}
                  row={row}
                  onOpenConversation={onOpenConversation}
                />
              ))}
              {data.rows.length === 0 ? (
                <tr>
                  <td colSpan={TABLE_COLUMNS} className="analytics-empty">
                    <EmptyState
                      compact
                      icon={error ? "alertTriangle" : "sessions"}
                      tone={error ? "warn" : "muted"}
                      title={emptyTitle}
                      hint={emptyHint}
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
      </div>
    </section>
  );
}

function TrendSessionRow({
  row,
  onOpenConversation,
}: {
  row: SessionRow;
  onOpenConversation?: (session: { id: string; source: string }) => void;
}) {
  const basis = useTokenDisplayBasis();
  const canOpen = Boolean(row.session_id && onOpenConversation);
  const open = () => {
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
      open();
    }
  };
  const costCell =
    row.total_tokens === 0 && row.cost == null ? "—" : formatCost(row.cost, row.unpriced);

  return (
    <tr
      className={canOpen ? "clickable" : undefined}
      tabIndex={canOpen ? 0 : undefined}
      title={canOpen ? t(SESSION_ENTRY_COPY.openConversationRowTitle) : undefined}
      aria-label={
        canOpen
          ? `${t(SESSION_ENTRY_COPY.openConversationRow)}${t("：")}${sourceLabel(row.source)} ${row.session_id}`
          : undefined
      }
      onClick={canOpen ? open : undefined}
      onKeyDown={canOpen ? onKeyDown : undefined}
    >
      <td>
        <SessionIdCell sessionId={row.session_id} />
      </td>
      <td>
        <SourceLabel source={row.source} size={14} />
      </td>
      <td className="session-metric-clip" title={row.project}>
        {projectLabel(row.project)}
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
      <td className="session-metric-range" title={row.ended_at || row.started_at}>
        {relativeTime(row.ended_at || row.started_at)}
      </td>
    </tr>
  );
}
