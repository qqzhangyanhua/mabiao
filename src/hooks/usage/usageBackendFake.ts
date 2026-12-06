import type {
  ApplicationAnalyticsDto,
  BillingWindowsDto,
  BudgetConfig,
  BudgetStatusDto,
  CodeVolumeSummary,
  CursorAccountUsageDto,
  CursorSessionSummaryDto,
  Filter,
  FilterOptions,
  Grain,
  IngestIssue,
  IngestReport,
  NamedAmount,
  OfficialQuotaConfig,
  OfficialQuotaConfigPatch,
  OfficialQuotaDto,
  OverviewBundleDto,
  OverviewBundleRequest,
  OverviewDto,
  PriceEntry,
  PriceTable,
  ProviderAnalyticsDto,
  ProviderChannelSummary,
  ProviderRow,
  SeriesPoint,
  SessionRow,
  SourceDiagnostic,
  TrayNavigationTarget,
  UsageIngestProgressDto,
} from "../../types";
import { providerChannelKind } from "../../lib/format";
import { DEFAULT_OFFICIAL_QUOTA_CONFIG } from "../../lib/officialQuotaConfig";
import { sanitizeHiddenOfficialProviders } from "../../lib/overviewLayout";
import type { BreakdownDimension, IngestRunOptions, UsageBackend } from "./usageBackend";
import { t } from "../../i18n/index";

export type FakeUsageRecord = {
  occurred_at: string;
  source: string;
  model: string;
  provider: string;
  project: string;
  session_id: string;
  tokens: number;
};

export type FakeCursorEvent = {
  occurred_at: string;
  model: string;
  tokens: number;
};

export type Deferred<T> = {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (reason?: unknown) => void;
};

export function createDeferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export type FakeBackendSnapshot = {
  records: FakeUsageRecord[];
  userPrices: PriceEntry[];
  snapshotPrices: PriceEntry[];
  budget: BudgetConfig;
  cursorEvents: FakeCursorEvent[];
  cursorAsOf: string | null;
  diagnostics: SourceDiagnostic[];
  officialQuota: OfficialQuotaDto;
  officialQuotaConfig: OfficialQuotaConfig;
  conversationIssues: IngestIssue[];
};

export type FakeBackendSnapshotInput = Omit<FakeBackendSnapshot, "officialQuotaConfig"> & {
  officialQuotaConfig?: OfficialQuotaConfig;
};

function deriveQuotaConfig(
  quota: OfficialQuotaDto,
  explicit?: OfficialQuotaConfig,
): OfficialQuotaConfig {
  return {
    alerts_enabled: explicit?.alerts_enabled ?? quota.alerts_enabled,
    hidden_providers: sanitizeHiddenOfficialProviders(
      explicit?.hidden_providers ?? quota.hidden_providers,
    ),
    alert_thresholds: [...(explicit?.alert_thresholds ?? DEFAULT_OFFICIAL_QUOTA_CONFIG.alert_thresholds)],
    reset_reminder_hours:
      explicit?.reset_reminder_hours ?? DEFAULT_OFFICIAL_QUOTA_CONFIG.reset_reminder_hours,
    reset_reminder_max_used_percent:
      explicit?.reset_reminder_max_used_percent ??
      DEFAULT_OFFICIAL_QUOTA_CONFIG.reset_reminder_max_used_percent,
    display_mode:
      explicit?.display_mode ??
      quota.display_mode ??
      DEFAULT_OFFICIAL_QUOTA_CONFIG.display_mode,
  };
}

type MethodName = keyof UsageBackend;

function priceEntry(model: string, inputPerToken: number, origin: "user" | "snapshot"): PriceEntry {
  return {
    model,
    provider: null,
    input: inputPerToken,
    output: 0,
    cache_read: 0,
    cache_creation: 0,
    origin,
  };
}

