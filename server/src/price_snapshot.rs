//! 管理员刷新后才把当前二进制里的内置价目快照写入库。
//! 没有这一行时，计价仍直接用二进制里的快照，已有部署的费用不会因为升级二进制而自己变。

use pricing::sanitize_entries;
use sqlx::{PgConnection, PgPool};

use crate::api::SnapshotMetaView;
use crate::error::AppError;
use crate::team_pricing::{self, Snapshot};

pub async fn load(conn: &mut PgConnection) -> Result<Option<Snapshot>, AppError> {
    let row: Option<(String, String, serde_json::Value)> =
        sqlx::query_as("SELECT as_of, source, entries FROM price_snapshot WHERE id = 1")
            .fetch_optional(&mut *conn)
            .await?;
    let Some((as_of, source, entries)) = row else {
        return Ok(None);
    };
    let entries = serde_json::from_value(entries)
        .map_err(|error| AppError::internal(format!("价目快照无法解析：{error}")))?;
    Ok(Some(Snapshot {
        as_of,
        source,
        entries: sanitize_entries(entries),
    }))
}

pub async fn current_meta(pool: &PgPool) -> Result<SnapshotMetaView, AppError> {
    let stored: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT as_of, source, jsonb_array_length(entries)::bigint
         FROM price_snapshot WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    if let Some((as_of, source, count)) = stored {
        return Ok(SnapshotMetaView {
            as_of,
            source,
            count: usize::try_from(count).unwrap_or(0),
        });
    }
    Ok(meta(team_pricing::builtin_snapshot()))
}

pub fn meta(snapshot: &Snapshot) -> SnapshotMetaView {
    SnapshotMetaView {
        as_of: snapshot.as_of.clone(),
        source: snapshot.source.clone(),
        count: snapshot.entries.len(),
    }
}

/// 把当前二进制自带的快照写成唯一一行，并返回它的元信息。
pub async fn store_builtin(
    conn: &mut PgConnection,
    refreshed_by: i64,
) -> Result<SnapshotMetaView, AppError> {
    let snapshot = team_pricing::builtin_snapshot();
    sqlx::query(
        "INSERT INTO price_snapshot (id, as_of, source, entries, refreshed_by)
         VALUES (1, $1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET
             as_of = EXCLUDED.as_of,
             source = EXCLUDED.source,
             entries = EXCLUDED.entries,
             refreshed_at = now(),
             refreshed_by = EXCLUDED.refreshed_by",
    )
    .bind(&snapshot.as_of)
    .bind(&snapshot.source)
    .bind(sqlx::types::Json(&snapshot.entries))
    .bind(refreshed_by)
    .execute(&mut *conn)
    .await?;
    Ok(meta(snapshot))
}
