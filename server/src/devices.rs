use chrono::{DateTime, Duration, Utc};
use push_protocol::DeviceInfo;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::error::AppError;

const LAST_SEEN_TOUCH_INTERVAL_SECS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct DeviceRow {
    pub device_id: String,
    pub device_name: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct DeviceSnapshot {
    id: i64,
    device_name: String,
    last_seen_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

/// 每次推送带着设备信息过来时调用：首次出现就登记，之后按需刷新设备名与最后推送时间。
/// 读优先快速路径：设备未吊销、改名未发生且 60s 内已刷新时跳过 UPDATE，
/// 避免同设备并发推送在 `devices` 单行上排他锁串行化。
pub async fn upsert(pool: &PgPool, account_id: i64, device: &DeviceInfo) -> Result<i64, AppError> {
    let mut conn = pool.acquire().await?;
    upsert_conn(&mut conn, account_id, device).await
}

pub async fn upsert_conn(
    conn: &mut PgConnection,
    account_id: i64,
    device: &DeviceInfo,
) -> Result<i64, AppError> {
    let existing: Option<DeviceSnapshot> = sqlx::query_as(
        "SELECT id, device_name, last_seen_at, revoked_at
         FROM devices
         WHERE account_id = $1 AND device_id = $2",
    )
    .bind(account_id)
    .bind(&device.device_id)
    .fetch_optional(&mut *conn)
    .await?;

    if let Some(row) = existing {
        if row.revoked_at.is_some() {
            return Err(AppError::forbidden("该设备已被吊销"));
        }
        let recently_touched = Utc::now().signed_duration_since(row.last_seen_at)
            < Duration::seconds(LAST_SEEN_TOUCH_INTERVAL_SECS);
        if row.device_name == device.device_name && recently_touched {
            return Ok(row.id);
        }
    }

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
    .fetch_optional(&mut *conn)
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
