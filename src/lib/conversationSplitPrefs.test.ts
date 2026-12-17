import { describe, expect, it } from "vitest";
import type { ConversationEvent } from "../types";
import { conversationEvent } from "./conversationHookTestSupport";
import {
  buildTurnOutlineItems,
  clampSplitWidth,
  DEFAULT_SPLIT_WIDTH,
  MAX_SPLIT_WIDTH,
  MIN_SPLIT_WIDTH,
} from "./conversationSplitPrefs";

function makeEvent(
  sequence: number,
  overrides: Partial<ConversationEvent> = {},
): ConversationEvent {
  return { ...conversationEvent(sequence), ...overrides };
}

describe("conversationSplitPrefs", () => {
  it("clamps split width within static and container-aware bounds", () => {
    expect(clampSplitWidth(100)).toBe(MIN_SPLIT_WIDTH);
    expect(clampSplitWidth(900)).toBe(MAX_SPLIT_WIDTH);
    expect(clampSplitWidth(Number.NaN)).toBe(DEFAULT_SPLIT_WIDTH);
    // On an 800px container, reserve at least MIN_DETAIL_WIDTH (420px) and <= 46%
    expect(clampSplitWidth(450, 800)).toBe(368);
    // On a very narrow 600px container, clamp down to MIN_SPLIT_WIDTH
    expect(clampSplitWidth(350, 600)).toBe(MIN_SPLIT_WIDTH);
  });

  it("builds turn outline items with loaded previews and unloaded placeholders", () => {
    const longPrompt = `Please inspect   ${"a".repeat(90)}   end`;
    const items = buildTurnOutlineItems(
      [
        { event_id: "e1", sequence: 1 },
        { event_id: "e20", sequence: 20 },
        { event_id: "e50", sequence: 50 },
      ],
      [
        makeEvent(1, {
          actor: "user",
          text: longPrompt,
          occurred_at: "2026-12-06T10:00:00Z",
        }),
        makeEvent(20, {
          actor: "user",
          text: "   ",
          occurred_at: "2026-12-06T10:05:00Z",
        }),
      ],
    );

    expect(items).toHaveLength(3);
    expect(items[0]).toMatchObject({
      index: 0,
      eventId: "e1",
      sequence: 1,
      loaded: true,
      occurredAt: "2026-12-06T10:00:00Z",
    });
    expect(items[0]?.preview?.endsWith("…")).toBe(true);
    expect(items[0]?.preview?.length).toBe(73);
    expect(items[1]).toMatchObject({
      index: 1,
      eventId: "e20",
      sequence: 20,
      loaded: true,
      preview: null,
    });
    expect(items[2]).toMatchObject({
      index: 2,
      eventId: "e50",
      sequence: 50,
      loaded: false,
      preview: null,
      occurredAt: null,
    });
  });
});
