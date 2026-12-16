import type { WorkSegment } from "../types";

export const DAY_MINUTES = 24 * 60;
/** 极短/零时长的会话仍给这么多分钟宽度，保证在时间轴上可见、可点击。 */
export const MIN_SEGMENT_MINUTES = 6;
/** 单日时间轴最小缩放跨度（1 小时）。 */
export const MIN_VIEWPORT_SPAN = 60;
/** 未测得容器宽度时的默认时间轴像素宽度。 */
export const DEFAULT_TIMELINE_WIDTH_PX = 960;
/** 极短片段保底可点按像素宽度（容纳居中 14px 品牌图标）。 */
export const MIN_SEGMENT_WIDTH_PX = 24;
/** 片段显示「图标 + 项目短名」的最小像素宽度（低于此宽度只居中展示品牌图标，避免残字截断）。 */
const COMPACT_LABEL_MIN_PX = 76;
/** 片段显示完整「项目 · 来源/模型」的最小像素宽度。 */
const FULL_LABEL_MIN_PX = 160;

export type TimelineViewport = {
  startMin: number;
  endMin: number;
};

export type AxisTick = {
  minute: number;
  label: string;
  leftPct: number;
};

export type SegmentDisplayMode = "full" | "compact" | "icon";

export type ProjectedSegment = {
  item: LaneSegment;
  leftPct: number;
  widthPct: number;
  displayMode: SegmentDisplayMode;
  clippedLeft: boolean;
  clippedRight: boolean;
};

export type TimelineFacet = {
  value: string;
  count: number;
};

export type TimelineFacets = {
  sources: TimelineFacet[];
  projects: TimelineFacet[];
};

export type TimelineFilter = {
  source: string | null;
  project: string | null;
};

export type TimelineHighlight =
  | { kind: "source"; value: string }
  | { kind: "project"; value: string }
  | { kind: "segment"; source: string; project: string };

export type HighlightState = "normal" | "highlighted" | "dimmed";

export const FULL_DAY_VIEWPORT: TimelineViewport = {
  startMin: 0,
  endMin: DAY_MINUTES,
};

export type LaneSegment = {
  segment: WorkSegment;
  startMinutes: number;
  endMinutes: number;
  lane: number;
};

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/** 把一个 ISO 时刻换算成距 `dayStartIso` 的分钟数，钳制在 [0, 1440]。两者都是完整 ISO
 * 时刻（带偏移），用 epoch 差值计算，不依赖运行环境的时区设置。 */
export function minutesSinceDayStart(iso: string, dayStartIso: string): number {
  const start = Date.parse(dayStartIso);
  const at = Date.parse(iso);
  if (Number.isNaN(start) || Number.isNaN(at)) {
    return 0;
  }
  return clamp(Math.round((at - start) / 60_000), 0, DAY_MINUTES);
}

function placeInLane(laneEnds: number[], start: number, end: number): number {
  const available = laneEnds.findIndex((laneEnd) => laneEnd <= start + 1e-9);
  const lane = available === -1 ? laneEnds.length : available;
  laneEnds[lane] = end;
  return lane;
}

/**
 * 泳道贪心布局：按开始时间排序后，把每个片段放进第一条「结束时间不晚于当前片段开始时间」
 * 的已有泳道；找不到就新开一条。零/极短时长的片段会被撑到 `minMinutes` 宽，
 * 但撑宽只影响布局，不改变片段本身携带的时间/token 数据。
 */
export function layoutSegments(
  segments: WorkSegment[],
  dayStartIso: string,
  minMinutes = MIN_SEGMENT_MINUTES,
): LaneSegment[] {
  const safeMin = Math.max(0, minMinutes);
  const withMinutes = segments
    .map((segment) => {
      const startMinutes = minutesSinceDayStart(segment.start, dayStartIso);
      const rawEnd = minutesSinceDayStart(segment.end, dayStartIso);
      const endMinutes = Math.min(DAY_MINUTES, Math.max(rawEnd, startMinutes + safeMin));
      return { segment, startMinutes, endMinutes };
    })
    .sort((a, b) => a.startMinutes - b.startMinutes || a.endMinutes - b.endMinutes);

  const laneEnds: number[] = [];
  return withMinutes.map((item) => ({
    ...item,
    lane: placeInLane(laneEnds, item.startMinutes, item.endMinutes),
  }));
}

