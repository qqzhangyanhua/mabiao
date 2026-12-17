import { describe, expect, it, vi } from "vitest";
import {
  defaultOverviewLayout,
  OVERVIEW_LAYOUT_STORAGE_KEY,
  setModuleVisible,
  writeOverviewLayout,
} from "../../lib/overviewLayout";
import type { UsageBackend } from "./usageBackend";
import { makeDefaultFakeSnapshot, StatefulUsageBackendFake } from "./usageBackendFake";
import {
  emptyViewScope,
  filtersEqual,
  initialViewScopes,
  syncSharedFilters,
  UsageViewController,
} from "./usageViewController";

function makeMemoryStorage(initial: Record<string, string> = {}): Storage {
  const store = new Map<string, string>(Object.entries(initial));
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key) {
      return store.get(key) ?? null;
    },
    key(index) {
      return [...store.keys()][index] ?? null;
    },
    removeItem(key) {
      store.delete(key);
    },
    setItem(key, value) {
      store.set(key, value);
    },
  };
}

function makeController(
  backend = new StatefulUsageBackendFake(),
  initialView:
    | "overview"
    | "settings"
    | "trend"
    | "model"
    | "project"
    | "provider"
    | "application"
    | "cursor"
    | "cursor-sessions"
    | "conversations" = "overview",
  storage: Storage | null = makeMemoryStorage(),
) {
  return new UsageViewController({
    backend,
    initialView,
    initialPreset: "all",
    storage,
  });
}

describe("UsageViewController — overview bundle, warming, and loading", () => {
  it("loads overview via coarse getOverviewBundle while official quota refreshes non-blockingly", async () => {
    const backend = new StatefulUsageBackendFake();
    const quotaRefreshGate = backend.gateNext("refreshOfficialQuota");
    backend.refreshedOfficialQuota = {
      ...backend.state.officialQuota,
      rows: [
        {
          ...backend.state.officialQuota.rows[0],
          plan: "Max",
        },
      ],
    };

    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    const snap = controller.getSnapshot();
    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(backend.count("getTrend")).toBe(0);
    expect(backend.count("getBreakdown")).toBe(0);
    expect(backend.count("getBudgetStatus")).toBe(0);
    expect(snap.loading).toBe(false);
    expect(snap.viewHasData).toBe(true);
    expect(snap.overview?.total_tokens).toBe(1_500_000);
    expect(snap.overview?.cost).toBeCloseTo(2.5, 6);
    expect(snap.models.map((m) => m.name)).toEqual(["claude-opus-4", "gpt-5"]);
    expect(snap.projects.some((p) => p.name === "Cursor（账号用量）")).toBe(true);
    expect(snap.budgetStatus?.monthly_budget).toBe(100);
    expect(snap.officialQuota?.rows[0]?.plan).toBe("Pro");
    expect(snap.options.sources).toEqual(["claude", "codex"]);

    // Non-blocking official quota refresh lands after refreshActiveView already resolved
    quotaRefreshGate.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(controller.getSnapshot().officialQuota?.rows[0]?.plan).toBe("Max");
  });

  it("lands overview cleanly even when non-blocking official quota refresh fails", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.failMethod.refreshOfficialQuota = new Error("offline");

    const controller = makeController(backend, "overview");
    await expect(controller.refreshActiveView()).resolves.toBeUndefined();

    const snap = controller.getSnapshot();
    expect(snap.overview?.total_tokens).toBe(1_500_000);
    expect(snap.officialQuota?.rows[0]?.plan).toBe("Pro");
    expect(snap.officialQuotaError).toBeNull();
    expect(snap.loading).toBe(false);
  });

  it("captures initial getOfficialQuota failure without blocking overview and supports retryOfficialQuotaLoad", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.failMethod.getOfficialQuota = new Error("quota db locked");

    const controller = makeController(backend, "overview");
    await expect(controller.refreshActiveView()).resolves.toBeUndefined();

    const failed = controller.getSnapshot();
    expect(failed.viewHasData).toBe(true);
    expect(failed.overview?.total_tokens).toBe(1_500_000);
    expect(failed.officialQuota).toBeNull();
    expect(failed.officialQuotaError).toContain("quota db locked");

    backend.failMethod.getOfficialQuota = undefined;
    await controller.retryOfficialQuotaLoad();

    const recovered = controller.getSnapshot();
    expect(recovered.officialQuotaError).toBeNull();
    expect(recovered.officialQuota?.rows[0]?.plan).toBe("Pro");
  });

  it("warms trend, model, and project views from overview without re-fetching on navigation", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    backend.resetCounts();

    await controller.navigate("trend");
    await controller.navigate("model");
    await controller.navigate("project");
    expect(backend.count("getTrend")).toBe(0);
    expect(backend.count("getBreakdown")).toBe(0);
    expect(controller.getSnapshot().breakdown.map((p) => p.name)).toContain("/app");

    // Provider was not warmed by overview, so navigating to it fetches provider analytics only
    await controller.navigate("provider");
    expect(backend.count("getProviderAnalytics")).toBe(1);
    expect(
      controller.getSnapshot().providerAnalytics?.by_provider.map((p) => p.provider),
    ).toEqual(["anthropic", "openai"]);

    // Changing grain on provider view refreshes provider analytics
    backend.resetCounts();
    await controller.setGrain("week");
    expect(backend.count("getProviderAnalytics")).toBe(1);
  });

  it("uses independent loading flags for cursor and cursor-sessions and never enables global loading on local views", async () => {
    const backend = new StatefulUsageBackendFake();
    const codeGate = backend.gateNext("getCodeVolume");
    const controller = makeController(backend, "cursor");
    const seenLoading: boolean[] = [];
    const seenCodeLoading: boolean[] = [];
    controller.subscribe(() => {
      const s = controller.getSnapshot();
      seenLoading.push(s.loading);
      seenCodeLoading.push(s.codeVolumeLoading);
    });

    const pending = controller.refreshActiveView();
    expect(controller.getSnapshot().codeVolumeLoading).toBe(true);
    codeGate.resolve();
    await pending;

    expect(seenLoading).not.toContain(true);
    expect(controller.getSnapshot().codeVolumeLoading).toBe(false);
    expect(controller.getSnapshot().codeVolume?.total_cost).toBeCloseTo(2.5, 6);
  });
});

