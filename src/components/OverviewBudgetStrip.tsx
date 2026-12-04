import { Icon } from "../icons";
import { buildOverviewBudgetStrip } from "../lib/overviewBudget";
import type { BudgetStatusDto } from "../types";
import { t } from "../i18n/index";

export function OverviewBudgetStrip({
  status,
  showKpi,
  onOpenBudgetSettings,
}: {
  status: BudgetStatusDto | null;
  showKpi: boolean;
  onOpenBudgetSettings?: () => void;
}) {
  const model = buildOverviewBudgetStrip(status, showKpi);
  if (!model) {
    return null;
  }

  const classes = [
    "overview-budget-strip",
    model.isOverspendWarning ? "is-warning" : "",
    model.tone === "danger" ? "is-danger" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <button
      type="button"
      className={classes}
      onClick={onOpenBudgetSettings}
      title={t("点击前往设置页调整月度预算")}
    >
      <div className="overview-budget-row">
        <div className="overview-budget-lead">
          <span className="overview-budget-ico" aria-hidden="true">
            <Icon name={model.isOverspendWarning ? "alertTriangle" : "cost"} size={14} />
          </span>
          <strong className="overview-budget-title">{model.title}</strong>
          {model.warningLabel ? (
            <span className="overview-budget-badge">{model.warningLabel}</span>
          ) : null}
          {model.earlyMonthNote ? (
            <span className="overview-budget-note">{model.earlyMonthNote}</span>
          ) : null}
          <span className="overview-budget-scope">{model.scopeNote}</span>
        </div>
        <div className="overview-budget-stats">
          <span className="overview-budget-stat">
            {t("已花费")} <strong>{model.spentLabel}</strong> / {model.budgetLabel}
            <em className="overview-budget-pct">{t("（{v0}）", { v0: model.usedPercentLabel })}</em>
          </span>
          <span className="overview-budget-sep" aria-hidden="true">
            ·
          </span>
          <span className="overview-budget-stat">
            {t("预计月末")} <strong>{model.projectedCostLabel}</strong>
            {model.projectedPercentLabel ? (
              <em className="overview-budget-pct">{t("（{v0}）", { v0: model.projectedPercentLabel })}</em>
            ) : null}
          </span>
          <span className="overview-budget-cta">
            {t("调整")}<Icon name="chevron" size={12} className="flip" />
          </span>
        </div>
      </div>
      <div
        className="overview-budget-bar"
        role="progressbar"
        aria-label={model.title}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(model.barPercent)}
      >
        <i
          className={`overview-budget-bar-fill ${model.tone}`}
          style={{ width: `${model.barPercent}%` }}
        />
      </div>
    </button>
  );
}
