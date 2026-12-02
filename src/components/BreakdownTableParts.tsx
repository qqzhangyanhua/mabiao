import type { KeyboardEvent, RefObject } from "react";
import { Icon } from "../icons";
import type { BreakdownSortKey } from "../lib/breakdownTable";
import { canExpandProjectSessions } from "../lib/filterChips";
import {
  formatCost,
  formatSpeedQuantilesSummary,
  formatTokens,
  formatTtftQuantilesSummary,
  formatUsdAmount,
  projectLabel,
  RESPONSE_TIMING_HEADER_HINT,
} from "../lib/format";
import type { Filter, ModelLatencyBenchmark, NamedAmount, SortDir } from "../types";
import { BreakdownModelDrawer } from "./BreakdownModelDrawer";
import { BreakdownProjectSessions } from "./BreakdownProjectSessions";
import { SortArrow } from "./SessionTableParts";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { ModelLabel } from "./VendorIcon";

export type BreakdownMode = "model" | "project";

const PROJECT_DRAWER_TITLE_ID = "project-session-drawer-title";
const MODEL_DRAWER_TITLE_ID = "model-detail-drawer-title";

function rowClassName(selected: boolean, clickable: boolean): string | undefined {
  if (clickable) {
    return selected ? "clickable selected" : "clickable";
  }
  return selected ? "selected" : undefined;
}

function breakdownRowTitle(
  name: string,
  selected: boolean,
  mode: BreakdownMode,
  clickable: boolean,
): string | undefined {
  if (!clickable) {
    return undefined;
  }
  if (mode === "project") {
    if (!canExpandProjectSessions(name)) {
      return "账号用量无项目路径，点此查看说明";
    }
    return selected ? "会话明细已在抽屉中打开" : "在右侧抽屉查看该项目会话";
  }
  return selected ? "模型详情已在抽屉中打开" : "在右侧抽屉查看该模型的会话与调用明细";
}

export function BreakdownTableHead({
  mode,
  sortBy,
  sortDir,
  onSort,
}: {
  mode: BreakdownMode;
  sortBy: BreakdownSortKey;
  sortDir: SortDir;
  onSort: (column: BreakdownSortKey) => void;
}) {
  const isModelView = mode === "model";
  return (
    <thead>
      <tr>
        <th>名称</th>
        <th>
          <button type="button" className="sort-th" onClick={() => onSort("share")}>
            <span>占比</span>
            <SortArrow active={sortBy === "share"} dir={sortDir} />
          </button>
        </th>
        <th>
          <button type="button" className="sort-th" onClick={() => onSort("total_tokens")}>
            <span>Token</span>
            <SortArrow active={sortBy === "total_tokens"} dir={sortDir} />
          </button>
        </th>
        <th>
          <button type="button" className="sort-th" onClick={() => onSort("cost")}>
            <span>费用</span>
            <SortArrow active={sortBy === "cost"} dir={sortDir} />
          </button>
        </th>
        {isModelView ? <th>缓存省钱</th> : null}
        {isModelView ? (
          <th
            scope="col"
            className="timing-col-head"
            title={`${RESPONSE_TIMING_HEADER_HINT}（中位数 / P95 / 均值 · 样本数）`}
          >
            首字 (P50 / P95 / 均值)
          </th>
        ) : null}
        {isModelView ? (
          <th
            scope="col"
            className="timing-col-head"
            title={`${RESPONSE_TIMING_HEADER_HINT}（中位数 / P95 / 均值 · 样本数）`}
          >
            速度 (P50 / P95 / 均值)
          </th>
        ) : null}
      </tr>
    </thead>
  );
}

export function BreakdownListRow({
  row,
  mode,
  showVendorBadge,
  filter,
  latency,
  selectedName,
  rowRef,
  onSelectRow,
  onRowKeyDown,
}: {
  row: NamedAmount;
  mode: BreakdownMode;
  showVendorBadge: boolean;
  filter?: Filter;
  latency?: ModelLatencyBenchmark;
  selectedName: string | null;
  rowRef?: (node: HTMLTableRowElement | null) => void;
  onSelectRow: (name: string) => void;
  onRowKeyDown: (event: KeyboardEvent<HTMLTableRowElement>, name: string) => void;
}) {
  const isModelView = mode === "model";
  const displayName = mode === "project" ? projectLabel(row.name) : row.name;
  const clickable = Boolean(filter);
  const selected = clickable && selectedName === row.name;
  const nameCell = showVendorBadge ? (
    <ModelLabel name={row.name} fallback={displayName} />
  ) : (
    displayName
  );
  const ttftCount = latency?.ttft_ms.sample_count ?? 0;
  const speedCount = latency?.tokens_per_second.sample_count ?? 0;

  return (
    <tr
      ref={clickable ? rowRef : undefined}
      className={rowClassName(selected, clickable)}
      tabIndex={clickable ? 0 : undefined}
      aria-expanded={clickable ? selected : undefined}
      aria-selected={clickable ? selected : undefined}
      title={breakdownRowTitle(row.name, selected, mode, clickable)}
      onClick={clickable ? () => onSelectRow(row.name) : undefined}
      onKeyDown={clickable ? (event) => onRowKeyDown(event, row.name) : undefined}
    >
      <td title={row.name}>
        {clickable ? (
          <span className="breakdown-expand-toggle">
            <Icon name="chevron" size={12} className="breakdown-expand-caret" />
            {nameCell}
          </span>
        ) : (
          nameCell
        )}
      </td>
      <td>
        <span className="cell-bar">
          <i style={{ width: `${row.share * 100}%` }} />
        </span>
        <span className="cell-bar-label">{(row.share * 100).toFixed(1)}%</span>
      </td>
      <td>{formatTokens(row.total_tokens)}</td>
      <td>
        {formatCost(row.cost, row.unpriced)}
        {row.unpriced ? " · 单价未配置" : ""}
      </td>
      {isModelView ? (
        <td className={row.cache_savings_usd == null ? "muted" : undefined}>
          {row.cache_savings_usd != null ? formatUsdAmount(row.cache_savings_usd) : "—"}
        </td>
      ) : null}
      {isModelView ? (
        <td
          className="timing-col"
          title={ttftCount > 0 ? `有效样本 ${formatTokens(ttftCount)} 次` : undefined}
        >
          <span>{formatTtftQuantilesSummary(latency?.ttft_ms)}</span>
          {ttftCount > 0 ? <small className="muted"> ({formatTokens(ttftCount)}次)</small> : null}
        </td>
      ) : null}
      {isModelView ? (
        <td
          className="timing-col"
          title={speedCount > 0 ? `有效样本 ${formatTokens(speedCount)} 次` : undefined}
        >
          <span>{formatSpeedQuantilesSummary(latency?.tokens_per_second)}</span>
          {speedCount > 0 ? <small className="muted"> ({formatTokens(speedCount)}次)</small> : null}
        </td>
      ) : null}
    </tr>
  );
}

