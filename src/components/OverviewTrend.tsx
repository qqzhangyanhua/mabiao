import { useMemo, useState } from "react";
import { openDimensionColor } from "../lib/chartColors";
import {
  MODEL_OTHER_SLICE,
  areaTrendOption,
  donutOption,
  modelSlicesWithTail,
} from "../lib/chartTheme";
import { bucketToDateRange } from "../lib/calendar";
import { chartClickDataIndex, chartClickName } from "../lib/chartClick";
import { formatCompact } from "../lib/format";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import type { ResolvedTheme } from "../hooks/useTheme";
import type { Grain, NamedAmount, SeriesPoint } from "../types";
import { DonutChart } from "./DonutChart";
import { DonutOtherLegend } from "./DonutOtherLegend";
import { ExportableChart } from "./ExportableChart";
import { LegendRow } from "./Kpi";
import { RangeBackButton } from "./RangeBackButton";
import { GrainSwitch } from "./ui/GrainSwitch";
import { VendorIcon } from "./VendorIcon";
import { useI18n, t } from "../i18n/index";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";

export function OverviewTrend({
  trend,
  models,
  totalTokens,
  grain,
  theme,
  onGrain,
  onRangeSelect,
  onRangeBack,
  onModelClick,
  onSetPrice,
}: {
  trend: SeriesPoint[];
  models: NamedAmount[];
  totalTokens: number;
  grain: Grain;
  theme: ResolvedTheme;
  onGrain: (grain: Grain) => void;
  onRangeSelect?: (from: string, to: string) => void;
  onRangeBack?: () => void;
  onModelClick?: (model: string) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
}) { const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const [otherOpen, setOtherOpen] = useState(false);
  const last = trend[trend.length - 1];
  const { slices: modelItems, tail: otherModels } = useMemo(
    () => modelSlicesWithTail(models, basis),
    [models, basis],
  );
  const unpricedModelSet = useMemo(
    () => new Set(models.filter((item) => item.unpriced).map((item) => item.name)),
    [models],
  );
  const tokenTotal = formatCompact(totalTokens);
  const trendOption = useMemo(
    () => areaTrendOption(trend, theme, basis),
    [trend, theme, basis, locale],
  );
  const modelOption = useMemo(() => donutOption(modelItems, theme), [modelItems, theme, locale]);

  function selectTrendPoint(params: unknown) {
    const index = chartClickDataIndex(params);
    const point = index == null ? undefined : trend[index];
    if (!point) {
      return;
    }
    const range = bucketToDateRange(grain, point.bucket);
    if (!range) {
      return;
    }
    onRangeSelect?.(range.from, range.to);
  }

  function selectModel(name: string) {
    if (name === MODEL_OTHER_SLICE) {
      if (otherModels.length > 0) {
        setOtherOpen((open) => !open);
      }
      return;
    }
    onModelClick?.(name);
  }

  return (
    <section className="dash-mid">
      <article className="panel trend-panel">
        <div className="panel-head">
          <h2>{t("Token 使用趋势")}</h2>
          <div className="panel-head-actions">
            {onRangeBack ? <RangeBackButton onClick={onRangeBack} /> : null}
            <GrainSwitch value={grain} onChange={onGrain} />
          </div>
        </div>
        <div className="chart-fill">
          <ExportableChart
            option={trendOption}
            style={{ height: "100%", width: "100%" }}
            filename={t("总览趋势图")}
            onEvents={{ click: selectTrendPoint }}
          />
        </div>
      </article>
      <div className="dash-side">
        <div className="current-strip">
          <div className="cs-main">
            <span className="cs-label">{t("当前 Token 使用量")}</span>
            <strong className="cs-value">
              {formatCompact(last ? displayedTokens(last, basis) : 0)}
            </strong>
          </div>
          <div className="cs-split">
            <span>
              {t("输入")} <em>{formatCompact(last?.input_tokens ?? 0)}</em>
            </span>
            <span>
              {t("输出")} <em>{formatCompact(last?.output_tokens ?? 0)}</em>
            </span>
          </div>
        </div>
        <article className="panel">
          <div className="panel-head">
            <h2>{t("模型使用分布")}</h2>
          </div>
          <div className="donut-wrap">
            <DonutChart
              option={modelOption}
              centerValue={tokenTotal}
              onEvents={{
                click: (params) => {
                  const name = chartClickName(params);
                  if (name) {
                    selectModel(name);
                  }
                },
              }}
            />
            <div className="legend-col">
              {modelItems.map((item) => {
                if (item.isOther) {
                  return (
                    <DonutOtherLegend
                      key={item.name}
                      color={item.color}
                      count={otherModels.length}
                      open={otherOpen}
                      value={`${((item.value / Math.max(totalTokens, 1)) * 100).toFixed(1)}%`}
                      extra={formatCompact(item.value)}
                      expandLabel={t("展开其他 {v0} 个模型", { v0: otherModels.length })}
                      collapseLabel={t("收起其他 {v0} 个模型", { v0: otherModels.length })}
                      onToggle={() => setOtherOpen((open) => !open)}
                    >
                      {otherModels.map((row) => {
                        const rowTokens = displayedTokens(row, basis);
                        const canPrice =
                          onSetPrice != null &&
                          unpricedModelSet.has(row.name) &&
                          canInlinePriceModel(row.name);
                        return (
                          <div className="legend-row-wrap" key={row.name} role="listitem">
                            <LegendRow
                              color={openDimensionColor("model", row.name)}
                              icon={<VendorIcon name={row.name} size={14} />}
                              label={row.name}
                              value={`${((rowTokens / Math.max(totalTokens, 1)) * 100).toFixed(1)}%`}
                              extra={formatCompact(rowTokens)}
                              onClick={() => selectModel(row.name)}
                            />
                            {canPrice ? (
                              <button
                                type="button"
                                className="inline-price-btn is-unpriced"
                                onClick={() => onSetPrice({ model: row.name })}
                              >
                                {t("设置单价…")}
                              </button>
                            ) : null}
                          </div>
                        );
                      })}
                    </DonutOtherLegend>
                  );
                }
                const showPriceBtn =
                  onSetPrice != null &&
                  unpricedModelSet.has(item.name) &&
                  canInlinePriceModel(item.name);
                return (
                  <div className="legend-row-wrap" key={item.name}>
                    <LegendRow
                      color={item.color}
                      icon={<VendorIcon name={item.name} size={16} />}
                      label={item.name}
                      value={`${((item.value / Math.max(totalTokens, 1)) * 100).toFixed(1)}%`}
                      extra={formatCompact(item.value)}
                      onClick={() => selectModel(item.name)}
                    />
                    {showPriceBtn ? (
                      <button
                        type="button"
                        className="inline-price-btn is-unpriced"
                        onClick={() => onSetPrice({ model: item.name })}
                      >
                        {t("设置单价…")}
                      </button>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </div>
        </article>
      </div>
    </section>
  );
}
