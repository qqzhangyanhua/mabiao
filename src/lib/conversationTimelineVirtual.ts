/**
 * 会话时间线视口虚拟化：窗口仍可持有最多 1000 条，DOM 只挂视口附近几十行。
 */

import { groupConversationTurns, type ChatTurn } from "./conversationChat";
import type { ConversationAgentLink, ConversationContextFirstUse, ConversationEvent } from "../types";
import { t } from "../i18n/index";

export const TIMELINE_ROW_ESTIMATE = 96;
export const TIMELINE_OVERSCAN = 12;

export type TimelineVirtualRange = {
  start: number;
  end: number;
  paddingTop: number;
  paddingBottom: number;
  totalHeight: number;
};

export type TimelineHeightAnchor = {
  key: string;
  offset: number;
};

export function timelineRowHeight(
  key: string,
  measured: ReadonlyMap<string, number>,
  estimate = TIMELINE_ROW_ESTIMATE,
): number {
  return measured.get(key) ?? estimate;
}

export function timelineOffsetAt(
  keys: readonly string[],
  index: number,
  measured: ReadonlyMap<string, number>,
  estimate = TIMELINE_ROW_ESTIMATE,
): number {
  const limit = Math.min(Math.max(index, 0), keys.length);
  let offset = 0;
  for (let i = 0; i < limit; i += 1) {
    offset += timelineRowHeight(keys[i], measured, estimate);
  }
  return offset;
}

export function timelineVisibleRange({
  scrollTop,
  viewportHeight,
  keys,
  measured,
  overscan = TIMELINE_OVERSCAN,
  estimate = TIMELINE_ROW_ESTIMATE,
  preferEnd = false,
}: {
  scrollTop: number;
  viewportHeight: number;
  keys: readonly string[];
  measured: ReadonlyMap<string, number>;
  overscan?: number;
  estimate?: number;
  preferEnd?: boolean;
}): TimelineVirtualRange {
  const n = keys.length;
  if (n === 0) {
    return { start: 0, end: 0, paddingTop: 0, paddingBottom: 0, totalHeight: 0 };
  }

  // 单遍前缀和 + 二分查找：把原来的 4 遍 O(N) 扫描降为 1 遍 O(N) + O(log N)。
  const offsets = new Float64Array(n + 1);
  let totalHeight = 0;
  for (let i = 0; i < n; i += 1) {
    offsets[i] = totalHeight;
    totalHeight += measured.get(keys[i]) ?? estimate;
  }
  offsets[n] = totalHeight;

  let viewH = viewportHeight;
  let top = scrollTop;
  if (viewH <= 0) {
    viewH = estimate * (overscan * 2 + 8);
    top = preferEnd ? Math.max(0, totalHeight - viewH) : 0;
  } else if (preferEnd && top <= 0 && totalHeight > viewH) {
    top = Math.max(0, totalHeight - viewH);
  }
  top = Math.min(Math.max(0, top), Math.max(0, totalHeight));

  // 第一个满足 offsets[i + 1] > top 的下标
  let lo = 0;
  let hi = n;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (offsets[mid + 1] > top) {
      hi = mid;
    } else {
      lo = mid + 1;
    }
  }
  let start = lo;

  const viewEnd = top + viewH;
  let end = start;
  while (end < n && offsets[end] < viewEnd) {
    end += 1;
  }

  start = Math.max(0, start - overscan);
  end = Math.min(n, end + overscan);
  const paddingTop = offsets[start];
  const afterEnd = offsets[end];
  return {
    start,
    end,
    paddingTop,
    paddingBottom: Math.max(0, totalHeight - afterEnd),
    totalHeight,
  };
}

