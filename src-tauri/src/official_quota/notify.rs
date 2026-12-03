use std::fs;
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{
    normalize_alert_thresholds, OfficialQuotaConfig, OfficialQuotaDto, OfficialQuotaFreshness,
};
use crate::official_quota::load_config;

pub const THRESHOLDS: [u32; 2] = [80, 100];
const RECHARGE_DROP_POINTS: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaAlertKind {
    Threshold,
    ResetSoon,
    LowBalance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotifyKey {
    pub provider: String,
    pub window_kind: String,
    pub resets_at: String,
    #[serde(default)]
    pub notified: Vec<u32>,
    #[serde(default)]
    pub renew_reminded: bool,
    #[serde(default)]
    pub low_balance_notified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NotifyState {
    #[serde(default)]
    pub entries: Vec<NotifyKey>,
}

pub fn load_notify_state(path: &Path) -> NotifyState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_notify_state(path: &Path, state: &NotifyState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuotaAlert {
    pub provider: String,
    pub label: String,
    pub threshold: u32,
    pub used_percent: f64,
    pub remaining_amount: Option<f64>,
    pub low_balance_threshold: Option<f64>,
    pub currency: Option<String>,
    pub kind: QuotaAlertKind,
}

pub fn prepare_notifications(
    state: NotifyState,
    dto: &OfficialQuotaDto,
) -> (NotifyState, Vec<QuotaAlert>) {
    prepare_notifications_with(state, dto, &OfficialQuotaConfig::default(), Utc::now())
}

pub fn prepare_notifications_with(
    state: NotifyState,
    dto: &OfficialQuotaDto,
    config: &OfficialQuotaConfig,
    now: DateTime<Utc>,
) -> (NotifyState, Vec<QuotaAlert>) {
    // 总开关同时管住内置和自定义：用户不必在两个地方关提醒。
    if !dto.alerts_enabled || !config.alerts_enabled {
        return (state, Vec::new());
    }
    let thresholds = normalize_alert_thresholds(&config.alert_thresholds);
    let mut next = state;
    let mut alerts = Vec::new();
    for row in &dto.rows {
        if row.freshness != OfficialQuotaFreshness::Official {
            continue;
        }
        for window in &row.windows {
            if let Some(low_limit) = row
                .low_balance_threshold
                .filter(|v| v.is_finite() && *v >= 0.0)
            {
                let effective_remaining = window.remaining_amount.or_else(|| {
                    match (window.used_amount, window.limit_amount) {
                        (Some(used), Some(limit)) => Some((limit - used).max(0.0)),
                        _ => None,
                    }
                });
                if let Some(remaining) = effective_remaining.filter(|v| v.is_finite()) {
                    let resets_at = window.resets_at.as_deref().unwrap_or("");
                    if remaining <= low_limit {
                        if !low_balance_notified(&next, &row.provider, &window.kind, resets_at) {
                            alerts.push(QuotaAlert {
                                provider: row.application.clone(),
                                label: window.label.clone(),
                                threshold: 0,
                                used_percent: window.used_percent.unwrap_or(0.0),
                                remaining_amount: Some(remaining),
                                low_balance_threshold: Some(low_limit),
                                currency: window.currency.clone(),
                                kind: QuotaAlertKind::LowBalance,
                            });
                            set_low_balance_notified(
                                &mut next,
                                &row.provider,
                                &window.kind,
                                resets_at,
                                true,
                            );
                        }
                    } else {
                        set_low_balance_notified(
                            &mut next,
                            &row.provider,
                            &window.kind,
                            resets_at,
                            false,
                        );
                    }
                }
            }

            let Some(percent) = window.used_percent.filter(|v| v.is_finite()) else {
                continue;
            };
            // 自定义提供商常常给不出重置时间（OpenAI 兼容计费就是这样）。
            // 有百分比仍然走阈值档；记录上次水位，回落 >= 5 个百分点视为已充值并解锁档位。
            // 内置账号仍然要求重置时间：Cursor Auto 那种长期 100% 的窗口
            // 没有周期，放行会在升级后把一堆陈年满格一次弹完。
            let is_custom_unreset =
                window.resets_at.is_none() && super::custom::is_custom_id(&row.provider);
            let resets_at = match window.resets_at.as_deref() {
                Some(value) => value,
                None if is_custom_unreset => "",
                None => continue,
            };
            if is_custom_unreset {
                apply_unreset_percent_water_level(&mut next, &row.provider, &window.kind, percent);
            }
            let crossed = thresholds_to_notify_with(
                percent,
                existing(&next, &row.provider, &window.kind, resets_at),
                &thresholds,
            );
            if let Some(highest) = crossed.iter().copied().max() {
                alerts.push(QuotaAlert {
                    provider: row.application.clone(),
                    label: window.label.clone(),
                    threshold: highest,
                    used_percent: percent,
                    remaining_amount: None,
                    low_balance_threshold: None,
                    currency: None,
                    kind: QuotaAlertKind::Threshold,
                });
                upsert(
                    &mut next,
                    &row.provider,
                    &window.kind,
                    resets_at,
                    &crossed,
                    false,
                );
            }
            if should_remind_reset(config, window.kind.as_str(), percent, resets_at, now)
                && !renew_reminded(&next, &row.provider, &window.kind, resets_at)
            {
                alerts.push(QuotaAlert {
                    provider: row.application.clone(),
                    label: window.label.clone(),
                    threshold: 0,
                    used_percent: percent,
                    remaining_amount: None,
                    low_balance_threshold: None,
                    currency: None,
                    kind: QuotaAlertKind::ResetSoon,
                });
                upsert(&mut next, &row.provider, &window.kind, resets_at, &[], true);
            }
        }
    }
    (next, alerts)
}

pub fn thresholds_to_notify(percent_used: f64, already_notified: &[u32]) -> Vec<u32> {
    thresholds_to_notify_with(percent_used, already_notified, &THRESHOLDS)
}

fn thresholds_to_notify_with(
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

/// 5 小时窗重置太勤，不当「还剩很多」提醒。周 / 月 / 预算窗才提醒。
pub fn is_short_quota_window(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    kind.contains("5h") || kind.contains("five_hour") || kind.starts_with("session")
}

fn should_remind_reset(
    config: &OfficialQuotaConfig,
    kind: &str,
    used_percent: f64,
    resets_at: &str,
    now: DateTime<Utc>,
) -> bool {
    if config.reset_reminder_hours == 0 || resets_at.is_empty() || is_short_quota_window(kind) {
        return false;
    }
    if used_percent >= f64::from(config.reset_reminder_max_used_percent) {
        return false;
    }
    let Ok(reset) = DateTime::parse_from_rfc3339(resets_at) else {
        return false;
    };
    let reset = reset.with_timezone(&Utc);
    let remaining = reset - now;
    remaining > Duration::zero()
        && remaining <= Duration::hours(i64::from(config.reset_reminder_hours))
}

fn existing<'a>(
    state: &'a NotifyState,
    provider: &str,
    window_kind: &str,
    resets_at: &str,
) -> &'a [u32] {
    state
        .entries
        .iter()
        .find(|entry| {
            entry.provider == provider
                && entry.window_kind == window_kind
                && entry.resets_at == resets_at
        })
        .map(|entry| entry.notified.as_slice())
        .unwrap_or(&[])
}

fn renew_reminded(state: &NotifyState, provider: &str, window_kind: &str, resets_at: &str) -> bool {
    state.entries.iter().any(|entry| {
        entry.provider == provider
            && entry.window_kind == window_kind
            && entry.resets_at == resets_at
            && entry.renew_reminded
    })
}

fn upsert(
    state: &mut NotifyState,
    provider: &str,
    window_kind: &str,
    resets_at: &str,
    crossed: &[u32],
    renew: bool,
) {
    if let Some(entry) = state.entries.iter_mut().find(|entry| {
        entry.provider == provider
            && entry.window_kind == window_kind
            && entry.resets_at == resets_at
    }) {
        for threshold in crossed {
            if !entry.notified.contains(threshold) {
                entry.notified.push(*threshold);
            }
        }
        entry.renew_reminded |= renew;
    } else {
        state.entries.push(NotifyKey {
            provider: provider.to_string(),
            window_kind: window_kind.to_string(),
            resets_at: resets_at.to_string(),
            notified: crossed.to_vec(),
            renew_reminded: renew,
            low_balance_notified: false,
            last_used_percent: None,
        });
    }
}

fn low_balance_notified(
    state: &NotifyState,
    provider: &str,
    window_kind: &str,
    resets_at: &str,
) -> bool {
    state.entries.iter().any(|entry| {
        entry.provider == provider
            && entry.window_kind == window_kind
            && entry.resets_at == resets_at
            && entry.low_balance_notified
    })
}

fn set_low_balance_notified(
    state: &mut NotifyState,
    provider: &str,
    window_kind: &str,
    resets_at: &str,
    notified: bool,
) {
    if let Some(entry) = state.entries.iter_mut().find(|entry| {
        entry.provider == provider
            && entry.window_kind == window_kind
            && entry.resets_at == resets_at
    }) {
        entry.low_balance_notified = notified;
    } else if notified {
        state.entries.push(NotifyKey {
            provider: provider.to_string(),
            window_kind: window_kind.to_string(),
            resets_at: resets_at.to_string(),
            notified: Vec::new(),
            renew_reminded: false,
            low_balance_notified: true,
            last_used_percent: None,
        });
    }
}

fn apply_unreset_percent_water_level(
    state: &mut NotifyState,
    provider: &str,
    window_kind: &str,
    percent: f64,
) {
    if let Some(entry) = state.entries.iter_mut().find(|entry| {
        entry.provider == provider && entry.window_kind == window_kind && entry.resets_at.is_empty()
    }) {
        match entry.last_used_percent {
            Some(prev) if prev - percent >= RECHARGE_DROP_POINTS - 1e-9 => {
                entry
                    .notified
                    .retain(|&threshold| f64::from(threshold) <= percent);
                entry.last_used_percent = Some(percent);
            }
            Some(prev) => {
                if percent > prev {
                    entry.last_used_percent = Some(percent);
                }
            }
            None => {
                entry.last_used_percent = Some(percent);
            }
        }
    } else {
        state.entries.push(NotifyKey {
            provider: provider.to_string(),
            window_kind: window_kind.to_string(),
            resets_at: String::new(),
            notified: Vec::new(),
            renew_reminded: false,
            low_balance_notified: false,
            last_used_percent: Some(percent),
        });
    }
}

fn format_alert_money(value: f64, currency: Option<&str>) -> String {
    match currency.map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) if c.eq_ignore_ascii_case("USD") => format!("${value:.2}"),
        Some(c) if c.eq_ignore_ascii_case("CNY") => format!("¥{value:.2}"),
        Some(c) if c.eq_ignore_ascii_case("EUR") => format!("€{value:.2}"),
        Some(c) if c.eq_ignore_ascii_case("GBP") => format!("£{value:.2}"),
        Some(c) => format!("{value:.2} {}", c.to_ascii_uppercase()),
        None => format!("{value:.2}"),
    }
}

