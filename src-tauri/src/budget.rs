//! 月度预算阈值：按自然月（本地时区）汇总费用，达到 50/80/100% 时发本地系统通知。
//! 仅本地估算，非官方账单；不访问网络，不上报数据。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Datelike, Local, NaiveDate, SecondsFormat, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::domain::{BudgetConfig, BudgetStatusDto, Filter, PriceTable};
use crate::query;

mod alerts;
#[cfg(test)]
pub(crate) use alerts::{prepare_budget_alerts, BudgetSpend, PeriodAmounts};

/// 达到这些百分比时各提醒一次（按自然月重置）。
pub const THRESHOLDS: [u32; 3] = [50, 80, 100];

pub fn load_config(path: &Path) -> BudgetConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_config(path: &Path, config: &BudgetConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

/// 已通知过的阈值，按月重置；避免同一档位每次 ingest 都重复弹通知。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NotifyState {
    #[serde(default)]
    pub month: String,
    #[serde(default)]
    pub notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub day: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub day_notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub week: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub week_notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub overrun_month: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub subs: BTreeMap<String, SubLatch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SubLatch {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    day: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    day_notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    week: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    week_notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    month: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    month_notified: Vec<u32>,
}

pub(crate) fn load_notify_state(path: &Path) -> NotifyState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub(crate) fn save_notify_state(path: &Path, state: &NotifyState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn local_month_filter(now: DateTime<Local>) -> Filter {
    let date = now.date_naive();
    let start =
        NaiveDate::from_ymd_opt(date.year(), date.month(), 1).expect("first day of month is valid");
    period_filter(start, now)
}

pub fn local_day_filter(now: DateTime<Local>) -> Filter {
    period_filter(now.date_naive(), now)
}

/// 周一起算的本机自然周，到 `now` 为止。
pub fn local_week_filter(now: DateTime<Local>) -> Filter {
    let monday =
        now.date_naive() - chrono::Duration::days(now.weekday().num_days_from_monday() as i64);
    period_filter(monday, now)
}

fn period_filter(start: NaiveDate, now: DateTime<Local>) -> Filter {
    let start = start
        .and_hms_milli_opt(0, 0, 0, 0)
        .expect("local midnight is valid");
    Filter {
        from: Some(to_utc_z(local_or_now(start, now))),
        to: Some(to_utc_z(now)),
        sources: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        providers: Vec::new(),
    }
}

fn local_or_now(naive: chrono::NaiveDateTime, now: DateTime<Local>) -> DateTime<Local> {
    naive
        .and_local_timezone(Local)
        .earliest()
        .or_else(|| naive.and_local_timezone(Local).latest())
        .unwrap_or(now)
}

fn to_utc_z(dt: DateTime<Local>) -> String {
    dt.with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn days_in_month(year: i32, month: u32) -> i64 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .expect("next month boundary is valid");
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("first day of month is valid");
    (next - first).num_days()
}

pub fn status(
    conn: &Connection,
    prices: &PriceTable,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> Result<BudgetStatusDto, String> {
    let filter = local_month_filter(now);
    let overview = query::overview(conn, &filter, prices)?;
    Ok(status_from_overview(&overview, config, now))
}

pub(crate) fn status_from_overview(
    overview: &crate::domain::OverviewDto,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> BudgetStatusDto {
    let date = now.date_naive();
    let days_elapsed = date.day() as i64;
    let total_days = days_in_month(date.year(), date.month());
    let daily_average = overview
        .cost
        .map(|amount| amount / days_elapsed.max(1) as f64);
    let projected = daily_average.map(|avg| avg * total_days as f64);
    let percent_used = match (overview.cost, config.monthly_usd) {
        (Some(cost), Some(budget)) if budget > 0.0 => Some(cost / budget * 100.0),
        _ => None,
    };
    let percent_projected = match (projected, config.monthly_usd) {
        (Some(proj), Some(budget)) if budget > 0.0 => Some(proj / budget * 100.0),
        _ => None,
    };
    let month_to_date_cost = overview.cost.unwrap_or(0.0);
    let fx = config.display_fx.filter(|rate| *rate > 0.0);
    let display_symbol = config
        .display_symbol
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    BudgetStatusDto {
        monthly_budget: config.monthly_usd,
        month: date.format("%Y-%m").to_string(),
        days_elapsed,
        days_in_month: total_days,
        month_to_date_cost,
        unpriced: overview.unpriced,
        projected_month_cost: projected,
        percent_used,
        percent_projected,
        thresholds: alerts::alert_percents(config),
        daily_budget: config.daily_usd.filter(|value| *value > 0.0),
        weekly_budget: config.weekly_usd.filter(|value| *value > 0.0),
        sub_budgets: config.sub_budgets.clone(),
        alert_percents: config.alert_percents.clone(),
        warn_month_end_overrun: config.warn_month_end_overrun,
        display_symbol,
        display_fx: fx,
        display_month_to_date_cost: fx.map(|rate| month_to_date_cost * rate),
        display_monthly_budget: fx.and_then(|rate| config.monthly_usd.map(|budget| budget * rate)),
    }
}

/// 没有任何正数上限时跳过，避免无谓的费用查询。
pub fn should_check_budget(config: &BudgetConfig) -> bool {
    positive(config.daily_usd)
        || positive(config.weekly_usd)
        || positive(config.monthly_usd)
        || config.sub_budgets.iter().any(|sub| {
            positive(sub.daily_usd) || positive(sub.weekly_usd) || positive(sub.monthly_usd)
        })
}

fn positive(value: Option<f64>) -> bool {
    matches!(value, Some(amount) if amount > 0.0)
}

/// 本次用量百分比相比“已通知过的阈值”，新跨过（且尚未通知过）的阈值，按百分比升序返回。
/// 纯函数，不涉及月份重置逻辑（由调用方决定传入的 `already_notified` 是否要按新月清空）。
pub fn thresholds_to_notify(percent_used: f64, already_notified: &[u32]) -> Vec<u32> {
    THRESHOLDS
        .iter()
        .copied()
        .filter(|threshold| {
            percent_used >= *threshold as f64 && !already_notified.contains(threshold)
        })
        .collect()
}

/// 根据已落盘的通知状态和本月用量百分比，算出本次应通知的阈值以及写回磁盘的新状态。
/// 跨月时先清空 `notified`；未跨过任何新阈值时返回原状态（仅月份对齐）。
#[cfg(test)]
pub(crate) fn prepare_notifications(
    mut state: NotifyState,
    month: &str,
    percent_used: f64,
) -> (NotifyState, Vec<u32>) {
    if state.month != month {
        state.month = month.to_string();
        state.notified.clear();
    }
    let crossed = thresholds_to_notify(percent_used, &state.notified);
    for threshold in &crossed {
        if !state.notified.contains(threshold) {
            state.notified.push(*threshold);
        }
    }
    (state, crossed)
}

/// 摄取完成后调用：若配置了月度预算且本月用量新跨过阈值，则发一次本地系统通知。
/// 未配置预算时直接跳过，不产生任何额外查询开销。
pub fn check_and_notify<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    conn: &Connection,
    prices: &PriceTable,
    config_path: &Path,
    notify_state_path: &Path,
) -> Result<(), String> {
    let config = load_config(config_path);
    if !should_check_budget(&config) {
        return Ok(());
    }
    let now = Local::now();
    let spend = alerts::budget_spend(conn, prices, &config, now)?;
    let state = load_notify_state(notify_state_path);
    let (next_state, alerts) = alerts::prepare_budget_alerts(state, &config, &spend);
    if alerts.is_empty() {
        return Ok(());
    }
    let monthly: Vec<_> = alerts
        .iter()
        .filter(|alert| alert.scope == "total" && alert.period == "month")
        .collect();
    if let Some(highest) = monthly.iter().max_by_key(|alert| alert.percent) {
        let budget = config.monthly_usd.unwrap_or(0.0);
        let body = format!(
            "本月 AI 使用费用已达预算的 {}%（${:.2} / ${budget:.2}）",
            highest.percent, spend.month_usd
        );
        send_notification(app, "预算提醒", &body);
    }
    for alert in alerts
        .iter()
        .filter(|alert| !(alert.scope == "total" && alert.period == "month"))
    {
        send_notification(app, "预算提醒", &alerts::alert_body(alert, &spend, &config));
    }
    save_notify_state(notify_state_path, &next_state)
}

fn send_notification<R: tauri::Runtime>(app: &tauri::AppHandle<R>, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}
