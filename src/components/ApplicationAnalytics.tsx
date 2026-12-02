import { CommitAttributionSummary } from "./CommitAttribution";
import {
  memo,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from "react";
import { Icon } from "../icons";
import { applicationStackedTrendOption, modelPalette } from "../lib/chartTheme";
import type { ResolvedTheme } from "../hooks/useTheme";
import {
  formatCacheHitRate,
  formatCompact,
  formatPercent,
  formatTokens,
  projectLabel,
} from "../lib/format";
import { applicationEfficiencyTable, applicationProjectMatrixTable } from "../lib/exportRows";
import type { ApplicationAnalyticsDto, Filter, Grain } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { ExportableChart } from "./ExportableChart";
import { LowCacheHitSessions } from "./LowCacheHitSessions";
import { SourceLabel } from "./SourceIcon";
import { GrainSwitch } from "./ui/GrainSwitch";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";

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
}) {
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
    () => applicationStackedTrendOption(data.trend, data.by_application, theme),
    [data.trend, data.by_application, theme],
  );
  const maxProjectCell = Math.max(
    0,
    ...data.projects.flatMap((row) =>
      data.by_application.map((application) => row.values[application.source] ?? 0),
    ),
  );
  const efficiencyExport = applicationEfficiencyTable(data);
  const matrixExport = applicationProjectMatrixTable(data);

  return (
    <div className="stack application-analytics">
      <CommitAttributionSummary key={JSON.stringify([filter, revision])} filter={filter} />
      <section className="efficiency-cards">
        <article className="efficiency-card tone-purple">
          <span className="efficiency-label">
            <Icon name="tokens" size={14} /> 缓存命中率
          </span>
          <strong>{formatCacheHitRate(data.summary.cache_hit_rate)}</strong>
          <small>缓存读 ÷（输入 + 缓存读），近似口径；无缓存口径显示无法计算</small>
        </article>
        <article className="efficiency-card tone-cyan">
          <span className="efficiency-label">
            <Icon name="sessions" size={14} /> 平均会话 Token
          </span>
          <strong>{formatAverage(data.summary.average_session_tokens)}</strong>
          <small>{formatTokens(data.summary.session_count)} 个去重会话</small>
        </article>
        <article className="efficiency-card tone-orange">
          <span className="efficiency-label">
            <Icon name="trend" size={14} /> 推理占比
          </span>
          <strong>{formatPercent(data.summary.reasoning_share)}</strong>
          <small>推理 Token ÷ 总 Token</small>
        </article>
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>来源趋势堆叠图</h2>
            <p className="panel-note">
              查看各来源在总 Token 中的时间分布。Cursor 为账号用量，不计入上方本机效率卡片。
            </p>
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
            <ExportableChart option={option} style={{ height: 360 }} filename="来源趋势图" />
          </>
        ) : (
          <div className="analytics-empty">
            <EmptyState icon="trend" title="当前筛选条件下暂无趋势数据" />
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>来源效率明细</h2>
            <p className="panel-note">
              按来源比较缓存复用、单会话规模与推理开销。Cursor
              会话数按账号事件计，不能下钻到对话记录。
            </p>
          </div>
          <ExportButton
            filename="来源效率"
            headers={efficiencyExport.headers}
            rows={efficiencyExport.rows}
          />
        </div>
        {data.by_application.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            点下面一行，在右侧抽屉查看该来源命中率最低的会话
          </p>
        ) : null}
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>来源</th>
                <th>总 Token</th>
                <th>会话数</th>
                <th>平均会话 Token</th>
                <th>缓存命中率</th>
                <th>推理占比</th>
              </tr>
            </thead>
            <tbody>
              {data.by_application.map((row) => (
                <EfficiencyRow
                  key={row.source}
                  source={row.source}
                  application={row.application}
                  totalTokens={row.metrics.total_tokens}
                  sessionCount={row.metrics.session_count}
                  averageSessionTokens={row.metrics.average_session_tokens}
                  cacheHitRate={row.metrics.cache_hit_rate}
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
                  <td colSpan={6} className="analytics-empty">
                    <EmptyState icon="source" title="暂无来源数据" />
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>来源 × 项目交叉统计</h2>
            <p className="panel-note">
              行按项目总 Token 排序，颜色越深表示该来源在项目中的消耗越高。
            </p>
          </div>
          <ExportButton
            filename="来源项目交叉"
            headers={matrixExport.headers}
            rows={matrixExport.rows}
          />
        </div>
        <div className="table-scroll cross-table-wrap">
          <table className="cross-table">
            <thead>
              <tr>
                <th className="sticky-col">项目</th>
                {data.by_application.map((application) => (
                  <th key={application.source}>
                    <SourceLabel
                      source={application.source}
                      fallback={application.application}
                      size={14}
                    />
                  </th>
                ))}
                <th>总计</th>
              </tr>
            </thead>
            <tbody>
              {data.projects.map((row) => (
                <tr key={row.project}>
                  <td className="sticky-col" title={row.project}>
                    {projectLabel(row.project)}
                  </td>
                  {data.by_application.map((application) => {
                    const value = row.values[application.source] ?? 0;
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
                    <strong>{formatCompact(row.total_tokens)}</strong>
                  </td>
                </tr>
              ))}
              {data.projects.length === 0 ? (
                <tr>
                  <td colSpan={data.by_application.length + 2} className="analytics-empty">
                    <EmptyState icon="project" title="暂无项目交叉数据" />
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </section>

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
                        groupLabel: "切换来源",
                        prevLabel: "上一来源",
                        nextLabel: "下一来源",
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
                closeLabel="关闭低命中会话"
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
  sessionCount,
  averageSessionTokens,
  cacheHitRate,
  reasoningShare,
  selected,
  rowRef,
  onSelect,
}: {
  source: string;
  application: string;
  totalTokens: number;
  sessionCount: number;
  averageSessionTokens: number | null;
  cacheHitRate: number | null;
  reasoningShare: number | null;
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
  return (
    <tr
      ref={rowRef}
      className={selected ? "clickable selected" : "clickable"}
      tabIndex={0}
      aria-selected={selected}
      aria-expanded={selected}
      title={selected ? "低命中会话已在抽屉中打开" : "在右侧抽屉查看该来源命中率最低的会话"}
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
      <td>{formatTokens(totalTokens)}</td>
      <td>{formatTokens(sessionCount)}</td>
      <td>{formatAverage(averageSessionTokens)}</td>
      <td className={cacheHitRate == null ? "muted" : undefined}>
        {formatCacheHitRate(cacheHitRate)}
      </td>
      <td>{formatPercent(reasoningShare)}</td>
    </tr>
  );
}
