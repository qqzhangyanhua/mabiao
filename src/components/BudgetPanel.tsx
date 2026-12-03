import { useState } from "react";
import { formatDisplayMoney } from "../lib/format";
import type { BudgetConfig, BudgetScope, BudgetStatusDto, SubBudget } from "../types";
import { Button } from "./ui/Button";
import { Field } from "./ui/Field";
import { t } from "../i18n/index";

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

function moneyText(value: number | null | undefined): string {
  return value != null ? String(value) : "";
}

function parseMoney(raw: string): number | null | "bad" {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return null;
  }
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0) {
    return "bad";
  }
  return parsed;
}

function parsePercents(raw: string): number[] | "bad" {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return [];
  }
  const values = trimmed
    .split(/[,，\s]+/)
    .filter(Boolean)
    .map((part) => Number(part));
  if (values.some((value) => !Number.isInteger(value) || value < 1 || value > 100)) {
    return "bad";
  }
  return [...new Set(values)].sort((left, right) => left - right);
}

type SubDraft = {
  scope: BudgetScope;
  key: string;
  monthly: string;
  daily_usd: number | null;
  weekly_usd: number | null;
};

function subsFrom(status: BudgetStatusDto | null): SubDraft[] {
  return (status?.sub_budgets ?? []).map((sub) => ({
    scope: sub.scope,
    key: sub.key,
    monthly: moneyText(sub.monthly_usd),
    daily_usd: sub.daily_usd ?? null,
    weekly_usd: sub.weekly_usd ?? null,
  }));
}

