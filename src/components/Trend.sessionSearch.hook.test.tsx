import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ComponentProps } from "react";
import { clearTrendSessionReturn } from "../lib/trendSessionReturn";
import type { Filter, SeriesPoint, SessionPage, SessionRow } from "../types";
import { Trend } from "./Trend";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="trend-chart" />,
}));

const openFilter: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-01T23:59:59.999Z",
  sources: ["codex"],
  models: ["gpt-5.1"],
  projects: ["mabiao"],
  providers: ["openai"],
};

function augustPoints(count: number): SeriesPoint[] {
  return Array.from({ length: count }, (_, index) =>
    point(`2026-08-${String(index + 1).padStart(2, "0")}`),
  );
}

function point(bucket: string): SeriesPoint {
  return {
    bucket,
    total_tokens: 100,
    input_tokens: 40,
    output_tokens: 60,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 10,
    cost: null,
    cache_savings_usd: null,
  };
}

function row(partial: Partial<SessionRow> & Pick<SessionRow, "session_id" | "source">): SessionRow {
  return {
    project: "/tmp/mabiao",
    model: "gpt-5.1",
    total_tokens: 10,
    started_at: "2026-08-01T01:00:00.000Z",
    ended_at: "2026-08-01T02:00:00.000Z",
    source_file: "/tmp/a.jsonl",
    cost: 1.5,
    unpriced: false,
    ...partial,
  };
}

function page(rows: SessionRow[], total = rows.length, totalTokens = 10): SessionPage {
  return {
    rows,
    total,
    total_tokens: totalTokens,
    last_ended: "2026-08-01T02:00:00.000Z",
  };
}

