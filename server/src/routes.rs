use std::path::PathBuf;

use axum::extract::DefaultBodyLimit;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use push_protocol::RemoteRole;
use tower_http::services::ServeDir;

use crate::api::{
    AccountView, CreateMemberRequest, PricingOverview, RecomputeResponse, RefreshSnapshotResponse,
    SessionListQuery, SessionListResponse, SetTeamPriceRequest, SetTeamPriceResponse, SummaryQuery,
};
use crate::api_detail::{
    MergeProjectRequest, MergeProjectResponse, ProjectDetailResponse, RenameProjectRequest,
    SessionDetailView,
};
use crate::auth::{AdminAccount, AggregateReader, AuthedAccount};
use crate::coverage::{self, MemberCoverage};
use crate::devices::{self, DeviceRow};
use crate::error::{ApiJson, ApiQuery, AppError};
use crate::project_admin::{self, ProjectListRow, ProjectRow};
use crate::scope::Scope;
use crate::session_http;
use crate::sessions;
use crate::summary::{self, Grain, Summary};
use crate::team_pricing;
use crate::usage_query;
use crate::work_timeline::{self, WorkTimelineQuery, WorkTimelineResponse};
use crate::{account_routes, accounts, analytics, audit, login, price_snapshot, push, AppState};

/// 注意：这里没有注册 / 自助开户的路由，账号只能由管理员接口或服务端命令行创建。
pub fn router(state: AppState) -> Router {
    // 推送体可能很大；只在推送路由上放宽，其它接口保持 axum 默认上限。
    let push_routes = Router::new()
        .route("/api/v1/push/session", post(push::push_session))
        .route("/api/v1/push/usage", post(push::push_usage))
        .layer(DefaultBodyLimit::max(push::PUSH_BODY_LIMIT_BYTES));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/login", post(login::login))
        .merge(account_routes::routes())
        .route("/api/v1/me", get(me))
        .route("/api/v1/accounts/{id}/devices", get(account_devices))
        .route(
            "/api/v1/admin/accounts",
            get(admin_list_accounts).post(admin_create_member),
        )
        .route(
            "/api/v1/sessions/{id}",
            get(session_detail).delete(push::delete_session),
        )
        .route("/api/v1/projects/{id}", get(project_detail))
        .route("/api/v1/admin/projects", get(admin_projects))
        .route("/api/v1/admin/projects/{id}", put(admin_rename_project))
        .route(
            "/api/v1/admin/projects/{id}/merge",
            post(admin_merge_project),
        )
        .route("/api/v1/admin/coverage", get(admin_coverage))
        .route("/api/v1/admin/pricing", get(admin_pricing))
        .route("/api/v1/admin/pricing/prices", put(admin_set_price))
        .route(
            "/api/v1/admin/pricing/prices/{id}",
            delete(admin_delete_price),
        )
        .route("/api/v1/admin/pricing/recompute", post(admin_recompute))
        .route(
            "/api/v1/admin/pricing/snapshot/refresh",
            post(admin_refresh_snapshot),
        )
        .route("/api/v1/usage", get(analytics::usage_list))
        .route(
            "/api/v1/usage/composition",
            get(analytics::usage_composition),
        )
        .route(
            "/api/v1/sessions/behavior",
            get(analytics::session_behavior),
        )
        .route("/api/v1/sessions/noise", get(session_http::noise))
        .route("/api/v1/sessions/export", get(session_http::export_list))
        .route(
            "/api/v1/sessions/{id}/export",
            get(session_http::export_one),
        )
        .route("/api/v1/usage/summary", get(usage_summary))
        .route(
            "/api/v1/admin/budgets",
            get(crate::alerts::http_list_budgets).put(crate::alerts::http_put_budget),
        )
        .route(
            "/api/v1/admin/alerts/webhooks",
            get(crate::alerts::http_list_webhooks).post(crate::alerts::http_post_webhook),
        )
        .route(
            "/api/v1/admin/alerts/webhooks/{id}",
            delete(crate::alerts::http_delete_webhook),
        )
        .route(
            "/api/v1/admin/alerts/test",
            post(crate::alerts::http_test_alert),
        )
        .route("/api/v1/work-timeline", get(work_timeline))
        .route("/api/v1/sessions", get(session_list))
        .merge(push_routes)
        .with_state(state)
}

