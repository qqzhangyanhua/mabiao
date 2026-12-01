import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationEventCategory, ConversationEventPage } from "../types";
import {
  bindInvokeQueue,
  conversationEventPage,
  rejectAct,
  resolveAct,
} from "./conversationHookTestSupport";
import { useConversationEventPages } from "./useConversationEventPages";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const queue = bindInvokeQueue(invokeMock);

function renderPages(props: {
  source?: string;
  sessionId: string;
  revision: string;
  category?: ConversationEventCategory;
  followLatest?: boolean;
  initialSequence?: number | null;
}) {
  return renderHook(
    (next: {
      source: string;
      sessionId: string;
      revision: string;
      category: ConversationEventCategory;
      followLatest: boolean;
      initialSequence: number | null;
    }) => useConversationEventPages(next),
    {
      initialProps: {
        source: props.source ?? "codex",
        sessionId: props.sessionId,
        revision: props.revision,
        category: props.category ?? "all",
        followLatest: props.followLatest ?? false,
        initialSequence: props.initialSequence ?? null,
      },
    },
  );
}

describe("useConversationEventPages", () => {
  beforeEach(() => {
    queue.reset();
  });

  it("drops the previous session page when a later session request is already in flight", async () => {
    const pageA = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({ sessionId: "conv-a", revision: "r1" });
    expect(result.current.loading).toBe(true);

    const pageB = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-b",
      revision: "r1",
      category: "all",
      followLatest: false,
      initialSequence: null,
    });

    await resolveAct(pageA, conversationEventPage([1, 2], { before: true }));
    expect(result.current.eventWindow.events).toEqual([]);
    expect(result.current.loading).toBe(true);

    await resolveAct(pageB, conversationEventPage([8, 9]));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([8, 9]);
    expect(result.current.loading).toBe(false);
    expect(result.current.error).toBeNull();
  });

  it("does not prepend a late earlier page after a follow-latest replace starts", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      followLatest: true,
    });
    await resolveAct(initial, conversationEventPage([4, 5, 6], { before: true }));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([4, 5, 6]);

    const earlier = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let earlierDone: Promise<boolean> = Promise.resolve(false);
    act(() => {
      earlierDone = result.current.loadEarlier();
    });

    const latest = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r2",
      category: "all",
      followLatest: true,
      initialSequence: null,
    });

    await resolveAct(earlier, conversationEventPage([1, 2, 3], { after: true }));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([4, 5, 6]);
    await expect(earlierDone).resolves.toBe(false);

    await resolveAct(latest, conversationEventPage([7, 8, 9]));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([7, 8, 9]);
    expect(result.current.eventWindow.hasMoreBefore).toBe(false);
  });

  it("rejects a second earlier-page request while the first is still loading", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result } = renderPages({ sessionId: "conv-a", revision: "r1" });
    await resolveAct(initial, conversationEventPage([7, 8], { before: true }));

    const firstEarlier = queue.enqueue<ConversationEventPage>("get_conversation_events");
    act(() => {
      void result.current.loadEarlier();
    });
    expect(result.current.loadingEarlier).toBe(true);

    let secondEarlier = true;
    await act(async () => {
      secondEarlier = await result.current.loadEarlier();
    });
    expect(secondEarlier).toBe(false);

    await resolveAct(firstEarlier, conversationEventPage([4, 5, 6], { before: true, after: true }));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([
      4, 5, 6, 7, 8,
    ]);

    const nextEarlier = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let nextDone: Promise<boolean> = Promise.resolve(false);
    act(() => {
      nextDone = result.current.loadEarlier();
    });
    await resolveAct(nextEarlier, conversationEventPage([1, 2, 3], { after: true }));
    await expect(nextDone).resolves.toBe(true);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8,
    ]);
  });

  it("rejects a later-page request while an earlier page is still loading", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result } = renderPages({ sessionId: "conv-a", revision: "r1" });
    await resolveAct(initial, conversationEventPage([4, 5], { before: true, after: true }));

    const earlier = queue.enqueue<ConversationEventPage>("get_conversation_events");
    act(() => {
      void result.current.loadEarlier();
    });
    expect(result.current.loadingEarlier).toBe(true);

    let laterResult = true;
    await act(async () => {
      laterResult = await result.current.loadLater();
    });
    expect(laterResult).toBe(false);

    await resolveAct(earlier, conversationEventPage([1, 2, 3], { after: true }));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([
      1, 2, 3, 4, 5,
    ]);
    expect(queue.calls.filter((call) => call.cmd === "get_conversation_events")).toHaveLength(2);
  });

  it("keeps the current window when revision changes while not following latest", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      followLatest: false,
    });
    await resolveAct(initial, conversationEventPage([4, 5, 6], { before: true }));

    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r2",
      category: "all",
      followLatest: false,
      initialSequence: null,
    });

    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([4, 5, 6]);
    expect(queue.calls).toHaveLength(1);

    const latest = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r2",
      category: "all",
      followLatest: true,
      initialSequence: null,
    });
    await resolveAct(latest, conversationEventPage([7, 8]));
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([7, 8]);
  });

  it("does not surface a stale page error after the session has already changed", async () => {
    const pageA = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({ sessionId: "conv-a", revision: "r1" });
    const pageB = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-b",
      revision: "r1",
      category: "all",
      followLatest: false,
      initialSequence: null,
    });

    await rejectAct(pageA, new Error("gone"));
    expect(result.current.error).toBeNull();
    expect(result.current.loading).toBe(true);

    await resolveAct(pageB, conversationEventPage([10]));
    expect(result.current.error).toBeNull();
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([10]);
  });

  it("forwards category, exposes totalCount, and drops stale responses across category switches", async () => {
    const allPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      category: "all",
    });
    expect(queue.calls[0]?.args?.category).toBe("all");
    await resolveAct(allPage, conversationEventPage([1, 2, 3], { totalCount: 10 }));
    expect(result.current.totalCount).toBe(10);

    const toolPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r1",
      category: "tool",
      followLatest: false,
      initialSequence: null,
    });
    expect(result.current.loading).toBe(true);
    expect(result.current.totalCount).toBeNull();
    expect(queue.calls[1]?.args?.category).toBe("tool");

    const errorPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r1",
      category: "error",
      followLatest: false,
      initialSequence: null,
    });

    await resolveAct(toolPage, conversationEventPage([5, 6], { totalCount: 2 }));
    expect(result.current.loading).toBe(true);
    expect(result.current.eventWindow.events).toEqual([]);
    expect(result.current.totalCount).toBeNull();

    await resolveAct(errorPage, conversationEventPage([8], { totalCount: 1 }));
    expect(result.current.loading).toBe(false);
    expect(result.current.totalCount).toBe(1);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([8]);
  });

  it("jumpToSequence skips IPC when sequence is loaded and loads around anchor when off-page", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      category: "tool",
    });
    await resolveAct(
      initial,
      conversationEventPage([10, 11, 12], { before: true, after: true, totalCount: 30 }),
    );
    expect(queue.calls).toHaveLength(1);

    let inPage = false;
    await act(async () => {
      inPage = await result.current.jumpToSequence(11);
    });
    expect(inPage).toBe(true);
    expect(queue.calls).toHaveLength(1);

    const firstJump = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let firstDone: Promise<boolean> = Promise.resolve(false);
    act(() => {
      firstDone = result.current.jumpToSequence(2);
    });
    expect(queue.calls[1]?.args).toMatchObject({
      anchor: { type: "around", sequence: 2 },
      category: "tool",
    });

    const secondJump = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let secondDone: Promise<boolean> = Promise.resolve(false);
    act(() => {
      secondDone = result.current.jumpToSequence(25);
    });

    await resolveAct(firstJump, conversationEventPage([2, 3], { after: true, totalCount: 30 }));
    await expect(firstDone).resolves.toBe(false);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([10, 11, 12]);

    await resolveAct(secondJump, conversationEventPage([25, 26], { before: true, totalCount: 30 }));
    await expect(secondDone).resolves.toBe(true);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([25, 26]);
    expect(result.current.totalCount).toBe(30);
  });

  it("cancels an in-flight page load when jumpToSequence targets an already-loaded sequence", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      initialSequence: 11,
    });
    await resolveAct(
      initial,
      conversationEventPage([10, 11, 12], { before: true, after: true, totalCount: 30 }),
    );

    const pendingOffPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let offPageDone: Promise<boolean> = Promise.resolve(true);
    act(() => {
      offPageDone = result.current.jumpToSequence(25);
    });

    // Jump back to sequence 11 which is still in the currently loaded window
    let inPage = false;
    await act(async () => {
      inPage = await result.current.jumpToSequence(11);
    });
    expect(inPage).toBe(true);

    // Late resolution of the superseded off-page request must NOT overwrite eventWindow
    await resolveAct(
      pendingOffPage,
      conversationEventPage([24, 25, 26], { before: true, totalCount: 30 }),
    );
    await expect(offPageDone).resolves.toBe(false);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([10, 11, 12]);
  });

  it("keeps the loaded window stable when initialSequence changes without changing query identity", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const { result, rerender } = renderPages({
      sessionId: "conv-a",
      revision: "r1",
      initialSequence: 6,
    });
    expect(queue.calls[0]?.args?.anchor).toEqual({ type: "around", sequence: 6 });
    await resolveAct(
      initial,
      conversationEventPage([5, 6, 7], { before: true, after: true, totalCount: 30 }),
    );

    rerender({
      source: "codex",
      sessionId: "conv-a",
      revision: "r1",
      category: "all",
      followLatest: false,
      initialSequence: null,
    });

    expect(queue.calls).toHaveLength(1);
    expect(result.current.eventWindow.events.map((event) => event.sequence)).toEqual([5, 6, 7]);
  });
});
