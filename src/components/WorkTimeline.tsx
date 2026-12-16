import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import { isTypingTarget } from "../hooks/useKeyboardShortcuts";
import { projectLabel, sourceLabel } from "../lib/format";
import { hashForWorktime, parseWorktimeDay, replaceLocationHash } from "../lib/viewHash";
import { toDateValue } from "../lib/calendar";
import { useWorkTimelineQuery } from "../lib/useWorkTimelineQuery";
import {
  axisTicks,
  DAY_MINUTES,
  dayStartIso,
  DEFAULT_TIMELINE_WIDTH_PX,
  extractTimelineFacets,
  filterSegments,
  FULL_DAY_VIEWPORT,
  groupProjectedSegments,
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
  type TimelineLaneMode,
  type TimelineViewport,
} from "../lib/workTimeline";
import {
  TIMELINE_EXPORT_HEADERS,
  shiftTimelineDay,
  timelineExportRows,
  type TimelineSpan,
} from "../lib/workTimelineWeek";
import { DatePicker } from "./ui/DatePicker";
import { Segmented } from "./ui/Segmented";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { WorkTimelineControls } from "./WorkTimelineControls";
import { WorkTimelineKpis } from "./WorkTimelineKpis";
import { WorkTimelineWeek } from "./WorkTimelineWeek";
import {
  WorkTimelineSegment,
  WorkTimelineTooltip,
  type TimelinePreview,
} from "./WorkTimelineSegment";
import { LoadingOverlay } from "./LoadingOverlay";
import { SourceIcon } from "./SourceIcon";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";
import { t } from "../i18n/index";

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

