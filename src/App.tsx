import { Suspense, useCallback, useMemo, useState } from "react";
import type { ReportPosition } from "./components/ReportPage";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { InlinePriceDialog } from "./components/InlinePriceDialog";
import { LoadingOverlay } from "./components/LoadingOverlay";
import { Sidebar } from "./components/Sidebar";
import { Topbar } from "./components/Topbar";
import { TokenDisplayBasisProvider } from "./components/TokenDisplayBasis";
import { useFilterPresets } from "./hooks/useFilterPresets";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";
import { useOfficialQuotaUpdates } from "./hooks/useOfficialQuotaUpdates";
import { useOnboardingChecklist } from "./hooks/useOnboardingChecklist";
import { useOverviewLayout } from "./hooks/useOverviewLayout";
import { usePinnedRanges } from "./hooks/usePinnedRanges";
import { useTheme } from "./hooks/useTheme";
import { useUsageData } from "./hooks/useUsageData";
import {
  loadTokenDisplayBasis,
  saveTokenDisplayBasis,
  type TokenDisplayBasis,
} from "./lib/tokenDisplayBasis";
import { rawModelName, rawProjectName } from "./lib/filterChips";
import type { InlinePriceTarget } from "./lib/inlinePrice";
import { diffDimensionPatch } from "./lib/lentFilters";
import { parseWorktimeDay } from "./lib/viewHash";
import {
  LazyApplicationAnalytics,
  LazyBreakdown,
  LazyConversations,
  LazyCursorAccountUsagePanel,
  LazyCursorPanel,
  LazyCursorSessionPanel,
  LazyGlobalInstructionPanel,
  LazyOverview,
  LazyProviderAnalytics,
  LazySettings,
  LazyTrend,
  LazyReportPage,
  LazyCommandPalette,
  LazyWorkTimeline,
  LazyWorkNotes,
} from "./views/lazyViews";
import { ViewFallback } from "./views/ViewFallback";
import { useI18n, t } from "./i18n/index";

