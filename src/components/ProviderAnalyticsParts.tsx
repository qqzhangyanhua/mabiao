import { useMemo, type KeyboardEvent } from "react";
import { Icon } from "../icons";
import type { ResolvedTheme } from "../hooks/useTheme";
import { chartClickDataIndex } from "../lib/chartClick";
import {
  providerDonutOption,
  providerDonutSlices,
  providerStackedTrendOption,
  providerTrendSeries,
  type ProviderTrendMetric,
} from "../lib/chartTheme";
import {
  formatCompact,
  formatTokens,
  formatUsd,
  formatUsdCompact,
  providerChannelLabel,
} from "../lib/format";
import type { ProviderChannelFilter, ProviderSortKey } from "../lib/providerAnalytics";
import type {
  Grain,
  ProviderChannelSummary,
  ProviderRow,
  ProviderTrendPoint,
  SortDir,
} from "../types";
import { DonutChart } from "./DonutChart";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { SortArrow } from "./SessionTableParts";
import { GrainSwitch } from "./ui/GrainSwitch";
import { Segmented } from "./ui/Segmented";
import { ModelLabel, VendorIcon } from "./VendorIcon";
import { useI18n, t } from "../i18n/index";

const TREND_METRIC_OPTIONS = [
  { value: "tokens", label: "Token" },
  { value: "cost", label: "费用" },
] as const;

