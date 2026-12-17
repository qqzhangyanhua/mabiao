import { memo, useMemo } from "react";
import { heatmapGrid } from "../lib/calendar";
import { chartPalette } from "../lib/chartTheme";
import type { ResolvedTheme } from "../hooks/useTheme";
import {
  collectPresentSources,
  filterQuotaItems,
  isModuleVisible,
  visibleModuleCount,
  visibleOfficialQuotaRows,
  visibleUndetectedOfficialProviders,
  type OverviewLayout,
} from "../lib/overviewLayout";
import { Icon } from "../icons";
import { Button } from "./ui/Button";
import { EmptyState } from "./EmptyState";
import { OverviewBudgetStrip } from "./OverviewBudgetStrip";
import { OverviewOnboardingCard } from "./OverviewOnboardingCard";
import { OverviewSourcePresence } from "./OverviewSourcePresence";
import {
  buildOnboardingChecklist,
  resolveOnboardingGuidanceMode,
} from "../lib/onboardingChecklist";
import { OverviewKpiSection, OverviewStatusBar } from "./OverviewKpiSection";
import { OverviewLayoutBar } from "./OverviewLayoutBar";
import { OverviewPanels } from "./OverviewPanels";
import { useSourcePresence } from "../hooks/useSourcePresence";
import { formatClock, formatCompact, formatUsd } from "../lib/format";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import { deriveOverviewMetrics } from "../lib/overviewMetrics";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import {
  SETTINGS_OFFICIAL_QUOTA_ANCHOR,
  SETTINGS_SCAN_PATHS_ANCHOR,
  SETTINGS_UNPRICED_ANCHOR,
} from "../lib/settingsTabs";
import type {
  BillingWindowsDto,
  BudgetStatusDto,
  Grain,
  OfficialQuotaDto,
  NamedAmount,
  CursorAccountUsageDto,
  OverviewDto,
  SeriesPoint,
  SessionRow,
  SourceDiagnostic,
  SourceIngestReport,
} from "../types";
import { useI18n, t } from "../i18n/index";

const emptyOverview: OverviewDto = {
  total_tokens: 0,
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_creation_tokens: 0,
  reasoning_tokens: 0,
  session_count: 0,
  cost: null,
  cache_savings_usd: null,
  unpriced: false,
  cost_breakdown: {
    input: null,
    output: null,
    cache_read: null,
    cache_creation: null,
  },
  cost_sources: {
    native: null,
    user: null,
    snapshot: null,
    unpriced_records: 0,
  },
  speed_premium_usd: 0,
  speed_tier_unmet: false,
};

