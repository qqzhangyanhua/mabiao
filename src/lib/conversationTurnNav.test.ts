import { describe, expect, it } from "vitest";
import { conversationEvent } from "./conversationHookTestSupport";
import {
  activeTurnIndexForSequence,
  formatTurnPosition,
  resolveTurnAnchors,
  stepTurnIndex,
  supportsTurnNavigation,
} from "./conversationTurnNav";

describe("conversationTurnNav", () => {
  it("uses authoritative backend turn_anchors when provided, including empty arrays", () => {
    const loaded = [conversationEvent(1), conversationEvent(5)];
    expect(resolveTurnAnchors([{ event_id: "e10", sequence: 10 }], loaded)).toEqual([
      { event_id: "e10", sequence: 10 },
    ]);
    expect(resolveTurnAnchors([], loaded)).toEqual([]);
  });

  it("derives human turn anchors from loaded events when backend field is absent, excluding programmatic prompts and tool shadows", () => {
    const events = [
      { ...conversationEvent(0), kind: "system_status" as const, actor: null },
      { ...conversationEvent(1), actor: "user" as const, text: "First question", source_sequence: 1 },
      {
        ...conversationEvent(2),
        actor: "user" as const,
        text: "<system-reminder>note</system-reminder>",
        prompt_origin: "system_reminder" as const,
        source_sequence: 2,
      },
      { ...conversationEvent(3), actor: "assistant" as const, text: "Answer 1", source_sequence: 3 },
      {
        ...conversationEvent(4),
        actor: "user" as const,
        text: "tool output echo",
        source_sequence: 4,
      },
      {
        ...conversationEvent(5),
        kind: "tool_result" as const,
        actor: "tool" as const,
        text: "tool output echo",
        source_sequence: 4,
      },
      { ...conversationEvent(6), actor: "user" as const, text: "Second question", source_sequence: 5 },
    ];
    expect(resolveTurnAnchors(undefined, events)).toEqual([
      { event_id: "e1", sequence: 1 },
      { event_id: "e6", sequence: 6 },
    ]);
  });

  it("computes the active human turn index across assistant replies and boundary sequences", () => {
    const anchors = [
      { event_id: "e10", sequence: 10 },
      { event_id: "e220", sequence: 220 },
      { event_id: "e480", sequence: 480 },
    ];
    expect(activeTurnIndexForSequence([], 10)).toBe(-1);
    expect(activeTurnIndexForSequence(anchors, 0)).toBe(0);
    expect(activeTurnIndexForSequence(anchors, 10)).toBe(0);
    expect(activeTurnIndexForSequence(anchors, 219)).toBe(0);
    expect(activeTurnIndexForSequence(anchors, 220)).toBe(1);
    expect(activeTurnIndexForSequence(anchors, 350)).toBe(1);
    expect(activeTurnIndexForSequence(anchors, 480)).toBe(2);
    expect(activeTurnIndexForSequence(anchors, 500)).toBe(2);
  });

  it("steps turns without wrapping and formats i / N positions", () => {
    expect(stepTurnIndex(0, 3, -1)).toBe(0);
    expect(stepTurnIndex(0, 3, 1)).toBe(1);
    expect(stepTurnIndex(2, 3, 1)).toBe(2);
    expect(stepTurnIndex(2, 3, -1)).toBe(1);
    expect(stepTurnIndex(-1, 3, 1)).toBe(0);
    expect(stepTurnIndex(-1, 3, -1)).toBe(2);
    expect(stepTurnIndex(0, 0, 1)).toBe(-1);

    expect(formatTurnPosition(-1, 0)).toBe("0 / 0");
    expect(formatTurnPosition(0, 3)).toBe("1 / 3");
    expect(formatTurnPosition(2, 3)).toBe("3 / 3");
  });

  it("enables turn navigation only for all and user categories", () => {
    expect(supportsTurnNavigation("all")).toBe(true);
    expect(supportsTurnNavigation("user")).toBe(true);
    expect(supportsTurnNavigation("assistant")).toBe(false);
    expect(supportsTurnNavigation("tool")).toBe(false);
    expect(supportsTurnNavigation("error")).toBe(false);
  });
});
