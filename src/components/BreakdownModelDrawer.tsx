import {
  useMemo,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { usePagedIpcQuery } from "../hooks/usePagedIpcQuery";
import { modelScopeFilter } from "../lib/filterChips";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import {
  formatClock,
  formatCompact,
  formatCost,
  formatSpeedQuantilesSummary,
  formatTokens,
  formatTtftQuantilesSummary,
  formatUsd,
  formatUsdAmount,
  projectLabel,
  sourceLabel,
} from "../lib/format";
import { speedDashTitle } from "../lib/speedAbsent";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import type {
  Filter,
  ModelLatencyBenchmark,
  NamedAmount,
  SessionPage,
  SessionRow,
} from "../types";
import { BreakdownCallTable } from "./BreakdownCallTable";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { LoadingOverlay } from "./LoadingOverlay";
import { Pagination } from "./Pagination";
import { ResponseTimingCells, ResponseTimingHeaders } from "./SessionTableParts";
import { SourceLabel } from "./SourceIcon";
import { VendorIcon } from "./VendorIcon";
import { t } from "../i18n/index";
import { displayedShare, displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";

const SESSION_PAGE_SIZE = 10;
const EMPTY_SESSION_PAGE: SessionPage = {
  rows: [],
  total: 0,
  total_tokens: 0,
  last_ended: null,
};

export function BreakdownModelDrawer({
  row,
  latency,
  titleId,
  bodyRef,
  headerActions,
  filter,
  revision,
  onOpenConversation,
  onSetPrice,
  onError,
}: {
  row: NamedAmount;
  latency?: ModelLatencyBenchmark | null;
  titleId: string;
  bodyRef: RefObject<HTMLDivElement | null>;
  headerActions: ReactNode;
  filter: Filter;
  revision: string;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onError?: (error: unknown) => void;
}) {
  const basis = useTokenDisplayBasis();
  const tokens = displayedTokens(row, basis);
  const share = displayedShare(row, basis);
  const scopedFilter = useMemo(() => modelScopeFilter(filter, row.name), [filter, row.name]);
  const resetKey = `${JSON.stringify(scopedFilter)}\n${revision}`;
  const {
    page: sessionPage,
    setPage: setSessionPage,
    data: sessions,
    loading: loadingSessions,
  } = usePagedIpcQuery<SessionPage>({
    command: "get_sessions_page",
    resetKey,
    emptyData: EMPTY_SESSION_PAGE,
    buildArgs: (page) => ({
      filter: scopedFilter,
      page,
      pageSize: SESSION_PAGE_SIZE,
    }),
    onError,
  });

  const pageCount = Math.max(1, Math.ceil(sessions.total / SESSION_PAGE_SIZE));
  const ttftSampleCount = latency?.ttft_ms.sample_count ?? 0;
  const speedSampleCount = latency?.tokens_per_second.sample_count ?? 0;
  const speedSummary = formatSpeedQuantilesSummary(latency?.tokens_per_second);

  return (
    <section className="side-drawer-content" aria-busy={loadingSessions}>
      <header className="side-drawer-head">
        <div className="side-drawer-head-top">
          <div className="provider-drawer-title">
            <VendorIcon name={row.name} size={18} />
            <h2 id={titleId} title={row.name}>
              {row.name}
            </h2>
          </div>
          {headerActions}
        </div>
        <div className="side-drawer-head-meta">
          <p className="panel-note">
            {t("当前筛选范围内该模型的关联会话与调用明细，支持一键导出日报兼容 JSON。")}</p>
          <ExportButton
            filename={row.name}
            headers={[t("模型"), t("占比"), "Token", t("费用"), t("缓存省钱")]}
            rows={[
              [
                row.name,
                `${(row.share * 100).toFixed(1)}%`,
                row.total_tokens,
                row.cost ?? "",
                row.cache_savings_usd ?? "",
              ],
            ]}
            ccusageFilter={scopedFilter}
          />
        </div>
      </header>

      <div ref={bodyRef} className="side-drawer-body provider-drawer-body">
        <section className="provider-drawer-metrics" aria-label={t("模型指标摘要")}>
          <div className="provider-drawer-metric">
            <span>{t("总 Token")}</span>
            <strong title={formatTokens(tokens)}>{formatCompact(tokens)}</strong>
            <small>{t("占比")} {(share * 100).toFixed(1)}%</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("费用")}</span>
            <strong>{formatUsd(row.cost, row.unpriced)}</strong>
            <small className="inline-price-metric-foot">
              <span>{row.unpriced ? t("含未配置单价") : t("已全部计价")}</span>
              {onSetPrice && canInlinePriceModel(row.name) ? (
                <button
                  type="button"
                  className={row.unpriced ? "inline-price-btn is-unpriced" : "inline-price-btn"}
                  onClick={() => onSetPrice({ model: row.name })}
                >
                  {t("设置单价…")}
                </button>
              ) : null}
            </small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("缓存省钱估算")}</span>
            <strong>
              {row.cache_savings_usd != null ? formatUsdAmount(row.cache_savings_usd) : "—"}
            </strong>
            <small>{t("按输入与缓存读差价估算")}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("首字耗时 (P50 / P95 / 均值)")}</span>
            <strong>{formatTtftQuantilesSummary(latency?.ttft_ms)}</strong>
            <small>
              {ttftSampleCount > 0 ? t("有效样本 {v0} 次", { v0: formatTokens(ttftSampleCount) }) : t("暂无有效样本")}
            </small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("出字速度 (P50 / P95 / 均值)")}</span>
            <strong
              title={
                speedSampleCount > 0
                  ? undefined
                  : speedDashTitle(
                      speedSummary,
                      latency?.tokens_per_second.median,
                      latency?.speed_absent_reason,
                    )
              }
            >
              {speedSummary}
            </strong>
            <small>
              {speedSampleCount > 0 ? t("有效样本 {v0} 次", { v0: formatTokens(speedSampleCount) }) : t("暂无有效样本")}
            </small>
          </div>
        </section>

        <section className="provider-drawer-section">
          <div className="provider-drawer-section-head">
            <h3>{t("关联会话")}</h3>
            <span className="muted">{t("共")} {formatTokens(sessions.total)} {t("个会话")}</span>
          </div>
          <LoadingOverlay
            active={loadingSessions && sessions.rows.length > 0}
            className="table-scroll session-metric-table"
          >
            <table>
              <thead>
                <tr>
                  <th>{t("会话")}</th>
                  <th>{t("来源")}</th>
                  <th>{t("项目")}</th>
                  <th>Token</th>
                  <th>{t("费用")}</th>
                  <ResponseTimingHeaders averaged />
                  <th>{t("最近活跃")}</th>
                </tr>
              </thead>
              <tbody>
                {sessions.rows.map((session) => (
                  <ModelSessionRow
                    key={`${session.source}-${session.session_id}`}
                    row={session}
                    onOpenConversation={onOpenConversation}
                  />
                ))}
                {sessions.rows.length === 0 ? (
                  <tr>
                    <td colSpan={8} className="analytics-empty">
                      <EmptyState
                        compact
                        icon="sessions"
                        title={
                          loadingSessions ? t("正在读取关联会话…") : t("该模型在当前筛选下暂无关联会话")
                        }
                      />
                    </td>
                  </tr>
                ) : null}
              </tbody>
            </table>
          </LoadingOverlay>
          <Pagination
            page={sessionPage}
            pageCount={pageCount}
            totalCount={sessions.total}
            onPageChange={setSessionPage}
          />
        </section>

        <BreakdownCallTable
          embedded
          showProviderColumn
          filter={scopedFilter}
          revision={revision}
          onOpenConversation={onOpenConversation}
          onSetPrice={onSetPrice}
          onError={onError}
        />
      </div>
    </section>
  );
}

function ModelSessionRow({
  row,
  onOpenConversation,
}: {
  row: SessionRow;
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
        <span className="mono">{row.session_id}</span>
      </td>
      <td>
        <SourceLabel source={row.source} fallback={sourceLabel(row.source)} size={14} />
      </td>
      <td title={row.project}>{projectLabel(row.project)}</td>
      <td>
        <strong>{formatTokens(displayedTokens(row, basis))}</strong>
      </td>
      <td>
        {formatCost(row.cost, row.unpriced)}
        {row.unpriced ? <span className="muted"> *</span> : null}
      </td>
      <ResponseTimingCells timing={row} />
      <td>{formatClock(row.ended_at)}</td>
    </tr>
  );
}
