import type { ConversationEvent, ConversationTurnAnchor } from "../types";

export const DEFAULT_SPLIT_WIDTH = 304;
export const MIN_SPLIT_WIDTH = 236;
export const MAX_SPLIT_WIDTH = 500;
export const MIN_DETAIL_WIDTH = 420;
export const SPLIT_RESIZE_STEP = 24;

const SPLIT_WIDTH_KEY = "mabiao:conversation-split-width";
const MASTER_COLLAPSED_KEY = "mabiao:conversation-master-collapsed";
const TOOLS_MODE_KEY = "mabiao:conversation-tools-mode";

export type ConversationToolsMode = "compact" | "expanded" | "hidden";

export function clampSplitWidth(width: number, containerWidth?: number): number {
  const safeWidth = Number.isFinite(width) ? Math.round(width) : DEFAULT_SPLIT_WIDTH;
  const maxByContainer =
    containerWidth && Number.isFinite(containerWidth) && containerWidth > 0
      ? Math.max(MIN_SPLIT_WIDTH, Math.floor(Math.min(containerWidth * 0.46, containerWidth - MIN_DETAIL_WIDTH)))
      : MAX_SPLIT_WIDTH;
  const upper = Math.min(MAX_SPLIT_WIDTH, maxByContainer);
  return Math.max(MIN_SPLIT_WIDTH, Math.min(upper, safeWidth));
}

export function loadSplitWidth(): number {
  try {
    const raw = window.localStorage.getItem(SPLIT_WIDTH_KEY);
    if (raw) {
      const parsed = Number(raw);
      if (Number.isFinite(parsed) && parsed > 0) {
        return clampSplitWidth(parsed);
      }
    }
  } catch {
    // ignore storage errors
  }
  return DEFAULT_SPLIT_WIDTH;
}

export function saveSplitWidth(width: number): void {
  try {
    window.localStorage.setItem(SPLIT_WIDTH_KEY, String(clampSplitWidth(width)));
  } catch {
    // ignore storage errors
  }
}

export function loadMasterCollapsed(): boolean {
  try {
    return window.localStorage.getItem(MASTER_COLLAPSED_KEY) === "1";
  } catch {
    return false;
  }
}

export function saveMasterCollapsed(collapsed: boolean): void {
  try {
    window.localStorage.setItem(MASTER_COLLAPSED_KEY, collapsed ? "1" : "0");
  } catch {
    // ignore storage errors
  }
}

export function loadToolsMode(): ConversationToolsMode {
  try {
    const raw = window.localStorage.getItem(TOOLS_MODE_KEY);
    if (raw === "compact" || raw === "expanded" || raw === "hidden") {
      return raw;
    }
  } catch {
    // ignore storage errors
  }
  return "compact";
}

export function saveToolsMode(mode: ConversationToolsMode): void {
  try {
    window.localStorage.setItem(TOOLS_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export type TurnOutlineItem = {
  index: number;
  eventId: string;
  sequence: number;
  preview: string | null;
  occurredAt: string | null;
  loaded: boolean;
};

function summarizeTurnText(text: string | null): string | null {
  if (!text) {
    return null;
  }
  const compact = text.replace(/\s+/g, " ").trim();
  if (!compact) {
    return null;
  }
  return compact.length > 72 ? `${compact.slice(0, 72)}…` : compact;
}

export function buildTurnOutlineItems(
  anchors: readonly ConversationTurnAnchor[],
  loadedEvents: readonly ConversationEvent[],
): TurnOutlineItem[] {
  const byId = new Map<string, ConversationEvent>();
  for (const event of loadedEvents) {
    byId.set(event.event_id, event);
  }
  return anchors.map((anchor, index) => {
    const matched = byId.get(anchor.event_id);
    return {
      index,
      eventId: anchor.event_id,
      sequence: anchor.sequence,
      preview: matched ? summarizeTurnText(matched.text) : null,
      occurredAt: matched?.occurred_at ?? null,
      loaded: matched !== undefined,
    };
  });
}
