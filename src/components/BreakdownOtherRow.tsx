import type { KeyboardEvent } from "react";
import { Icon, type IconName } from "../icons";
import { OTHER_CHART_COLOR, openDimensionColor } from "../lib/chartColors";
import { effectiveRate } from "../lib/effectiveRate";
import {
  formatCost,
  formatTokens,
  formatTokensPerSecond,
  formatUsdAmount,
} from "../lib/format";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import type { BreakdownOtherSummary } from "../lib/longTail";
import { speedDashTitle } from "../lib/speedAbsent";
import type { Filter, ModelLatencyBenchmark, NamedAmount } from "../types";
import { BreakdownListRow, type BreakdownMode } from "./BreakdownTableParts";
import { EmptyState } from "./EmptyState";
import { KpiCard } from "./Kpi";
import { t } from "../i18n/index";

export function BreakdownOtherRow({
  mode,
  summary,
  expanded,
  onToggle,
}: {
  mode: BreakdownMode;
  summary: BreakdownOtherSummary;
  expanded: boolean;
  onToggle: () => void;
}) {
  const isModelView = mode === "model";
  const rate = effectiveRate({
    cost: summary.cost,
    priced_tokens: summary.priced_tokens,
    total_tokens: summary.total_tokens,
    unpriced: summary.unpriced,
  });
  const speedText = formatTokensPerSecond(summary.speed_median);
  const speedTitle =
    summary.speed_sample_count > 0 && speedText !== "—"
      ? t("池化中位数 · 有效样本 {v0} 次", { v0: formatTokens(summary.speed_sample_count) })
      : speedDashTitle(speedText, summary.speed_median, summary.speed_absent_reason);

  const toggleLabel = expanded
    ? t("收起其他 {v0} 项", { v0: summary.count })
    : t("展开其他 {v0} 项", { v0: summary.count });

  const onKeyDown = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      onToggle();
    }
  };

  return (
    <tr
      className={expanded ? "clickable tail-other-row is-expanded" : "clickable tail-other-row"}
      tabIndex={0}
      aria-expanded={expanded}
      title={toggleLabel}
      onClick={onToggle}
      onKeyDown={onKeyDown}
    >
      <td>
        <span className="breakdown-expand-toggle">
          <Icon
            name="chevron"
            size={12}
            className={expanded ? "breakdown-expand-caret tail-caret is-open" : "breakdown-expand-caret tail-caret"}
          />
          <span
            className="color-swatch-dot"
            style={{ background: OTHER_CHART_COLOR }}
            aria-hidden
          />
          <strong>{t("其他（{v0} 项）", { v0: summary.count })}</strong>
        </span>
      </td>
      <td>
        <span className="cell-bar">
          <i style={{ width: `${summary.shown_share * 100}%`, background: OTHER_CHART_COLOR }} />
        </span>
        <span className="cell-bar-label">{(summary.shown_share * 100).toFixed(1)}%</span>
      </td>
      <td>{formatTokens(summary.shown_tokens)}</td>
      <td>
        {formatCost(summary.cost, summary.unpriced)}
        {summary.unpriced ? t(" · 单价未配置") : ""}
      </td>
      {isModelView ? (
        <td className={rate.rate == null ? "muted" : undefined} title={rate.title}>
          {rate.text}
        </td>
      ) : null}
      {isModelView ? (
        <td className={summary.cache_savings_usd == null ? "muted" : undefined}>
          {summary.cache_savings_usd != null ? formatUsdAmount(summary.cache_savings_usd) : "—"}
        </td>
      ) : null}
      {isModelView ? (
        <td
          className="timing-col muted"
          title={t("折叠行不合并首字分位数，展开可查看各项首字耗时")}
        >
          —
        </td>
      ) : null}
      {isModelView ? (
        <td className="timing-col" title={speedTitle}>
          <span>{speedText}</span>
          {summary.speed_sample_count > 0 && speedText !== "—" ? (
            <small className="muted">
              {" "}
              ({formatTokens(summary.speed_sample_count)}
              {t("次)")}
            </small>
          ) : null}
        </td>
      ) : null}
    </tr>
  );
}

