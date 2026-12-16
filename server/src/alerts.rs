//! 团队预算与群机器人通知。载荷只有聚合数字和管理网页哈希链接。
//!
//! 配置 Webhook 时拒绝回环、私有网段和链路本地地址。测试发送只接受固定的回环白名单桩，
//! 由服务端直接返回四家模板，不向外发请求。

use std::net::IpAddr;

use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::auth::AdminAccount;
use crate::error::{ApiJson, AppError};
use crate::AppState;

/// 集成测试用来接收通知的回环桩。配置接口仍然拒绝它。
pub const TEST_STUB_URL: &str = "http://127.0.0.1:9/mabiao-alert-stub";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
pub struct BudgetRow {
    pub id: i64,
    pub project_id: Option<i64>,
    pub monthly_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct WebhookRow {
    pub id: i64,
    pub provider: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct BudgetRequest {
    pub project_id: Option<i64>,
    pub monthly_usd: f64,
}

#[derive(Debug, Deserialize)]
pub struct WebhookRequest {
    pub provider: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct AlertTestRequest {
    pub provider: String,
    pub url: String,
    pub project_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AlertTestResponse {
    pub budget: Value,
    pub weekly: Value,
}

#[derive(Debug, Clone, Copy)]
pub struct AlertFacts {
    pub cost: f64,
    pub tokens: i64,
    pub threshold: Option<f64>,
}

pub fn reject_webhook_url(url: &str) -> Result<(), AppError> {
    if url == TEST_STUB_URL || blocked_webhook_host(url) {
        return Err(AppError::invalid("拒绝回环、私有网段和链路本地地址")
            .with_reason("webhook_address_rejected"));
    }
    Ok(())
}

pub fn blocked_webhook_host(url: &str) -> bool {
    match webhook_host(url) {
        Some(host) => host_is_blocked(host),
        None => true,
    }
}

/// 只认 `http(s)://[userinfo@]host[:port]/...`。userinfo 不参与主机截取，没有主机算拦截。
fn webhook_host(raw: &str) -> Option<&str> {
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))?;
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|part| !part.is_empty())?;
    let host_port = match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    };
    let host = if let Some(inside) = host_port.strip_prefix('[') {
        inside.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn host_is_blocked(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || host.eq_ignore_ascii_case("localhost.localdomain")
    {
        return true;
    }
    let host = host.split_once('%').map(|(ip, _)| ip).unwrap_or(host);
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => v4_blocked(ip),
        Ok(IpAddr::V6(ip)) => match ip.to_ipv4_mapped() {
            Some(v4) => v4_blocked(v4),
            None => {
                ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_unique_local()
                    || ip.is_unicast_link_local()
            }
        },
        Err(_) => false,
    }
}

fn v4_blocked(ip: std::net::Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
}

pub fn provider_ok(provider: &str) -> bool {
    matches!(provider, "feishu" | "wecom" | "dingtalk" | "slack")
}

pub fn budget_text(link: &str, facts: AlertFacts) -> String {
    let threshold = facts
        .threshold
        .map(|value| format!("{value:.2}"))
        .unwrap_or_else(|| "未设置".to_string());
    format!(
        "码表预算告警\n本月统一费用 {:.2} 美元，阈值 {threshold} 美元，token {}。\n{link}",
        facts.cost, facts.tokens
    )
}

pub fn weekly_text(link: &str, facts: AlertFacts) -> String {
    format!(
        "码表周报\n近 7 日统一费用 {:.2} 美元，token {}。\n{link}",
        facts.cost, facts.tokens
    )
}

pub fn envelope(provider: &str, text: &str) -> Value {
    match provider {
        "feishu" => json!({"msg_type": "text", "content": {"text": text}}),
        "wecom" | "dingtalk" => json!({"msgtype": "text", "text": {"content": text}}),
        "slack" => json!({"text": text}),
        _ => json!({"text": text}),
    }
}

fn link_for(project_id: Option<i64>) -> String {
    match project_id {
        Some(id) => format!("#/project/{id}"),
        None => "#/overview".to_string(),
    }
}

pub async fn facts_for(
    pool: &PgPool,
    project_id: Option<i64>,
    threshold: Option<f64>,
) -> Result<(AlertFacts, AlertFacts, String), AppError> {
    // 单趟扫描同时聚合本月与近 7 日，避免对 usage_records 扫描两次。
    let (month_cost, month_tokens, week_cost, week_tokens): (f64, i64, f64, i64) =
        sqlx::query_as(
            "SELECT
                 COALESCE(sum(unified_cost) FILTER (WHERE occurred_at >= date_trunc('month', now())), 0)::float8,
                 COALESCE(sum(total_tokens) FILTER (WHERE occurred_at >= date_trunc('month', now())), 0)::bigint,
                 COALESCE(sum(unified_cost) FILTER (WHERE occurred_at >= now() - interval '7 days'), 0)::float8,
                 COALESCE(sum(total_tokens) FILTER (WHERE occurred_at >= now() - interval '7 days'), 0)::bigint
             FROM usage_records
             WHERE occurred_at >= LEAST(date_trunc('month', now()), now() - interval '7 days')
               AND ($1::bigint IS NULL OR project_id = $1)",
        )
        .bind(project_id)
        .fetch_one(pool)
        .await?;
    let link = link_for(project_id);
    Ok((
        AlertFacts {
            cost: month_cost,
            tokens: month_tokens,
            threshold,
        },
        AlertFacts {
            cost: week_cost,
            tokens: week_tokens,
            threshold: None,
        },
        link,
    ))
}

pub async fn list_budgets(pool: &PgPool) -> Result<Vec<BudgetRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, project_id, monthly_usd FROM team_budgets ORDER BY project_id NULLS FIRST, id",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn upsert_budget(pool: &PgPool, request: &BudgetRequest) -> Result<BudgetRow, AppError> {
    if !(request.monthly_usd.is_finite() && request.monthly_usd > 0.0) {
        return Err(AppError::invalid("月度预算要是正数").with_reason("budget_must_be_positive"));
    }
    let existing: Option<i64> = if let Some(project_id) = request.project_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1 AND merged_into IS NULL)",
        )
        .bind(project_id)
        .fetch_one(pool)
        .await?;
        if !exists {
            return Err(AppError::not_found("项目不存在").with_reason("project_not_found"));
        }
        sqlx::query_scalar("SELECT id FROM team_budgets WHERE project_id = $1")
            .bind(project_id)
            .fetch_optional(pool)
            .await?
    } else {
        sqlx::query_scalar("SELECT id FROM team_budgets WHERE project_id IS NULL")
            .fetch_optional(pool)
            .await?
    };
    if let Some(id) = existing {
        return Ok(sqlx::query_as(
            "UPDATE team_budgets SET monthly_usd = $2 WHERE id = $1
             RETURNING id, project_id, monthly_usd",
        )
        .bind(id)
        .bind(request.monthly_usd)
        .fetch_one(pool)
        .await?);
    }
    Ok(sqlx::query_as(
        "INSERT INTO team_budgets (project_id, monthly_usd) VALUES ($1, $2)
         RETURNING id, project_id, monthly_usd",
    )
    .bind(request.project_id)
    .bind(request.monthly_usd)
    .fetch_one(pool)
    .await?)
}

