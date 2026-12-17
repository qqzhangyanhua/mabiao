import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
  type UIEvent,
} from "react";
import { conversationScrollLoadEdge } from "../lib/conversationFollow";
import { emptyCategoryCopy } from "../lib/conversationEventSearch";
import { useConversationEventPages } from "../lib/useConversationEventPages";
import {
  buildTimelineRows,
  pruneTimelineMeasurements,
  TIMELINE_ROW_ESTIMATE,
  timelineAnchorAtOffset,
  timelineEventRowIndex,
  timelineHighlightIndex,
  timelineOffsetAt,
  timelineScrollCorrection,
  timelineScrollTopForAnchor,
  timelineViewKind,
  timelineVisibleRange,
  timelineVisibleSequence,
  type TimelineHeightAnchor,
} from "../lib/conversationTimelineVirtual";
import type { ConversationToolsMode } from "../lib/conversationSplitPrefs";
import type {
  ConversationAgentLink,
  ConversationContextFirstUse,
  ConversationEvent,
  ConversationEventCategory,
} from "../types";
import { TimelineRowView, TimelineVirtualRow } from "./ConversationTimelineRow";
import { EmptyState } from "./EmptyState";
import { Spinner } from "./Spinner";
import { t } from "../i18n/index";

export type ConversationTimelineHandle = {
  jumpToStart: () => Promise<void>;
  jumpToEnd: () => Promise<void>;
  jumpToEvent: (eventId: string, sequence: number) => Promise<void>;
};

export type ConversationTimelineProps = {
  source: string;
  sessionId: string;
  revision: string;
  eventCount: number;
  category?: ConversationEventCategory;
  toolsMode?: ConversationToolsMode;
  agentLinks: ConversationAgentLink[];
  expandedRelationshipIds: string[];
  depth?: number;
  followLatest?: boolean;
  initialSequence?: number | null;
  highlightEventId?: string | null;
  highlightSequence?: number | null;
  highlightToken?: number;
  highlightQuery?: string | null;
  highlightSnippet?: string | null;
  firstUses?: ConversationContextFirstUse[];
  onTotalCountChange?: (totalCount: number | null) => void;
  onRevealContextItem?: (itemKey: string) => void;
  onToggleChild: (link: ConversationAgentLink) => void;
  onOpenChild: (link: ConversationAgentLink) => void;
  timelineRef?: RefObject<HTMLDivElement | null>;
  timelineApiRef?: RefObject<ConversationTimelineHandle | null>;
  onScroll?: (event: UIEvent<HTMLDivElement>) => void;
  onWindowChange?: (edges: { hasMoreBefore: boolean; hasMoreAfter: boolean }) => void;
  onCaptureScrollAnchor?: () => void;
  onLoadedEventsChange?: (events: readonly ConversationEvent[]) => void;
  onVisibleSequenceChange?: (sequence: number | null) => void;
};