/** 布局用掉的泳道数，即时间轴上出现过的「同时进行」峰值。 */
export function laneCount(layout: LaneSegment[]): number {
  return layout.reduce((max, item) => Math.max(max, item.lane + 1), 0);
}

/** 所选本地日历日（YYYY-MM-DD）零点对应的 ISO 时刻，供 `layoutSegments` 当基准。 */
export function dayStartIso(day: string): string {
  return new Date(`${day}T00:00:00`).toISOString();
}

/** 将当天分钟偏移 [0, 1440] 格式化为 HH:MM（含 00:00 与 24:00）。 */
export function formatMinuteClock(minute: number): string {
  const clamped = clamp(Math.round(minute), 0, DAY_MINUTES);
  const hours = Math.floor(clamped / 60);
  const mins = clamped % 60;
  return `${String(hours).padStart(2, "0")}:${String(mins).padStart(2, "0")}`;
}

/** 钳制可见时间窗到 [0, 1440]，并保证跨度不小于 `MIN_VIEWPORT_SPAN`（60 分钟）。 */
export function clampViewport(startMin: number, endMin: number): TimelineViewport {
  if (!Number.isFinite(startMin) || !Number.isFinite(endMin)) {
    return FULL_DAY_VIEWPORT;
  }
  const lo = clamp(Math.min(startMin, endMin), 0, DAY_MINUTES);
  const hi = clamp(Math.max(startMin, endMin), 0, DAY_MINUTES);
  const span = clamp(Math.round(hi - lo), MIN_VIEWPORT_SPAN, DAY_MINUTES);
  const mid = (lo + hi) / 2;
  const start = clamp(Math.round(mid - span / 2), 0, DAY_MINUTES - span);
  return { startMin: start, endMin: start + span };
}

/** 以 `anchorMin`（默认当前窗口中点）为中心按比例 `factor` 缩放时间窗。 */
export function zoomViewport(
  viewport: TimelineViewport,
  factor: number,
  anchorMin?: number,
): TimelineViewport {
  const safe = clampViewport(viewport.startMin, viewport.endMin);
  if (!Number.isFinite(factor) || factor <= 0) {
    return safe;
  }
  const currentSpan = safe.endMin - safe.startMin;
  const nextSpan = clamp(Math.round(currentSpan * factor), MIN_VIEWPORT_SPAN, DAY_MINUTES);
  const anchor =
    anchorMin == null
      ? (safe.startMin + safe.endMin) / 2
      : clamp(anchorMin, safe.startMin, safe.endMin);
  const ratio = currentSpan > 0 ? (anchor - safe.startMin) / currentSpan : 0.5;
  const nextStart = clamp(Math.round(anchor - ratio * nextSpan), 0, DAY_MINUTES - nextSpan);
  return { startMin: nextStart, endMin: nextStart + nextSpan };
}

/** 平移可见时间窗，保持当前跨度不变并钳制在 [0, 1440]。 */
export function panViewport(viewport: TimelineViewport, deltaMin: number): TimelineViewport {
  const safe = clampViewport(viewport.startMin, viewport.endMin);
  if (!Number.isFinite(deltaMin)) {
    return safe;
  }
  const span = safe.endMin - safe.startMin;
  const nextStart = clamp(Math.round(safe.startMin + deltaMin), 0, DAY_MINUTES - span);
  return { startMin: nextStart, endMin: nextStart + span };
}

/** 将标尺上 [0..1] 的拖拽起止比例映射到当前时间窗内，并钳制到合法最小跨度。 */
export function viewportFromDrag(
  startRatio: number,
  endRatio: number,
  current: TimelineViewport,
): TimelineViewport {
  const safe = clampViewport(current.startMin, current.endMin);
  const r1 = clamp(startRatio, 0, 1);
  const r2 = clamp(endRatio, 0, 1);
  const span = safe.endMin - safe.startMin;
  const lo = safe.startMin + Math.min(r1, r2) * span;
  const hi = safe.startMin + Math.max(r1, r2) * span;
  return clampViewport(lo, hi);
}

