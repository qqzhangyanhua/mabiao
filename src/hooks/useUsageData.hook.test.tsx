import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  getCachedCursorSessionDetail,
  setCachedCursorSessionDetail,
} from "../lib/cursorSessionDetailCache";
import {
  AUTO_REFRESH_STORAGE_KEY,
  CURSOR_ACCOUNT_AUTO_REFRESH_MINUTES,
  CURSOR_ACCOUNT_AUTO_REFRESH_STORAGE_KEY,
} from "./usage/constants";
import { HIDDEN_RECLAIM_DELAY_MS, IDLE_RECLAIM_DELAY_MS } from "./usage/useIdleCacheReclaim";
import { StatefulUsageBackendFake } from "./usage/usageBackendFake";
import { useUsageData } from "./useUsageData";

const eventHandlers = new Map<string, Set<(event: { payload: unknown }) => void>>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((eventName: string, handler: (event: { payload: unknown }) => void) => {
    let set = eventHandlers.get(eventName);
    if (!set) {
      set = new Set();
      eventHandlers.set(eventName, set);
    }
    set.add(handler);
    return Promise.resolve(() => {
      set?.delete(handler);
    });
  }),
}));

function emitTauriEvent(eventName: string, payload: unknown = null) {
  const handlers = eventHandlers.get(eventName);
  if (!handlers) {
    return;
  }
  for (const handler of handlers) {
    handler({ payload });
  }
}