describe("UsageViewController — pricing, LiteLLM snapshot, and budget invalidation", () => {
  it("invalidates pricing-dependent views on savePrices and re-queries SQLite without disk ingest", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(controller.getSnapshot().overview?.cost).toBeCloseTo(2.5, 6);

    await controller.navigate("provider");
    expect(
      controller
        .getSnapshot()
        .providerAnalytics?.by_provider.find((r) => r.provider === "anthropic")?.cost,
    ).toBeCloseTo(2.0, 6);

    await controller.navigate("settings");
    expect(controller.getSnapshot().budgetStatus?.month_to_date_cost).toBeCloseTo(2.5, 6);
    const revBefore = controller.getSnapshot().pricingRevision;
    backend.resetCounts();

    await controller.savePrices({
      prices: [
        {
          model: "claude-opus-4",
          provider: null,
          input: 10 / 1_000_000,
          output: 0,
          cache_read: 0,
          cache_creation: 0,
          origin: "user",
        },
      ],
    });

    expect(backend.count("ingest")).toBe(0);
    expect(backend.count("getFilterOptions")).toBe(0);
    expect(controller.getSnapshot().pricingRevision).toBe(revBefore + 1);
    expect(controller.getSnapshot().status).toBe("单价已保存");
    expect(controller.getSnapshot().budgetStatus?.month_to_date_cost).toBeCloseTo(10.5, 6);

    // Navigating back to overview, model, project, provider, cursor immediately reflects updated costs
    await controller.navigate("overview");
    expect(controller.getSnapshot().overview?.cost).toBeCloseTo(10.5, 6);
    expect(controller.getSnapshot().models.find((m) => m.name === "claude-opus-4")?.cost).toBeCloseTo(
      10.0,
      6,
    );

    await controller.navigate("provider");
    expect(
      controller
        .getSnapshot()
        .providerAnalytics?.by_provider.find((r) => r.provider === "anthropic")?.cost,
    ).toBeCloseTo(10.0, 6);

    await controller.navigate("cursor");
    expect(controller.getSnapshot().codeVolume?.total_cost).toBeCloseTo(10.5, 6);
    expect(backend.count("ingest")).toBe(0);
  });

  it("refreshes costs from SQLite after LiteLLM snapshot change without triggering disk ingest", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(controller.getSnapshot().overview?.cost).toBeCloseTo(2.5, 6);

    await controller.navigate("settings");
    const revBefore = controller.getSnapshot().pricingRevision;
    backend.resetCounts();

    // Simulate LiteLLM snapshot updating gpt-5 fallback price from $1/M to $6/M
    backend.applySnapshotPrices([
      {
        model: "gpt-5",
        provider: null,
        input: 6 / 1_000_000,
        output: 0,
        cache_read: 0,
        cache_creation: 0,
        origin: "snapshot",
      },
    ]);
    await controller.invalidatePricing();

    expect(backend.count("ingest")).toBe(0);
    expect(controller.getSnapshot().pricingRevision).toBe(revBefore + 1);
    expect(controller.getSnapshot().budgetStatus?.month_to_date_cost).toBeCloseTo(5.0, 6);

    await controller.navigate("overview");
    expect(controller.getSnapshot().overview?.cost).toBeCloseTo(5.0, 6);
    expect(controller.getSnapshot().models.find((m) => m.name === "gpt-5")?.cost).toBeCloseTo(3.0, 6);
    expect(backend.count("ingest")).toBe(0);
  });

  it("updates budgetStatus and invalidates overview on saveBudget without disk ingest", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(controller.getSnapshot().budgetStatus?.monthly_budget).toBe(100);

    await controller.navigate("settings");
    backend.resetCounts();

    await controller.saveBudget({ monthly_usd: 25 });
    expect(backend.count("ingest")).toBe(0);
    expect(controller.getSnapshot().savingBudget).toBe(false);
    expect(controller.getSnapshot().budgetStatus?.monthly_budget).toBe(25);
    expect(controller.getSnapshot().budgetStatus?.percent_used).toBeCloseTo(10, 6);
    expect(controller.getSnapshot().status).toBe("预算设置已保存");

    await controller.navigate("overview");
    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(controller.getSnapshot().budgetStatus?.monthly_budget).toBe(25);
  });
});

describe("UsageViewController — dedicated backup restore reload", () => {
  it("reloads restored SQLite data, options, prices, budget, diagnostics, and official quota without disk ingest", async () => {
    const backend = new StatefulUsageBackendFake();
    let clearedDetailCache = 0;
    const controller = new UsageViewController({
      backend,
      initialView: "overview",
      initialPreset: "all",
      onClearSessionDetailCache: () => {
        clearedDetailCache += 1;
      },
    });
    await controller.refreshActiveView();
    await controller.navigate("settings");
    const before = controller.getSnapshot();
    backend.resetCounts();

    backend.applyBackupSnapshot({
      records: [
        {
          occurred_at: "2026-07-01T08:00:00.000Z",
          source: "gemini",
          model: "gemini-2.5-pro",
          provider: "google",
          project: "/restored-repo",
          session_id: "restored-1",
          tokens: 400_000,
        },
      ],
      userPrices: [
        {
          model: "gemini-2.5-pro",
          provider: null,
          input: 5 / 1_000_000,
          output: 0,
          cache_read: 0,
          cache_creation: 0,
          origin: "user",
        },
      ],
      snapshotPrices: [],
      budget: { monthly_usd: 42 },
      cursorEvents: [],
      cursorAsOf: null,
      diagnostics: [
        {
          source: "gemini",
          application: "Gemini CLI",
          detected: true,
          root_path: "/restored/.gemini/tmp",
          cached_files: 2,
          record_count: 1,
          total_tokens: 400_000,
          coverage: "2026-07-01",
          archived_record_count: 0,
        },
      ],
      officialQuota: {
        rows: [
          {
            provider: "codex",
            application: "Codex CLI",
            windows: [],
            freshness: "official",
            captured_at: "2026-07-01T09:00:00.000Z",
            error: null,
            todo: null,
            plan: "Plus",
          },
        ],
        alerts_enabled: false,
        stale_after_minutes: 30,
        undetected: [],
        hidden_providers: ["claude"],
      },
      conversationIssues: [{ source: "gemini", path: "/restored/bad.json", message: "corrupt" }],
    });

    await controller.reloadAfterRestore();

    const after = controller.getSnapshot();
    expect(backend.count("ingest")).toBe(0);
    expect(clearedDetailCache).toBe(1);
    expect(after.restoreRevision).toBe(before.restoreRevision + 1);
    expect(after.sessionsRevision).toBe(before.sessionsRevision + 1);
    expect(after.pricingRevision).toBe(before.pricingRevision + 1);
    expect(after.cursorAccountRevision).toBe(before.cursorAccountRevision + 1);
    expect(after.options.sources).toEqual(["gemini"]);
    expect(after.prices.prices[0]?.model).toBe("gemini-2.5-pro");
    expect(after.budgetStatus?.monthly_budget).toBe(42);
    expect(after.budgetStatus?.month_to_date_cost).toBeCloseTo(2.0, 6);
    expect(after.diagnostics[0]?.source).toBe("gemini");
    expect(after.officialQuota?.hidden_providers).toEqual(["claude"]);
    expect(after.conversationIssues).toHaveLength(1);
    expect(after.cursorAccountUsage?.event_count).toBe(0);

    // Navigating back to overview loads restored SQLite usage data (no stale pre-restore cache)
    await controller.navigate("overview");
    expect(controller.getSnapshot().overview?.total_tokens).toBe(400_000);
    expect(controller.getSnapshot().overview?.cost).toBeCloseTo(2.0, 6);
    expect(controller.getSnapshot().projects.map((p) => p.name)).toEqual(["/restored-repo"]);
    expect(backend.count("ingest")).toBe(0);
  });
});

