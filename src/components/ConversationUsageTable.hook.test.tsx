import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationUsagePage } from "../types";
import { ConversationUsageTable } from "./ConversationUsageTable";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

const EXPECTED_HINT =
  "基于本机会话事件时间戳估算，非网络层实测；证据不足或输出过短时显示 —";

describe("ConversationUsageTable", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("renders speed and ttft columns with header tooltip and formatted values", async () => {
    const page: ConversationUsagePage = {
      total: 3,
      rows: [
        {
          occurred_at: "2026-08-13T12:36:21+00:00",
          source: "dsh",
          model: "deepseek-v4-flash",
          provider: "deepseek-official",
          project: "/Users/dev/app",
          session_id: "s-1",
          source_file: "/tmp/session.jsonl.zstd",
          input_tokens: 13672,
          output_tokens: 442,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 321,
          total_tokens: 14435,
          native_cost: null,
          cost: null,
          unpriced: true,
          cost_source: "none",
          service_tier: "",
          speed_tier_unmet: false,
          ttft_ms: 450,
          tokens_per_second: 99.7,
        },
        {
          occurred_at: "2026-08-13T12:37:00+00:00",
          source: "dsh",
          model: "deepseek-v4-flash",
          provider: "deepseek-official",
          project: "/Users/dev/app",
          session_id: "s-1",
          source_file: "/tmp/session.jsonl.zstd",
          input_tokens: 1000,
          output_tokens: 400,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 100,
          total_tokens: 1500,
          native_cost: null,
          cost: null,
          unpriced: true,
          cost_source: "none",
          service_tier: "",
          speed_tier_unmet: false,
          ttft_ms: 5500,
          tokens_per_second: 763,
        },
        {
          occurred_at: "2026-08-13T12:38:00+00:00",
          source: "dsh",
          model: "deepseek-v4-flash",
          provider: "deepseek-official",
          project: "/Users/dev/app",
          session_id: "s-1",
          source_file: "/tmp/session.jsonl.zstd",
          input_tokens: 1603,
          output_tokens: 430,
          cache_read_tokens: 14080,
          cache_creation_tokens: 0,
          reasoning_tokens: 281,
          total_tokens: 16394,
          native_cost: null,
          cost: null,
          unpriced: true,
          cost_source: "none",
          service_tier: "",
          speed_tier_unmet: false,
          ttft_ms: null,
          tokens_per_second: null,
          speed_absent_reason: "missing_stream_anchors",
        },
      ],
    };
    invokeMock.mockResolvedValue(page);

    render(<ConversationUsageTable source="dsh" sessionId="s-1" refreshKey="k1" />);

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
    expect(cells0[10].textContent).toBe("≈100 tok/s");
    expect(cells0[11].textContent).toBe("≈450ms");

    const cells1 = within(rows[1]).getAllByRole("cell");
    expect(cells1[10].textContent).toBe("≈763 tok/s");
    expect(cells1[11].textContent).toBe("≈5.5s");

    const cells2 = within(rows[2]).getAllByRole("cell");
    expect(cells2[10].textContent).toBe("—");
    expect(cells2[10].getAttribute("title")).toBe(
      "这次调用没有首字或流式锚点，无法拆出出字速度",
    );
    expect(cells2[11].textContent).toBe("—");
  });

  it("uses colSpan 11 for the empty state row", async () => {
    invokeMock.mockResolvedValue({ rows: [], total: 0 } satisfies ConversationUsagePage);

    render(<ConversationUsageTable source="dsh" sessionId="s-empty" refreshKey="k2" />);

    await waitFor(() => {
      expect(screen.getByText("这条会话暂无用量明细")).toBeTruthy();
    });

    const emptyCell = screen.getByText("这条会话暂无用量明细").closest("td");
    expect(emptyCell?.getAttribute("colspan")).toBe("12");
  });

  it("shows priced cost, an unpriced star, and the unmet tier notice", async () => {
    const page: ConversationUsagePage = {
      total: 2,
      rows: [
        {
          occurred_at: "2026-08-13T12:36:21+00:00",
          source: "codex",
          model: "priced",
          provider: "openai",
          project: "/Users/dev/app",
          session_id: "s-1",
          source_file: "/tmp/a.jsonl",
          input_tokens: 4,
          output_tokens: 0,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 4,
          native_cost: null,
          cost: 1,
          unpriced: false,
          cost_source: "user",
          service_tier: "",
          speed_tier_unmet: false,
          ttft_ms: null,
          tokens_per_second: null,
        },
        {
          occurred_at: "2026-08-13T12:37:00+00:00",
          source: "codex",
          model: "priced",
          provider: "openai",
          project: "/Users/dev/app",
          session_id: "s-1",
          source_file: "/tmp/b.jsonl",
          input_tokens: 4,
          output_tokens: 0,
          cache_read_tokens: 0,
          cache_creation_tokens: 0,
          reasoning_tokens: 0,
          total_tokens: 4,
          native_cost: null,
          cost: 1,
          unpriced: true,
          cost_source: "user",
          service_tier: "fast",
          speed_tier_unmet: true,
          ttft_ms: null,
          tokens_per_second: null,
        },
      ],
    };
    invokeMock.mockResolvedValue(page);

    render(<ConversationUsageTable source="codex" sessionId="s-1" refreshKey="k3" />);

    await waitFor(() => {
      expect(screen.getByRole("columnheader", { name: "费用" })).toBeTruthy();
    });
    const rows = screen.getAllByRole("row").slice(1);
    const priced = rows[0];
    const unmetRow = rows[1];
    if (!priced || !unmetRow) {
      throw new Error("expected two usage rows");
    }
    expect(within(priced).getAllByRole("cell")[9]?.textContent).toBe("1.0000");
    const unmet = within(unmetRow).getAllByRole("cell")[9]?.textContent ?? "";
    expect(unmet).toContain("1.0000");
    expect(unmet).toContain("*");
    expect(unmet).toContain("加速档位未命中溢价单价");
  });
});