function lastSessionArgs(): { filter: Filter; page: number; pageSize: number; search?: string } {
  const call = [...invokeMock.mock.calls]
    .reverse()
    .find((entry) => entry[0] === "get_sessions_page");
  const args: unknown = call?.[1];
  if (typeof args !== "object" || args === null) {
    throw new Error("missing get_sessions_page args");
  }
  const record = args as { filter?: Filter; page?: number; pageSize?: number; search?: string };
  if (!record.filter || record.page == null || record.pageSize == null) {
    throw new Error("incomplete get_sessions_page args");
  }
  return {
    filter: record.filter,
    page: record.page,
    pageSize: record.pageSize,
    ...(Object.prototype.hasOwnProperty.call(record, "search") ? { search: record.search } : {}),
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

function renderTrend(overrides: Partial<ComponentProps<typeof Trend>> = {}) {
  const props: ComponentProps<typeof Trend> = {
    grain: "day",
    setGrain: vi.fn(),
    points: [point("2026-08-01"), point("2026-08-02")],
    theme: "dark",
    filter: openFilter,
    revision: "r1",
    onOpenConversation: vi.fn(),
    ...overrides,
  };
  return { ...render(<Trend {...props} />), props };
}

function trendRow(label: string): HTMLTableRowElement {
  const row = screen
    .getAllByText(label)
    .map((node) => node.closest("tr"))
    .find((node): node is HTMLTableRowElement => node instanceof HTMLTableRowElement);
  if (!row) {
    throw new Error(`no trend row ${label}`);
  }
  return row;
}

describe("时段本机会话搜索", () => {
  beforeEach(() => {
    clearTrendSessionReturn();
    invokeMock.mockReset();
    invokeMock.mockImplementation((_cmd, args) => {
      const record = args as { search?: string; page?: number };
      if (record?.search) {
        return Promise.resolve(
          page([row({ session_id: "page-two-target", source: "claude" })], 2, 18),
        );
      }
      const id = record?.page === 2 ? "page-two-target" : "page-one-also";
      return Promise.resolve(page([row({ session_id: id, source: "codex" })], 25, 572));
    });
  });

  afterEach(() => {
    clearTrendSessionReturn();
    cleanup();
  });

  it("passes the search to get_sessions_page, returns to page 1, and summarizes every match", async () => {
    renderTrend({ points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));

    await waitFor(() => {
      expect(lastSessionArgs()).toMatchObject({ page: 1, pageSize: 20 });
    });
    expect(lastSessionArgs()).not.toHaveProperty("search");
    expect(await screen.findByText("本机共 25 个 · 572 Token")).toBeTruthy();
    expect(screen.getByText(/这是该时段的全部本机会话/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await waitFor(() => expect(lastSessionArgs().page).toBe(2));
    expect(await screen.findByText("page-two-target")).toBeTruthy();

    fireEvent.change(screen.getByRole("searchbox", { name: "搜索本时段会话" }), {
      target: { value: "needle-project" },
    });

    await waitFor(() => {
      expect(lastSessionArgs()).toMatchObject({
        page: 1,
        pageSize: 20,
        search: "needle-project",
        filter: openFilter,
      });
    });
    expect(await screen.findByText("本机当前匹配 2 个 · 18 Token")).toBeTruthy();
    expect(screen.getByText(/当前匹配 2 个本机会话，18 Token/)).toBeTruthy();
    expect(screen.queryByText(/全部本机会话/)).toBeNull();
    expect(screen.queryByRole("button", { name: "下一页" })).toBeNull();

    fireEvent.change(screen.getByRole("searchbox", { name: "搜索本时段会话" }), {
      target: { value: "   " },
    });
    await waitFor(() => expect(lastSessionArgs().page).toBe(1));
    expect(lastSessionArgs()).not.toHaveProperty("search");
    expect(await screen.findByText("本机共 25 个 · 572 Token")).toBeTruthy();
    expect(screen.getByText(/这是该时段的全部本机会话/)).toBeTruthy();
  });

  it("drops a slower response when the search term changes", async () => {
    const jobs: Array<ReturnType<typeof deferred<SessionPage>>> = [];
    invokeMock.mockImplementation(() => {
      const job = deferred<SessionPage>();
      jobs.push(job);
      return job.promise;
    });
    renderTrend({ points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));
    jobs[0].resolve(page([row({ session_id: "sess-a", source: "codex" })], 1, 10));
    expect(await screen.findByText("sess-a")).toBeTruthy();

    const input = screen.getByRole("searchbox", { name: "搜索本时段会话" });
    fireEvent.change(input, { target: { value: "alpha" } });
    fireEvent.change(input, { target: { value: "beta" } });
    expect(screen.queryByText("sess-a")).toBeNull();
    expect(screen.getByText("正在读取会话…")).toBeTruthy();

    jobs[1].resolve(page([row({ session_id: "stale-alpha", source: "codex" })], 9, 90));
    await act(async () => {
      await jobs[1].promise;
    });
    expect(screen.queryByText("stale-alpha")).toBeNull();
    expect(screen.queryByText("本机当前匹配 9 个 · 90 Token")).toBeNull();

    jobs[2].resolve(page([row({ session_id: "fresh-beta", source: "claude" })], 3, 30));
    expect(await screen.findByText("fresh-beta")).toBeTruthy();
    expect(screen.getByText("本机当前匹配 3 个 · 30 Token")).toBeTruthy();
    expect(screen.getByText(/当前匹配 3 个本机会话，30 Token/)).toBeTruthy();
    expect(screen.queryByText("stale-alpha")).toBeNull();
  });

  it("says there is no match instead of claiming the bucket has no local sessions", async () => {
    renderTrend({ points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));
    expect(await screen.findByText("page-one-also")).toBeTruthy();

    invokeMock.mockResolvedValue(page([], 0, 0));
    fireEvent.change(screen.getByRole("searchbox", { name: "搜索本时段会话" }), {
      target: { value: "missing" },
    });

    expect(await screen.findByText("没有匹配的本机会话")).toBeTruthy();
    expect(screen.getByText("本机当前匹配 0 个 · 0 Token")).toBeTruthy();
    expect(screen.getByText(/当前匹配 0 个本机会话，0 Token/)).toBeTruthy();
    expect(screen.queryByText(/全部本机会话/)).toBeNull();
    expect(screen.queryByText("该时段没有本机会话")).toBeNull();
    expect(screen.queryByText("page-one-also")).toBeNull();
  });

  it("opens either source when two sessions share an id, and shows their own timing", async () => {
    const onOpenConversation = vi.fn();
    invokeMock.mockResolvedValue(
      page([
        row({
          session_id: "shared-id",
          source: "codex",
          project: "/tmp/mabiao",
          model: "gpt-5.1",
          cost: 1.5,
          unpriced: false,
          tokens_per_second: 123.4,
          ttft_ms: 450,
        }),
        row({
          session_id: "shared-id",
          source: "claude",
          project: "/work/other",
          model: "opus",
          cost: null,
          unpriced: true,
          total_tokens: 4,
        }),
      ]),
    );
    renderTrend({ onOpenConversation, points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));

    const codexRow = await screen.findByRole("row", { name: "打开对话记录：Codex shared-id" });
    const claudeRow = screen.getByRole("row", { name: "打开对话记录：Claude Code shared-id" });
    expect(screen.getByRole("columnheader", { name: "速度" })).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: "首字" })).toBeTruthy();
    expect(within(codexRow).getByRole("cell", { name: "≈123 tok/s" })).toBeTruthy();
    expect(within(codexRow).getByRole("cell", { name: "≈450ms" })).toBeTruthy();
    expect(within(claudeRow).getAllByRole("cell", { name: "—" })).toHaveLength(2);
    expect(codexRow.textContent).toContain("mabiao");
    expect(codexRow.textContent).toContain("gpt-5.1");
    expect(codexRow.textContent).toContain("1.5000");
    expect(codexRow.textContent).toContain("Codex");
    expect(claudeRow.textContent).toContain("other");
    expect(claudeRow.textContent).toContain("opus");
    expect(claudeRow.textContent).toContain("—");
    expect(claudeRow.textContent).toContain("*");
    expect(claudeRow.querySelector("[title='2026-08-01T02:00:00.000Z']")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "复制会话 ID" })).toHaveLength(2);

    claudeRow.focus();
    fireEvent.keyDown(claudeRow, { key: "Enter" });
    codexRow.focus();
    fireEvent.keyDown(codexRow, { key: " " });
    expect(onOpenConversation).toHaveBeenNthCalledWith(1, { id: "shared-id", source: "claude" });
    expect(onOpenConversation).toHaveBeenNthCalledWith(2, { id: "shared-id", source: "codex" });
  });

  it("clears the search when another bucket is selected, and Escape in the search field closes the panel", async () => {
    renderTrend({ filter: { ...openFilter, from: null, to: null } });
    const row = trendRow("08-01");
    fireEvent.click(row);
    const input = await screen.findByRole("searchbox", { name: "搜索本时段会话" });
    fireEvent.change(input, { target: { value: "needle" } });
    await waitFor(() => expect(lastSessionArgs().search).toBe("needle"));

    input.focus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(document.activeElement).toBe(row);

    fireEvent.click(row);
    fireEvent.change(await screen.findByRole("searchbox", { name: "搜索本时段会话" }), {
      target: { value: "needle" },
    });
    await waitFor(() => expect(lastSessionArgs().search).toBe("needle"));

    fireEvent.click(trendRow("08-02"));
    await waitFor(() => {
      const query = lastSessionArgs();
      expect(query.page).toBe(1);
      expect(query.filter.from).toBe("2026-08-02T00:00:00.000Z");
    });
    expect(lastSessionArgs()).not.toHaveProperty("search");
    expect(screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索本时段会话" }).value).toBe(
      "",
    );

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
  });

  it("restores metric, bucket, search, page, and scroll once after opening a conversation", async () => {
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const onOpenConversation = vi.fn();
    invokeMock.mockImplementation((_cmd, args) => {
      const record = args as { page?: number };
      const id = record.page === 2 ? "target-session" : "first-session";
      return Promise.resolve(page([row({ session_id: id, source: "codex" })], 25, 40));
    });
    const points = augustPoints(21);
    const first = renderTrend({ points, onOpenConversation, filter: openFilter, grain: "day" });
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    fireEvent.click(trendRow("08-01"));
    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    const input = await screen.findByRole("searchbox", { name: "搜索本时段会话" });
    fireEvent.change(input, { target: { value: "needle" } });
    await waitFor(() => expect(lastSessionArgs()).toMatchObject({ search: "needle", page: 1 }));

    const panel = document.querySelector(".trend-session-panel");
    if (!(panel instanceof HTMLElement)) {
      throw new Error("no session panel");
    }
    fireEvent.click(await within(panel).findByRole("button", { name: "下一页" }));
    const sessionRow = await screen.findByRole("row", {
      name: "打开对话记录：Codex target-session",
    });
    await waitFor(() => expect(lastSessionArgs()).toMatchObject({ search: "needle", page: 2 }));
    panel.scrollTop = 160;
    sessionRow.focus();
    fireEvent.keyDown(sessionRow, { key: "Enter" });
    expect(onOpenConversation).toHaveBeenCalledWith({ id: "target-session", source: "codex" });
    expect(setItem).not.toHaveBeenCalled();
    first.unmount();

    renderTrend({ points, filter: openFilter, grain: "day" });
    expect(await screen.findByRole("heading", { name: "2026-08-01 的本机会话" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "费用" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索本时段会话" }).value).toBe(
      "needle",
    );
    expect(trendRow("08-01").getAttribute("aria-selected")).toBe("true");
    expect(
      await screen.findByRole("row", { name: "打开对话记录：Codex target-session" }),
    ).toBeTruthy();
    expect(screen.getAllByText("第 2 / 2 页")).toHaveLength(2);
    await waitFor(() => {
      expect(lastSessionArgs()).toMatchObject({
        search: "needle",
        page: 2,
        pageSize: 20,
        filter: openFilter,
      });
    });
    const restoredPanel = document.querySelector(".trend-session-panel");
    expect(restoredPanel instanceof HTMLElement && restoredPanel.scrollTop).toBe(160);

    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    cleanup();
    renderTrend({ points, filter: openFilter, grain: "day" });
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(screen.getByRole("radio", { name: "总量" }).getAttribute("aria-checked")).toBe("true");
    setItem.mockRestore();
  });
});
