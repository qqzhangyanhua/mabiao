import type { KeyboardEvent } from "react";
import { Icon } from "../icons";
import { OTHER_CHART_COLOR } from "../lib/chartColors";
import {
  formatCacheHitRate,
  formatCompact,
  formatTokens,
  formatTokensPerSecond,
  formatUsd,
} from "../lib/format";
import type { ProviderOtherSummary } from "../lib/longTail";
import { speedDashTitle } from "../lib/speedAbsent";
import type { ProviderRow } from "../types";
import { EmptyState } from "./EmptyState";
import { ProviderTableRow } from "./ProviderAnalyticsParts";
import { t } from "../i18n/index";

export function ProviderOtherRow({
  summary,
  expanded,
  onToggle,
}: {
  summary: ProviderOtherSummary;
  expanded: boolean;
  onToggle: () => void;
}) {
  const speedText = formatTokensPerSecond(summary.speed_median);
  const speedTitle =
    summary.speed_sample_count > 0 && speedText !== "—"
      ? t("池化中位数 · 有效样本 {v0} 次", { v0: formatTokens(summary.speed_sample_count) })
      : speedDashTitle(speedText, summary.speed_median, summary.speed_absent_reason);

  const toggleLabel = expanded
    ? t("收起其他 {v0} 个接口", { v0: summary.count })
    : t("展开其他 {v0} 个接口", { v0: summary.count });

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
        <div className="provider-name-cell">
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
        </div>
      </td>
      <td className="muted">—</td>
      <td className="num-col">{formatTokens(summary.call_count)}</td>
      <td>
        <div className="provider-token-cell">
          <strong title={formatTokens(summary.shown_tokens)}>
            {formatCompact(summary.shown_tokens)}
          </strong>
          <span className="cell-bar">
            <i style={{ width: `${summary.shown_share * 100}%`, background: OTHER_CHART_COLOR }} />
          </span>
          <span className="cell-bar-label">{(summary.shown_share * 100).toFixed(1)}%</span>
        </div>
      </td>
      <td className={summary.cache_hit_rate == null ? "num-col muted" : "num-col"}>
        {formatCacheHitRate(summary.cache_hit_rate)}
      </td>
      <td className="timing-col num-col" title={speedTitle}>
        {speedText}
      </td>
      <td
        className="timing-col num-col muted"
        title={t("折叠行不合并首字分位数，展开可查看各项首字耗时")}
      >
        —
      </td>
      <td className="num-col">
        {formatUsd(summary.cost, summary.unpriced)}
        {summary.unpriced ? <span className="muted"> {t("· 未定价")}</span> : null}
      </td>
    </tr>
  );
}

export function ProviderTableBody({
  head,
  tail,
  otherSummary,
  otherExpanded,
  onToggleOther,
  hasAnyProviders,
  selectedProvider,
  onRowRef,
  onSelectProvider,
}: {
  head: readonly ProviderRow[];
  tail: readonly ProviderRow[];
  otherSummary: ProviderOtherSummary | null;
  otherExpanded: boolean;
  onToggleOther: () => void;
  hasAnyProviders: boolean;
  selectedProvider: string | null;
  onRowRef: (provider: string, node: HTMLTableRowElement | null) => void;
  onSelectProvider: (provider: string) => void;
}) {
  const renderRow = (row: ProviderRow, nested: boolean) => (
    <ProviderTableRow
      key={row.provider}
      row={row}
      nested={nested}
      selected={selectedProvider === row.provider}
      rowRef={(node) => onRowRef(row.provider, node)}
      onSelect={() => onSelectProvider(row.provider)}
    />
  );

  return (
    <tbody>
      {head.map((row) => renderRow(row, false))}
      {otherSummary ? (
        <ProviderOtherRow
          summary={otherSummary}
          expanded={otherExpanded}
          onToggle={onToggleOther}
        />
      ) : null}
      {otherExpanded ? tail.map((row) => renderRow(row, true)) : null}
      {head.length === 0 && tail.length === 0 ? (
        <tr>
          <td colSpan={8} className="analytics-empty">
            <EmptyState
              icon="provider"
              title={
                hasAnyProviders
                  ? t("没有匹配的接口")
                  : t("当前筛选条件下暂无接口数据")
              }
            />
          </td>
        </tr>
      ) : null}
    </tbody>
  );
}
