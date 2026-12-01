import { describe, expect, it } from "vitest";
import {
  CONVERSATION_EVENT_CATEGORY_OPTIONS,
  emptyCategoryCopy,
  formatEventCountLabel,
  formatSearchHitPosition,
  isFindInPageShortcut,
  stepSearchHitIndex,
} from "./conversationEventSearch";

describe("conversationEventSearch helpers", () => {
  it("defines the five event categories in spec order", () => {
    expect(CONVERSATION_EVENT_CATEGORY_OPTIONS).toEqual([
      { value: "all", label: "全部" },
      { value: "user", label: "提问" },
      { value: "assistant", label: "回复与思考" },
      { value: "tool", label: "工具" },
      { value: "error", label: "错误" },
    ]);
  });

  it("steps hit index cyclically forward and backward", () => {
    expect(stepSearchHitIndex(-1, 0, 1)).toBe(-1);
    expect(stepSearchHitIndex(-1, 3, 1)).toBe(0);
    expect(stepSearchHitIndex(-1, 3, -1)).toBe(2);
    expect(stepSearchHitIndex(0, 3, 1)).toBe(1);
    expect(stepSearchHitIndex(2, 3, 1)).toBe(0);
    expect(stepSearchHitIndex(0, 3, -1)).toBe(2);
    expect(stepSearchHitIndex(0, 1, 1)).toBe(0);
  });

  it("formats match position as 1-based M / N", () => {
    expect(formatSearchHitPosition(-1, 0)).toBe("0 / 0");
    expect(formatSearchHitPosition(0, 5)).toBe("1 / 5");
    expect(formatSearchHitPosition(4, 5)).toBe("5 / 5");
  });

  it("formats event count for all vs filtered categories", () => {
    expect(formatEventCountLabel(42, "all", null)).toBe("42 条事件");
    expect(formatEventCountLabel(42, "all", 42)).toBe("42 条事件");
    expect(formatEventCountLabel(42, "tool", 8)).toBe("8 / 42 条事件");
    expect(formatEventCountLabel(42, "error", 0)).toBe("0 / 42 条事件");
    expect(formatEventCountLabel(42, "tool", null)).toBe("… / 42 条事件");
  });

  it("detects Cmd+F and Ctrl+F while ignoring Alt+F or plain F", () => {
    expect(isFindInPageShortcut({ key: "f", metaKey: true, ctrlKey: false, altKey: false })).toBe(true);
    expect(isFindInPageShortcut({ key: "F", metaKey: false, ctrlKey: true, altKey: false })).toBe(true);
    expect(isFindInPageShortcut({ key: "f", metaKey: true, ctrlKey: false, altKey: true })).toBe(false);
    expect(isFindInPageShortcut({ key: "f", metaKey: false, ctrlKey: false, altKey: false })).toBe(false);
    expect(isFindInPageShortcut({ key: "k", metaKey: true, ctrlKey: false, altKey: false })).toBe(false);
  });

  it("distinguishes empty copy between all and filtered categories", () => {
    expect(emptyCategoryCopy("all").title).toBe("这条会话暂无事件");
    expect(emptyCategoryCopy("error").title).toBe("当前类别暂无事件");
  });
});
