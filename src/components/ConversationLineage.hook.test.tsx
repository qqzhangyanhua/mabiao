import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { branchLinks, subagentLinks } from "../lib/conversationAgentLinks";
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
  ConversationAgentLink,
  ConversationEventPage,
  ConversationSessionRow,
} from "../types";
import { ConversationCatalogRow } from "./ConversationCatalogRow";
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

function link(
  sessionId: string,
  overrides: Partial<ConversationAgentLink> = {},
): ConversationAgentLink {
  return {
    relationship_id: `metadata:main:${sessionId}`,
    session_id: sessionId,
    launch_event_id: null,
    status: "linked",
    session: conversationSession(sessionId, { title: `title ${sessionId}` }),
    ...overrides,
  };
}

function renderDetail(
  children: ConversationAgentLink[],
  onOpenChild = vi.fn(),
  folded?: { into: ConversationSessionRow; onOpenSession: (session: ConversationSessionRow) => void },
) {
  const session = conversationSession("main");
  const detail = conversationDetail(session, {
    agent_relations: {
      capability_status: "complete",
      parent: null,
      children,
      folded_into: folded?.into ?? null,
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
      onOpenChild={onOpenChild}
      onOpenSession={folded?.onOpenSession}
    />,
  );
  return onOpenChild;
}

function renderRow(row: ConversationSessionRow) {
  render(
    <table>
      <tbody>
        <ConversationCatalogRow
          row={row}
          maxTotal={1}
          onOpen={vi.fn()}
          onSummarize={vi.fn()}
          onViewSummary={vi.fn()}
        />
      </tbody>
    </table>,
  );
}

describe("conversation lineage", () => {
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

  it("reads links without a kind as subagents", () => {
    const legacy = link("child");
    const branch = link("fork", { kind: "branch", relationship_id: "branch:main:fork" });
    expect(subagentLinks([legacy, branch])).toEqual([legacy]);
    expect(branchLinks([legacy, branch])).toEqual([branch]);
  });

  it("lists branches apart from the subagent timeline and opens them", async () => {
    const page = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const branch = link("fork", { kind: "branch", relationship_id: "branch:main:fork" });
    const onOpenChild = renderDetail([link("agent-a1"), branch]);
    await resolveAct(page, conversationEventPage([0]));

    const section = screen.getByRole("region", { name: "分支会话" });
    expect(within(section).getByText("title fork")).toBeTruthy();
    expect(within(section).queryByText("title agent-a1")).toBeNull();
    fireEvent.click(within(section).getByRole("button", { name: "打开详情" }));
    expect(onOpenChild).toHaveBeenCalledWith(branch);

    // 时间线里只挂 subagent：分支不出现在子代理展开按钮里。
    expect(screen.getAllByRole("button", { name: "展开子代理时间线" })).toHaveLength(1);
    expect(screen.getByText("title agent-a1")).toBeTruthy();
  });

  it("shows no branch section when the session has only subagents", async () => {
    const page = queue.enqueue<ConversationEventPage>("get_conversation_events");
    renderDetail([link("agent-a1")]);
    await resolveAct(page, conversationEventPage([0]));

    expect(screen.queryByRole("region", { name: "分支会话" })).toBeNull();
  });

  it("points a folded copy at the full session it was merged into", async () => {
    const page = queue.enqueue<ConversationEventPage>("get_conversation_events");
    const keeper = conversationSession("resumed", { title: "title resumed" });
    const onOpenSession = vi.fn();
    renderDetail([], vi.fn(), { into: keeper, onOpenSession });
    await resolveAct(page, conversationEventPage([0]));

    const notice = screen.getByRole("region", { name: "已并入完整会话" });
    expect(within(notice).getByText("title resumed")).toBeTruthy();
    fireEvent.click(within(notice).getByRole("button", { name: "打开完整会话" }));
    expect(onOpenSession).toHaveBeenCalledWith(keeper);
  });

  it("shows no merge notice for a listed session", async () => {
    const page = queue.enqueue<ConversationEventPage>("get_conversation_events");
    renderDetail([]);
    await resolveAct(page, conversationEventPage([0]));

    expect(screen.queryByRole("region", { name: "已并入完整会话" })).toBeNull();
  });

  it("marks programmatic prompts and leaves human prompts unmarked", async () => {
    const page = queue.enqueue<ConversationEventPage>("get_conversation_events");
    renderDetail([]);
    await resolveAct(page, {
      ...conversationEventPage([0, 1]),
      events: [
        { ...conversationEvent(0), text: "real question" },
        {
          ...conversationEvent(1),
          text: "<system-reminder>todo changed</system-reminder>",
          prompt_origin: "system_reminder",
        },
      ],
    });

    const badges = screen.getAllByText("系统提醒");
    expect(badges).toHaveLength(1);
    expect(badges[0]?.getAttribute("title")).toBe("非人工输入：系统提醒");
  });

  it("shows branch and subagent counts on catalog rows", () => {
    renderRow(conversationSession("main", { branch_count: 2, subagent_count: 3 }));
    expect(screen.getByText("2 个分支")).toBeTruthy();
    expect(screen.getByText("3 个子代理")).toBeTruthy();
  });

  it("shows no counts for rows from an older backend", () => {
    renderRow(conversationSession("plain"));
    expect(screen.queryByText(/个分支/)).toBeNull();
    expect(screen.queryByText(/个子代理/)).toBeNull();
  });
});