export function BreakdownTableBody({
  mode,
  icon,
  head,
  tail,
  otherSummary,
  otherExpanded,
  onToggleOther,
  totalRowCount,
  hasSearch,
  showVendorBadge,
  filter,
  latencyByModel,
  selectedName,
  onRowRef,
  onSelectRow,
  onRowKeyDown,
  onSetPrice,
}: {
  mode: BreakdownMode;
  icon: IconName;
  head: readonly NamedAmount[];
  tail: readonly NamedAmount[];
  otherSummary: BreakdownOtherSummary | null;
  otherExpanded: boolean;
  onToggleOther: () => void;
  totalRowCount: number;
  hasSearch: boolean;
  showVendorBadge: boolean;
  filter?: Filter;
  latencyByModel: ReadonlyMap<string, ModelLatencyBenchmark>;
  selectedName: string | null;
  onRowRef: (name: string, node: HTMLTableRowElement | null) => void;
  onSelectRow: (name: string) => void;
  onRowKeyDown: (event: KeyboardEvent<HTMLTableRowElement>, name: string) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
}) {
  const isModelView = mode === "model";
  const renderRow = (row: NamedAmount, nested: boolean) => (
    <BreakdownListRow
      key={row.name}
      row={row}
      mode={mode}
      showVendorBadge={showVendorBadge}
      color={openDimensionColor(mode, row.name)}
      nested={nested}
      filter={filter}
      latency={isModelView ? latencyByModel.get(row.name) : undefined}
      selectedName={selectedName}
      rowRef={(node) => onRowRef(row.name, node)}
      onSelectRow={onSelectRow}
      onRowKeyDown={onRowKeyDown}
      onSetPrice={onSetPrice}
    />
  );

  return (
    <tbody>
      {head.map((row) => renderRow(row, false))}
      {otherSummary ? (
        <BreakdownOtherRow
          mode={mode}
          summary={otherSummary}
          expanded={otherExpanded}
          onToggle={onToggleOther}
        />
      ) : null}
      {otherExpanded ? tail.map((row) => renderRow(row, true)) : null}
      {head.length === 0 && tail.length === 0 ? (
        <tr>
          <td colSpan={isModelView ? 8 : 4} className="analytics-empty">
            <EmptyState
              icon={icon}
              title={
                totalRowCount > 0 && hasSearch
                  ? t("未找到匹配的条目")
                  : t("当前筛选条件下暂无数据")
              }
            />
          </td>
        </tr>
      ) : null}
    </tbody>
  );
}

export function BreakdownKpiRow({
  isModelView,
  icon,
  rowCount,
  totalTokens,
  unpricedCount,
  costKpi,
  savingsKpi,
  unpricedLink,
  onOpenUnpricedDiagnosis,
}: {
  isModelView: boolean;
  icon: IconName;
  rowCount: number;
  totalTokens: number;
  unpricedCount: number;
  costKpi: { value: string; title?: string };
  savingsKpi: { value: string; title?: string };
  unpricedLink: { hint?: string; actionLabel?: string } | null;
  onOpenUnpricedDiagnosis?: () => void;
}) {
  return (
    <section className={isModelView ? "kpi-row" : "kpi-row kpi-row-4"}>
      <KpiCard icon={icon} tone="purple" label={t("覆盖条目")} value={formatTokens(rowCount)} />
      <KpiCard icon="tokens" tone="cyan" label={t("合计 Token")} value={formatTokens(totalTokens)} />
      <KpiCard
        icon="cost"
        tone="orange"
        label={t("合计费用")}
        value={costKpi.value}
        title={costKpi.title}
      />
      {isModelView ? (
        <KpiCard
          icon="share"
          tone="cyan"
          label={t("缓存省钱估算")}
          value={savingsKpi.value}
          title={savingsKpi.title}
        />
      ) : null}
      <KpiCard
        icon="filter"
        tone="blue"
        label={t("单价未配置")}
        value={t("{v0} 项", { v0: unpricedCount })}
        hint={unpricedLink?.hint ? t(unpricedLink.hint) : undefined}
        actionLabel={unpricedLink?.actionLabel}
        onClick={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
      />
    </section>
  );
}
