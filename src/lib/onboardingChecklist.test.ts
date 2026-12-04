import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { SOURCE_SLUGS } from "../generated/displayIdentity";
import type {
  BudgetStatusDto,
  IngestReport,
  OfficialQuotaDto,
  OverviewDto,
  SourceDiagnostic,
} from "../types";
import type { SourcePresenceDto, SourcePresenceRow } from "./sourcePresence";
import {
  buildOnboardingChecklist,
  clearOnboardingDismissed,
  countDetectedUsageSources,
  ONBOARDING_DISMISSED_STORAGE_KEY,
  readOnboardingDismissed,
  resolveOnboardingGuidanceMode,
  writeOnboardingDismissed,
} from "./onboardingChecklist";

function installMemoryStorage(): Storage {
  const store = new Map<string, string>();
  const memory: Storage = {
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
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: memory,
  });
  return memory;
}

function makePresence(hasUsageRecords: boolean): SourcePresenceDto {
  return {
    has_usage_records: hasUsageRecords,
    rows: [],
  };
}

describe("onboarding checklist dismissed persistence", () => {
  beforeEach(() => {
    installMemoryStorage();
  });

  afterEach(() => {
    localStorage.removeItem(ONBOARDING_DISMISSED_STORAGE_KEY);
  });

  it("defaults to false, persists dismiss, and restores via clearOnboardingDismissed", () => {
    expect(readOnboardingDismissed()).toBe(false);

    writeOnboardingDismissed(true);
    expect(localStorage.getItem(ONBOARDING_DISMISSED_STORAGE_KEY)).toBe("1");
    expect(readOnboardingDismissed()).toBe(true);

    clearOnboardingDismissed();
    expect(localStorage.getItem(ONBOARDING_DISMISSED_STORAGE_KEY)).toBeNull();
    expect(readOnboardingDismissed()).toBe(false);
  });

  it("handles null or throwing storage gracefully without throwing", () => {
    expect(readOnboardingDismissed(null)).toBe(false);
    expect(() => writeOnboardingDismissed(true, null)).not.toThrow();
    expect(() => clearOnboardingDismissed(null)).not.toThrow();
  });
});

describe("resolveOnboardingGuidanceMode", () => {
  it("keeps source-presence and onboarding-checklist strictly mutually exclusive on DB-wide has_usage_records", () => {
    expect(resolveOnboardingGuidanceMode(null, false)).toBe("none");
    expect(resolveOnboardingGuidanceMode(null, true)).toBe("none");
    expect(resolveOnboardingGuidanceMode(makePresence(false), false)).toBe("source-presence");
    expect(resolveOnboardingGuidanceMode(makePresence(false), true)).toBe("source-presence");
    expect(resolveOnboardingGuidanceMode(makePresence(true), false)).toBe("onboarding-checklist");
    expect(resolveOnboardingGuidanceMode(makePresence(true), true)).toBe("none");
  });
});

function makePresenceRow(source: string, exists: boolean): SourcePresenceRow {
  return {
    source,
    application: source,
    roots: [{ path: `/tmp/${source}`, exists }],
  };
}

function makeOverview(overrides: Partial<OverviewDto> = {}): OverviewDto {
  return {
    total_tokens: 1000,
    input_tokens: 500,
    output_tokens: 500,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    session_count: 2,
    cost: 1.5,
    cache_savings_usd: null,
    unpriced: false,
    cost_breakdown: { input: 0.5, output: 1.0, cache_read: null, cache_creation: null },
    cost_sources: { native: 1.5, user: null, snapshot: null, unpriced_records: 0 },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
    ...overrides,
  };
}

function makeBudget(overrides: Partial<BudgetStatusDto> = {}): BudgetStatusDto {
  return {
    monthly_budget: null,
    month: "2026-08",
    days_elapsed: 15,
    days_in_month: 31,
    month_to_date_cost: 1.5,
    unpriced: false,
    projected_month_cost: 3.1,
    percent_used: null,
    percent_projected: null,
    thresholds: [50, 80, 100],
    ...overrides,
  };
}

function makeQuota(overrides: Partial<OfficialQuotaDto> = {}): OfficialQuotaDto {
  return {
    rows: [],
    alerts_enabled: false,
    stale_after_minutes: 15,
    undetected: [],
    hidden_providers: [],
    ...overrides,
  };
}

describe("countDetectedUsageSources", () => {
  it("derives total from SOURCE_SLUGS and unions detected sources even when diagnostics is empty", () => {
    const ingestSources: IngestReport["sources"] = [
      {
        source: "codex",
        detected: true,
        files_seen: 2,
        files_parsed: 2,
        files_skipped: 0,
        files_failed: 0,
        records_written: 10,
        records_removed: 0,
        records_archived: 0,
      },
      {
        source: "kimi",
        detected: false,
        files_seen: 0,
        files_parsed: 0,
        files_skipped: 0,
        files_failed: 0,
        records_written: 0,
        records_removed: 0,
        records_archived: 0,
      },
    ];
    const diagnostics: SourceDiagnostic[] = [];

    const result = countDetectedUsageSources({
      presenceRows: [makePresenceRow("claude", true), makePresenceRow("pi", false)],
      ingestSources,
      optionSources: ["claude", "gemini", "cursor", "unknown-tool"],
      diagnostics,
    });

    expect(result).toEqual({
      detected: 3,
      total: SOURCE_SLUGS.length,
    });
  });

  it("includes detected diagnostics when settings has been loaded without double counting", () => {
    const diagnostics: SourceDiagnostic[] = [
      {
        source: "claude",
        application: "Claude Code",
        detected: true,
        root_path: "/home/.claude/projects",
        cached_files: 1,
        record_count: 5,
        total_tokens: 1000,
        coverage: "ok",
        archived_record_count: 0,
      },
      {
        source: "trae",
        application: "Trae CLI",
        detected: true,
        root_path: "/custom/trae",
        cached_files: 1,
        record_count: 2,
        total_tokens: 500,
        coverage: "ok",
        archived_record_count: 0,
      },
    ];

    const result = countDetectedUsageSources({
      presenceRows: [makePresenceRow("claude", true)],
      ingestSources: undefined,
      optionSources: [],
      diagnostics,
    });

    expect(result).toEqual({
      detected: 2,
      total: SOURCE_SLUGS.length,
    });
  });
});

