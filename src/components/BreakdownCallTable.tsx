import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { toDateValue } from "../lib/calendar";
import {
  filterWithCallRange,
  formatClock,
  formatCompact,
  formatTokens,
  formatUsd,
  projectLabel,
  providerChannel,
  providerChannelKind,
  RESPONSE_TIMING_HEADER_HINT,
  type CallRangePreset,
} from "../lib/format";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import type { Filter, SortDir, UsageCallPage, UsageCallRow } from "../types";
import { EmptyState } from "./EmptyState";
import { LoadingOverlay } from "./LoadingOverlay";
import { Pagination } from "./Pagination";
import { ResponseTimingCells, SortArrow } from "./SessionTableParts";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { SourceLabel } from "./SourceIcon";
import { DatePicker } from "./ui/DatePicker";
import { Segmented } from "./ui/Segmented";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";

const PAGE_SIZE = 20;

const CALL_RANGE_OPTIONS = [
  { value: "follow", label: "跟随筛选" },
  { value: "today", label: "当天" },
  { value: "3", label: "近 3 天" },
  { value: "7", label: "近 7 天" },
  { value: "custom", label: "区间" },
] as const;

type CallSortKey = "time" | "tokens" | "cost" | "speed" | "ttft";

const EMPTY_PAGE: UsageCallPage = { rows: [], total: 0 };

function seedCustomRange(): { from: string; to: string } {
  const today = new Date();
  const start = new Date(today);
  start.setDate(start.getDate() - 6);
  return { from: toDateValue(start), to: toDateValue(today) };
}

function cacheBreakdownTitle(row: UsageCallRow): string | undefined {
  const parts: string[] = [];
  if (row.cache_read_tokens > 0) {
    parts.push(t("缓存读 {v0}", { v0: formatTokens(row.cache_read_tokens) }));
  }
  if (row.cache_creation_tokens > 0) {
    parts.push(t("缓存写 {v0}", { v0: formatTokens(row.cache_creation_tokens) }));
  }
  if (row.reasoning_tokens > 0) {
    parts.push(t("推理 {v0}", { v0: formatTokens(row.reasoning_tokens) }));
  }
  return parts.length > 0 ? parts.join(" · ") : undefined;
}

