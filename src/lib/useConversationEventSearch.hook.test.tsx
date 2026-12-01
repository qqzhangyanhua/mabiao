import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationEventCategory, ConversationEventSearchHit } from "../types";
import { bindInvokeQueue, resolveAct } from "./conversationHookTestSupport";
import { useConversationEventSearch } from "./useConversationEventSearch";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const queue = bindInvokeQueue(invokeMock);

function hit(sequence: number, snippet = `hit ${sequence}`): ConversationEventSearchHit {
  return { event_id: `e${sequence}`, sequence, snippet };
}

function renderSearch(props: {
  source?: string;
  sessionId?: string;
  category?: ConversationEventCategory;
  debounceMs?: number;
}) {
  return renderHook(
    (next: {
      source: string;
      sessionId: string;
      category: ConversationEventCategory;
      debounceMs: number;
    }) => useConversationEventSearch(next),
    {
      initialProps: {
        source: props.source ?? "codex",
        sessionId: props.sessionId ?? "conv-1",
        category: props.category ?? "all",
        debounceMs: props.debounceMs ?? 120,
      },
    },
  );
}

describe("useConversationEventSearch", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    queue.reset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("skips IPC for empty/whitespace queries and searches short 1-2 char queries with category", async () => {
    const { result } = renderSearch({ category: "tool" });

    act(() => {
      result.current.setQuery("   ");
    });
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(queue.calls).toHaveLength(0);
    expect(result.current.hits).toEqual([]);
    expect(result.current.activeIndex).toBe(-1);

    const pending = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    act(() => {
      result.current.setQuery("fn");
    });
    act(() => {
      vi.advanceTimersByTime(120);
    });
    expect(queue.calls).toEqual([
      {
        cmd: "search_conversation_events",
        args: { source: "codex", sessionId: "conv-1", query: "fn", category: "tool" },
      },
    ]);
    expect(result.current.searching).toBe(true);

    await resolveAct(pending, [hit(6, "fn main() {}")]);
    expect(result.current.searching).toBe(false);
    expect(result.current.hits).toEqual([hit(6, "fn main() {}")]);
    expect(result.current.activeIndex).toBe(0);
    expect(result.current.activeHit).toEqual(hit(6, "fn main() {}"));
    expect(result.current.jumpToken).toBe(1);
  });

  it("cycles through hits with goNext/goPrev and bumps jumpToken even for a single hit", async () => {
    const { result } = renderSearch({});
    const pending = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    act(() => {
      result.current.setQuery("现");
    });
    act(() => {
      vi.advanceTimersByTime(120);
    });
    await resolveAct(pending, [hit(2), hit(3), hit(4)]);
    expect(result.current.activeIndex).toBe(0);
    const token0 = result.current.jumpToken;

    act(() => result.current.goNext());
    expect(result.current.activeIndex).toBe(1);
    expect(result.current.activeHit?.sequence).toBe(3);
    expect(result.current.jumpToken).toBe(token0 + 1);

    act(() => result.current.goPrev());
    expect(result.current.activeIndex).toBe(0);
    act(() => result.current.goPrev());
    expect(result.current.activeIndex).toBe(2);
    expect(result.current.activeHit?.sequence).toBe(4);

    // Single hit still bumps jumpToken so timeline re-scrolls
    const single = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    act(() => {
      result.current.setQuery("only");
    });
    act(() => {
      vi.advanceTimersByTime(120);
    });
    await resolveAct(single, [hit(9)]);
    const singleToken = result.current.jumpToken;
    act(() => result.current.goNext());
    expect(result.current.activeIndex).toBe(0);
    expect(result.current.jumpToken).toBe(singleToken + 1);
  });

  it("flushes a pending debounced query immediately when goNext is triggered", async () => {
    const { result } = renderSearch({ debounceMs: 120 });
    const pending = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    act(() => {
      result.current.setQuery("read_file");
    });
    expect(queue.calls).toHaveLength(0);

    act(() => {
      result.current.goNext();
    });
    expect(queue.calls).toHaveLength(1);
    await resolveAct(pending, [hit(5)]);
    expect(result.current.activeHit?.sequence).toBe(5);
  });

  it("clears stale hits immediately and drops out-of-order responses when category or session changes", async () => {
    const { result, rerender } = renderSearch({ sessionId: "conv-1", category: "all" });
    const reqAll = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    act(() => {
      result.current.setQuery("实现");
    });
    act(() => {
      vi.advanceTimersByTime(120);
    });
    await resolveAct(reqAll, [hit(2), hit(3), hit(4)]);
    expect(result.current.hits).toHaveLength(3);

    const reqTool = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    rerender({ source: "codex", sessionId: "conv-1", category: "tool", debounceMs: 120 });
    expect(result.current.hits).toEqual([]);
    expect(result.current.activeHit).toBeNull();

    const reqError = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    rerender({ source: "codex", sessionId: "conv-1", category: "error", debounceMs: 120 });

    await resolveAct(reqTool, [hit(5)]);
    expect(result.current.hits).toEqual([]);

    await resolveAct(reqError, [hit(8)]);
    expect(result.current.hits).toEqual([hit(8)]);
    expect(result.current.activeHit?.sequence).toBe(8);

    // Changing session resets query & hits
    rerender({ source: "codex", sessionId: "conv-2", category: "error", debounceMs: 120 });
    expect(result.current.query).toBe("");
    expect(result.current.hits).toEqual([]);
    expect(result.current.activeHit).toBeNull();
  });
});
