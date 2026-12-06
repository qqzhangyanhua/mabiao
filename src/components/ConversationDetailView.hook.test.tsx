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
  ConversationPage,
} from "../types";
import { CommandPalette } from "./CommandPalette";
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
    window.localStorage.clear();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("disables raw export with the backend reason and keeps Markdown available", () => {
    const session = conversationSession("multi-file");
    const reason = "该会话包含多个原始文件，无法导出为单一原始文件";
    const onExport = vi.fn();
    renderDetailView({
      session,
      detail: conversationDetail(session, { raw_export_unavailable: reason }),
      detailTab: "attribution",
      onExport,
    });
    expect(screen.getByTitle(reason)).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "原始文件" }).disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "原始文件" }));
    expect(onExport).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Markdown" }));
    expect(onExport).toHaveBeenCalledWith("markdown");
  });

  it("renders backend-resolved Codex resume command and one-click terminal open in detail header", async () => {
    const session = conversationSession("codex-mismatch", {
      source: "codex",
      project: "/work/repo",
    });
    const resolvedCmd = "cd /work/repo && codex -c model_provider=openai resume codex-mismatch";
    const openCall = queue.enqueue("open_session_in_terminal");
    renderDetailView({
      session,
      detail: conversationDetail(session, {
        resume: {
          command: resolvedCmd,
          codex_provider: {
            status: "overridden",
            rollout_provider: "openai",
            current_provider: "relay-1",
          },
        },
      }),
      detailTab: "attribution",
    });
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText(resolvedCmd)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    expect(queue.calls.at(-1)).toEqual({
      cmd: "open_session_in_terminal",
      args: { source: "codex", sessionId: "codex-mismatch", cwd: "/work/repo" },
    });
    await resolveAct(openCall, {
      terminal_id: "iterm2",
      terminal_name: "iTerm2",
      command: resolvedCmd,
      manual_paste_required: false,
    });
    expect(screen.getByText("已在 iTerm2 中打开")).toBeTruthy();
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

  it("scrolls to same-page search hits after a cross-page jump and re-scrolls on repeated Enter", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    renderDetailView();
    await resolveAct(initial, {
      events: [makeEvent(20, { text: "tail event" })],
      has_more_before: true,
      has_more_after: false,
      total_count: 25,
    });

    const timeline = screen.getByLabelText<HTMLDivElement>("完整事件列表");
    const searchReq = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    const input = screen.getByRole("searchbox", { name: "搜索本场事件" });
    fireEvent.change(input, { target: { value: "needle" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });

    const crossPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    await resolveAct(searchReq, [
      { event_id: "e6", sequence: 6, snippet: "needle first" },
      { event_id: "e8", sequence: 8, snippet: "needle second" },
    ]);
    await resolveAct(crossPage, {
      events: [
        makeEvent(5, { text: "context 5" }),
        makeEvent(6, { text: "needle first" }),
        makeEvent(7, { text: "context 7" }),
        makeEvent(8, { text: "needle second" }),
      ],
      has_more_before: true,
      has_more_after: true,
      total_count: 25,
    });

    // rows: [gate:before (0), e5 (96), e6 (192), e7 (288), e8 (384), gate:after]
    expect(timeline.scrollTop).toBe(184);

    // Advance to e8 which is ALREADY on the loaded page -> no extra page IPC, must still scroll!
    const pageCallsBefore = queue.calls.filter((call) => call.cmd === "get_conversation_events").length;
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2 / 2")).toBeTruthy();
    expect(queue.calls.filter((call) => call.cmd === "get_conversation_events")).toHaveLength(
      pageCallsBefore,
    );
    expect(timeline.scrollTop).toBe(376);

    // Single-hit search on the loaded page: scroll away, then pressing Enter re-scrolls to the same hit
    const singleSearch = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    fireEvent.change(input, { target: { value: "needle second" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    await resolveAct(singleSearch, [{ event_id: "e8", sequence: 8, snippet: "needle second" }]);
    expect(timeline.scrollTop).toBe(376);

    timeline.scrollTop = 24;
    fireEvent.scroll(timeline);
    expect(timeline.scrollTop).toBe(24);

    fireEvent.keyDown(input, { key: "Enter" });
    expect(timeline.scrollTop).toBe(376);
  });

  it("does not snap scrollTop back to an initial in-page search hit on unrelated row updates", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const session = conversationSession("conv-1");
    const follow = stubTimelineFollow();
    const { rerender } = renderDetailView({
      session,
      detail: conversationDetail(session, { event_count: 5, revision: "r1" }),
      follow,
    });
    await resolveAct(initial, {
      events: [
        makeEvent(1, { text: "alpha" }),
        makeEvent(2, { text: "target beta" }),
        makeEvent(3, { text: "gamma" }),
        makeEvent(4, { text: "delta" }),
        makeEvent(5, { text: "epsilon" }),
      ],
      has_more_before: false,
      has_more_after: false,
      total_count: 5,
    });

    const timeline = screen.getByLabelText<HTMLDivElement>("完整事件列表");
    const searchReq = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    const input = screen.getByRole("searchbox", { name: "搜索本场事件" });
    fireEvent.change(input, { target: { value: "beta" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    await resolveAct(searchReq, [{ event_id: "e2", sequence: 2, snippet: "target beta" }]);

    // rows: [e1 (0), e2 (96), e3 (192), e4 (288), e5 (384)]
    expect(timeline.scrollTop).toBe(88);

    // User scrolls away manually
    timeline.scrollTop = 320;
    fireEvent.scroll(timeline);
    expect(timeline.scrollTop).toBe(320);

    // Unrelated rows/keys update (e.g., first_uses marker arrives on e5) must NOT yank scrollTop back to e2
    rerender(
      <ConversationDetailView
        session={session}
        detail={conversationDetail(session, {
          event_count: 5,
          revision: "r1",
          context_manifest: {
            items: [],
            has_injected_snapshot: true,
            first_uses: [
              {
                event_id: "e5",
                sequence: 5,
                item_kind: "instruction",
                item_layer: "injected",
                item_id: "AGENTS.md",
                label: "AGENTS.md",
              },
            ],
          },
        })}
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

    expect(timeline.scrollTop).toBe(320);
  });

  it("keeps the catalog match window stable without reloading to latest when searching in-session", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    renderDetailView({
      matchFocus: {
        eventId: "e6",
        sequence: 6,
        snippet: "catalog body match",
        query: "catalog",
      },
    });
    expect(queue.calls[0]?.args).toMatchObject({
      anchor: { type: "around", sequence: 6 },
      category: "all",
    });
    await resolveAct(initial, {
      events: [
        makeEvent(5, { text: "before catalog" }),
        makeEvent(6, { text: "catalog body match" }),
        makeEvent(7, { text: "in-window local hit" }),
      ],
      has_more_before: true,
      has_more_after: true,
      total_count: 50,
    });

    // Typing a non-matching in-session search query must NOT reload from latestPageAnchor()
    const missSearch = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    const input = screen.getByRole("searchbox", { name: "搜索本场事件" });
    fireEvent.change(input, { target: { value: "no-such-term" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    await resolveAct(missSearch, []);

    expect(queue.calls.filter((call) => call.cmd === "get_conversation_events")).toHaveLength(1);
    expect(screen.getByText("catalog body match")).toBeTruthy();

    // Typing a query matching an event already in the loaded window keeps that window with zero extra page IPC
    const hitSearch = queue.enqueue<ConversationEventSearchHit[]>("search_conversation_events");
    fireEvent.change(input, { target: { value: "local hit" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    await resolveAct(hitSearch, [
      { event_id: "e7", sequence: 7, snippet: "in-window local hit" },
    ]);

    expect(queue.calls.filter((call) => call.cmd === "get_conversation_events")).toHaveLength(1);
    expect(screen.getByText("1 / 1")).toBeTruthy();
    expect(screen.getByLabelText<HTMLDivElement>("完整事件列表").scrollTop).toBe(280);
  });

  it("does not steal focus on Cmd+F/Ctrl+F while CommandPalette modal is open", async () => {
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const recentPage = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    const session = conversationSession("conv-1");
    const detail = conversationDetail(session, { event_count: 2, revision: "r1" });
    const follow = stubTimelineFollow();
    const emptyFilter = {
      from: null,
      to: null,
      sources: [],
      models: [],
      projects: [],
      providers: [],
    };
    const emptyOptions = { sources: [], models: [], projects: [], providers: [] };

    const view = render(
      <>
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
        />
        <CommandPalette
          open
          view="conversations"
          filter={emptyFilter}
          options={emptyOptions}
          filterPresets={[]}
          onClose={vi.fn()}
          onNavigate={vi.fn()}
          onOpenSettingsAnchor={vi.fn()}
          onRefresh={vi.fn()}
          onClearFilters={vi.fn()}
          onRestoreOnboarding={vi.fn()}
          onApplyFilterPreset={vi.fn()}
          onApplyDimensionFilter={vi.fn()}
          onOpenConversation={vi.fn()}
        />
      </>,
    );

    await resolveAct(initial, conversationEventPage([1, 2], { totalCount: 2 }));
    await resolveAct(recentPage, { rows: [], total: 0 });

    const paletteInput = screen.getByRole<HTMLInputElement>("combobox", {
      name: "搜索命令、视图、设置项、维度或对话记录",
    });
    const searchInput = screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索本场事件" });
    expect(document.activeElement).toBe(paletteInput);

    const cmdF = new KeyboardEvent("keydown", {
      key: "f",
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    paletteInput.dispatchEvent(cmdF);
    expect(document.activeElement).toBe(paletteInput);
    expect(cmdF.defaultPrevented).toBe(false);

    const ctrlF = new KeyboardEvent("keydown", {
      key: "f",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    paletteInput.dispatchEvent(ctrlF);
    expect(document.activeElement).toBe(paletteInput);
    expect(ctrlF.defaultPrevented).toBe(false);

    // Once the modal closes, Cmd+F focuses the in-session search input normally
    view.rerender(
      <>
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
        />
        <CommandPalette
          open={false}
          view="conversations"
          filter={emptyFilter}
          options={emptyOptions}
          filterPresets={[]}
          onClose={vi.fn()}
          onNavigate={vi.fn()}
          onOpenSettingsAnchor={vi.fn()}
          onRefresh={vi.fn()}
          onClearFilters={vi.fn()}
          onRestoreOnboarding={vi.fn()}
          onApplyFilterPreset={vi.fn()}
          onApplyDimensionFilter={vi.fn()}
          onOpenConversation={vi.fn()}
        />
      </>,
    );

    fireEvent.keyDown(document, { key: "f", metaKey: true });
    expect(document.activeElement).toBe(searchInput);
  });
});
