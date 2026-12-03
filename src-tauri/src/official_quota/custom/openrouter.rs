//! OpenRouter 额度预设（常规已用 / 上限型）。
//!
//! 请求 `GET {api_base}/credits`（Bearer Management Key），读取 `data.total_credits`
//! 与 `data.total_usage`（美元）；若网关返回单 key 口径 `data.{usage, limit}` 也一并兼容。

use serde_json::Value;

use crate::domain::OfficialQuotaWindow;

use super::QuotaRequest;

const WHO: &str = "OpenRouter 额度接口";

pub fn urls(base: &str) -> Vec<QuotaRequest> {
    let api_base = if base.ends_with("/api") {
        format!("{base}/v1")
    } else {
        format!("{base}/api/v1")
    };
    vec![QuotaRequest {
        url: format!("{api_base}/credits"),
        required: true,
    }]
}

pub fn parse(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    let raw = bodies.first().copied().unwrap_or_default();
    if raw.trim().is_empty() {
        return Err(format!("{WHO}返回了空响应，请确认 base URL 与预设类型"));
    }
    let root: Value = serde_json::from_str(raw).map_err(|_| {
        format!("{WHO}返回的不是合法 JSON（多半是网页或登录页），请确认 base URL 与预设类型")
    })?;
    if let Some(err_msg) = root
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Err(err_msg.to_string());
    }
    let scope = root
        .get("data")
        .filter(|node| node.is_object())
        .unwrap_or(&root);
    let used = number(scope, "total_usage")
        .or_else(|| number(scope, "usage"))
        .ok_or_else(|| {
            format!("{WHO}里没有 total_usage，请确认使用的是具备读取额度权限的 OpenRouter 密钥")
        })?;
    let limit = number(scope, "total_credits")
        .or_else(|| number(scope, "limit"))
        .filter(|value| *value > 0.0);

    Ok(vec![OfficialQuotaWindow {
        kind: "billing_cycle".to_string(),
        label: "总量".to_string(),
        used_percent: limit.map(|cap| (used / cap * 100.0).clamp(0.0, 100.0)),
        resets_at: None,
        used_amount: Some(used),
        limit_amount: limit,
        remaining_amount: None,
        currency: Some("USD".to_string()),
        ..Default::default()
    }])
}

fn number(value: &Value, key: &str) -> Option<f64> {
    let node = value.get(key)?;
    node.as_f64()
        .or_else(|| node.as_str().and_then(|text| text.trim().parse().ok()))
        .filter(|value: &f64| value.is_finite())
}
