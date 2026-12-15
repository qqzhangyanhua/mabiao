import type {
  ConversationEvent,
  ConversationEventCategory,
  ConversationTurnAnchor,
} from "../types";

function isHumanMessageEvent(event: ConversationEvent): boolean {
  return (
    event.kind === "message" &&
    event.actor !== "assistant" &&
    event.actor !== "tool" &&
    !event.prompt_origin
  );
}

function isToolOutcomeEvent(event: ConversationEvent): boolean {
  return event.kind === "tool_result" || (event.kind === "error" && event.actor === "tool");
}

function isToolShadowInLine(
  event: ConversationEvent,
  sameLineEvents: readonly ConversationEvent[],
): boolean {
  const toolOutcomes = sameLineEvents.filter(isToolOutcomeEvent);
  if (toolOutcomes.length === 0) {
    return false;
  }
  const msgText = (event.text ?? "").trim();
  if (!msgText) {
    return true;
  }
  const joined = toolOutcomes
    .map((sibling) => sibling.text ?? "")
    .filter((text) => text.length > 0)
    .join("\n")
    .trim();
  if (
    joined &&
    (msgText === joined || (event.content_status === "deferred" && joined.startsWith(msgText)))
  ) {
    return true;
  }
  return toolOutcomes.some(
    (sibling) =>
      sibling.content_status === "deferred" &&
      Boolean(sibling.text?.trim()) &&
      msgText.startsWith((sibling.text ?? "").trim()),
  );
}

/**
 * 优先使用后端返回的整场会话权威人类轮次锚点；仅当老后端未下发该字段（`undefined`）时，
 * 回退到从当前已加载窗口推导。
 */
export function resolveTurnAnchors(
  detailAnchors: readonly ConversationTurnAnchor[] | undefined,
  loadedEvents: readonly ConversationEvent[],
): readonly ConversationTurnAnchor[] {
  if (detailAnchors !== undefined) {
    return detailAnchors;
  }
  const anchors: ConversationTurnAnchor[] = [];
  let index = 0;
  while (index < loadedEvents.length) {
    const first = loadedEvents[index];
    if (!first) {
      break;
    }
    let end = index + 1;
    while (
      end < loadedEvents.length &&
      loadedEvents[end]?.source_file === first.source_file &&
      loadedEvents[end]?.source_sequence === first.source_sequence
    ) {
      end += 1;
    }
    const lineGroup = loadedEvents.slice(index, end);
    for (const event of lineGroup) {
      if (!isHumanMessageEvent(event)) {
        continue;
      }
      if (isToolShadowInLine(event, lineGroup)) {
        continue;
      }
      anchors.push({ event_id: event.event_id, sequence: event.sequence });
    }
    index = end;
  }
  return anchors;
}

/** 二分定位最后一个 `sequence <= visibleSequence` 的人类轮次；早于首轮时夹紧到 0。 */
export function activeTurnIndexForSequence(
  anchors: readonly ConversationTurnAnchor[],
  visibleSequence: number | null,
): number {
  if (anchors.length === 0) {
    return -1;
  }
  if (visibleSequence === null) {
    return anchors.length - 1;
  }
  if (visibleSequence < (anchors[0]?.sequence ?? 0)) {
    return 0;
  }
  let low = 0;
  let high = anchors.length - 1;
  let found = 0;
  while (low <= high) {
    const mid = (low + high) >> 1;
    const seq = anchors[mid]?.sequence ?? 0;
    if (seq <= visibleSequence) {
      found = mid;
      low = mid + 1;
    } else {
      high = mid - 1;
    }
  }
  return found;
}

/** 上一轮 / 下一轮步进（边界夹紧不回绕）。 */
export function stepTurnIndex(currentIndex: number, total: number, delta: 1 | -1): number {
  if (total <= 0) {
    return -1;
  }
  if (currentIndex < 0 || currentIndex >= total) {
    return delta === 1 ? 0 : total - 1;
  }
  return Math.min(total - 1, Math.max(0, currentIndex + delta));
}

export function formatTurnPosition(index: number, total: number): string {
  if (total <= 0 || index < 0) {
    return "0 / 0";
  }
  return `${Math.min(index + 1, total)} / ${total}`;
}

export function supportsTurnNavigation(category: ConversationEventCategory): boolean {
  return category === "all" || category === "user";
}
