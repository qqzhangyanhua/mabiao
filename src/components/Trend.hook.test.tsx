import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ComponentProps } from "react";
import { clearTrendSessionReturn } from "../lib/trendSessionReturn";
import type { Filter, SeriesPoint, SessionPage } from "../types";
import { Trend } from "./Trend";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: ({
    onEvents,
    option,
  }: {
    onEvents?: { click?: (params: unknown) => void };
    option?: { xAxis?: { data?: unknown[] } | Array<{ data?: unknown[] }> };
  }) => {
    const axis = Array.isArray(option?.xAxis) ? option.xAxis[0] : option?.xAxis;
    const labels = Array.isArray(axis?.data) ? axis.data.map((item) => String(item)) : [];
    return (
      <div data-testid="trend-chart">
        {labels.map((label, index) => (
          <button
            key={`${label}-${index}`}
            type="button"
            aria-label={`趋势点 ${label}`}
            onClick={() => onEvents?.click?.({ dataIndex: index })}
          >
            {label}
          </button>
        ))}
      </div>
    );
  },
}));

const openFilter: Filter = {
  from: null,
  to: null,
  sources: ["codex"],
  models: ["gpt-5.1"],
  projects: ["mabiao"],
  providers: ["openai"],
};

const emptyPage: SessionPage = { rows: [], total: 0, total_tokens: 0, last_ended: null };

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

function augustPoints(count: number): SeriesPoint[] {
  return Array.from({ length: count }, (_, index) =>
    point(`2026-08-${String(index + 1).padStart(2, "0")}`),
  );
}