describe("UsageViewController — Cursor Account clear and generation-guarded refresh", () => {
  it("evicts Cursor account ghosts across overview, trend, application, project, and cursor on clear", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(controller.getSnapshot().cursorAccountUsage?.event_count).toBe(1);
    expect(controller.getSnapshot().billingWindows?.weekly.some((w) => w.source === "cursor")).toBe(
      true,
    );
    expect(controller.getSnapshot().projects.some((p) => p.name === "Cursor（账号用量）")).toBe(true);

    await controller.navigate("application");
    expect(
      controller.getSnapshot().applicationAnalytics?.by_application.some((r) => r.source === "cursor"),
    ).toBe(true);

    await controller.navigate("settings");
    const revBefore = controller.getSnapshot().cursorAccountRevision;
    backend.resetCounts();

    await controller.clearCursorAccountUsage();

    const rightAfterClear = controller.getSnapshot();
    expect(rightAfterClear.cursorAccountRevision).toBe(revBefore + 1);
    expect(rightAfterClear.cursorAccountUsage?.event_count).toBe(0);
    expect(rightAfterClear.billingWindows).toBeNull();
    expect(rightAfterClear.trend).toEqual([]);
    expect(rightAfterClear.applicationAnalytics).toBeNull();
    expect(rightAfterClear.projects).toEqual([]);
    expect(backend.count("ingest")).toBe(0);

    await controller.navigate("overview");
    expect(controller.getSnapshot().cursorAccountUsage?.event_count).toBe(0);
    expect(controller.getSnapshot().billingWindows?.weekly.some((w) => w.source === "cursor")).toBe(
      false,
    );
    expect(controller.getSnapshot().projects.some((p) => p.name === "Cursor（账号用量）")).toBe(
      false,
    );

    await controller.navigate("application");
    expect(
      controller.getSnapshot().applicationAnalytics?.by_application.some((r) => r.source === "cursor"),
    ).toBe(false);
  });

  it("reloads using the newer filter when a slow background Cursor refresh completes mid-filter-change", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    // Start slow background Cursor refresh (e.g. 10-min auto-refresh)
    const refreshGate = backend.gateNext("refreshCursorAccountUsage");
    backend.refreshedCursorEvents = [
      { occurred_at: "2026-08-16T15:00:00.000Z", model: "claude-opus-4", tokens: 900_000 },
    ];
    const backgroundRefresh = controller.refreshCursorAccount();

    // User narrows filter to model = claude-opus-4 while Cursor network pull is in flight
    await controller.applyFilter({
      ...controller.getSnapshot().filter,
      models: ["claude-opus-4"],
    });
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_000_000);
    expect(controller.getSnapshot().cursorAccountUsage?.total_tokens).toBe(0);

    // Background Cursor refresh finishes; overview reloads WITH models=["claude-opus-4"] intact
    refreshGate.resolve();
    await backgroundRefresh;

    const snap = controller.getSnapshot();
    expect(snap.filter.models).toEqual(["claude-opus-4"]);
    expect(snap.overview?.total_tokens).toBe(1_000_000);
    expect(snap.cursorAccountUsage?.total_tokens).toBe(900_000);
  });

  it("drops a stale post-Cursor-refresh overview reload when the user changes filters before SQLite finishes", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    backend.refreshedCursorEvents = [
      { occurred_at: "2026-08-16T15:00:00.000Z", model: "gpt-5", tokens: 700_000 },
    ];
    const staleBundleGate = backend.gateNext("getOverviewBundle");
    const cursorRefresh = controller.refreshCursorAccount();
    await new Promise((resolve) => setTimeout(resolve, 0));

    // User switches filter to claude-opus-4 while Cursor's overview reload is still pending
    await controller.applyFilter({
      ...controller.getSnapshot().filter,
      models: ["claude-opus-4"],
    });
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_000_000);

    // Now the older Cursor-triggered unfiltered reload finally resolves — must be dropped!
    staleBundleGate.resolve();
    await cursorRefresh;

    expect(controller.getSnapshot().filter.models).toEqual(["claude-opus-4"]);
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_000_000);
    expect(controller.getSnapshot().cursorAccountUsage?.total_tokens).toBe(0);
  });

  it("does not clobber a non-Cursor view during background Cursor refresh and shares single-flight pull", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    const refreshGate = backend.gateNext("refreshCursorAccountUsage");
    backend.refreshedCursorEvents = [
      { occurred_at: "2026-08-16T15:00:00.000Z", model: "gpt-5", tokens: 800_000 },
    ];
    const first = controller.refreshCursorAccount();
    const second = controller.refreshCursorAccount();
    expect(backend.count("refreshCursorAccountUsage")).toBe(1);

    await controller.navigate("model");
    backend.resetCounts();

    refreshGate.resolve();
    await Promise.all([first, second]);

    // Model view was not needlessly re-fetched or clobbered
    expect(backend.count("getBreakdown")).toBe(0);
    expect(backend.count("getOverviewBundle")).toBe(0);

    // Navigating back to overview re-fetches because cursor revision bumped
    await controller.navigate("overview");
    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(controller.getSnapshot().cursorAccountUsage?.total_tokens).toBe(800_000);
  });
});

