//! 已知固定窗口的长度。旧缓存没有 `window_seconds` 时按窗口种类补上；
//! 没有重置时间、或 OpenCode 滚动窗，保持空。

use chrono::{DateTime, Months};

use super::OfficialQuotaWindow;

pub const FIVE_HOURS: u64 = 18_000;
pub const ONE_DAY: u64 = 86_400;
pub const ONE_WEEK: u64 = 604_800;

pub fn window_seconds_from_i64(seconds: Option<i64>) -> Option<u64> {
    let secs = u64::try_from(seconds?).ok()?;
    (secs > 0).then_some(secs)
}

/// `acct:<slug>:<hex>` 取 slug。`custom:` 不剥前缀。
pub fn provider_family(provider: &str) -> &str {
    let rest = provider.strip_prefix("acct:").unwrap_or(provider);
    rest.split(':')
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(rest)
}

pub fn finalize_windows(provider: &str, windows: &mut [OfficialQuotaWindow]) {
    let family = provider_family(provider);
    for window in windows {
        finalize_window_seconds(family, window);
    }
}

pub fn stamp_quota_windows(
    provider: &str,
    mut windows: Vec<OfficialQuotaWindow>,
) -> Vec<OfficialQuotaWindow> {
    finalize_windows(provider, &mut windows);
    windows
}

pub fn finalize_window_seconds(family: &str, window: &mut OfficialQuotaWindow) {
    if !has_reset(window) || is_rolling(family, &window.kind) {
        window.window_seconds = None;
        return;
    }
    if window.window_seconds.is_some_and(|secs| secs > 0) {
        return;
    }
    let resets_at = window.resets_at.as_deref().unwrap_or("");
    window.window_seconds = known_window_seconds(family, &window.kind, resets_at);
}

fn has_reset(window: &OfficialQuotaWindow) -> bool {
    window
        .resets_at
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
}

fn is_rolling(family: &str, kind: &str) -> bool {
    kind == "rolling" || (family == "opencode" && kind == "session")
}

fn known_window_seconds(family: &str, kind: &str, resets_at: &str) -> Option<u64> {
    if is_five_hour(kind) {
        return Some(FIVE_HOURS);
    }
    if is_weekly(kind) {
        return Some(ONE_WEEK);
    }
    if kind == "daily" || kind.ends_with("_daily") {
        return Some(ONE_DAY);
    }
    if kind == "monthly" || kind == "mcp_month" || kind.ends_with("_monthly") {
        return calendar_month_seconds(resets_at);
    }
    if let Some(hours) = scaled_suffix(kind, "hours_") {
        return hours.checked_mul(3600);
    }
    if let Some(days) = scaled_suffix(kind, "days_") {
        return days.checked_mul(ONE_DAY);
    }
    if let Some(minutes) = scaled_suffix(kind, "minutes_") {
        return minutes.checked_mul(60);
    }
    match (family, kind) {
        ("cursor", "billing_cycle" | "auto" | "api" | "on_demand") => {
            calendar_month_seconds(resets_at)
        }
        ("grok", "on_demand" | "product_grokbuild") => Some(ONE_WEEK),
        ("copilot", "credits" | "chat" | "completions") => calendar_month_seconds(resets_at),
        _ => None,
    }
}

fn is_five_hour(kind: &str) -> bool {
    kind == "session_5h"
        || kind == "five_hour"
        || kind == "gemini_5h"
        || kind.ends_with("_5h")
        || kind.ends_with("_five_hour")
}

fn is_weekly(kind: &str) -> bool {
    kind == "weekly"
        || kind == "gemini_weekly"
        || kind.starts_with("weekly_")
        || kind.ends_with("_weekly")
}

fn scaled_suffix(kind: &str, marker: &str) -> Option<u64> {
    let index = kind.rfind(marker)?;
    if index > 0 && kind.as_bytes().get(index - 1) != Some(&b'_') {
        return None;
    }
    let count: u64 = kind[index + marker.len()..].parse().ok()?;
    (count > 0).then_some(count)
}

fn calendar_month_seconds(resets_at: &str) -> Option<u64> {
    let end = DateTime::parse_from_rfc3339(resets_at).ok()?;
    let start = end.checked_sub_months(Months::new(1))?;
    let secs = (end - start).num_seconds();
    u64::try_from(secs).ok().filter(|secs| *secs > 0)
}
