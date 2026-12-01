import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { consumeEscape } from "../lib/escapeShortcut";
import {
  bindInvokeQueue,
  conversationDetail,
  conversationEvent,
  conversationEventPage,
  conversationSession,
  resolveAct,
  stubTimelineFollow,
} from "../lib/conversationHookTestSupport";
import type {
  ConversationEvent,
  ConversationEventPage,
  ConversationEventSearchHit,
} from "../types";
import { ConversationDetailView } from "./ConversationDetailView";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const queue = bindInvokeQueue(invokeMock);

class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

function makeEvent(
  sequence: number,
  overrides: Partial<ConversationEvent> = {},
): ConversationEvent {
  return {
    ...conversationEvent(sequence),
    ...overrides,
  };
}

function renderDetailView(
  overrides: Partial<Parameters<typeof ConversationDetailView>[0]> = {},
) {
  const session = conversationSession("conv-1");
  const detail = conversationDetail(session, { event_count: 10, revision: "r1" });
  const follow = stubTimelineFollow();
  return render(
    <ConversationDetailView
      session={session}
      detail={detail}
      detailTab="events"
      detailLoading={false}
      detailError={null}
      detailFileAvailable
      pollError={null}
      breadcrumb={null}
      parentAvailable={false}
      expandedRelationshipIds={[]}
      matchFocus={null}
      usageIdentity="u1"
      exportFormat={null}
      exportStatus={null}
      exportError={false}
      follow={follow}
      onBack={vi.fn()}
      onExport={vi.fn()}
      onSummarize={vi.fn()}
      onViewSummary={vi.fn()}
      onTabChange={vi.fn()}
      onRetry={vi.fn()}
      onToggleChild={vi.fn()}
      onOpenChild={vi.fn()}
      {...overrides}
    />,
  );
}