/** 按当前可见时间跨度选择刻度间隔（3h / 1h / 30m / 15m）。 */
export function axisTickStep(spanMinutes: number): number {
  if (spanMinutes > 720) {
    return 180;
  }
  if (spanMinutes > 240) {
    return 60;
  }
  if (spanMinutes > 120) {
    return 30;
  }
  return 15;
}

/** 生成当前可见时间窗内的对齐标尺刻度及其百分比位置。 */
export function axisTicks(viewport: TimelineViewport, maxTicks = Infinity): AxisTick[] {
  const safe = clampViewport(viewport.startMin, viewport.endMin);
  const span = safe.endMin - safe.startMin;
  const baseStep = axisTickStep(span);
  const step = baseStep * Math.max(1, Math.ceil(span / (baseStep * (maxTicks - 1))));
  const first = Math.ceil(safe.startMin / step) * step;
  const ticks: AxisTick[] = [];
  for (let minute = first; minute <= safe.endMin; minute += step) {
    ticks.push({
      minute,
      label: formatMinuteClock(minute),
      leftPct: ((minute - safe.startMin) / span) * 100,
    });
  }
  return ticks;
}

/** 极短片段保底可见分钟数随当前可见窗口跨度等比缩放。 */
export function minVisibleMinutes(spanMinutes: number): number {
  const clampedSpan = clamp(spanMinutes, MIN_VIEWPORT_SPAN, DAY_MINUTES);
  return (clampedSpan / DAY_MINUTES) * MIN_SEGMENT_MINUTES;
}

/** 按片段在容器内的渲染像素宽度决定标签降级形态：完整 / 紧凑项目名 / 仅品牌图标。 */
export function segmentDisplayMode(
  widthPct: number,
  containerWidthPx = DEFAULT_TIMELINE_WIDTH_PX,
): SegmentDisplayMode {
  const safeContainer = containerWidthPx > 0 ? containerWidthPx : DEFAULT_TIMELINE_WIDTH_PX;
  const px = (widthPct / 100) * safeContainer;
  if (px + 1e-6 >= FULL_LABEL_MIN_PX) {
    return "full";
  }
  if (px + 1e-6 >= COMPACT_LABEL_MIN_PX) {
    return "compact";
  }
  return "icon";
}

/** 将泳道片段裁剪并投影到可见时间窗百分比坐标，保证极短片段可点按且不越界。 */
export function projectSegments(
  layout: LaneSegment[],
  viewport: TimelineViewport,
  containerWidthPx = DEFAULT_TIMELINE_WIDTH_PX,
): ProjectedSegment[] {
  const safe = clampViewport(viewport.startMin, viewport.endMin);
  const span = safe.endMin - safe.startMin;
  const safeWidth = containerWidthPx > 0 ? containerWidthPx : DEFAULT_TIMELINE_WIDTH_PX;
  const minClickablePct = Math.min(100, (MIN_SEGMENT_WIDTH_PX / safeWidth) * 100);
  const projected: ProjectedSegment[] = [];

  for (const item of layout) {
    if (item.endMinutes <= safe.startMin || item.startMinutes >= safe.endMin) {
      continue;
    }
    const clippedLeft = item.startMinutes < safe.startMin;
    const clippedRight = item.endMinutes > safe.endMin;
    const clippedStart = Math.max(item.startMinutes, safe.startMin);
    const clippedEnd = Math.min(item.endMinutes, safe.endMin);
    const rawLeftPct = ((clippedStart - safe.startMin) / span) * 100;
    const rawWidthPct = ((clippedEnd - clippedStart) / span) * 100;
    const widthPct = Math.min(100, Math.max(rawWidthPct, minClickablePct));
    const leftPct = Math.min(rawLeftPct, Math.max(0, 100 - widthPct));

    projected.push({
      item,
      leftPct,
      widthPct,
      displayMode: segmentDisplayMode(widthPct, safeWidth),
      clippedLeft,
      clippedRight,
    });
  }
  // 裁剪和最小点击宽度都会改变横条边界，按最终可点击的范围重新排泳道。
  const laneEnds: number[] = [];
  return projected
    .sort((a, b) => a.leftPct - b.leftPct)
    .map((entry) => ({
      ...entry,
      item: {
        ...entry.item,
        lane: placeInLane(laneEnds, entry.leftPct, entry.leftPct + entry.widthPct),
      },
    }));
}