describe("UsageViewController — grain switches, concurrency, ingest, and range history", () => {
  it("uses targeted getTrend for grain changes on idle overview and keeps overview warm", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    backend.resetCounts();

    await controller.setGrain("month");
    expect(backend.count("getTrend")).toBe(1);
    expect(backend.count("getOverviewBundle")).toBe(0);
    expect(controller.getSnapshot().grain).toBe("month");
    expect(controller.getSnapshot().trend[0]?.bucket).toBe("2026-08");

    // Overview freshness was rebased to grain="month": navigating away and back stays warm
    await controller.navigate("trend");
    await controller.navigate("overview");
    expect(backend.count("getOverviewBundle")).toBe(0);
  });

  it("upgrades grain change to a wide refresh while an overview refresh is in flight", async () => {
    const backend = new StatefulUsageBackendFake();
    const firstQuotaGate = backend.gateNext("getOfficialQuota");
    const controller = makeController(backend, "overview");

    const hanging = controller.refreshActiveView();
    await new Promise((resolve) => setTimeout(resolve, 0));

    // Switch grain while initial wide refresh is still pending
    await controller.setGrain("month");
    expect(backend.count("getOverviewBundle")).toBe(2);
    expect(controller.getSnapshot().trend[0]?.bucket).toBe("2026-08");
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);

    firstQuotaGate.resolve();
    await hanging;

    // Now that the wide refresh completed, the next grain switch is narrow getTrend only
    backend.resetCounts();
    await controller.setGrain("hour");
    expect(backend.count("getTrend")).toBe(1);
    expect(backend.count("getOverviewBundle")).toBe(0);
  });

  it("ignores grain changes on grain-insensitive views without cancelling in-flight queries", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "model");
    const breakdownGate = backend.gateNext("getBreakdown");

    const pending = controller.refreshActiveView();
    await controller.setGrain("week");
    expect(backend.count("getTrend")).toBe(0);

    breakdownGate.resolve();
    await pending;
    expect(controller.getSnapshot().models.map((m) => m.name)).toEqual(["claude-opus-4", "gpt-5"]);
  });

  it("runs ingest single-flight, bumps data epoch & sessionsRevision, and updates active view", async () => {
    const backend = new StatefulUsageBackendFake();
    let detailCleared = 0;
    const controller = new UsageViewController({
      backend,
      initialView: "overview",
      initialPreset: "all",
      onClearSessionDetailCache: () => {
        detailCleared += 1;
      },
    });
    await controller.refreshActiveView();
    const sessionsBefore = controller.getSnapshot().sessionsRevision;

    const ingestGate = backend.gateNext("ingest");
    const usageBackend: UsageBackend = backend;
    const invokeIngest = vi.spyOn(usageBackend, "ingest");
    backend.state.records.push({
      occurred_at: "2026-08-17T08:00:00.000Z",
      source: "pi",
      model: "claude-opus-4",
      provider: "anthropic",
      project: "/new",
      session_id: "sess-3",
      tokens: 250_000,
    });
    backend.failMethod.refreshTray = new Error("tray offline");

    vi.useFakeTimers();
    try {
      const statusBefore = controller.getSnapshot().status;
      const first = controller.runIngest("刷新");
      const second = controller.runIngest("刷新");
      expect(backend.count("ingest")).toBe(1);
      const [publishProgress] = invokeIngest.mock.calls[0];
      // 700ms 阈值前不得闪烁进度卡片或覆盖原状态。
      publishProgress({ source: "grok", done: 2, total: 39, bytes_done: 1_000, bytes_total: 20_000 });
      expect(controller.getSnapshot().ingestProgressVisible).toBe(false);
      expect(controller.getSnapshot().status).toBe(statusBefore);

      // 到达 700ms 后显示进度与按 EWMA 字节速率估算的剩余时长（剩余 > 3s）。
      vi.advanceTimersByTime(700);
      publishProgress({ source: "grok", done: 2, total: 39, bytes_done: 2_000, bytes_total: 22_000 });
      expect(controller.getSnapshot().ingestProgressVisible).toBe(true);
      expect(controller.getSnapshot().status).toContain("刷新中… 3/39 · Grok CLI");
      expect(controller.getSnapshot().status).toContain("预计剩余");

      publishProgress({ source: null, done: 39, total: 39, bytes_done: 22_000, bytes_total: 22_000 });
      expect(controller.getSnapshot().status).toBe("正在更新用量统计…");

      ingestGate.resolve();
      await Promise.all([first, second]);

      expect(detailCleared).toBe(1);
      expect(controller.getSnapshot().sessionsRevision).toBe(sessionsBefore + 1);
      expect(controller.getSnapshot().overview?.total_tokens).toBe(1_750_000);
      expect(controller.getSnapshot().options.sources).toContain("pi");
      expect(controller.getSnapshot().busy).toBe(false);
      expect(controller.getSnapshot().ingestProgressVisible).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not flash ingest progress when refresh completes within 700ms and forwards background flag", async () => {
    vi.useFakeTimers();
    try {
      const backend = new StatefulUsageBackendFake();
      const controller = makeController(backend, "overview");
      await controller.refreshActiveView();
      controller.setStatus("上次完成状态");

      const ingestGate = backend.gateNext("ingest");
      const usageBackend: UsageBackend = backend;
      const invokeIngest = vi.spyOn(usageBackend, "ingest");
      const visibleTransitions: boolean[] = [];
      const unsub = controller.subscribe(() => {
        visibleTransitions.push(controller.getSnapshot().ingestProgressVisible);
      });

      const run = controller.runIngest("定时刷新", { background: true });
      const [publishProgress, options] = invokeIngest.mock.calls[0];
      expect(options).toEqual({ background: true });
      vi.advanceTimersByTime(300);
      publishProgress({ source: "codex", done: 0, total: 39, bytes_done: 500, bytes_total: 1_000 });
      expect(controller.getSnapshot().ingestProgressVisible).toBe(false);
      expect(controller.getSnapshot().status).toBe("上次完成状态");

      ingestGate.resolve();
      await run;
      unsub();

      expect(visibleTransitions.some(Boolean)).toBe(false);
      expect(controller.getSnapshot().busy).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("tracks drill-down range history and pops back cleanly, clearing on applyPreset", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(controller.getSnapshot().canGoBack).toBe(false);

    await controller.drillRange("2026-08-15", "2026-08-15");
    expect(controller.getSnapshot().canGoBack).toBe(true);
    expect(controller.getSnapshot().preset).toBe("custom");
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_000_000);

    await controller.popRange();
    expect(controller.getSnapshot().canGoBack).toBe(false);
    expect(controller.getSnapshot().preset).toBe("all");
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);

    await controller.drillRange("2026-08-15", "2026-08-15");
    expect(controller.getSnapshot().canGoBack).toBe(true);
    await controller.applyPreset("all");
    expect(controller.getSnapshot().canGoBack).toBe(false);
  });

  it("defaults every view scope to the last 7 days and isolates conversation source filters", () => {
    const scope = emptyViewScope();
    expect(scope.preset).toBe("7");
    expect(Date.parse(scope.filter.to!) - Date.parse(scope.filter.from!)).toBe(7 * 24 * 3600 * 1000);

    const scopes = initialViewScopes();
    const updated = syncSharedFilters(
      scopes,
      { ...scopes.overview.filter, sources: ["claude"], models: ["opus"], projects: ["/app"] },
      "7",
      "overview",
    );
    expect(updated.trend.filter.sources).toEqual(["claude"]);
    expect(updated.conversations.filter.sources).toEqual([]);
    expect(updated.conversations.filter.models).toEqual(["opus"]);

    const fromConversations = syncSharedFilters(
      updated,
      { ...updated.conversations.filter, sources: ["cursor_agent"], models: ["gpt-5"] },
      "7",
      "conversations",
    );
    expect(fromConversations.conversations.filter.sources).toEqual(["cursor_agent"]);
    expect(fromConversations.overview.filter.sources).toEqual(["claude"]);
    expect(fromConversations.overview.filter.models).toEqual(["gpt-5"]);
    expect(
      filtersEqual(
        { ...scope.filter, projects: ["/a", "/b"] },
        { ...scope.filter, projects: ["/b", "/a"] },
      ),
    ).toBe(true);
  });

  it("clears Cursor cache in-place when active on overview and cancels in-flight pre-clear queries", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    const preClearGate = backend.gateNext("getOverviewBundle");
    const staleRefresh = controller.refreshActiveView();
    await new Promise((resolve) => setTimeout(resolve, 0));

    await controller.clearCursorAccountUsage();
    expect(controller.getSnapshot().cursorAccountUsage?.event_count).toBe(0);
    expect(controller.getSnapshot().projects.some((p) => p.name === "Cursor（账号用量）")).toBe(
      false,
    );

    // Pre-clear overview refresh resolves late — must NOT restore stale Cursor rows
    preClearGate.resolve();
    await staleRefresh;
    expect(controller.getSnapshot().cursorAccountUsage?.event_count).toBe(0);
  });

  it("runs rebuild and purgeArchived single-flight and clears loading on view refresh errors", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "trend");
    await controller.refreshActiveView();
    const revBefore = controller.getSnapshot().sessionsRevision;

    await controller.runRebuild("claude");
    expect(backend.count("rebuildCache")).toBe(1);
    expect(controller.getSnapshot().rebuilding).toBeNull();
    expect(controller.getSnapshot().sessionsRevision).toBe(revBefore + 1);

    await controller.runPurgeArchived(null);
    expect(backend.count("purgeArchivedRecords")).toBe(1);
    expect(controller.getSnapshot().purging).toBeNull();
    expect(controller.getSnapshot().sessionsRevision).toBe(revBefore + 2);

    backend.failMethod.getTrend = new Error("sqlite busy");
    await expect(controller.refreshActiveView()).rejects.toThrow("sqlite busy");
    expect(controller.getSnapshot().loading).toBe(false);
  });
});

