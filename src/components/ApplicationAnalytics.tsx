import {
  memo,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { Icon } from "../icons";
import { KpiCard } from "./Kpi";
import type { ResolvedTheme } from "../hooks/useTheme";
import { applicationStackedTrendOption, modelPalette } from "../lib/chartTheme";
import { effectiveRate } from "../lib/effectiveRate";
import { applicationEfficiencyTable, applicationProjectMatrixTable } from "../lib/exportRows";
import { displayedAverageSession, displayedTokens } from "../lib/tokenDisplayBasis";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import {
  formatCacheHitRate,
  formatCompact,
  formatCost,
  formatPercent,
  formatTokens,
  formatUsdAmount,
  formatUsdCompact,
} from "../lib/format";
import type { ApplicationAnalyticsDto, Filter, Grain } from "../types";
import { ApplicationProjectMatrixSection } from "./ApplicationAnalyticsParts";
import { CommitAttributionSummary } from "./CommitAttribution";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { ExportButton } from "./ExportButton";
import { LowCacheHitSessions } from "./LowCacheHitSessions";
import { SourceLabel } from "./SourceIcon";
import { GrainSwitch } from "./ui/GrainSwitch";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { useI18n, t } from "../i18n/index";

const LOW_CACHE_DRAWER_TITLE_ID = "low-cache-hit-drawer-title";

function formatAverage(value: number | null): string {
  return value == null ? "—" : formatCompact(Math.round(value));
}

const emptyAnalytics: ApplicationAnalyticsDto = {
  summary: {
    total_tokens: 0,
    session_count: 0,
    cache_hit_rate: null,
    average_session_tokens: null,
    reasoning_share: null,
    cache_savings_usd: null,
    priced_tokens: 0,
    cost: null,
    unpriced: false,
  },
  by_application: [],
  trend: [],
  projects: [],
};

export const ApplicationAnalytics = memo(function ApplicationAnalytics({
  analytics,
  grain,
  setGrain,
  theme,
  filter,
  revision,
  onOpenConversation,
  onError,
}: {
  analytics: ApplicationAnalyticsDto | null;
  grain: Grain;
  setGrain: (grain: Grain) => void;
  theme: ResolvedTheme;
  filter: Filter;
  revision: string;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) { const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const data = analytics ?? emptyAnalytics;
  const [selectedSource, setSelectedSource] = useState<string | null>(null);
  const drawerBodyRef = useRef<HTMLDivElement>(null);
  const rowRefs = useRef(new Map<string, HTMLTableRowElement>());
  const pendingFocusRef = useRef<string | null>(null);
  const selectedIndex = selectedSource
    ? data.by_application.findIndex((row) => row.source === selectedSource)
    : -1;
  const selected = selectedIndex >= 0 ? data.by_application[selectedIndex] : null;
  const prevSource = selectedIndex > 0 ? data.by_application[selectedIndex - 1].source : null;
  const nextSource =
    selectedIndex >= 0 && selectedIndex < data.by_application.length - 1
      ? data.by_application[selectedIndex + 1].source
      : null;

  function openSourceDrawer(source: string) {
    pendingFocusRef.current = null;
    if (source !== selected?.source && drawerBodyRef.current) {
      drawerBodyRef.current.scrollTop = 0;
    }
    setSelectedSource(source);
  }

  function closeSourceDrawer() {
    if (selected) {
      pendingFocusRef.current = selected.source;
    }
    setSelectedSource(null);
  }

  useLayoutEffect(() => {
    const target = pendingFocusRef.current;
    if (!target || selected != null) {
      return;
    }
    rowRefs.current.get(target)?.focus();
    pendingFocusRef.current = null;
  });

  const option = useMemo(
    () => applicationStackedTrendOption(data.trend, data.by_application, theme, basis),
    [data.trend, data.by_application, theme, basis],
  );
  const efficiencyExport = useMemo(() => applicationEfficiencyTable(data), [data, locale]);
  const matrixExport = useMemo(() => applicationProjectMatrixTable(data), [data, locale]);

  return (
    <div className="stack application-analytics">
      <CommitAttributionSummary key={JSON.stringify([filter, revision])} filter={filter} />
      <section className="kpi-row kpi-row-4">
        <KpiCard
          icon="tokens"
          tone="purple"
          label={t("缓存命中率")}
          value={formatCacheHitRate(data.summary.cache_hit_rate)}
          hint={t("缓存读 ÷（输入 + 缓存读），近似口径；无缓存口径显示无法计算")}
        />
        <KpiCard
          icon="share"
          tone="cyan"
          label={t("缓存省钱估算")}
          value={
            data.summary.cache_savings_usd != null
              ? formatUsdCompact(data.summary.cache_savings_usd, false)
              : "—"
          }
          hint={t("按已定价记录的输入与缓存读单价差估算")}
        />
        <KpiCard
          icon="sessions"
          tone="cyan"
          label={t("平均会话 Token")}
          value={formatAverage(
            displayedAverageSession(
              data.summary.session_count,
              data.summary.average_session_tokens,
              data.summary.non_cache_tokens,
              basis,
            ),
          )}
          hint={`${formatTokens(data.summary.session_count)} ${t("个去重会话")}`}
        />
        <KpiCard
          icon="trend"
          tone="orange"
          label={t("推理占比")}
          value={formatPercent(data.summary.reasoning_share)}
          hint={t("推理 Token ÷ 总 Token")}
        />
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>{t("来源趋势堆叠图")}</h2>
            <p className="panel-note">
              {t("查看各来源在总 Token 中的时间分布。Cursor 为账号用量，不计入上方本机效率卡片。")}</p>
          </div>
          <GrainSwitch value={grain} onChange={setGrain} />
        </div>
        {data.trend.length > 0 ? (
          <>
            <div className="application-trend-legend" role="list">
              {data.by_application.map((application, index) => (
                <span
                  key={application.source}
                  className="application-trend-legend-item"
                  role="listitem"
                >
                  <span
                    className="application-trend-swatch"
                    style={{ background: modelPalette[index % modelPalette.length] }}
                    aria-hidden
                  />
                  <SourceLabel
                    source={application.source}
                    fallback={application.application}
                    size={16}
                  />
                </span>
              ))}
            </div>
            <ExportableChart option={option} style={{ height: 360 }} filename={t("来源趋势图")} />
          </>
        ) : (
          <div className="analytics-empty">
            <EmptyState icon="trend" title={t("当前筛选条件下暂无趋势数据")} />
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>{t("来源效率明细")}</h2>
            <p className="panel-note">
              {t("按来源比较缓存复用、单会话规模与推理开销。Cursor 会话数按账号事件计，不能下钻到对话记录。")}</p>
          </div>
          <ExportButton
            filename={t("来源效率")}
            headers={efficiencyExport.headers}
            rows={efficiencyExport.rows}
          />
        </div>
        {data.by_application.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            {t("点下面一行，在右侧抽屉查看该来源命中率最低的会话")}</p>
        ) : null}
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>{t("来源")}</th>
                <th>{t("总 Token")}</th>
                <th>{t("费用")}</th>
                <th>{t("综合 $/1M")}</th>
                <th>{t("会话数")}</th>
                <th>{t("平均会话 Token")}</th>
                <th>{t("缓存命中率")}</th>
                <th>{t("缓存省钱")}</th>
                <th>{t("推理占比")}</th>
              </tr>
            </thead>
            <tbody>
              {data.by_application.map((row) => (
                <EfficiencyRow
                  key={row.source}
                  source={row.source}
                  application={row.application}
                  totalTokens={row.metrics.total_tokens}
                  shownTokens={displayedTokens(
                    {
                      total_tokens: row.metrics.total_tokens,
                      non_cache_tokens: row.metrics.non_cache_tokens,
                    },
                    basis,
                  )}
                  cost={row.metrics.cost}
                  unpriced={row.metrics.unpriced}
                  pricedTokens={row.metrics.priced_tokens}
                  sessionCount={row.metrics.session_count}
                  averageSessionTokens={displayedAverageSession(
                    row.metrics.session_count,
                    row.metrics.average_session_tokens,
                    row.metrics.non_cache_tokens,
                    basis,
                  )}
                  cacheHitRate={row.metrics.cache_hit_rate}
                  cacheSavingsUsd={row.metrics.cache_savings_usd ?? null}
                  reasoningShare={row.metrics.reasoning_share}
                  selected={selected?.source === row.source}
                  rowRef={(node) => {
                    if (node) {
                      rowRefs.current.set(row.source, node);
                    } else {
                      rowRefs.current.delete(row.source);
                    }
                  }}
                  onSelect={() => openSourceDrawer(row.source)}
                />
              ))}
              {data.by_application.length === 0 ? (
                <tr>
                  <td colSpan={9} className="analytics-empty">
                    <EmptyState icon="source" title={t("暂无来源数据")} />
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </section>

      <ApplicationProjectMatrixSection data={data} matrixExport={matrixExport} />

      {selected ? (
        <SideDrawer
          titleId={LOW_CACHE_DRAWER_TITLE_ID}
          backdropTestId="low-cache-hit-backdrop"
          onClose={closeSourceDrawer}
        >
          <LowCacheHitSessions
            titleId={LOW_CACHE_DRAWER_TITLE_ID}
            bodyRef={drawerBodyRef}
            headerActions={
              <SideDrawerToolbar
                nav={
                  data.by_application.length > 1
                    ? {
                        groupLabel: t("切换来源"),
                        prevLabel: t("上一来源"),
                        nextLabel: t("下一来源"),
                        canPrev: prevSource != null,
                        canNext: nextSource != null,
                        onPrev: () => {
                          if (prevSource) {
                            openSourceDrawer(prevSource);
                          }
                        },
                        onNext: () => {
                          if (nextSource) {
                            openSourceDrawer(nextSource);
                          }
                        },
                      }
                    : undefined
                }
                closeLabel={t("关闭低命中会话")}
                onClose={closeSourceDrawer}
              />
            }
            filter={filter}
            source={selected.source}
            application={selected.application}
            revision={revision}
            onOpenConversation={onOpenConversation}
            onError={onError}
          />
        </SideDrawer>
      ) : null}
    </div>
  );
});

function EfficiencyRow({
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
