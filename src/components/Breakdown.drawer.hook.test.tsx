import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationPage, Filter, NamedAmount } from "../types";
import { Breakdown } from "./Breakdown";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="breakdown-chart" />,
}));

const BASE_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const PROJECT_ROWS: NamedAmount[] = [
  { name: "/work/alpha", total_tokens: 300, share: 0.6, cost: 2, cache_savings_usd: null, unpriced: false, priced_tokens: 300 },
  { name: "/work/beta", total_tokens: 150, share: 0.3, cost: 1, cache_savings_usd: null, unpriced: false, priced_tokens: 150 },
  { name: "Cursor", total_tokens: 50, share: 0.1, cost: null, cache_savings_usd: null, unpriced: true, priced_tokens: 0 },
];

function sessionPage(sessionId: string, project: string): ConversationPage {
  return {
    rows: [
      {
        source: "codex",
        session_id: sessionId,
        title: `会话 ${sessionId}`,
        project,
        model: "gpt-5.1",
        started_at: "2026-08-01T01:00:00.000Z",
        ended_at: "2026-08-01T02:00:00.000Z",
        source_file: `/tmp/${sessionId}.jsonl`,
        source_files: [`/tmp/${sessionId}.jsonl`],
        capabilities: [],
        support_status: "full",
        file_available: true,
        total_tokens: 120,
        cost: 0.5,
        unpriced: false,
      },
    ],
    total: 1,
  };
}

function projectRow(label: string): HTMLTableRowElement {
  const row = screen
    .getAllByText(label)
    .map((node) => node.closest("tr"))
    .find((node): node is HTMLTableRowElement => node instanceof HTMLTableRowElement);
  if (!row) {
    throw new Error(`missing project row ${label}`);
  }
  return row;
}

describe("项目统计抽屉", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((_cmd, args) => {
      const query = (args as { query?: { projects?: string[] } } | undefined)?.query;
      const project = query?.projects?.[0] ?? "/work/alpha";
      const id = project.includes("beta") ? "sess-beta" : "sess-alpha";
      return Promise.resolve(sessionPage(id, project));
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("starts closed without querying sessions or rendering a below-table anchor", () => {
    const { container } = render(
      <Breakdown
        title="按项目"
        icon="project"
        rows={PROJECT_ROWS}
        projectNames
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(container.querySelector(".session-below-anchor")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();
    expect(screen.getByText(/在右侧抽屉查看该项目的全部会话/)).toBeTruthy();
  });

  it("opens a right-side drawer on row click, supports prev/next switching and conversation open, and returns focus on close", async () => {
    const onOpenConversation = vi.fn();
    render(
      <Breakdown
        title="按项目"
        icon="project"
        rows={PROJECT_ROWS}
        projectNames
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
        onOpenConversation={onOpenConversation}
      />,
    );

    const alphaRow = projectRow("alpha");
    fireEvent.click(alphaRow);

    const drawer = screen.getByRole("dialog", { name: "alpha 的会话" });
    expect(drawer.getAttribute("aria-modal")).toBe("true");
    expect(alphaRow.getAttribute("aria-expanded")).toBe("true");
    expect(await screen.findByText("sess-alpha")).toBeTruthy();

    fireEvent.click(screen.getByRole("row", { name: "打开对话记录：会话 sess-alpha" }));
    expect(onOpenConversation).toHaveBeenCalledWith({ id: "sess-alpha", source: "codex" });

    // 切到下一项目（beta）并加载对应会话
    const prevBtn = screen.getByRole<HTMLButtonElement>("button", { name: "上一项目" });
    const nextBtn = screen.getByRole<HTMLButtonElement>("button", { name: "下一项目" });
    expect(prevBtn.disabled).toBe(true);
    expect(nextBtn.disabled).toBe(false);

    fireEvent.click(nextBtn);
    expect(screen.getByRole("dialog", { name: "beta 的会话" })).toBeTruthy();
    expect(await screen.findByText("sess-beta")).toBeTruthy();
    expect(projectRow("beta").getAttribute("aria-selected")).toBe("true");

    // 再切到 Cursor 行：不发请求，在抽屉内展示无本机会话提示
    const callsBeforeCursor = invokeMock.mock.calls.length;
    fireEvent.click(nextBtn);
    expect(screen.getByRole("dialog", { name: "Cursor 的会话" })).toBeTruthy();
    expect(screen.getByText("该行没有本机会话")).toBeTruthy();
    expect(invokeMock.mock.calls.length).toBe(callsBeforeCursor);
    expect(nextBtn.disabled).toBe(true);

    // 点遮罩关闭，焦点回到最后查看的 Cursor 行
    fireEvent.click(screen.getByTestId("project-session-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(projectRow("Cursor"));
  });

  it("opens with keyboard Enter and closes with Escape while restoring focus", async () => {
    render(
      <Breakdown
        title="按项目"
        icon="project"
        rows={PROJECT_ROWS}
        projectNames
        filter={BASE_FILTER}
        revision="r1"
        theme="dark"
      />,
    );

    const betaRow = projectRow("beta");
    betaRow.focus();
    fireEvent.keyDown(betaRow, { key: "Enter" });
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "beta 的会话" })).toBeTruthy();
    });

    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    fireEvent(window, esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(betaRow);
  });
});
