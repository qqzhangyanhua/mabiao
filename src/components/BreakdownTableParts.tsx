import type { KeyboardEvent, RefObject } from "react";
import { Icon } from "../icons";
import type { BreakdownSortKey } from "../lib/breakdownTable";
import { effectiveRate } from "../lib/effectiveRate";
import { canExpandProjectSessions } from "../lib/filterChips";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import {
  formatCost,
  formatSpeedQuantilesSummary,
  formatTokens,
  formatTtftQuantilesSummary,
  formatUsdAmount,
  projectLabel,
  RESPONSE_TIMING_HEADER_HINT,
} from "../lib/format";
import { speedDashTitle } from "../lib/speedAbsent";
import type { Filter, ModelLatencyBenchmark, NamedAmount, SortDir } from "../types";
import { BreakdownModelDrawer } from "./BreakdownModelDrawer";
import { BreakdownProjectSessions } from "./BreakdownProjectSessions";
import { SortArrow } from "./SessionTableParts";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { ModelLabel } from "./VendorIcon";
import { t } from "../i18n/index";
import { displayedShare, displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";

export { BreakdownTopRankPanel } from "./BreakdownTopRankPanel";

export type BreakdownMode = "model" | "project";

const PROJECT_DRAWER_TITLE_ID = "project-session-drawer-title";
const MODEL_DRAWER_TITLE_ID = "model-detail-drawer-title";

function rowClassName(selected: boolean, clickable: boolean, nested = false): string | undefined {
  const classes: string[] = [];
  if (clickable) {
    classes.push("clickable");
  }
  if (selected) {
    classes.push("selected");
  }
  if (nested) {
    classes.push("tail-child-row");
  }
  return classes.length > 0 ? classes.join(" ") : undefined;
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
      return t("账号用量无项目路径，点此查看说明");
    }
    return selected ? t("会话明细已在抽屉中打开") : t("在右侧抽屉查看该项目会话");
  }
  return selected ? t("模型详情已在抽屉中打开") : t("在右侧抽屉查看该模型的会话与调用明细");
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
        <th>{t("名称")}</th>
        <th>
          <button type="button" className="sort-th" onClick={() => onSort("share")}>
            <span>{t("占比")}</span>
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
            <span>{t("费用")}</span>
            <SortArrow active={sortBy === "cost"} dir={sortDir} />
          </button>
        </th>
        {isModelView ? (
          <th>
            <button type="button" className="sort-th" onClick={() => onSort("effective_rate")}>
              <span>{t("综合 $/1M")}</span>
              <SortArrow active={sortBy === "effective_rate"} dir={sortDir} />
            </button>
          </th>
        ) : null}
        {isModelView ? <th>{t("缓存省钱")}</th> : null}
        {isModelView ? (
          <th
            scope="col"
            className="timing-col-head"
            title={t("{v0}（中位数 / P95 / 均值 · 样本数）", { v0: t(RESPONSE_TIMING_HEADER_HINT) })}
          >
            {t("首字 (P50 / P95 / 均值)")}</th>
        ) : null}
        {isModelView ? (
          <th
            scope="col"
            className="timing-col-head"
            title={t("{v0}（中位数 / P95 / 均值 · 样本数）", { v0: t(RESPONSE_TIMING_HEADER_HINT) })}
          >
            {t("速度 (P50 / P95 / 均值)")}</th>
        ) : null}
      </tr>
    </thead>
  );
}

