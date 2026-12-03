//! 纯余额型自定义提供商预设（ADR 0033）：DeepSeek、硅基流动（SiliconFlow）、Moonshot。
//!
//! 三家余额接口只返回当前剩余可用金额，不给总额上限与重置周期；因此统一产出
//! `remaining_amount` + `currency`、`used_percent = None` 的纯余额窗口，
//! 不伪造百分比、不画反向进度条、不参与托盘最紧重置窗竞选。

use serde_json::Value;

use crate::domain::OfficialQuotaWindow;

use super::QuotaRequest;

pub fn deepseek_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{base}/user/balance"),
        required: true,
    }]
}

pub fn deepseek_parse(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    const WHO: &str = "DeepSeek 余额接口";
    let root = read_json(bodies.first().copied().unwrap_or_default(), WHO)?;
    let infos = root
        .get("balance_infos")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{WHO}里没有 balance_infos，请确认 base URL 与预设类型"))?;

    let multi = infos.len() > 1;
    let mut windows = Vec::new();
    for item in infos {
        let Some(total) = number(item, "total_balance") else {
            continue;
        };
        let currency = text(item, "currency")
            .map(|c| c.to_ascii_uppercase())
            .or_else(|| Some("CNY".to_string()));
        let code = currency.as_deref().unwrap_or("CNY");
        let (kind, label) = if multi {
            (
                format!("balance_{}", code.to_ascii_lowercase()),
                format!("余额 {code}"),
            )
        } else {
            ("balance".to_string(), "余额".to_string())
        };
        windows.push(OfficialQuotaWindow {
            kind,
            label,
            remaining_amount: Some(total),
            currency,
            ..Default::default()
        });
    }
    if windows.is_empty() {
        return Err(format!("{WHO}里没有可用的 total_balance"));
    }
    Ok(windows)
}

pub fn siliconflow_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{base}/v1/user/info"),
        required: true,
    }]
}

pub fn siliconflow_parse(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    const WHO: &str = "硅基流动用户信息接口";
    let root = read_json(bodies.first().copied().unwrap_or_default(), WHO)?;
    if root.get("status").and_then(Value::as_bool) == Some(false) {
        let msg = text(&root, "message").unwrap_or("接口返回了失败状态");
        return Err(msg.to_string());
    }
    let data = root
        .get("data")
        .filter(|node| node.is_object())
        .ok_or_else(|| format!("{WHO}里没有 data，请确认 base URL 与预设类型"))?;
    let balance = number(data, "totalBalance")
        .or_else(|| number(data, "balance"))
        .ok_or_else(|| format!("{WHO}里没有 totalBalance"))?;
    let currency = text(data, "currency")
        .map(|c| c.to_ascii_uppercase())
        .or_else(|| Some("CNY".to_string()));

    Ok(vec![OfficialQuotaWindow {
        kind: "balance".to_string(),
        label: "余额".to_string(),
        remaining_amount: Some(balance),
        currency,
        ..Default::default()
    }])
}

pub fn moonshot_urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{base}/v1/users/me/balance"),
        required: true,
    }]
}

pub fn moonshot_parse(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    const WHO: &str = "Moonshot 余额接口";
    let root = read_json(bodies.first().copied().unwrap_or_default(), WHO)?;
    if root.get("status").and_then(Value::as_bool) == Some(false) {
        let msg = text(&root, "scode")
            .or_else(|| text(&root, "message"))
            .unwrap_or("接口返回了失败状态");
        return Err(msg.to_string());
    }
    let data = root
        .get("data")
        .filter(|node| node.is_object())
        .ok_or_else(|| format!("{WHO}里没有 data，请确认 base URL 与预设类型"))?;
    let balance = number(data, "available_balance")
        .or_else(|| number(data, "cash_balance"))
        .ok_or_else(|| format!("{WHO}里没有 available_balance"))?;
    let currency = text(data, "currency")
        .map(|c| c.to_ascii_uppercase())
        .or_else(|| Some("CNY".to_string()));

    Ok(vec![OfficialQuotaWindow {
        kind: "balance".to_string(),
        label: "余额".to_string(),
        remaining_amount: Some(balance),
        currency,
        ..Default::default()
    }])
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
    let node = value.get(key)?;
    node.as_f64()
        .or_else(|| node.as_str().and_then(|text| text.trim().parse().ok()))
        .filter(|value: &f64| value.is_finite())
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}
