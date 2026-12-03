use chrono::{DateTime, Utc};
use push_protocol::DeviceInfo;
use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct DeviceRow {
    pub device_id: String,
    pub device_name: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<DateTime<Utc>>,
}

/// 每次推送带着设备信息过来时调用：首次出现就登记，之后刷新设备名与最后推送时间。
/// 返回设备行 id（`devices.id`），推送入库的表都挂在它上面。
pub async fn upsert<'e>(
    executor: impl PgExecutor<'e>,
    account_id: i64,
    device: &DeviceInfo,
) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "INSERT INTO devices (account_id, device_id, device_name)
         VALUES ($1, $2, $3)
         ON CONFLICT (account_id, device_id)
         DO UPDATE SET device_name = EXCLUDED.device_name, last_seen_at = now()
         WHERE devices.revoked_at IS NULL
         RETURNING id",
    )
    .bind(account_id)
    .bind(&device.device_id)
    .bind(&device.device_name)
    .fetch_optional(executor)
    .await?
    .ok_or_else(|| AppError::forbidden("该设备已被吊销"))
}

pub async fn list(pool: &PgPool, account_id: i64) -> Result<Vec<DeviceRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT device_id, device_name, first_seen_at, last_seen_at, revoked_at
         FROM devices WHERE account_id = $1 ORDER BY first_seen_at, id",
    )
    .bind(account_id)
    .fetch_all(pool)
    .await?)
}

pub async fn revoke(pool: &PgPool, account_id: i64, device_id: &str) -> Result<(), AppError> {
    let updated = sqlx::query("UPDATE devices SET revoked_at = COALESCE(revoked_at, now()) WHERE account_id = $1 AND device_id = $2")
        .bind(account_id).bind(device_id).execute(pool).await?.rows_affected();
    if updated == 0 {
        return Err(AppError::not_found("设备不存在"));
    }
    Ok(())
}
