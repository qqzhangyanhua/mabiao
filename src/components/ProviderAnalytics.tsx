import { memo, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import type { ResolvedTheme } from "../hooks/useTheme";
import type { ProviderTrendMetric } from "../lib/chartTheme";
import { providerAnalyticsTable } from "../lib/exportRows";
import {
  formatCacheHitRate,
  formatCompact,
  formatTokens,
  formatUsdKpi,
  providerChannelLabel,
} from "../lib/format";
import {
  channelCountSubtitle,
  filterAndSortProviders,
  nextProviderSort,
  providerKpiSparks,
  type ProviderChannelFilter,
  type ProviderSortKey,
} from "../lib/providerAnalytics";
import { foldLongTail, summarizeProviderOther } from "../lib/longTail";
import { unpricedKpiLink } from "../lib/unpricedKpi";
import { displayedShare, displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import type {
  Filter,
  Grain,
  ProviderAnalyticsDto,
  ProviderChannelSummary,
  ProviderRow,
  SortDir,
} from "../types";
import { ExportButton } from "./ExportButton";
import { KpiCard } from "./Kpi";
import {
  ProviderChannelStrip,
  ProviderDonutPanel,
  ProviderTableHead,
  ProviderTrendPanel,
  ProviderUnpricedCard,
} from "./ProviderAnalyticsParts";
import { ProviderDetailDrawer } from "./ProviderDetailDrawer";
import { ProviderTableBody } from "./ProviderOtherRow";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { useI18n, t } from "../i18n/index";

const PROVIDER_DRAWER_TITLE_ID = "provider-detail-drawer-title";
const SEARCH_THRESHOLD = 5;

const EMPTY_ANALYTICS: ProviderAnalyticsDto = {
  summary: {
    provider_count: 0,
    call_count: 0,
    session_count: 0,
    total_tokens: 0,
    cost: null,
    cache_savings_usd: null,
    unpriced_count: 0,
    cache_hit_rate: null,
    channels: [],
  },
  by_provider: [],
  trend: [],
};

export const ProviderAnalytics = memo(function ProviderAnalytics({
  analytics,
  grain,
  setGrain,
  theme,
  filter,
  revision,
  onApplyGlobalProvider,
  onOpenConversation,
  onOpenUnpricedDiagnosis,
  onSetPrice,
  onError,
}: {
  analytics: ProviderAnalyticsDto | null;
  grain: Grain;
  setGrain: (grain: Grain) => void;
  theme: ResolvedTheme;
  filter: Filter;
  revision: string;
  onApplyGlobalProvider?: (provider: string) => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onOpenUnpricedDiagnosis?: () => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onError?: (error: unknown) => void;
}) {
  const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const data = analytics ?? EMPTY_ANALYTICS;
  const [trendMetric, setTrendMetric] = useState<ProviderTrendMetric>("tokens");
  const [channelFilter, setChannelFilter] = useState<ProviderChannelFilter>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<ProviderSortKey>("total_tokens");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const [selectedProvider, setSelectedProvider] = useState<string | null>(null);
  const [otherExpanded, setOtherExpanded] = useState(false);
  const drawerBodyRef = useRef<HTMLDivElement>(null);
  const rowRefs = useRef(new Map<string, HTMLTableRowElement>());
  const pendingFocusRef = useRef<string | null>(null);

  const hasChannel = useMemo(
    () => (channel: ProviderChannelSummary["channel"]) =>
      data.summary.channels.some((item) => item.channel === channel),
    [data.summary.channels],
  );
  const effectiveChannelFilter: ProviderChannelFilter =
    channelFilter !== "all" && !hasChannel(channelFilter) ? "all" : channelFilter;

  const visibleRows = useMemo(
    () =>
      filterAndSortProviders(
        data.by_provider,
        effectiveChannelFilter,
        search,
        sortBy,
        sortDir,
        basis,
      ),
    [data.by_provider, effectiveChannelFilter, search, sortBy, sortDir, basis],
  );
  const canFoldTail =
    search.trim().length === 0 && sortBy === "total_tokens" && sortDir === "desc";
  const folded = useMemo(
    () =>
      canFoldTail
        ? foldLongTail(visibleRows, (row) => displayedShare(row, basis))
        : { head: visibleRows, tail: [] as ProviderRow[] },
    [canFoldTail, visibleRows, basis],
  );
  const otherSummary = useMemo(
    () => (folded.tail.length > 0 ? summarizeProviderOther(folded.tail, basis) : null),
    [folded.tail, basis],
  );

  const sparks = useMemo(() => providerKpiSparks(data.trend), [data.trend]);

  const selectedIndex =
    selectedProvider != null
      ? visibleRows.findIndex((row) => row.provider === selectedProvider)
      : -1;
  const selectedRow =
    selectedIndex >= 0
      ? visibleRows[selectedIndex]
      : selectedProvider != null
        ? (data.by_provider.find((row) => row.provider === selectedProvider) ?? null)
        : null;
  const prevProvider = selectedIndex > 0 ? visibleRows[selectedIndex - 1].provider : null;
  const nextProvider =
    selectedIndex >= 0 && selectedIndex < visibleRows.length - 1
      ? visibleRows[selectedIndex + 1].provider
      : null;

  function openDrawer(provider: string) {
    pendingFocusRef.current = null;
    if (folded.tail.some((row) => row.provider === provider)) {
      setOtherExpanded(true);
    }
    if (provider !== selectedRow?.provider && drawerBodyRef.current) {
      drawerBodyRef.current.scrollTop = 0;
    }
    setSelectedProvider(provider);
  }

  function closeDrawer() {
    if (selectedRow) {
      pendingFocusRef.current = selectedRow.provider;
    }
    setSelectedProvider(null);
  }

  useLayoutEffect(() => {
    const target = pendingFocusRef.current;
    if (target == null || selectedRow != null) {
      return;
    }
    rowRefs.current.get(target)?.focus();
    pendingFocusRef.current = null;
  });

  function toggleSort(column: ProviderSortKey) {
    const next = nextProviderSort(sortBy, sortDir, column);
    setSortBy(next.sortBy);
    setSortDir(next.sortDir);
  }

  function toggleChannelCard(channel: ProviderChannelSummary["channel"]) {
    setChannelFilter((current) => (current === channel ? "all" : channel));
  }

  const costKpi = formatUsdKpi(data.summary.cost, data.summary.cost == null);
  const savingsKpi = formatUsdKpi(
    data.summary.cache_savings_usd ?? null,
    data.summary.cache_savings_usd == null,
  );
  const unpricedLink = unpricedKpiLink(data.summary.unpriced_count);
  const showUnpriced = data.summary.unpriced_count > 0;
  const showChannels = data.summary.channels.length > 0;
  const showSearch = data.by_provider.length > SEARCH_THRESHOLD || search.trim().length > 0;
  const exportTable = useMemo(() => providerAnalyticsTable(visibleRows), [visibleRows, locale]);

  return (
    <div className="stack provider-analytics">
      <section className="kpi-row provider-kpis">
        <KpiCard
          icon="provider"
          tone="purple"
          label={t("覆盖接口")}
          value={formatTokens(data.summary.provider_count)}
          hint={channelCountSubtitle(data.summary.channels)}
          spark={sparks.providers}
        />
        <KpiCard
          icon="tokens"
          tone="cyan"
          label={t("合计 Token")}
          value={formatCompact(displayedTokens(data.summary, basis))}
          title={formatTokens(displayedTokens(data.summary, basis))}
          hint={t("{v0} 次调用 · {v1} 个会话", {
            v0: formatTokens(data.summary.call_count),
            v1: formatTokens(data.summary.session_count),
          })}
          spark={sparks.tokens}
        />
        <KpiCard
          icon="cost"
          tone="orange"
          label={t("合计费用")}
          value={costKpi.value}
          title={costKpi.title}
          hint={t("缓存命中率 {v0}", { v0: formatCacheHitRate(data.summary.cache_hit_rate) })}
          spark={sparks.cost}
        />
        <KpiCard
          icon="share"
          tone="green"
          label={t("缓存省钱估算")}
          value={savingsKpi.value}
          title={savingsKpi.title}
          hint={t("按输入与缓存读差价估算")}
          spark={sparks.savings}
        />
      </section>

      {showUnpriced || showChannels ? (
        <section
          className={
            showUnpriced && showChannels
              ? "provider-mid-band has-both"
              : "provider-mid-band"
          }
        >
          {showUnpriced ? (
            <ProviderUnpricedCard
              count={data.summary.unpriced_count}
              hint={unpricedLink?.hint ? t(unpricedLink.hint) : undefined}
              actionLabel={
                onOpenUnpricedDiagnosis && unpricedLink?.actionLabel
                  ? unpricedLink.actionLabel
                  : undefined
              }
              onOpen={onOpenUnpricedDiagnosis}
            />
          ) : null}
          {showChannels ? (
            <ProviderChannelStrip
              channels={data.summary.channels}
              activeChannel={effectiveChannelFilter}
              onToggle={toggleChannelCard}
            />
          ) : null}
        </section>
      ) : null}

      <section className="provider-charts-grid">
        <ProviderTrendPanel
          trend={data.trend}
          providers={data.by_provider}
          metric={trendMetric}
          setMetric={setTrendMetric}
          grain={grain}
          setGrain={setGrain}
          theme={theme}
        />
        <ProviderDonutPanel
          providers={data.by_provider}
          totalTokens={displayedTokens(data.summary, basis)}
          totalCost={data.summary.cost}
          metric={trendMetric}
          theme={theme}
          onSelectProvider={openDrawer}
        />
      </section>

      <section className="panel provider-table-panel">
        <div className="panel-head provider-table-head">
          <div className="provider-table-title">
            <h2>{t("接口明细")}</h2>
            {effectiveChannelFilter !== "all" ? (
              <button
                type="button"
                className="provider-channel-reset"
                onClick={() => setChannelFilter("all")}
                title={t("清除筛选")}
              >
                <span>{t("渠道：{v0}", { v0: providerChannelLabel(effectiveChannelFilter) })}</span>
                <Icon name="close" size={11} />
              </button>
            ) : null}
          </div>
          <div className="provider-table-tools">
            {showSearch ? (
              <label className="search-field provider-search">
                <Icon name="search" size={14} />
                <input
                  type="search"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  placeholder={t("搜接口、模型或来源…")}
                  aria-label={t("搜索接口")}
                />
              </label>
            ) : null}
            <ExportButton
              filename={t("接口统计")}
              headers={exportTable.headers}
              rows={exportTable.rows}
              ccusageFilter={filter}
            />
          </div>
        </div>
        <div className="table-scroll">
          <table className="provider-table">
            <ProviderTableHead sortBy={sortBy} sortDir={sortDir} onSort={toggleSort} />
            <ProviderTableBody
              head={folded.head}
              tail={folded.tail}
              otherSummary={otherSummary}
              otherExpanded={otherExpanded}
              onToggleOther={() => setOtherExpanded((current) => !current)}
              hasAnyProviders={data.by_provider.length > 0}
              selectedProvider={selectedRow?.provider ?? null}
              onRowRef={(provider, node) => {
                if (node) {
                  rowRefs.current.set(provider, node);
                } else {
                  rowRefs.current.delete(provider);
                }
              }}
              onSelectProvider={openDrawer}
            />
          </table>
        </div>
      </section>

      {selectedRow ? (
        <SideDrawer
          titleId={PROVIDER_DRAWER_TITLE_ID}
          backdropTestId="provider-detail-backdrop"
          onClose={closeDrawer}
        >
          <ProviderDetailDrawer
            row={selectedRow}
            titleId={PROVIDER_DRAWER_TITLE_ID}
            bodyRef={drawerBodyRef}
            headerActions={
              <SideDrawerToolbar
                nav={
                  visibleRows.length > 1
                    ? {
                        groupLabel: t("切换接口"),
                        prevLabel: t("上一接口"),
                        nextLabel: t("下一接口"),
                        canPrev: prevProvider != null,
                        canNext: nextProvider != null,
                        onPrev: () => {
                          if (prevProvider != null) {
                            openDrawer(prevProvider);
                          }
                        },
                        onNext: () => {
                          if (nextProvider != null) {
                            openDrawer(nextProvider);
                          }
                        },
                      }
                    : undefined
                }
                closeLabel={t("关闭接口详情")}
                onClose={closeDrawer}
              />
            }
            filter={filter}
            revision={revision}
            onApplyGlobalProvider={onApplyGlobalProvider}
            onOpenConversation={onOpenConversation}
            onSetPrice={onSetPrice}
            onError={onError}
          />
        </SideDrawer>
      ) : null}
    </div>
  );
});
