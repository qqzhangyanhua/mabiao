import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationIndexProgressDto } from "../types";
import { PROGRESS_REVEAL_DELAY_MS } from "./progressEta";
import { useConversationIndexProgress } from "./useConversationIndexProgress";

const invokeMock = vi.fn<(cmd: string) => Promise<ConversationIndexProgressDto>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => invokeMock(cmd),
}));

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("useConversationIndexProgress hook seam", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    invokeMock.mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("never flashes progress when backfill finishes within 700ms", async () => {
    invokeMock
      .mockResolvedValueOnce({
        indexed: 9,
        total: 10,
        index_bytes: 0,
        bytes_done: 9_000,
        bytes_total: 10_000,
      })
      .mockResolvedValueOnce({
        indexed: 10,
        total: 10,
        index_bytes: 2_048,
        bytes_done: 10_000,
        bytes_total: 10_000,
      });

    const { result } = renderHook(() => useConversationIndexProgress(0));
    await flushMicrotasks();

    expect(result.current.progress?.indexed).toBe(9);
    expect(result.current.visible).toBe(false);
    expect(result.current.etaSeconds).toBeNull();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(PROGRESS_REVEAL_DELAY_MS);
    });
    expect(result.current.progress?.indexed).toBe(10);
    expect(result.current.visible).toBe(false);
    expect(result.current.etaSeconds).toBeNull();
  });

  it("reveals progress after 700ms and computes EWMA ETA only when remaining > 3s", async () => {
    invokeMock
      // t = 0ms: 初始已索引 2000 / 22000 字节
      .mockResolvedValueOnce({
        indexed: 1,
        total: 10,
        index_bytes: 0,
        bytes_done: 2_000,
        bytes_total: 22_000,
      })
      // t = 700ms: 新增 1400 字节 -> 2000 B/s，剩余 18600 B => 9.3s (> 3s)
      .mockResolvedValueOnce({
        indexed: 2,
        total: 10,
        index_bytes: 0,
        bytes_done: 3_400,
        bytes_total: 22_000,
      })
      // t = 2700ms: 暴增到剩余 1000 B -> ETA < 3s，不再显示 ETA
      .mockResolvedValueOnce({
        indexed: 9,
        total: 10,
        index_bytes: 0,
        bytes_done: 21_000,
        bytes_total: 22_000,
      })
      .mockResolvedValueOnce({
        indexed: 10,
        total: 10,
        index_bytes: 4_096,
        bytes_done: 22_000,
        bytes_total: 22_000,
      });

    const { result } = renderHook(() => useConversationIndexProgress(0));
    await flushMicrotasks();

    expect(result.current.visible).toBe(false);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(PROGRESS_REVEAL_DELAY_MS);
    });
    expect(result.current.visible).toBe(true);
    expect(result.current.etaSeconds).not.toBeNull();
    expect(result.current.etaSeconds!).toBeGreaterThan(3);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(result.current.visible).toBe(true);
    expect(result.current.etaSeconds).toBeNull();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(result.current.visible).toBe(false);
    expect(result.current.etaSeconds).toBeNull();
  });
});
