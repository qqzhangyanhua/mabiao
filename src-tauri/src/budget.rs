//! 多维预算与提醒：支持日 / 周 / 月预算、按来源或按项目子预算、自定义告警阈值与月末超支预测提醒。
//! 仅本地估算，非官方账单；存储与计算一律采用原始美元口径，显示货币/汇率仅用于通知与界面格式化。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, SecondsFormat, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::domain::{
    BudgetConfig, BudgetPeriod, BudgetScopeDimension, BudgetStatusDto, Filter, PriceTable,
    SubBudgetStatusDto,
};
use crate::query;

/// 默认告警阈值（百分比），当配置未自定义阈值时生效。
pub const THRESHOLDS: [u32; 3] = [50, 80, 100];
/// 月末预计超支提醒的最小已过天数（避免月初 1-4 天样本过少导致噪声告警）。
pub const PROJECTED_OVERRUN_MIN_DAYS: i64 = 5;

pub fn normalize_thresholds(raw: &[u32]) -> Vec<u32> {
    let mut values: Vec<u32> = raw
        .iter()
        .copied()
        .filter(|value| (1..=100).contains(value))
        .collect();
    values.sort_unstable();
    values.dedup();
    if values.is_empty() {
        THRESHOLDS.to_vec()
    } else {
        values
    }
}

pub fn load_config(path: &Path) -> BudgetConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_config(path: &Path, config: &BudgetConfig) -> Result<(), String> {
    let sanitized = sanitize_config(config)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn sanitize_optional_limit(value: Option<f64>, label: &str) -> Result<Option<f64>, String> {
    match value {
        None => Ok(None),
        Some(v) if !v.is_finite() || v < 0.0 => Err(format!("{label}不能为负数")),
        Some(v) => Ok(Some(v)),
    }
}

fn sanitize_config(config: &BudgetConfig) -> Result<BudgetConfig, String> {
    let monthly_usd = sanitize_optional_limit(config.monthly_usd, "月度预算")?;
    let daily_usd = sanitize_optional_limit(config.daily_usd, "每日预算")?;
    let weekly_usd = sanitize_optional_limit(config.weekly_usd, "每周预算")?;
    let alert_thresholds = if config.alert_thresholds.is_empty() {
        Vec::new()
    } else {
        normalize_thresholds(&config.alert_thresholds)
    };
    let mut sub_budgets = Vec::new();
    for rule in &config.sub_budgets {
        let target = rule.target.trim().to_string();
        if target.is_empty() {
            return Err("子预算目标不能为空".to_string());
        }
        if !rule.limit_usd.is_finite() || rule.limit_usd <= 0.0 {
            return Err("子预算上限必须大于 0".to_string());
        }
        let id = if rule.id.trim().is_empty() {
            format!(
                "{}:{}:{}",
                dimension_key(rule.dimension),
                period_key_tag(rule.period),
                target
            )
        } else {
            rule.id.trim().to_string()
        };
        sub_budgets.push(crate::domain::SubBudgetRule {
            id,
            dimension: rule.dimension,
            target,
            period: rule.period,
            limit_usd: rule.limit_usd,
        });
    }
    let display_currency_symbol = config
        .display_currency_symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let display_currency_rate = match config.display_currency_rate {
        None => None,
        Some(rate) if !rate.is_finite() || rate <= 0.0 => {
            return Err("展示汇率必须大于 0".to_string());
        }
        Some(rate) => Some(rate),
    };
    Ok(BudgetConfig {
        monthly_usd,
        daily_usd,
        weekly_usd,
        alert_thresholds,
        projected_overrun_alert: config.projected_overrun_alert,
        sub_budgets,
        display_currency_symbol,
        display_currency_rate,
    })
}

fn dimension_key(dimension: BudgetScopeDimension) -> &'static str {
    match dimension {
        BudgetScopeDimension::Source => "source",
        BudgetScopeDimension::Project => "project",
    }
}

