import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { Icon } from "../icons";
import { formatBucket } from "../lib/chartTheme";
import type { ExportTable } from "../lib/exportRows";
import {
  formatCompact,
  formatDelta,
  formatTokens,
  formatUsd,
  formatUsdCompact,
  formatUsdKpi,
} from "../lib/format";
import { formatTrendBucketCacheHitRate, trendBucketCacheHitRate } from "../lib/trendComparison";
import {
  TREND_METRICS,
  metricValue,
  type MetricTableRow,
  type TrendMetric,
} from "../lib/trendMetric";
import { cacheTokens, type TrendStats } from "../lib/trendStats";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import type { Filter, Grain, SeriesPoint } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { KpiCard } from "./Kpi";
import { Pagination } from "./Pagination";
import { grainDetailTitle, grainSparsePrev } from "./ui/GrainSwitch";
import { t } from "../i18n/index";

const TABLE_COLUMNS = 10;

const TOKEN_AVERAGE: Record<Grain, string> = {
  hour: "平均每小时 Token",
  day: "平均每天 Token",
  week: "平均每周 Token",
  month: "平均每月 Token",
};

const METRIC_AVERAGE: Record<Grain, string> = {
  hour: "平均每小时{v0}",
  day: "平均每天{v0}",
  week: "平均每周{v0}",
  month: "平均每月{v0}",
};

function metricAverageLabel(metric: TrendMetric, grain: Grain): string {
  if (metric === "total") {
    return t(TOKEN_AVERAGE[grain]);
  }
  const metricLabel = TREND_METRICS.find((item) => item.value === metric)?.label;
  const label = metricLabel ? t(metricLabel) : "";
  return t(METRIC_AVERAGE[grain], { v0: label });
}

function formatMetricAmount(metric: TrendMetric, value: number): string {
  return metric === "cost" ? formatUsdCompact(value, false) : formatCompact(value);
}

export function TrendKpiSection({
  points,
  stats,
  metric,
  grain,
  mean,
  peak,
}: {
  points: SeriesPoint[];
  stats: TrendStats;
  metric: TrendMetric;
  grain: Grain;
  mean: number | null;
  peak: { bucket: string; value: number } | null;
}) {
  const basis = useTokenDisplayBasis();
  const meanKpi =
    metric === "cost"
      ? formatUsdKpi(mean, mean == null)
      : { value: mean == null ? "—" : formatCompact(Math.round(mean)), title: undefined };
  const costKpi = formatUsdKpi(stats.hasCost ? stats.totalCost : null, !stats.hasCost);
  const savingsKpi = formatUsdKpi(
    stats.hasCacheSavings ? stats.totalCacheSavings : null,
    !stats.hasCacheSavings,
  );

  return (
    <section className="kpi-row trend-kpis">
      <KpiCard
        icon="tokens"
        tone="purple"
        label={t("区间总 Token")}
        value={formatCompact(stats.totalTokens)}
        spark={stats.sparkTokens}
      />
      <KpiCard
        icon="cost"
        tone="orange"
        label={t("区间已知费用")}
        value={costKpi.value}
        title={costKpi.title}
        spark={stats.sparkCost}
      />
      <KpiCard
        icon="share"
        tone="cyan"
        label={t("缓存省钱估算")}
        value={savingsKpi.value}
        title={savingsKpi.title}
        spark={stats.sparkCacheSavings}
      />
      <KpiCard
        icon="daily"
        tone="blue"
        label={metricAverageLabel(metric, grain)}
        value={meanKpi.value}
        title={meanKpi.title}
        spark={points.map((point) => metricValue(point, metric, basis) ?? 0)}
      />
      <KpiCard
        icon="trend"
        tone="cyan"
        label={t("峰值时段")}
        value={peak == null ? "—" : formatMetricAmount(metric, peak.value)}
        delta={peak ? { text: formatBucket(peak.bucket), tone: "flat" } : null}
      />
    </section>
  );
}

export function trendBucketRowId(bucket: string): string {
  return `trend-bucket-row-${bucket}`;
}

function TokenCell({ value }: { value: number }) {
  return <td title={formatCompact(value)}>{formatTokens(value)}</td>;
}

