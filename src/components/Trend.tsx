import { invoke } from "@tauri-apps/api/core";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { ResolvedTheme } from "../hooks/useTheme";
import { bucketToDateRange } from "../lib/calendar";
import { chartClickDataIndex } from "../lib/chartClick";
import { trendSeriesTable } from "../lib/exportRows";
import { buildMergedTrendComparison, previousEqualRangeFilter } from "../lib/trendComparison";
import {
  TREND_METRICS,
  metricMean,
  metricPeak,
  metricTableRowsNewestFirst,
  metricTrendOption,
  type TrendMetric,
} from "../lib/trendMetric";
import { clearTrendSessionReturn, peekTrendSessionReturn } from "../lib/trendSessionReturn";
import { summarizeTrend } from "../lib/trendStats";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { useTrendSessionSeed } from "../lib/useTrendSessionReturn";
import type { Filter, Grain, SeriesPoint } from "../types";
import { EmptyState } from "./EmptyState";
import { ExportableChart } from "./ExportableChart";
import { RangeBackButton } from "./RangeBackButton";
import { TrendDetailTable, TrendKpiSection, trendBucketRowId } from "./TrendDetailTable";
import { TrendSessionDrawer } from "./TrendSessionDrawer";
import { Button } from "./ui/Button";
import { GrainSwitch } from "./ui/GrainSwitch";
import { Segmented } from "./ui/Segmented";
import { useI18n, t } from "../i18n/index";