function sessions(id: string, total = 1, totalTokens = 10): SessionPage {
  return {
    rows: [
      {
        session_id: id,
        source: "codex",
        project: "/tmp/mabiao",
        model: "gpt-5.1",
        total_tokens: totalTokens,
        started_at: "2026-08-01T01:00:00.000Z",
        ended_at: "2026-08-01T02:00:00.000Z",
        source_file: "/tmp/a.jsonl",
        cost: 1,
        unpriced: false,
      },
    ],
    total,
    total_tokens: totalTokens,
    last_ended: "2026-08-01T02:00:00.000Z",
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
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

function lastSessionQuery(): { filter: Filter; page: number; pageSize: number } {
  const call = [...invokeMock.mock.calls]
    .reverse()
    .find((entry) => entry[0] === "get_sessions_page");
  const args: unknown = call?.[1];
  if (typeof args !== "object" || args === null || !("filter" in args)) {
    throw new Error("missing get_sessions_page args");
  }
  const record = args as { filter?: Filter; page?: number; pageSize?: number };
  if (!record.filter || record.page == null || record.pageSize == null) {
    throw new Error("incomplete get_sessions_page args");
  }
  return { filter: record.filter, page: record.page, pageSize: record.pageSize };
}

function renderTrend(overrides: Partial<ComponentProps<typeof Trend>> = {}) {
  const props: ComponentProps<typeof Trend> = {
    grain: "day",
    setGrain: vi.fn(),
    points: [point("2026-08-01"), point("2026-08-02")],
    theme: "dark",
    filter: openFilter,
    revision: "r1",
    onRangeSelect: vi.fn(),
    onRangeBack: vi.fn(),
    onOpenConversation: vi.fn(),
    onError: vi.fn(),
    ...overrides,
  };
  const view = render(<Trend {...props} />);
  return { ...view, props };
}

describe("使用统计的时段会话", () => {
  beforeEach(() => {
    clearTrendSessionReturn();
    invokeMock.mockReset();
    invokeMock.mockResolvedValue(emptyPage);
  });

  afterEach(() => {
    clearTrendSessionReturn();
    cleanup();
  });

  it("starts closed and does not query sessions", () => {
    const { container } = renderTrend();

    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();
    expect(container.querySelector(".usage-trend")).toBeTruthy();
    expect(container.querySelector(".trend-session-drawer")).toBeNull();
  });

  it("opens a drawer for the same bucket from a chart point or a row without changing the global range", async () => {
    const onRangeSelect = vi.fn();
    renderTrend({ onRangeSelect });

    fireEvent.click(screen.getByRole("button", { name: "趋势点 08-02" }));
    expect(await screen.findByRole("dialog", { name: "2026-08-02 的本机会话" })).toBeTruthy();
    expect(trendRow("08-02").getAttribute("aria-selected")).toBe("true");
    expect(trendRow("08-02").classList.contains("selected")).toBe(true);
    expect(onRangeSelect).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "查看当天" })).toBeNull();

    fireEvent.click(screen.getByTestId("trend-session-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();

    fireEvent.click(trendRow("08-01"));
    expect(screen.getByRole("dialog", { name: "2026-08-01 的本机会话" })).toBeTruthy();
    expect(trendRow("08-01").getAttribute("aria-selected")).toBe("true");
    expect(trendRow("08-02").getAttribute("aria-selected")).toBe("false");
    expect(onRangeSelect).not.toHaveBeenCalled();
  });

  it("syncs the detail page of a chart bucket on another page, focuses inside the drawer, and returns focus to that row on close", () => {
    const { container } = renderTrend({ points: augustPoints(21) });

    expect(screen.queryByText("第 2 / 2 页")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "趋势点 08-01" }));

    const row = trendRow("08-01");
    const drawer = screen.getByRole("dialog", { name: "2026-08-01 的本机会话" });
    expect(row.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("第 2 / 2 页")).toBeTruthy();
    expect(drawer.contains(document.activeElement)).toBe(true);
    expect(container.querySelector(".trend-session-backdrop .trend-session-drawer")).toBeTruthy();
    expect(container.querySelector(".trend-session-drawer .trend-session-panel")).toBeTruthy();

    fireEvent.click(screen.getByTestId("trend-session-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(row);
  });

  it("opens from the table with Enter or Space, and close, backdrop, or Escape returns focus to that row", () => {
    renderTrend({ points: [point("2026-08-01")] });
    const row = trendRow("08-01");
    row.focus();
    fireEvent.keyDown(row, { key: "Enter" });

    const drawer = screen.getByRole("dialog", { name: "2026-08-01 的本机会话" });
    expect(drawer).toBeTruthy();
    expect(drawer.getAttribute("aria-modal")).toBe("true");
    expect(screen.queryByRole("button", { name: "上一时段" })).toBeNull();

    // 抽屉内按下拖动到遮罩松开不误关
    fireEvent.mouseDown(drawer);
    fireEvent.click(screen.getByTestId("trend-session-backdrop"));
    expect(screen.getByRole("dialog", { name: "2026-08-01 的本机会话" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "关闭时段会话" }));
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(document.activeElement).toBe(row);

    fireEvent.keyDown(row, { key: " " });
    expect(screen.getByRole("heading", { name: "2026-08-01 的本机会话" })).toBeTruthy();
    const escEvent = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    fireEvent(window, escEvent);
    expect(escEvent.defaultPrevented).toBe(true);
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(document.activeElement).toBe(row);
  });

  it("switches adjacent buckets inside the drawer, traps Tab focus, and yields Escape to command palette", () => {
    renderTrend({ points: [point("2026-08-01"), point("2026-08-02")] });
    fireEvent.click(trendRow("08-02"));

    const prevBtn = screen.getByRole<HTMLButtonElement>("button", { name: "上一时段" });
    const nextBtn = screen.getByRole<HTMLButtonElement>("button", { name: "下一时段" });
    const closeBtn = screen.getByRole<HTMLButtonElement>("button", { name: "关闭时段会话" });
    const searchInput = screen.getByRole<HTMLInputElement>("searchbox", { name: "搜索本时段会话" });
    expect(prevBtn.disabled).toBe(false);
    expect(nextBtn.disabled).toBe(true);

    // Tab 焦点环留在抽屉内
    searchInput.focus();
    fireEvent.keyDown(searchInput, { key: "Tab" });
    expect(document.activeElement).toBe(prevBtn);
    fireEvent.keyDown(prevBtn, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(searchInput);

    // 切到上一时段并同步表格选中行
    fireEvent.click(prevBtn);
    expect(screen.getByRole("dialog", { name: "2026-08-01 的本机会话" })).toBeTruthy();
    expect(trendRow("08-01").getAttribute("aria-selected")).toBe("true");
    expect(prevBtn.disabled).toBe(true);
    expect(nextBtn.disabled).toBe(false);

    // 命令面板在上方打开时，Esc 不关抽屉
    const palette = document.createElement("div");
    palette.className = "command-palette-backdrop";
    document.body.appendChild(palette);
    try {
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.getByRole("dialog", { name: "2026-08-01 的本机会话" })).toBeTruthy();
    } finally {
      palette.remove();
    }

    fireEvent.click(closeBtn);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(trendRow("08-01"));
  });

  it("queries the selected hour and drills to that calendar day only from 查看当天", async () => {
    const onRangeSelect = vi.fn();
    renderTrend({
      grain: "hour",
      points: [point("2026-08-01T16"), point("2026-08-01T17")],
      onRangeSelect,
    });

    fireEvent.click(trendRow("08-01 16:00"));
    await waitFor(() => {
      expect(lastSessionQuery()).toMatchObject({
        page: 1,
        pageSize: 20,
        filter: {
          from: "2026-08-01T16:00:00.000Z",
          to: "2026-08-01T16:59:59.999Z",
        },
      });
    });
    expect(onRangeSelect).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "查看当天" }));
    expect(onRangeSelect).toHaveBeenCalledTimes(1);
    expect(onRangeSelect).toHaveBeenCalledWith("2026-08-01", "2026-08-01");
  });

  it("queries the UTC day clipped by the top bar and keeps the other filters", async () => {
    const filter: Filter = {
      from: "2026-08-01T12:00:00.000Z",
      to: "2026-08-01T18:00:00.000Z",
      sources: ["codex"],
      models: ["gpt-5.1"],
      projects: ["mabiao"],
      providers: ["openai"],
    };
    renderTrend({ filter, points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));

    await waitFor(() => {
      expect(lastSessionQuery().filter).toEqual({
        from: "2026-08-01T12:00:00.000Z",
        to: "2026-08-01T18:00:00.000Z",
        sources: ["codex"],
        models: ["gpt-5.1"],
        projects: ["mabiao"],
        providers: ["openai"],
      });
    });
  });

  it("queries a cross-year ISO week in UTC", async () => {
    renderTrend({ grain: "week", points: [point("2026-W01")] });
    fireEvent.click(trendRow("2026-W01"));

    await waitFor(() => {
      expect(lastSessionQuery().filter.from).toBe("2025-12-29T00:00:00.000Z");
      expect(lastSessionQuery().filter.to).toBe("2026-01-04T23:59:59.999Z");
    });
  });

  it("shows an empty local list and does not query when the bucket misses the top bar", async () => {
    invokeMock.mockResolvedValue(sessions("sess-in-range"));
    renderTrend({
      filter: {
        ...openFilter,
        from: "2026-08-02T00:00:00.000Z",
        to: "2026-08-02T23:59:59.999Z",
      },
    });
    fireEvent.click(trendRow("08-02"));
    expect(await screen.findByText("sess-in-range")).toBeTruthy();
    const calls = invokeMock.mock.calls.length;

    fireEvent.click(trendRow("08-01"));
    const empty = await screen.findByText("该时段没有本机会话");
    expect(empty.closest("td")?.textContent).toContain("Cursor 账号用量不在此列");
    expect(screen.queryByText("sess-in-range")).toBeNull();
    expect(invokeMock.mock.calls.length).toBe(calls);
  });

  it("lists 20 sessions per page, summarizes every page, and returns to page 1 on the next bucket", async () => {
    invokeMock.mockResolvedValue(sessions("sess-a", 25, 12_345));
    renderTrend({ points: [point("2026-08-01"), point("2026-08-02")] });
    fireEvent.click(trendRow("08-01"));

    expect(await screen.findByText("本机共 25 个 · 12,345 Token")).toBeTruthy();
    expect(screen.getByText(/这是该时段的全部本机会话/)).toBeTruthy();
    expect(screen.getByText(/按最近活动倒序/)).toBeTruthy();
    await waitFor(() => expect(lastSessionQuery().pageSize).toBe(20));

    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await waitFor(() => expect(lastSessionQuery().page).toBe(2));

    fireEvent.click(trendRow("08-02"));
    await waitFor(() => {
      const query = lastSessionQuery();
      expect(query.page).toBe(1);
      expect(query.filter.from).toBe("2026-08-02T00:00:00.000Z");
    });
  });

  it("still opens the conversation for a session row", async () => {
    const onOpenConversation = vi.fn();
    invokeMock.mockResolvedValue(sessions("sess-a"));
    renderTrend({ onOpenConversation, points: [point("2026-08-01")] });
    fireEvent.click(trendRow("08-01"));

    fireEvent.click(await screen.findByRole("row", { name: "打开对话记录：Codex sess-a" }));
    expect(onOpenConversation).toHaveBeenCalledWith({ id: "sess-a", source: "codex" });
  });

  it("distinguishes loading, failure, and no local sessions, and drops the previous bucket immediately", async () => {
    const jobs: Array<ReturnType<typeof deferred<SessionPage>>> = [];
    invokeMock.mockImplementation(() => {
      const job = deferred<SessionPage>();
      jobs.push(job);
      return job.promise;
    });
    const { props } = renderTrend();
    fireEvent.click(trendRow("08-02"));

    expect(screen.getByText("正在读取会话…")).toBeTruthy();
    expect(screen.queryByText("该时段没有本机会话")).toBeNull();
    expect(screen.queryByText("加载失败")).toBeNull();

    jobs[0].resolve(sessions("sess-a"));
    expect(await screen.findByText("sess-a")).toBeTruthy();

    fireEvent.click(trendRow("08-01"));
    expect(screen.queryByText("sess-a")).toBeNull();
    expect(screen.getByText("正在读取会话…")).toBeTruthy();
    jobs[1].promise.catch(() => undefined);
    jobs[1].reject(new Error("数据库忙"));
    expect(await screen.findByText("加载失败")).toBeTruthy();
    expect(screen.getByText("数据库忙")).toBeTruthy();
    expect(screen.queryByText("该时段没有本机会话")).toBeNull();
    expect(screen.queryByText("sess-a")).toBeNull();
    expect(props.onError).toHaveBeenCalled();

    fireEvent.click(trendRow("08-02"));
    jobs[2].resolve(emptyPage);
    const empty = await screen.findByText("该时段没有本机会话");
    expect(empty.closest("td")?.textContent).toContain("Cursor 账号用量不在此列");
    expect(screen.queryByText("加载失败")).toBeNull();
    expect(screen.queryByText("数据库忙")).toBeNull();
  });

  it("keeps the later bucket when an earlier session request resolves afterwards", async () => {
    const jobs: Array<ReturnType<typeof deferred<SessionPage>>> = [];
    invokeMock.mockImplementation(() => {
      const job = deferred<SessionPage>();
      jobs.push(job);
      return job.promise;
    });
    renderTrend();
    expect(invokeMock).not.toHaveBeenCalled();

    fireEvent.click(trendRow("08-01"));
    fireEvent.click(trendRow("08-02"));
    jobs[1].resolve(sessions("sess-b"));
    expect(await screen.findByText("sess-b")).toBeTruthy();

    jobs[0].resolve(sessions("sess-a"));
    await act(async () => {
      await jobs[0].promise;
    });
    expect(screen.queryByText("sess-a")).toBeNull();
    expect(screen.getByText("sess-b")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();
  });

  it("closes when the filter or grain changes", async () => {
    const { rerender, props } = renderTrend({
      points: [point("2026-08-01"), point("2026-08-02"), point("2026-08-03")],
    });
    fireEvent.click(trendRow("08-02"));
    expect(await screen.findByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();

    rerender(<Trend {...props} filter={{ ...openFilter, sources: ["claude"] }} />);
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();

    rerender(<Trend {...props} />);
    fireEvent.click(trendRow("08-02"));
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();

    rerender(<Trend {...props} grain="week" points={[point("2026-W32")]} />);
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
  });

  it("keeps the selected bucket when revision and series ends change across two renders, and closes when it is gone", async () => {
    const points = [point("2026-08-01"), point("2026-08-02"), point("2026-08-03")];
    invokeMock.mockResolvedValue(sessions("sess-a"));
    const { rerender, props } = renderTrend({ points });
    fireEvent.click(trendRow("08-02"));
    expect(await screen.findByText("sess-a")).toBeTruthy();

    invokeMock.mockResolvedValue(sessions("sess-b"));
    rerender(<Trend {...props} revision="r2" />);
    expect(await screen.findByText("sess-b")).toBeTruthy();
    expect(screen.queryByText("sess-a")).toBeNull();
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();

    rerender(
      <Trend
        {...props}
        revision="r2"
        points={[point("2026-07-31"), ...points, point("2026-08-04")]}
      />,
    );
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();
    expect(trendRow("08-02").getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("sess-b")).toBeTruthy();

    invokeMock.mockResolvedValue(sessions("sess-c"));
    rerender(
      <Trend
        {...props}
        revision="r3"
        points={[point("2026-07-30"), point("2026-08-02"), point("2026-08-05")]}
      />,
    );
    expect(await screen.findByText("sess-c")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();

    rerender(
      <Trend {...props} revision="r4" points={[point("2026-08-01"), point("2026-08-03")]} />,
    );
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
    expect(screen.queryByText("sess-c")).toBeNull();
  });

  it("does not close just because the first or last bucket changed", () => {
    const points = [point("2026-08-01"), point("2026-08-02"), point("2026-08-03")];
    const { rerender, props } = renderTrend({ points });
    fireEvent.click(trendRow("08-02"));
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();

    rerender(<Trend {...props} points={[point("2026-07-31"), ...points, point("2026-08-04")]} />);
    expect(screen.getByRole("heading", { name: "2026-08-02 的本机会话" })).toBeTruthy();
    expect(trendRow("08-02").getAttribute("aria-selected")).toBe("true");

    rerender(<Trend {...props} points={[point("2026-08-01"), point("2026-08-03")]} />);
    expect(screen.queryByRole("heading", { name: /的本机会话$/ })).toBeNull();
  });
});
