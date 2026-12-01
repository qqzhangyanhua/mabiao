import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../icons";
import { hashForWorktime, parseWorktimeDay, replaceLocationHash } from "../lib/viewHash";
import { parseDateValue, toDateValue } from "../lib/calendar";
import {
  formatCompact,
  formatHoursMinutes,
  formatRatio,
  formatTokens,
  humanStatus,
} from "../lib/format";
import {
  axisTicks,
  DAY_MINUTES,
  dayStartIso,
  DEFAULT_TIMELINE_WIDTH_PX,
  extractTimelineFacets,
  filterSegments,
  FULL_DAY_VIEWPORT,
  laneCount,
  layoutSegments,
  minVisibleMinutes,
  panViewport,
  projectSegments,
  segmentHighlightState,
  viewportFromDrag,
  zoomViewport,
  type TimelineFilter,
  type TimelineHighlight,
  type TimelineViewport,
} from "../lib/workTimeline";
import type { WorkTimelineDto } from "../types";
import { DatePicker } from "./ui/DatePicker";
import { EmptyState } from "./EmptyState";
import { KpiCard } from "./Kpi";
import { WorkTimelineControls } from "./WorkTimelineControls";
import {
  WorkTimelineSegment,
  WorkTimelineTooltip,
  type TimelinePreview,
} from "./WorkTimelineSegment";
import { LoadingOverlay } from "./LoadingOverlay";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";

const LANE_HEIGHT = 34;
const MIN_BRUSH_DRAG_PX = 6;

const EMPTY_FILTER: TimelineFilter = { source: null, project: null };

type BrushDraft = {
  startRatio: number;
  currentRatio: number;
};

type BrushOrigin = {
  startRatio: number;
  startX: number;
  rectLeft: number;
  rectWidth: number;
};

function clampRatio(value: number): number {
  return Math.min(1, Math.max(0, value));
}

function shiftDay(day: string, delta: number): string {
  const date = parseDateValue(day) ?? new Date();
  date.setDate(date.getDate() + delta);
  return toDateValue(date);
}

