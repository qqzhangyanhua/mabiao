use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::request::Parts;
use axum::Json;
use push_protocol::{check_protocol_version, LoginRequest, LoginResponse};
use sqlx::{Executor, Postgres, Transaction};
use tokio::sync::Mutex;

use crate::accounts::AccountRow;
use crate::error::{ApiJson, AppError};
use crate::{audit, password, tokens, AppState};

const WINDOW_SECONDS: i64 = 15 * 60;
const ACCOUNT_LIMIT: i64 = 5;
const ADDRESS_LIMIT: i64 = 25;
const LOGIN_LOCK_SHARDS: usize = 256;

/// 固定分片的异步互斥锁：在进程内按地址/账号串行登录限流，避免在 Argon2id 校验期间占用数据库连接池。
pub(crate) struct LoginGate {
    address_shards: Box<[Mutex<()>]>,
    account_shards: Box<[Mutex<()>]>,
}

impl LoginGate {
    pub(crate) fn new() -> Self {
        let make = || {
            (0..LOGIN_LOCK_SHARDS)
                .map(|_| Mutex::new(()))
                .collect::<Vec<_>>()
                .into_boxed_slice()
        };
        Self {
            address_shards: make(),
            account_shards: make(),
        }
    }

    fn shard(key: &str) -> usize {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        (hasher.finish() as usize) % LOGIN_LOCK_SHARDS
    }

    async fn acquire<'a>(
        &'a self,
        address: Option<&str>,
        account_key: &str,
    ) -> (
        Option<tokio::sync::MutexGuard<'a, ()>>,
        tokio::sync::MutexGuard<'a, ()>,
    ) {
        // 先锁地址再锁账号，与数据库咨询锁保持同一顺序，消除死锁。
        let addr_guard = match address {
            Some(addr) => Some(self.address_shards[Self::shard(addr)].lock().await),
            None => None,
        };
        let acct_guard = self.account_shards[Self::shard(account_key)].lock().await;
        (addr_guard, acct_guard)
    }
}

/// 仅由部署者指定的反向代理可以转交客户端地址。
#[derive(Clone)]
pub struct TrustedLoginProxy(pub IpAddr);

pub struct ClientAddress(Option<String>);

impl FromRequestParts<AppState> for ClientAddress {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(Self(
            peer.map(|info| client_ip(parts, info.0.ip()).to_string()),
        ))
    }
}

fn client_ip(parts: &Parts, peer: IpAddr) -> IpAddr {
    let peer = peer.to_canonical();
    let trusted = parts.extensions.get::<TrustedLoginProxy>();
    if trusted.is_some_and(|proxy| proxy.0.to_canonical() == peer) {
        if let Some(address) = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|header| header.to_str().ok())
            .and_then(|list| list.rsplit(',').next())
            .and_then(|entry| entry.trim().parse::<IpAddr>().ok())
        {
            return address.to_canonical();
        }
    }
    peer
}

pub async fn login(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    check_protocol_version(request.protocol_version)?;
    let key = request
        .account
        .chars()
        .take(crate::accounts::MAX_ACCOUNT_CHARS)
        .collect::<String>()
        .to_ascii_lowercase();

    // 在内存分片锁内执行三阶段流程：阶段 1 短读、阶段 2 无连接做 Argon2id、阶段 3 短写事务。
    // 这样即便大量并发登录，也不会在 50~200ms 密码哈希期间占满数据库连接池。
    let _gate_guard = state.login_gate.acquire(address.as_deref(), &key).await;

    // 阶段 1：短读检查限流与账号快照，立即归还数据库连接。
    if let Some(retry) = retry_seconds(&state.pool, &key, address.as_deref()).await? {
        let mut tx = state.pool.begin().await?;
        audit::record(
            &mut *tx,
            "login_rate_limited",
            None,
            &key,
            address.as_deref(),
        )
        .await?;
        tx.commit().await?;
        return Err(AppError::rate_limited(retry));
    }

    let candidate: Option<AccountRow> =
        sqlx::query_as("SELECT * FROM remote_accounts WHERE lower(account) = lower($1) AND active")
            .bind(&request.account)
            .fetch_optional(&state.pool)
            .await?;

    // 阶段 2：脱离数据库连接执行 CPU 密集的 Argon2id 校验（账号不存在时走伪校验防计时侧信道）。
    let verified = match &candidate {
        Some(row) => password::verify_async(&request.password, &row.password_hash).await?,
        None => {
            password::verify_against_dummy_async(&request.password).await?;
            false
        }
    };

    // 阶段 3：短事务（<1ms）持咨询锁复检限流与账号状态，签发 token 或记失败审计。
    let mut tx = state.pool.begin().await?;
    if let Some(address) = &address {
        lock(&mut tx, &format!("login-address:{address}")).await?;
    }
    lock(&mut tx, &format!("login-account:{key}")).await?;
    if let Some(retry) = retry_seconds(&mut *tx, &key, address.as_deref()).await? {
        audit::record(
            &mut *tx,
            "login_rate_limited",
            None,
            &key,
            address.as_deref(),
        )
        .await?;
        tx.commit().await?;
        return Err(AppError::rate_limited(retry));
    }

    let confirmed = match (&candidate, verified) {
        (Some(snapshot), true) => {
            // 复检账号在密码校验期间未被停用且密码哈希未变更。
            sqlx::query_as::<_, AccountRow>(
                "SELECT * FROM remote_accounts WHERE id = $1 AND active AND password_hash = $2 FOR UPDATE",
            )
            .bind(snapshot.id)
            .bind(&snapshot.password_hash)
            .fetch_optional(&mut *tx)
            .await?
        }
        _ => None,
    };

    let Some(row) = confirmed else {
        audit::record(&mut *tx, "login_failed", None, &key, address.as_deref()).await?;
        tx.commit().await?;
        return Err(AppError::invalid_credentials());
    };

    let (token, expires_at) = tokens::issue(&mut *tx, row.id).await?;
    tx.commit().await?;
    Ok(Json(LoginResponse {
        token,
        expires_at: expires_at.to_rfc3339(),
        role: row.role(),
        account: row.account,
    }))
}

async fn lock(tx: &mut Transaction<'_, Postgres>, key: &str) -> Result<(), AppError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn retry_seconds<'e, E>(
    executor: E,
    account: &str,
    address: Option<&str>,
) -> Result<Option<i64>, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query_scalar(
        "WITH recent AS (
            SELECT occurred_at FROM audit_logs
            WHERE action = 'login_failed' AND target = $1
              AND occurred_at > statement_timestamp() - make_interval(secs => $3::float8)
            ORDER BY occurred_at DESC OFFSET $4 LIMIT 1
        ), address_recent AS (
            SELECT occurred_at FROM audit_logs
            WHERE action = 'login_failed' AND client_address = $2
              AND occurred_at > statement_timestamp() - make_interval(secs => $3::float8)
            ORDER BY occurred_at DESC OFFSET $5 LIMIT 1
        )
        SELECT CEIL(MAX(EXTRACT(EPOCH FROM occurred_at - statement_timestamp())) + $3::float8)::bigint
        FROM (SELECT * FROM recent UNION ALL SELECT * FROM address_recent) failures",
    )
    .bind(account)
    .bind(address)
    .bind(WINDOW_SECONDS as f64)
    .bind(ACCOUNT_LIMIT - 1)
    .bind(ADDRESS_LIMIT - 1)
    .fetch_one(executor)
    .await?)
}
