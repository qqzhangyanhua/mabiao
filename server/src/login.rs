use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::request::Parts;
use axum::Json;
use push_protocol::{check_protocol_version, LoginRequest, LoginResponse};
use sqlx::{Postgres, Transaction};

use crate::accounts::AccountRow;
use crate::error::{ApiJson, AppError};
use crate::{audit, password, tokens, AppState};

const WINDOW_SECONDS: i64 = 15 * 60;
const ACCOUNT_LIMIT: i64 = 5;
const ADDRESS_LIMIT: i64 = 25;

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
    let mut tx = state.pool.begin().await?;
    // 先锁地址再锁账号，避免并发请求同时越过失败次数阈值。
    if let Some(address) = &address {
        lock(&mut tx, &format!("login-address:{address}")).await?;
    }
    lock(&mut tx, &format!("login-account:{key}")).await?;
    if let Some(retry) = retry_seconds(&mut tx, &key, address.as_deref()).await? {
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

    let found: Option<AccountRow> = sqlx::query_as(
        "SELECT * FROM remote_accounts WHERE lower(account) = lower($1) AND active FOR UPDATE",
    )
    .bind(&request.account)
    .fetch_optional(&mut *tx)
    .await?;
    let verified = match &found {
        Some(row) => password::verify_async(&request.password, &row.password_hash).await?,
        None => {
            password::verify_against_dummy_async(&request.password).await?;
            false
        }
    };
    let row = match (found, verified) {
        (Some(row), true) => row,
        _ => {
            audit::record(&mut *tx, "login_failed", None, &key, address.as_deref()).await?;
            tx.commit().await?;
            return Err(AppError::invalid_credentials());
        }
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

async fn retry_seconds(
    tx: &mut Transaction<'_, Postgres>,
    account: &str,
    address: Option<&str>,
) -> Result<Option<i64>, AppError> {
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
    .fetch_one(&mut **tx)
    .await?)
}