pub fn format_alert_body(alert: &QuotaAlert) -> String {
    match alert.kind {
        QuotaAlertKind::Threshold => format!(
            "{} {} 已达 {}%（当前 {:.0}%）",
            alert.provider, alert.label, alert.threshold, alert.used_percent
        ),
        QuotaAlertKind::ResetSoon => format!(
            "{} {} 还剩 {:.0}% 没用，即将重置",
            alert.provider,
            alert.label,
            100.0 - alert.used_percent
        ),
        QuotaAlertKind::LowBalance => format!(
            "{} {} 余额不足：当前剩余 {}（告警线 {}）",
            alert.provider,
            alert.label,
            format_alert_money(
                alert.remaining_amount.unwrap_or(0.0),
                alert.currency.as_deref()
            ),
            format_alert_money(
                alert.low_balance_threshold.unwrap_or(0.0),
                alert.currency.as_deref(),
            ),
        ),
    }
}

/// 串行化读-判-发-写告警状态，由调用方注入时钟与推送通道（桌面端走系统通知，测试注入收集器）。
pub fn check_and_notify_with_sink(
    dto: &OfficialQuotaDto,
    config: &OfficialQuotaConfig,
    notify_state_path: &Path,
    now: DateTime<Utc>,
    mut send: impl FnMut(&QuotaAlert, &str, &str),
) -> Result<Vec<QuotaAlert>, String> {
    if !config.alerts_enabled {
        return Ok(Vec::new());
    }
    // 读-判-写这份状态文件必须串行：几路并发进来会各自读到同一份旧状态，同一条提醒弹好几次。
    static NOTIFY_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _serial = NOTIFY_STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let state = load_notify_state(notify_state_path);
    let (next, alerts) = prepare_notifications_with(state.clone(), dto, config, now);
    if alerts.is_empty() {
        if next != state {
            save_notify_state(notify_state_path, &next)?;
        }
        return Ok(Vec::new());
    }
    for alert in &alerts {
        let body = format_alert_body(alert);
        send(alert, "官方额度提醒", &body);
    }
    save_notify_state(notify_state_path, &next)?;
    Ok(alerts)
}

pub fn check_and_notify<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    dto: &OfficialQuotaDto,
    config_path: &Path,
    notify_state_path: &Path,
) -> Result<(), String> {
    let config = load_config(config_path);
    check_and_notify_with_config(app, dto, &config, notify_state_path)
}

pub fn check_and_notify_with_config<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    dto: &OfficialQuotaDto,
    config: &OfficialQuotaConfig,
    notify_state_path: &Path,
) -> Result<(), String> {
    check_and_notify_with_sink(
        dto,
        config,
        notify_state_path,
        Utc::now(),
        |_, title, body| send_notification(app, title, body),
    )
    .map(|_| ())
}

pub(crate) fn send_notification<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    title: &str,
    body: &str,
) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}