describe("buildOnboardingChecklist", () => {
  it("builds the three checklist rows with target anchors for healthy state", () => {
    const model = buildOnboardingChecklist({
      presence: {
        has_usage_records: true,
        rows: [makePresenceRow("claude", true), makePresenceRow("codex", true)],
      },
      ingestSources: undefined,
      optionSources: ["claude", "codex"],
      diagnostics: [],
      officialQuota: makeQuota({
        rows: [
          {
            provider: "claude",
            application: "Claude Code",
            windows: [
              {
                kind: "five_hour",
                label: "5h",
                used_percent: 20,
                resets_at: null,
                used_amount: null,
                limit_amount: null,
                currency: null,
                exhaust: null,
              },
            ],
            freshness: "official",
            captured_at: "2026-08-15T10:00:00.000Z",
            error: null,
            todo: null,
            plan: "Pro",
          },
          {
            provider: "codex",
            application: "Codex",
            windows: [
              {
                kind: "five_hour",
                label: "5h",
                used_percent: 30,
                resets_at: null,
                used_amount: null,
                limit_amount: null,
                currency: null,
                exhaust: null,
              },
            ],
            freshness: "stale",
            captured_at: "2026-08-15T09:00:00.000Z",
            error: null,
            todo: null,
            plan: null,
          },
        ],
        undetected: ["cursor", "grok"],
      }),
      overview: makeOverview(),
      budgetStatus: makeBudget(),
    });

    expect(model.items.map((item) => item.id)).toEqual(["sources", "officialQuota", "pricing"]);
    expect(model.items.map((item) => item.anchor)).toEqual([
      "settings-scan-paths",
      "settings-official-quota",
      "settings-unpriced",
    ]);

    expect(model.items[0]).toMatchObject({
      id: "sources",
      label: "来源扫描",
      summary: `已检测到 2 / ${SOURCE_SLUGS.length} 个来源`,
      tone: "ok",
    });
    expect(model.items[1]).toMatchObject({
      id: "officialQuota",
      label: "官方额度",
      summary: "已连接 2 个账号",
      tone: "ok",
    });
    expect(model.items[2]).toMatchObject({
      id: "pricing",
      label: "费用定价",
      summary: "已全部匹配单价",
      tone: "ok",
    });
  });

  it("reports loading, undetected, and error official-quota states accurately", () => {
    const loading = buildOnboardingChecklist({
      presence: makePresence(true),
      ingestSources: undefined,
      optionSources: ["claude"],
      diagnostics: [],
      officialQuota: null,
      overview: makeOverview(),
      budgetStatus: null,
    });
    expect(loading.items[1]).toMatchObject({
      id: "officialQuota",
      tone: "neutral",
      summary: "正在检测本机官方额度…",
    });

    const undetected = buildOnboardingChecklist({
      presence: makePresence(true),
      ingestSources: undefined,
      optionSources: ["claude"],
      diagnostics: [],
      officialQuota: makeQuota({ rows: [], undetected: ["claude", "codex"] }),
      overview: makeOverview(),
      budgetStatus: null,
    });
    expect(undetected.items[1]).toMatchObject({
      id: "officialQuota",
      tone: "warn",
      summary: "未检测到本机官方额度登录态",
    });

    const failed = buildOnboardingChecklist({
      presence: makePresence(true),
      ingestSources: undefined,
      optionSources: ["claude"],
      diagnostics: [],
      officialQuota: makeQuota({
        rows: [
          {
            provider: "claude",
            application: "Claude Code",
            windows: [],
            freshness: "unavailable",
            captured_at: null,
            error: "401 unauthorized",
            todo: null,
            plan: null,
          },
        ],
      }),
      overview: makeOverview(),
      budgetStatus: null,
    });
    expect(failed.items[1]).toMatchObject({
      id: "officialQuota",
      tone: "warn",
      summary: "已发现 1 个账号，暂未成功取数",
    });
  });

  it("surfaces unpriced records from either current overview or current calendar-month budget status", () => {
    const withCount = buildOnboardingChecklist({
      presence: makePresence(true),
      ingestSources: undefined,
      optionSources: ["claude"],
      diagnostics: [],
      officialQuota: makeQuota(),
      overview: makeOverview({
        unpriced: true,
        cost_sources: { native: 1.5, user: null, snapshot: null, unpriced_records: 7 },
      }),
      budgetStatus: makeBudget({ unpriced: true }),
    });
    expect(withCount.items[2]).toMatchObject({
      id: "pricing",
      tone: "warn",
      summary: "当前范围有 7 条未定价消耗记录",
    });

    const monthOnly = buildOnboardingChecklist({
      presence: makePresence(true),
      ingestSources: undefined,
      optionSources: ["claude"],
      diagnostics: [],
      officialQuota: makeQuota(),
      overview: makeOverview({ unpriced: false }),
      budgetStatus: makeBudget({ unpriced: true }),
    });
    expect(monthOnly.items[2]).toMatchObject({
      id: "pricing",
      tone: "warn",
      summary: "本月存在未定价消耗记录",
    });
  });
});
