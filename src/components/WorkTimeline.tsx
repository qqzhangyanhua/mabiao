import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { Icon } from "../icons";
import { hashForWorktime, parseWorktimeDay, replaceLocationHash } from "../lib/viewHash";
import { parseDateValue, toDateValue } from "../lib/calendar";
import {
  sourceLabel,
  formatClock,
  formatCompact,
  formatDuration,
  formatHoursMinutes,
  formatRatio,
  formatTokens,
  humanStatus,
  projectLabel,
} from "../lib/format";
import {
  axisTicks,
  DAY_MINUTES,
  dayStartIso,
  DEFAULT_TIMELINE_WIDTH_PX,
  extractTimelineFacets,
  filterSegments,
  formatMinuteClock,
  FULL_DAY_VIEWPORT,
  laneCount,
  layoutSegments,
  MIN_VIEWPORT_SPAN,
  minVisibleMinutes,
  panViewport,
  projectSegments,
  segmentHighlightState,
  viewportFromDrag,
  zoomViewport,
  type LaneSegment,
  type TimelineFilter,
  type TimelineHighlight,
  type TimelineViewport,
} from "../lib/workTimeline";
import type { WorkSegment, WorkTimelineDto } from "../types";
import { DatePicker } from "./ui/DatePicker";
import { EmptyState } from "./EmptyState";
import { KpiCard } from "./Kpi";
import { SourceIcon, SourceLabel } from "./SourceIcon";
import { LoadingOverlay } from "./LoadingOverlay";
import { SESSION_ENTRY_COPY } from "../lib/sessionEntryCopy";

const LANE_HEIGHT = 34;
const TOOLTIP_WIDTH = 260;
const TOOLTIP_HEIGHT = 200;
const TOOLTIP_MARGIN = 14;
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