export function TrendDetailTable({
  grain,
  totalPoints,
  pagedRows,
  selectedBucket,
  exportTable,
  filter,
  currentPage,
  pageCount,
  onSelectBucket,
  onPageChange,
}: {
  grain: Grain;
  totalPoints: number;
  pagedRows: MetricTableRow[];
  selectedBucket: string | null;
  exportTable: ExportTable;
  filter: Filter;
  currentPage: number;
  pageCount: number;
  onSelectBucket: (bucket: string) => void;
  onPageChange: (page: number) => void;
}) {
  const basis = useTokenDisplayBasis();
  return (
    <div className="panel">
      <div className="panel-head">
        <div>
          <h2>{t(grainDetailTitle[grain])}</h2>
          <p className="panel-note">
            {t(
              basis === "without_cache"
                ? "总量不含缓存读和缓存写，推理仍计在内。无用量时段不出现，环比相对"
                : "总量含缓存和推理。无用量时段不出现，环比相对",
            )}{t(grainSparsePrev[grain])}{t("。共")} {totalPoints}{" "}
            {t("段，最新在上。")}</p>
        </div>
        <ExportButton
          filename={t(grainDetailTitle[grain])}
          headers={exportTable.headers}
          rows={exportTable.rows}
          ccusageFilter={filter}
        />
      </div>
      {totalPoints > 0 ? (
        <p className="session-below-bridge" role="note">
          <Icon name="chevron" size={14} className="flip" />
          {t("点下面一行，或点图上的时段，在右侧抽屉查看该时段的本机会话")}</p>
      ) : null}
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th>{t("时间")}</th>
              <th>{t("占比")}</th>
              <th>{t("总量")}</th>
              <th>{t("输入")}</th>
              <th>{t("输出")}</th>
              <th>{t("缓存")}</th>
              <th title={t("缓存读 ÷（输入 + 缓存读）；无缓存口径或分母为 0 时显示 —")}>{t("缓存命中率")}</th>
              <th>{t("推理")}</th>
              <th>{t("费用")}</th>
              <th>{t("环比")}</th>
            </tr>
          </thead>
          <tbody>
            {pagedRows.map((row) => {
              const { point } = row;
              const selected = selectedBucket === point.bucket;
              const delta = formatDelta(row.periodDelta, grainSparsePrev[grain]);
              const hitRate = trendBucketCacheHitRate(point);
              return (
                <tr
                  key={point.bucket}
                  id={trendBucketRowId(point.bucket)}
                  className={selected ? "clickable selected" : "clickable"}
                  onClick={() => onSelectBucket(point.bucket)}
                  onKeyDown={(event: ReactKeyboardEvent<HTMLTableRowElement>) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      onSelectBucket(point.bucket);
                    }
                  }}
                  tabIndex={0}
                  aria-selected={selected}
                  aria-expanded={selected}
                  title={selected ? t("本机会话已在抽屉中打开") : t("查看该时段的本机会话")}
                >
                  <td>
                    <span className="breakdown-expand-toggle">
                      <Icon name="chevron" size={12} className="breakdown-expand-caret" />
                      {formatBucket(point.bucket)}
                    </span>
                  </td>
                  <td>
                    {row.share == null ? (
                      "—"
                    ) : (
                      <>
                        <span className="cell-bar">
                          <i style={{ width: `${row.share}%` }} />
                        </span>
                        <span className="cell-bar-label">{row.share.toFixed(1)}%</span>
                      </>
                    )}
                  </td>
                  <TokenCell value={displayedTokens(point, basis)} />
                  <TokenCell value={point.input_tokens} />
                  <TokenCell value={point.output_tokens} />
                  <TokenCell value={cacheTokens(point)} />
                  <td className={hitRate == null ? "muted" : undefined}>
                    {formatTrendBucketCacheHitRate(point)}
                  </td>
                  <TokenCell value={point.reasoning_tokens} />
                  <td>{formatUsd(point.cost, point.cost == null)}</td>
                  <td>
                    {delta ? <span className={`delta ${delta.tone}`}>{delta.text}</span> : "—"}
                  </td>
                </tr>
              );
            })}
            {totalPoints === 0 ? (
              <tr>
                <td colSpan={TABLE_COLUMNS} className="analytics-empty">
                  <EmptyState icon="trend" title={t("暂无趋势数据")} />
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <Pagination
        page={currentPage}
        pageCount={pageCount}
        totalCount={totalPoints}
        onPageChange={onPageChange}
      />
    </div>
  );
}
