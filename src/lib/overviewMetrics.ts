import { formatCostBucketLine, formatCostSourceLine, formatSpeedTierLine } from "./costBreakdown";
import {
  cacheHitRate,
  deltaPct,
  formatCacheHitRate,
  formatDelta,
  formatUsdCompact,
  formatUsdKpi,
  overviewCacheHitRate,
  presetPeriodDays,
  previousPresetPeriodDays,
} from "./format";
import { costEstimateKpiLink } from "./unpricedKpi";
import { displayedTokens, type TokenDisplayBasis } from "./tokenDisplayBasis";
import type { Grain, OverviewDto, SeriesPoint } from "../types";
import { t } from "../i18n/index";

/** 各粒度下一个 trend bucket 覆盖的分钟数，用于把「最后一个 bucket 的 token 量」换算成「每分钟速率」。 */
const BUCKET_MINUTES: Record<Grain, number> = {
  hour: 60,
  day: 24 * 60,
  week: 7 * 24 * 60,
  month: 30 * 24 * 60,
};

export function deriveOverviewMetrics({
  data,
  previous,
  trend,
  grain,
  preset,
  basis = "with_cache",
}: {
  data: OverviewDto;
  previous: OverviewDto | null;
  trend: SeriesPoint[];
  grain: Grain;
  preset: string;
  basis?: TokenDisplayBasis;
}) {
  const days = presetPeriodDays(preset, grain, trend.length);
  const prevDays = previousPresetPeriodDays(preset, grain, trend.length);
  const tokenTotal = displayedTokens(data, basis);
  const previousTokens = previous ? displayedTokens(previous, basis) : null;
  const dailyAvg = tokenTotal / days;
  const costLink = costEstimateKpiLink(data.unpriced);
  const costBucketLine = formatCostBucketLine(data.cost_breakdown, data.cost_sources.native);
  const speedTierLine = formatSpeedTierLine(data.speed_premium_usd, data.speed_tier_unmet);
  const costSourceLine = formatCostSourceLine(data.cost_sources);
  const costExtraLine = [t(costLink.hint), costBucketLine, speedTierLine, costSourceLine]
    .filter((part): part is string => Boolean(part))
    .join(" · ");
  const costKpi = formatUsdKpi(data.cost, data.unpriced, costExtraLine || undefined);
  const last = trend[trend.length - 1];
  const rate = last ? Math.round(displayedTokens(last, basis) / BUCKET_MINUTES[grain]) : 0;
  const spark = trend.map((point) => displayedTokens(point, basis));
  const tokenDelta = formatDelta(deltaPct(tokenTotal, previousTokens));
  const sessionDelta = formatDelta(deltaPct(data.session_count, previous?.session_count ?? null));
  const costDelta =
    data.cost == null ? null : formatDelta(deltaPct(data.cost, previous?.cost ?? null));
  const dailyDelta = formatDelta(
    deltaPct(dailyAvg, previousTokens == null ? null : previousTokens / Math.max(prevDays, 1)),
  );
  const cacheHitRateValue = overviewCacheHitRate(
    data.cache_read_tokens,
    data.cache_creation_tokens,
    data.input_tokens,
  );
  const statusRate = cacheHitRate(data.cache_read_tokens, data.input_tokens);
  const cacheHitRateLabel = statusRate == null ? "—" : formatCacheHitRate(statusRate);
  const cacheHitKpiValue = formatCacheHitRate(cacheHitRateValue);
  const cacheHitHint =
    cacheHitRateValue == null
      ? t("当前筛选范围内没有缓存读或缓存写，无法计算。口径：cache_read / (input + cache_read)，与来源统计相同。")
      : t("cache_read / (input + cache_read)。没有缓存口径的来源不参与，不会把命中率拉成 0%。");
  const cacheSavingsLabel =
    data.cache_savings_usd != null ? formatUsdCompact(data.cache_savings_usd, false) : null;

  return {
    tokenTotal,
    dailyAvg,
    costLink,
    costSourceLine,
    costExtraLine,
    costKpi,
    rate,
    spark,
    tokenDelta,
    sessionDelta,
    costDelta,
    dailyDelta,
    cacheHitRateLabel,
    cacheHitKpiValue,
    cacheHitHint,
    cacheSavingsLabel,
  };
}
