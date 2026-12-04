import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SOURCE_SLUGS } from "../generated/displayIdentity";
import { defaultOverviewLayout, setAllModulesVisible, setModuleVisible } from "../lib/overviewLayout";
import type { SourcePresenceDto } from "../lib/sourcePresence";
import type { BudgetStatusDto, OfficialQuotaDto, OverviewDto } from "../types";
import { Overview } from "./Overview";

const invokeMock = vi.fn<(cmd: string) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => invokeMock(cmd),
}));

function makeOverview(overrides: Partial<OverviewDto> = {}): OverviewDto {
  return {
    total_tokens: 120_000,
    input_tokens: 80_000,
    output_tokens: 40_000,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    session_count: 4,
    cost: 40,
    cache_savings_usd: null,
    unpriced: false,
    cost_breakdown: { input: 20, output: 20, cache_read: null, cache_creation: null },
    cost_sources: { native: 40, user: null, snapshot: null, unpriced_records: 0 },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
    ...overrides,
  };
}

function makeBudget(overrides: Partial<BudgetStatusDto> = {}): BudgetStatusDto {
  return {
    monthly_budget: 100,
    month: "2026-08",
    days_elapsed: 15,
    days_in_month: 31,
    month_to_date_cost: 40,
    unpriced: false,
    projected_month_cost: 82.67,
    percent_used: 40,
    percent_projected: 82.67,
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

function kpiOnlyLayout(showKpi: boolean) {
  return setModuleVisible(setAllModulesVisible(defaultOverviewLayout(), false), "kpi", showKpi);
}

function renderOverview(
  overrides: Partial<Parameters<typeof Overview>[0]> = {},
  presence: SourcePresenceDto = { has_usage_records: true, rows: [] },
) {
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "detect_source_presence") {
      return Promise.resolve(presence);
    }
    return Promise.resolve(null);
  });

  return render(
    <Overview
      overview={makeOverview()}
      billingWindows={null}
      officialQuota={makeQuota()}
      cursorAccountUsage={null}
      previous={null}
      trend={[]}
      heatmap={[]}
      heatmapRange={{ from: "2026-08-01", to: "2026-08-15" }}
      models={[]}
      projects={[]}
      sessions={[]}
      grain="day"
      preset="7"
      updatedAt="2026-08-15T10:00:00.000Z"
      live
      theme="dark"
      onGrain={vi.fn()}
      onOpenConversations={vi.fn()}
      onOpenCursor={vi.fn()}
      layout={kpiOnlyLayout(true)}
      onLayoutChange={vi.fn()}
      onHiddenOfficialProvidersChange={vi.fn()}
      detectedSources={[]}
      onOfficialQuota={vi.fn()}
      onQuotaError={vi.fn()}
      onOpenUnpricedDiagnosis={vi.fn()}
      onOpenScanPaths={vi.fn()}
      budgetStatus={makeBudget()}
      onOpenBudgetSettings={vi.fn()}
      onOpenOfficialQuotaSettings={vi.fn()}
      onboardingDismissed
      onDismissOnboarding={vi.fn()}
      optionSources={["claude"]}
      ingestSources={undefined}
      diagnostics={[]}
      presenceRevision={0}
      {...overrides}
    />,
  );
}

describe("Overview budget forecast strip integration", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("renders below KPI section when budget is configured and navigates to settings-budget on click", async () => {
    const onOpenBudgetSettings = vi.fn();
    renderOverview({ onOpenBudgetSettings });

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("detect_source_presence");
    });

    const button = screen.getByRole("button", { name: /本月预算（2026-08）/ });
    expect(button.textContent).toContain("$40.00");
    expect(button.textContent).toContain("$100.00");
    expect(button.textContent).toContain("40.0%");
    expect(button.textContent).toContain("$82.67");
    expect(button.textContent).toContain("83%");
    expect(button.textContent).toContain("当前自然月，不受顶栏时间筛选影响");
    expect(button.className).not.toContain("is-warning");

    fireEvent.click(button);
    expect(onOpenBudgetSettings).toHaveBeenCalledTimes(1);
  });

  it("switches to warning tone with overspend hint and early-month note when applicable", async () => {
    renderOverview({
      budgetStatus: makeBudget({
        days_elapsed: 2,
        month_to_date_cost: 8,
        projected_month_cost: 124,
        percent_used: 8,
        percent_projected: 124,
      }),
    });

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("detect_source_presence");
    });

    const button = screen.getByRole("button", { name: /本月预算（2026-08）/ });
    expect(button.className).toContain("is-warning");
    expect(button.textContent).toContain("预计超支");
    expect(button.textContent).toContain("月初样本较少");
  });

  it("does not render when monthly budget is unconfigured or KPI module is hidden", async () => {
    const { rerender } = renderOverview({
      budgetStatus: makeBudget({ monthly_budget: null }),
    });
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("detect_source_presence");
    });
    expect(screen.queryByRole("button", { name: /本月预算/ })).toBeNull();

    rerender(
      <Overview
        overview={makeOverview()}
        billingWindows={null}
        officialQuota={makeQuota()}
        cursorAccountUsage={null}
        previous={null}
        trend={[]}
        heatmap={[]}
        heatmapRange={{ from: "2026-08-01", to: "2026-08-15" }}
        models={[]}
        projects={[]}
        sessions={[]}
        grain="day"
        preset="7"
        updatedAt="2026-08-15T10:00:00.000Z"
        live
        theme="dark"
        onGrain={vi.fn()}
        onOpenConversations={vi.fn()}
        onOpenCursor={vi.fn()}
        layout={kpiOnlyLayout(false)}
        onLayoutChange={vi.fn()}
        onHiddenOfficialProvidersChange={vi.fn()}
        detectedSources={[]}
        onOfficialQuota={vi.fn()}
        onQuotaError={vi.fn()}
        onOpenUnpricedDiagnosis={vi.fn()}
        onOpenScanPaths={vi.fn()}
        budgetStatus={makeBudget()}
        onOpenBudgetSettings={vi.fn()}
        onOpenOfficialQuotaSettings={vi.fn()}
        onboardingDismissed
        onDismissOnboarding={vi.fn()}
        optionSources={["claude"]}
        ingestSources={undefined}
        diagnostics={[]}
        presenceRevision={0}
      />,
    );
    expect(screen.queryByRole("button", { name: /本月预算/ })).toBeNull();
  });
});

