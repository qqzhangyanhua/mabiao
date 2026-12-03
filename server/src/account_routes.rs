use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use push_protocol::RemoteRole;
use serde::Deserialize;

use crate::account_lifecycle::{self, AccountChange};
use crate::api::AccountView;
use crate::auth::{AdminAccount, LoginSession};
use crate::error::{ApiJson, ApiQuery, AppError};
use crate::{audit, devices, service_keys, tokens, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/logout", post(logout))
        .route("/api/v1/accounts/{id}/password", put(change_password))
        .route("/api/v1/accounts/{id}/tokens", get(list_tokens))
        .route(
            "/api/v1/accounts/{id}/tokens/{token_id}",
            delete(revoke_token),
        )
        .route(
            "/api/v1/accounts/{id}/devices/{device_id}",
            delete(revoke_device),
        )
        .route("/api/v1/admin/accounts/{id}/deactivate", post(deactivate))
        .route("/api/v1/admin/accounts/{id}/reactivate", post(reactivate))
        .route("/api/v1/admin/accounts/{id}/role", put(change_role))
        .route("/api/v1/admin/accounts/{id}/password", put(reset_password))
        .route(
            "/api/v1/admin/service-keys",
            get(list_keys).post(create_key),
        )
        .route("/api/v1/admin/service-keys/{id}", delete(revoke_key))
        .route("/api/v1/admin/audit-logs", get(list_audit))
}

fn require_owner(session: &LoginSession, id: i64) -> Result<(), AppError> {
    if session.account.id == id {
        Ok(())
    } else {
        Err(
            AppError::forbidden("只能管理自己账号的密码、设备和登录令牌")
                .with_reason("own_account_only"),
        )
    }
}

async fn logout(
    State(state): State<AppState>,
    session: LoginSession,
) -> Result<StatusCode, AppError> {
    tokens::revoke(&state.pool, session.account.id, session.token_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ChangePassword {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    session: LoginSession,
    Path(id): Path<i64>,
    ApiJson(request): ApiJson<ChangePassword>,
) -> Result<StatusCode, AppError> {
    require_owner(&session, id)?;
    account_lifecycle::change_password(
        &state.pool,
        id,
        &request.current_password,
        &request.new_password,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_tokens(
    State(state): State<AppState>,
    session: LoginSession,
    Path(id): Path<i64>,
) -> Result<Json<Vec<tokens::LoginTokenView>>, AppError> {
    require_owner(&session, id)?;
    Ok(Json(tokens::list(&state.pool, id, session.token_id).await?))
}

async fn revoke_token(
    State(state): State<AppState>,
    session: LoginSession,
    Path((id, token_id)): Path<(i64, i64)>,
) -> Result<StatusCode, AppError> {
    require_owner(&session, id)?;
    tokens::revoke(&state.pool, id, token_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_device(
    State(state): State<AppState>,
    session: LoginSession,
    Path((id, device_id)): Path<(i64, String)>,
) -> Result<StatusCode, AppError> {
    require_owner(&session, id)?;
    devices::revoke(&state.pool, id, &device_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn deactivate(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
) -> Result<Json<AccountView>, AppError> {
    update_account(state, admin.id, id, AccountChange::Deactivate).await
}

async fn reactivate(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
) -> Result<Json<AccountView>, AppError> {
    update_account(state, admin.id, id, AccountChange::Reactivate).await
}

#[derive(Deserialize)]
struct ChangeRole {
    role: RemoteRole,
}

async fn change_role(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
    ApiJson(request): ApiJson<ChangeRole>,
) -> Result<Json<AccountView>, AppError> {
    update_account(state, admin.id, id, AccountChange::Role(request.role)).await
}

#[derive(Deserialize)]
struct ResetPassword {
    password: String,
}

async fn reset_password(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
    ApiJson(request): ApiJson<ResetPassword>,
) -> Result<Json<AccountView>, AppError> {
    update_account(
        state,
        admin.id,
        id,
        AccountChange::ResetPassword(&request.password),
    )
    .await
}

async fn update_account(
    state: AppState,
    actor: i64,
    id: i64,
    change: AccountChange<'_>,
) -> Result<Json<AccountView>, AppError> {
    Ok(Json(
        account_lifecycle::change(&state.pool, Some(actor), id, change)
            .await?
            .into(),
    ))
}

async fn list_keys(
    State(state): State<AppState>,
    _: AdminAccount,
) -> Result<Json<Vec<service_keys::ServiceKey>>, AppError> {
    Ok(Json(service_keys::list(&state.pool).await?))
}

async fn create_key(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    ApiJson(request): ApiJson<service_keys::CreateServiceKey>,
) -> Result<
    (
        StatusCode,
        [(header::HeaderName, &'static str); 1],
        Json<service_keys::CreatedServiceKey>,
    ),
    AppError,
> {
    let key = service_keys::create(&state.pool, admin.id, request).await?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(key),
    ))
}

async fn revoke_key(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
) -> Result<StatusCode, AppError> {
    service_keys::revoke(&state.pool, admin.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AuditPage {
    before: Option<i64>,
}

async fn list_audit(
    State(state): State<AppState>,
    _: AdminAccount,
    ApiQuery(query): ApiQuery<AuditPage>,
) -> Result<Json<Vec<audit::AuditLog>>, AppError> {
    Ok(Json(audit::list(&state.pool, query.before).await?))
}