export const Overview = memo(function Overview({
  overview,
  billingWindows,
  officialQuota,
  officialQuotaError = null,
  cursorAccountUsage,
  previous,
  trend,
  heatmap,
  heatmapRange,
  models,
  projects,
  sessions,
  grain,
  preset,
  updatedAt,
  live,
  theme,
  onGrain,
  onOpenConversations,
  onOpenCursor,
  onOpenReport,
  onProjectClick,
  onSessionClick,
  onOpenWorktime,
  onRangeSelect,
  onRangeBack,
  onModelClick,
  onSetPrice,
  layout,
  onLayoutChange,
  onHiddenOfficialProvidersChange,
  detectedSources,
  onOfficialQuota,
  onRetryOfficialQuotaLoad,
  onQuotaError,
  onOpenUnpricedDiagnosis,
  onOpenScanPaths,
  budgetStatus = null,
  onOpenBudgetSettings,
  onOpenOfficialQuotaSettings,
  onOpenSettingsAnchor,
  onboardingDismissed = false,
  onDismissOnboarding,
  optionSources,
  ingestSources,
  diagnostics,
  presenceRevision = 0,
}: {
  overview: OverviewDto | null;
  billingWindows: BillingWindowsDto | null;
  officialQuota: OfficialQuotaDto | null;
  officialQuotaError?: string | null;
  cursorAccountUsage: CursorAccountUsageDto | null;
  previous: OverviewDto | null;
  trend: SeriesPoint[];
  heatmap: SeriesPoint[];
  heatmapRange: { from: string; to: string };
  models: NamedAmount[];
  projects: NamedAmount[];
  sessions: SessionRow[];
  grain: Grain;
  preset: string;
  updatedAt: string | null;
  live: boolean;
  theme: ResolvedTheme;
  onGrain: (grain: Grain) => void;
  onOpenConversations: () => void;
  onOpenCursor: () => void;
  onOpenReport?: () => void;
  onProjectClick?: (project: string) => void;
  onSessionClick?: (session: { id: string; source: string }) => void;
  onOpenWorktime?: (day: string) => void;
  onRangeSelect?: (from: string, to: string) => void;
  onRangeBack?: () => void;
  onModelClick?: (model: string) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  layout: OverviewLayout;
  onLayoutChange: (layout: OverviewLayout) => void;
  onHiddenOfficialProvidersChange: (hiddenProviders: string[]) => void;
  detectedSources: string[];
  onOfficialQuota: (value: OfficialQuotaDto) => void;
  onRetryOfficialQuotaLoad?: () => void | Promise<void>;
  onQuotaError: (error: unknown) => void;
  onOpenUnpricedDiagnosis?: () => void;
  onOpenScanPaths?: () => void;
  budgetStatus?: BudgetStatusDto | null;
  onOpenBudgetSettings?: () => void;
  onOpenOfficialQuotaSettings?: () => void;
  onOpenSettingsAnchor?: (anchor: string) => void;
  onboardingDismissed?: boolean;
  onDismissOnboarding?: () => void;
  optionSources?: string[];
  ingestSources?: SourceIngestReport[];
  diagnostics?: SourceDiagnostic[];
  presenceRevision?: number;
}) {
  const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const data = overview ?? emptyOverview;
  const palette = chartPalette(theme);
  const {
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
  } = deriveOverviewMetrics({ data, previous, trend, grain, preset, basis });
  const costDiagnosis =
    costLink.actionLabel != null && onOpenUnpricedDiagnosis != null
      ? onOpenUnpricedDiagnosis
      : undefined;
  const presentSources = useMemo(
    () =>
      collectPresentSources(detectedSources, [
        ...(billingWindows?.current ?? []),
        ...(billingWindows?.weekly ?? []),
      ]),
    [billingWindows, detectedSources],
  );
  const visibleBilling = useMemo(() => {
    if (!billingWindows) {
      return null;
    }
    return {
      ...billingWindows,
      current: filterQuotaItems(billingWindows.current, layout),
      recent: filterQuotaItems(billingWindows.recent, layout),
      weekly: filterQuotaItems(billingWindows.weekly, layout),
    };
  }, [billingWindows, layout]);
  const hiddenOfficialProviders = officialQuota?.hidden_providers ?? [];
  const visibleOfficialQuota = useMemo(() => {
    if (!officialQuota) {
      return null;
    }
    return {
      ...officialQuota,
      rows: visibleOfficialQuotaRows(officialQuota.rows, officialQuota.hidden_providers),
      undetected: visibleUndetectedOfficialProviders(
        officialQuota.undetected,
        officialQuota.hidden_providers,
      ),
    };
  }, [officialQuota]);
  const activeWindows = (visibleBilling?.current ?? []).filter((window) => window.is_active).length;
  const weeklyDays = visibleBilling?.weekly_window_days ?? 7;
  const weeklyCount = visibleBilling?.weekly.length ?? 0;
  const heatmapWeeks = heatmapGrid(heatmapRange.from, heatmapRange.to).length;
  const presence = useSourcePresence(presenceRevision);

  const guidanceMode = resolveOnboardingGuidanceMode(presence, onboardingDismissed);
  const onboardingChecklist = useMemo(
    () =>
      guidanceMode === "onboarding-checklist"
        ? buildOnboardingChecklist({
            presence,
            ingestSources,
            optionSources,
            diagnostics,
            officialQuota,
            overview: data,
            budgetStatus,
          })
        : null,
    [
      guidanceMode,
      presence,
      ingestSources,
      optionSources,
      diagnostics,
      officialQuota,
      data,
      budgetStatus,
      locale,
    ],
  );

  if (!overview) {
    return (
      <div className="dash">
        <EmptyState icon="tokens" title={t("正在加载总览数据…")} />
      </div>
    );
  }

  const showKpi = isModuleVisible(layout, "kpi");
  const showOfficial = isModuleVisible(layout, "official");
  const showCursorAccount = isModuleVisible(layout, "cursorAccount");
  const showBilling = isModuleVisible(layout, "billing");
  const showWeekly = isModuleVisible(layout, "weekly");
  const showTrend = isModuleVisible(layout, "trend");
  const showHeatmap = isModuleVisible(layout, "heatmap");
  const showDetail = isModuleVisible(layout, "detail");
  const showStatus = isModuleVisible(layout, "status");
  const hasVisibleModule = visibleModuleCount(layout) > 0;

  return (
    <div className="dash">
      <div className="overview-head">
        <OverviewLayoutBar
          layout={layout}
          hiddenOfficialProviders={hiddenOfficialProviders}
          detectedSources={detectedSources}
          presentSources={presentSources}
          onChange={onLayoutChange}
          onHiddenOfficialProvidersChange={onHiddenOfficialProvidersChange}
        />
        <div className="overview-report-entry">
          <Button variant="text" className="overview-share-btn" onClick={() => onOpenReport?.()}>
            <Icon name="share" size={13} />
            {t("分享")}</Button>
        </div>
      </div>
      {guidanceMode === "source-presence" && presence && onOpenScanPaths ? (
        <OverviewSourcePresence data={presence} onOpenScanPaths={onOpenScanPaths} />
      ) : null}
      {guidanceMode === "onboarding-checklist" && onboardingChecklist ? (
        <OverviewOnboardingCard
          items={onboardingChecklist.items}
          onOpenAnchor={(anchor) => {
            if (anchor === SETTINGS_SCAN_PATHS_ANCHOR) onOpenScanPaths?.();
            else if (anchor === SETTINGS_OFFICIAL_QUOTA_ANCHOR) onOpenOfficialQuotaSettings?.();
            else if (anchor === SETTINGS_UNPRICED_ANCHOR) onOpenUnpricedDiagnosis?.();
          }}
          onDismiss={onDismissOnboarding}
        />
      ) : null}
      {!hasVisibleModule ? (
        <EmptyState
          icon="overview"
          title={t("所有概览模块已隐藏")}
          hint={t("点上方「配置显示」重新打开指标、额度或其它区块")}
        />
      ) : null}
      {showKpi ? (
        <>
          <OverviewKpiSection
            tokenValue={formatCompact(tokenTotal)}
            tokenDelta={tokenDelta}
            sessionValue={data.session_count.toLocaleString("zh-CN")}
            sessionDelta={sessionDelta}
            costValue={costKpi.value}
            costDelta={costDiagnosis ? null : costDelta}
            costTitle={costKpi.title}
            costDetail={costExtraLine ? <p>{costExtraLine}</p> : undefined}
            costActionLabel={costDiagnosis ? costLink.actionLabel : undefined}
            onCostClick={costDiagnosis}
            dailyValue={formatCompact(Math.round(dailyAvg))}
            dailyDelta={dailyDelta}
            cacheHitValue={cacheHitKpiValue}
            cacheHitHint={cacheHitHint}
            cacheSavingsDetail={
              cacheSavingsLabel ? <p>{t("缓存省钱估算")} {cacheSavingsLabel}</p> : undefined
            }
            spark={spark}
            costSpark={trend.map((point) => point.cost ?? 0)}
            live={live}
          />
          <OverviewBudgetStrip
            status={budgetStatus}
            showKpi={showKpi}
            onOpenBudgetSettings={onOpenBudgetSettings}
          />
        </>
      ) : null}

      <OverviewPanels
        showOfficial={showOfficial}
        showCursorAccount={showCursorAccount}
        showBilling={showBilling}
        showWeekly={showWeekly}
        showTrend={showTrend}
        showHeatmap={showHeatmap}
        showDetail={showDetail}
        officialQuota={visibleOfficialQuota}
        officialQuotaError={officialQuotaError}
        cursorAccountUsage={cursorAccountUsage}
        billing={visibleBilling}
        weeklyDays={weeklyDays}
        weeklyCount={weeklyCount}
        activeWindows={activeWindows}
        trend={trend}
        models={models}
        heatmap={heatmap}
        heatmapRange={heatmapRange}
        heatmapWeeks={heatmapWeeks}
        data={data}
        projects={projects}
        sessions={sessions}
        grain={grain}
        theme={theme}
        onOfficialQuota={onOfficialQuota}
        onRetryOfficialQuotaLoad={onRetryOfficialQuotaLoad}
        onQuotaError={onQuotaError}
        onOpenQuotaSettings={onOpenSettingsAnchor}
        onOpenCursor={onOpenCursor}
        onModelClick={onModelClick}
        onSetPrice={onSetPrice}
        onGrain={onGrain}
        onRangeSelect={onRangeSelect}
        onRangeBack={onRangeBack}
        onOpenWorktime={onOpenWorktime}
        onOpenConversations={onOpenConversations}
        onProjectClick={onProjectClick}
        onSessionClick={onSessionClick}
      />

      {showStatus ? (
        <OverviewStatusBar
          costValue={formatUsd(data.cost, data.unpriced)}
          costSourceLine={costSourceLine}
          unpriced={data.unpriced}
          cacheRead={formatCompact(data.cache_read_tokens)}
          cacheCreation={formatCompact(data.cache_creation_tokens)}
          reasoning={formatCompact(data.reasoning_tokens)}
          cacheHitRateLabel={cacheHitRateLabel}
          cacheSavingsLabel={cacheSavingsLabel}
          rate={rate.toLocaleString("zh-CN")}
          spark={spark}
          sparkColor={palette.output}
          updatedAt={formatClock(updatedAt)}
        />
      ) : null}
    </div>
  );
});