const PAGE_SIZE = 20;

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
}) { const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const scopeKey = trendScopeKey(grain, filter);
  const endsKey = `${points[0]?.bucket ?? ""}:${points[points.length - 1]?.bucket ?? ""}`;
  const [seenScope, setSeenScope] = useState(scopeKey);
  const [seenEnds, setSeenEnds] = useState(endsKey);
  const [seenRevision, setSeenRevision] = useState(revision);
  const restored = useState(() => peekTrendSessionReturn())[0];
  const [page, setPage] = useState(() => (restored ? pageOfBucket(points, restored.bucket) : 1));
  const [selectedBucket, setSelectedBucket] = useState<string | null>(restored?.bucket ?? null);
  const [metric, setMetric] = useState<TrendMetric>(restored?.metric ?? "total");
  const [comparePrev, setComparePrev] = useState(false);
  const [previousPoints, setPreviousPoints] = useState<SeriesPoint[] | null>(null);
  const seed = useTrendSessionSeed(selectedBucket);
  const panelRef = useRef<HTMLDivElement>(null);
  const pendingScroll = useRef<number | null>(restored ? restored.scrollTop : null);
  const [listed, setListed] = useState({
    search: restored?.search ?? "",
    page: restored?.page ?? 1,
  });
  const [scrollEpoch, setScrollEpoch] = useState(0);
  const onSessionsSettled = useCallback(() => {
    setScrollEpoch((value) => value + 1);
  }, []);
  const pendingFocus = useRef<string | null>(null);
  const prevTrendGenRef = useRef(0);

  const previousRangeFilter = useMemo(() => previousEqualRangeFilter(filter), [filter]);
  const compareActive = comparePrev && previousRangeFilter != null;

  useEffect(() => {
    if (!compareActive || !previousRangeFilter) {
      prevTrendGenRef.current += 1;
      return;
    }
    const generation = ++prevTrendGenRef.current;
    invoke<SeriesPoint[]>("get_trend", {
      filter: previousRangeFilter,
      grain,
    })
      .then((next) => {
        if (generation === prevTrendGenRef.current) {
          setPreviousPoints(next);
        }
      })
      .catch((error: unknown) => {
        if (generation === prevTrendGenRef.current) {
          onError?.(error);
        }
      });
    return () => {
      prevTrendGenRef.current += 1;
    };
  }, [compareActive, previousRangeFilter, grain, revision, onError]);

  useEffect(() => {
    if (!restored) {
      return undefined;
    }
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

  if (seenScope !== scopeKey || seenEnds !== endsKey || seenRevision !== revision) {
    const scopeChanged = seenScope !== scopeKey;
    const endsChanged = seenEnds !== endsKey;
    const bucketLive =
      selectedBucket != null && points.some((item) => item.bucket === selectedBucket);
    const keep = !scopeChanged && bucketLive;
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

  const comparison = useMemo(() => {
    if (!compareActive || !previousRangeFilter || !previousPoints) {
      return undefined;
    }
    return buildMergedTrendComparison(
      points,
      previousPoints,
      filter,
      previousRangeFilter,
      grain,
      metric,
      basis,
    );
  }, [compareActive, previousRangeFilter, previousPoints, points, filter, grain, metric, basis]);

  const chartPoints = comparison ? comparison.chartPoints : points;
  const option = useMemo(
    () => metricTrendOption(chartPoints, metric, theme, comparison?.previousSeries, basis),
    [chartPoints, metric, theme, comparison, basis, locale],
  );
  const stats = useMemo(() => summarizeTrend(points, basis), [points, basis]);
  const mean = useMemo(() => metricMean(points, metric, basis), [points, metric, basis]);
  const peak = useMemo(() => metricPeak(points, metric, basis), [points, metric, basis]);
  const tableRows = useMemo(
    () => metricTableRowsNewestFirst(points, metric, basis),
    [points, metric, basis],
  );
  const exportTable = useMemo(() => trendSeriesTable(points), [points, locale]);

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
      pendingFocus.current = null;
      if (bucket !== selectedBucket) {
        pendingScroll.current = null;
        if (panelRef.current) {
          panelRef.current.scrollTop = 0;
        }
      }
      setSelectedBucket(bucket);
    },
    [selectedBucket, tableRows],
  );

  const selectTrendPoint = useCallback(
    (params: unknown) => {
      const index = chartClickDataIndex(params);
      const selected = index == null ? undefined : chartPoints[index];
      if (selected && points.some((item) => item.bucket === selected.bucket)) {
        activateBucket(selected.bucket);
      }
    },
    [activateBucket, chartPoints, points],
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
    if (!bucket || selectedBucket != null) {
      return;
    }
    const row = document.getElementById(trendBucketRowId(bucket));
    if (!(row instanceof HTMLElement)) {
      return;
    }
    row.focus();
    pendingFocus.current = null;
  });

  const selectedIndex = useMemo(
    () => (selectedBucket ? points.findIndex((item) => item.bucket === selectedBucket) : -1),
    [points, selectedBucket],
  );
  const prevBucket = selectedIndex > 0 ? points[selectedIndex - 1].bucket : null;
  const nextBucket =
    selectedIndex >= 0 && selectedIndex < points.length - 1
      ? points[selectedIndex + 1].bucket
      : null;

  return (
    <div className="stack usage-trend">
      <TrendKpiSection
        points={points}
        stats={stats}
        metric={metric}
        grain={grain}
        mean={mean}
        peak={peak}
      />

      <div className="panel">
        <div className="panel-head">
          <div>
            <h2>{t("时间趋势")}</h2>
            <p className="panel-note">
              {t("趋势叠加 Cursor 账号用量。账号部分只跟随时间和模型筛选；本机部分跟随当前全部筛选。 点击数据点查看该时段的本机会话")}{onRangeBack ? t("。返回上一级可回到之前的范围") : ""}{t("。")}
            </p>
          </div>
          <div className="panel-head-actions">
            {onRangeBack ? <RangeBackButton onClick={onRangeBack} /> : null}
            <Button
              variant="ghost"
              size="sm"
              disabled={!previousRangeFilter}
              aria-pressed={compareActive}
              onClick={() => setComparePrev((current) => !current)}
              title={
                previousRangeFilter
                  ? t("在图上叠加紧邻上一等长周期的对比虚线")
                  : t("选择具体时间范围后可开启上一周期对比")
              }
            >
              {t("对比上一周期")}</Button>
            <Segmented
              value={metric}
              options={TREND_METRICS}
              ariaLabel={t("趋势指标")}
              onChange={setMetric}
            />
            <GrainSwitch value={grain} onChange={setGrain} />
          </div>
        </div>
        {chartPoints.length > 0 ? (
          <div className="trend-chart">
            <ExportableChart
              option={option}
              filename={t("时间趋势图")}
              onEvents={{ click: selectTrendPoint }}
            />
          </div>
        ) : (
          <div className="analytics-empty chart-empty trend-chart">
            <EmptyState
              icon="trend"
              title={t("当前筛选条件下暂无趋势数据")}
              hint={t("调整时间范围或来源后再试")}
            />
          </div>
        )}
      </div>

      <TrendDetailTable
        grain={grain}
        totalPoints={points.length}
        pagedRows={pagedRows}
        selectedBucket={selectedBucket}
        exportTable={exportTable}
        filter={filter}
        currentPage={currentPage}
        pageCount={pageCount}
        onSelectBucket={activateBucket}
        onPageChange={setPage}
      />

      {selectedBucket ? (
        <TrendSessionDrawer
          panelRef={panelRef}
          grain={grain}
          bucket={selectedBucket}
          filter={filter}
          revision={revision}
          metric={metric}
          search={listed.search}
          page={listed.page}
          initialSearch={seed.initialSearch}
          initialPage={seed.initialPage}
          prevBucket={prevBucket}
          nextBucket={nextBucket}
          showBucketNav={points.length > 1}
          showViewDay={grain === "hour" && onRangeSelect != null}
          onSelectBucket={activateBucket}
          onViewDay={viewSelectedDay}
          onClose={closePanel}
          onListState={setListed}
          onSettled={onSessionsSettled}
          onOpenConversation={onOpenConversation}
          onError={onError}
        />
      ) : null}
    </div>
  );
});
