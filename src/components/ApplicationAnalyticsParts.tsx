import { useState, type CSSProperties, type KeyboardEvent } from "react";
import { Icon } from "../icons";
import { sourceChartColor } from "../lib/chartColors";
import type { ApplicationTrendSeriesItem } from "../lib/chartTheme";
import { effectiveRate } from "../lib/effectiveRate";
import type { ExportTable } from "../lib/exportRows";
import {
  formatCacheHitRate,
  formatCompact,
  formatCost,
  formatPercent,
  formatTokens,
  formatUsdAmount,
  projectLabel,
} from "../lib/format";
import type { ApplicationAnalyticsDto } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { SourceLabel } from "./SourceIcon";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { t } from "../i18n/index";

export function ApplicationTrendLegend({
  items,
}: {
  items: readonly ApplicationTrendSeriesItem[];
}) {
  const [otherOpen, setOtherOpen] = useState(false);
  const otherSources = items.find((item) => item.isOther)?.otherApplications ?? [];

  return (
    <>
      <div className="application-trend-legend" role="list">
        {items.map((item) =>
          item.isOther && otherSources.length > 0 ? (
            <button
              key={item.key}
              type="button"
              className="application-trend-legend-item legend-other-toggle"
              aria-expanded={otherOpen}
              aria-label={
                otherOpen
                  ? t("收起其他 {v0} 个来源", { v0: otherSources.length })
                  : t("展开其他 {v0} 个来源", { v0: otherSources.length })
              }
              onClick={() => setOtherOpen((open) => !open)}
            >
              <span
                className="application-trend-swatch"
                style={{ background: item.color }}
                aria-hidden
              />
              <span>{item.label}</span>
              <Icon
                name="chevron"
                size={11}
                className={otherOpen ? "tail-caret is-open" : "tail-caret"}
              />
            </button>
          ) : (
            <span key={item.key} className="application-trend-legend-item" role="listitem">
              <span
                className="application-trend-swatch"
                style={{ background: item.color }}
                aria-hidden
              />
              <SourceLabel source={item.source ?? item.key} fallback={item.label} size={16} />
            </span>
          ),
        )}
      </div>
      {otherOpen && otherSources.length > 0 ? (
        <div className="legend-other-list" role="list">
          {otherSources.map((application) => (
            <span
              key={application.source}
              className="application-trend-legend-item"
              role="listitem"
            >
              <span
                className="application-trend-swatch"
                style={{ background: sourceChartColor(application.source) }}
                aria-hidden
              />
              <SourceLabel
                source={application.source}
                fallback={application.application}
                size={14}
              />
            </span>
          ))}
        </div>
      ) : null}
    </>
  );
}