describe("UsageViewController — Official Quota visibility authority and legacy migration", () => {
  it("migrates legacy localStorage officialProviders once when official_quota.json has no hidden_providers and strips the legacy key", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.state.officialQuotaConfig = {
      alerts_enabled: false,
      hidden_providers: [],
      alert_thresholds: [60, 95],
      reset_reminder_hours: 6,
      reset_reminder_max_used_percent: 40,
    };
    backend.state.officialQuota = {
      ...backend.state.officialQuota,
      alerts_enabled: false,
      hidden_providers: [],
    };
    const storage = makeMemoryStorage({
      [OVERVIEW_LAYOUT_STORAGE_KEY]: JSON.stringify({
        modules: { heatmap: false, kpi: true },
        quotaSources: { claude: false },
        officialProviders: {
          claude: false,
          cursor: true,
          grok: false,
          "custom:a3f9c1": false,
        },
      }),
    });

    const controller = makeController(backend, "overview", storage);
    await controller.refreshActiveView();

    expect(backend.count("patchOfficialQuotaConfig")).toBe(1);
    expect(backend.state.officialQuotaConfig).toEqual({
      alerts_enabled: false,
      hidden_providers: ["claude", "grok"],
      alert_thresholds: [60, 95],
      reset_reminder_hours: 6,
      reset_reminder_max_used_percent: 40,
    });
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual(["claude", "grok"]);

    // Legacy officialProviders key is stripped while modules and quotaSources remain intact
    const stored = JSON.parse(
      storage.getItem(OVERVIEW_LAYOUT_STORAGE_KEY) ?? "{}",
    ) as Record<string, unknown>;
    expect("officialProviders" in stored).toBe(false);
    expect(stored.modules).toEqual({ heatmap: false, kpi: true });
    expect(stored.quotaSources).toEqual({ claude: false });

    // Subsequent refreshes never re-patch
    await controller.refreshActiveView();
    expect(backend.count("patchOfficialQuotaConfig")).toBe(1);
  });

  it("does not overwrite persisted official_quota.json hidden_providers when already recorded, and still strips legacy storage", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.state.officialQuotaConfig = {
      ...backend.state.officialQuotaConfig,
      hidden_providers: ["codex"],
    };
    backend.state.officialQuota = {
      ...backend.state.officialQuota,
      hidden_providers: ["codex"],
    };
    const storage = makeMemoryStorage({
      [OVERVIEW_LAYOUT_STORAGE_KEY]: JSON.stringify({
        modules: { heatmap: true },
        quotaSources: { codex: true },
        officialProviders: { claude: false, droid: false },
      }),
    });

    const controller = makeController(backend, "overview", storage);
    await controller.refreshActiveView();

    expect(backend.count("patchOfficialQuotaConfig")).toBe(0);
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual(["codex"]);
    const stored = JSON.parse(
      storage.getItem(OVERVIEW_LAYOUT_STORAGE_KEY) ?? "{}",
    ) as Record<string, unknown>;
    expect("officialProviders" in stored).toBe(false);
    expect(stored.modules).toEqual({ heatmap: true });
  });

  it("preserves restored hidden_providers (non-empty and empty) after backup restore without browser storage overwrite", async () => {
    const backend = new StatefulUsageBackendFake();
    const storage = makeMemoryStorage({
      [OVERVIEW_LAYOUT_STORAGE_KEY]: JSON.stringify({
        modules: { heatmap: false },
        quotaSources: { claude: true },
        officialProviders: { claude: false, codex: false },
      }),
    });
    // Start directly on settings (before officialQuota was loaded/migrated), simulating immediate restore
    const controller = makeController(backend, "settings", storage);

    // 1) Restore a backup whose official_quota.json hides only ["grok"]
    const restoredWithGrok = makeDefaultFakeSnapshot();
    restoredWithGrok.officialQuota = {
      ...restoredWithGrok.officialQuota,
      alerts_enabled: false,
      hidden_providers: ["grok"],
    };
    restoredWithGrok.officialQuotaConfig = {
      ...restoredWithGrok.officialQuotaConfig,
      alerts_enabled: false,
      hidden_providers: ["grok"],
    };
    backend.applyBackupSnapshot(restoredWithGrok);
    await controller.reloadAfterRestore();

    expect(backend.count("patchOfficialQuotaConfig")).toBe(0);
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual(["grok"]);
    expect(
      "officialProviders" in
        (JSON.parse(storage.getItem(OVERVIEW_LAYOUT_STORAGE_KEY) ?? "{}") as Record<
          string,
          unknown
        >),
    ).toBe(false);

    // 2) Restore a backup whose official_quota.json has hidden_providers: [] (all visible)
    const restoredAllVisible = makeDefaultFakeSnapshot();
    restoredAllVisible.officialQuota = {
      ...restoredAllVisible.officialQuota,
      hidden_providers: [],
    };
    restoredAllVisible.officialQuotaConfig = {
      ...restoredAllVisible.officialQuotaConfig,
      hidden_providers: [],
    };
    backend.applyBackupSnapshot(restoredAllVisible);
    await controller.reloadAfterRestore();

    expect(backend.count("patchOfficialQuotaConfig")).toBe(0);
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual([]);

    // Updating overview layout in browser storage never rewrites officialProviders or backend visibility
    Object.defineProperty(globalThis, "localStorage", { configurable: true, value: storage });
    writeOverviewLayout(setModuleVisible(defaultOverviewLayout(), "heatmap", false));
    await controller.navigate("overview");
    expect(backend.count("patchOfficialQuotaConfig")).toBe(0);
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual([]);
  });

  it("patches hidden_providers atomically without clobbering alerts_enabled or alert_thresholds", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.state.officialQuotaConfig = {
      alerts_enabled: false,
      hidden_providers: [],
      alert_thresholds: [75, 95],
      reset_reminder_hours: 18,
      reset_reminder_max_used_percent: 30,
    };
    backend.state.officialQuota = {
      ...backend.state.officialQuota,
      alerts_enabled: false,
      hidden_providers: [],
    };
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    await controller.setHiddenOfficialProviders(["claude", "custom:ignored", "claude", "droid"]);

    expect(backend.count("patchOfficialQuotaConfig")).toBe(1);
    expect(backend.state.officialQuotaConfig).toEqual({
      alerts_enabled: false,
      hidden_providers: ["claude", "droid"],
      alert_thresholds: [75, 95],
      reset_reminder_hours: 18,
      reset_reminder_max_used_percent: 30,
    });
    expect(controller.getSnapshot().officialQuota?.hidden_providers).toEqual(["claude", "droid"]);
    expect(controller.getSnapshot().officialQuota?.alerts_enabled).toBe(false);
  });
});