function countFacets(values: Iterable<string>): TimelineFacet[] {
  const counts = new Map<string, number>();
  for (const value of values) {
    counts.set(value, (counts.get(value) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([value, count]) => ({ value, count }))
    .sort((a, b) => b.count - a.count || a.value.localeCompare(b.value));
}

/** 提取当日片段中实际出现过的来源与项目集合（按出现次数倒序、字典序兜底）。 */
export function extractTimelineFacets(segments: WorkSegment[]): TimelineFacets {
  return {
    sources: countFacets(segments.map((s) => s.source)),
    projects: countFacets(segments.map((s) => s.project)),
  };
}

/** 按选中的来源与项目过滤片段（不改写原数组，也不影响当日全局权威汇总）。 */
export function filterSegments(segments: WorkSegment[], filter: TimelineFilter): WorkSegment[] {
  if (filter.source == null && filter.project == null) {
    return segments;
  }
  return segments.filter(
    (seg) =>
      (filter.source == null || seg.source === filter.source) &&
      (filter.project == null || seg.project === filter.project),
  );
}

/** 根据当前悬停对象（芯片或泳道片段）与生效筛选计算某片段的高亮/压暗态。 */
export function segmentHighlightState(
  segment: WorkSegment,
  highlight: TimelineHighlight | null,
  activeFilter: TimelineFilter = { source: null, project: null },
): HighlightState {
  if (highlight == null) {
    return "normal";
  }
  if (highlight.kind === "source") {
    return segment.source === highlight.value ? "highlighted" : "dimmed";
  }
  if (highlight.kind === "project") {
    return segment.project === highlight.value ? "highlighted" : "dimmed";
  }
  let matched: boolean;
  if (activeFilter.source != null && activeFilter.project == null) {
    matched = segment.project === highlight.project;
  } else if (activeFilter.project != null && activeFilter.source == null) {
    matched = segment.source === highlight.source;
  } else {
    matched = segment.source === highlight.source || segment.project === highlight.project;
  }
  return matched ? "highlighted" : "dimmed";
}

export type TimelineLaneMode = "compact" | "project" | "source";

export type SwimlaneGroup = {
  key: string;
  startLane: number;
  laneCount: number;
  segments: ProjectedSegment[];
};

/** 将投影后的片段按项目或来源分组重排泳道，返回各分组的起始泳道索引与组内片段。 */
export function groupProjectedSegments(
  projected: ProjectedSegment[],
  mode: Exclude<TimelineLaneMode, "compact">,
): { groups: SwimlaneGroup[]; totalLanes: number } {
  const buckets = new Map<string, ProjectedSegment[]>();
  const totals = new Map<string, number>();
  for (const entry of projected) {
    const key = mode === "project" ? entry.item.segment.project : entry.item.segment.source;
    const list = buckets.get(key) ?? [];
    list.push(entry);
    buckets.set(key, list);
    totals.set(key, (totals.get(key) ?? 0) + entry.item.segment.total_tokens);
  }
  const orderedKeys = [...buckets.keys()].sort(
    (a, b) => (totals.get(b) ?? 0) - (totals.get(a) ?? 0) || a.localeCompare(b),
  );
  const groups: SwimlaneGroup[] = [];
  let cursor = 0;
  for (const key of orderedKeys) {
    const items = buckets.get(key) ?? [];
    const laneEnds: number[] = [];
    const placed = [...items]
      .sort((a, b) => a.leftPct - b.leftPct)
      .map((entry) => ({
        ...entry,
        item: {
          ...entry.item,
          lane: placeInLane(laneEnds, entry.leftPct, entry.leftPct + entry.widthPct),
        },
      }));
    const count = Math.max(1, laneEnds.length);
    groups.push({ key, startLane: cursor, laneCount: count, segments: placed });
    cursor += count;
  }
  return { groups, totalLanes: Math.max(1, cursor) };
}
