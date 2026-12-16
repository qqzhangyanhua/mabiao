//! 会话检索导出与上下文噪音。成员只能导出自己的会话。

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use push_protocol::RemoteRole;
use serde::Deserialize;

use crate::api::{SessionListQuery, SessionListResponse};
use crate::api_detail::SessionDetailView;
use crate::auth::AuthedAccount;
use crate::error::{ApiQuery, AppError};
use crate::noise::{self, NoiseRow};
use crate::scope::Scope;
use crate::sessions::{self, SessionFilter};
use crate::summary;
use crate::AppState;

const EXPORT_LIMIT: i64 = 20_000;

#[derive(Debug, Deserialize)]
pub struct FormatQuery {
    pub format: Option<String>,
}

pub fn session_filter(scope: Scope, query: &SessionListQuery) -> Result<SessionFilter, AppError> {
    let keyword = query.q.clone().unwrap_or_default();
    if keyword.chars().count() > 200 {
        return Err(AppError::invalid("关键词过长"));
    }
    Ok(SessionFilter {
        scope,
        generated_by_work_notes: query.generated_by_work_notes,
        query: keyword,
        source: bounded(query.source.as_deref())?,
        model: bounded(query.model.as_deref())?,
    })
}

fn bounded(value: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(value) = value.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > 200 {
        return Err(AppError::invalid("筛选词过长"));
    }
    Ok(Some(value.to_string()))
}

pub async fn export_list(
    State(state): State<AppState>,
    caller: AuthedAccount,
    ApiQuery(query): ApiQuery<SessionListQuery>,
) -> Result<Json<SessionListResponse>, AppError> {
    let scope = Scope::resolve(&state.pool, &caller, query.scope_input()).await?;
    let filter = session_filter(scope, &query)?;
    let (sessions, total) = tokio::try_join!(
        sessions::list(&state.pool, &filter, EXPORT_LIMIT, 0),
        sessions::count(&state.pool, &filter),
    )?;
    Ok(Json(SessionListResponse { sessions, total }))
}

pub async fn export_one(
    State(state): State<AppState>,
    caller: AuthedAccount,
    Path(id): Path<i64>,
    ApiQuery(query): ApiQuery<FormatQuery>,
) -> Result<Response, AppError> {
    let view = load_detail(&state, &caller, id).await?;
    match query.format.as_deref().unwrap_or("json") {
        "json" => Ok(Json(view).into_response()),
        "md" => {
            let markdown = markdown_of(&view);
            Ok((
                [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
                markdown,
            )
                .into_response())
        }
        _ => Err(AppError::invalid("format 只能是 json 或 md")),
    }
}

pub async fn noise(
    State(state): State<AppState>,
    caller: AuthedAccount,
    ApiQuery(query): ApiQuery<crate::api::ScopeQuery>,
) -> Result<Json<Vec<NoiseRow>>, AppError> {
    let scope = Scope::resolve(&state.pool, &caller, query.scope_input()).await?;
    Ok(Json(noise::report(&state.pool, &scope).await?))
}

pub(crate) async fn load_detail(
    state: &AppState,
    caller: &AuthedAccount,
    id: i64,
) -> Result<SessionDetailView, AppError> {
    if caller.role != RemoteRole::Admin {
        let owner = sessions::owner_of(&state.pool, id)
            .await?
            .ok_or_else(|| AppError::not_found("会话不存在"))?;
        if !caller.can_access(owner) {
            return Err(AppError::forbidden("只能查看自己推送的会话"));
        }
    }
    let row = sessions::detail(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::not_found("会话不存在"))?;
    let usage = summary::for_session(
        &state.pool,
        row.item.account_id,
        row.device_pk,
        &row.item.source,
        &row.item.session_id,
    )
    .await?;
    Ok(SessionDetailView::new(row, usage))
}

fn markdown_of(view: &SessionDetailView) -> String {
    let mut out = format!("# {}\n\n", view.session.title);
    for event in &view.events {
        if let Some(name) = event.name.as_deref().filter(|name| !name.is_empty()) {
            out.push_str("## ");
            out.push_str(name);
            out.push('\n');
        }
        if let Some(text) = &event.text {
            out.push_str(text);
            out.push_str("\n\n");
        }
    }
    out
}