fn period_key_tag(period: BudgetPeriod) -> &'static str {
    match period {
        BudgetPeriod::Day => "day",
        BudgetPeriod::Week => "week",
        BudgetPeriod::Month => "month",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScopeNotifyEntry {
    #[serde(default)]
    pub period_key: String,
    #[serde(default)]
    pub notified: Vec<u32>,
    #[serde(default)]
    pub projected_notified: bool,
}

/// 已通知过的阈值状态，按各自周期重置；兼容旧版仅含 `month` + `notified` 的 JSON。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NotifyState {
    #[serde(default)]
    pub month: String,
    #[serde(default)]
    pub notified: Vec<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scopes: BTreeMap<String, ScopeNotifyEntry>,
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

pub fn local_day_filter(now: DateTime<Local>) -> Filter {
    let start = now
        .date_naive()
        .and_hms_milli_opt(0, 0, 0, 0)
        .expect("local midnight is valid");
    range_filter(start, now)
}

pub fn local_week_filter(now: DateTime<Local>) -> Filter {
    let date = now.date_naive();
    let offset = i64::from(date.weekday().num_days_from_monday());
    let monday = date - Duration::days(offset);
    let start = monday
        .and_hms_milli_opt(0, 0, 0, 0)
        .expect("local midnight is valid");
    range_filter(start, now)
}

pub fn local_month_filter(now: DateTime<Local>) -> Filter {
    let date = now.date_naive();
    let start = NaiveDate::from_ymd_opt(date.year(), date.month(), 1)
        .expect("first day of month is valid")
        .and_hms_milli_opt(0, 0, 0, 0)
        .expect("local midnight is valid");
    range_filter(start, now)
}

fn range_filter(start: chrono::NaiveDateTime, now: DateTime<Local>) -> Filter {
    Filter {
        from: Some(to_utc_z(local_or_now(start, now))),
        to: Some(to_utc_z(now)),
        sources: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        providers: Vec::new(),
    }
}

fn filter_for_period(period: BudgetPeriod, now: DateTime<Local>) -> Filter {
    match period {
        BudgetPeriod::Day => local_day_filter(now),
        BudgetPeriod::Week => local_week_filter(now),
        BudgetPeriod::Month => local_month_filter(now),
    }
}

fn period_key(period: BudgetPeriod, now: DateTime<Local>) -> String {
    let date = now.date_naive();
    match period {
        BudgetPeriod::Day => date.format("%Y-%m-%d").to_string(),
        BudgetPeriod::Week => {
            let iso = date.iso_week();
            format!("{:04}-W{:02}", iso.year(), iso.week())
        }
        BudgetPeriod::Month => date.format("%Y-%m").to_string(),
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
    let month_overview = query::overview(conn, &local_month_filter(now), prices)?;
    let day_overview = query::overview(conn, &local_day_filter(now), prices)?;
    let week_overview = query::overview(conn, &local_week_filter(now), prices)?;
    let mut dto =
        status_from_overviews(&month_overview, &day_overview, &week_overview, config, now);
    dto.sub_budgets = evaluate_sub_budgets(
        conn,
        |filter| query::overview(conn, filter, prices),
        config,
        now,
    )?;
    Ok(dto)
}

/// 供 `overview_bundle` 复用已安装好的单价临时表，避免重复 `install_prices`。
pub(crate) fn status_installed(
    conn: &Connection,
    config: &BudgetConfig,
    now: DateTime<Local>,
    eval_overview: impl Fn(&Connection, &Filter) -> Result<crate::domain::OverviewDto, String>,
) -> Result<BudgetStatusDto, String> {
    let month_overview = eval_overview(conn, &local_month_filter(now))?;
    let day_overview = eval_overview(conn, &local_day_filter(now))?;
    let week_overview = eval_overview(conn, &local_week_filter(now))?;
    let mut dto =
        status_from_overviews(&month_overview, &day_overview, &week_overview, config, now);
    dto.sub_budgets =
        evaluate_sub_budgets(conn, |filter| eval_overview(conn, filter), config, now)?;
    Ok(dto)
}

fn evaluate_sub_budgets(
    _conn: &Connection,
    eval: impl Fn(&Filter) -> Result<crate::domain::OverviewDto, String>,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> Result<Vec<SubBudgetStatusDto>, String> {
    let mut out = Vec::with_capacity(config.sub_budgets.len());
    for rule in &config.sub_budgets {
        let mut filter = filter_for_period(rule.period, now);
        match rule.dimension {
            BudgetScopeDimension::Source => filter.sources.push(rule.target.clone()),
            BudgetScopeDimension::Project => filter.projects.push(rule.target.clone()),
        }
        let overview = eval(&filter)?;
        let spent_usd = overview.cost.unwrap_or(0.0);
        let percent_used = if rule.limit_usd > 0.0 {
            overview.cost.map(|c| c / rule.limit_usd * 100.0)
        } else {
            None
        };
        out.push(SubBudgetStatusDto {
            id: rule.id.clone(),
            dimension: rule.dimension,
            target: rule.target.clone(),
            period: rule.period,
            limit_usd: rule.limit_usd,
            spent_usd,
            unpriced: overview.unpriced,
            percent_used,
        });
    }
    Ok(out)
}

fn status_from_overviews(
    month_overview: &crate::domain::OverviewDto,
    day_overview: &crate::domain::OverviewDto,
    week_overview: &crate::domain::OverviewDto,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> BudgetStatusDto {
    let date = now.date_naive();
    let days_elapsed = date.day() as i64;
    let total_days = days_in_month(date.year(), date.month());
    let daily_average = month_overview
        .cost
        .map(|amount| amount / days_elapsed.max(1) as f64);
    let projected = daily_average.map(|avg| avg * total_days as f64);
    let percent_used = match (month_overview.cost, config.monthly_usd) {
        (Some(cost), Some(budget)) if budget > 0.0 => Some(cost / budget * 100.0),
        _ => None,
    };
    let percent_projected = match (projected, config.monthly_usd) {
        (Some(proj), Some(budget)) if budget > 0.0 => Some(proj / budget * 100.0),
        _ => None,
    };
    let daily_percent_used = match (day_overview.cost, config.daily_usd) {
        (Some(cost), Some(budget)) if budget > 0.0 => Some(cost / budget * 100.0),
        _ => None,
    };
    let weekly_percent_used = match (week_overview.cost, config.weekly_usd) {
        (Some(cost), Some(budget)) if budget > 0.0 => Some(cost / budget * 100.0),
        _ => None,
    };
    BudgetStatusDto {
        monthly_budget: config.monthly_usd,
        month: date.format("%Y-%m").to_string(),
        days_elapsed,
        days_in_month: total_days,
        month_to_date_cost: month_overview.cost.unwrap_or(0.0),
        unpriced: month_overview.unpriced,
        projected_month_cost: projected,
        percent_used,
        percent_projected,
        thresholds: normalize_thresholds(&config.alert_thresholds),
        daily_budget: config.daily_usd,
        today_cost: day_overview.cost.unwrap_or(0.0),
        daily_percent_used,
        weekly_budget: config.weekly_usd,
        week_to_date_cost: week_overview.cost.unwrap_or(0.0),
        weekly_percent_used,
        projected_overrun_alert: config.projected_overrun_alert,
        sub_budgets: Vec::new(),
        display_currency_symbol: config.display_currency_symbol.clone(),
        display_currency_rate: config.display_currency_rate,
    }
}

/// 任一维度配置了正数预算上限时即需要执行预算告警检查。
pub fn should_check_budget(config: &BudgetConfig) -> bool {
    matches!(config.monthly_usd, Some(b) if b > 0.0)
        || matches!(config.daily_usd, Some(b) if b > 0.0)
        || matches!(config.weekly_usd, Some(b) if b > 0.0)
        || config.sub_budgets.iter().any(|rule| rule.limit_usd > 0.0)
}

/// 本次用量百分比相比“已通知过的阈值”，新跨过（且尚未通知过）的阈值，按百分比升序返回。
pub fn thresholds_to_notify(percent_used: f64, already_notified: &[u32]) -> Vec<u32> {
    thresholds_to_notify_with(percent_used, already_notified, &THRESHOLDS)
}

pub fn thresholds_to_notify_with(
    percent_used: f64,
    already_notified: &[u32],
    thresholds: &[u32],
) -> Vec<u32> {
    thresholds
        .iter()
        .copied()
        .filter(|threshold| {
            percent_used >= f64::from(*threshold) && !already_notified.contains(threshold)
        })
        .collect()
}

/// 兼容旧版月度单维度通知准备接口。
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

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetAlert {
    pub scope: String,
    pub body: String,
}

fn format_display_money(usd: f64, config: &BudgetConfig) -> String {
    let symbol = config
        .display_currency_symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("$");
    let rate = config
        .display_currency_rate
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(1.0);
    format!("{symbol}{:.2}", usd * rate)
}

fn check_scope_threshold(
    state: &mut NotifyState,
    scope_key: &str,
    period: &str,
    percent: f64,
    thresholds: &[u32],
) -> Option<u32> {
    let entry = state.scopes.entry(scope_key.to_string()).or_default();
    if entry.period_key != period {
        entry.period_key = period.to_string();
        entry.notified.clear();
        entry.projected_notified = false;
    }
    let crossed = thresholds_to_notify_with(percent, &entry.notified, thresholds);
    for threshold in &crossed {
        if !entry.notified.contains(threshold) {
            entry.notified.push(*threshold);
        }
    }
    crossed.into_iter().max()
}

pub(crate) fn prepare_all_notifications(
    mut state: NotifyState,
    dto: &BudgetStatusDto,
    config: &BudgetConfig,
    now: DateTime<Local>,
) -> (NotifyState, Vec<BudgetAlert>) {
    let thresholds = normalize_thresholds(&config.alert_thresholds);
    let mut alerts = Vec::new();

    // 迁移旧版顶层 month / notified 到 scopes["month"]，避免升级后当月重复提醒。
    if !state.month.is_empty() && !state.scopes.contains_key("month") {
        state.scopes.insert(
            "month".to_string(),
            ScopeNotifyEntry {
                period_key: state.month.clone(),
                notified: state.notified.clone(),
                projected_notified: false,
            },
        );
    }

    // 1. 月度总预算
    if let (Some(limit), Some(percent)) =
        (dto.monthly_budget.filter(|v| *v > 0.0), dto.percent_used)
    {
        let month_key = period_key(BudgetPeriod::Month, now);
        if let Some(highest) =
            check_scope_threshold(&mut state, "month", &month_key, percent, &thresholds)
        {
            alerts.push(BudgetAlert {
                scope: "month".to_string(),
                body: format!(
                    "本月 AI 使用费用已达预算的 {highest}%（{} / {}）",
                    format_display_money(dto.month_to_date_cost, config),
                    format_display_money(limit, config)
                ),
            });
        }
        if let Some(entry) = state.scopes.get("month") {
            state.month = entry.period_key.clone();
            state.notified = entry.notified.clone();
        }
    }

    // 2. 月末预计超支提醒（本月满 5 天且预测 >= 100%，每月最多一次）
    if config.projected_overrun_alert && dto.days_elapsed >= PROJECTED_OVERRUN_MIN_DAYS {
        if let (Some(limit), Some(projected), Some(pct_proj)) = (
            dto.monthly_budget.filter(|v| *v > 0.0),
            dto.projected_month_cost,
            dto.percent_projected,
        ) {
            if pct_proj >= 100.0 {
                let month_key = period_key(BudgetPeriod::Month, now);
                let entry = state
                    .scopes
                    .entry("projected_overrun".to_string())
                    .or_default();
                if entry.period_key != month_key {
                    entry.period_key = month_key;
                    entry.notified.clear();
                    entry.projected_notified = false;
                }
                if !entry.projected_notified {
                    entry.projected_notified = true;
                    alerts.push(BudgetAlert {
                        scope: "projected_overrun".to_string(),
                        body: format!(
                            "按当前日均估算，本月 AI 费用预计将达 {}（预算 {} 的 {:.0}%）",
                            format_display_money(projected, config),
                            format_display_money(limit, config),
                            pct_proj
                        ),
                    });
                }
            }
        }
    }

    // 3. 每日总预算
    if let (Some(limit), Some(percent)) = (
        dto.daily_budget.filter(|v| *v > 0.0),
        dto.daily_percent_used,
    ) {
        let day_key = period_key(BudgetPeriod::Day, now);
        if let Some(highest) =
            check_scope_threshold(&mut state, "day", &day_key, percent, &thresholds)
        {
            alerts.push(BudgetAlert {
                scope: "day".to_string(),
                body: format!(
                    "今日 AI 使用费用已达日预算的 {highest}%（{} / {}）",
                    format_display_money(dto.today_cost, config),
                    format_display_money(limit, config)
                ),
            });
        }
    }

    // 4. 每周总预算
    if let (Some(limit), Some(percent)) = (
        dto.weekly_budget.filter(|v| *v > 0.0),
        dto.weekly_percent_used,
    ) {
        let week_key = period_key(BudgetPeriod::Week, now);
        if let Some(highest) =
            check_scope_threshold(&mut state, "week", &week_key, percent, &thresholds)
        {
            alerts.push(BudgetAlert {
                scope: "week".to_string(),
                body: format!(
                    "本周 AI 使用费用已达周预算的 {highest}%（{} / {}）",
                    format_display_money(dto.week_to_date_cost, config),
                    format_display_money(limit, config)
                ),
            });
        }
    }

    // 5. 按来源 / 按项目子预算
    for sub in &dto.sub_budgets {
        let Some(percent) = sub.percent_used else {
            continue;
        };
        if sub.limit_usd <= 0.0 {
            continue;
        }
        let scope_key = format!("sub:{}", sub.id);
        let p_key = period_key(sub.period, now);
        if let Some(highest) =
            check_scope_threshold(&mut state, &scope_key, &p_key, percent, &thresholds)
        {
            let period_label = match sub.period {
                BudgetPeriod::Day => "今日",
                BudgetPeriod::Week => "本周",
                BudgetPeriod::Month => "本月",
            };
            let dim_label = match sub.dimension {
                BudgetScopeDimension::Source => "来源",
                BudgetScopeDimension::Project => "项目",
            };
            alerts.push(BudgetAlert {
                scope: scope_key,
                body: format!(
                    "{period_label}{dim_label}「{}」费用已达子预算的 {highest}%（{} / {}）",
                    sub.target,
                    format_display_money(sub.spent_usd, config),
                    format_display_money(sub.limit_usd, config)
                ),
            });
        }
    }

    (state, alerts)
}

pub fn check_and_notify_with_sink(
    conn: &Connection,
    prices: &PriceTable,
    config: &BudgetConfig,
    notify_state_path: &Path,
    now: DateTime<Local>,
    mut send: impl FnMut(&str, &str),
) -> Result<Vec<BudgetAlert>, String> {
    if !should_check_budget(config) {
        return Ok(Vec::new());
    }
    let dto = status(conn, prices, config, now)?;
    let state = load_notify_state(notify_state_path);
    let (next_state, alerts) = prepare_all_notifications(state.clone(), &dto, config, now);
    if alerts.is_empty() {
        if next_state != state {
            save_notify_state(notify_state_path, &next_state)?;
        }
        return Ok(Vec::new());
    }
    for alert in &alerts {
        send("预算提醒", &alert.body);
    }
    save_notify_state(notify_state_path, &next_state)?;
    Ok(alerts)
}

/// 摄取完成后调用：若配置了任一维度预算且新跨过阈值或触发超支预测，则发本地系统通知。
pub fn check_and_notify<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    conn: &Connection,
    prices: &PriceTable,
    config_path: &Path,
    notify_state_path: &Path,
) -> Result<(), String> {
    let config = load_config(config_path);
    check_and_notify_with_sink(
        conn,
        prices,
        &config,
        notify_state_path,
        Local::now(),
        |title, body| send_notification(app, title, body),
    )
    .map(|_| ())
}

fn send_notification<R: tauri::Runtime>(app: &tauri::AppHandle<R>, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}