export function BreakdownTopRankPanel({
  top,
  maxTotal,
  showVendorBadge,
  label,
}: {
  top: NamedAmount[];
  maxTotal: number;
  showVendorBadge: boolean;
  label: (row: NamedAmount) => string;
}) {
  if (top.length === 0) {
    return null;
  }
  return (
    <div className="panel">
      <div className="panel-head">
        <h2>Top {top.length}</h2>
        <span className="muted">按 Token 用量排序</span>
      </div>
      <ol className="rank-list">
        {top.map((row, index) => (
          <li key={row.name}>
            <span className="rank">{index + 1}</span>
            <span className="rank-name" title={row.name}>
              {showVendorBadge ? <ModelLabel name={row.name} fallback={label(row)} /> : label(row)}
            </span>
            <span className="rank-bar">
              <i style={{ width: `${(row.total_tokens / maxTotal) * 100}%` }} />
            </span>
            <span className="rank-val">{formatTokens(row.total_tokens)}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

export function BreakdownDrawers({
  mode,
  filter,
  selectedRow,
  visibleCount,
  prevItem,
  nextItem,
  latency,
  drawerBodyRef,
  revision,
  onSelectRow,
  onClose,
  onOpenConversation,
  onError,
}: {
  mode: BreakdownMode;
  filter?: Filter;
  selectedRow: NamedAmount | null;
  visibleCount: number;
  prevItem: string | null;
  nextItem: string | null;
  latency?: ModelLatencyBenchmark;
  drawerBodyRef: RefObject<HTMLDivElement | null>;
  revision: string;
  onSelectRow: (name: string) => void;
  onClose: () => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  if (!filter || !selectedRow) {
    return null;
  }

  if (mode === "project") {
    return (
      <SideDrawer
        titleId={PROJECT_DRAWER_TITLE_ID}
        backdropTestId="project-session-backdrop"
        onClose={onClose}
      >
        <BreakdownProjectSessions
          titleId={PROJECT_DRAWER_TITLE_ID}
          bodyRef={drawerBodyRef}
          headerActions={
            <SideDrawerToolbar
              nav={
                visibleCount > 1
                  ? {
                      groupLabel: "切换项目",
                      prevLabel: "上一项目",
                      nextLabel: "下一项目",
                      canPrev: prevItem != null,
                      canNext: nextItem != null,
                      onPrev: () => {
                        if (prevItem) onSelectRow(prevItem);
                      },
                      onNext: () => {
                        if (nextItem) onSelectRow(nextItem);
                      },
                    }
                  : undefined
              }
              closeLabel="关闭项目会话"
              onClose={onClose}
            />
          }
          filter={filter}
          project={selectedRow.name}
          revision={revision}
          onOpenConversation={onOpenConversation}
          onError={onError}
        />
      </SideDrawer>
    );
  }

  return (
    <SideDrawer
      titleId={MODEL_DRAWER_TITLE_ID}
      backdropTestId="model-detail-backdrop"
      onClose={onClose}
    >
      <BreakdownModelDrawer
        row={selectedRow}
        latency={latency}
        titleId={MODEL_DRAWER_TITLE_ID}
        bodyRef={drawerBodyRef}
        headerActions={
          <SideDrawerToolbar
            nav={
              visibleCount > 1
                ? {
                    groupLabel: "切换模型",
                    prevLabel: "上一模型",
                    nextLabel: "下一模型",
                    canPrev: prevItem != null,
                    canNext: nextItem != null,
                    onPrev: () => {
                      if (prevItem) onSelectRow(prevItem);
                    },
                    onNext: () => {
                      if (nextItem) onSelectRow(nextItem);
                    },
                  }
                : undefined
            }
            closeLabel="关闭模型详情"
            onClose={onClose}
          />
        }
        filter={filter}
        revision={revision}
        onOpenConversation={onOpenConversation}
        onError={onError}
      />
    </SideDrawer>
  );
}