function segmentLabel(segment: WorkSegment): string {
  return `${projectLabel(segment.project)} · ${sourceLabel(segment.source)}/${segment.model}`;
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
  const [hovered, setHovered] = useState<WorkSegment | null>(null);
  const [tooltipPos, setTooltipPos] = useState<{ x: number; y: number } | null>(null);
  const [viewport, setViewport] = useState<TimelineViewport>(FULL_DAY_VIEWPORT);
  const [filter, setFilter] = useState<TimelineFilter>(EMPTY_FILTER);
  const [highlight, setHighlight] = useState<TimelineHighlight | null>(null);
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
    setHighlight(null);
    setBrush(null);
    brushOriginRef.current = null;
    setHovered(null);
    setTooltipPos(null);
  }

  function clearFilter() {
    setFilter(EMPTY_FILTER);
    setHighlight(null);
  }

  function toggleSourceFilter(source: string) {
    setFilter((prev) => ({ ...prev, source: prev.source === source ? null : source }));
  }

  function toggleProjectFilter(project: string) {
    setFilter((prev) => ({ ...prev, project: prev.project === project ? null : project }));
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
    const handleWheel = (event: WheelEvent) => {
      const current = viewportRef.current;
      const span = current.endMin - current.startMin;
      const rect = axisWrapEl.getBoundingClientRect();
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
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
  const isFullDay = viewport.startMin === 0 && viewport.endMin === DAY_MINUTES;
  const canZoomIn = span > MIN_VIEWPORT_SPAN;
  const canPanLeft = viewport.startMin > 0;
  const canPanRight = viewport.endMin < DAY_MINUTES;
  const panStep = Math.max(15, Math.round(span * 0.25));
  const ticks = axisTicks(viewport);
  const layout = layoutSegments(filteredSegments, dayStartIso(day), minVisibleMinutes(span));
  const projected = projectSegments(layout, viewport, lanesWidth);
  const lanes = Math.max(1, laneCount(layout));

  function handleRulerMouseDown(event: React.MouseEvent<HTMLDivElement>) {
    if (event.button !== 0) {
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) {
      return;
    }
    event.preventDefault();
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

  function handleSegmentEnter(event: React.MouseEvent, item: LaneSegment) {
    setHovered(item.segment);
    setTooltipPos({ x: event.clientX, y: event.clientY });
    setHighlight({
      kind: "segment",
      source: item.segment.source,
      project: item.segment.project,
    });
  }

  function handleSegmentMove(event: React.MouseEvent) {
    if (hovered) {
      setTooltipPos({ x: event.clientX, y: event.clientY });
    }
  }

  function handleSegmentLeave() {
    setHovered(null);
    setTooltipPos(null);
    setHighlight(null);
  }

  function handleSegmentClick(item: LaneSegment) {
    onSessionClick?.({ id: item.segment.session_id, source: item.segment.source });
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
            <div className="worktime-controls">
              <div className="worktime-toolbar">
                <div className="worktime-toolbar-meta">
                  <span className="worktime-window-label">
                    {`${formatMinuteClock(viewport.startMin)} – ${formatMinuteClock(viewport.endMin)}`}
                  </span>
                  {isFiltered ? (
                    <span className="worktime-filter-status">
                      <span>{`当前显示 ${filteredSegments.length} / ${segments.length} 个片段`}</span>
                      <button
                        type="button"
                        className="text-btn worktime-clear-btn"
                        onClick={clearFilter}
                      >
                        清除筛选
                      </button>
                    </span>
                  ) : (
                    <span className="worktime-toolbar-hint">拖拽标尺框选 · ⌘/Ctrl + 滚轮缩放</span>
                  )}
                </div>
                <div className="worktime-zoom-actions">
                  <button
                    type="button"
                    className="ghost-btn ghost-btn-sm"
                    onClick={() => setViewport((prev) => panViewport(prev, -panStep))}
                    disabled={!canPanLeft}
                    aria-label="向左平移"
                    title="向左平移"
                  >
                    <Icon name="chevron" size={12} />
                  </button>
                  <button
                    type="button"
                    className="ghost-btn ghost-btn-sm"
                    onClick={() => setViewport((prev) => panViewport(prev, panStep))}
                    disabled={!canPanRight}
                    aria-label="向右平移"
                    title="向右平移"
                  >
                    <Icon name="chevron" size={12} className="flip" />
                  </button>
                  <button
                    type="button"
                    className="ghost-btn ghost-btn-sm"
                    onClick={() => setViewport((prev) => zoomViewport(prev, 2))}
                    disabled={isFullDay}
                    aria-label="缩小"
                  >
                    缩小
                  </button>
                  <button
                    type="button"
                    className="ghost-btn ghost-btn-sm"
                    onClick={() => setViewport((prev) => zoomViewport(prev, 0.5))}
                    disabled={!canZoomIn}
                    aria-label="放大"
                  >
                    放大
                  </button>
                  <button
                    type="button"
                    className="ghost-btn ghost-btn-sm"
                    onClick={() => setViewport(FULL_DAY_VIEWPORT)}
                    disabled={isFullDay}
                    aria-label="重置全天"
                  >
                    重置全天
                  </button>
                </div>
              </div>

              {facets.sources.length > 0 || facets.projects.length > 0 ? (
                <div className="worktime-facets">
                  {facets.sources.length > 0 ? (
                    <div className="worktime-facet-group">
                      <span className="worktime-facet-label">来源</span>
                      <div className="worktime-chip-list">
                        {facets.sources.map((facet) => {
                          const active = filter.source === facet.value;
                          const linked =
                            highlight?.kind === "segment" && highlight.source === facet.value;
                          const label = sourceLabel(facet.value);
                          return (
                            <button
                              key={facet.value}
                              type="button"
                              className={`worktime-chip${active ? " is-active" : ""}${linked ? " is-linked" : ""}`}
                              aria-pressed={active}
                              aria-label={`来源：${label}（${facet.count}）`}
                              onClick={() => toggleSourceFilter(facet.value)}
                              onMouseEnter={() =>
                                setHighlight({ kind: "source", value: facet.value })
                              }
                              onMouseLeave={() => setHighlight(null)}
                            >
                              <SourceIcon source={facet.value} size={13} />
                              <span className="worktime-chip-text">{label}</span>
                              <span className="worktime-chip-count">{facet.count}</span>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}
                  {facets.projects.length > 0 ? (
                    <div className="worktime-facet-group">
                      <span className="worktime-facet-label">项目</span>
                      <div className="worktime-chip-list">
                        {facets.projects.map((facet) => {
                          const active = filter.project === facet.value;
                          const linked =
                            highlight?.kind === "segment" && highlight.project === facet.value;
                          const label = projectLabel(facet.value);
                          return (
                            <button
                              key={facet.value || "__unlabeled__"}
                              type="button"
                              className={`worktime-chip${active ? " is-active" : ""}${linked ? " is-linked" : ""}`}
                              aria-pressed={active}
                              title={facet.value || label}
                              aria-label={`项目：${label}（${facet.count}）`}
                              onClick={() => toggleProjectFilter(facet.value)}
                              onMouseEnter={() =>
                                setHighlight({ kind: "project", value: facet.value })
                              }
                              onMouseLeave={() => setHighlight(null)}
                            >
                              <span className="worktime-chip-text">{label}</span>
                              <span className="worktime-chip-count">{facet.count}</span>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>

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
                  projected.map(
                    ({ item, leftPct, widthPct, displayMode, clippedLeft, clippedRight }) => {
                      const label = segmentLabel(item.segment);
                      const modeClass =
                        displayMode === "icon"
                          ? " is-icon-only"
                          : displayMode === "compact"
                            ? " is-compact"
                            : " is-full";
                      const clipClass = `${clippedLeft ? " is-clipped-left" : ""}${clippedRight ? " is-clipped-right" : ""}`;
                      const hl = segmentHighlightState(item.segment, highlight, filter);
                      const hlClass =
                        hl === "highlighted"
                          ? " is-highlighted"
                          : hl === "dimmed"
                            ? " is-dimmed"
                            : "";
                      return (
                        <button
                          key={`${item.segment.source}:${item.segment.session_id}`}
                          type="button"
                          className={`worktime-segment${modeClass}${clipClass}${hlClass}`}
                          style={{
                            left: `${leftPct}%`,
                            width: `${widthPct}%`,
                            top: item.lane * LANE_HEIGHT,
                          }}
                          onClick={() => handleSegmentClick(item)}
                          onMouseEnter={(e) => handleSegmentEnter(e, item)}
                          onMouseMove={handleSegmentMove}
                          onMouseLeave={handleSegmentLeave}
                          aria-label={`${label}，点击${SESSION_ENTRY_COPY.openConversationRow}`}
                        >
                          <SourceIcon source={item.segment.source} size={14} />
                          {displayMode === "full" ? (
                            <span className="worktime-segment-text">{label}</span>
                          ) : displayMode === "compact" ? (
                            <span className="worktime-segment-text">
                              {projectLabel(item.segment.project)}
                            </span>
                          ) : null}
                        </button>
                      );
                    },
                  )
                )}
              </div>
            </div>
          </div>
        )}
      </LoadingOverlay>

      {hovered && tooltipPos ? <SegmentTooltip segment={hovered} pos={tooltipPos} /> : null}
    </div>
  );
}

/// 跟随鼠标的明细气泡。不复用 `useAnchoredPanel`——那个 hook 按触发器元素定位，
/// 适合点击展开的浮层；这里需要跟随光标移动，且只在 hover 期间存在，不涉及
/// 点击外部关闭或滚动重定位（鼠标离开横条即消失）。
function SegmentTooltip({ segment, pos }: { segment: WorkSegment; pos: { x: number; y: number } }) {
  const duration = formatDuration(segment.start, segment.end);
  const label = segmentLabel(segment);
  // 气泡默认在鼠标右下方，靠近视口边缘时翻到对侧。
  const flipX = pos.x + TOOLTIP_MARGIN + TOOLTIP_WIDTH > window.innerWidth;
  const flipY = pos.y + TOOLTIP_MARGIN + TOOLTIP_HEIGHT > window.innerHeight;
  return (
    <div
      className="worktime-tooltip"
      role="tooltip"
      style={{
        position: "fixed",
        left: flipX ? pos.x - TOOLTIP_MARGIN - TOOLTIP_WIDTH : pos.x + TOOLTIP_MARGIN,
        top: flipY ? pos.y - TOOLTIP_MARGIN - TOOLTIP_HEIGHT : pos.y + TOOLTIP_MARGIN,
      }}
    >
      <div className="worktime-tooltip-title">{label}</div>
      <dl className="worktime-tooltip-grid">
        <dt>项目</dt>
        <dd>{projectLabel(segment.project)}</dd>
        <dt>来源</dt>
        <dd>
          <SourceLabel source={segment.source} size={14} />
        </dd>
        <dt>模型</dt>
        <dd>{segment.model || "—"}</dd>
        <dt>开始</dt>
        <dd>{formatClock(segment.start)}</dd>
        <dt>结束</dt>
        <dd>{formatClock(segment.end)}</dd>
        <dt>时长</dt>
        <dd>{duration ?? "—"}</dd>
        <dt>Token</dt>
        <dd>{formatTokens(segment.total_tokens)}</dd>
      </dl>
    </div>
  );
}