export function timelineAnchorAtOffset(
  keys: readonly string[],
  scrollTop: number,
  measured: ReadonlyMap<string, number>,
  estimate = TIMELINE_ROW_ESTIMATE,
  eligible?: ReadonlySet<string>,
): TimelineHeightAnchor | null {
  let start = 0;
  for (const key of keys) {
    const height = timelineRowHeight(key, measured, estimate);
    if ((!eligible || eligible.has(key)) && start + height > scrollTop) {
      return { key, offset: start - scrollTop };
    }
    start += height;
  }
  if (eligible) {
    for (let i = keys.length - 1; i >= 0; i -= 1) {
      if (eligible.has(keys[i])) {
        return { key: keys[i], offset: 0 };
      }
    }
    return null;
  }
  return keys.length > 0 ? { key: keys[keys.length - 1], offset: 0 } : null;
}

export function timelineScrollTopForAnchor(
  anchor: TimelineHeightAnchor,
  keys: readonly string[],
  measured: ReadonlyMap<string, number>,
  estimate = TIMELINE_ROW_ESTIMATE,
): number | null {
  const index = keys.indexOf(anchor.key);
  if (index < 0) {
    return null;
  }
  return Math.max(0, timelineOffsetAt(keys, index, measured, estimate) - anchor.offset);
}

export function timelineScrollCorrection({
  itemOffset,
  previousHeight,
  nextHeight,
  scrollTop,
}: {
  itemOffset: number;
  previousHeight: number;
  nextHeight: number;
  scrollTop: number;
}): number {
  if (itemOffset + previousHeight <= scrollTop) {
    return nextHeight - previousHeight;
  }
  return 0;
}

export function pruneTimelineMeasurements(
  measured: Map<string, number>,
  keys: readonly string[],
): void {
  const allowed = new Set(keys);
  for (const key of measured.keys()) {
    if (!allowed.has(key)) {
      measured.delete(key);
    }
  }
}

export type TimelineRow =
  | { key: string; type: "gate"; edge: "before" | "after" }
  | { key: string; type: "error"; message: string }
  | { key: string; type: "event"; event: ConversationEvent }
  | { key: string; type: "chat"; turn: ChatTurn }
  | { key: string; type: "unadapted"; events: ConversationEvent[] }
  | { key: string; type: "trailing"; links: ConversationAgentLink[] }
  | { key: string; type: "first_use"; marker: ConversationContextFirstUse };

export function buildTimelineRows({
  events,
  hasMoreBefore,
  hasMoreAfter,
  error,
  agentLinks,
  firstUses = [],
}: {
  events: readonly ConversationEvent[];
  hasMoreBefore: boolean;
  hasMoreAfter: boolean;
  error: string | null;
  agentLinks: readonly ConversationAgentLink[];
  firstUses?: readonly ConversationContextFirstUse[];
}): TimelineRow[] {
  const eventIds = new Set(events.map((event) => event.event_id));
  const markersByEvent = new Map<string, ConversationContextFirstUse[]>();
  for (const marker of firstUses) {
    const list = markersByEvent.get(marker.event_id) ?? [];
    list.push(marker);
    markersByEvent.set(marker.event_id, list);
  }
  const rows: TimelineRow[] = [];
  if (hasMoreBefore) {
    rows.push({ key: "gate:before", type: "gate", edge: "before" });
  }
  if (error) {
    rows.push({ key: "error", type: "error", message: error });
  }
  const unadapted = events.filter((event) => event.kind === "unadapted");
  for (const turn of groupConversationTurns(events)) {
    for (const eventId of turn.eventIds) {
      for (const marker of markersByEvent.get(eventId) ?? []) {
        rows.push({
          key: `first-use:${marker.event_id}:${marker.item_kind}:${marker.item_id}:${t(marker.label)}`,
          type: "first_use",
          marker,
        });
      }
    }
    rows.push({ key: `chat:${turn.id}`, type: "chat", turn });
  }
  if (unadapted.length > 0) {
    rows.push({ key: "unadapted", type: "unadapted", events: unadapted });
  }
  if (hasMoreAfter) {
    rows.push({ key: "gate:after", type: "gate", edge: "after" });
  }
  const trailing = agentLinks.filter(
    (link) => link.launch_event_id === null || !eventIds.has(link.launch_event_id),
  );
  if (trailing.length > 0) {
    rows.push({ key: "trailing", type: "trailing", links: [...trailing] });
  }
  return rows;
}

