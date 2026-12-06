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
} from "../lib/format";
import {
  channelCountSubtitle,
  filterAndSortProviders,
  nextProviderSort,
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
  ProviderTableHead,
  ProviderTrendPanel,
} from "./ProviderAnalyticsParts";
import { ProviderDetailDrawer } from "./ProviderDetailDrawer";
import { ProviderTableBody } from "./ProviderOtherRow";
import { Segmented } from "./ui/Segmented";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { useI18n, t } from "../i18n/index";

const PROVIDER_DRAWER_TITLE_ID = "provider-detail-drawer-title";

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
}) { const { locale } = useI18n();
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

  const hasUnlabeled = useMemo(
    () => data.by_provider.some((row) => row.channel === "unlabeled"),
    [data.by_provider],
  );
  const effectiveChannelFilter: ProviderChannelFilter =
    channelFilter === "unlabeled" && !hasUnlabeled ? "all" : channelFilter;

  const channelOptions = useMemo(() => {
    const base: { value: ProviderChannelFilter; label: string }[] = [
      { value: "all", label: t("全部") },
      { value: "official", label: t("官方") },
      { value: "relay", label: t("中转") },
    ];
    if (hasUnlabeled) {
      base.push({ value: "unlabeled", label: t("未标注") });
    }
    return base;
  }, [hasUnlabeled, locale]);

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
  const unpricedLink =
    onOpenUnpricedDiagnosis != null ? unpricedKpiLink(data.summary.unpriced_count) : null;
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
        />
        <KpiCard
          icon="tokens"
          tone="cyan"
          label={t("合计 Token")}
          value={formatCompact(displayedTokens(data.summary, basis))}
          title={formatTokens(displayedTokens(data.summary, basis))}
          hint={t("{v0} 次调用 · {v1} 个会话", { v0: formatTokens(data.summary.call_count), v1: formatTokens(data.summary.session_count) })}
        />
        <KpiCard
          icon="cost"
          tone="orange"
          label={t("合计费用")}
          value={costKpi.value}
          title={costKpi.title}
          hint={t("缓存命中率 {v0}", { v0: formatCacheHitRate(data.summary.cache_hit_rate) })}
        />
        <KpiCard
          icon="share"
          tone="cyan"
          label={t("缓存省钱估算")}
          value={savingsKpi.value}
          title={savingsKpi.title}
          hint={t("按输入与缓存读差价估算")}
        />
        <KpiCard
          icon="filter"
          tone="blue"
          label={t("单价未配置")}
          value={t("{v0} 项", { v0: data.summary.unpriced_count })}
          hint={unpricedLink?.hint ? t(unpricedLink.hint) : undefined}
          actionLabel={unpricedLink?.actionLabel}
          onClick={unpricedLink ? onOpenUnpricedDiagnosis : undefined}
        />
      </section>

      {data.summary.channels.length > 0 ? (
        <ProviderChannelStrip
          channels={data.summary.channels}
          activeChannel={effectiveChannelFilter}
          onToggle={toggleChannelCard}
        />
      ) : null}

      <ProviderTrendPanel
        trend={data.trend}
        providers={data.by_provider}
        metric={trendMetric}
        setMetric={setTrendMetric}
        grain={grain}
        setGrain={setGrain}
        theme={theme}
      />

      <section className="panel">
        <div className="panel-head provider-table-head">
          <div>
            <h2>{t("接口明细")}</h2>
            <p className="panel-note">
              {visibleRows.length !== data.by_provider.length
                ? t("已筛出 {v0} / {v1} 个接口；点击行在右侧抽屉查看模型构成与明细调用。", { v0: visibleRows.length, v1: data.by_provider.length })
                : t("横向对比各接口的调用量、缓存复用、估算速度与费用；点击行在右侧抽屉查看详情。")}
            </p>
          </div>
          <div className="provider-table-tools">
            <Segmented
              value={effectiveChannelFilter}
              options={channelOptions}
              ariaLabel={t("按渠道筛选接口")}
              onChange={setChannelFilter}
            />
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
            <ExportButton
              filename={t("接口统计")}
              headers={exportTable.headers}
              rows={exportTable.rows}
              ccusageFilter={filter}
            />
          </div>
        </div>
        {visibleRows.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            {t("点下面一行，在右侧抽屉查看该接口的模型分布与明细调用")}</p>
        ) : null}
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
