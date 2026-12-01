import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { formatBucket } from "../lib/chartTheme";
import { bucketToDateRange } from "../lib/calendar";
import { chartClickDataIndex } from "../lib/chartClick";
import { trendSeriesTable } from "../lib/exportRows";
import {
  formatCompact,
  formatDelta,
  formatTokens,
  formatUsd,
  formatUsdCompact,
  formatUsdKpi,
} from "../lib/format";
import {
  TREND_METRICS,
  metricMean,
  metricPeak,
  metricTableRowsNewestFirst,
  metricTrendOption,
  metricValue,
  type TrendMetric,
} from "../lib/trendMetric";
import {
  clearTrendSessionReturn,
  peekTrendSessionReturn,
  rememberTrendSessionReturn,
} from "../lib/trendSessionReturn";
import { useTrendSessionSeed } from "../lib/useTrendSessionReturn";
import { cacheTokens, summarizeTrend } from "../lib/trendStats";
import type { ResolvedTheme } from "../hooks/useTheme";
import { Icon } from "../icons";
import type { Filter, Grain, SeriesPoint } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { ExportButton } from "./ExportButton";
import { KpiCard } from "./Kpi";
import { Pagination } from "./Pagination";
import { RangeBackButton } from "./RangeBackButton";
import { TrendBucketSessions } from "./TrendBucketSessions";
import { Button } from "./ui/Button";
import { GrainSwitch, grainDetailTitle, grainSparsePrev, grainUnit } from "./ui/GrainSwitch";
import { Segmented } from "./ui/Segmented";

const PAGE_SIZE = 20;
const TABLE_COLUMNS = 9;

function metricAverageLabel(metric: TrendMetric, grain: Grain): string {
  if (metric === "total") {
    return `平均每${grainUnit[grain]} Token`;
  }
  const label = TREND_METRICS.find((item) => item.value === metric)?.label ?? "";
  return `平均每${grainUnit[grain]}${label}`;
}

function formatMetricAmount(metric: TrendMetric, value: number): string {
  return metric === "cost" ? formatUsdCompact(value, false) : formatCompact(value);
}

function TokenCell({ value }: { value: number }) {
  return <td title={formatCompact(value)}>{formatTokens(value)}</td>;
}

function trendBucketRowId(bucket: string): string {
  return `trend-bucket-row-${bucket}`;
}

function trendScopeKey(grain: Grain, filter: Filter): string {
  return JSON.stringify({
    grain,
    from: filter.from,
    to: filter.to,
    sources: filter.sources,
    models: filter.models,
    projects: filter.projects,
    providers: filter.providers,
  });
}

function pageOfBucket(points: SeriesPoint[], bucket: string): number {
  const index = [...points].reverse().findIndex((item) => item.bucket === bucket);
  if (index < 0) {
    return 1;
  }
  return Math.floor(index / PAGE_SIZE) + 1;
}

