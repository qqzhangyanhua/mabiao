import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Filter, UsageCallPage } from "../types";
import { BreakdownCallTable } from "./BreakdownCallTable";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

const BASE_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-31T23:59:59.999Z",
  sources: [],
  models: [],
  providers: [],
  projects: [],
};

const EXPECTED_HINT =
  "基于本机会话事件时间戳估算，非网络层实测；证据不足或输出过短时显示 —";

describe("BreakdownCallTable", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("follows parent filter date range by default, renders cache/speed/ttft columns, and passes sort params", async () => {
    const page: UsageCallPage = {
      total: 3,
      rows: [
        {
          occurred_at: "2026-08-13T12:36:21+00:00",
          source: "dsh",
          model: "deepseek-v4-flash",
          provider: "deepseek-official",
          project: "/Users/dev/app",
          session_id: "s-1",
          input_tokens: 13672,
          output_tokens: 442,
          cache_read_tokens: 2000,
          cache_creation_tokens: 500,
          reasoning_tokens: 321,
          total_tokens: 16935,
          cost: 0.0123,
          unpriced: false,
          ttft_ms: 450,
          tokens_per_second: 100.4,
        },
        {
          occurred_at: "2026-08-13T12:37:00+00:00",
          source: "dsh",
          model: "deepseek-v4-flash",
          provider: "deepseek-official",
          project: "/Users/dev/app",
          session_id: "s-1",
          input_tokens: 1000,
          output_tokens: 500,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 1500,
          cost: 0.005,
          unpriced: false,
          ttft_ms: 5500,
          tokens_per_second: 763.2,
        },
        {
          occurred_at: "2026-08-13T12:38:00+00:00",
          source: "gemini",
          model: "gemini-3-flash-preview",
          provider: "google",
          project: "/Users/dev/app",
          session_id: "s-2",
          input_tokens: 200,
          output_tokens: 50,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 250,
          cost: null,
          unpriced: true,
          ttft_ms: null,
          tokens_per_second: null,
        },
      ],
    };
    invokeMock.mockResolvedValue(page);

    render(<BreakdownCallTable filter={BASE_FILTER} revision="r1" />);

    expect(invokeMock).toHaveBeenCalledWith("get_usage_calls_page", {
      filter: BASE_FILTER,
      page: 1,
      pageSize: 20,
      sortBy: "time",
      sortDir: "desc",
      tokenBasis: "with_cache",
    });

    const speedHeader = screen.getByRole("columnheader", { name: "速度" });
    const ttftHeader = screen.getByRole("columnheader", { name: "首字" });
    expect(speedHeader.getAttribute("title")).toBe(EXPECTED_HINT);
    expect(ttftHeader.getAttribute("title")).toBe(EXPECTED_HINT);

    await waitFor(() => {
      expect(screen.getByText("≈100 tok/s")).toBeTruthy();
    });

    const rows = screen.getAllByRole("row").slice(1);
    expect(rows).toHaveLength(3);

    const cells0 = within(rows[0]).getAllByRole("cell");
    expect(cells0[6].textContent).toBe("2,500");
    expect(cells0[8].textContent).toBe("$0.01");
    expect(cells0[9].textContent).toBe("≈100 tok/s");
    expect(cells0[10].textContent).toBe("≈450ms");

    const cells1 = within(rows[1]).getAllByRole("cell");
    expect(cells1[6].textContent).toBe("—");
    expect(cells1[9].textContent).toBe("≈763 tok/s");
    expect(cells1[10].textContent).toBe("≈5.5s");

    const cells2 = within(rows[2]).getAllByRole("cell");
    expect(cells2[9].textContent).toBe("—");
    expect(cells2[10].textContent).toBe("—");

    fireEvent.click(screen.getByRole("button", { name: "首字" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenLastCalledWith("get_usage_calls_page", {
        filter: BASE_FILTER,
        page: 1,
        pageSize: 20,
        sortBy: "ttft",
        sortDir: "asc",
        tokenBasis: "with_cache",
      });
    });
  });

  it("uses dynamic colSpan for the empty state row with or without provider column", async () => {
    invokeMock.mockResolvedValue({ rows: [], total: 0 } satisfies UsageCallPage);

    const { rerender } = render(<BreakdownCallTable filter={BASE_FILTER} revision="r2" />);

    await waitFor(() => {
      expect(screen.getByText("当前筛选条件下暂无明细调用")).toBeTruthy();
    });

    const emptyCell = screen.getByText("当前筛选条件下暂无明细调用").closest("td");
    expect(emptyCell?.getAttribute("colspan")).toBe("11");

    rerender(<BreakdownCallTable filter={BASE_FILTER} revision="r3" showProviderColumn />);
    await waitFor(() => {
      expect(screen.getByText("当前筛选条件下暂无明细调用").closest("td")?.getAttribute("colspan")).toBe(
        "12",
      );
    });
  });

  it("exposes inline 设置单价… action on unpriced call rows without opening conversation", async () => {
    const onOpenConversation = vi.fn();
    const onSetPrice = vi.fn();
    invokeMock.mockResolvedValue({
      total: 1,
      rows: [
        {
          occurred_at: "2026-08-13T12:38:00+00:00",
          source: "gemini",
          model: "gemini-3-flash-preview",
          provider: "google",
          project: "/Users/dev/app",
          session_id: "s-2",
          input_tokens: 200,
          output_tokens: 50,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 250,
          cost: null,
          unpriced: true,
          ttft_ms: null,
          tokens_per_second: null,
        },
      ],
    } satisfies UsageCallPage);

    render(
      <BreakdownCallTable
        filter={BASE_FILTER}
        revision="r4"
        onOpenConversation={onOpenConversation}
        onSetPrice={onSetPrice}
      />,
    );

    const priceBtn = await screen.findByRole("button", { name: "设置单价…" });
    fireEvent.click(priceBtn);
    expect(onSetPrice).toHaveBeenCalledWith({
      model: "gemini-3-flash-preview",
      provider: "google",
    });
    expect(onOpenConversation).not.toHaveBeenCalled();
  });
});
