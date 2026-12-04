import { invoke } from "@tauri-apps/api/core";
import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import {
  formatCacheHitRate,
  formatCompact,
  formatTokens,
  projectLabel,
  relativeTime,
} from "../lib/format";
import {
  LOW_CACHE_HIT_LIMIT,
  lowCacheHitEmptyHint,
  lowCacheHitEmptyTitle,
} from "../lib/lowCacheHit";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import type { Filter, LowCacheHitSessionRow, LowCacheHitSessionsDto } from "../types";
import { EmptyState } from "./EmptyState";
import { LoadingOverlay } from "./LoadingOverlay";
import { ResponseTimingCells, ResponseTimingHeaders, SessionIdCell } from "./SessionTableParts";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";

const emptyDto: LowCacheHitSessionsDto = {
  source: "",
  computable: false,
  rows: [],
};

export function LowCacheHitSessions({
  titleId,
  bodyRef,
  headerActions,
  filter,
  source,
  application,
  revision,
  onOpenConversation,
  onError,
}: {
  titleId?: string;
  bodyRef?: RefObject<HTMLDivElement | null>;
  headerActions?: ReactNode;
  filter: Filter;
  source: string | null;
  application: string | null;
  revision: string;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const filterKey = JSON.stringify(filter);
  const requestKey = `${filterKey}\n${source ?? ""}\n${revision}`;
  const [seenKey, setSeenKey] = useState(requestKey);
  const [data, setData] = useState<LowCacheHitSessionsDto>(emptyDto);
  const [loading, setLoading] = useState(Boolean(source));
  const generationRef = useRef(0);

  if (seenKey !== requestKey) {
    setSeenKey(requestKey);
    setData(emptyDto);
    setLoading(Boolean(source));
  }

  useEffect(() => {
    if (!source) {
      generationRef.current += 1;
      return;
    }
    const generation = ++generationRef.current;
    invoke<LowCacheHitSessionsDto>("get_low_cache_hit_sessions", {
      filter,
      source,
      limit: LOW_CACHE_HIT_LIMIT,
    })
      .then((next) => {
        if (generation === generationRef.current) {
          setData(next);
        }
      })
      .catch((error: unknown) => {
        if (generation === generationRef.current) {
          onError?.(error);
        }
      })
      .finally(() => {
        if (generation === generationRef.current) {
          setLoading(false);
        }
      });
    return () => {
      generationRef.current += 1;
    };
  }, [filterKey, source, revision, onError, filter]);

  const rows = source && data.source === source ? data.rows : [];
  const computable = Boolean(source) && data.source === source && data.computable;
  const emptyTitle = lowCacheHitEmptyTitle(source, computable);
  const emptyHint = lowCacheHitEmptyHint(source, computable);
  const label = application ?? source;

  return (
    <section className="side-drawer-content" aria-busy={loading}>
      <header className="side-drawer-head">
        <div className="side-drawer-head-top">
          <h2 id={titleId}>{label ? t("{v0} · 低缓存命中会话", { v0: label }) : t("低缓存命中会话")}</h2>
          {headerActions}
        </div>
        <div className="side-drawer-head-meta">
          <p className="panel-note">
            {source
              ? t("{v0} 当前筛选范围内命中率最低的 {v1} 条。点行打开对话记录。只在同一来源内比较。", { v0: label ?? "", v1: LOW_CACHE_HIT_LIMIT })
              : t("点上来源效率明细的一行，列出该来源命中率最低的会话。")}
          </p>
          {computable && !loading ? (
            <span className="side-drawer-summary muted">{t("共")} {formatTokens(rows.length)} {t("条")}</span>
          ) : null}
        </div>
      </header>
      <div ref={bodyRef} className="side-drawer-body">
        <LoadingOverlay
          active={loading && rows.length > 0}
          className="table-scroll session-metric-table"
        >
          <table>
            <thead>
              <tr>
                <th>{t("会话")}</th>
                <th>{t("项目")}</th>
                <th>{t("模型")}</th>
                <th>{t("缓存命中率")}</th>
                <th>{t("总 Token")}</th>
                <ResponseTimingHeaders averaged />
                <th className="session-metric-range">{t("最近活动")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <LowCacheHitRow
                  key={`${row.source}-${row.session_id}`}
                  row={row}
                  onOpenConversation={onOpenConversation}
                />
              ))}
              {rows.length === 0 ? (
                <tr>
                  <td colSpan={8} className="analytics-empty">
                    {loading && source ? (
                      <EmptyState icon="sessions" title={t("正在读取低命中会话…")} />
                    ) : (
                      <EmptyState icon="sessions" title={emptyTitle} hint={emptyHint} />
                    )}
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </LoadingOverlay>
      </div>
    </section>
  );
}

function LowCacheHitRow({
  row,
  onOpenConversation,
}: {
  row: LowCacheHitSessionRow;
  onOpenConversation?: (session: { id: string; source: string }) => void;
}) {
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

  return (
    <tr
      className={canOpen ? "clickable" : undefined}
      tabIndex={canOpen ? 0 : undefined}
      title={canOpen ? t(SESSION_ENTRY_COPY.openConversationRowTitle) : undefined}
      aria-label={
        canOpen ? `${t(SESSION_ENTRY_COPY.openConversationRow)}${t("：")}${row.session_id}` : undefined
      }
      onClick={canOpen ? open : undefined}
      onKeyDown={canOpen ? onKeyDown : undefined}
    >
      <td>
        <div className="cell-stack">
          <SessionIdCell sessionId={row.session_id} />
          {canOpen ? <span className="muted">{t(SESSION_ENTRY_COPY.openConversationRow)}</span> : null}
        </div>
      </td>
      <td className="session-metric-clip" title={row.project}>
        {projectLabel(row.project)}
      </td>
      <td>
        {row.model ? <ModelLabel name={row.model} size={14} /> : <span className="muted">—</span>}
      </td>
      <td>{formatCacheHitRate(row.cache_hit_rate)}</td>
      <td>{formatCompact(row.total_tokens)}</td>
      <ResponseTimingCells timing={row} />
      <td className="session-metric-range">{relativeTime(row.ended_at)}</td>
    </tr>
  );
}