export default function App() {
  useI18n();
  const [tokenBasis, setTokenBasisState] = useState(loadTokenDisplayBasis);
  const data = useUsageData({ initialTokenBasis: tokenBasis });
  const { theme, mode: themeMode, setMode: setThemeMode } = useTheme();
  const { layout: overviewLayout, setLayout: setOverviewLayout } = useOverviewLayout();
  const onboarding = useOnboardingChecklist();
  const filterPresets = useFilterPresets();
  const pinnedRanges = usePinnedRanges();
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [inlinePriceTarget, setInlinePriceTarget] = useState<InlinePriceTarget | null>(null);
  const { view } = data;
  const [reportReturn, setReportReturn] = useState<ReportPosition>();
  const detectedSources = useMemo(
    () => data.diagnostics.filter((row) => row.detected).map((row) => row.source),
    [data.diagnostics],
  );
  useOfficialQuotaUpdates(data.setOfficialQuota);

  const handleOpenSettings = useCallback(() => {
    setPaletteOpen(false);
    data.navigate("settings");
  }, [data]);
  const handleTogglePalette = useCallback(() => setPaletteOpen((open) => !open), []);
  const handleToggleTheme = useCallback(() => {
    setThemeMode(theme === "dark" ? "light" : "dark");
  }, [setThemeMode, theme]);
  const handleRefresh = useCallback(() => {
    void data.runIngest("刷新");
  }, [data]);

  useKeyboardShortcuts({
    onNavigate: data.navigate,
    onOpenSettings: handleOpenSettings,
    onToggleCommandPalette: handleTogglePalette,
    onRefresh: handleRefresh,
    onClearFilters: data.clearDimensionFilters,
  });

  const changeTokenBasis = useCallback(
    (next: TokenDisplayBasis) => {
      setTokenBasisState(next);
      saveTokenDisplayBasis(next);
      void data.setTokenBasis(next);
    },
    [data],
  );

  return (
    <TokenDisplayBasisProvider basis={tokenBasis}>
    <div className="app">
      <Sidebar
        view={view}
        busy={data.ingestProgressVisible || data.rebuilding !== null || data.purging !== null}
        catalogSyncing={data.catalogSyncing}
        progressPercent={
          data.ingestProgressVisible
            ? data.ingestProgressPercent
            : data.catalogSyncing
              ? data.catalogProgressPercent
              : null
        }
        connected={data.connected}
        partial={Boolean(data.lastIngestReport?.partial_success)}
        status={data.status}
        theme={theme}
        onToggleTheme={handleToggleTheme}
        onOpenPalette={handleTogglePalette}
        onNavigate={data.navigate}
      />
      <div className="workspace">
        <Topbar
          key={view}
          view={view}
          filter={data.filter}
          preset={data.preset}
          lentFilter={data.lentFilter}
          options={data.options}
          disabled={data.loading}
          refreshDisabled={data.busy}
          filterPresets={filterPresets.presets}
          pinnedRanges={pinnedRanges.pinnedRanges}
          onNavigate={data.navigate}
          onPreset={data.applyPreset}
          onChange={data.applyFilter}
          onExplicitDimensionChange={data.applyExplicitDimension}
          onRemoveChip={data.removeFilterChip}
          onClearDimensions={data.clearDimensionFilters}
          onClearLentFilters={data.clearLentFilters}
          onClearLentRange={data.clearLentRange}
          onTogglePinRange={pinnedRanges.togglePin}
          onUnpinRange={pinnedRanges.unpin}
          onRangeBack={data.canGoBack ? data.popRange : undefined}
          onRefresh={() => data.runIngest("刷新")}
          onApplyFilterPreset={data.applyFilterPreset}
          onSaveFilterPreset={filterPresets.savePreset}
          onDeleteFilterPreset={filterPresets.removePreset}
          tokenBasis={tokenBasis}
          onTokenBasisChange={changeTokenBasis}
        />
        <main className="main">
          <LoadingOverlay
            active={
              data.loading &&
              !data.viewHasData &&
              view !== "conversations" &&
              view !== "cursor" &&
              view !== "cursor-sessions" &&
              view !== "instructions" &&
              view !== "worktime" &&
              view !== "report" &&
              view !== "work-notes"
            }
          >
            <ErrorBoundary key={view} fullscreen={false}>
              <Suspense fallback={<ViewFallback />}>
                {view === "overview" ? (
                  <LazyOverview
                    overview={data.overview}
                    billingWindows={data.billingWindows}
                    officialQuota={data.officialQuota}
                    officialQuotaError={data.officialQuotaError}
                    cursorAccountUsage={data.cursorAccountUsage}
                    previous={data.previous}
                    trend={data.trend}
                    heatmap={data.heatmap}
                    heatmapRange={data.heatmapRange}
                    models={data.models}
                    projects={data.projects}
                    sessions={data.sessions}
                    grain={data.grain}
                    preset={data.preset}
                    updatedAt={data.updatedAt}
                    live={data.connected}
                    theme={theme}
                    onGrain={data.setGrain}
                    onOpenConversations={() => data.openConversations()}
                    onOpenUnpricedDiagnosis={data.openUnpricedDiagnosis}
                    onOpenScanPaths={data.openScanPathSettings}
                    onOpenBudgetSettings={data.openBudgetSettings}
                    onOpenOfficialQuotaSettings={data.openOfficialQuotaSettings}
                    onOpenSettingsAnchor={data.openSettingsAnchor}
                    onOpenCursor={() => data.navigate("cursor")}
                    onOpenReport={() => data.navigate("report")}
                    budgetStatus={data.budgetStatus}
                    onboardingDismissed={onboarding.dismissed}
                    onDismissOnboarding={onboarding.dismiss}
                    optionSources={data.options.sources}
                    ingestSources={data.lastIngestReport?.sources}
                    diagnostics={data.diagnostics}
                    presenceRevision={data.sessionsRevision + data.restoreRevision}
                    onProjectClick={(project) =>
                      data.applyLentFilter(
                        { projects: [rawProjectName(project)] },
                        { origin: "rank" },
                      )
                    }
                    onOpenWorktime={data.openWorktime}
                    onRangeSelect={data.drillRange}
                    onRangeBack={data.canGoBack ? data.popRange : undefined}
                    onModelClick={(model) =>
                      data.applyLentFilter(
                        { models: [rawModelName(model)] },
                        { origin: "chart" },
                      )
                    }
                    onSetPrice={setInlinePriceTarget}
                    onSessionClick={(session) => data.openConversations(session)}
                    layout={overviewLayout}
                    onLayoutChange={setOverviewLayout}
                    onHiddenOfficialProvidersChange={(hidden) => {
                      void data.setHiddenOfficialProviders(hidden);
                    }}
                    detectedSources={detectedSources}
                    onOfficialQuota={data.setOfficialQuota}
                    onRetryOfficialQuotaLoad={data.retryOfficialQuotaLoad}
                    onQuotaError={data.reportError}
                  />
                ) : null}
                {view === "trend" ? (
                  <LazyTrend
                    grain={data.grain}
                    setGrain={data.setGrain}
                    points={data.trend}
                    theme={theme}
                    filter={data.filter}
                    revision={`${data.sessionsRevision}-${data.pricingRevision}`}
                    onRangeSelect={data.drillRange}
                    onRangeBack={data.canGoBack ? data.popRange : undefined}
                    onOpenConversation={(session) => data.openConversations(session)}
                    onError={data.reportError}
                  />
                ) : null}
                {view === "application" ? (
                  <LazyApplicationAnalytics
                    analytics={data.applicationAnalytics}
                    grain={data.grain}
                    setGrain={data.setGrain}
                    theme={theme}
                    filter={data.filter}
                    revision={`${data.sessionsRevision}-${data.pricingRevision}`}
                    onOpenConversation={(session) => data.openConversations(session)}
                    onError={data.reportError}
                  />
                ) : null}
                {view === "provider" ? (
                  <LazyProviderAnalytics
                    analytics={data.providerAnalytics}
                    grain={data.grain}
                    setGrain={data.setGrain}
                    theme={theme}
                    filter={data.filter}
                    revision={`${data.sessionsRevision}-${data.pricingRevision}`}
                    onApplyGlobalProvider={(provider) =>
                      data.applyExplicitDimension("provider", [provider])
                    }
                    onOpenConversation={(session) => data.openConversations(session)}
                    onOpenUnpricedDiagnosis={data.openUnpricedDiagnosis}
                    onSetPrice={setInlinePriceTarget}
                    onError={data.reportError}
                  />
                ) : null}
                {["model", "project"].includes(view) ? (
                  <LazyBreakdown
                    key={view}
                    title={view === "model" ? t("按模型") : t("按项目")}
                    icon={view === "model" ? "model" : "project"}
                    dimension={view === "model" ? "model" : "project"}
                    rows={data.breakdown}
                    filter={data.filter}
                    revision={`${data.sessionsRevision}-${data.pricingRevision}`}
                    theme={theme}
                    onOpenConversation={(session) => data.openConversations(session)}
                    onOpenUnpricedDiagnosis={data.openUnpricedDiagnosis}
                    onFilterItem={(name, origin) =>
                      data.applyLentFilter(
                        view === "model"
                          ? { models: [rawModelName(name)] }
                          : { projects: [rawProjectName(name)] },
                        { origin },
                      )
                    }
                    onSetPrice={setInlinePriceTarget}
                    onError={data.reportError}
                  />
                ) : null}
                {view === "cursor" ? (
                  <div className="stack">
                    <LazyCursorAccountUsagePanel
                      theme={theme}
                      autoRefresh={data.cursorAccountAutoRefresh}
                      revision={data.cursorAccountRevision}
                      autoRefreshError={data.cursorAccountRefreshError}
                      onRefresh={data.refreshCursorAccount}
                    />
                    <LazyCursorPanel
                      summary={data.codeVolume}
                      loading={data.codeVolumeLoading}
                      theme={theme}
                    />
                  </div>
                ) : null}
                {view === "cursor-sessions" ? (
                  <LazyCursorSessionPanel
                    summary={data.cursorSessionSummary}
                    loading={data.cursorSessionLoading}
                    theme={theme}
                    revision={data.sessionsRevision}
                    onError={data.reportError}
                    onOpenConversation={(session) => data.openConversations(session)}
                  />
                ) : null}
                {view === "conversations" ? (
                  <LazyConversations
                    key={data.conversationsResetKey}
                    filter={data.filter}
                    revision={data.sessionsRevision + data.pricingRevision}
                    focus={data.conversationFocus}
                    onFocusConsumed={data.clearConversationFocus}
                    onOpenRemoteServerSettings={data.openRemoteServerSettings}
                    onSessionsMutated={data.bumpSessionsRevision}
                    onError={data.reportError}
                  />
                ) : null}
                {view === "report" ? (
                  <LazyReportPage
                    initial={reportReturn}
                    onOpenDay={(day, position) => {
                      setReportReturn(position);
                      data.openWorktime(day);
                    }}
                    onResume={() => setReportReturn(undefined)}
                  />
                ) : null}
                {view === "work-notes" ? <LazyWorkNotes /> : null}
                {view === "worktime" ? (
                  <LazyWorkTimeline
                    key={data.worktimeNavigationKey}
                    initialDay={data.worktimeDay ?? parseWorktimeDay(window.location.hash)}
                    revision={data.sessionsRevision + data.pricingRevision}
                    onSessionClick={(session) => data.openConversations(session)}
                  />
                ) : null}
                {view === "instructions" ? <LazyGlobalInstructionPanel /> : null}
                {view === "settings" ? (
                  <LazySettings
                    prices={data.prices}
                    diagnostics={data.diagnostics}
                    ingestReport={data.lastIngestReport}
                    conversationIssues={data.conversationIssues}
                    rebuilding={data.rebuilding}
                    purging={data.purging}
                    operationBusy={data.busy}
                    observedModels={data.options.models}
                    budgetStatus={data.budgetStatus}
                    savingBudget={data.savingBudget}
                    restoreRevision={data.restoreRevision}
                    pricingRevision={data.pricingRevision}
                    onChange={data.setPrices}
                    onRebuild={data.runRebuild}
                    onPurgeArchived={data.runPurgeArchived}
                    onSave={(prices) => {
                      void data.savePrices(prices).catch(() => undefined);
                    }}
                    onScanPathsSaved={() => {
                      void data.runIngest("刷新");
                    }}
                    onPriceSnapshotChanged={() => {
                      void data.invalidatePricing().catch(data.reportError);
                    }}
                    onBackupRestored={() => {
                      void data.reloadAfterRestore().catch(() => undefined);
                    }}
                    onClearCursorAccountUsage={data.clearCursorAccountUsage}
                    onSaveBudget={(config) => {
                      void data.saveBudget(config).catch(() => undefined);
                    }}
                    officialQuota={data.officialQuota}
                    onOfficialQuota={data.setOfficialQuota}
                    onQuotaError={data.reportError}
                    overviewLayout={overviewLayout}
                    onOverviewLayoutChange={setOverviewLayout}
                    onHiddenOfficialProvidersChange={(hidden) => {
                      void data.setHiddenOfficialProviders(hidden);
                    }}
                    themeMode={themeMode}
                    autoRefresh={data.autoRefresh}
                    cursorAccountAutoRefresh={data.cursorAccountAutoRefresh}
                    cursorAccountRefreshError={data.cursorAccountRefreshError}
                    onThemeModeChange={setThemeMode}
                    onAutoRefreshChange={data.setAutoRefresh}
                    onCursorAccountAutoRefreshChange={data.setCursorAccountAutoRefresh}
                  />
                ) : null}
              </Suspense>
            </ErrorBoundary>
          </LoadingOverlay>
        </main>
      </div>
      {paletteOpen ? (
        <Suspense fallback={null}>
          <LazyCommandPalette
            open={paletteOpen}
            view={view}
            filter={data.filter}
            options={data.options}
            filterPresets={filterPresets.presets}
            onClose={() => setPaletteOpen(false)}
            onNavigate={data.navigate}
            onOpenSettingsAnchor={data.openSettingsAnchor}
            onRefresh={handleRefresh}
            onClearFilters={data.clearDimensionFilters}
            onRestoreOnboarding={() => {
              onboarding.restore();
              data.navigate("overview");
            }}
            onApplyFilterPreset={data.applyFilterPreset}
            onApplyDimensionFilter={(nextFilter, targetView) => {
              if (targetView !== view) {
                data.applyLentFilter(diffDimensionPatch(data.filter, nextFilter), {
                  targetView,
                  origin: "deeplink",
                });
              } else {
                data.applyFilter(nextFilter);
              }
            }}
            onOpenConversation={(session) => data.openConversations(session)}
            onApplyRangePreset={data.applyPreset}
            onSetThemeMode={setThemeMode}
            onRefreshOfficialQuota={() => {
              void data.refreshOfficialQuota().catch(data.reportError);
            }}
            onOpenReportShare={() => data.navigate("report")}
          />
        </Suspense>
      ) : null}
      {inlinePriceTarget ? (
        <InlinePriceDialog
          target={inlinePriceTarget}
          loadPrices={data.loadPrices}
          onSavePrices={data.savePrices}
          onClose={() => setInlinePriceTarget(null)}
        />
      ) : null}
    </div>
    </TokenDisplayBasisProvider>
  );
}