describe("ConversationDetailView in-session search and category filter", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    queue.reset();
    vi.stubGlobal("ResizeObserver", StubResizeObserver);
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("focuses search input on Cmd+F/Ctrl+F only in events tab and consumes Escape without closing detail", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    let outerEscapes = 0;
    const onDocumentKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (consumeEscape(event)) {
        outerEscapes += 1;
      }
    };
    document.addEventListener("keydown", onDocumentKeyDown);

    try {
      const { rerender } = renderDetailView();
      await resolveAct(initial, conversationEventPage([1, 2], { totalCount: 10 }));

      const input = screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索本场事件" });
      expect(document.activeElement).not.toBe(input);

      fireEvent.keyDown(document, { key: "f", metaKey: true });
      expect(document.activeElement).toBe(input);

      // Typing 'r' must not be blocked
      const rEvent = new KeyboardEvent("keydown", { key: "r", bubbles: true, cancelable: true });
      input.dispatchEvent(rEvent);
      expect(rEvent.defaultPrevented).toBe(false);

      // Type a query then press Escape: clears query without closing detail view
      fireEvent.change(input, { target: { value: "read_file" } });
      expect(input.value).toBe("read_file");

      fireEvent.keyDown(input, { key: "Escape" });
      expect(input.value).toBe("");
      expect(outerEscapes).toBe(0);

      // Second Escape while empty blurs input without closing detail view
      fireEvent.keyDown(input, { key: "Escape" });
      expect(document.activeElement).not.toBe(input);
      expect(outerEscapes).toBe(0);

      // Third Escape now bubbles to outer document listener
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(outerEscapes).toBe(1);

      // When switched away from events tab, Ctrl+F does not focus search input
      const session = conversationSession("conv-1");
      const detail = conversationDetail(session, { event_count: 10, revision: "r1" });
      rerender(
        <ConversationDetailView
          session={session}
          detail={detail}
          detailTab="usage"
          detailLoading={false}
          detailError={null}
          detailFileAvailable
          pollError={null}
          breadcrumb={null}
          parentAvailable={false}
          expandedRelationshipIds={[]}
          matchFocus={null}
          usageIdentity="u1"
          exportFormat={null}
          exportStatus={null}
          exportError={false}
          follow={stubTimelineFollow()}
          onBack={vi.fn()}
          onExport={vi.fn()}
          onSummarize={vi.fn()}
          onViewSummary={vi.fn()}
          onTabChange={vi.fn()}
          onRetry={vi.fn()}
          onToggleChild={vi.fn()}
          onOpenChild={vi.fn()}
        />,
      );
      expect(screen.queryByRole("searchbox", { name: "搜索本场事件" })).toBeNull();
    } finally {
      document.removeEventListener("keydown", onDocumentKeyDown);
    }
  });

  it("jumps across pages, updates M / N position, highlights match, and auto-opens ToolRun", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const captureTimelineAnchor = vi.fn();
    renderDetailView({
      follow: stubTimelineFollow({ captureTimelineAnchor }),
    });
    await resolveAct(initial, {
      events: [makeEvent(20, { text: "call fn later" })],
      has_more_before: true,
      has_more_after: false,
      total_count: 25,
    });

    const searchReq = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    const input = screen.getByRole("searchbox", { name: "搜索本场事件" });
    fireEvent.change(input, { target: { value: "fn" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });

    expect(queue.calls.at(-1)).toEqual({
      cmd: "search_conversation_events",
      args: { source: "codex", sessionId: "conv-1", query: "fn", category: "all" },
    });

    const aroundHit0 = queue.enqueue<ConversationEventPage>("get_conversation_events");
    await resolveAct(searchReq, [
      { event_id: "e6", sequence: 6, snippet: "fn main() {}" },
      { event_id: "e20", sequence: 20, snippet: "call fn later" },
    ]);

    expect(screen.getByText("1 / 2")).toBeTruthy();
    expect(captureTimelineAnchor).toHaveBeenCalled();
    expect(queue.calls.at(-1)?.args).toMatchObject({
      anchor: { type: "around", sequence: 6 },
      category: "all",
    });

    await resolveAct(aroundHit0, {
      events: [
        makeEvent(5, { kind: "tool_call", actor: "assistant", name: "read_file", text: "{\"path\":\"src/main.rs\"}" }),
        makeEvent(6, { kind: "tool_result", actor: "tool", name: "read_file", text: "fn main() {}" }),
      ],
      has_more_before: true,
      has_more_after: true,
      total_count: 25,
    });

    // ToolRun details containing hit e6 must auto-open and highlight the match
    const detailsEl = document.querySelector<HTMLDetailsElement>("details.conversation-chat-op");
    expect(detailsEl).not.toBeNull();
    expect(detailsEl?.open).toBe(true);
    const mark = document.querySelector(".conversation-event-match-snippet mark");
    expect(mark?.textContent).toBe("fn");

    // Enter advances to hit 2 / 2 and fetches around sequence 20
    const aroundHit1 = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2 / 2")).toBeTruthy();
    expect(queue.calls.at(-1)?.args).toMatchObject({
      anchor: { type: "around", sequence: 20 },
      category: "all",
    });
    await resolveAct(aroundHit1, {
      events: [makeEvent(20, { text: "call fn later" })],
      has_more_before: true,
      has_more_after: false,
      total_count: 25,
    });

    // Shift+Enter goes back to 1 / 2
    const backHit0 = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(screen.getByText("1 / 2")).toBeTruthy();
    await resolveAct(backHit0, {
      events: [makeEvent(6, { kind: "tool_result", actor: "tool", name: "read_file", text: "fn main() {}" })],
      has_more_before: true,
      has_more_after: true,
      total_count: 25,
    });

    // Toolbar "下一处" and "上一处" buttons also jump across pages
    const nextBtnPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.click(screen.getByRole("button", { name: "下一处" }));
    expect(screen.getByText("2 / 2")).toBeTruthy();
    await resolveAct(nextBtnPage, {
      events: [makeEvent(20, { text: "call fn later" })],
      has_more_before: true,
      has_more_after: false,
      total_count: 25,
    });
    const prevBtnPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.click(screen.getByRole("button", { name: "上一处" }));
    expect(screen.getByText("1 / 2")).toBeTruthy();
    await resolveAct(prevBtnPage, {
      events: [makeEvent(6, { kind: "tool_result", actor: "tool", name: "read_file", text: "fn main() {}" })],
      has_more_before: true,
      has_more_after: true,
      total_count: 25,
    });
  });

  it("refetches category pages, shows filtered count, renders empty state, and pauses follow-bottom", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const captureTimelineAnchor = vi.fn();
    const pinTimelineLayout = vi.fn();
    const session = conversationSession("conv-1");
    const follow = stubTimelineFollow({
      atBottom: true,
      captureTimelineAnchor,
      pinTimelineLayout,
    });

    const { rerender } = renderDetailView({
      session,
      detail: conversationDetail(session, { event_count: 10, revision: "r1" }),
      follow,
    });
    await resolveAct(initial, conversationEventPage([1, 2], { totalCount: 10 }));
    expect(screen.getByText("10 条事件")).toBeTruthy();
    expect(pinTimelineLayout).toHaveBeenCalledTimes(1);

    // Switch to "工具" category
    const toolPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.click(screen.getByRole("radio", { name: "工具" }));
    expect(captureTimelineAnchor).toHaveBeenCalledTimes(1);
    expect(queue.calls.at(-1)?.args?.category).toBe("tool");

    await resolveAct(toolPage, conversationEventPage([5, 6], { totalCount: 2 }));
    expect(screen.getByText("2 / 10 条事件")).toBeTruthy();

    // Live poll updates revision while atBottom is true -> must NOT refetch or pin when category !== "all"
    const callsBeforePoll = queue.calls.length;
    rerender(
      <ConversationDetailView
        session={session}
        detail={conversationDetail(session, { event_count: 12, revision: "r2" })}
        detailTab="events"
        detailLoading={false}
        detailError={null}
        detailFileAvailable
        pollError={null}
        breadcrumb={null}
        parentAvailable={false}
        expandedRelationshipIds={[]}
        matchFocus={null}
        usageIdentity="u1"
        exportFormat={null}
        exportStatus={null}
        exportError={false}
        follow={follow}
        onBack={vi.fn()}
        onExport={vi.fn()}
        onSummarize={vi.fn()}
        onViewSummary={vi.fn()}
        onTabChange={vi.fn()}
        onRetry={vi.fn()}
        onToggleChild={vi.fn()}
        onOpenChild={vi.fn()}
      />,
    );
    expect(queue.calls.length).toBe(callsBeforePoll);
    expect(pinTimelineLayout).toHaveBeenCalledTimes(1);

    // Switch to "错误" category with 0 matches -> shows empty category state and 0 / 12 count
    const errorPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    fireEvent.click(screen.getByRole("radio", { name: "错误" }));
    await resolveAct(errorPage, conversationEventPage([], { totalCount: 0 }));
    expect(screen.getByText("0 / 12 条事件")).toBeTruthy();
    expect(screen.getByText("当前类别暂无事件")).toBeTruthy();
  });
});