export function makeDefaultFakeSnapshot(): FakeBackendSnapshot {
  return {
    records: [
      {
        occurred_at: "2026-08-15T10:00:00.000Z",
        source: "claude",
        model: "claude-opus-4",
        provider: "anthropic",
        project: "/app",
        session_id: "sess-1",
        tokens: 1_000_000,
      },
      {
        occurred_at: "2026-08-16T10:00:00.000Z",
        source: "codex",
        model: "gpt-5",
        provider: "openai",
        project: "/lib",
        session_id: "sess-2",
        tokens: 500_000,
      },
    ],
    userPrices: [priceEntry("claude-opus-4", 2 / 1_000_000, "user")],
    snapshotPrices: [priceEntry("gpt-5", 1 / 1_000_000, "snapshot")],
    budget: { monthly_usd: 100 },
    cursorEvents: [
      {
        occurred_at: "2026-08-15T12:00:00.000Z",
        model: "gpt-5",
        tokens: 200_000,
      },
    ],
    cursorAsOf: "2026-08-16T12:00:00.000Z",
    diagnostics: [
      {
        source: "claude",
        application: "Claude Code",
        detected: true,
        root_path: "/home/.claude/projects",
        cached_files: 1,
        record_count: 1,
        total_tokens: 1_000_000,
        coverage: "2026-08-15",
        archived_record_count: 0,
      },
    ],
    officialQuota: {
      rows: [
        {
          provider: "claude",
          application: "Claude Code",
          windows: [],
          freshness: "official",
          captured_at: "2026-08-16T12:00:00.000Z",
          error: null,
          todo: null,
          plan: "Pro",
        },
      ],
      alerts_enabled: true,
      stale_after_minutes: 30,
      undetected: [],
      hidden_providers: [],
    },
    officialQuotaConfig: {
      ...DEFAULT_OFFICIAL_QUOTA_CONFIG,
      hidden_providers: [],
      alert_thresholds: [...DEFAULT_OFFICIAL_QUOTA_CONFIG.alert_thresholds],
    },
    conversationIssues: [],
  };
}

export class StatefulUsageBackendFake implements UsageBackend {
  state: FakeBackendSnapshot;
  refreshedOfficialQuota: OfficialQuotaDto | null = null;
  refreshedCursorEvents: FakeCursorEvent[] | null = null;
  refreshedCursorAsOf = "2026-08-17T00:00:00.000Z";
  pendingTrayNavigation: TrayNavigationTarget | null = null;
  failMethod: Partial<Record<MethodName, Error>> = {};
  callCounts: Record<string, number> = {};
  recordedRequests: Array<{ method: MethodName; args: unknown[] }> = [];

  private readonly gates = new Map<MethodName, Deferred<void>[]>();

  constructor(initial?: Partial<FakeBackendSnapshot>) {
    const base = makeDefaultFakeSnapshot();
    const officialQuota = initial?.officialQuota ?? base.officialQuota;
    this.state = {
      ...base,
      ...initial,
      records: [...(initial?.records ?? base.records)],
      userPrices: [...(initial?.userPrices ?? base.userPrices)],
      snapshotPrices: [...(initial?.snapshotPrices ?? base.snapshotPrices)],
      cursorEvents: [...(initial?.cursorEvents ?? base.cursorEvents)],
      diagnostics: [...(initial?.diagnostics ?? base.diagnostics)],
      officialQuota,
      officialQuotaConfig: deriveQuotaConfig(officialQuota, initial?.officialQuotaConfig),
      conversationIssues: [...(initial?.conversationIssues ?? base.conversationIssues)],
    };
  }

  /** Next invocation of `method` suspends until the returned deferred resolves (or rejects). */
  gateNext(method: MethodName): Deferred<void> {
    const d = createDeferred<void>();
    const list = this.gates.get(method) ?? [];
    list.push(d);
    this.gates.set(method, list);
    return d;
  }

  count(method: MethodName): number {
    return this.callCounts[method] ?? 0;
  }

  resetCounts(): void {
    this.callCounts = {};
    this.recordedRequests = [];
  }

  applySnapshotPrices(entries: PriceEntry[]): void {
    this.state.snapshotPrices = [...entries];
  }

  applyBackupSnapshot(next: FakeBackendSnapshotInput): void {
    const officialQuotaConfig = deriveQuotaConfig(next.officialQuota, next.officialQuotaConfig);
    this.state = {
      ...next,
      records: [...next.records],
      userPrices: [...next.userPrices],
      snapshotPrices: [...next.snapshotPrices],
      cursorEvents: [...next.cursorEvents],
      diagnostics: [...next.diagnostics],
      officialQuota: {
        ...next.officialQuota,
        alerts_enabled: officialQuotaConfig.alerts_enabled,
        hidden_providers: [...officialQuotaConfig.hidden_providers],
        ...(officialQuotaConfig.display_mode
          ? { display_mode: officialQuotaConfig.display_mode }
          : {}),
      },
      officialQuotaConfig,
      conversationIssues: [...next.conversationIssues],
    };
  }

  private async intercept(method: MethodName, args: unknown[]): Promise<void> {
    this.callCounts[method] = (this.callCounts[method] ?? 0) + 1;
    this.recordedRequests.push({ method, args });
    const gate = this.gates.get(method)?.shift();
    if (gate) {
      await gate.promise;
    }
    const failure = this.failMethod[method];
    if (failure) {
      throw failure;
    }
  }