export function WorkTimeline({
  initialDay,
  onSessionClick,
}: {
  initialDay?: string | null;
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  const [day, setDay] = useState(
    () => initialDay ?? parseWorktimeDay(window.location.hash) ?? toDateValue(new Date()),
  );
  const [data, setData] = useState<WorkTimelineDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const tooltipId = useId();
  const [preview, setPreview] = useState<TimelinePreview | null>(null);
  const [viewport, setViewport] = useState<TimelineViewport>(FULL_DAY_VIEWPORT);
  const [filter, setFilter] = useState<TimelineFilter>(EMPTY_FILTER);
  const [facetHighlight, setFacetHighlight] = useState<TimelineHighlight | null>(null);
  const [brush, setBrush] = useState<BrushDraft | null>(null);
  const [axisWrapEl, setAxisWrapEl] = useState<HTMLDivElement | null>(null);
  const [lanesEl, setLanesEl] = useState<HTMLDivElement | null>(null);
  const [lanesWidth, setLanesWidth] = useState(DEFAULT_TIMELINE_WIDTH_PX);
  const generationRef = useRef(0);
  const viewportRef = useRef(viewport);
  const brushOriginRef = useRef<BrushOrigin | null>(null);

  useEffect(() => {
    viewportRef.current = viewport;
  }, [viewport]);

  function selectDay(nextDay: string) {
    setDay(nextDay);
    setViewport(FULL_DAY_VIEWPORT);
    setFilter(EMPTY_FILTER);
    setFacetHighlight(null);
    setBrush(null);
    brushOriginRef.current = null;
    setPreview(null);
  }

  function clearFilter() {
    setPreview(null);
    setFilter(EMPTY_FILTER);
    setFacetHighlight(null);
  }

  useEffect(() => {
    const generation = ++generationRef.current;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 发起请求前先置 loading
    setLoading(true);
    setError(null);
    invoke<WorkTimelineDto>("get_work_timeline", { day })
      .then((next) => {
        if (generation === generationRef.current) {
          setData(next);
        }
      })
      .catch((err: unknown) => {
        if (generation === generationRef.current) {
          setError(humanStatus(err));
        }
      })
      .finally(() => {
        if (generation === generationRef.current) {
          setLoading(false);
        }
      });
  }, [day]);

  useEffect(() => {
    replaceLocationHash(hashForWorktime(day));
  }, [day]);

  useEffect(() => {
    if (!lanesEl) {
      return;
    }
    const updateWidth = (width: number) => {
      if (width > 0) {
        setLanesWidth(width);
      }
    };
    updateWidth(lanesEl.getBoundingClientRect().width);
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry) {
        updateWidth(entry.contentRect.width);
      }
    });
    observer.observe(lanesEl);
    return () => observer.disconnect();
  }, [lanesEl]);

  useEffect(() => {
    if (!axisWrapEl) {
      return;
    }
    const ruler = axisWrapEl.firstElementChild ?? axisWrapEl;
    const handleWheel = (event: WheelEvent) => {
      const current = viewportRef.current;
      const span = current.endMin - current.startMin;
      const rect = ruler.getBoundingClientRect();
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        setPreview(null);
        const ratio = rect.width > 0 ? clampRatio((event.clientX - rect.left) / rect.width) : 0.5;
        const anchorMin = current.startMin + ratio * span;
        const factor = event.deltaY < 0 ? 0.75 : 1 / 0.75;
        setViewport((prev) => zoomViewport(prev, factor, anchorMin));
        return;
      }
      if (span >= DAY_MINUTES) {
        return;
      }
      const horizontalIntent =
        Math.abs(event.deltaX) > Math.abs(event.deltaY) || (event.shiftKey && event.deltaY !== 0);
      if (!horizontalIntent) {
        return;
      }
      event.preventDefault();
      setPreview(null);
      const deltaPx = event.shiftKey && event.deltaX === 0 ? event.deltaY : event.deltaX;
      const deltaMin = (deltaPx / Math.max(rect.width, 320)) * span;
      setViewport((prev) => panViewport(prev, deltaMin));
    };
    axisWrapEl.addEventListener("wheel", handleWheel, { passive: false });
    return () => axisWrapEl.removeEventListener("wheel", handleWheel);
  }, [axisWrapEl]);

  const isBrushing = brush != null;

  useEffect(() => {
    if (!isBrushing) {
      return;
    }
    const handleMouseMove = (event: MouseEvent) => {
      const origin = brushOriginRef.current;
      if (!origin || origin.rectWidth <= 0) {
        return;
      }
      const nextRatio = clampRatio((event.clientX - origin.rectLeft) / origin.rectWidth);
      setBrush((prev) => (prev ? { ...prev, currentRatio: nextRatio } : null));
    };
    const handleMouseUp = (event: MouseEvent) => {
      const origin = brushOriginRef.current;
      if (
        origin &&
        origin.rectWidth > 0 &&
        Math.abs(event.clientX - origin.startX) >= MIN_BRUSH_DRAG_PX
      ) {
        const endRatio = clampRatio((event.clientX - origin.rectLeft) / origin.rectWidth);
        setViewport((prev) => viewportFromDrag(origin.startRatio, endRatio, prev));
      }
      brushOriginRef.current = null;
      setBrush(null);
    };
    window.addEventListener("mousemove", handleMouseMove);
    window.addEventListener("mouseup", handleMouseUp);
    return () => {
      window.removeEventListener("mousemove", handleMouseMove);
      window.removeEventListener("mouseup", handleMouseUp);
    };
  }, [isBrushing]);

  const segments = data?.segments ?? [];
  const facets = extractTimelineFacets(segments);
  const isFiltered = filter.source != null || filter.project != null;
  const filteredSegments = filterSegments(segments, filter);
  const span = viewport.endMin - viewport.startMin;
  const isFullDay = span === DAY_MINUTES;
  const ticks = axisTicks(viewport, Math.max(2, Math.floor(lanesWidth / 50)));
  const layout = layoutSegments(filteredSegments, dayStartIso(day), minVisibleMinutes(span));
  const projected = projectSegments(layout, viewport, lanesWidth);
  const lanes = Math.max(1, laneCount(projected.map(({ item }) => item)));
  const visiblePreview =
    preview && projected.some(({ item }) => item.segment === preview.segment) ? preview : null;
  const highlight: TimelineHighlight | null = visiblePreview
    ? {
        kind: "segment",
        source: visiblePreview.segment.source,
        project: visiblePreview.segment.project,
      }
    : facetHighlight;

  function handleRulerMouseDown(event: React.MouseEvent<HTMLDivElement>) {
    if (event.button !== 0) {
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) {
      return;
    }
    event.preventDefault();
    setPreview(null);
    const ratio = clampRatio((event.clientX - rect.left) / rect.width);
    brushOriginRef.current = {
      startRatio: ratio,
      startX: event.clientX,
      rectLeft: rect.left,
      rectWidth: rect.width,
    };
    setBrush({
      startRatio: ratio,
      currentRatio: ratio,
    });
  }

  return (
    <div className="stack worktime">
      <p className="panel-note">{SESSION_ENTRY_COPY.workTimelineBanner}</p>
      <section className="panel worktime-head">
        <div className="worktime-day-nav">
          <button
            type="button"
            className="date-nav-btn"
            onClick={() => selectDay(shiftDay(day, -1))}
            aria-label="前一天"
          >
            <Icon name="chevron" size={13} />
          </button>
          <DatePicker ariaLabel="选择日期" value={day} onChange={selectDay} />
          <button
            type="button"
            className="date-nav-btn"
            onClick={() => selectDay(shiftDay(day, 1))}
            aria-label="后一天"
          >
            <Icon name="chevron" size={13} className="flip" />
          </button>
        </div>
        <div className="kpi-row worktime-kpis">
          <KpiCard
            icon="tokens"
            tone="purple"
            label="当日 Token 总消耗"
            value={formatCompact(data?.total_tokens ?? 0)}
          />
          <KpiCard
            icon="sessions"
            tone="cyan"
            label="工作片段数"
            value={formatTokens(data?.segment_count ?? 0)}
          />
          <KpiCard
            icon="chat"
            tone="orange"
            label="对话轮次"
            value={formatTokens(data?.turn_count ?? 0)}
          />
          <KpiCard
            icon="clock"
            tone="blue"
            label="累计 AI 执行时长"
            value={formatHoursMinutes(data?.ai_exec_minutes ?? 0)}
          />
          <KpiCard
            icon="daily"
            tone="purple"
            label="峰值并行"
            value={formatTokens(data?.peak_parallel ?? 0)}
          />
          <KpiCard
            icon="trend"
            tone="cyan"
            label="并行强度"
            value={
              data?.parallel_intensity != null ? `${formatRatio(data.parallel_intensity)}x` : "—"
            }
          />
        </div>
      </section>

      <LoadingOverlay active={loading} className="panel worktime-timeline">
        {error ? (
          <EmptyState icon="alertTriangle" tone="warn" title="加载失败" hint={error} />
        ) : segments.length === 0 && !loading ? (
          <EmptyState
            icon="clock"
            title="这天没有工作记录"
            hint="换一天试试，或检查数据源是否已同步"
          />
        ) : (
          <div className="worktime-body">
            <WorkTimelineControls
              key={day}
              facets={facets}
              filter={filter}
              totalCount={segments.length}
              filteredCount={filteredSegments.length}
              highlight={highlight}
              viewport={viewport}
              onViewportChange={(update) => {
                setPreview(null);
                setViewport(update);
              }}
              onToggleFilter={(kind, value) => {
                setPreview(null);
                setFacetHighlight(null);
                setFilter((prev) => ({ ...prev, [kind]: prev[kind] === value ? null : value }));
              }}
              onHighlight={setFacetHighlight}
              onClearFilter={clearFilter}
            />

            <div className="worktime-axis-wrap" ref={setAxisWrapEl}>
              <div
                className="worktime-axis is-brushable"
                aria-label="时间轴标尺"
                title="在标尺上水平拖拽可框选放大时段"
                onMouseDown={handleRulerMouseDown}
              >
                {ticks.map((tick) => {
                  const alignClass =
                    tick.leftPct <= 2 ? " is-start" : tick.leftPct >= 98 ? " is-end" : "";
                  return (
                    <span
                      key={tick.minute}
                      className={`worktime-tick${alignClass}`}
                      style={{ left: `${tick.leftPct}%` }}
                    >
                      {tick.label}
                    </span>
                  );
                })}
                {brush ? (
                  <div
                    className="worktime-brush-ruler"
                    style={{
                      left: `${Math.min(brush.startRatio, brush.currentRatio) * 100}%`,
                      width: `${Math.abs(brush.currentRatio - brush.startRatio) * 100}%`,
                    }}
                  />
                ) : null}
              </div>
              <div
                className="worktime-lanes"
                ref={setLanesEl}
                style={{ height: lanes * LANE_HEIGHT }}
              >
                {ticks
                  .filter((tick) => tick.leftPct > 0.5 && tick.leftPct < 99.5)
                  .map((tick) => (
                    <div
                      key={tick.minute}
                      className="worktime-gridline"
                      style={{ left: `${tick.leftPct}%` }}
                    />
                  ))}
                {brush ? (
                  <div
                    className="worktime-brush-lanes"
                    style={{
                      left: `${Math.min(brush.startRatio, brush.currentRatio) * 100}%`,
                      width: `${Math.abs(brush.currentRatio - brush.startRatio) * 100}%`,
                    }}
                  />
                ) : null}
                {filteredSegments.length === 0 && isFiltered && !loading ? (
                  <div className="worktime-filtered-empty">
                    <span>当前筛选条件下暂无片段</span>
                    <button type="button" className="text-btn" onClick={clearFilter}>
                      清除筛选
                    </button>
                  </div>
                ) : projected.length === 0 && !loading ? (
                  <div className="worktime-filtered-empty">
                    <span>当前时间窗内暂无片段</span>
                    {!isFullDay ? (
                      <button
                        type="button"
                        className="text-btn"
                        onClick={() => setViewport(FULL_DAY_VIEWPORT)}
                      >
                        重置全天
                      </button>
                    ) : null}
                  </div>
                ) : (
                  projected.map((projection) => {
                    const { segment } = projection.item;
                    return (
                      <WorkTimelineSegment
                        key={`${segment.source}:${segment.session_id}`}
                        projection={projection}
                        top={projection.item.lane * LANE_HEIGHT}
                        highlight={segmentHighlightState(segment, highlight, filter)}
                        tooltipId={visiblePreview?.segment === segment ? tooltipId : undefined}
                        onPreview={setPreview}
                        onSessionClick={onSessionClick}
                      />
                    );
                  })
                )}
              </div>
            </div>
          </div>
        )}
      </LoadingOverlay>

      {visiblePreview && <WorkTimelineTooltip id={tooltipId} {...visiblePreview} />}
    </div>
  );
}
