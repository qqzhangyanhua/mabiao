import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  bindInvokeQueue,
  conversationDetail,
  conversationEvent,
  conversationEventPage,
  conversationSession,
  resolveAct,
  stubTimelineFollow,
} from "../lib/conversationHookTestSupport";
import { DEFAULT_SPLIT_WIDTH, SPLIT_RESIZE_STEP } from "../lib/conversationSplitPrefs";
import type { ConversationEvent, ConversationEventPage, Filter } from "../types";
import { ConversationDetailView } from "./ConversationDetailView";
import { Conversations } from "./Conversations";

function makeEvent(
  sequence: number,
  overrides: Partial<ConversationEvent> = {},
): ConversationEvent {
  return { ...conversationEvent(sequence), ...overrides };
}

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

const queue = bindInvokeQueue(invokeMock);

class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  providers: [],
  projects: [],
};

describe("Conversation Workbench 10x interactions", () => {
  beforeEach(() => {
    window.localStorage.clear();
    window.location.hash = "";
    queue.reset();
    vi.stubGlobal("ResizeObserver", StubResizeObserver);
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
    window.localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("opens context manifest in a SideDrawer from tab trigger and first-use markers without crushing timeline", async () => {
    vi.useFakeTimers();
    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const session = conversationSession("ctx-conv");
    const detail = conversationDetail(session, {
      event_count: 3,
      revision: "r1",
      context_manifest: {
        items: [
          {
            layer: "injected",
            kind: "skill",
            id: "review",
            label: "review",
            char_count: 1_200,
            is_noise: true,
          },
          {
            layer: "observed",
            kind: "tool",
            id: "Read",
            label: "Read",
            meta: { call_count: 2 },
          },
        ],
        has_injected_snapshot: true,
        first_uses: [
          {
            event_id: "e1",
            sequence: 1,
            item_kind: "skill",
            item_layer: "injected",
            item_id: "review",
            label: "review",
          },
        ],
      },
    });

    render(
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

    await resolveAct(
      initial,
      conversationEventPage([1, 2], {
        totalCount: 3,
      }),
    );

    // Context manifest is NOT rendered inline above the timeline; it shows a trigger badge with noise count
    expect(screen.queryByRole("dialog")).toBeNull();
    const trigger = screen.getByRole("button", { name: "打开上下文清单" });
    expect(within(trigger).getByText("噪音 1")).toBeTruthy();

    // Clicking trigger opens spacious SideDrawer
    fireEvent.click(trigger);
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText("上下文清单")).toBeTruthy();
    expect(within(dialog).getByText("review")).toBeTruthy();

    // Escape closes drawer cleanly
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();

    // Clicking inline first-use marker reopens drawer focused on that item
    fireEvent.click(screen.getByRole("button", { name: /本轮引入 review/ }));
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("supports direct turn jump via Turn Outline popover, tools visibility cycling, and one-click copy", async () => {
    vi.useFakeTimers();
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    const initial = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const session = conversationSession("outline-conv");
    const detail = conversationDetail(session, {
      event_count: 100,
      revision: "r1",
      turn_anchors: [
        { event_id: "e1", sequence: 1 },
        { event_id: "e40", sequence: 40 },
        { event_id: "e90", sequence: 90 },
      ],
    });

    render(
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

    await resolveAct(initial, {
      events: [
        makeEvent(90, { actor: "user", text: "Fix layout space" }),
        makeEvent(91, { kind: "tool_call", actor: "assistant", name: "read_file", text: "{}" }),
        makeEvent(92, { kind: "tool_result", actor: "tool", name: "read_file", text: "ok" }),
        makeEvent(93, {
          actor: "assistant",
          text: "Here is the patch:\n\n```ts\nconst ok = true;\n```",
        }),
      ],
      has_more_before: true,
      has_more_after: false,
      total_count: 100,
    });

    // Open Turn Outline popover and jump directly to Turn 1 (sequence 1)
    fireEvent.click(screen.getByRole("button", { name: "打开轮次目录" }));
    const outline = screen.getByRole("listbox", { name: "轮次目录" });
    expect(within(outline).getByText("Fix layout space")).toBeTruthy();

    const jumpPage = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const options = within(outline).getAllByRole("option");
    expect(options).toHaveLength(3);
    fireEvent.click(options[0]);
    expect(screen.queryByRole("listbox", { name: "轮次目录" })).toBeNull();
    expect(queue.calls.at(-1)?.args).toMatchObject({
      anchor: { type: "around", sequence: 1 },
    });
    await resolveAct(jumpPage, {
      events: [
        makeEvent(1, { actor: "user", text: "Initial question" }),
        makeEvent(2, { kind: "tool_call", actor: "assistant", name: "bash", text: "ls" }),
        makeEvent(3, { kind: "tool_result", actor: "tool", name: "bash", text: "README.md" }),
        makeEvent(4, {
          actor: "assistant",
          text: "Answer:\n\n```ts\nconst x = 1;\n```",
        }),
      ],
      has_more_before: false,
      has_more_after: true,
      total_count: 100,
    });

    // Cycle tools mode: compact -> hidden (dialogue only) -> expanded
    const toolsBtn = screen.getByRole("button", { name: /工具步骤显示模式/ });
    expect(toolsBtn.textContent).toContain("步骤折叠");
    expect(document.querySelector<HTMLDetailsElement>("details.conversation-chat-op")?.open).toBe(false);

    fireEvent.click(toolsBtn);
    expect(toolsBtn.textContent).toContain("仅看对话");
    expect(document.querySelector("details.conversation-chat-op")).toBeNull();

    fireEvent.click(toolsBtn);
    expect(toolsBtn.textContent).toContain("步骤展开");
    expect(document.querySelector<HTMLDetailsElement>("details.conversation-chat-op")?.open).toBe(true);

    // One-click copy on code block and turn
    fireEvent.click(screen.getByRole("button", { name: "复制代码" }));
    expect(writeText).toHaveBeenCalledWith("const x = 1;");

    const copyTurnButtons = screen.getAllByRole("button", { name: "复制本轮内容" });
    fireEvent.click(copyTurnButtons[0]);
    expect(writeText).toHaveBeenLastCalledWith("Initial question");
  });

  it("supports split pane resizing, collapsing list ([), and focus mode (Z / Esc) in Conversations", async () => {
    window.localStorage.setItem("mabiao:conversation-layout", "split");
    const rowA = conversationSession("s-a", { title: "First session", total_tokens: 1200 });
    const rowB = conversationSession("s-b", { title: "Second session", total_tokens: 3400 });
    const detailA = conversationDetail(rowA, { event_count: 1, revision: "ra" });
    const detailB = conversationDetail(rowB, { event_count: 1, revision: "rb" });

    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_conversation_sessions_page") {
        return Promise.resolve({ rows: [rowA, rowB], total: 2 });
      }
      if (cmd === "get_conversation_tool_names") {
        return Promise.resolve([]);
      }
      if (cmd === "get_conversation_index_progress") {
        return Promise.resolve({ indexed: 2, total: 2, pending: 0 });
      }
      if (cmd === "list_trashed_sessions") {
        return Promise.resolve({ trash_root: "/tmp/trash", entries: [] });
      }
      if (cmd === "get_conversation_detail") {
        return Promise.resolve(args?.sessionId === "s-b" ? detailB : detailA);
      }
      if (cmd === "get_conversation_events") {
        return Promise.resolve(conversationEventPage([1], { totalCount: 1 }));
      }
      return Promise.resolve(null);
    });

    const { container } = render(<Conversations filter={EMPTY_FILTER} revision={1} />);

    // Wait for split list & auto-selected first session
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "First session" })).toBeTruthy();
    });

    // Resize split pane via separator keyboard controls
    const resizer = screen.getByRole("separator", { name: "调整分栏宽度（双击重置）" });
    expect(resizer.getAttribute("aria-valuenow")).toBe(String(DEFAULT_SPLIT_WIDTH));
    fireEvent.keyDown(resizer, { key: "ArrowRight" });
    expect(resizer.getAttribute("aria-valuenow")).toBe(
      String(DEFAULT_SPLIT_WIDTH + SPLIT_RESIZE_STEP),
    );
    fireEvent.doubleClick(resizer);
    expect(resizer.getAttribute("aria-valuenow")).toBe(String(DEFAULT_SPLIT_WIDTH));

    // Collapse left session list with "[" shortcut -> master hides and session stepper appears
    act(() => {
      fireEvent.keyDown(document, { key: "[" });
    });
    expect(screen.queryByRole("separator", { name: "调整分栏宽度（双击重置）" })).toBeNull();
    expect(screen.getByRole("button", { name: "展开会话列表" })).toBeTruthy();

    // Step to next session via header stepper while list is collapsed
    fireEvent.click(screen.getByRole("button", { name: "下一场会话" }));
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Second session" })).toBeTruthy();
    });

    // Enter Focus mode via "z" shortcut -> sets .is-focus-mode; Escape exits Focus mode while keeping session
    act(() => {
      fireEvent.keyDown(document, { key: "z" });
    });
    expect(container.querySelector(".conversation-records.is-focus-mode")).not.toBeNull();

    act(() => {
      fireEvent.keyDown(document, { key: "Escape" });
    });
    expect(container.querySelector(".conversation-records.is-focus-mode")).toBeNull();
    expect(screen.getByRole("heading", { name: "Second session" })).toBeTruthy();
  });
});