  private effectivePrice(model: string): { rate: number; origin: "user" | "snapshot" } | null {
    const lower = model.toLowerCase();
    const user = this.state.userPrices.find((p) => p.model.toLowerCase() === lower);
    if (user) {
      return { rate: user.input, origin: "user" };
    }
    const snap = this.state.snapshotPrices.find((p) => p.model.toLowerCase() === lower);
    if (snap) {
      return { rate: snap.input, origin: "snapshot" };
    }
    return null;
  }

  private filterRecords(filter?: Filter): FakeUsageRecord[] {
    if (!filter) {
      return this.state.records;
    }
    return this.state.records.filter((r) => {
      if (filter.from && r.occurred_at < filter.from) return false;
      if (filter.to && r.occurred_at > filter.to) return false;
      if (filter.sources.length > 0 && !filter.sources.includes(r.source)) return false;
      if (filter.models.length > 0 && !filter.models.includes(r.model)) return false;
      if (filter.projects.length > 0 && !filter.projects.includes(r.project)) return false;
      if (filter.providers.length > 0 && !filter.providers.includes(r.provider)) return false;
      return true;
    });
  }

  private filterCursorEvents(filter?: Filter): FakeCursorEvent[] {
    if (!filter) {
      return this.state.cursorEvents;
    }
    return this.state.cursorEvents.filter((e) => {
      if (filter.from && e.occurred_at < filter.from) return false;
      if (filter.to && e.occurred_at > filter.to) return false;
      if (filter.models.length > 0 && !filter.models.includes(e.model)) return false;
      return true;
    });
  }

  private recordCost(record: FakeUsageRecord): { cost: number | null; origin: "user" | "snapshot" | "none" } {
    const found = this.effectivePrice(record.model);
    if (!found) {
      return { cost: null, origin: "none" };
    }
    return { cost: record.tokens * found.rate, origin: found.origin };
  }

  private computeOverview(filter: Filter): OverviewDto {
    const matched = this.filterRecords(filter);
    let totalTokens = 0;
    let totalCost = 0;
    let hasCost = false;
    let userCost = 0;
    let hasUser = false;
    let snapCost = 0;
    let hasSnap = false;
    let unpricedRecords = 0;
    const sessions = new Set<string>();
    for (const r of matched) {
      totalTokens += r.tokens;
      sessions.add(`${r.source}:${r.session_id}`);
      const c = this.recordCost(r);
      if (c.cost != null) {
        totalCost += c.cost;
        hasCost = true;
        if (c.origin === "user") {
          userCost += c.cost;
          hasUser = true;
        } else if (c.origin === "snapshot") {
          snapCost += c.cost;
          hasSnap = true;
        }
      } else {
        unpricedRecords += 1;
      }
    }
    return {
      total_tokens: totalTokens,
      input_tokens: totalTokens,
      output_tokens: 0,
      cache_read_tokens: 0,
      cache_creation_tokens: 0,
      reasoning_tokens: 0,
      session_count: sessions.size,
      cost: hasCost ? totalCost : null,
      cache_savings_usd: hasCost ? 0 : null,
      unpriced: unpricedRecords > 0,
      cost_breakdown: {
        input: hasCost ? totalCost : null,
        output: null,
        cache_read: null,
        cache_creation: null,
      },
      cost_sources: {
        native: null,
        user: hasUser ? userCost : null,
        snapshot: hasSnap ? snapCost : null,
        unpriced_records: unpricedRecords,
      },
      speed_premium_usd: 0,
      speed_tier_unmet: false,
    };
  }

  private computeTrend(filter: Filter, grain: Grain): SeriesPoint[] {
    const buckets = new Map<string, { tokens: number; cost: number; hasCost: boolean }>();
    const bucketOf = (iso: string) => {
      if (grain === "hour") return iso.slice(0, 13);
      if (grain === "month") return iso.slice(0, 7);
      if (grain === "week") return `${iso.slice(0, 4)}-W${grain}`;
      return iso.slice(0, 10);
    };
    for (const r of this.filterRecords(filter)) {
      const key = bucketOf(r.occurred_at);
      const entry = buckets.get(key) ?? { tokens: 0, cost: 0, hasCost: false };
      entry.tokens += r.tokens;
      const c = this.recordCost(r).cost;
      if (c != null) {
        entry.cost += c;
        entry.hasCost = true;
      }
      buckets.set(key, entry);
    }
    for (const e of this.filterCursorEvents(filter)) {
      const key = bucketOf(e.occurred_at);
      const entry = buckets.get(key) ?? { tokens: 0, cost: 0, hasCost: false };
      entry.tokens += e.tokens;
      const p = this.effectivePrice(e.model);
      if (p) {
        entry.cost += e.tokens * p.rate;
        entry.hasCost = true;
      }
      buckets.set(key, entry);
    }
    return [...buckets.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([bucket, v]) => ({
        bucket,
        total_tokens: v.tokens,
        input_tokens: v.tokens,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        cost: v.hasCost ? v.cost : null,
        cache_savings_usd: v.hasCost ? 0 : null,
      }));
  }