/** 精确查找某个 eventId 所在的行索引；不回落到未适配组。 */
export function timelineEventRowIndex(
  rows: readonly TimelineRow[],
  eventId: string | null,
): number {
  if (!eventId) {
    return -1;
  }
  return rows.findIndex((row) => {
    if (row.type === "chat") {
      return row.turn.eventIds.includes(eventId);
    }
    if (row.type === "event") {
      return row.event.event_id === eventId;
    }
    if (row.type === "unadapted") {
      return row.events.some((event) => event.event_id === eventId);
    }
    return false;
  });
}

export function timelineHighlightIndex(
  rows: readonly TimelineRow[],
  highlightEventId: string | null,
): number {
  if (!highlightEventId) {
    return -1;
  }
  const index = timelineEventRowIndex(rows, highlightEventId);
  if (index >= 0) {
    return index;
  }
  return rows.findIndex((row) => row.type === "unadapted");
}

/** 计算当前滚动位置对应的锚定事件 sequence（供轮次导航定位当前所处人类轮次）。 */
const sequenceIndexCache = new WeakMap<readonly ConversationEvent[], Map<string, number>>();

function sequenceMapFor(events: readonly ConversationEvent[]): Map<string, number> {
  let cached = sequenceIndexCache.get(events);
  if (!cached) {
    cached = new Map<string, number>();
    for (const event of events) {
      cached.set(event.event_id, event.sequence);
    }
    sequenceIndexCache.set(events, cached);
  }
  return cached;
}

export function timelineVisibleSequence({
  rows,
  keys,
  scrollTop,
  viewportHeight,
  measured,
  events,
  preferEnd = false,
  estimate = TIMELINE_ROW_ESTIMATE,
}: {
  rows: readonly TimelineRow[];
  keys: readonly string[];
  scrollTop: number;
  viewportHeight: number;
  measured: ReadonlyMap<string, number>;
  events: readonly ConversationEvent[];
  preferEnd?: boolean;
  estimate?: number;
}): number | null {
  if (events.length === 0 || rows.length === 0) {
    return null;
  }
  if (preferEnd && (viewportHeight <= 0 || scrollTop <= 0)) {
    return events[events.length - 1]?.sequence ?? null;
  }
  const sequenceById = sequenceMapFor(events);
  const rowSequence = (row: TimelineRow): number | null => {
    if (row.type === "chat") {
      for (const id of row.turn.eventIds) {
        const seq = sequenceById.get(id);
        if (seq !== undefined) {
          return seq;
        }
      }
      return null;
    }
    if (row.type === "event") {
      return row.event.sequence;
    }
    if (row.type === "unadapted") {
      return row.events[0]?.sequence ?? null;
    }
    return null;
  };
  // 跳转到目标行时定位到 Math.max(0, rowTop - 8)，加 16px 探测点可稳定落在目标行内
  const probe = scrollTop + 16;
  let offset = 0;
  let firstEventSeq: number | null = null;
  let lastEventSeq: number | null = null;
  for (let i = 0; i < rows.length; i += 1) {
    const row = rows[i];
    const seq = rowSequence(row);
    if (seq !== null) {
      if (firstEventSeq === null) {
        firstEventSeq = seq;
      }
      lastEventSeq = seq;
    }
    const height = timelineRowHeight(keys[i] ?? row.key, measured, estimate);
    if (seq !== null && offset + height > probe) {
      return seq;
    }
    offset += height;
  }
  return lastEventSeq ?? firstEventSeq;
}

export function timelineViewKind({
  loading,
  error,
  eventCount,
  eventsLength,
  agentLinkCount,
}: {
  loading: boolean;
  error: string | null;
  eventCount: number;
  eventsLength: number;
  agentLinkCount: number;
}): "loading" | "error" | "empty" | "rows" {
  if (loading && eventsLength === 0) {
    return "loading";
  }
  if (error && eventsLength === 0) {
    return "error";
  }
  if (!loading && !error && eventCount === 0 && eventsLength === 0 && agentLinkCount === 0) {
    return "empty";
  }
  return "rows";
}
