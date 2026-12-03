import type { BudgetStatusDto } from "../types";
import { formatUsd } from "./format";
import { t } from "../i18n/index";

export type OverviewBudgetTone = "ok" | "warn" | "danger";

export type OverviewBudgetStripModel = {
  title: string;
  scopeNote: string;
  spentLabel: string;
  budgetLabel: string;
  usedPercentLabel: string;
  projectedCostLabel: string;
  projectedPercentLabel: string | null;
  barPercent: number;
  tone: OverviewBudgetTone;
  isOverspendWarning: boolean;
  warningLabel: string | null;
  earlyMonthNote: string | null;
  unpriced: boolean;
};

export function buildOverviewBudgetStrip(
  status: BudgetStatusDto | null,
  showKpi: boolean,
): OverviewBudgetStripModel | null {
  if (!showKpi || !status || status.monthly_budget == null || status.monthly_budget <= 0) {
    return null;
  }

  const percentUsed = status.percent_used;
  const percentProjected = status.percent_projected;
  const barPercent = percentUsed == null ? 0 : Math.min(100, Math.max(0, percentUsed));
  const usedExceeded = percentUsed != null && percentUsed >= 100;
  const isOverspendWarning =
    usedExceeded || (percentProjected != null && percentProjected >= 100);
  const tone: OverviewBudgetTone = usedExceeded ? "danger" : isOverspendWarning ? "warn" : "ok";

  return {
    title: t("本月预算（{v0}）", { v0: status.month }),
    scopeNote: t("当前自然月，不受顶栏时间筛选影响"),
    spentLabel: formatUsd(status.month_to_date_cost, status.unpriced),
    budgetLabel: formatUsd(status.monthly_budget, false),
    usedPercentLabel: percentUsed != null ? `${percentUsed.toFixed(1)}%` : "—",
    projectedCostLabel:
      status.projected_month_cost != null
        ? formatUsd(status.projected_month_cost, status.unpriced)
        : "—",
    projectedPercentLabel: percentProjected != null ? `${percentProjected.toFixed(0)}%` : null,
    barPercent,
    tone,
    isOverspendWarning,
    warningLabel: isOverspendWarning ? t("预计超支") : null,
    earlyMonthNote: status.days_elapsed < 3 ? t("月初样本较少") : null,
    unpriced: status.unpriced,
  };
}