  private computeBreakdown(filter: Filter, dimension: BreakdownDimension): NamedAmount[] {
    const groups = new Map<
      string,
      { tokens: number; cost: number; hasCost: boolean; unpriced: boolean; pricedTokens: number }
    >();
    for (const r of this.filterRecords(filter)) {
      const key = dimension === "model" ? r.model : dimension === "provider" ? r.provider : r.project;
      const entry = groups.get(key) ?? {
        tokens: 0,
        cost: 0,
        hasCost: false,
        unpriced: false,
        pricedTokens: 0,
      };
      entry.tokens += r.tokens;
      const c = this.recordCost(r).cost;
      if (c != null) {
        entry.cost += c;
        entry.hasCost = true;
        entry.pricedTokens += r.tokens;
      } else {
        entry.unpriced = true;
      }
      groups.set(key, entry);
    }
    if (dimension === "project") {
      const cursorEvents = this.filterCursorEvents(filter);
      if (cursorEvents.length > 0) {
        const entry = { tokens: 0, cost: 0, hasCost: false, unpriced: false, pricedTokens: 0 };
        for (const e of cursorEvents) {
          entry.tokens += e.tokens;
          const p = this.effectivePrice(e.model);
          if (p) {
            entry.cost += e.tokens * p.rate;
            entry.hasCost = true;
            entry.pricedTokens += e.tokens;
          } else {
            entry.unpriced = true;
          }
        }
        groups.set(t("Cursor（账号用量）"), entry);
      }
    }
    const grand = [...groups.values()].reduce((sum, item) => sum + item.tokens, 0);
    return [...groups.entries()]
      .map(([name, item]) => ({
        name,
        total_tokens: item.tokens,
        share: grand === 0 ? 0 : item.tokens / grand,
        cost: item.hasCost ? item.cost : null,
        cache_savings_usd: item.hasCost ? 0 : null,
        unpriced: item.unpriced,
        priced_tokens: item.pricedTokens,
      }))
      .sort((a, b) => b.total_tokens - a.total_tokens || a.name.localeCompare(b.name));
  }

  private computeCursorSummary(filter?: Filter): CursorAccountUsageDto {
    const events = this.filterCursorEvents(filter);
    const totalTokens = events.reduce((sum, e) => sum + e.tokens, 0);
    return {
      as_of: this.state.cursorAsOf,
      event_count: events.length,
      input_tokens: totalTokens,
      output_tokens: 0,
      cache_read_tokens: 0,
      cache_creation_tokens: 0,
      total_tokens: totalTokens,
      daily: [],
      by_model: [],
      headless_tokens: 0,
      interactive_tokens: totalTokens,
      headless_share: events.length > 0 ? 0 : null,
    };
  }

  private computeBillingWindows(filter: Filter): BillingWindowsDto {
    const cursorEvents = this.filterCursorEvents({
      ...filter,
      from: null,
      to: null,
    });
    const weekly: BillingWindowsDto["weekly"] = [];
    if (cursorEvents.length > 0) {
      const tokens = cursorEvents.reduce((s, e) => s + e.tokens, 0);
      weekly.push({
        source: "cursor",
        application: "Cursor",
        window_days: 7,
        start: "2026-08-10T00:00:00.000Z",
        end: "2026-08-17T00:00:00.000Z",
        total_tokens: tokens,
        input_tokens: tokens,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        session_count: cursorEvents.length,
        cost: null,
        unpriced: false,
        daily_average_tokens: Math.round(tokens / 7),
        daily_average_cost: null,
      });
    }
    return {
      now: "2026-08-17T00:00:00.000Z",
      window_hours: 5,
      current: [],
      recent: [],
      weekly_window_days: 7,
      weekly,
    };
  }

  private computeBudgetStatus(): BudgetStatusDto {
    const all = this.computeOverview({
      from: null,
      to: null,
      sources: [],
      models: [],
      projects: [],
      providers: [],
    });
    const mtd = all.cost ?? 0;
    const budget = this.state.budget.monthly_usd;
    return {
      monthly_budget: budget,
      month: "2026-08",
      days_elapsed: 16,
      days_in_month: 31,
      month_to_date_cost: mtd,
      unpriced: all.unpriced,
      projected_month_cost: (mtd / 16) * 31,
      percent_used: budget && budget > 0 ? (mtd / budget) * 100 : null,
      percent_projected: budget && budget > 0 ? (((mtd / 16) * 31) / budget) * 100 : null,
      thresholds: [50, 80, 100],
    };
  }