export function BreakdownListRow({
  row,
  mode,
  showVendorBadge,
  color,
  nested = false,
  filter,
  latency,
  selectedName,
  rowRef,
  onSelectRow,
  onRowKeyDown,
  onSetPrice,
}: {
  row: NamedAmount;
  mode: BreakdownMode;
  showVendorBadge: boolean;
  color?: string;
  nested?: boolean;
  filter?: Filter;
  latency?: ModelLatencyBenchmark;
  selectedName: string | null;
  rowRef?: (node: HTMLTableRowElement | null) => void;
  onSelectRow: (name: string) => void;
  onRowKeyDown: (event: KeyboardEvent<HTMLTableRowElement>, name: string) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
}) {
  const basis = useTokenDisplayBasis();
  const tokens = displayedTokens(row, basis);
  const share = displayedShare(row, basis);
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
  const speedSummary = formatSpeedQuantilesSummary(latency?.tokens_per_second);
  const speedTitle =
    speedCount > 0
      ? t("有效样本 {v0} 次", { v0: formatTokens(speedCount) })
      : speedDashTitle(
          speedSummary,
          latency?.tokens_per_second.median,
          latency?.speed_absent_reason,
        );
  const rate = effectiveRate(row);

  return (
    <tr
      ref={clickable ? rowRef : undefined}
      className={rowClassName(selected, clickable, nested)}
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
            {color ? (
              <span className="color-swatch-dot" style={{ background: color }} aria-hidden />
            ) : null}
            {nameCell}
          </span>
        ) : color ? (
          <span className="breakdown-expand-toggle">
            <span className="color-swatch-dot" style={{ background: color }} aria-hidden />
            {nameCell}
          </span>
        ) : (
          nameCell
        )}
      </td>
      <td>
        <span className="cell-bar">
          <i style={{ width: `${share * 100}%`, ...(color ? { background: color } : {}) }} />
        </span>
        <span className="cell-bar-label">{(share * 100).toFixed(1)}%</span>
      </td>
      <td>{formatTokens(tokens)}</td>
      <td>
        <span className="breakdown-cost-cell">
          <span>
            {formatCost(row.cost, row.unpriced)}
            {row.unpriced ? t(" · 单价未配置") : ""}
          </span>
          {isModelView && onSetPrice && canInlinePriceModel(row.name) ? (
            <button
              type="button"
              className={row.unpriced ? "inline-price-btn is-unpriced" : "inline-price-btn"}
              onClick={(event) => {
                event.stopPropagation();
                onSetPrice({ model: row.name });
              }}
            >
              {t("设置单价…")}
            </button>
          ) : null}
        </span>
      </td>
      {isModelView ? (
        <td className={rate.rate == null ? "muted" : undefined} title={rate.title}>
          {rate.text}
        </td>
      ) : null}
      {isModelView ? (
        <td className={row.cache_savings_usd == null ? "muted" : undefined}>
          {row.cache_savings_usd != null ? formatUsdAmount(row.cache_savings_usd) : "—"}
        </td>
      ) : null}
      {isModelView ? (
        <td
          className="timing-col"
          title={ttftCount > 0 ? t("有效样本 {v0} 次", { v0: formatTokens(ttftCount) }) : undefined}
        >
          <span>{formatTtftQuantilesSummary(latency?.ttft_ms)}</span>
          {ttftCount > 0 ? <small className="muted"> ({formatTokens(ttftCount)}{t("次)")}</small> : null}
        </td>
      ) : null}
      {isModelView ? (
        <td className="timing-col" title={speedTitle}>
          <span>{speedSummary}</span>
          {speedCount > 0 ? <small className="muted"> ({formatTokens(speedCount)}{t("次)")}</small> : null}
        </td>
      ) : null}
    </tr>
  );
}

export function BreakdownUnpricedCard({
  count,
  hint,
  actionLabel,
  onOpen,
}: {
  count: number;
  hint?: string;
  actionLabel?: string;
  onOpen?: () => void;
}) {
  const interactive = Boolean(onOpen && count > 0);
  const content = (
    <>
      <span className="breakdown-unpriced-ico" aria-hidden>
        <Icon name="filter" size={14} />
      </span>
      <div className="breakdown-unpriced-main">
        <div className="breakdown-unpriced-top">
          <span className="breakdown-unpriced-title">{t("单价未配置")}</span>
          {hint ? <span className="kpi-info" title={hint} aria-label={hint} /> : null}
        </div>
        <strong className="breakdown-unpriced-count">
          {t("{v0} 项", { v0: count })}
        </strong>
      </div>
      {actionLabel && interactive ? (
        <span className="breakdown-unpriced-pill">
          <span className="breakdown-unpriced-pill-label">{actionLabel}</span>
          <Icon name="chevron" size={11} className="flip" />
        </span>
      ) : null}
    </>
  );

  if (interactive && onOpen) {
    return (
      <button
        type="button"
        className="kpi tone-blue breakdown-unpriced-card is-clickable"
        aria-label={[t("单价未配置"), t("{v0} 项", { v0: count }), hint, actionLabel]
          .filter(Boolean)
          .join(t("，"))}
        title={hint}
        onClick={onOpen}
      >
        {content}
      </button>
    );
  }

  return (
    <article className="kpi tone-blue breakdown-unpriced-card" title={hint}>
      {content}
    </article>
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
  onSetPrice,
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
  onSetPrice?: (target: InlinePriceTarget) => void;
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
                      groupLabel: t("切换项目"),
                      prevLabel: t("上一项目"),
                      nextLabel: t("下一项目"),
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
              closeLabel={t("关闭项目会话")}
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
                    groupLabel: t("切换模型"),
                    prevLabel: t("上一模型"),
                    nextLabel: t("下一模型"),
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
            closeLabel={t("关闭模型详情")}
            onClose={onClose}
          />
        }
        filter={filter}
        revision={revision}
        onOpenConversation={onOpenConversation}
        onSetPrice={onSetPrice}
        onError={onError}
      />
    </SideDrawer>
  );
}