export function ConversationTimeline({
  source,
  sessionId,
  revision,
  eventCount,
  category = "all",
  toolsMode = "compact",
  agentLinks,
  expandedRelationshipIds,
  depth = 0,
  followLatest = false,
  initialSequence = null,
  highlightEventId = null,
  highlightSequence = null,
  highlightToken = 0,
  highlightQuery = null,
  highlightSnippet = null,
  firstUses = [],
  onTotalCountChange,
  onRevealContextItem,
  onToggleChild,
  onOpenChild,
  timelineRef,
  timelineApiRef,
  onScroll,
  onWindowChange,
  onCaptureScrollAnchor,
  onLoadedEventsChange,
  onVisibleSequenceChange,
}: ConversationTimelineProps) {
  const {
    eventWindow,
    totalCount,
    loading,
    loadingEarlier,
    loadingLater,
    error,
    loadEarlier,
    loadLater,
    jumpToFirst,
    jumpToLast,
    jumpToSequence,
    applyEventContent,
  } = useConversationEventPages({
    source,
    sessionId,
    revision,
    category,
    followLatest,
    initialSequence,
  });
  const scrolledTargetKeyRef = useRef<string | null>(null);
  const consumedCatalogHighlightRef = useRef<string | null>(null);
  const lastJumpTokenRef = useRef(0);
  const events = eventWindow.events;
  const effectiveAgentLinks = useMemo(
    () => (category === "all" ? agentLinks : []),
    [agentLinks, category],
  );
  const firstSequence = events[0]?.sequence;
  const lastSequence = events[events.length - 1]?.sequence;
  const nodeRef = useRef<HTMLDivElement | null>(null);
  const visibleAnchorRef = useRef<TimelineHeightAnchor | null>(null);
  const pendingJumpRef = useRef<"top" | "bottom" | null>(null);
  const pendingTargetRef = useRef<{ eventId: string; sequence: number } | null>(null);
  const programmaticScrollTopRef = useRef<number | null>(null);
  const edgeRequestRef = useRef(false);
  const fallbackApiRef = useRef<ConversationTimelineHandle | null>(null);
  const measuredLiveRef = useRef(new Map<string, number>());
  const measureQueued = useRef(false);
  const [viewport, setViewport] = useState({ scrollTop: 0, height: 0 });
  const [measured, setMeasured] = useState(() => new Map<string, number>());
  const [preferEndSuppressed, setPreferEndSuppressed] = useState(initialSequence !== null);

  const setTimelineNode = (node: HTMLDivElement | null) => {
    nodeRef.current = node;
    if (timelineRef) {
      timelineRef.current = node;
    }
  };

  const rows = useMemo(
    () =>
      buildTimelineRows({
        events,
        hasMoreBefore: eventWindow.hasMoreBefore,
        hasMoreAfter: eventWindow.hasMoreAfter,
        error,
        agentLinks: effectiveAgentLinks,
        firstUses,
      }),
    [
      effectiveAgentLinks,
      error,
      eventWindow.hasMoreAfter,
      eventWindow.hasMoreBefore,
      events,
      firstUses,
    ],
  );

  const keys = useMemo(() => rows.map((row) => row.key), [rows]);

  const syncViewport = useCallback(() => {
    const node = nodeRef.current;
    if (!node) {
      return;
    }
    const next = { scrollTop: node.scrollTop, height: node.clientHeight };
    setViewport((current) =>
      current.scrollTop === next.scrollTop && current.height === next.height ? current : next,
    );
  }, []);

  const preferEnd = followLatest && !eventWindow.hasMoreAfter && !preferEndSuppressed;
  const range = timelineVisibleRange({
    scrollTop: viewport.scrollTop,
    viewportHeight: viewport.height,
    keys,
    measured,
    preferEnd,
  });

  const measureRow = useCallback(
    (key: string, height: number) => {
      if (height <= 0) {
        return;
      }
      const live = measuredLiveRef.current;
      const previousMeasured = live.get(key);
      if (previousMeasured === height) {
        return;
      }
      const previous = previousMeasured ?? TIMELINE_ROW_ESTIMATE;
      const index = keys.indexOf(key);
      const node = nodeRef.current;
      if (node && index >= 0) {
        const itemOffset = timelineOffsetAt(keys, index, live);
        const correction = timelineScrollCorrection({
          itemOffset,
          previousHeight: previous,
          nextHeight: height,
          scrollTop: node.scrollTop,
        });
        if (correction !== 0) {
          node.scrollTop += correction;
        }
      }
      live.set(key, height);
      if (measureQueued.current) {
        return;
      }
      measureQueued.current = true;
      queueMicrotask(() => {
        measureQueued.current = false;
        if (!nodeRef.current) {
          return;
        }
        setMeasured(new Map(measuredLiveRef.current));
        syncViewport();
      });
    },
    [keys, syncViewport],
  );

  useLayoutEffect(() => {
    const live = measuredLiveRef.current;
    const size = live.size;
    pruneTimelineMeasurements(live, keys);
    if (live.size !== size) {
      setMeasured(new Map(live));
    }
  }, [keys]);

  useLayoutEffect(() => {
    const node = nodeRef.current;
    const jump = pendingJumpRef.current;
    const visible = visibleAnchorRef.current;
    pendingJumpRef.current = null;
    visibleAnchorRef.current = null;
    if (node) {
      if (jump === "top") {
        programmaticScrollTopRef.current = 0;
        node.scrollTop = 0;
        onVisibleSequenceChange?.(firstSequence ?? null);
      } else if (jump === "bottom") {
        programmaticScrollTopRef.current = node.scrollHeight;
        node.scrollTop = node.scrollHeight;
        onVisibleSequenceChange?.(lastSequence ?? null);
      } else if (visible) {
        const top = timelineScrollTopForAnchor(visible, keys, measuredLiveRef.current);
        if (top !== null) {
          programmaticScrollTopRef.current = top;
          node.scrollTop = top;
        }
      } else if (preferEnd && !pendingTargetRef.current) {
        node.scrollTop = node.scrollHeight;
      }
    }
    syncViewport();
  }, [
    eventWindow.hasMoreAfter,
    events.length,
    firstSequence,
    keys,
    lastSequence,
    onVisibleSequenceChange,
    preferEnd,
    syncViewport,
  ]);

  useEffect(() => {
    pendingTargetRef.current = null;
  }, [category, sessionId, source]);

  useEffect(() => {
    if (!loading) {
      onLoadedEventsChange?.(events);
    }
  }, [events, loading, onLoadedEventsChange]);

  useEffect(() => {
    onTotalCountChange?.(totalCount);
  }, [onTotalCountChange, totalCount]);

  useEffect(() => {
    if (
      highlightToken <= 0 ||
      highlightSequence == null ||
      highlightToken === lastJumpTokenRef.current
    ) {
      return;
    }
    lastJumpTokenRef.current = highlightToken;
    pendingTargetRef.current = null;
    onCaptureScrollAnchor?.();
    void jumpToSequence(highlightSequence);
  }, [highlightSequence, highlightToken, jumpToSequence, onCaptureScrollAnchor]);

  useLayoutEffect(() => {
    const target = pendingTargetRef.current;
    if (!target || loading) {
      return;
    }
    const node = nodeRef.current;
    if (!node) {
      return;
    }
    const index = timelineEventRowIndex(rows, target.eventId);
    if (index < 0) {
      if (events.some((event) => event.sequence === target.sequence)) {
        pendingTargetRef.current = null;
      }
      return;
    }
    const top = Math.max(0, timelineOffsetAt(keys, index, measuredLiveRef.current) - 8);
    programmaticScrollTopRef.current = top;
    node.scrollTop = top;
    pendingTargetRef.current = null;
    syncViewport();
    onVisibleSequenceChange?.(target.sequence);
  }, [events, keys, loading, onVisibleSequenceChange, rows, syncViewport]);

  useLayoutEffect(() => {
    const targetKey = highlightEventId ? `${highlightToken}:${highlightEventId}` : null;
    if (!highlightEventId || !targetKey || loading) {
      return;
    }
    if (targetKey === scrolledTargetKeyRef.current) {
      return;
    }
    if (highlightToken === 0 && consumedCatalogHighlightRef.current === highlightEventId) {
      return;
    }
    if (
      highlightSequence != null &&
      !events.some((event) => event.event_id === highlightEventId)
    ) {
      return;
    }
    const node = nodeRef.current;
    if (!node) {
      return;
    }
    const index = timelineHighlightIndex(rows, highlightEventId);
    if (index < 0) {
      return;
    }
    const top = Math.max(0, timelineOffsetAt(keys, index, measuredLiveRef.current) - 8);
    programmaticScrollTopRef.current = top;
    node.scrollTop = top;
    scrolledTargetKeyRef.current = targetKey;
    if (highlightToken === 0) {
      consumedCatalogHighlightRef.current = highlightEventId;
    }
    syncViewport();
    const matchedSequence =
      highlightSequence ??
      events.find((event) => event.event_id === highlightEventId)?.sequence ??
      null;
    if (matchedSequence !== null) {
      onVisibleSequenceChange?.(matchedSequence);
    }
  }, [
    events,
    highlightEventId,
    highlightSequence,
    highlightToken,
    keys,
    loading,
    onVisibleSequenceChange,
    rows,
    syncViewport,
  ]);

  useLayoutEffect(() => {
    const node = nodeRef.current;
    if (!node) {
      return;
    }
    const observer = new ResizeObserver(() => syncViewport());
    observer.observe(node);
    syncViewport();
    return () => observer.disconnect();
  }, [syncViewport]);

  useEffect(() => {
    onWindowChange?.({
      hasMoreBefore: eventWindow.hasMoreBefore,
      hasMoreAfter: eventWindow.hasMoreAfter,
    });
  }, [eventWindow.hasMoreAfter, eventWindow.hasMoreBefore, onWindowChange]);

  useImperativeHandle(timelineApiRef ?? fallbackApiRef, () => ({
    async jumpToStart() {
      pendingTargetRef.current = null;
      setPreferEndSuppressed(true);
      const node = nodeRef.current;
      if (!eventWindow.hasMoreBefore) {
        if (node) {
          programmaticScrollTopRef.current = 0;
          node.scrollTop = 0;
          syncViewport();
        }
        onVisibleSequenceChange?.(events[0]?.sequence ?? null);
        return;
      }
      pendingJumpRef.current = "top";
      await jumpToFirst();
    },
    async jumpToEnd() {
      pendingTargetRef.current = null;
      setPreferEndSuppressed(false);
      pendingJumpRef.current = "bottom";
      await jumpToLast();
    },
    async jumpToEvent(eventId: string, sequence: number) {
      pendingJumpRef.current = null;
      setPreferEndSuppressed(true);
      const existingIndex = timelineEventRowIndex(rows, eventId);
      const node = nodeRef.current;
      if (existingIndex >= 0 && node) {
        pendingTargetRef.current = null;
        const top = Math.max(0, timelineOffsetAt(keys, existingIndex, measuredLiveRef.current) - 8);
        programmaticScrollTopRef.current = top;
        node.scrollTop = top;
        syncViewport();
        onVisibleSequenceChange?.(sequence);
        return;
      }
      pendingTargetRef.current = { eventId, sequence };
      const ok = await jumpToSequence(sequence);
      if (!ok && pendingTargetRef.current?.eventId === eventId) {
        pendingTargetRef.current = null;
      }
    },
  }));

  const revealAdjacent = useCallback(
    (direction: "earlier" | "later") => {
      if (edgeRequestRef.current || loadingEarlier || loadingLater) {
        return;
      }
      const node = nodeRef.current;
      const eligible = new Set(
        rows
          .filter((row) => row.type === "event" || row.type === "unadapted" || row.type === "chat")
          .map((row) => row.key),
      );
      visibleAnchorRef.current = node
        ? timelineAnchorAtOffset(
            keys,
            node.scrollTop,
            measuredLiveRef.current,
            TIMELINE_ROW_ESTIMATE,
            eligible,
          )
        : null;
      edgeRequestRef.current = true;
      const task = direction === "earlier" ? loadEarlier() : loadLater();
      if (direction === "earlier") {
        onCaptureScrollAnchor?.();
      }
      void task.finally(() => {
        edgeRequestRef.current = false;
      });
    },
    [keys, loadEarlier, loadLater, loadingEarlier, loadingLater, onCaptureScrollAnchor, rows],
  );

  useEffect(() => {
    if (loading || error || loadingEarlier || loadingLater || pendingJumpRef.current) {
      return;
    }
    const node = nodeRef.current;
    if (!node) {
      return;
    }
    const edge = conversationScrollLoadEdge({
      scrollTop: node.scrollTop,
      clientHeight: node.clientHeight,
      scrollHeight: node.scrollHeight,
      hasMoreBefore: eventWindow.hasMoreBefore,
      hasMoreAfter: eventWindow.hasMoreAfter,
    });
    if (edge) {
      revealAdjacent(edge);
    }
  }, [
    error,
    eventWindow.hasMoreAfter,
    eventWindow.hasMoreBefore,
    loading,
    loadingEarlier,
    loadingLater,
    revealAdjacent,
    viewport,
  ]);

  function handleScroll(event: UIEvent<HTMLDivElement>) {
    syncViewport();
    const node = event.currentTarget;
    const expected = programmaticScrollTopRef.current;
    if (expected !== null && Math.abs(node.scrollTop - expected) <= 2) {
      programmaticScrollTopRef.current = null;
    } else {
      programmaticScrollTopRef.current = null;
      const atEnd =
        !eventWindow.hasMoreAfter &&
        node.scrollHeight > node.clientHeight &&
        node.scrollTop + node.clientHeight >= node.scrollHeight - 24;
      setPreferEndSuppressed(!atEnd);
      const seq = timelineVisibleSequence({
        rows,
        keys,
        scrollTop: node.scrollTop,
        viewportHeight: node.clientHeight,
        measured: measuredLiveRef.current,
        events,
        preferEnd: false,
      });
      if (seq !== null) {
        onVisibleSequenceChange?.(seq);
      }
    }
    onScroll?.(event);
  }

  const viewKind = timelineViewKind({
    loading,
    error,
    eventCount: category === "all" ? eventCount : (totalCount ?? 0),
    eventsLength: events.length,
    agentLinkCount: effectiveAgentLinks.length,
  });
  const emptyCopy = emptyCategoryCopy(category);

  return (
    <div
      className="conversation-timeline"
      aria-label={t("完整事件列表")}
      ref={setTimelineNode}
      onScroll={handleScroll}
    >
      <div className="conversation-timeline-stack">
        {viewKind === "loading" ? (
          <div className="conversation-agent-loading">
            <Spinner size={16} />
          </div>
        ) : viewKind === "error" ? (
          <EmptyState icon="alertTriangle" tone="warn" title={t("无法读取事件页")} hint={error ?? undefined} />
        ) : viewKind === "empty" ? (
          <EmptyState icon="chat" title={emptyCopy.title} hint={t(emptyCopy.hint)} />
        ) : (
          <>
            {range.paddingTop > 0 ? (
              <div
                className="conversation-timeline-spacer"
                style={{ height: range.paddingTop }}
                aria-hidden
              />
            ) : null}
            {rows.slice(range.start, range.end).map((row) => (
              <TimelineVirtualRow key={row.key} rowKey={row.key} onMeasure={measureRow}>
                <TimelineRowView
                  row={row}
                  source={source}
                  sessionId={sessionId}
                  toolsMode={toolsMode}
                  highlightEventId={highlightEventId}
                  highlightQuery={highlightQuery}
                  highlightSnippet={highlightSnippet}
                  agentLinks={agentLinks}
                  expandedRelationshipIds={expandedRelationshipIds}
                  depth={depth}
                  loadingEarlier={loadingEarlier}
                  loadingLater={loadingLater}
                  pageError={Boolean(error)}
                  onToggleChild={onToggleChild}
                  onOpenChild={onOpenChild}
                  onEventContentLoaded={applyEventContent}
                  onRevealAdjacent={revealAdjacent}
                  onRevealContextItem={onRevealContextItem}
                />
              </TimelineVirtualRow>
            ))}
            {range.paddingBottom > 0 ? (
              <div
                className="conversation-timeline-spacer"
                style={{ height: range.paddingBottom }}
                aria-hidden
              />
            ) : null}
          </>
        )}
      </div>
    </div>
  );
}
