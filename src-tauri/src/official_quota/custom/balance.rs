//! 纯余额预设：DeepSeek、硅基流动、Moonshot。
//!
//! 接口只给「还剩多少钱」。不把剩余塞进已用，否则进度条会画反。
//! 窗口 `kind = balance`，不进托盘百分比标题。

use serde_json::Value;

use crate::domain::OfficialQuotaWindow;

use super::{origin_of_normalized, QuotaRequest};

pub fn deepseek_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{}/user/balance", origin_of_normalized(base)),
        required: true,
    }]
}

pub fn siliconflow_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{}/v1/user/info", origin_of_normalized(base)),
        required: true,
    }]
}

pub fn moonshot_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{}/v1/users/me/balance", origin_of_normalized(base)),
        required: true,
    }]
}

pub fn parse_deepseek(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    let root = read_json(
        bodies.first().copied().unwrap_or_default(),
        "DeepSeek 余额接口",
    )?;
    let infos = root
        .get("balance_infos")
        .and_then(Value::as_array)
        .ok_or_else(|| "DeepSeek 余额接口里没有 balance_infos".to_string())?;
    let mut windows = Vec::new();
    for info in infos {
        let Some(remaining) = number(info, "total_balance") else {
            continue;
        };
        let currency = info
            .get("currency")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_uppercase());
        windows.push(balance_window(remaining, currency));
    }
    if windows.is_empty() {
        return Err("DeepSeek 余额接口里没有可用的余额".to_string());
    }
    Ok(windows)
}

pub fn parse_siliconflow(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    let root = read_json(
        bodies.first().copied().unwrap_or_default(),
        "硅基流动账号接口",
    )?;
    let data = root.get("data").unwrap_or(&root);
    let remaining =
        number(data, "balance").ok_or_else(|| "硅基流动账号接口里没有 balance".to_string())?;
    Ok(vec![balance_window(remaining, Some("CNY".to_string()))])
}

pub fn parse_moonshot(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    let root = read_json(
        bodies.first().copied().unwrap_or_default(),
        "Moonshot 余额接口",
    )?;
    let data = root.get("data").unwrap_or(&root);
    let remaining = number(data, "available_balance")
        .ok_or_else(|| "Moonshot 余额接口里没有 available_balance".to_string())?;
    Ok(vec![balance_window(remaining, Some("CNY".to_string()))])
}

fn balance_window(remaining: f64, currency: Option<String>) -> OfficialQuotaWindow {
    OfficialQuotaWindow {
        kind: "balance".to_string(),
        label: "余额".to_string(),
        used_percent: None,
        resets_at: None,
        used_amount: None,
        limit_amount: None,
        currency,
        remaining_amount: Some(remaining),
        ..Default::default()
    }
}

fn read_json(raw: &str, who: &str) -> Result<Value, String> {
    if raw.trim().is_empty() {
        return Err(format!("{who}返回了空响应，请确认 base URL 与预设类型"));
    }
    serde_json::from_str(raw).map_err(|_| {
        format!("{who}返回的不是合法 JSON（多半是网页或登录页），请确认 base URL 与预设类型")
    })
}

fn number(value: &Value, key: &str) -> Option<f64> {
    match value.get(key)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}
