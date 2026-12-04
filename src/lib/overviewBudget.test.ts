import { describe, expect, it } from "vitest";
import type { BudgetStatusDto } from "../types";
import { formatDisplayMoney } from "./format";
import { buildOverviewBudgetStrip } from "./overviewBudget";

function makeBudgetStatus(overrides: Partial<BudgetStatusDto> = {}): BudgetStatusDto {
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

describe("buildOverviewBudgetStrip", () => {
  it("returns null when KPI module is hidden or no positive monthly budget is configured", () => {
    expect(buildOverviewBudgetStrip(null, true)).toBeNull();
    expect(buildOverviewBudgetStrip(makeBudgetStatus({ monthly_budget: null }), true)).toBeNull();
    expect(buildOverviewBudgetStrip(makeBudgetStatus({ monthly_budget: 0 }), true)).toBeNull();
    expect(buildOverviewBudgetStrip(makeBudgetStatus({ monthly_budget: -10 }), true)).toBeNull();
    expect(buildOverviewBudgetStrip(makeBudgetStatus(), false)).toBeNull();
  });

  it("builds a normal calendar-month forecast strip when projected spend is within budget", () => {
    const model = buildOverviewBudgetStrip(makeBudgetStatus(), true);

    expect(model).toEqual({
      title: "本月预算（2026-08）",
      scopeNote: "当前自然月，不受顶栏时间筛选影响",
      spentLabel: "$40.00",
      budgetLabel: "$100.00",
      usedPercentLabel: "40.0%",
      projectedCostLabel: "$82.67",
      projectedPercentLabel: "83%",
      barPercent: 40,
      tone: "ok",
      isOverspendWarning: false,
      warningLabel: null,
      earlyMonthNote: null,
      unpriced: false,
    });
  });

  it("converts spent, budget, and a today amount when display fx is set", () => {
    const status = makeBudgetStatus({
      display_fx: 7,
      display_symbol: "¥",
      display_month_to_date_cost: 281,
      display_monthly_budget: 701,
    });
    const model = buildOverviewBudgetStrip(status, true);
    expect(model?.spentLabel).toBe("¥281.00");
    expect(model?.budgetLabel).toBe("¥701.00");
    expect(model?.projectedCostLabel).toBe("¥578.69");
    expect(formatDisplayMoney(null, 3, false, 7, "¥")).toBe("¥21.00");
  });

  it("switches to warning tone with projected overspend hint when percent_projected >= 100", () => {
    const projectedOnly = buildOverviewBudgetStrip(
      makeBudgetStatus({
        month_to_date_cost: 60,
        projected_month_cost: 124,
        percent_used: 60,
        percent_projected: 124,
      }),
      true,
    );
    expect(projectedOnly?.tone).toBe("warn");
    expect(projectedOnly?.isOverspendWarning).toBe(true);
    expect(projectedOnly?.warningLabel).toBe("预计超支");
    expect(projectedOnly?.barPercent).toBe(60);

    const exactBoundary = buildOverviewBudgetStrip(
      makeBudgetStatus({
        month_to_date_cost: 50,
        projected_month_cost: 100,
        percent_used: 50,
        percent_projected: 100,
      }),
      true,
    );
    expect(exactBoundary?.isOverspendWarning).toBe(true);
    expect(exactBoundary?.tone).toBe("warn");
    expect(exactBoundary?.warningLabel).toBe("预计超支");

    const alreadyExceeded = buildOverviewBudgetStrip(
      makeBudgetStatus({
        month_to_date_cost: 112.5,
        projected_month_cost: 232.5,
        percent_used: 112.5,
        percent_projected: 232.5,
      }),
      true,
    );
    expect(alreadyExceeded?.tone).toBe("danger");
    expect(alreadyExceeded?.isOverspendWarning).toBe(true);
    expect(alreadyExceeded?.warningLabel).toBe("预计超支");
    expect(alreadyExceeded?.barPercent).toBe(100);
  });

  it("shows early-month small-sample note only when days_elapsed < 3", () => {
    expect(buildOverviewBudgetStrip(makeBudgetStatus({ days_elapsed: 1 }), true)?.earlyMonthNote).toBe(
      "月初样本较少",
    );
    expect(buildOverviewBudgetStrip(makeBudgetStatus({ days_elapsed: 2 }), true)?.earlyMonthNote).toBe(
      "月初样本较少",
    );
    expect(
      buildOverviewBudgetStrip(makeBudgetStatus({ days_elapsed: 3 }), true)?.earlyMonthNote,
    ).toBeNull();
  });

  it("handles missing projection and unpriced months without crashing or warning", () => {
    const model = buildOverviewBudgetStrip(
      makeBudgetStatus({
        month_to_date_cost: 0,
        unpriced: true,
        projected_month_cost: null,
        percent_used: null,
        percent_projected: null,
      }),
      true,
    );
    expect(model?.usedPercentLabel).toBe("—");
    expect(model?.projectedCostLabel).toBe("—");
    expect(model?.projectedPercentLabel).toBeNull();
    expect(model?.barPercent).toBe(0);
    expect(model?.tone).toBe("ok");
    expect(model?.isOverspendWarning).toBe(false);
    expect(model?.unpriced).toBe(true);
  });
});