pub async fn list_webhooks(pool: &PgPool) -> Result<Vec<WebhookRow>, AppError> {
    Ok(
        sqlx::query_as("SELECT id, provider, url FROM alert_webhooks ORDER BY id")
            .fetch_all(pool)
            .await?,
    )
}

pub async fn insert_webhook(
    pool: &PgPool,
    request: &WebhookRequest,
) -> Result<WebhookRow, AppError> {
    if !provider_ok(&request.provider) {
        return Err(AppError::invalid("只支持飞书、企业微信、钉钉和 Slack")
            .with_reason("webhook_provider_unsupported"));
    }
    reject_webhook_url(request.url.trim())?;
    Ok(sqlx::query_as(
        "INSERT INTO alert_webhooks (provider, url) VALUES ($1, $2)
         ON CONFLICT (provider, url) DO UPDATE SET url = EXCLUDED.url
         RETURNING id, provider, url",
    )
    .bind(request.provider.trim())
    .bind(request.url.trim())
    .fetch_one(pool)
    .await?)
}

pub async fn delete_webhook(pool: &PgPool, id: i64) -> Result<bool, AppError> {
    Ok(sqlx::query("DELETE FROM alert_webhooks WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected()
        > 0)
}

pub async fn render_test(
    pool: &PgPool,
    request: &AlertTestRequest,
) -> Result<AlertTestResponse, AppError> {
    if !provider_ok(&request.provider) {
        return Err(AppError::invalid("只支持飞书、企业微信、钉钉和 Slack")
            .with_reason("webhook_provider_unsupported"));
    }
    if request.url.trim() != TEST_STUB_URL {
        reject_webhook_url(request.url.trim())?;
        return Err(AppError::invalid("测试发送只接受本地回环白名单桩")
            .with_reason("webhook_test_loopback_only"));
    }
    let threshold = budget_threshold(pool, request.project_id).await?;
    let (month, week, link) = facts_for(pool, request.project_id, threshold).await?;
    Ok(AlertTestResponse {
        budget: envelope(&request.provider, &budget_text(&link, month)),
        weekly: envelope(&request.provider, &weekly_text(&link, week)),
    })
}

async fn budget_threshold(pool: &PgPool, project_id: Option<i64>) -> Result<Option<f64>, AppError> {
    let value: Option<f64> = if let Some(project_id) = project_id {
        sqlx::query_scalar("SELECT monthly_usd FROM team_budgets WHERE project_id = $1")
            .bind(project_id)
            .fetch_optional(pool)
            .await?
    } else {
        sqlx::query_scalar("SELECT monthly_usd FROM team_budgets WHERE project_id IS NULL")
            .fetch_optional(pool)
            .await?
    };
    Ok(value)
}

pub async fn http_list_budgets(
    State(state): State<AppState>,
    _: AdminAccount,
) -> Result<Json<Vec<BudgetRow>>, AppError> {
    Ok(Json(list_budgets(&state.pool).await?))
}

pub async fn http_put_budget(
    State(state): State<AppState>,
    _: AdminAccount,
    ApiJson(request): ApiJson<BudgetRequest>,
) -> Result<Json<BudgetRow>, AppError> {
    Ok(Json(upsert_budget(&state.pool, &request).await?))
}

pub async fn http_list_webhooks(
    State(state): State<AppState>,
    _: AdminAccount,
) -> Result<Json<Vec<WebhookRow>>, AppError> {
    Ok(Json(list_webhooks(&state.pool).await?))
}

pub async fn http_post_webhook(
    State(state): State<AppState>,
    _: AdminAccount,
    ApiJson(request): ApiJson<WebhookRequest>,
) -> Result<Json<WebhookRow>, AppError> {
    Ok(Json(insert_webhook(&state.pool, &request).await?))
}

pub async fn http_delete_webhook(
    State(state): State<AppState>,
    _: AdminAccount,
    Path(id): Path<i64>,
) -> Result<axum::http::StatusCode, AppError> {
    if !delete_webhook(&state.pool, id).await? {
        return Err(AppError::not_found("Webhook 不存在").with_reason("webhook_not_found"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

pub async fn http_test_alert(
    State(state): State<AppState>,
    _: AdminAccount,
    ApiJson(request): ApiJson<AlertTestRequest>,
) -> Result<Json<AlertTestResponse>, AppError> {
    Ok(Json(render_test(&state.pool, &request).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_loopback_hosts_are_rejected() {
        for url in [
            "http://127.0.0.1/hook",
            "http://10.1.2.3/hook",
            "http://192.168.0.8/hook",
            "http://172.16.0.4/hook",
            "http://169.254.1.1/hook",
            "http://localhost/hook",
            "http://[::1]/hook",
            "http://0.0.0.0/hook",
            "http://[::ffff:127.0.0.1]/hook",
            "http://[::ffff:10.1.2.3]/hook",
            "http://[::ffff:192.168.0.8]/hook",
            "http://[::ffff:169.254.169.254]/hook",
            "http://[::ffff:0.0.0.0]/hook",
            "http://user@127.0.0.1/hook",
            "http://foo:bar@10.1.2.3:8080/hook",
            "http://127.0.0.1./hook",
            "not a url",
        ] {
            assert!(reject_webhook_url(url).is_err(), "{url}");
        }
        assert!(reject_webhook_url("https://hooks.example.com/team").is_ok());
    }

    #[test]
    fn envelopes_only_carry_the_aggregate_text() {
        let facts = AlertFacts {
            cost: 12.5,
            tokens: 80,
            threshold: Some(10.0),
        };
        let text = budget_text("#/overview", facts);
        assert!(!text.contains("秘密标题"));
        assert!(!text.contains("/Users/"));
        for provider in ["feishu", "wecom", "dingtalk", "slack"] {
            let body = envelope(provider, &text).to_string();
            assert!(body.contains("12.50"), "{provider} {body}");
            assert!(body.contains("#/overview"), "{provider}");
            assert!(!body.contains("秘密标题"));
        }
    }
}