/// 在 API 之上托管管理网页的构建产物。
///
/// 网页用 hash 路由，所以不需要「未知路径回退到 index.html」：那样会让拼错的 `/api/...`
/// 返回 200 的 HTML。API 路由先匹配，其余才落到静态文件。
pub fn router_with_web(state: AppState, web_dir: PathBuf) -> Router {
    router(state).fallback_service(ServeDir::new(web_dir))
}

async fn healthz(State(state): State<AppState>) -> Result<&'static str, AppError> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok("ok")
}

async fn me(
    State(state): State<AppState>,
    caller: AuthedAccount,
) -> Result<Json<AccountView>, AppError> {
    let row = accounts::get(&state.pool, caller.id)
        .await?
        .ok_or_else(AppError::token_expired)?;
    Ok(Json(row.into()))
}

async fn account_devices(
    State(state): State<AppState>,
    caller: AuthedAccount,
    Path(account_id): Path<i64>,
) -> Result<Json<Vec<DeviceRow>>, AppError> {
    if !caller.can_access(account_id) {
        return Err(AppError::forbidden("只能查看自己的数据"));
    }
    if accounts::get(&state.pool, account_id).await?.is_none() {
        return Err(AppError::not_found("账号不存在").with_reason("account_not_found"));
    }
    Ok(Json(devices::list(&state.pool, account_id).await?))
}