  private computeOptions(): FilterOptions {
    return {
      sources: [...new Set(this.state.records.map((r) => r.source))].sort(),
      models: [...new Set(this.state.records.map((r) => r.model))].sort(),
      projects: [...new Set(this.state.records.map((r) => r.project))].sort(),
      providers: [...new Set(this.state.records.map((r) => r.provider))].sort(),
    };
  }

  private computeTopSessions(filter: Filter, limit: number): SessionRow[] {
    return this.filterRecords(filter)
      .slice(0, limit)
      .map((r) => {
        const c = this.recordCost(r);
        return {
          session_id: r.session_id,
          source: r.source,
          project: r.project,
          model: r.model,
          total_tokens: r.tokens,
          started_at: r.occurred_at,
          ended_at: r.occurred_at,
          source_file: `/${r.source}/${r.session_id}.jsonl`,
          cost: c.cost,
          unpriced: c.cost == null,
        };
      });
  }

  async ping(): Promise<string> {
    await this.intercept("ping", []);
    return "pong";
  }

  async getFilterOptions(): Promise<FilterOptions> {
    await this.intercept("getFilterOptions", []);
    return this.computeOptions();
  }

  async getOverviewBundle(request: OverviewBundleRequest): Promise<OverviewBundleDto> {
    await this.intercept("getOverviewBundle", [request]);
    return {
      options: request.include_options ? this.computeOptions() : null,
      overview: this.computeOverview(request.filter),
      previous: request.previous_filter ? this.computeOverview(request.previous_filter) : null,
      trend: this.computeTrend(request.filter, request.grain),
      heatmap: this.computeTrend(request.heatmap_filter, "day"),
      models: this.computeBreakdown(request.filter, "model"),
      projects: this.computeBreakdown(request.filter, "project"),
      sessions: this.computeTopSessions(request.filter, request.top_sessions_limit ?? 8),
      billing_windows: this.computeBillingWindows(request.filter),
      cursor_account_usage: this.computeCursorSummary(request.filter),
      budget_status: this.computeBudgetStatus(),
    };
  }

  async getTrend(filter: Filter, grain: Grain): Promise<SeriesPoint[]> {
    await this.intercept("getTrend", [filter, grain]);
    return this.computeTrend(filter, grain);
  }

  async getApplicationAnalytics(filter: Filter, grain: Grain): Promise<ApplicationAnalyticsDto> {
    await this.intercept("getApplicationAnalytics", [filter, grain]);
    const matched = this.filterRecords(filter);
    const bySource = new Map<
      string,
      { tokens: number; cost: number; hasCost: boolean; unpriced: boolean; pricedTokens: number }
    >();
    let summaryCost = 0;
    let summaryHasCost = false;
    let summaryUnpriced = false;
    let summaryPriced = 0;
    for (const r of matched) {
      const entry = bySource.get(r.source) ?? {
        tokens: 0,
        cost: 0,
        hasCost: false,
        unpriced: false,
        pricedTokens: 0,
      };
      entry.tokens += r.tokens;
      const c = this.recordCost(r).cost;
      if (c != null) {
        entry.cost += c;
        entry.hasCost = true;
        entry.pricedTokens += r.tokens;
        summaryCost += c;
        summaryHasCost = true;
        summaryPriced += r.tokens;
      } else {
        entry.unpriced = true;
        summaryUnpriced = true;
      }
      bySource.set(r.source, entry);
    }
    const cursorEvents = this.filterCursorEvents(filter);
    let cursorTokens = 0;
    let cursorCost = 0;
    let cursorHasCost = false;
    let cursorUnpriced = false;
    let cursorPriced = 0;
    for (const e of cursorEvents) {
      cursorTokens += e.tokens;
      const p = this.effectivePrice(e.model);
      if (p) {
        cursorCost += e.tokens * p.rate;
        cursorHasCost = true;
        cursorPriced += e.tokens;
      } else {
        cursorUnpriced = true;
      }
    }
    const localTotal = matched.reduce((s, r) => s + r.tokens, 0);
    const byApplication: ApplicationAnalyticsDto["by_application"] = [...bySource.entries()].map(
      ([source, item]) => ({
        source,
        application: source,
        metrics: {
          total_tokens: item.tokens,
          session_count: 1,
          cache_hit_rate: null,
          average_session_tokens: item.tokens,
          reasoning_share: 0,
          cache_savings_usd: 0,
          priced_tokens: item.pricedTokens,
          cost: item.hasCost ? item.cost : null,
          unpriced: item.unpriced,
        },
      }),
    );
    if (cursorTokens > 0) {
      byApplication.push({
        source: "cursor",
        application: "Cursor",
        metrics: {
          total_tokens: cursorTokens,
          session_count: cursorEvents.length,
          cache_hit_rate: null,
          average_session_tokens: null,
          reasoning_share: null,
          cache_savings_usd: 0,
          priced_tokens: cursorPriced,
          cost: cursorHasCost ? cursorCost : null,
          unpriced: cursorUnpriced,
        },
      });
    }
    return {
      summary: {
        total_tokens: localTotal,
        session_count: matched.length,
        cache_hit_rate: null,
        average_session_tokens: matched.length > 0 ? localTotal / matched.length : null,
        reasoning_share: 0,
        cache_savings_usd: matched.length > 0 ? 0 : null,
        priced_tokens: summaryPriced,
        cost: summaryHasCost ? summaryCost : null,
        unpriced: summaryUnpriced,
      },
      by_application: byApplication,
      trend: [],
      projects: [],
    };
  }