export function BreakdownCallTable({
  filter,
  revision,
  embedded = false,
  showProviderColumn = false,
  onOpenConversation,
  onSetPrice,
  onError,
}: {
  filter: Filter;
  revision: string;
  embedded?: boolean;
  showProviderColumn?: boolean;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onError?: (error: unknown) => void;
}) {
  const [rangePreset, setRangePreset] = useState<CallRangePreset>("follow");
  const [customFrom, setCustomFrom] = useState("");
  const [customTo, setCustomTo] = useState("");
  const [sortBy, setSortBy] = useState<CallSortKey>("time");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const basis = useTokenDisplayBasis();
  const callFilter = useMemo(
    () => filterWithCallRange(filter, rangePreset, customFrom, customTo),
    [filter, rangePreset, customFrom, customTo],
  );
  const resetKey = `${JSON.stringify(callFilter)}\n${revision}\n${sortBy}:${sortDir}\n${basis}`;
  const [page, setPage] = useState(1);
  const [seenResetKey, setSeenResetKey] = useState(resetKey);
  const requestKey = `${resetKey}\n${page}`;
  const [seenRequestKey, setSeenRequestKey] = useState(requestKey);
  const [data, setData] = useState<UsageCallPage>(EMPTY_PAGE);
  const [loading, setLoading] = useState(true);
  const generationRef = useRef(0);

  if (seenResetKey !== resetKey) {
    setSeenResetKey(resetKey);
    setSeenRequestKey(`${resetKey}\n1`);
    setPage(1);
    setLoading(true);
  } else if (seenRequestKey !== requestKey) {
    setSeenRequestKey(requestKey);
    setLoading(true);
  }

  function selectRange(next: CallRangePreset) {
    if (next === "custom" && (!customFrom || !customTo)) {
      const seeded = seedCustomRange();
      setCustomFrom(seeded.from);
      setCustomTo(seeded.to);
    }
    setRangePreset(next);
  }

  function toggleSort(column: CallSortKey) {
    if (sortBy === column) {
      setSortDir((dir) => (dir === "desc" ? "asc" : "desc"));
    } else {
      setSortBy(column);
      setSortDir(column === "ttft" ? "asc" : "desc");
    }
  }

  useEffect(() => {
    const generation = ++generationRef.current;
    invoke<UsageCallPage>("get_usage_calls_page", {
      filter: callFilter,
      page,
      pageSize: PAGE_SIZE,
      sortBy,
      sortDir,
      tokenBasis: basis,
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
  }, [basis, callFilter, page, sortBy, sortDir, revision, onError]);

  const pageCount = Math.max(1, Math.ceil(data.total / PAGE_SIZE));
  const columnCount = showProviderColumn ? 12 : 11;

  const content = (
    <>
      <div className={embedded ? "provider-drawer-calls-head" : "panel-head"}>
        <div>
          {embedded ? <h3>{t("明细调用")}</h3> : <h2>{t("明细调用")}</h2>}
          <p className="panel-note">
            {t("默认跟随顶部时间范围，也可在此临时切短区间。有会话 ID 的行可点开对应会话。")}</p>
        </div>
        <span className="muted">{t("共")} {formatTokens(data.total)} {t("条")}</span>
      </div>
      <div className="usage-call-range">
        <Segmented
          value={rangePreset}
          options={CALL_RANGE_OPTIONS}
          ariaLabel={t("明细调用日期")}
          onChange={selectRange}
        />
        {rangePreset === "custom" ? (
          <div className="custom-range">
            <DatePicker
              ariaLabel={t("开始日期")}
              value={customFrom}
              max={customTo || undefined}
              onChange={setCustomFrom}
            />
            <span>{t("至")}</span>
            <DatePicker
              ariaLabel={t("结束日期")}
              value={customTo}
              min={customFrom || undefined}
              onChange={setCustomTo}
            />
          </div>
        ) : null}
      </div>
      <LoadingOverlay
        active={loading && data.rows.length > 0}
        className="table-scroll conversation-usage-scroll"
      >
        <table
          className={
            showProviderColumn
              ? "conversation-usage-table usage-call-table has-provider-col"
              : "conversation-usage-table usage-call-table"
          }
        >
          <thead>
            <tr>
              <th>
                <button type="button" className="sort-th" onClick={() => toggleSort("time")}>
                  <span>{t("时间")}</span>
                  <SortArrow active={sortBy === "time"} dir={sortDir} />
                </button>
              </th>
              {showProviderColumn ? <th>{t("接口")}</th> : null}
              <th>{t("来源")}</th>
              <th>{t("模型")}</th>
              <th>{t("项目")}</th>
              <th>{t("输入")}</th>
              <th>{t("输出")}</th>
              <th title={t("缓存读 + 缓存写 Token，悬停数值查看明细")}>{t("缓存")}</th>
              <th>
                <button type="button" className="sort-th" onClick={() => toggleSort("tokens")}>
                  <span>{t("总量")}</span>
                  <SortArrow active={sortBy === "tokens"} dir={sortDir} />
                </button>
              </th>
              <th>
                <button type="button" className="sort-th" onClick={() => toggleSort("cost")}>
                  <span>{t("费用")}</span>
                  <SortArrow active={sortBy === "cost"} dir={sortDir} />
                </button>
              </th>
              <th scope="col" className="timing-col-head" title={t(RESPONSE_TIMING_HEADER_HINT)}>
                <button type="button" className="sort-th" onClick={() => toggleSort("speed")}>
                  <span>{t("速度")}</span>
                  <SortArrow active={sortBy === "speed"} dir={sortDir} />
                </button>
              </th>
              <th scope="col" className="timing-col-head" title={t(RESPONSE_TIMING_HEADER_HINT)}>
                <button type="button" className="sort-th" onClick={() => toggleSort("ttft")}>
                  <span>{t("首字")}</span>
                  <SortArrow active={sortBy === "ttft"} dir={sortDir} />
                </button>
              </th>
            </tr>
          </thead>
          <tbody>
            {data.rows.map((row, index) => (
              <UsageCallRowView
                key={`${row.occurred_at}-${row.source}-${row.session_id}-${index}`}
                row={row}
                showProviderColumn={showProviderColumn}
                onOpenConversation={onOpenConversation}
                onSetPrice={onSetPrice}
              />
            ))}
            {data.rows.length === 0 ? (
              <tr>
                <td colSpan={columnCount} className="analytics-empty">
                  {loading ? (
                    <EmptyState compact={embedded} icon="provider" title={t("正在读取明细调用…")} />
                  ) : (
                    <EmptyState
                      compact={embedded}
                      icon="provider"
                      title={t("当前筛选条件下暂无明细调用")}
                    />
                  )}
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </LoadingOverlay>
      <Pagination page={page} pageCount={pageCount} totalCount={data.total} onPageChange={setPage} />
    </>
  );

  if (embedded) {
    return <div className="provider-drawer-calls">{content}</div>;
  }
  return <div className="panel">{content}</div>;
}

function UsageCallRowView({
  row,
  showProviderColumn,
  onOpenConversation,
  onSetPrice,
}: {
  row: UsageCallRow;
  showProviderColumn: boolean;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
}) {
  const basis = useTokenDisplayBasis();
  const canOpen = Boolean(row.session_id && onOpenConversation);
  const open = () => {
    if (canOpen) {
      onOpenConversation?.({ id: row.session_id, source: row.source });
    }
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (!canOpen || event.target !== event.currentTarget) {
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      open();
    }
  };

  const cacheTotal = row.cache_read_tokens + row.cache_creation_tokens;
  const cacheTitle = cacheBreakdownTitle(row);
  const providerDisplay = row.provider || t("（未标注）");
  const channelKind = providerChannelKind(row.provider);

  return (
    <tr
      className={canOpen ? "clickable" : undefined}
      tabIndex={canOpen ? 0 : undefined}
      onClick={canOpen ? open : undefined}
      onKeyDown={canOpen ? onKeyDown : undefined}
      title={canOpen ? t("打开对应会话") : undefined}
    >
      <td>{formatClock(row.occurred_at)}</td>
      {showProviderColumn ? (
        <td>
          <span className="provider-call-cell">
            <span>{providerDisplay}</span>
            <span className={`channel-badge ${channelKind}`}>{providerChannel(row.provider)}</span>
          </span>
        </td>
      ) : null}
      <td>
        <SourceLabel source={row.source} size={14} />
      </td>
      <td>
        <ModelLabel name={row.model} provider={row.provider} size={14} />
      </td>
      <td title={row.project}>{projectLabel(row.project) || "—"}</td>
      <td title={formatTokens(row.input_tokens)}>{formatCompact(row.input_tokens)}</td>
      <td title={formatTokens(row.output_tokens)}>{formatCompact(row.output_tokens)}</td>
      <td className={cacheTotal > 0 ? undefined : "muted"} title={cacheTitle}>
        {cacheTotal > 0 ? formatCompact(cacheTotal) : "—"}
      </td>
      <td title={formatTokens(displayedTokens(row, basis))}>
        <strong>{formatCompact(displayedTokens(row, basis))}</strong>
      </td>
      <td>
        {row.unpriced && onSetPrice && canInlinePriceModel(row.model) ? (
          <span className="breakdown-cost-cell">
            <span>
              {formatUsd(row.cost, row.unpriced)}
              {t(" · 单价未配置")}
            </span>
            <button
              type="button"
              className="inline-price-btn is-unpriced"
              onClick={(event) => {
                event.stopPropagation();
                onSetPrice({ model: row.model, provider: row.provider || null });
              }}
            >
              {t("设置单价…")}
            </button>
          </span>
        ) : (
          <>
            {formatUsd(row.cost, row.unpriced)}
            {row.unpriced ? t(" · 单价未配置") : ""}
          </>
        )}
      </td>
      <ResponseTimingCells timing={row} />
    </tr>
  );
}