async function flushAsync() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("useUsageData hook seam", () => {
  beforeEach(() => {
    eventHandlers.clear();
    window.localStorage.clear();
    window.history.replaceState(null, "", "#overview");
  });

  afterEach(() => {
    vi.useRealTimers();
    eventHandlers.clear();
    window.localStorage.clear();
    window.history.replaceState(null, "", "#overview");
  });

  it("pings, loads overview bundle, runs startup ingest, and never pulls Cursor account on startup", async () => {
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));

    await flushAsync();

    expect(result.current.connected).toBe(true);
    expect(backend.count("ping")).toBe(1);
    expect(backend.count("ingest")).toBe(1);
    expect(backend.count("getOverviewBundle")).toBeGreaterThanOrEqual(1);
    expect(backend.count("refreshCursorAccountUsage")).toBe(0);
    expect(result.current.overview?.total_tokens).toBe(1_500_000);
    expect(result.current.overview?.cost).toBeCloseTo(2.5, 6);
  });

  it("preserves ADR-0006 independent 10-minute localStorage Cursor auto-refresh timer", async () => {
    vi.useFakeTimers();
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();

    expect(result.current.cursorAccountAutoRefresh).toBe(false);
    expect(window.localStorage.getItem(CURSOR_ACCOUNT_AUTO_REFRESH_STORAGE_KEY)).toBe("off");
    expect(window.localStorage.getItem(AUTO_REFRESH_STORAGE_KEY)).toBe("off");

    backend.resetCounts();
    backend.refreshedCursorEvents = [
      { occurred_at: "2026-08-16T15:00:00.000Z", model: "gpt-5", tokens: 600_000 },
    ];

    // Turning on Cursor auto-refresh triggers an immediate pull (ADR-0006)
    act(() => {
      result.current.setCursorAccountAutoRefresh(true);
    });
    await flushAsync();

    expect(window.localStorage.getItem(CURSOR_ACCOUNT_AUTO_REFRESH_STORAGE_KEY)).toBe("on");
    expect(backend.count("refreshCursorAccountUsage")).toBe(1);
    expect(backend.count("ingest")).toBe(0);
    expect(result.current.cursorAccountUsage?.total_tokens).toBe(600_000);

    // Advance 10 minutes: triggers periodic Cursor pull without running local ingest
    await act(async () => {
      await vi.advanceTimersByTimeAsync(CURSOR_ACCOUNT_AUTO_REFRESH_MINUTES * 60_000);
    });
    expect(backend.count("refreshCursorAccountUsage")).toBe(2);
    expect(backend.count("ingest")).toBe(0);

    // Turning off stops further timer ticks
    act(() => {
      result.current.setCursorAccountAutoRefresh(false);
    });
    expect(window.localStorage.getItem(CURSOR_ACCOUNT_AUTO_REFRESH_STORAGE_KEY)).toBe("off");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(CURSOR_ACCOUNT_AUTO_REFRESH_MINUTES * 60_000);
    });
    expect(backend.count("refreshCursorAccountUsage")).toBe(2);
  });

  it("propagates savePrices, LiteLLM snapshot invalidation, Cursor clear, and backup restore through React state without disk ingest", async () => {
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();
    backend.resetCounts();

    // 1. Save user price from Settings -> Overview immediately reflects new cost
    act(() => {
      result.current.navigate("settings");
    });
    await flushAsync();

    act(() => {
      result.current.setPrices({
        prices: [
          {
            model: "claude-opus-4",
            provider: null,
            input: 8 / 1_000_000,
            output: 0,
            cache_read: 0,
            cache_creation: 0,
            origin: "user",
          },
        ],
      });
    });
    await act(async () => {
      await result.current.savePrices();
    });
    expect(backend.count("ingest")).toBe(0);
    expect(result.current.budgetStatus?.month_to_date_cost).toBeCloseTo(8.5, 6);

    act(() => {
      result.current.navigate("overview");
    });
    await flushAsync();
    expect(result.current.overview?.cost).toBeCloseTo(8.5, 6);

    // 2. LiteLLM snapshot refresh invalidates pricing without ingest
    backend.applySnapshotPrices([
      {
        model: "gpt-5",
        provider: null,
        input: 4 / 1_000_000,
        output: 0,
        cache_read: 0,
        cache_creation: 0,
        origin: "snapshot",
      },
    ]);
    await act(async () => {
      await result.current.invalidatePricing();
    });
    expect(backend.count("ingest")).toBe(0);
    expect(result.current.overview?.cost).toBeCloseTo(10.0, 6);

    // 3. Clearing Cursor account cache immediately removes ghosts
    const cursorRevBefore = result.current.cursorAccountRevision;
    await act(async () => {
      await result.current.clearCursorAccountUsage();
    });
    expect(result.current.cursorAccountRevision).toBe(cursorRevBefore + 1);
    expect(result.current.cursorAccountUsage?.event_count).toBe(0);
    expect(result.current.projects.some((p) => p.name === "Cursor（账号用量）")).toBe(false);

    // 4. Backup restore reloads all restored state without ingest
    const restoreRevBefore = result.current.restoreRevision;
    backend.applyBackupSnapshot({
      ...backend.state,
      records: [
        {
          occurred_at: "2026-07-10T10:00:00.000Z",
          source: "codex",
          model: "gpt-5",
          provider: "openai",
          project: "/restored",
          session_id: "s-restored",
          tokens: 1_000_000,
        },
      ],
      budget: { monthly_usd: 77 },
    });
    await act(async () => {
      await result.current.reloadAfterRestore();
    });
    expect(backend.count("ingest")).toBe(0);
    expect(result.current.restoreRevision).toBe(restoreRevBefore + 1);
    expect(result.current.budgetStatus?.monthly_budget).toBe(77);
    expect(result.current.overview?.total_tokens).toBe(1_000_000);
  });

  it("navigates to settings anchors and dispatches hashchange when already on settings", async () => {
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();

    act(() => {
      result.current.openBudgetSettings();
    });
    await flushAsync();
    expect(result.current.view).toBe("settings");
    expect(window.location.hash).toBe("#settings-budget");

    const hashEvents: string[] = [];
    const onHashChange = () => hashEvents.push(window.location.hash);
    window.addEventListener("hashchange", onHashChange);
    try {
      act(() => {
        result.current.openOfficialQuotaSettings();
      });
      await flushAsync();
      expect(window.location.hash).toBe("#settings-official-quota");
      expect(hashEvents).toEqual(["#settings-official-quota"]);

      act(() => {
        result.current.openSettingsAnchor("#settings-scan-paths");
      });
      await flushAsync();
      expect(window.location.hash).toBe("#settings-scan-paths");
      expect(hashEvents).toEqual(["#settings-official-quota", "#settings-scan-paths"]);
    } finally {
      window.removeEventListener("hashchange", onHashChange);
    }
  });

  it("syncs location hash and remount keys for cold-start and hot-wake tray navigation", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.pendingTrayNavigation = { kind: "work_timeline", day: "2026-08-18" };
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));

    await flushAsync();

    expect(result.current.view).toBe("worktime");
    expect(result.current.worktimeDay).toBe("2026-08-18");
    expect(result.current.worktimeNavigationKey).toBe(1);
    expect(window.location.hash).toBe("#worktime/2026-08-18");

    // Hot wake to a specific conversation detail
    backend.pendingTrayNavigation = {
      kind: "conversation_detail",
      source: "claude",
      session_id: "s-hot",
    };
    act(() => {
      emitTauriEvent("tray-navigate");
    });
    await flushAsync();

    expect(result.current.view).toBe("conversations");
    expect(result.current.conversationFocus).toEqual({
      source: "claude",
      session_id: "s-hot",
    });
    expect(window.location.hash).toBe("#conversations/claude/s-hot");

    // Hot wake to catalog fallback resets already-mounted Conversations
    const resetBefore = result.current.conversationsResetKey;
    backend.pendingTrayNavigation = { kind: "conversation_catalog" };
    act(() => {
      emitTauriEvent("tray-navigate");
    });
    await flushAsync();

    expect(result.current.view).toBe("conversations");
    expect(result.current.conversationFocus).toBeNull();
    expect(result.current.conversationsResetKey).toBe(resetBefore + 1);
    expect(window.location.hash).toBe("#conversations");

    // Duplicate event without a new pending target is a no-op
    act(() => {
      emitTauriEvent("tray-navigate");
    });
    await flushAsync();
    expect(result.current.conversationsResetKey).toBe(resetBefore + 1);

    // Hot wake back to today's worktime bumps worktimeNavigationKey and updates hash
    backend.pendingTrayNavigation = { kind: "work_timeline", day: "2026-08-19" };
    act(() => {
      emitTauriEvent("tray-navigate");
    });
    await flushAsync();

    expect(result.current.view).toBe("worktime");
    expect(result.current.worktimeDay).toBe("2026-08-19");
    expect(result.current.worktimeNavigationKey).toBe(2);
    expect(window.location.hash).toBe("#worktime/2026-08-19");
  });

  it("applies saved filter presets atomically and falls back to overview from non-filter views", async () => {
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();
    backend.resetCounts();

    const preset = {
      id: "preset-1",
      name: "昨日 Claude",
      preset: "yesterday" as const,
      projects: ["/app"],
      sources: ["claude"],
      models: ["claude-opus-4"],
      providers: ["anthropic"],
    };

    act(() => {
      result.current.applyFilterPreset(preset, new Date(2026, 7, 17, 10, 0, 0));
    });
    await flushAsync();

    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(result.current.preset).toBe("yesterday");
    expect(result.current.filter.from).toBe(new Date(2026, 7, 16, 0, 0, 0, 0).toISOString());
    expect(result.current.filter.to).toBe(new Date(2026, 7, 16, 23, 59, 59, 999).toISOString());
    expect(result.current.filter.projects).toEqual(["/app"]);
    expect(result.current.filter.sources).toEqual(["claude"]);

    // Navigate to settings (non-shared-filter view), then invoke applyFilterPreset
    act(() => {
      result.current.navigate("settings");
    });
    await flushAsync();
    expect(result.current.view).toBe("settings");
    backend.resetCounts();

    const customPreset = {
      id: "preset-2",
      name: "自定义八月",
      preset: "custom" as const,
      customFrom: "2026-08-01",
      customTo: "2026-08-05",
      projects: [],
      sources: ["codex"],
      models: [],
      providers: [],
    };
    act(() => {
      result.current.applyFilterPreset(customPreset);
    });
    await flushAsync();

    expect(result.current.view).toBe("overview");
    expect(window.location.hash).toBe("#overview");
    expect(result.current.preset).toBe("custom");
    expect(result.current.filter.from).toBe(new Date(2026, 7, 1, 0, 0, 0, 0).toISOString());
    expect(result.current.filter.to).toBe(new Date(2026, 7, 5, 23, 59, 59, 999).toISOString());
    expect(result.current.filter.sources).toEqual(["codex"]);
    expect(result.current.filter.projects).toEqual([]);
    expect(backend.count("getOverviewBundle")).toBe(1);
  });

  it("handles rolling last:Nh presets and view-scoped lent filters that reset when leaving the view", async () => {
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();
    backend.resetCounts();

    // Rolling last:24h computes exact 24-hour ISO bounds
    act(() => {
      result.current.applyPreset("last:24h");
    });
    await flushAsync();
    expect(result.current.preset).toBe("last:24h");
    expect(
      Date.parse(result.current.filter.to!) - Date.parse(result.current.filter.from!),
    ).toBe(24 * 3600 * 1000);

    // Explicit source filter persists across views while lent model filter auto-resets on navigate
    act(() => {
      result.current.applyExplicitDimension("source", ["claude"]);
    });
    await flushAsync();
    act(() => {
      result.current.applyLentFilter({ models: ["claude-opus-4"] }, { origin: "chart" });
    });
    await flushAsync();
    expect(result.current.lentFilter?.patch.models).toEqual(["claude-opus-4"]);
    expect(result.current.filter.models).toEqual(["claude-opus-4"]);
    expect(result.current.filter.sources).toEqual(["claude"]);

    act(() => {
      result.current.navigate("model");
    });
    await flushAsync();
    expect(result.current.lentFilter).toBeNull();
    expect(result.current.filter.models).toEqual([]);
    expect(result.current.filter.sources).toEqual(["claude"]);
    expect(result.current.preset).toBe("last:24h");
  });

  it("delays catalog sync progress card by 700ms and displays EWMA byte-rate ETA when remaining > 3s", async () => {
    vi.useFakeTimers();
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();
    const settledStatus = result.current.status;

    // 1. 快于 700ms 的目录同步不闪烁进度卡片
    act(() => {
      emitTauriEvent("conversation-catalog-progress", {
        done: 0,
        total: 39,
        source: "codex",
        finished: false,
        issue_count: 0,
        bytes_done: 0,
        bytes_total: 10_000,
      });
    });
    expect(result.current.catalogSyncing).toBe(false);
    expect(result.current.status).toBe(settledStatus);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    act(() => {
      emitTauriEvent("conversation-catalog-progress", {
        done: 39,
        total: 39,
        source: null,
        finished: true,
        issue_count: 0,
        bytes_done: 10_000,
        bytes_total: 10_000,
      });
    });
    expect(result.current.catalogSyncing).toBe(false);
    expect(result.current.status).toBe(settledStatus);

    // 2. 超过 700ms 的批量目录同步展示进度与 EWMA ETA（剩余 > 3s）
    act(() => {
      emitTauriEvent("conversation-catalog-progress", {
        done: 0,
        total: 39,
        source: "codex",
        finished: false,
        issue_count: 0,
        bytes_done: 0,
        bytes_total: 100_000,
      });
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(700);
    });
    expect(result.current.catalogSyncing).toBe(true);
    expect(result.current.status).toBe("对话目录同步中 0/39");

    await act(async () => {
      await vi.advanceTimersByTimeAsync(1_000);
    });
    act(() => {
      emitTauriEvent("conversation-catalog-progress", {
        done: 5,
        total: 39,
        source: "claude",
        finished: false,
        issue_count: 0,
        bytes_done: 10_000,
        bytes_total: 100_000,
      });
    });
    expect(result.current.catalogSyncing).toBe(true);
    expect(result.current.status).toContain("对话目录同步中 5/39");
    expect(result.current.status).toContain("预计剩余");

    act(() => {
      emitTauriEvent("conversation-catalog-progress", {
        done: 39,
        total: 39,
        source: null,
        finished: true,
        issue_count: 0,
        bytes_done: 100_000,
        bytes_total: 100_000,
      });
    });
    expect(result.current.catalogSyncing).toBe(false);
    expect(result.current.status).toBe(settledStatus);
  });

  it("reclaims transient derived caches when hidden or idle and rebuilds transparently when reopened", async () => {
    vi.useFakeTimers();
    const backend = new StatefulUsageBackendFake();
    const { result } = renderHook(() => useUsageData({ backend, initialPreset: "all" }));
    await flushAsync();

    // 预热离屏视图与 Cursor 会话详情缓存
    act(() => {
      result.current.navigate("application");
    });
    await flushAsync();
    act(() => {
      result.current.navigate("overview");
    });
    await flushAsync();
    setCachedCursorSessionDetail("/tmp/cursor-session.jsonl", {
      session_id: "s-1",
      source_file: "/tmp/cursor-session.jsonl",
      project: "/app",
      turns: [],
      touched_files: [],
      tool_breakdown: [],
      models: [],
    } as unknown as Parameters<typeof setCachedCursorSessionDetail>[1]);
    expect(result.current.overview?.total_tokens).toBe(1_500_000);
    expect(result.current.applicationAnalytics).not.toBeNull();
    backend.resetCounts();

    // 1. 窗口可见但长期闲置：释放离屏派生缓存 + 详情缓存 + 通知 Rust 回收，但不清空当前视图
    await act(async () => {
      await vi.advanceTimersByTimeAsync(IDLE_RECLAIM_DELAY_MS);
    });
    expect(getCachedCursorSessionDetail("/tmp/cursor-session.jsonl")).toBeUndefined();
    expect(result.current.applicationAnalytics).toBeNull();
    expect(result.current.overview?.total_tokens).toBe(1_500_000);
    expect(backend.count("reclaimIdleMemory")).toBe(1);

    // 2. 窗口隐藏超过阈值：释放包含当前视图在内的瞬态派生缓存
    let hidden = true;
    const visibilitySpy = vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
    try {
      act(() => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(HIDDEN_RECLAIM_DELAY_MS - 100);
      });
      expect(result.current.overview?.total_tokens).toBe(1_500_000);

      await act(async () => {
        await vi.advanceTimersByTimeAsync(100);
      });
      expect(result.current.overview).toBeNull();
      expect(backend.count("reclaimIdleMemory")).toBe(2);

      // 3. 重新显示窗口：自动按需重建当前视图，功能与数据完全正常
      hidden = false;
      act(() => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await flushAsync();
      expect(backend.count("getOverviewBundle")).toBe(1);
      expect(result.current.overview?.total_tokens).toBe(1_500_000);
    } finally {
      visibilitySpy.mockRestore();
    }
  });
});