  async getProviderAnalytics(filter: Filter, grain: Grain): Promise<ProviderAnalyticsDto> {
    await this.intercept("getProviderAnalytics", [filter, grain]);
    const matched = this.filterRecords(filter);
    const groups = new Map<
      string,
      {
        tokens: number;
        calls: number;
        sessions: Set<string>;
        models: Map<
          string,
          { tokens: number; cost: number; hasCost: boolean; unpriced: boolean; pricedTokens: number }
        >;
        sources: Map<string, number>;
        cost: number;
        hasCost: boolean;
        unpriced: boolean;
      }
    >();
    const allSessions = new Set<string>();
    for (const r of matched) {
      allSessions.add(`${r.source}\u001f${r.session_id}`);
      const entry = groups.get(r.provider) ?? {
        tokens: 0,
        calls: 0,
        sessions: new Set<string>(),
        models: new Map<
          string,
          { tokens: number; cost: number; hasCost: boolean; unpriced: boolean; pricedTokens: number }
        >(),
        sources: new Map<string, number>(),
        cost: 0,
        hasCost: false,
        unpriced: false,
      };
      entry.tokens += r.tokens;
      entry.calls += 1;
      entry.sessions.add(`${r.source}\u001f${r.session_id}`);
      entry.sources.set(r.source, (entry.sources.get(r.source) ?? 0) + r.tokens);
      const modelEntry = entry.models.get(r.model) ?? {
        tokens: 0,
        cost: 0,
        hasCost: false,
        unpriced: false,
        pricedTokens: 0,
      };
      modelEntry.tokens += r.tokens;
      const c = this.recordCost(r).cost;
      if (c != null) {
        entry.cost += c;
        entry.hasCost = true;
        modelEntry.cost += c;
        modelEntry.hasCost = true;
        modelEntry.pricedTokens += r.tokens;
      } else {
        entry.unpriced = true;
        modelEntry.unpriced = true;
      }
      entry.models.set(r.model, modelEntry);
      groups.set(r.provider, entry);
    }
    const grandTokens = [...groups.values()].reduce((sum, item) => sum + item.tokens, 0);
    const byProvider: ProviderRow[] = [...groups.entries()]
      .map(([provider, item]) => ({
        provider,
        display_name: provider || t("（未标注）"),
        channel: providerChannelKind(provider),
        call_count: item.calls,
        session_count: item.sessions.size,
        model_count: item.models.size,
        source_count: item.sources.size,
        input_tokens: item.tokens,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: item.tokens,
        share: grandTokens === 0 ? 0 : item.tokens / grandTokens,
        cost: item.hasCost ? item.cost : null,
        cache_savings_usd: item.hasCost ? 0 : null,
        unpriced: item.unpriced,
        cache_hit_rate: null,
        ttft_ms: null,
        tokens_per_second: null,
        top_models: [...item.models.entries()]
          .map(([name, m]) => ({
            name: name || t("（未标注）"),
            total_tokens: m.tokens,
            share: item.tokens === 0 ? 0 : m.tokens / item.tokens,
            cost: m.hasCost ? m.cost : null,
            cache_savings_usd: m.hasCost ? 0 : null,
            unpriced: m.unpriced,
            priced_tokens: m.pricedTokens,
          }))
          .sort((a, b) => b.total_tokens - a.total_tokens || a.name.localeCompare(b.name)),
        sources: [...item.sources.entries()]
          .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
          .map(([source]) => source),
      }))
      .sort((a, b) => b.total_tokens - a.total_tokens || a.display_name.localeCompare(b.display_name));

    const channels: ProviderChannelSummary[] = [];
    for (const channel of ["official", "relay", "unlabeled"] as const) {
      const items = byProvider.filter((row) => row.channel === channel);
      if (items.length === 0) continue;
      const chTokens = items.reduce((s, r) => s + r.total_tokens, 0);
      const hasCost = items.some((r) => r.cost != null);
      channels.push({
        channel,
        provider_count: items.length,
        call_count: items.reduce((s, r) => s + r.call_count, 0),
        total_tokens: chTokens,
        share: grandTokens === 0 ? 0 : chTokens / grandTokens,
        cost: hasCost ? items.reduce((s, r) => s + (r.cost ?? 0), 0) : null,
        unpriced: items.some((r) => r.unpriced),
      });
    }
    const hasTotalCost = byProvider.some((r) => r.cost != null);
    return {
      summary: {
        provider_count: byProvider.length,
        call_count: matched.length,
        session_count: allSessions.size,
        total_tokens: grandTokens,
        cost: hasTotalCost ? byProvider.reduce((s, r) => s + (r.cost ?? 0), 0) : null,
        cache_savings_usd: hasTotalCost ? 0 : null,
        unpriced_count: byProvider.filter((r) => r.unpriced).length,
        cache_hit_rate: null,
        channels,
      },
      by_provider: byProvider,
      trend: [],
    };
  }

