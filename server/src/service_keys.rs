use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::AppError;
use crate::{audit, tokens};

pub const PREFIX: &str = "mbsk_";

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ServiceKey {
    pub id: i64,
    pub name: String,
    pub created_by: i64,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct CreateServiceKey {
    pub name: String,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct CreatedServiceKey {
    pub key: ServiceKey,
    pub secret: String,
}

const COLUMNS: &str = "id, name, created_by, created_at, expires_at, revoked_at";

pub async fn list(pool: &PgPool) -> Result<Vec<ServiceKey>, AppError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM service_keys ORDER BY id DESC"
    ))
    .fetch_all(pool)
    .await?)
}

pub async fn create(
    pool: &PgPool,
    actor: i64,
    request: CreateServiceKey,
) -> Result<CreatedServiceKey, AppError> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::invalid("服务密钥名称须为 1 到 100 个字符")
            .with_reason("service_key_name_invalid"));
    }
    if request
        .expires_at
        .is_some_and(|expires| expires <= Utc::now())
    {
        return Err(AppError::invalid("服务密钥过期时间必须晚于当前时间")
            .with_reason("service_key_expiry_invalid"));
    }
    let secret = tokens::generate_with_prefix(PREFIX)?;
    let mut tx = pool.begin().await?;
    let key: ServiceKey = sqlx::query_as(&format!(
        "INSERT INTO service_keys (name, key_hash, created_by, expires_at)
         VALUES ($1, $2, $3, $4) RETURNING {COLUMNS}",
    ))
    .bind(name)
    .bind(tokens::hash(&secret))
    .bind(actor)
    .bind(request.expires_at)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        "service_key_created",
        Some(actor),
        &key.id.to_string(),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(CreatedServiceKey { key, secret })
}

pub async fn revoke(pool: &PgPool, actor: i64, id: i64) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE service_keys SET revoked_at = COALESCE(revoked_at, now()) WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::not_found("服务密钥不存在").with_reason("service_key_not_found"));
    }
    audit::record(
        &mut *tx,
        "service_key_revoked",
        Some(actor),
        &id.to_string(),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn authenticate(pool: &PgPool, raw: &str) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM service_keys
         WHERE key_hash = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now()))",
    ).bind(tokens::hash(raw)).fetch_one(pool).await?)
}