export function ProviderUnpricedCard({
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
  const content = (
    <>
      <div className="provider-unpriced-top">
        <span className="provider-unpriced-ico" aria-hidden>
          <Icon name="filter" size={16} />
        </span>
        <span className="provider-unpriced-title">{t("单价未配置")}</span>
        <strong className="provider-unpriced-count">
          {t("{v0} 项", { v0: count })}
        </strong>
      </div>
      {hint ? <p className="provider-unpriced-hint">{hint}</p> : null}
      {actionLabel && onOpen ? (
        <span className="provider-unpriced-action">
          {actionLabel}
          <Icon name="chevron" size={12} className="flip" />
        </span>
      ) : null}
    </>
  );

  if (onOpen) {
    return (
      <button
        type="button"
        className="panel provider-unpriced-card is-clickable"
        aria-label={[t("单价未配置"), t("{v0} 项", { v0: count }), hint, actionLabel]
          .filter(Boolean)
          .join(t("，"))}
        onClick={onOpen}
      >
        {content}
      </button>
    );
  }

  return <section className="panel provider-unpriced-card">{content}</section>;
}

export function ProviderTrendPanel({
  trend,
  providers,
  metric,
  setMetric,
  grain,
  setGrain,
  theme,
}: {
  trend: ProviderTrendPoint[];
  providers: ProviderRow[];
  metric: ProviderTrendMetric;
  setMetric: (metric: ProviderTrendMetric) => void;
  grain: Grain;
  setGrain: (grain: Grain) => void;
  theme: ResolvedTheme;
}) {
  const { locale } = useI18n();
  const seriesItems = useMemo(() => providerTrendSeries(providers), [providers, locale]);
  const hasTrendCost = useMemo(
    () => trend.some((point) => (point.total_cost ?? 0) > 0),
    [trend],
  );
  const option = useMemo(
    () => providerStackedTrendOption(trend, providers, metric, theme),
    [trend, providers, metric, theme, locale],
  );

  return (
    <section className="panel provider-trend-panel">
      <div className="panel-head">
        <div>
          <h2>{t("接口趋势")}</h2>
          <p className="panel-note">
            {t("按时间比较各接口消耗变化，支持切换 Token 与费用口径。")}
          </p>
        </div>
        <div className="provider-trend-controls">
          <Segmented
            value={metric}
            options={TREND_METRIC_OPTIONS}
            ariaLabel={t("趋势指标")}
            onChange={setMetric}
          />
          <GrainSwitch value={grain} onChange={setGrain} />
        </div>
      </div>
      {trend.length > 0 && (metric === "tokens" || hasTrendCost) ? (
        <>
          <div className="provider-trend-legend" role="list">
            {seriesItems.map((item) => (
              <span key={item.key} className="provider-trend-legend-item" role="listitem">
                <span
                  className="provider-trend-swatch"
                  style={{ background: item.color }}
                  aria-hidden
                />
                {!item.isOther ? (
                  <VendorIcon name={item.provider || t(item.label)} size={14} />
                ) : null}
                <span>{t(item.label)}</span>
                {item.channel ? (
                  <span className={`channel-badge ${item.channel} is-compact`}>
                    {providerChannelLabel(item.channel)}
                  </span>
                ) : null}
              </span>
            ))}
          </div>
          <ExportableChart
            option={option}
            style={{ height: 246 }}
            filename={metric === "cost" ? t("接口费用趋势图") : t("接口Token趋势图")}
          />
        </>
      ) : (
        <div className="analytics-empty">
          <EmptyState
            icon="trend"
            title={
              trend.length > 0 && metric === "cost"
                ? t("当前筛选范围内暂无可统计的费用趋势")
                : t("当前筛选条件下暂无趋势数据")
            }
          />
        </div>
      )}
    </section>
  );
}

export function ProviderDonutPanel({
  providers,
  totalTokens,
  totalCost,
  metric,
  theme,
  onSelectProvider,
}: {
  providers: readonly ProviderRow[];
  totalTokens: number;
  totalCost: number | null;
  metric: ProviderTrendMetric;
  theme: ResolvedTheme;
  onSelectProvider: (provider: string) => void;
}) {
  const { locale } = useI18n();
  const slices = useMemo(
    () => providerDonutSlices(providers, metric),
    [providers, metric, locale],
  );
  const option = useMemo(
    () => providerDonutOption(slices, metric, theme),
    [slices, metric, theme, locale],
  );
  const hasData = slices.length > 0;
  const centerValue =
    metric === "cost"
      ? formatUsdCompact(totalCost, totalCost == null)
      : formatCompact(totalTokens);
  const centerLabel = metric === "cost" ? t("费用") : "Token";

  return (
    <section className="panel provider-donut-panel">
      <div className="panel-head">
        <h2>{t("接口用量分布")}</h2>
      </div>
      {hasData ? (
        <div className="provider-donut-wrap">
          <DonutChart
            option={option}
            centerLabel={centerLabel}
            centerValue={centerValue}
            onEvents={{
              click: (params) => {
                const index = chartClickDataIndex(params);
                const slice = index == null ? undefined : slices[index];
                if (slice && !slice.isOther && slice.provider != null) {
                  onSelectProvider(slice.provider);
                }
              },
            }}
          />
          <ul className="provider-donut-legend">
            {slices.map((slice) => {
              const displayLabel = slice.isOther ? slice.label : t(slice.label);
              const pctText = `${(slice.share * 100).toFixed(1)}%`;
              if (!slice.isOther && slice.provider != null) {
                const targetProvider = slice.provider;
                return (
                  <li key={slice.key}>
                    <button
                      type="button"
                      className="provider-donut-item is-clickable"
                      title={t("查看 {v0} 详情", { v0: displayLabel })}
                      onClick={() => onSelectProvider(targetProvider)}
                    >
                      <i
                        className="provider-donut-dot"
                        style={{ background: slice.color }}
                        aria-hidden
                      />
                      <span className="provider-donut-name">{displayLabel}</span>
                      <strong className="provider-donut-pct">{pctText}</strong>
                    </button>
                  </li>
                );
              }
              return (
                <li key={slice.key}>
                  <div className="provider-donut-item">
                    <i
                      className="provider-donut-dot"
                      style={{ background: slice.color }}
                      aria-hidden
                    />
                    <span className="provider-donut-name">{displayLabel}</span>
                    <strong className="provider-donut-pct">{pctText}</strong>
                  </div>
                </li>
              );
            })}
          </ul>
        </div>
      ) : (
        <div className="analytics-empty">
          <EmptyState
            icon="provider"
            title={
              providers.length > 0 && metric === "cost"
                ? t("当前筛选范围内暂无可统计的费用分布")
                : t("当前筛选条件下暂无接口分布数据")
            }
          />
        </div>
      )}
    </section>
  );
}

export function ProviderChannelStrip({
  channels,
  activeChannel,
  onToggle,
}: {
  channels: readonly ProviderChannelSummary[];
  activeChannel: ProviderChannelFilter;
  onToggle: (channel: ProviderChannelSummary["channel"]) => void;
}) {
  return (
    <section className="panel provider-channel-panel" aria-label={t("官方与中转渠道占比")}>
      <div className="provider-channel-head">
        <h2>{t("官方 vs 中转占比")}</h2>
        {activeChannel !== "all" ? (
          <button
            type="button"
            className="provider-channel-reset"
            onClick={() => onToggle(activeChannel)}
          >
            <span>{t("渠道：{v0}", { v0: providerChannelLabel(activeChannel) })}</span>
            <Icon name="close" size={11} />
          </button>
        ) : null}
      </div>
      <div className="provider-channel-bar" role="presentation">
        {channels.map((item) => (
          <i
            key={item.channel}
            className={`provider-channel-seg ${item.channel}`}
            style={{ width: `${Math.max(item.share * 100, item.total_tokens > 0 ? 1.5 : 0)}%` }}
            title={`${providerChannelLabel(item.channel)} ${(item.share * 100).toFixed(1)}%`}
          />
        ))}
      </div>
      <div className="provider-channel-cards">
        {channels.map((item) => {
          const active = activeChannel === item.channel;
          return (
            <button
              key={item.channel}
              type="button"
              className={active ? "provider-channel-card is-active" : "provider-channel-card"}
              aria-pressed={active}
              title={t("点击下方卡片可快速按渠道筛选接口")}
              onClick={() => onToggle(item.channel)}
            >
              <div className="provider-channel-card-top">
                <span className={`channel-badge ${item.channel}`}>
                  {providerChannelLabel(item.channel)}
                </span>
                <strong>{(item.share * 100).toFixed(1)}%</strong>
              </div>
              <div className="provider-channel-card-meta">
                <span title={formatTokens(item.total_tokens)}>
                  {formatCompact(item.total_tokens)} Token
                </span>
                <span>{formatUsd(item.cost, item.unpriced)}</span>
                <span>
                  {item.provider_count} {t("接口 ·")} {formatTokens(item.call_count)} {t("次")}
                </span>
              </div>
            </button>
          );
        })}
      </div>
    </section>
  );
}

export function ProviderTableHead({
  sortBy,
  sortDir,
  onSort,
}: {
  sortBy: ProviderSortKey;
  sortDir: SortDir;
  onSort: (column: ProviderSortKey) => void;
}) {
  return (
    <thead>
      <tr>
        <th className="provider-rank-col">#</th>
        <th>
          <button type="button" className="sort-th" onClick={() => onSort("display_name")}>
            <span>{t("接口名称")}</span>
            <SortArrow active={sortBy === "display_name"} dir={sortDir} />
          </button>
        </th>
        <th>{t("类型")}</th>
        <th className="provider-usage-col">
          <button type="button" className="sort-th" onClick={() => onSort("total_tokens")}>
            <span>{t("Token 用量")}</span>
            <SortArrow active={sortBy === "total_tokens"} dir={sortDir} />
          </button>
        </th>
        <th className="num-col">
          <button type="button" className="sort-th" onClick={() => onSort("share")}>
            <span>{t("占比")}</span>
            <SortArrow active={sortBy === "share"} dir={sortDir} />
          </button>
        </th>
        <th className="num-col">
          <button type="button" className="sort-th" onClick={() => onSort("cost")}>
            <span>{t("费用")}</span>
            <SortArrow active={sortBy === "cost"} dir={sortDir} />
          </button>
        </th>
        <th className="num-col">
          <button type="button" className="sort-th" onClick={() => onSort("call_count")}>
            <span>{t("调用次数")}</span>
            <SortArrow active={sortBy === "call_count"} dir={sortDir} />
          </button>
        </th>
        <th className="num-col">
          <button type="button" className="sort-th" onClick={() => onSort("session_count")}>
            <span>{t("会话数")}</span>
            <SortArrow active={sortBy === "session_count"} dir={sortDir} />
          </button>
        </th>
      </tr>
    </thead>
  );
}

export function ProviderTableRow({
  rank,
  row,
  maxTokens,
  selected,
  rowRef,
  onSelect,
}: {
  rank: number;
  row: ProviderRow;
  maxTokens: number;
  selected: boolean;
  rowRef?: (node: HTMLTableRowElement | null) => void;
  onSelect: () => void;
}) {
  const onKeyDown = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onSelect();
    }
  };
  const barWidth =
    row.total_tokens > 0 && maxTokens > 0
      ? Math.max(2, (row.total_tokens / maxTokens) * 100)
      : 0;
  const subTitle = t("{v0} 个模型 · {v1} 个来源", {
    v0: row.model_count,
    v1: row.source_count,
  });

  return (
    <tr
      ref={rowRef}
      className={selected ? "clickable selected" : "clickable"}
      tabIndex={0}
      aria-selected={selected}
      aria-expanded={selected}
      title={selected ? t("接口详情已在抽屉中打开") : t("在右侧抽屉查看该接口的模型分布与明细调用")}
      onClick={onSelect}
      onKeyDown={onKeyDown}
    >
      <td className="provider-rank-col">{rank}</td>
      <td title={`${row.display_name} · ${subTitle}`}>
        <div className="provider-name-cell">
          <ModelLabel
            name={row.provider || row.display_name}
            fallback={row.display_name}
            size={20}
          />
        </div>
      </td>
      <td>
        <span className={`channel-badge ${row.channel}`}>{providerChannelLabel(row.channel)}</span>
      </td>
      <td className="provider-usage-col">
        <div className="provider-usage-cell">
          <span className="provider-usage-bar" aria-hidden>
            <i style={{ width: `${barWidth}%` }} />
          </span>
          <strong className="provider-usage-num" title={formatCompact(row.total_tokens)}>
            {formatTokens(row.total_tokens)}
          </strong>
        </div>
      </td>
      <td className="num-col provider-share-col">{(row.share * 100).toFixed(1)}%</td>
      <td className="num-col provider-cost-col">
        {formatUsd(row.cost, row.unpriced)}
        {row.unpriced ? <span className="muted"> {t("· 未定价")}</span> : null}
      </td>
      <td className="num-col">{formatTokens(row.call_count)}</td>
      <td className="num-col">{formatTokens(row.session_count)}</td>
    </tr>
  );
}