describe("UsageViewController — calendar range presets and strict previous-period comparison", () => {
  it("compares last_month strictly against the prior full calendar month without ms-span drift", async () => {
    const snapshot = makeDefaultFakeSnapshot();
    snapshot.records = [
      // Jan 30 (would leak into a naive 31-day ms subtraction from March 1..31!)
      {
        occurred_at: new Date(2026, 0, 30, 12, 0, 0).toISOString(),
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/work/app",
        session_id: "s-jan",
        tokens: 9_000,
      },
      // Feb 15 (strict previous calendar month for March 2026)
      {
        occurred_at: new Date(2026, 1, 15, 12, 0, 0).toISOString(),
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/work/app",
        session_id: "s-feb",
        tokens: 2_000,
      },
      // Mar 15 (last_month = March 2026)
      {
        occurred_at: new Date(2026, 2, 15, 12, 0, 0).toISOString(),
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/work/app",
        session_id: "s-mar",
        tokens: 5_000,
      },
    ];
    const backend = new StatefulUsageBackendFake(snapshot);
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    await controller.applyPreset("last_month", {
      from: new Date(2026, 2, 1, 0, 0, 0, 0).toISOString(),
      to: new Date(2026, 2, 31, 23, 59, 59, 999).toISOString(),
    });

    const snap = controller.getSnapshot();
    expect(snap.preset).toBe("last_month");
    expect(snap.overview?.total_tokens).toBe(5_000);
    expect(snap.previous?.total_tokens).toBe(2_000);
  });
});

describe("UsageViewController — tray navigation consumption", () => {
  it("consumes pending work_timeline target once on cold start without fetching overview and never re-jumps", async () => {
    const backend = new StatefulUsageBackendFake();
    backend.pendingTrayNavigation = { kind: "work_timeline", day: "2026-08-18" };
    const hashes: string[] = [];
    const controller = new UsageViewController({
      backend,
      initialView: "overview",
      initialPreset: "all",
      storage: makeMemoryStorage(),
      onSyncLocationHash: (hash) => hashes.push(hash),
    });

    await controller.connectAndStart();

    expect(backend.count("takePendingTrayNavigation")).toBe(1);
    expect(backend.count("getOverviewBundle")).toBe(0);
    expect(controller.getSnapshot().view).toBe("worktime");
    expect(controller.getSnapshot().worktimeDay).toBe("2026-08-18");
    expect(controller.getSnapshot().worktimeNavigationKey).toBe(1);
    expect(hashes).toEqual(["worktime/2026-08-18"]);

    // User switches away and triggers a manual refresh -> slot is empty, must never re-jump
    await controller.navigate("overview");
    expect(controller.getSnapshot().view).toBe("overview");
    expect(controller.getSnapshot().worktimeDay).toBeNull();
    await controller.runIngest("刷新");
    expect(controller.getSnapshot().view).toBe("overview");
    expect(await controller.consumePendingTrayNavigation()).toBeNull();
    expect(controller.getSnapshot().view).toBe("overview");
  });

  it("consumes pending conversation_detail and conversation_catalog targets on cold start", async () => {
    const detailBackend = new StatefulUsageBackendFake();
    detailBackend.pendingTrayNavigation = {
      kind: "conversation_detail",
      source: "claude",
      session_id: "sess-latest",
    };
    const detailHashes: string[] = [];
    const detailController = new UsageViewController({
      backend: detailBackend,
      initialView: "overview",
      initialPreset: "all",
      storage: makeMemoryStorage(),
      onSyncLocationHash: (hash) => detailHashes.push(hash),
    });

    await detailController.connectAndStart();

    expect(detailBackend.count("getOverviewBundle")).toBe(0);
    expect(detailController.getSnapshot().view).toBe("conversations");
    expect(detailController.getSnapshot().conversationFocus).toEqual({
      source: "claude",
      session_id: "sess-latest",
    });
    expect(detailHashes).toEqual(["conversations/claude/sess-latest"]);

    const catalogBackend = new StatefulUsageBackendFake();
    catalogBackend.pendingTrayNavigation = { kind: "conversation_catalog" };
    const catalogHashes: string[] = [];
    const catalogController = new UsageViewController({
      backend: catalogBackend,
      initialView: "overview",
      initialPreset: "all",
      storage: makeMemoryStorage(),
      onSyncLocationHash: (hash) => catalogHashes.push(hash),
    });

    await catalogController.connectAndStart();

    expect(catalogController.getSnapshot().view).toBe("conversations");
    expect(catalogController.getSnapshot().conversationFocus).toBeNull();
    expect(catalogHashes).toEqual(["conversations"]);
  });

  it("resets already-mounted worktime and conversations views on hot wake and consumes strictly once", async () => {
    const backend = new StatefulUsageBackendFake();
    const hashes: string[] = [];
    const controller = new UsageViewController({
      backend,
      initialView: "worktime",
      initialWorktimeDay: "2026-08-01",
      initialPreset: "all",
      storage: makeMemoryStorage(),
      onSyncLocationHash: (hash) => hashes.push(hash),
    });
    await controller.connectAndStart();
    expect(controller.getSnapshot().worktimeDay).toBe("2026-08-01");
    expect(controller.getSnapshot().worktimeNavigationKey).toBe(0);

    // Hot wake while already on worktime viewing another date
    backend.pendingTrayNavigation = { kind: "work_timeline", day: "2026-08-18" };
    const consumedWorktime = await controller.consumePendingTrayNavigation();
    expect(consumedWorktime).toEqual({ kind: "work_timeline", day: "2026-08-18" });
    expect(controller.getSnapshot().view).toBe("worktime");
    expect(controller.getSnapshot().worktimeDay).toBe("2026-08-18");
    expect(controller.getSnapshot().worktimeNavigationKey).toBe(1);
    expect(hashes.at(-1)).toBe("worktime/2026-08-18");

    // Duplicate wake event is a no-op because backend cleared the slot
    expect(await controller.consumePendingTrayNavigation()).toBeNull();
    expect(controller.getSnapshot().worktimeNavigationKey).toBe(1);

    // Hot wake to a conversation detail
    backend.pendingTrayNavigation = {
      kind: "conversation_detail",
      source: "codex",
      session_id: "sess-a",
    };
    await controller.consumePendingTrayNavigation();
    expect(controller.getSnapshot().view).toBe("conversations");
    expect(controller.getSnapshot().conversationFocus).toEqual({
      source: "codex",
      session_id: "sess-a",
    });
    const resetBefore = controller.getSnapshot().conversationsResetKey;

    // Hot wake to catalog fallback while already on conversations detail -> bumps reset key
    backend.pendingTrayNavigation = { kind: "conversation_catalog" };
    await controller.consumePendingTrayNavigation();
    expect(controller.getSnapshot().view).toBe("conversations");
    expect(controller.getSnapshot().conversationFocus).toBeNull();
    expect(controller.getSnapshot().conversationsResetKey).toBe(resetBefore + 1);
    expect(hashes.at(-1)).toBe("conversations");
  });
});