  async getBreakdown(filter: Filter, dimension: BreakdownDimension): Promise<NamedAmount[]> {
    await this.intercept("getBreakdown", [filter, dimension]);
    return this.computeBreakdown(filter, dimension);
  }

  async getCodeVolume(): Promise<CodeVolumeSummary> {
    await this.intercept("getCodeVolume", []);
    const all = this.computeOverview({
      from: null,
      to: null,
      sources: [],
      models: [],
      projects: [],
      providers: [],
    });
    return {
      commit_count: 1,
      lines_added: 100,
      lines_deleted: 10,
      net_lines: 90,
      composer_lines_added: 50,
      composer_lines_deleted: 5,
      human_lines_added: 30,
      human_lines_deleted: 5,
      tab_lines_added: 20,
      tab_lines_deleted: 0,
      ai_percentage: 50,
      total_cost: all.cost,
      cost_unpriced: all.unpriced,
      cost_per_thousand_ai_lines: all.cost != null ? (all.cost / 50) * 1000 : null,
      daily: [],
      by_branch: [],
      commits: [],
    };
  }

  async getCursorSessionSummary(): Promise<CursorSessionSummaryDto> {
    await this.intercept("getCursorSessionSummary", []);
    return {
      as_of: "2026-08-16T12:00:00.000Z",
      session_count: 2,
      turn_count: 10,
      aborted_count: 0,
      user_prompt_count: 4,
      subagent_count: 0,
      error_rate: 0,
      average_turns: 5,
      single_prompt_ratio: 0.5,
      average_tools_per_turn: 1,
      write_read_ratio: 0.5,
      active_project_count: 1,
      by_project: [],
      by_model: [],
      by_source: [],
      by_extension: [],
      top_tools: [],
      tool_groups: [],
      daily: [],
    };
  }

  async getPrices(): Promise<PriceTable> {
    await this.intercept("getPrices", []);
    return { prices: [...this.state.userPrices] };
  }

  async savePriceTable(prices: PriceTable): Promise<void> {
    await this.intercept("savePriceTable", [prices]);
    this.state.userPrices = [...prices.prices];
  }

  async getSourceDiagnostics(): Promise<SourceDiagnostic[]> {
    await this.intercept("getSourceDiagnostics", []);
    return [...this.state.diagnostics];
  }

  async getBudgetStatus(): Promise<BudgetStatusDto> {
    await this.intercept("getBudgetStatus", []);
    return this.computeBudgetStatus();
  }

  async saveBudget(config: BudgetConfig): Promise<void> {
    await this.intercept("saveBudget", [config]);
    this.state.budget = { ...config };
  }

  async getOfficialQuota(): Promise<OfficialQuotaDto> {
    await this.intercept("getOfficialQuota", []);
    return this.quotaFromConfig(this.state.officialQuota);
  }

  async refreshOfficialQuota(): Promise<OfficialQuotaDto> {
    await this.intercept("refreshOfficialQuota", []);
    if (this.refreshedOfficialQuota) {
      this.state.officialQuota = this.quotaFromConfig(this.refreshedOfficialQuota);
    }
    return this.quotaFromConfig(this.state.officialQuota);
  }

  private quotaFromConfig(quota: OfficialQuotaDto): OfficialQuotaDto {
    const mode = this.state.officialQuotaConfig.display_mode;
    return {
      ...quota,
      alerts_enabled: this.state.officialQuotaConfig.alerts_enabled,
      hidden_providers: [...this.state.officialQuotaConfig.hidden_providers],
      ...(mode ? { display_mode: mode } : {}),
    };
  }