export function BudgetPanel({
  status,
  saving,
  onSave,
}: {
  status: BudgetStatusDto | null;
  saving: boolean;
  onSave: (config: BudgetConfig) => void;
}) {
  const [monthly, setMonthly] = useState("");
  const [daily, setDaily] = useState("");
  const [weekly, setWeekly] = useState("");
  const [percents, setPercents] = useState("");
  const [overrun, setOverrun] = useState(false);
  const [symbol, setSymbol] = useState("");
  const [fx, setFx] = useState("");
  const [subs, setSubs] = useState<SubDraft[]>([]);
  const [synced, setSynced] = useState("");
  const signature = status
    ? JSON.stringify([
        status.monthly_budget,
        status.daily_budget,
        status.weekly_budget,
        status.alert_percents,
        status.warn_month_end_overrun,
        status.display_symbol,
        status.display_fx,
        status.sub_budgets,
      ])
    : "";
  if (status && signature !== synced) {
    setSynced(signature);
    setMonthly(moneyText(status.monthly_budget));
    setDaily(moneyText(status.daily_budget));
    setWeekly(moneyText(status.weekly_budget));
    setPercents((status.alert_percents ?? []).join(", "));
    setOverrun(status.warn_month_end_overrun === true);
    setSymbol(status.display_symbol ?? "");
    setFx(moneyText(status.display_fx));
    setSubs(subsFrom(status));
  }

  const percentUsed = status?.percent_used ?? null;
  const tone = progressTone(percentUsed);
  const barWidth = percentUsed == null ? 0 : Math.min(100, percentUsed);

  function submit() {
    const monthlyUsd = parseMoney(monthly);
    const dailyUsd = parseMoney(daily);
    const weeklyUsd = parseMoney(weekly);
    const fxValue = parseMoney(fx);
    const alertPercents = parsePercents(percents);
    if (
      monthlyUsd === "bad" ||
      dailyUsd === "bad" ||
      weeklyUsd === "bad" ||
      fxValue === "bad" ||
      alertPercents === "bad"
    ) {
      return;
    }
    const subBudgets: SubBudget[] = [];
    for (const sub of subs) {
      const key = sub.key.trim();
      if (key === "") {
        continue;
      }
      const cap = parseMoney(sub.monthly);
      if (cap === "bad") {
        return;
      }
      subBudgets.push({
        scope: sub.scope,
        key,
        daily_usd: sub.daily_usd,
        weekly_usd: sub.weekly_usd,
        monthly_usd: cap,
      });
    }
    onSave({
      monthly_usd: monthlyUsd,
      daily_usd: dailyUsd,
      weekly_usd: weeklyUsd,
      sub_budgets: subBudgets,
      alert_percents: alertPercents,
      warn_month_end_overrun: overrun,
      display_symbol: symbol.trim() === "" ? null : symbol.trim(),
      display_fx: fxValue,
    });
  }

  return (
    <section className="panel" id="settings-budget">
      <div className="panel-head">
        <div>
          <h2>{t("预算与提醒")}</h2>
          <p className="panel-note">
            {t("日 / 周 / 月各自到档提醒一次。存储和比较始终是美元。展示币种只改界面上的数字。")}</p>
        </div>
        <Button variant="accent" disabled={saving} onClick={submit}>
          {saving ? t("保存中…") : t("保存")}
        </Button>
      </div>
      <div className="settings-rows">
        <Field
          label={t("今日上限（美元）")}
          type="number"
          min="0"
          step="any"
          value={daily}
          onChange={(event) => setDaily(event.target.value)}
        />
        <Field
          label={t("本周上限（美元）")}
          type="number"
          min="0"
          step="any"
          value={weekly}
          onChange={(event) => setWeekly(event.target.value)}
        />
        <Field
          label={t("月度预算（美元）")}
          type="number"
          min="0"
          step="any"
          placeholder={t("不设置则不提醒")}
          value={monthly}
          onChange={(event) => setMonthly(event.target.value)}
        />
        <Field
          label={t("提醒百分比")}
          placeholder={t("留空则 50, 80, 100")}
          value={percents}
          onChange={(event) => setPercents(event.target.value)}
        />
        <Field
          label={t("展示符号")}
          placeholder={t("例如 ¥")}
          value={symbol}
          onChange={(event) => setSymbol(event.target.value)}
        />
        <Field
          label={t("展示汇率（乘在美元上）")}
          type="number"
          min="0"
          step="any"
          value={fx}
          onChange={(event) => setFx(event.target.value)}
        />
        <button
          type="button"
          className={["custom-quota-switch", overrun ? "is-on" : "is-off"].join(" ")}
          role="switch"
          aria-checked={overrun}
          aria-label={t("月末超支预警")}
          onClick={() => setOverrun((current) => !current)}
        >
          {overrun ? t("月末超支预警已开") : t("月末超支预警已关")}
        </button>
      </div>
      <div className="settings-rows">
        {subs.map((sub, index) => (
          <div className="settings-row" key={`${sub.scope}-${index}`}>
            <select
              aria-label={t("子预算范围")}
              value={sub.scope}
              onChange={(event) => {
                const scope = event.target.value === "project" ? "project" : "source";
                setSubs((current) =>
                  current.map((item, itemIndex) =>
                    itemIndex === index ? { ...item, scope } : item,
                  ),
                );
              }}
            >
              <option value="source">{t("来源")}</option>
              <option value="project">{t("项目")}</option>
            </select>
            <Field
              label={t("名称")}
              value={sub.key}
              onChange={(event) =>
                setSubs((current) =>
                  current.map((item, itemIndex) =>
                    itemIndex === index ? { ...item, key: event.target.value } : item,
                  ),
                )
              }
            />
            <Field
              label={t("月上限（美元）")}
              type="number"
              min="0"
              step="any"
              value={sub.monthly}
              onChange={(event) =>
                setSubs((current) =>
                  current.map((item, itemIndex) =>
                    itemIndex === index ? { ...item, monthly: event.target.value } : item,
                  ),
                )
              }
            />
            <Button
              onClick={() =>
                setSubs((current) => current.filter((_, itemIndex) => itemIndex !== index))
              }
            >
              {t("移除")}</Button>
          </div>
        ))}
        <Button
          onClick={() =>
            setSubs((current) => [
              ...current,
              { scope: "source", key: "", monthly: "", daily_usd: null, weekly_usd: null },
            ])
          }
        >
          {t("添加子预算")}</Button>
      </div>
      {status ? (
        <div className="budget-status">
          <div className="budget-bar" aria-hidden="true">
            <i className={`budget-bar-fill ${tone}`} style={{ width: `${barWidth}%` }} />
          </div>
          <dl className="budget-metrics">
            <div>
              <dt>{t("本月（")}{status.month}{t("）已花费")}</dt>
              <dd>
                {formatDisplayMoney(
                  status.display_month_to_date_cost,
                  status.month_to_date_cost,
                  status.unpriced,
                  status.display_fx,
                  status.display_symbol,
                )}
              </dd>
            </div>
            <div>
              <dt>{t("预算额")}</dt>
              <dd>
                {formatDisplayMoney(
                  status.display_monthly_budget,
                  status.monthly_budget,
                  false,
                  status.display_fx,
                  status.display_symbol,
                )}
              </dd>
            </div>
            <div>
              <dt>{t("预算进度")}</dt>
              <dd>{percentUsed != null ? `${percentUsed.toFixed(1)}%` : t("未设置预算")}</dd>
            </div>
            <div>
              <dt>{t("本月进度")}</dt>
              <dd>
                {t("第 {elapsed} / {total} 天", {
                  elapsed: status.days_elapsed,
                  total: status.days_in_month,
                })}</dd>
            </div>
          </dl>
        </div>
      ) : null}
    </section>
  );
}