describe("UsageViewController — idle and hidden transient cache reclamation", () => {
  it("evicts off-screen view caches when idle while visible and rebuilds them on navigation", async () => {
    const backend = new StatefulUsageBackendFake();
    let clearedDetailCache = 0;
    const controller = new UsageViewController({
      backend,
      initialView: "overview",
      initialPreset: "all",
      onClearSessionDetailCache: () => {
        clearedDetailCache += 1;
      },
    });
    await controller.refreshActiveView();
    await controller.navigate("application");
    await controller.navigate("overview");
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);
    expect(controller.getSnapshot().applicationAnalytics).not.toBeNull();
    backend.resetCounts();

    const reclaimed = controller.reclaimIdleCaches({ includeActiveView: false });
    expect(reclaimed).toBe(true);
    expect(clearedDetailCache).toBe(1);
    expect(backend.count("reclaimIdleMemory")).toBe(1);
    // 可见闲置不得清空当前正在展示的概览视图，但应释放离屏视图派生缓存。
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);
    expect(controller.getSnapshot().applicationAnalytics).toBeNull();

    // 切回已回收的离屏视图时按需重新查询并恢复正常。
    await controller.navigate("application");
    expect(backend.count("getApplicationAnalytics")).toBe(1);
    expect(controller.getSnapshot().applicationAnalytics).not.toBeNull();
  });

  it("evicts all transient derived caches while hidden (preserving user prices) and rebuilds on resume", async () => {
    const backend = new StatefulUsageBackendFake();
    let clearedDetailCache = 0;
    const controller = new UsageViewController({
      backend,
      initialView: "overview",
      initialPreset: "all",
      onClearSessionDetailCache: () => {
        clearedDetailCache += 1;
      },
    });
    await controller.connectAndStart();
    controller.setPrices({
      prices: [
        {
          model: "unsaved-draft-model",
          provider: null,
          input: 1e-6,
          output: 2e-6,
          cache_read: 0,
          cache_creation: 0,
          origin: "user",
        },
      ],
    });
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);
    backend.resetCounts();

    const reclaimed = controller.reclaimIdleCaches({ includeActiveView: true });
    expect(reclaimed).toBe(true);
    expect(clearedDetailCache).toBeGreaterThanOrEqual(1);
    expect(backend.count("reclaimIdleMemory")).toBe(1);
    expect(controller.getSnapshot().overview).toBeNull();
    expect(controller.getSnapshot().trend).toEqual([]);
    expect(controller.getSnapshot().models).toEqual([]);
    expect(controller.getSnapshot().projects).toEqual([]);
    // 用户未保存的单价编辑不得被瞬态回收清除。
    expect(controller.getSnapshot().prices.prices[0]?.model).toBe("unsaved-draft-model");

    const resumed = await controller.resumeFromIdleReclaim();
    expect(resumed).toBe(true);
    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(controller.getSnapshot().overview?.total_tokens).toBe(1_500_000);
    expect(controller.getSnapshot().trend.length).toBeGreaterThan(0);

    // 再次调用 resume 应为幂等空操作。
    expect(await controller.resumeFromIdleReclaim()).toBe(false);
    expect(backend.count("getOverviewBundle")).toBe(1);
  });
});

describe("UsageViewController — atomic filter scope application", () => {
  it("applies preset, range, and all four dimensions in a single refresh, clears rangeHistory, and leaves no stale dimensions", async () => {
    const snapshot = makeDefaultFakeSnapshot();
    snapshot.records = [
      {
        occurred_at: new Date(2026, 1, 15, 12, 0, 0).toISOString(),
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/work/a",
        session_id: "s-feb",
        tokens: 1_000,
      },
      {
        occurred_at: new Date(2026, 2, 15, 12, 0, 0).toISOString(),
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/work/a",
        session_id: "s-mar-a",
        tokens: 4_000,
      },
      {
        occurred_at: new Date(2026, 2, 15, 13, 0, 0).toISOString(),
        source: "codex",
        model: "gpt-5",
        provider: "openai",
        project: "/work/b",
        session_id: "s-mar-b",
        tokens: 8_000,
      },
    ];
    const backend = new StatefulUsageBackendFake(snapshot);
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    // Seed stale dimension filters and drill-down range history
    await controller.applyFilter({
      ...controller.getSnapshot().filter,
      projects: ["/work/b"],
      sources: ["codex"],
      models: ["gpt-5"],
      providers: ["openai"],
    });
    await controller.drillRange("2026-03-01", "2026-03-20");
    expect(controller.getSnapshot().canGoBack).toBe(true);
    backend.resetCounts();

    await controller.applyFilterScope("last_month", {
      from: new Date(2026, 2, 1, 0, 0, 0, 0).toISOString(),
      to: new Date(2026, 2, 31, 23, 59, 59, 999).toISOString(),
      projects: ["/work/a"],
      sources: ["claude"],
      models: [],
      providers: [],
    });

    const snap = controller.getSnapshot();
    expect(backend.count("getOverviewBundle")).toBe(1);
    expect(snap.preset).toBe("last_month");
    expect(snap.canGoBack).toBe(false);
    expect(snap.filter.projects).toEqual(["/work/a"]);
    expect(snap.filter.sources).toEqual(["claude"]);
    expect(snap.filter.models).toEqual([]);
    expect(snap.filter.providers).toEqual([]);
    expect(snap.overview?.total_tokens).toBe(4_000);
    expect(snap.previous?.total_tokens).toBe(1_000);
  });

  it("can switch to a targetView and apply filter scope in one refresh", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "settings");
    await controller.refreshActiveView();
    backend.resetCounts();

    await controller.applyFilterScope(
      "all",
      {
        from: null,
        to: null,
        projects: [],
        sources: ["claude"],
        models: [],
        providers: [],
      },
      { targetView: "overview" },
    );

    const snap = controller.getSnapshot();
    expect(snap.view).toBe("overview");
    expect(snap.preset).toBe("all");
    expect(snap.filter.sources).toEqual(["claude"]);
    expect(backend.count("getOverviewBundle")).toBe(1);
  });
});