  async patchOfficialQuotaConfig(patch: OfficialQuotaConfigPatch): Promise<OfficialQuotaConfig> {
    await this.intercept("patchOfficialQuotaConfig", [patch]);
    const current = this.state.officialQuotaConfig;
    const nextThresholds =
      patch.alert_thresholds !== undefined
        ? [...new Set(patch.alert_thresholds.filter((v) => Number.isInteger(v) && v >= 1 && v <= 100))].sort(
            (a, b) => a - b,
          )
        : [...current.alert_thresholds];
    const next: OfficialQuotaConfig = {
      alerts_enabled: patch.alerts_enabled ?? current.alerts_enabled,
      hidden_providers:
        patch.hidden_providers !== undefined
          ? sanitizeHiddenOfficialProviders(patch.hidden_providers)
          : [...current.hidden_providers],
      alert_thresholds:
        nextThresholds.length > 0
          ? nextThresholds
          : [...DEFAULT_OFFICIAL_QUOTA_CONFIG.alert_thresholds],
      reset_reminder_hours: Math.min(
        168,
        Math.max(0, patch.reset_reminder_hours ?? current.reset_reminder_hours),
      ),
      reset_reminder_max_used_percent: Math.min(
        100,
        Math.max(
          0,
          patch.reset_reminder_max_used_percent ?? current.reset_reminder_max_used_percent,
        ),
      ),
      ...(patch.display_mode ?? current.display_mode
        ? { display_mode: patch.display_mode ?? current.display_mode }
        : {}),
    };
    this.state.officialQuotaConfig = next;
    this.state.officialQuota = {
      ...this.state.officialQuota,
      alerts_enabled: next.alerts_enabled,
      hidden_providers: [...next.hidden_providers],
      ...(next.display_mode ? { display_mode: next.display_mode } : {}),
    };
    return {
      ...next,
      hidden_providers: [...next.hidden_providers],
      alert_thresholds: [...next.alert_thresholds],
    };
  }

  async getCursorAccountUsage(filter?: Filter): Promise<CursorAccountUsageDto> {
    await this.intercept("getCursorAccountUsage", [filter]);
    return this.computeCursorSummary(filter);
  }

  async refreshCursorAccountUsage(): Promise<CursorAccountUsageDto> {
    await this.intercept("refreshCursorAccountUsage", []);
    if (this.refreshedCursorEvents) {
      this.state.cursorEvents = [...this.refreshedCursorEvents];
      this.state.cursorAsOf = this.refreshedCursorAsOf;
    }
    return this.computeCursorSummary();
  }

  async clearCursorAccountUsage(): Promise<CursorAccountUsageDto> {
    await this.intercept("clearCursorAccountUsage", []);
    this.state.cursorEvents = [];
    this.state.cursorAsOf = null;
    return this.computeCursorSummary();
  }

  async getConversationCatalogIssues(): Promise<IngestIssue[]> {
    await this.intercept("getConversationCatalogIssues", []);
    return [...this.state.conversationIssues];
  }

  async ingest(
    _onProgress?: (progress: UsageIngestProgressDto) => void,
    options?: IngestRunOptions,
  ): Promise<IngestReport> {
    await this.intercept("ingest", options ? [options] : []);
    return {
      files_seen: 1,
      files_parsed: 1,
      files_skipped: 0,
      files_failed: 0,
      records_written: this.state.records.length,
      records_removed: 0,
      records_archived: 0,
      partial_success: false,
      issues: [],
      sources: [],
      conversation_issues: [...this.state.conversationIssues],
    };
  }

  async rebuildCache(source: string | null): Promise<IngestReport> {
    await this.intercept("rebuildCache", [source]);
    return {
      files_seen: 1,
      files_parsed: 1,
      files_skipped: 0,
      files_failed: 0,
      records_written: this.state.records.length,
      records_removed: 0,
      records_archived: 0,
      partial_success: false,
      issues: [],
      sources: [],
      conversation_issues: [...this.state.conversationIssues],
    };
  }

  async purgeArchivedRecords(source: string | null): Promise<number> {
    await this.intercept("purgeArchivedRecords", [source]);
    return 0;
  }

  async refreshTray(): Promise<void> {
    await this.intercept("refreshTray", []);
  }

  async reclaimIdleMemory(): Promise<void> {
    await this.intercept("reclaimIdleMemory", []);
  }

  async takePendingTrayNavigation(): Promise<TrayNavigationTarget | null> {
    await this.intercept("takePendingTrayNavigation", []);
    const pending = this.pendingTrayNavigation;
    this.pendingTrayNavigation = null;
    return pending;
  }
}