export function WorkTimeline({
  initialDay,
  revision = 0,
  onSessionClick,
}: {
  initialDay?: string | null;
  revision?: number;
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  const [day, setDay] = useState(
    () => initialDay ?? parseWorktimeDay(window.location.hash) ?? toDateValue(new Date()),
  );
  const [span, setSpan] = useState<TimelineSpan>("day");
  const [laneMode, setLaneMode] = useState<TimelineLaneMode>("compact");
  const [nowMinute, setNowMinute] = useState<number>(() => {
    const now = new Date();
    return now.getHours() * 60 + now.getMinutes();
  });
  const { data, week, loading, error } = useWorkTimelineQuery(day, span, revision);
  const tooltipId = useId();
  const [preview, setPreview] = useState<TimelinePreview | null>(null);
  const [viewport, setViewport] = useState<TimelineViewport>(FULL_DAY_VIEWPORT);
  const [filter, setFilter] = useState<TimelineFilter>(EMPTY_FILTER);
  const [facetHighlight, setFacetHighlight] = useState<TimelineHighlight | null>(null);
  const [brush, setBrush] = useState<BrushDraft | null>(null);
  const [axisWrapEl, setAxisWrapEl] = useState<HTMLDivElement | null>(null);
  const [lanesEl, setLanesEl] = useState<HTMLDivElement | null>(null);
  const [lanesWidth, setLanesWidth] = useState(DEFAULT_TIMELINE_WIDTH_PX);
  const viewportRef = useRef(viewport);
  const brushOriginRef = useRef<BrushOrigin | null>(null);

  useEffect(() => {
    viewportRef.current = viewport;
  }, [viewport]);

  const selectDay = useCallback((nextDay: string) => {
    setDay(nextDay);
    setViewport(FULL_DAY_VIEWPORT);
    setFilter(EMPTY_FILTER);
    setFacetHighlight(null);
    setBrush(null);
    brushOriginRef.current = null;
    setPreview(null);
  }, []);

  useEffect(() => {
    const updateNow = () => {
      const now = new Date();
      setNowMinute(now.getHours() * 60 + now.getMinutes());
    };
    const timer = window.setInterval(updateNow, 60_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || isTypingTarget(event.target)) {
        return;
      }
      if (document.querySelector('[role="dialog"]')) {
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        selectDay(shiftTimelineDay(day, -1));
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        selectDay(shiftTimelineDay(day, 1));
      } else if (event.key === "t" || event.key === "T") {
        event.preventDefault();
        selectDay(toDateValue(new Date()));
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [day, selectDay]);

  function selectSpan(next: TimelineSpan) {
    setSpan(next);
    setPreview(null);
  }

  function clearFilter() {
    setPreview(null);
    setFilter(EMPTY_FILTER);
    setFacetHighlight(null);
  }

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
    const ruler = axisWrapEl.querySelector(".worktime-axis") ?? axisWrapEl;
    const handleWheel = (event: WheelEvent) => {
      const current = viewportRef.current;
      const minuteSpan = current.endMin - current.startMin;
      const rect = ruler.getBoundingClientRect();
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        setPreview(null);
        const ratio = rect.width > 0 ? clampRatio((event.clientX - rect.left) / rect.width) : 0.5;
        const anchorMin = current.startMin + ratio * minuteSpan;
        const factor = event.deltaY < 0 ? 0.75 : 1 / 0.75;
        setViewport((prev) => zoomViewport(prev, factor, anchorMin));
        return;
      }
      if (minuteSpan >= DAY_MINUTES) {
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
      const deltaMin = (deltaPx / Math.max(rect.width, 320)) * minuteSpan;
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

  const segments = useMemo(() => data?.segments ?? [], [data?.segments]);
  const facets = useMemo(() => extractTimelineFacets(segments), [segments]);
  const isFiltered = filter.source != null || filter.project != null;
  const filteredSegments = useMemo(() => filterSegments(segments, filter), [segments, filter]);
  const minuteSpan = viewport.endMin - viewport.startMin;
  const isFullDay = minuteSpan === DAY_MINUTES;
  const ticks = useMemo(
    () => axisTicks(viewport, Math.max(2, Math.floor(lanesWidth / 50))),
    [viewport, lanesWidth],
  );
  const layout = useMemo(
    () => layoutSegments(filteredSegments, dayStartIso(day), minVisibleMinutes(minuteSpan)),
    [filteredSegments, day, minuteSpan],
  );
  const projected = useMemo(
    () => projectSegments(layout, viewport, lanesWidth),
    [layout, viewport, lanesWidth],
  );
  const compactLanes = useMemo(
    () => Math.max(1, laneCount(projected.map(({ item }) => item))),
    [projected],
  );
  const swimlanes = useMemo(
    () => (laneMode === "compact" ? null : groupProjectedSegments(projected, laneMode)),
    [projected, laneMode],
  );
  const lanes = swimlanes ? swimlanes.totalLanes : compactLanes;
  const isToday = day === toDateValue(new Date());
  const nowLeftPct =
    isToday && nowMinute >= viewport.startMin && nowMinute <= viewport.endMin
      ? ((nowMinute - viewport.startMin) / minuteSpan) * 100
      : null;
  const visiblePreview =
    preview && projected.some(({ item }) => item.segment === preview.segment) ? preview : null;
  const weekReady = span === "week" && week?.anchor === day;
  const exportRows = useMemo(
    () =>
      timelineExportRows(
        weekReady && week
          ? week.days.map((item) => ({ day: item.day, segments: item.segments }))
          : [{ day, segments: filteredSegments }],
      ),
    [weekReady, week, day, filteredSegments],
  );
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
      <p className="panel-note">{t(SESSION_ENTRY_COPY.workTimelineBanner)}</p>
      <section className="panel worktime-head">
        <div className="worktime-head-tools">
          <div className="worktime-day-nav">
            <button
              type="button"
              className="date-nav-btn"
              onClick={() => selectDay(shiftTimelineDay(day, -1))}
              aria-label={t("前一天")}
            >
              <Icon name="chevron" size={13} />
            </button>
            <DatePicker ariaLabel={t("选择日期")} value={day} onChange={selectDay} />
            <button
              type="button"
              className="date-nav-btn"
              onClick={() => selectDay(shiftTimelineDay(day, 1))}
              aria-label={t("后一天")}
            >
              <Icon name="chevron" size={13} className="flip" />
            </button>
            <button
              type="button"
              className="worktime-today"
              onClick={() => selectDay(toDateValue(new Date()))}
            >
              {t("今天")}</button>
          </div>
          <Segmented
            ariaLabel={t("时间跨度")}
            value={span}
            options={[
              { value: "day", label: t("日") },
              { value: "week", label: t("周") },
            ]}
            onChange={selectSpan}
          />
          {span === "day" ? (
            <Segmented
              ariaLabel={t("泳道分组")}
              value={laneMode}
              options={[
                { value: "compact", label: t("紧凑排布") },
                { value: "project", label: t("按项目泳道") },
                { value: "source", label: t("按来源泳道") },
              ]}
              onChange={(next) => {
                setPreview(null);
                setLaneMode(next);
              }}
            />
          ) : null}
          <ExportButton
            label={t("导出片段")}
            filename={span === "week" ? t("工作时间线-{v0}-周", { v0: day }) : t("工作时间线-{v0}", { v0: day })}
            headers={TIMELINE_EXPORT_HEADERS.map((header) => t(header))}
            rows={exportRows}
          />
        </div>
        <WorkTimelineKpis data={data} />
      </section>

      <LoadingOverlay active={loading} className="panel worktime-timeline">
        {error ? (
          <EmptyState icon="alertTriangle" tone="warn" title={t("加载失败")} hint={error} />
        ) : !weekReady && segments.length === 0 && !loading ? (
          <EmptyState
            icon="clock"
            title={t("这天没有工作记录")}
            hint={t("换一天试试，或检查数据源是否已同步")}
          />
        ) : weekReady && week ? (
          <WorkTimelineWeek days={week.days} onSessionClick={onSessionClick} />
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

            <div
              className={`worktime-axis-wrap${swimlanes && swimlanes.groups.length > 0 ? " has-swimlanes" : ""}`}
              ref={setAxisWrapEl}
            >
              {swimlanes && swimlanes.groups.length > 0 ? (
                <div className="worktime-axis-corner">
                  {laneMode === "project" ? t("项目") : t("来源")}
                </div>
              ) : null}
              <div
                className="worktime-axis is-brushable"
                aria-label={t("时间轴标尺")}
                title={t("在标尺上水平拖拽可框选放大时段")}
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
                      {t(tick.label)}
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
              {swimlanes && swimlanes.groups.length > 0 ? (
                <div className="worktime-swimlane-labels" style={{ height: lanes * LANE_HEIGHT }}>
                  {swimlanes.groups.map((group) => {
                    const label =
                      laneMode === "project" ? projectLabel(group.key) : sourceLabel(group.key);
                    return (
                      <div
                        key={group.key}
                        className="worktime-swimlane-label"
                        style={{ height: group.laneCount * LANE_HEIGHT }}
                        title={label}
                      >
                        {laneMode === "source" ? <SourceIcon source={group.key} size={13} /> : null}
                        <span className="worktime-swimlane-label-text">{label}</span>
                        <span className="worktime-swimlane-count">{group.segments.length}</span>
                      </div>
                    );
                  })}
                </div>
              ) : null}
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
                {nowLeftPct != null ? (
                  <div
                    className="worktime-now-line"
                    style={{ left: `${nowLeftPct}%` }}
                    aria-hidden="true"
                  />
                ) : null}
                {swimlanes && swimlanes.groups.length > 1
                  ? swimlanes.groups.slice(1).map((group) => (
                      <div
                        key={`sep-${group.key}`}
                        className="worktime-group-divider"
                        style={{ top: group.startLane * LANE_HEIGHT }}
                        aria-hidden="true"
                      />
                    ))
                  : null}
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
                    <span>{t("当前筛选条件下暂无片段")}</span>
                    <button type="button" className="text-btn" onClick={clearFilter}>
                      {t("清除筛选")}</button>
                  </div>
                ) : projected.length === 0 && !loading ? (
                  <div className="worktime-filtered-empty">
                    <span>{t("当前时间窗内暂无片段")}</span>
                    {!isFullDay ? (
                      <button
                        type="button"
                        className="text-btn"
                        onClick={() => setViewport(FULL_DAY_VIEWPORT)}
                      >
                        {t("重置全天")}</button>
                    ) : null}
                  </div>
                ) : swimlanes ? (
                  swimlanes.groups.flatMap((group) =>
                    group.segments.map((projection) => {
                      const { segment } = projection.item;
                      return (
                        <WorkTimelineSegment
                          key={`${segment.source}:${segment.session_id}`}
                          projection={projection}
                          top={(group.startLane + projection.item.lane) * LANE_HEIGHT}
                          highlight={segmentHighlightState(segment, highlight, filter)}
                          tooltipId={visiblePreview?.segment === segment ? tooltipId : undefined}
                          onPreview={setPreview}
                          onSessionClick={onSessionClick}
                        />
                      );
                    }),
                  )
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
