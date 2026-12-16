use push_protocol::RemoteRole;
use sqlx::{PgPool, Postgres, Transaction};

use crate::accounts::{self, AccountRow};
use crate::error::AppError;
use crate::{audit, password, tokens};

pub enum AccountChange<'a> {
    Deactivate,
    Reactivate,
    Role(RemoteRole),
    ResetPassword(&'a str),
}

/// HTTP 与 CLI 使用同一个事务入口。CLI 操作由数据库管理员发起，审计记录没有远程账号。
pub async fn change(
    pool: &PgPool,
    actor: Option<i64>,
    id: i64,
    change: AccountChange<'_>,
) -> Result<AccountRow, AppError> {
    let new_hash = match change {
        AccountChange::ResetPassword(value) => {
            password::validate_password(value)?;
            Some(password::hash_async(value).await?)
        }
        _ => None,
    };
    let mut tx = pool.begin().await?;
    // 最后一个管理员的判定与状态更新必须串行，不能让两个管理员同时互相降级。
    sqlx::query("SELECT pg_advisory_xact_lock(77021)")
        .execute(&mut *tx)
        .await?;
    if let Some(actor) = actor {
        let active_admin: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM remote_accounts WHERE id = $1 AND active AND role = 'admin')",
        )
        .bind(actor)
        .fetch_one(&mut *tx)
        .await?;
        if !active_admin {
            return Err(AppError::forbidden("需要管理员权限").with_reason("admin_required"));
        }
    }
    let current = lock_account(&mut tx, id).await?;
    if matches!(change, AccountChange::Deactivate) && actor == Some(id) {
        return Err(AppError::conflict("不能停用自己").with_reason("cannot_deactivate_self"));
    }
    if current.active
        && current.role() == RemoteRole::Admin
        && matches!(
            change,
            AccountChange::Deactivate | AccountChange::Role(RemoteRole::Member)
        )
    {
        let another_admin: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM remote_accounts WHERE id <> $1 AND active AND role = 'admin')",
        ).bind(id).fetch_one(&mut *tx).await?;
        if !another_admin {
            return Err(
                AppError::conflict("必须保留至少一个活跃管理员").with_reason("must_keep_admin")
            );
        }
    }

    let (action, row): (&str, AccountRow) = match change {
        AccountChange::Deactivate => (
            "account_deactivated",
            sqlx::query_as("UPDATE remote_accounts SET active = FALSE, deactivated_at = COALESCE(deactivated_at, now()) WHERE id = $1 RETURNING *")
                .bind(id).fetch_one(&mut *tx).await?,
        ),
        AccountChange::Reactivate => (
            "account_reactivated",
            sqlx::query_as("UPDATE remote_accounts SET active = TRUE, deactivated_at = NULL WHERE id = $1 RETURNING *")
                .bind(id).fetch_one(&mut *tx).await?,
        ),
        AccountChange::Role(role) => (
            "account_role_changed",
            sqlx::query_as("UPDATE remote_accounts SET role = $2 WHERE id = $1 RETURNING *")
                .bind(id).bind(accounts::role_str(role)).fetch_one(&mut *tx).await?,
        ),
        AccountChange::ResetPassword(_) => (
            "account_password_reset",
            update_password(&mut tx, id, new_hash.as_deref().expect("password already validated")).await?,
        ),
    };
    if matches!(
        change,
        AccountChange::Deactivate | AccountChange::ResetPassword(_)
    ) {
        tokens::revoke_all(&mut tx, id).await?;
    }
    audit::record(&mut *tx, action, actor, &row.account, None).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn change_password(
    pool: &PgPool,
    id: i64,
    current_password: &str,
    new_password: &str,
) -> Result<(), AppError> {
    password::validate_password(new_password)?;
    // 阶段 1：短读账号快照后立即归还连接，不在两次 Argon2id 哈希期间占用数据库连接。
    let snapshot: AccountRow = sqlx::query_as("SELECT * FROM remote_accounts WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::not_found("账号不存在").with_reason("account_not_found"))?;
    if !snapshot.active {
        return Err(AppError::forbidden("当前密码不正确").with_reason("current_password_wrong"));
    }
    // 阶段 2：无数据库连接时校验旧密码并计算新密码哈希。
    if !password::verify_async(current_password, &snapshot.password_hash).await? {
        return Err(AppError::forbidden("当前密码不正确").with_reason("current_password_wrong"));
    }
    let hash = password::hash_async(new_password).await?;
    // 阶段 3：短事务行锁校验并发一致性后落盘并吊销全部旧 token。
    let mut tx = pool.begin().await?;
    let account = lock_account(&mut tx, id).await?;
    if !account.active || account.password_hash != snapshot.password_hash {
        return Err(AppError::forbidden("当前密码不正确").with_reason("current_password_wrong"));
    }
    update_password(&mut tx, id, &hash).await?;
    tokens::revoke_all(&mut tx, id).await?;
    audit::record(
        &mut *tx,
        "account_password_changed",
        Some(id),
        &account.account,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn lock_account(tx: &mut Transaction<'_, Postgres>, id: i64) -> Result<AccountRow, AppError> {
    sqlx::query_as("SELECT * FROM remote_accounts WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::not_found("账号不存在").with_reason("account_not_found"))
}

async fn update_password(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    hash: &str,
) -> Result<AccountRow, AppError> {
    Ok(
        sqlx::query_as("UPDATE remote_accounts SET password_hash = $2 WHERE id = $1 RETURNING *")
            .bind(id)
            .bind(hash)
            .fetch_one(&mut **tx)
            .await?,
    )
}