describe("UsageViewController — trend filter survives the conversation view", () => {
  it("keeps the trend grain and filter when leaving for conversations and coming back", async () => {
    const controller = makeController(new StatefulUsageBackendFake(), "trend");
    await controller.setGrain("week");
    await controller.applyFilter({
      from: "2026-08-01T00:00:00.000Z",
      to: "2026-08-07T23:59:59.999Z",
      sources: ["codex"],
      models: ["gpt-5.1"],
      projects: ["mabiao"],
      providers: ["openai"],
    });

    await controller.navigate("conversations");
    await controller.navigate("trend");

    const snap = controller.getSnapshot();
    expect(snap.grain).toBe("week");
    expect(snap.filter).toEqual({
      from: "2026-08-01T00:00:00.000Z",
      to: "2026-08-07T23:59:59.999Z",
      sources: ["codex"],
      models: ["gpt-5.1"],
      projects: ["mabiao"],
      providers: ["openai"],
    });
  });
});

describe("UsageViewController — Lent Filters lifecycle", () => {
  it("applies lent filters temporarily on the active view, clears them on view switch, and keeps explicit filters persistent", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    // User sets an explicit persistent filter from Topbar
    await controller.applyExplicitDimension("source", ["claude"]);
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);
    expect(controller.getSnapshot().lentFilter).toBeNull();

    // User clicks a model slice -> temporary lent filter on overview
    await controller.applyLentFilter({ models: ["claude-opus-4"] }, { origin: "chart" });
    expect(controller.getSnapshot().lentFilter).toEqual({
      view: "overview",
      patch: { models: ["claude-opus-4"] },
      origin: "chart",
    });
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);
    expect(controller.getSnapshot().filter.models).toEqual(["claude-opus-4"]);
    expect(controller.getSnapshot().explicitFilter.models).toEqual([]);

    // Updating another explicit dimension must NOT promote lent models into explicit filters
    await controller.applyExplicitDimension("project", ["/app"]);
    expect(controller.getSnapshot().lentFilter?.patch.models).toEqual(["claude-opus-4"]);
    expect(controller.getSnapshot().explicitFilter.projects).toEqual(["/app"]);
    expect(controller.getSnapshot().explicitFilter.models).toEqual([]);

    // Leaving overview auto-clears lent filters while keeping explicit filters intact
    await controller.navigate("model");
    expect(controller.getSnapshot().lentFilter).toBeNull();
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);
    expect(controller.getSnapshot().filter.projects).toEqual(["/app"]);
    expect(controller.getSnapshot().filter.models).toEqual([]);

    // Returning to overview also sees clean explicit filters and refreshes stale overview cache
    backend.resetCounts();
    await controller.navigate("overview");
    expect(controller.getSnapshot().filter.models).toEqual([]);
    expect(backend.count("getOverviewBundle")).toBe(1);
  });

  it("supports one-click clearLentFilters, chip removal, chart drillRange auto-reset on navigate, and cross-view deeplink lent filters", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();

    await controller.applyExplicitDimension("source", ["claude"]);
    await controller.drillRange("2026-08-15", "2026-08-15");
    expect(controller.getSnapshot().lentFilter?.patch.range?.preset).toBe("custom");
    expect(controller.getSnapshot().canGoBack).toBe(true);

    // Leaving overview clears the lent drilled range and restores explicit preset ("all")
    await controller.navigate("trend");
    expect(controller.getSnapshot().lentFilter).toBeNull();
    expect(controller.getSnapshot().canGoBack).toBe(false);
    expect(controller.getSnapshot().preset).toBe("all");
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);

    // Cross-view deep link enters model view with a lent filter, clearable in one click
    await controller.applyLentFilter(
      { models: ["gpt-5"] },
      { targetView: "model", origin: "deeplink" },
    );
    expect(controller.getSnapshot().view).toBe("model");
    expect(controller.getSnapshot().lentFilter).toEqual({
      view: "model",
      patch: { models: ["gpt-5"] },
      origin: "deeplink",
    });
    expect(controller.getSnapshot().filter.models).toEqual(["gpt-5"]);

    await controller.clearLentFilters();
    expect(controller.getSnapshot().lentFilter).toBeNull();
    expect(controller.getSnapshot().filter.models).toEqual([]);
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);

    // Removing a single lent chip clears only that lent dimension
    await controller.applyLentFilter({ models: ["claude-opus-4"] }, { origin: "rank" });
    await controller.removeFilterChip(
      { id: "model:claude-opus-4", kind: "model", value: "claude-opus-4" },
      true,
    );
    expect(controller.getSnapshot().lentFilter).toBeNull();
    expect(controller.getSnapshot().filter.models).toEqual([]);
    expect(controller.getSnapshot().filter.sources).toEqual(["claude"]);
  });

  it("loads persisted prices on demand via loadPrices so inline pricing never clobbers existing prices", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "model");
    await controller.refreshActiveView();

    // Model view didn't fetch settings prices yet
    expect(controller.getSnapshot().prices.prices).toEqual([]);
    const loaded = await controller.loadPrices();
    expect(loaded.prices.length).toBeGreaterThan(0);
    expect(controller.getSnapshot().prices.prices).toEqual(loaded.prices);
  });

  it("invalidates view freshness across views when tokenBasis changes and throttles overview quota refresh", async () => {
    const backend = new StatefulUsageBackendFake();
    const controller = makeController(backend, "overview");
    await controller.refreshActiveView();
    expect(backend.count("refreshOfficialQuota")).toBe(1);

    // Changing filter on overview within cooldown should not spam refreshOfficialQuota
    await controller.applyExplicitDimension("source", ["claude"]);
    expect(backend.count("refreshOfficialQuota")).toBe(1);

    // Warm model view under with_cache, then switch to without_cache on model view and navigate back to overview
    await controller.navigate("model");
    backend.resetCounts();
    await controller.setTokenBasis("without_cache");
    expect(backend.count("getBreakdown")).toBe(1);
    await controller.navigate("overview");
    expect(backend.count("getOverviewBundle")).toBe(1);
  });
});