export const Trend = memo(function Trend({
  grain,
  setGrain,
  points,
  theme,
  filter,
  revision,
  onRangeSelect,
  onRangeBack,
  onOpenConversation,
  onError,
}: {
  grain: Grain;
  setGrain: (grain: Grain) => void;
  points: SeriesPoint[];
  theme: ResolvedTheme;
  filter: Filter;
  revision: string;
  onRangeSelect?: (from: string, to: string) => void;
  onRangeBack?: () => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const scopeKey = trendScopeKey(grain, filter);
  const endsKey = `${points[0]?.bucket ?? ""}:${points[points.length - 1]?.bucket ?? ""}`;
  const [seenScope, setSeenScope] = useState(scopeKey);
  const [seenEnds, setSeenEnds] = useState(endsKey);
  const [seenRevision, setSeenRevision] = useState(revision);
  const restored = useState(() => peekTrendSessionReturn())[0];
  const [page, setPage] = useState(() =>
    restored ? pageOfBucket(points, restored.bucket) : 1,
  );
  const [selectedBucket, setSelectedBucket] = useState<string | null>(restored?.bucket ?? null);
  const [metric, setMetric] = useState<TrendMetric>(restored?.metric ?? "total");
  const seed = useTrendSessionSeed(selectedBucket);
  const panelRef = useRef<HTMLElement>(null);
  const pendingScroll = useRef<number | null>(restored ? restored.scrollTop : null);
  const [listed, setListed] = useState({ search: restored?.search ?? "", page: restored?.page ?? 1 });
  const [scrollEpoch, setScrollEpoch] = useState(0);
  const onSessionsSettled = useCallback(() => {
    setScrollEpoch((value) => value + 1);
  }, []);
  const pendingFocus = useRef<string | null>(null);

  useEffect(() => {
    if (!restored) {
      return undefined;
    }
    // Strict Mode 会先卸再挂。延后清掉，第二次挂载仍能读到同一次快照。
    const timer = window.setTimeout(() => clearTrendSessionReturn(), 0);
    return () => window.clearTimeout(timer);
  }, [restored]);

  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (scrollEpoch === 0 || pendingScroll.current == null || !panel) {
      return;
    }
    panel.scrollTop = pendingScroll.current;
    pendingScroll.current = null;
  }, [scrollEpoch, selectedBucket]);
  // 筛选或粒度，以及非刷新造成的序列首尾变化，清掉选中。刷新只保留仍在的桶。切指标不经过这里。
  if (seenScope !== scopeKey || seenEnds !== endsKey || seenRevision !== revision) {
    const scopeChanged = seenScope !== scopeKey;
    const endsChanged = seenEnds !== endsKey;
    const revisionChanged = seenRevision !== revision;
    const bucketLive =
      selectedBucket != null && points.some((item) => item.bucket === selectedBucket);
    const keep = !scopeChanged && revisionChanged && bucketLive;
    setSeenScope(scopeKey);
    setSeenEnds(endsKey);
    setSeenRevision(revision);
    if (!keep) {
      setSelectedBucket(null);
    }
    if (scopeChanged || (endsChanged && !keep)) {
      setPage(1);
    } else if (keep && endsChanged && selectedBucket) {
      setPage(pageOfBucket(points, selectedBucket));
    }
  } else if (selectedBucket != null && !points.some((item) => item.bucket === selectedBucket)) {
    setSelectedBucket(null);
  }

  const option = useMemo(() => metricTrendOption(points, metric, theme), [points, metric, theme]);
  const stats = useMemo(() => summarizeTrend(points), [points]);
  const mean = useMemo(() => metricMean(points, metric), [points, metric]);
  const peak = useMemo(() => metricPeak(points, metric), [points, metric]);
  const meanKpi =
    metric === "cost"
      ? formatUsdKpi(mean, mean == null)
      : { value: mean == null ? "—" : formatCompact(Math.round(mean)), title: undefined };
  const costKpi = formatUsdKpi(stats.hasCost ? stats.totalCost : null, !stats.hasCost);
  const tableRows = useMemo(() => metricTableRowsNewestFirst(points, metric), [points, metric]);
  const exportTable = useMemo(() => trendSeriesTable(points), [points]);

  const pageCount = Math.max(1, Math.ceil(tableRows.length / PAGE_SIZE));
  if (page > pageCount) {
    setPage(pageCount);
  }
  const currentPage = Math.min(page, pageCount);
  const pagedRows = useMemo(() => {
    const start = (currentPage - 1) * PAGE_SIZE;
    return tableRows.slice(start, start + PAGE_SIZE);
  }, [currentPage, tableRows]);

  const activateBucket = useCallback(
    (bucket: string) => {
      const index = tableRows.findIndex((row) => row.point.bucket === bucket);
      if (index >= 0) {
        setPage(Math.floor(index / PAGE_SIZE) + 1);
      }
      setSelectedBucket(bucket);
      pendingFocus.current = bucket;
    },
    [tableRows],
  );

  const selectTrendPoint = useCallback(
    (params: unknown) => {
      const index = chartClickDataIndex(params);
      const selected = index == null ? undefined : points[index];
      if (selected) {
        activateBucket(selected.bucket);
      }
    },
    [activateBucket, points],
  );

  function closePanel() {
    if (selectedBucket) {
      pendingFocus.current = selectedBucket;
    }
    setSelectedBucket(null);
  }

  function viewSelectedDay() {
    if (!selectedBucket || grain !== "hour" || !onRangeSelect) {
      return;
    }
    const range = bucketToDateRange(grain, selectedBucket);
    if (!range) {
      return;
    }
    onRangeSelect(range.from, range.to);
  }

  useLayoutEffect(() => {
    const bucket = pendingFocus.current;
    if (!bucket) {
      return;
    }
    const row = document.getElementById(trendBucketRowId(bucket));
    if (!(row instanceof HTMLElement)) {
      return;
    }
    row.focus();
    pendingFocus.current = null;
  });

  useEffect(() => {
    if (!selectedBucket) {
      return undefined;
    }
    const bucket = selectedBucket;
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") {
        return;
      }
      const target = event.target;
      if (target instanceof Element && target.closest("input, textarea, select")) {
        return;
      }
      event.preventDefault();
      pendingFocus.current = bucket;
      setSelectedBucket(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selectedBucket]);

  return (
    <div className={selectedBucket ? "stack usage-trend usage-trend-open" : "stack usage-trend"}>
      <section className="kpi-row trend-kpis">
        <KpiCard
          icon="tokens"
          tone="purple"
          label="区间总 Token"
          value={formatCompact(stats.totalTokens)}
          spark={stats.sparkTokens}
        />
        <KpiCard
          icon="cost"
          tone="orange"
          label="区间已知费用"
          value={costKpi.value}
          title={costKpi.title}
          spark={stats.sparkCost}
        />
        <KpiCard
          icon="daily"
          tone="blue"
          label={metricAverageLabel(metric, grain)}
          value={meanKpi.value}
          title={meanKpi.title}
          spark={points.map((point) => metricValue(point, metric) ?? 0)}
        />
        <KpiCard
          icon="trend"
          tone="cyan"
          label="峰值时段"
          value={peak == null ? "—" : formatMetricAmount(metric, peak.value)}
          delta={peak ? { text: formatBucket(peak.bucket), tone: "flat" } : null}
        />
      </section>

      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>时间趋势</h2>
            <p className="panel-note">
              趋势叠加 Cursor 账号用量。账号部分只跟随时间和模型筛选；本机部分跟随当前全部筛选。
              点击数据点查看该时段的本机会话
              {onRangeBack ? "。返回上一级可回到之前的范围" : ""}。
            </p>
          </div>
          <div className="panel-head-actions">
            {onRangeBack ? <RangeBackButton onClick={onRangeBack} /> : null}
            <Segmented
              value={metric}
              options={TREND_METRICS}
              ariaLabel="趋势指标"
              onChange={setMetric}
            />
            <GrainSwitch value={grain} onChange={setGrain} />
          </div>
        </div>
        {points.length > 0 ? (
          <div className="trend-chart">
            <ExportableChart
              option={option}
              filename="时间趋势图"
              onEvents={{ click: selectTrendPoint }}
            />
          </div>
        ) : (
          <div className="analytics-empty chart-empty trend-chart">
            <EmptyState
              icon="trend"
              title="当前筛选条件下暂无趋势数据"
              hint="调整时间范围或来源后再试"
            />
          </div>
        )}
      </div>

      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>{grainDetailTitle[grain]}</h2>
            <p className="panel-note">
              总量含缓存和推理。无用量时段不出现，环比相对{grainSparsePrev[grain]}。共{" "}
              {points.length} 段，最新在上。
            </p>
          </div>
          <ExportButton
            filename={grainDetailTitle[grain]}
            headers={exportTable.headers}
            rows={exportTable.rows}
            ccusageFilter={filter}
          />
        </div>
        {points.length > 0 ? (
          <p className="session-below-bridge" role="note">
            <Icon name="chevron" size={14} className="flip" />
            点下面一行，或点图上的时段，查看该时段的本机会话
          </p>
        ) : null}
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>时间</th>
                <th>占比</th>
                <th>总量</th>
                <th>输入</th>
                <th>输出</th>
                <th>缓存</th>
                <th>推理</th>
                <th>费用</th>
                <th>环比</th>
              </tr>
            </thead>
            <tbody>
              {pagedRows.map((row) => {
                const { point } = row;
                const selected = selectedBucket === point.bucket;
                const delta = formatDelta(row.periodDelta, grainSparsePrev[grain]);
                return (
                  <tr
                    key={point.bucket}
                    id={trendBucketRowId(point.bucket)}
                    className={selected ? "clickable selected" : "clickable"}
                    onClick={() => activateBucket(point.bucket)}
                    onKeyDown={(event: ReactKeyboardEvent<HTMLTableRowElement>) => {
                      if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        activateBucket(point.bucket);
                      }
                    }}
                    tabIndex={0}
                    aria-selected={selected}
                    aria-expanded={selected}
                    title={selected ? "本机会话已在侧栏打开" : "查看该时段的本机会话"}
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
                    <TokenCell value={point.total_tokens} />
                    <TokenCell value={point.input_tokens} />
                    <TokenCell value={point.output_tokens} />
                    <TokenCell value={cacheTokens(point)} />
                    <TokenCell value={point.reasoning_tokens} />
                    <td>{formatUsd(point.cost, point.cost == null)}</td>
                    <td>
                      {delta ? <span className={`delta ${delta.tone}`}>{delta.text}</span> : "—"}
                    </td>
                  </tr>
                );
              })}
              {points.length === 0 ? (
                <tr>
                  <td colSpan={TABLE_COLUMNS} className="analytics-empty">
                    <EmptyState icon="trend" title="暂无趋势数据" />
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
        <Pagination
          page={currentPage}
          pageCount={pageCount}
          totalCount={points.length}
          onPageChange={setPage}
        />
      </div>

      {selectedBucket ? (
        <aside ref={panelRef} className="trend-session-panel" aria-label="时段本机会话">
          <div className="trend-session-toolbar">
            {grain === "hour" && onRangeSelect ? (
              <Button variant="text" onClick={viewSelectedDay}>
                查看当天
              </Button>
            ) : null}
            <Button variant="icon" aria-label="关闭时段会话" onClick={closePanel}>
              <Icon name="close" size={14} />
            </Button>
          </div>
          <TrendBucketSessions
            filter={filter}
            grain={grain}
            bucket={selectedBucket}
            revision={revision}
            initialSearch={seed.initialSearch}
            initialPage={seed.initialPage}
            onListState={setListed}
            onSettled={onSessionsSettled}
            onOpenConversation={(session) => {
              if (selectedBucket) {
                rememberTrendSessionReturn({
                  metric,
                  bucket: selectedBucket,
                  search: listed.search,
                  page: listed.page,
                  scrollTop: panelRef.current?.scrollTop ?? 0,
                });
              }
              onOpenConversation?.(session);
            }}
            onError={onError}
          />
        </aside>
      ) : null}
    </div>
  );
});
