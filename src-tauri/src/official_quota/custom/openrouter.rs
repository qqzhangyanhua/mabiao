//! OpenRouter 额度。
//!
//! `GET {origin}/api/v1/key`，Bearer。`usage` / `limit` 是美元；
//! `limit_remaining` 是剩余。没有重置时间，不进托盘百分比标题。

use serde_json::Value;

use crate::domain::OfficialQuotaWindow;

use super::{origin_of_normalized, QuotaRequest};

const WHO: &str = "OpenRouter key 接口";

pub fn urls(base: &str) -> Vec<QuotaRequest> {
    vec![QuotaRequest {
        url: format!("{}/api/v1/key", origin_of_normalized(base)),
        required: true,
    }]
}

pub fn parse(bodies: &[&str]) -> Result<Vec<OfficialQuotaWindow>, String> {
    let root = read_json(bodies.first().copied().unwrap_or_default())?;
    let data = root.get("data").unwrap_or(&root);
    let used = number(data, "usage")
        .ok_or_else(|| format!("{WHO}里没有 usage，这个地址可能不是 OpenRouter 的 key 接口"))?;
    let limit = number(data, "limit").filter(|value| *value > 0.0);
    let remaining = number(data, "limit_remaining");
    Ok(vec![OfficialQuotaWindow {
        kind: "billing_cycle".to_string(),
        label: "总量".to_string(),
        used_percent: limit.map(|limit| (used / limit * 100.0).clamp(0.0, 100.0)),
        resets_at: None,
        used_amount: Some(used),
        limit_amount: limit,
        currency: Some("USD".to_string()),
        remaining_amount: remaining,
        ..Default::default()
    }])
}

fn read_json(raw: &str) -> Result<Value, String> {
    if raw.trim().is_empty() {
        return Err(format!("{WHO}返回了空响应，请确认 base URL 与预设类型"));
    }
    serde_json::from_str(raw).map_err(|_| {
        format!("{WHO}返回的不是合法 JSON（多半是网页或登录页），请确认 base URL 与预设类型")
    })
}

fn number(value: &Value, key: &str) -> Option<f64> {
    match value.get(key)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}
