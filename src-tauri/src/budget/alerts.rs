//! 日 / 周 / 月预算各报一次。周期钥匙变了才清空已报档位。

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Local};
use rusqlite::Connection;

use crate::domain::{BudgetConfig, BudgetScope, Filter, PriceTable, SubBudget};
use crate::query;

use super::{
    local_day_filter, local_month_filter, local_week_filter, NotifyState, SubLatch, THRESHOLDS,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BudgetSpend {
    pub day_usd: f64,
    pub week_usd: f64,
    pub month_usd: f64,
    pub days_elapsed: i64,
    pub days_in_month: i64,
    pub day_key: String,
    pub week_key: String,
    pub month_key: String,
    pub by_source: BTreeMap<String, PeriodAmounts>,
    pub by_project: BTreeMap<String, PeriodAmounts>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PeriodAmounts {
    pub day_usd: f64,
    pub week_usd: f64,
    pub month_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BudgetAlert {
    pub scope: String,
    pub key: String,
    pub period: String,
    pub percent: u32,
    /// 触发这条提醒时，该范围自己的花费。月度正文用它，不用全部来源的合计。
    pub spent_usd: f64,
}

/// 日 / 周 / 月各自只报一次。跨过的档位记进对应周期的钥匙里，周期钥匙变了就清空。
/// 月末超支要满 5 天且线性外推到 100% 才报，同一个月只报一次。
pub(crate) fn prepare_budget_alerts(
    mut state: NotifyState,
    config: &BudgetConfig,
    spend: &BudgetSpend,
) -> (NotifyState, Vec<BudgetAlert>) {
    let percents = alert_percents(config);
    let mut alerts = Vec::new();
    alerts.extend(take_period(
        PeriodHit {
            cap: config.daily_usd,
            spent: spend.day_usd,
            period_key: &spend.day_key,
            stored_key: &mut state.day,
            notified: &mut state.day_notified,
            scope: "total",
            key: "",
            period: "day",
        },
        &percents,
    ));
    alerts.extend(take_period(
        PeriodHit {
            cap: config.weekly_usd,
            spent: spend.week_usd,
            period_key: &spend.week_key,
            stored_key: &mut state.week,
            notified: &mut state.week_notified,
            scope: "total",
            key: "",
            period: "week",
        },
        &percents,
    ));
    alerts.extend(take_period(
        PeriodHit {
            cap: config.monthly_usd,
            spent: spend.month_usd,
            period_key: &spend.month_key,
            stored_key: &mut state.month,
            notified: &mut state.notified,
            scope: "total",
            key: "",
            period: "month",
        },
        &percents,
    ));
    for sub in &config.sub_budgets {
        let amounts = match sub.scope {
            BudgetScope::Source => spend.by_source.get(&sub.key),
            BudgetScope::Project => spend.by_project.get(&sub.key),
        };
        let Some(amounts) = amounts else { continue };
        let latch_key = format!("{}:{}", scope_name(sub.scope), sub.key);
        let latch = state.subs.entry(latch_key).or_default();
        push_sub_periods(&mut alerts, latch, sub, amounts, spend, &percents);
    }
    if let Some(alert) = take_overrun(&mut state, config, spend) {
        alerts.push(alert);
    }
    (state, alerts)
}

fn push_sub_periods(
    alerts: &mut Vec<BudgetAlert>,
    latch: &mut SubLatch,
    sub: &SubBudget,
    amounts: &PeriodAmounts,
    spend: &BudgetSpend,
    percents: &[u32],
) {
    let scope = scope_name(sub.scope);
    alerts.extend(take_period(
        PeriodHit {
            cap: sub.daily_usd,
            spent: amounts.day_usd,
            period_key: &spend.day_key,
            stored_key: &mut latch.day,
            notified: &mut latch.day_notified,
            scope,
            key: &sub.key,
            period: "day",
        },
        percents,
    ));
    alerts.extend(take_period(
        PeriodHit {
            cap: sub.weekly_usd,
            spent: amounts.week_usd,
            period_key: &spend.week_key,
            stored_key: &mut latch.week,
            notified: &mut latch.week_notified,
            scope,
            key: &sub.key,
            period: "week",
        },
        percents,
    ));
    alerts.extend(take_period(
        PeriodHit {
            cap: sub.monthly_usd,
            spent: amounts.month_usd,
            period_key: &spend.month_key,
            stored_key: &mut latch.month,
            notified: &mut latch.month_notified,
            scope,
            key: &sub.key,
            period: "month",
        },
        percents,
    ));
}

pub(super) fn alert_percents(config: &BudgetConfig) -> Vec<u32> {
    let mut values: Vec<u32> = config
        .alert_percents
        .iter()
        .copied()
        .filter(|value| (1..=100).contains(value))
        .collect();
    if values.is_empty() {
        return THRESHOLDS.to_vec();
    }
    values.sort_unstable();
    values.dedup();
    values
}

struct PeriodHit<'a> {
    cap: Option<f64>,
    spent: f64,
    period_key: &'a str,
    stored_key: &'a mut String,
    notified: &'a mut Vec<u32>,
    scope: &'a str,
    key: &'a str,
    period: &'a str,
}

fn take_period(hit: PeriodHit<'_>, percents: &[u32]) -> Vec<BudgetAlert> {
    let Some(cap) = hit.cap.filter(|value| *value > 0.0) else {
        return Vec::new();
    };
    if hit.stored_key != hit.period_key {
        *hit.stored_key = hit.period_key.to_string();
        hit.notified.clear();
    }
    let percent_used = hit.spent / cap * 100.0;
    let crossed: Vec<u32> = percents
        .iter()
        .copied()
        .filter(|threshold| percent_used >= *threshold as f64 && !hit.notified.contains(threshold))
        .collect();
    hit.notified.extend(crossed.iter().copied());
    crossed
        .into_iter()
        .map(|percent| BudgetAlert {
            scope: hit.scope.to_string(),
            key: hit.key.to_string(),
            period: hit.period.to_string(),
            percent,
            spent_usd: hit.spent,
        })
        .collect()
}

fn take_overrun(
    state: &mut NotifyState,
    config: &BudgetConfig,
    spend: &BudgetSpend,
) -> Option<BudgetAlert> {
    if !config.warn_month_end_overrun || spend.days_elapsed < 5 || spend.days_in_month <= 0 {
        return None;
    }
    let cap = config.monthly_usd.filter(|value| *value > 0.0)?;
    let projected = spend.month_usd / spend.days_elapsed.max(1) as f64 * spend.days_in_month as f64;
    if projected < cap || state.overrun_month == spend.month_key {
        return None;
    }
    state.overrun_month = spend.month_key.clone();
    Some(BudgetAlert {
        scope: "total".to_string(),
        key: String::new(),
        period: "month_end".to_string(),
        percent: 100,
        spent_usd: spend.month_usd,
    })
}

fn scope_name(scope: BudgetScope) -> &'static str {
    match scope {
        BudgetScope::Source => "source",
        BudgetScope::Project => "project",
    }
}

pub(crate) fn alert_body(alert: &BudgetAlert, config: &BudgetConfig) -> String {
    let who = if alert.key.is_empty() {
        String::new()
    } else {
        format!("{} ", alert.key)
    };
    match alert.period.as_str() {
        "month_end" => format!(
            "按当前速度，本月费用会超过月度预算 ${:.2}",
            config.monthly_usd.unwrap_or(0.0)
        ),
        "day" => format!("{who}今日费用已达预算的 {}%", alert.percent),
        "week" => format!("{who}本周费用已达预算的 {}%", alert.percent),
        "month" => format!(
            "{who}本月费用已达预算的 {}%（${:.2}）",
            alert.percent, alert.spent_usd
        ),
        _ => format!("{who}费用已达预算的 {}%", alert.percent),
    }
}

pub(super) fn budget_spend(
    conn: &Connection,
    prices: &PriceTable,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> Result<BudgetSpend, String> {
    let date = now.date_naive();
    let month = query::overview(conn, &local_month_filter(now), prices)?;
    let day = query::overview(conn, &local_day_filter(now), prices)?;
    let week = query::overview(conn, &local_week_filter(now), prices)?;
    let mut by_source = BTreeMap::new();
    let mut by_project = BTreeMap::new();
    for sub in &config.sub_budgets {
        let amounts = period_amounts(conn, prices, now, sub)?;
        match sub.scope {
            BudgetScope::Source => {
                by_source.insert(sub.key.clone(), amounts);
            }
            BudgetScope::Project => {
                by_project.insert(sub.key.clone(), amounts);
            }
        }
    }
    let monday = date - chrono::Duration::days(now.weekday().num_days_from_monday() as i64);
    Ok(BudgetSpend {
        day_usd: day.cost.unwrap_or(0.0),
        week_usd: week.cost.unwrap_or(0.0),
        month_usd: month.cost.unwrap_or(0.0),
        days_elapsed: date.day() as i64,
        days_in_month: super::days_in_month(date.year(), date.month()),
        day_key: date.format("%Y-%m-%d").to_string(),
        week_key: monday.format("%Y-%m-%d").to_string(),
        month_key: date.format("%Y-%m").to_string(),
        by_source,
        by_project,
    })
}

fn period_amounts(
    conn: &Connection,
    prices: &PriceTable,
    now: DateTime<Local>,
    sub: &SubBudget,
) -> Result<PeriodAmounts, String> {
    let cost = |mut filter: Filter| {
        match sub.scope {
            BudgetScope::Source => filter.sources = vec![sub.key.clone()],
            BudgetScope::Project => filter.projects = vec![sub.key.clone()],
        }
        query::overview(conn, &filter, prices).map(|overview| overview.cost.unwrap_or(0.0))
    };
    Ok(PeriodAmounts {
        day_usd: cost(local_day_filter(now))?,
        week_usd: cost(local_week_filter(now))?,
        month_usd: cost(local_month_filter(now))?,
    })
}
