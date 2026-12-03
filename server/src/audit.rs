use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgExecutor, PgPool};

use crate::error::AppError;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AuditLog {
    pub id: i64,
    pub occurred_at: DateTime<Utc>,
    pub action: String,
    pub actor_account_id: Option<i64>,
    pub target: String,
    pub client_address: Option<String>,
}

pub async fn record(
    executor: impl PgExecutor<'_>,
    action: &str,
    actor: Option<i64>,
    target: &str,
    address: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO audit_logs (action, actor_account_id, target, client_address)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(action)
    .bind(actor)
    .bind(target)
    .bind(address)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn list(pool: &PgPool, before: Option<i64>) -> Result<Vec<AuditLog>, AppError> {
    Ok(sqlx::query_as(
        "SELECT * FROM audit_logs
         WHERE $1::bigint IS NULL OR (occurred_at, id) <
                (SELECT occurred_at, id FROM audit_logs WHERE id = $1)
         ORDER BY occurred_at DESC, id DESC LIMIT 100",
    )
    .bind(before)
    .fetch_all(pool)
    .await?)
}