describe("Overview onboarding checklist card integration", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("shows only OverviewSourcePresence when database has no usage records", async () => {
    renderOverview(
      { onboardingDismissed: false },
      {
        has_usage_records: false,
        rows: [
          {
            source: "claude",
            application: "Claude Code",
            roots: [{ path: "/home/me/.claude/projects", exists: false }],
          },
        ],
      },
    );

    await waitFor(() => {
      expect(screen.getByText("本机还没有消耗记录")).toBeTruthy();
    });
    expect(screen.queryByText("快速上手检查")).toBeNull();
  });

  it("shows onboarding checklist card with 3 working actions and never flips back on filtered-empty overview", async () => {
    const onOpenScanPaths = vi.fn();
    const onOpenOfficialQuotaSettings = vi.fn();
    const onOpenUnpricedDiagnosis = vi.fn();
    const onDismissOnboarding = vi.fn();

    renderOverview(
      {
        overview: makeOverview({
          total_tokens: 0,
          session_count: 0,
          cost: null,
          unpriced: true,
          cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 3 },
        }),
        officialQuota: makeQuota({
          rows: [
            {
              provider: "claude",
              application: "Claude Code",
              windows: [
                {
                  kind: "five_hour",
                  label: "5h",
                  used_percent: 12,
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
          ],
        }),
        onboardingDismissed: false,
        optionSources: ["claude", "codex"],
        diagnostics: [],
        onOpenScanPaths,
        onOpenOfficialQuotaSettings,
        onOpenUnpricedDiagnosis,
        onDismissOnboarding,
      },
      {
        has_usage_records: true,
        rows: [
          {
            source: "claude",
            application: "Claude Code",
            roots: [{ path: "/home/me/.claude/projects", exists: true }],
          },
          {
            source: "gemini",
            application: "Gemini CLI",
            roots: [{ path: "/home/me/.gemini/tmp", exists: true }],
          },
        ],
      },
    );

    await waitFor(() => {
      expect(screen.getByText("快速上手检查")).toBeTruthy();
    });
    expect(screen.queryByText("本机还没有消耗记录")).toBeNull();
    expect(screen.getByText(`已检测到 3 / ${SOURCE_SLUGS.length} 个来源`)).toBeTruthy();
    expect(screen.getByText("已连接 1 个账号")).toBeTruthy();
    expect(screen.getByText("当前范围有 3 条未定价消耗记录")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "扫描路径" }));
    expect(onOpenScanPaths).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "官方额度" }));
    expect(onOpenOfficialQuotaSettings).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "未定价诊断" }));
    expect(onOpenUnpricedDiagnosis).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "不再提示" }));
    expect(onDismissOnboarding).toHaveBeenCalledTimes(1);
  });

  it("hides both guidance cards when dismissed and re-queries presence when presenceRevision bumps", async () => {
    let presenceResponse: SourcePresenceDto = { has_usage_records: false, rows: [] };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "detect_source_presence") {
        return Promise.resolve(presenceResponse);
      }
      return Promise.resolve(null);
    });

    const baseProps: Parameters<typeof Overview>[0] = {
      overview: makeOverview(),
      billingWindows: null,
      officialQuota: makeQuota(),
      cursorAccountUsage: null,
      previous: null,
      trend: [],
      heatmap: [],
      heatmapRange: { from: "2026-08-01", to: "2026-08-15" },
      models: [],
      projects: [],
      sessions: [],
      grain: "day",
      preset: "7",
      updatedAt: "2026-08-15T10:00:00.000Z",
      live: true,
      theme: "dark",
      onGrain: vi.fn(),
      onOpenConversations: vi.fn(),
      onOpenCursor: vi.fn(),
      layout: kpiOnlyLayout(true),
      onLayoutChange: vi.fn(),
      onHiddenOfficialProvidersChange: vi.fn(),
      detectedSources: [],
      onOfficialQuota: vi.fn(),
      onQuotaError: vi.fn(),
      onOpenUnpricedDiagnosis: vi.fn(),
      onOpenScanPaths: vi.fn(),
      budgetStatus: null,
      onOpenBudgetSettings: vi.fn(),
      onOpenOfficialQuotaSettings: vi.fn(),
      onboardingDismissed: false,
      onDismissOnboarding: vi.fn(),
      optionSources: ["claude"],
      ingestSources: undefined,
      diagnostics: [],
      presenceRevision: 0,
    };

    const { rerender } = render(<Overview {...baseProps} />);
    await waitFor(() => {
      expect(screen.getByText("本机还没有消耗记录")).toBeTruthy();
    });

    presenceResponse = { has_usage_records: true, rows: [] };
    rerender(<Overview {...baseProps} presenceRevision={1} />);
    await waitFor(() => {
      expect(screen.getByText("快速上手检查")).toBeTruthy();
    });
    expect(screen.queryByText("本机还没有消耗记录")).toBeNull();

    rerender(<Overview {...baseProps} presenceRevision={1} onboardingDismissed />);
    expect(screen.queryByText("快速上手检查")).toBeNull();
    expect(screen.queryByText("本机还没有消耗记录")).toBeNull();
  });
});