export function ApplicationProjectMatrixSection({
  data,
  matrixExport,
}: {
  data: ApplicationAnalyticsDto;
  matrixExport: ExportTable;
}) {
  const basis = useTokenDisplayBasis();
  const cellValue = (row: ApplicationAnalyticsDto["projects"][number], source: string) => {
    const values = basis === "without_cache" ? (row.non_cache_values ?? row.values) : row.values;
    return values[source] ?? 0;
  };
  const maxProjectCell = Math.max(
    0,
    ...data.projects.flatMap((row) =>
      data.by_application.map((application) => cellValue(row, application.source)),
    ),
  );

  return (
    <section className="panel">
      <div className="panel-head">
        <div>
          <h2>{t("来源 × 项目交叉统计")}</h2>
          <p className="panel-note">
            {t("行按项目总 Token 排序，颜色越深表示该来源在项目中的消耗越高。")}</p>
        </div>
        <ExportButton
          filename={t("来源项目交叉")}
          headers={matrixExport.headers}
          rows={matrixExport.rows}
        />
      </div>
      <div className="table-scroll cross-table-wrap">
        <table className="cross-table">
          <thead>
            <tr>
              <th className="sticky-col">{t("项目")}</th>
              {data.by_application.map((application) => (
                <th key={application.source}>
                  <SourceLabel
                    source={application.source}
                    fallback={application.application}
                    size={14}
                  />
                </th>
              ))}
              <th>{t("总计")}</th>
            </tr>
          </thead>
          <tbody>
            {data.projects.map((row) => (
              <tr key={row.project}>
                <td className="sticky-col" title={row.project}>
                  {projectLabel(row.project)}
                </td>
                {data.by_application.map((application) => {
                  const value = cellValue(row, application.source);
                  const intensity = maxProjectCell > 0 ? value / maxProjectCell : 0;
                  return (
                    <td
                      key={application.source}
                      className={value > 0 ? "matrix-cell active" : "matrix-cell"}
                      style={{ "--matrix-alpha": 0.08 + intensity * 0.44 } as CSSProperties}
                      title={`${row.project} · ${application.application}: ${formatTokens(value)} Token`}
                    >
                      {value > 0 ? formatCompact(value) : "—"}
                    </td>
                  );
                })}
                <td>
                  <strong>{formatCompact(displayedTokens(row, basis))}</strong>
                </td>
              </tr>
            ))}
            {data.projects.length === 0 ? (
              <tr>
                <td colSpan={data.by_application.length + 2} className="analytics-empty">
                  <EmptyState icon="project" title={t("暂无项目交叉数据")} />
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
    </section>
  );
}

function formatAverage(value: number | null): string {
  return value == null ? "—" : formatCompact(Math.round(value));
}

export function ApplicationEfficiencyRow({
  source,
  application,
  totalTokens,
  shownTokens,
  cost,
  unpriced,
  pricedTokens,
  sessionCount,
  averageSessionTokens,
  cacheHitRate,
  cacheSavingsUsd,
  reasoningShare,
  selected,
  rowRef,
  onSelect,
}: {
  source: string;
  application: string;
  totalTokens: number;
  shownTokens: number;
  cost: number | null;
  unpriced: boolean;
  pricedTokens: number;
  sessionCount: number;
  averageSessionTokens: number | null;
  cacheHitRate: number | null;
  cacheSavingsUsd: number | null;
  reasoningShare: number | null;
  selected: boolean;
  rowRef?: (node: HTMLTableRowElement | null) => void;
  onSelect: () => void;
}) {
  const rate = effectiveRate({
    cost,
    priced_tokens: pricedTokens,
    total_tokens: totalTokens,
    unpriced,
  });
  const onKeyDown = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onSelect();
    }
  };
  return (
    <tr
      ref={rowRef}
      className={selected ? "clickable selected" : "clickable"}
      tabIndex={0}
      aria-selected={selected}
      aria-expanded={selected}
      title={selected ? t("低命中会话已在抽屉中打开") : t("在右侧抽屉查看该来源命中率最低的会话")}
      onClick={onSelect}
      onKeyDown={onKeyDown}
    >
      <td>
        <span className="breakdown-expand-toggle">
          <Icon name="chevron" size={12} className="breakdown-expand-caret" />
          <strong>
            <SourceLabel source={source} fallback={application} />
          </strong>
        </span>
      </td>
      <td>{formatTokens(shownTokens)}</td>
      <td>
        {formatCost(cost, unpriced)}
        {unpriced ? t(" · 单价未配置") : ""}
      </td>
      <td className={rate.rate == null ? "muted" : undefined} title={rate.title}>
        {rate.text}
      </td>
      <td>{formatTokens(sessionCount)}</td>
      <td>{formatAverage(averageSessionTokens)}</td>
      <td className={cacheHitRate == null ? "muted" : undefined}>
        {formatCacheHitRate(cacheHitRate)}
      </td>
      <td className={cacheSavingsUsd == null ? "muted" : undefined}>
        {cacheSavingsUsd != null ? formatUsdAmount(cacheSavingsUsd) : "—"}
      </td>
      <td>{formatPercent(reasoningShare)}</td>
    </tr>
  );
}
