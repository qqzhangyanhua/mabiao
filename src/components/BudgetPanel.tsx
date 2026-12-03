import { useState } from "react";
import { formatUsd, projectLabel, sourceLabel } from "../lib/format";
import type {
  BudgetConfig,
  BudgetPeriod,
  BudgetScopeDimension,
  BudgetStatusDto,
  SubBudgetRule,
} from "../types";
import { Button } from "./ui/Button";
import { Field } from "./ui/Field";

function progressTone(percent: number | null): "ok" | "warn" | "danger" {
  if (percent == null) {
    return "ok";
  }
  if (percent >= 100) {
    return "danger";
  }
  if (percent >= 80) {
    return "warn";
  }
  return "ok";
}

function parseOptionalUsd(raw: string, label: string): { value: number | null; error: string | null } {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return { value: null, error: null };
  }
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0) {
    return { value: null, error: `${label}必须为大于或等于 0 的数字` };
  }
  return { value: parsed, error: null };
}

function parseThresholds(raw: string): { values: number[]; error: string | null } {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return { values: [], error: null };
  }
  const parts = trimmed
    .split(/[,，\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const out: number[] = [];
  for (const part of parts) {
    const n = Number(part);
    if (!Number.isInteger(n) || n < 1 || n > 100) {
      return { values: [], error: "告警阈值需为 1–100 的整数，用逗号分隔" };
    }
    if (!out.includes(n)) {
      out.push(n);
    }
  }
  out.sort((a, b) => a - b);
  return { values: out, error: null };
}

const PERIOD_LABELS: Record<BudgetPeriod, string> = {
  day: "每日",
  week: "每周",
  month: "每月",
};

const DIMENSION_LABELS: Record<BudgetScopeDimension, string> = {
  source: "来源",
  project: "项目",
};

function syncKeyOf(status: BudgetStatusDto): string {
  return JSON.stringify([
    status.monthly_budget,
    status.daily_budget ?? null,
    status.weekly_budget ?? null,
    status.thresholds,
    status.projected_overrun_alert ?? false,
    (status.sub_budgets ?? []).map((s) => [s.id, s.dimension, s.target, s.period, s.limit_usd]),
    status.display_currency_symbol ?? null,
    status.display_currency_rate ?? null,
  ]);
}

export function BudgetPanel({
  status,
  saving,
  observedSources = [],
  observedProjects = [],
  onSave,
}: {
  status: BudgetStatusDto | null;
  saving: boolean;
  observedSources?: string[];
  observedProjects?: string[];
  onSave: (config: BudgetConfig) => void;
}) {
  const [monthlyDraft, setMonthlyDraft] = useState("");
  const [dailyDraft, setDailyDraft] = useState("");
  const [weeklyDraft, setWeeklyDraft] = useState("");
  const [thresholdsDraft, setThresholdsDraft] = useState("50, 80, 100");
  const [projectedAlert, setProjectedAlert] = useState(false);
  const [subRules, setSubRules] = useState<SubBudgetRule[]>([]);
  const [currencySymbol, setCurrencySymbol] = useState("");
  const [currencyRate, setCurrencyRate] = useState("");
  const [newDim, setNewDim] = useState<BudgetScopeDimension>("source");
  const [newTarget, setNewTarget] = useState("");
  const [newPeriod, setNewPeriod] = useState<BudgetPeriod>("month");
  const [newLimit, setNewLimit] = useState("");
  const [formError, setFormError] = useState<string | null>(null);

  const [syncedKey, setSyncedKey] = useState<string | null>(null);
  const currentSyncKey = status ? syncKeyOf(status) : null;
  if (status && currentSyncKey !== syncedKey) {
    setSyncedKey(currentSyncKey);
    setMonthlyDraft(status.monthly_budget != null ? String(status.monthly_budget) : "");
    setDailyDraft(status.daily_budget != null ? String(status.daily_budget) : "");
    setWeeklyDraft(status.weekly_budget != null ? String(status.weekly_budget) : "");
    setThresholdsDraft((status.thresholds ?? [50, 80, 100]).join(", "));
    setProjectedAlert(Boolean(status.projected_overrun_alert));
    setSubRules(
      (status.sub_budgets ?? []).map((item) => ({
        id: item.id,
        dimension: item.dimension,
        target: item.target,
        period: item.period,
        limit_usd: item.limit_usd,
      })),
    );
    setCurrencySymbol(status.display_currency_symbol ?? "");
    setCurrencyRate(status.display_currency_rate != null ? String(status.display_currency_rate) : "");
  }

  function addSubRule() {
    const target = newTarget.trim();
    if (!target) {
      setFormError("请填写子预算的目标来源或项目");
      return;
    }
    const limit = Number(newLimit.trim());
    if (!Number.isFinite(limit) || limit <= 0) {
      setFormError("子预算上限必须大于 0（美元）");
      return;
    }
    const id = `${newDim}:${newPeriod}:${target}`;
    setSubRules((prev) => [
      ...prev.filter((rule) => rule.id !== id),
      { id, dimension: newDim, target, period: newPeriod, limit_usd: limit },
    ]);
    setNewTarget("");
    setNewLimit("");
    setFormError(null);
  }

  function submit() {
    const monthly = parseOptionalUsd(monthlyDraft, "月度预算");
    if (monthly.error) return setFormError(monthly.error);
    const daily = parseOptionalUsd(dailyDraft, "每日预算");
    if (daily.error) return setFormError(daily.error);
    const weekly = parseOptionalUsd(weeklyDraft, "每周预算");
    if (weekly.error) return setFormError(weekly.error);
    const thresholds = parseThresholds(thresholdsDraft);
    if (thresholds.error) return setFormError(thresholds.error);

    let parsedRate: number | null = null;
    if (currencyRate.trim() !== "") {
      const rate = Number(currencyRate.trim());
      if (!Number.isFinite(rate) || rate <= 0) {
        return setFormError("展示汇率必须大于 0");
      }
      parsedRate = rate;
    }
    const symbol = currencySymbol.trim() || null;

    setFormError(null);
    onSave({
      monthly_usd: monthly.value,
      daily_usd: daily.value,
      weekly_usd: weekly.value,
      alert_thresholds: thresholds.values,
      projected_overrun_alert: projectedAlert,
      sub_budgets: subRules,
      display_currency_symbol: symbol,
      display_currency_rate: parsedRate,
    });
  }

  const percentUsed = status?.percent_used ?? null;
  const percentProjected = status?.percent_projected ?? null;
  const tone = progressTone(percentUsed);
  const barWidth = percentUsed == null ? 0 : Math.min(100, Math.max(0, percentUsed));
  const targetSuggestions = newDim === "source" ? observedSources : observedProjects;

  return (
    <section className="panel" id="settings-budget">
      <div className="panel-head">
        <div>
          <h2>预算与展示货币</h2>
          <p className="panel-note">
            支持日 / 周 / 月多周期预算、按来源或项目子预算与自定义告警阈值（各周期内每档提醒一次）。
            预算上限均以美元存储；展示货币符号与汇率仅作用于界面显示，不影响 SQLite 缓存、单价表、推送快照与 CSV/JSON 导出原始美元口径。
          </p>
        </div>
        <div className="row-actions">
          <Button variant="accent" disabled={saving} onClick={submit}>
            {saving ? "保存中…" : "保存设置"}
          </Button>
        </div>
      </div>

      {formError ? <p className="panel-note tone-danger">{formError}</p> : null}

      <div className="budget-form-grid">
        <Field
          label="每日预算（USD）"
          type="number"
          min="0"
          step="any"
          placeholder="留空关闭"
          value={dailyDraft}
          onChange={(event) => setDailyDraft(event.target.value)}
        />
        <Field
          label="每周预算（USD）"
          type="number"
          min="0"
          step="any"
          placeholder="留空关闭"
          value={weeklyDraft}
          onChange={(event) => setWeeklyDraft(event.target.value)}
        />
        <Field
          label="月度预算（USD）"
          type="number"
          min="0"
          step="any"
          placeholder="留空关闭"
          value={monthlyDraft}
          onChange={(event) => setMonthlyDraft(event.target.value)}
        />
        <Field
          label="告警阈值（%，逗号分隔）"
          placeholder="50, 80, 100"
          value={thresholdsDraft}
          onChange={(event) => setThresholdsDraft(event.target.value)}
        />
        <Field
          label="展示货币符号（仅展示）"
          placeholder="默认 $（如 ¥、€）"
          value={currencySymbol}
          onChange={(event) => setCurrencySymbol(event.target.value)}
        />
        <Field
          label="展示汇率乘数（相对 USD）"
          type="number"
          min="0"
          step="any"
          placeholder="默认 1（如 7.2）"
          value={currencyRate}
          onChange={(event) => setCurrencyRate(event.target.value)}
        />
      </div>

      <label className="budget-toggle-row">
        <input
          type="checkbox"
          checked={projectedAlert}
          onChange={(event) => setProjectedAlert(event.target.checked)}
        />
        <span>开启月末预计超支提醒（本月满 5 天且按日均预测将达 100% 时每月提醒一次）</span>
      </label>

      <div className="budget-sub-section">
        <h3 className="budget-sub-title">按来源 / 项目子预算</h3>
        <div className="budget-sub-add">
          <select
            aria-label="子预算维度"
            value={newDim}
            onChange={(event) => {
              setNewDim(event.target.value as BudgetScopeDimension);
              setNewTarget("");
            }}
          >
            <option value="source">按来源</option>
            <option value="project">按项目</option>
          </select>
          <input
            aria-label="子预算目标"
            list="budget-sub-targets"
            placeholder={newDim === "source" ? "如 claude / codex" : "项目路径"}
            value={newTarget}
            onChange={(event) => setNewTarget(event.target.value)}
          />
          <datalist id="budget-sub-targets">
            {targetSuggestions.map((item) => (
              <option key={item} value={item} />
            ))}
          </datalist>
          <select
            aria-label="子预算周期"
            value={newPeriod}
            onChange={(event) => setNewPeriod(event.target.value as BudgetPeriod)}
          >
            <option value="day">每日</option>
            <option value="week">每周</option>
            <option value="month">每月</option>
          </select>
          <input
            aria-label="子预算上限"
            type="number"
            min="0"
            step="any"
            placeholder="上限 USD"
            value={newLimit}
            onChange={(event) => setNewLimit(event.target.value)}
          />
          <Button size="sm" onClick={addSubRule}>
            添加规则
          </Button>
        </div>

        {subRules.length > 0 ? (
          <ul className="budget-sub-list">
            {subRules.map((rule) => {
              const live = status?.sub_budgets?.find((s) => s.id === rule.id);
              const pct = live?.percent_used ?? null;
              const targetText =
                rule.dimension === "source" ? sourceLabel(rule.target) : projectLabel(rule.target);
              return (
                <li key={rule.id} className="budget-sub-item">
                  <span>
                    {PERIOD_LABELS[rule.period]} · {DIMENSION_LABELS[rule.dimension]}「{targetText}」
                  </span>
                  <span className="muted">
                    {live ? `${formatUsd(live.spent_usd, live.unpriced)} / ` : ""}
                    {formatUsd(rule.limit_usd, false)}
                    {pct != null ? `（${pct.toFixed(0)}%）` : ""}
                  </span>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setSubRules((prev) => prev.filter((item) => item.id !== rule.id))}
                  >
                    移除
                  </Button>
                </li>
              );
            })}
          </ul>
        ) : null}
      </div>

      {status ? (
        <div className="budget-status">
          <div className="budget-bar" aria-hidden="true">
            <i className={`budget-bar-fill ${tone}`} style={{ width: `${barWidth}%` }} />
          </div>
          <dl className="budget-metrics">
            <div>
              <dt>今日已花费</dt>
              <dd>
                {formatUsd(status.today_cost ?? 0, status.unpriced)}
                {status.daily_percent_used != null
                  ? `（${status.daily_percent_used.toFixed(0)}%）`
                  : ""}
              </dd>
            </div>
            <div>
              <dt>本周已花费</dt>
              <dd>
                {formatUsd(status.week_to_date_cost ?? 0, status.unpriced)}
                {status.weekly_percent_used != null
                  ? `（${status.weekly_percent_used.toFixed(0)}%）`
                  : ""}
              </dd>
            </div>
            <div>
              <dt>本月（{status.month}）已花费</dt>
              <dd>
                {formatUsd(status.month_to_date_cost, status.unpriced)}
                {percentUsed != null ? `（${percentUsed.toFixed(1)}%）` : ""}
              </dd>
            </div>
            <div>
              <dt>预计月末费用（第 {status.days_elapsed} / {status.days_in_month} 天）</dt>
              <dd>
                {status.projected_month_cost != null
                  ? formatUsd(status.projected_month_cost, status.unpriced)
                  : "—"}
                {percentProjected != null ? `（${percentProjected.toFixed(0)}%）` : ""}
              </dd>
            </div>
          </dl>
        </div>
      ) : null}
    </section>
  );
}