async fn admin_list_accounts(
    State(state): State<AppState>,
    _admin: AdminAccount,
) -> Result<Json<Vec<AccountView>>, AppError> {
    let rows = accounts::list(&state.pool).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn admin_create_member(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    ApiJson(request): ApiJson<CreateMemberRequest>,
) -> Result<(StatusCode, Json<AccountView>), AppError> {
    let row = accounts::create_with_actor(
        &state.pool,
        &request.account,
        &request.password,
        RemoteRole::Member,
        Some(admin.id),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

async fn admin_coverage(
    State(state): State<AppState>,
    _admin: AdminAccount,
) -> Result<Json<Vec<MemberCoverage>>, AppError> {
    Ok(Json(coverage::list(&state.pool).await?))
}

async fn admin_pricing(
    State(state): State<AppState>,
    _admin: AdminAccount,
) -> Result<Json<PricingOverview>, AppError> {
    let prices = team_pricing::list(&state.pool).await?;
    let snapshot = price_snapshot::current_meta(&state.pool).await?;
    Ok(Json(PricingOverview { prices, snapshot }))
}

/// 新增或原地修改一条团队价目，并立刻重算同名模型已入库的消耗记录。
async fn admin_set_price(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    ApiJson(request): ApiJson<SetTeamPriceRequest>,
) -> Result<Json<SetTeamPriceResponse>, AppError> {
    let price = team_pricing::normalize_price(&request)?;
    let mut tx = state.pool.begin().await?;
    team_pricing::lock_exclusive(&mut tx).await?;
    let row = team_pricing::upsert(&mut tx, &price, admin.id).await?;
    let table = team_pricing::load_table(&mut tx).await?;
    let recomputed =
        team_pricing::recompute(&mut tx, &table, team_pricing::Scope::Model(&row.model)).await?;
    audit::record(
        &mut *tx,
        "team_price_saved",
        Some(admin.id),
        &price_target(&row.model, row.provider.as_deref()),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(SetTeamPriceResponse {
        price: row,
        recomputed,
    }))
}

/// 删掉一条团队价目：该模型若没有别的团队价目，会重新回落到内置快照。
async fn admin_delete_price(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
) -> Result<Json<RecomputeResponse>, AppError> {
    let mut tx = state.pool.begin().await?;
    team_pricing::lock_exclusive(&mut tx).await?;
    let model = team_pricing::delete(&mut tx, id)
        .await?
        .ok_or_else(|| AppError::not_found("团队价目不存在").with_reason("team_price_not_found"))?;
    let table = team_pricing::load_table(&mut tx).await?;
    let recomputed =
        team_pricing::recompute(&mut tx, &table, team_pricing::Scope::Model(&model)).await?;
    audit::record(&mut *tx, "team_price_deleted", Some(admin.id), &model, None).await?;
    tx.commit().await?;
    Ok(Json(RecomputeResponse { recomputed }))
}

/// 全量重算。服务升级后内置快照变了、或怀疑数据不一致时用。
async fn admin_recompute(
    State(state): State<AppState>,
    _admin: AdminAccount,
) -> Result<Json<RecomputeResponse>, AppError> {
    let recomputed = team_pricing::recompute_locked(&state.pool, team_pricing::Scope::All).await?;
    Ok(Json(RecomputeResponse { recomputed }))
}

/// 把当前二进制里的内置快照写入库，并在同一把排他锁里全量重算。
async fn admin_refresh_snapshot(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
) -> Result<Json<RefreshSnapshotResponse>, AppError> {
    let mut tx = state.pool.begin().await?;
    team_pricing::lock_exclusive(&mut tx).await?;
    let snapshot = price_snapshot::store_builtin(&mut tx, admin.id).await?;
    let table = team_pricing::load_table(&mut tx).await?;
    let recomputed = team_pricing::recompute(&mut tx, &table, team_pricing::Scope::All).await?;
    audit::record(
        &mut *tx,
        "price_snapshot_refreshed",
        Some(admin.id),
        &snapshot.as_of,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(RefreshSnapshotResponse {
        recomputed,
        snapshot,
    }))
}

fn price_target(model: &str, provider: Option<&str>) -> String {
    match provider {
        Some(provider) => format!("{model} ({provider})"),
        None => model.to_string(),
    }
}

pub(crate) fn parse_paging(
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<(i64, i64), AppError> {
    let limit = limit.unwrap_or(usage_query::DEFAULT_LIMIT);
    if !(1..=usage_query::MAX_LIMIT).contains(&limit) {
        return Err(AppError::invalid(format!(
            "limit 要在 1 到 {} 之间",
            usage_query::MAX_LIMIT
        )));
    }
    let offset = offset.unwrap_or(0);
    if offset < 0 {
        return Err(AppError::invalid("offset 不能为负"));
    }
    Ok((limit, offset))
}

fn parse_tz_offset(requested: Option<i32>) -> Result<i32, AppError> {
    let tz_offset = requested.unwrap_or(0);
    if !(summary::MIN_TZ_OFFSET_MINUTES..=summary::MAX_TZ_OFFSET_MINUTES).contains(&tz_offset) {
        return Err(AppError::invalid("tz_offset_minutes 要在 -720 到 840 之间"));
    }
    Ok(tz_offset)
}

/// 网页的团队总览与成员页：按天、人、来源、模型、项目拆分，范围规则同 `usage_list`。
async fn usage_summary(
    State(state): State<AppState>,
    caller: AggregateReader,
    ApiQuery(query): ApiQuery<SummaryQuery>,
) -> Result<Json<Summary>, AppError> {
    let scope = caller.scope(&state, query.scope_input()).await?;
    let tz_offset = parse_tz_offset(query.tz_offset_minutes)?;
    let grain = Grain::parse(query.grain.as_deref())?;
    Ok(Json(
        summary::build(&state.pool, &scope, tz_offset, grain).await?,
    ))
}

/// 工作时间线：已推送会话按重叠裁到本地日历日，挂上当天消耗。聚合在服务端做。
async fn work_timeline(
    State(state): State<AppState>,
    caller: AuthedAccount,
    ApiQuery(query): ApiQuery<WorkTimelineQuery>,
) -> Result<Json<WorkTimelineResponse>, AppError> {
    let scope = Scope::resolve(&state.pool, &caller, query.scope_input()).await?;
    let tz_offset = parse_tz_offset(query.tz_offset_minutes)?;
    let source = query
        .source
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let result = work_timeline::build(&state.pool, &scope, source, tz_offset).await?;
    Ok(Json(result))
}

/// 会话目录列表（不含正文）。范围规则同 `usage_list`。
async fn session_list(
    State(state): State<AppState>,
    caller: AuthedAccount,
    ApiQuery(query): ApiQuery<SessionListQuery>,
) -> Result<Json<SessionListResponse>, AppError> {
    let scope = Scope::resolve(&state.pool, &caller, query.scope_input()).await?;
    let (limit, offset) = parse_paging(query.limit, query.offset)?;
    let filter = session_http::session_filter(scope, &query)?;
    let sessions = sessions::list(&state.pool, &filter, limit, offset).await?;
    let total = sessions::count(&state.pool, &filter).await?;
    Ok(Json(SessionListResponse { sessions, total }))
}

/// 单场会话全文（正文、工具调用、上下文清单、本场消耗）。
/// 与删除同一条判定：成员只能看自己的，管理员看任意；别人的会话得 403。
async fn session_detail(
    State(state): State<AppState>,
    caller: AuthedAccount,
    Path(id): Path<i64>,
) -> Result<Json<SessionDetailView>, AppError> {
    let owner = sessions::owner_of(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::not_found("会话不存在"))?;
    if !caller.can_access(owner) {
        return Err(AppError::forbidden("只能查看自己推送的会话"));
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
    Ok(Json(SessionDetailView::new(row, usage)))
}

/// 项目页：谁在这个项目上花了多少。项目是团队共享的，用量仍按 `Scope` 收窄，
/// 成员只看到自己的那部分，指定别人的 `account_id` 得 403，未做过或已合并的项目得 404。
async fn project_detail(
    State(state): State<AppState>,
    caller: AuthedAccount,
    Path(id): Path<i64>,
    ApiQuery(query): ApiQuery<SummaryQuery>,
) -> Result<Json<ProjectDetailResponse>, AppError> {
    let (scope, project) = Scope::resolve_project(
        &state.pool,
        &caller,
        id,
        query.account_id,
        query.from.as_deref(),
        query.to.as_deref(),
    )
    .await?;
    let tz_offset = parse_tz_offset(query.tz_offset_minutes)?;
    let grain = Grain::parse(query.grain.as_deref())?;
    let summary = summary::build(&state.pool, &scope, tz_offset, grain).await?;
    Ok(Json(ProjectDetailResponse { project, summary }))
}

async fn admin_projects(
    State(state): State<AppState>,
    _admin: AdminAccount,
) -> Result<Json<Vec<ProjectListRow>>, AppError> {
    Ok(Json(project_admin::list_live(&state.pool).await?))
}

async fn admin_rename_project(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
    ApiJson(request): ApiJson<RenameProjectRequest>,
) -> Result<Json<ProjectRow>, AppError> {
    let name = project_admin::normalize_name(&request.name)?;
    let mut tx = state.pool.begin().await?;
    let project = project_admin::rename(&mut tx, id, &name).await?;
    audit::record(
        &mut *tx,
        "project_renamed",
        Some(admin.id),
        &id.to_string(),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(project))
}

/// 把 `{id}` 并进 `into_project_id`：历史会话、消耗记录改挂目标，之后的推送也归到目标。
async fn admin_merge_project(
    State(state): State<AppState>,
    AdminAccount(admin): AdminAccount,
    Path(id): Path<i64>,
    ApiJson(request): ApiJson<MergeProjectRequest>,
) -> Result<Json<MergeProjectResponse>, AppError> {
    let mut tx = state.pool.begin().await?;
    let outcome = project_admin::merge(&mut tx, id, request.into_project_id).await?;
    let target = format!("{id} -> {}", request.into_project_id);
    audit::record(&mut *tx, "project_merged", Some(admin.id), &target, None).await?;
    tx.commit().await?;
    Ok(Json(MergeProjectResponse {
        project: outcome.target,
        sessions_moved: outcome.sessions_moved,
        usage_records_moved: outcome.usage_records_moved,
    }))
}
