use crate::{budget, query, report};
use serde::Deserialize;
use tauri::Manager;

use crate::domain::{
    ApplicationAnalyticsDto, BehaviorPortraitDto, BillingWindowsDto, Filter, FilterOptions,
    LowCacheHitSessionsDto, ModelLatencyBenchmark, ModelTrendPoint, NamedAmount, OverviewBundleDto,
    OverviewBundleRequest, OverviewDto, ProviderAnalyticsDto, ReportDto, ReportPeriod, SeriesPoint,
    SessionPage, SessionQuery, SessionRow, UnpricedGroupDto, UsageCallPage, WorkTimelineDto,
};
use crate::AppState;

#[tauri::command]
pub async fn get_overview_bundle(
    app: tauri::AppHandle,
    request: OverviewBundleRequest,
) -> Result<OverviewBundleDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let budget_config = budget::load_config(&state.budget_path);
        query::overview_bundle(
            &conn,
            &request,
            &prices,
            &budget_config,
            chrono::Utc::now(),
            chrono::Local::now(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_overview(app: tauri::AppHandle, filter: Filter) -> Result<OverviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::overview(&conn, &filter, &prices)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_report(app: tauri::AppHandle, period: ReportPeriod) -> Result<ReportDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        report::build(&conn, &prices, period, chrono::Local::now())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_billing_windows(
    app: tauri::AppHandle,
    filter: Filter,
) -> Result<BillingWindowsDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::billing_windows(&conn, &filter, &prices, chrono::Utc::now())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_trend(
    app: tauri::AppHandle,
    filter: Filter,
    grain: String,
) -> Result<Vec<SeriesPoint>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::trend(&conn, &filter, &prices, &grain)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_ccusage_daily_json(
    app: tauri::AppHandle,
    filter: Filter,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::ccusage_daily_json(&conn, &filter, &prices)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_application_analytics(
    app: tauri::AppHandle,
    filter: Filter,
    grain: String,
    token_basis: Option<String>,
) -> Result<ApplicationAnalyticsDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let basis = crate::domain::TokenDisplayBasis::parse(token_basis.as_deref());
        query::application_analytics_for_basis(&conn, &filter, &prices, &grain, basis)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_behavior_portrait(
    app: tauri::AppHandle,
    filter: Filter,
) -> Result<BehaviorPortraitDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let snapshot = state
            .snapshot
            .with_snapshot(|snapshot| snapshot.entries.clone());
        query::behavior_portrait_with_windows(&conn, &filter, &prices, &snapshot)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_model_latency_benchmarks(
    app: tauri::AppHandle,
    filter: Filter,
) -> Result<Vec<ModelLatencyBenchmark>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        query::model_latency_benchmarks(&conn, &filter)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_model_trend(
    app: tauri::AppHandle,
    filter: Filter,
    grain: String,
) -> Result<Vec<ModelTrendPoint>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::model_trend(&conn, &filter, &prices, &grain)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_provider_analytics(
    app: tauri::AppHandle,
    filter: Filter,
    grain: String,
    token_basis: Option<String>,
) -> Result<ProviderAnalyticsDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let basis = crate::domain::TokenDisplayBasis::parse(token_basis.as_deref());
        query::provider_analytics_for_basis(&conn, &filter, &prices, &grain, basis)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_low_cache_hit_sessions(
    app: tauri::AppHandle,
    filter: Filter,
    source: String,
    limit: Option<u32>,
) -> Result<LowCacheHitSessionsDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        query::low_cache_hit_sessions(
            &conn,
            &filter,
            &source,
            usize::try_from(limit.unwrap_or(20)).unwrap_or(20),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
pub(crate) struct NamedQuery {
    filter: Filter,
    dimension: String,
    #[serde(default)]
    token_basis: Option<String>,
}

#[tauri::command]
pub async fn get_breakdown(
    app: tauri::AppHandle,
    query: NamedQuery,
) -> Result<Vec<NamedAmount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let basis = crate::domain::TokenDisplayBasis::parse(query.token_basis.as_deref());
        query::breakdown_for_basis(&conn, &query.filter, &prices, &query.dimension, basis)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_usage_calls_page(
    app: tauri::AppHandle,
    filter: Filter,
    page: Option<u32>,
    page_size: Option<u32>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    token_basis: Option<String>,
) -> Result<UsageCallPage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let basis = crate::domain::TokenDisplayBasis::parse(token_basis.as_deref());
        query::usage_calls_page_for_basis(
            &conn,
            &filter,
            &prices,
            page.unwrap_or(1),
            page_size.unwrap_or(20),
            sort_by.as_deref(),
            sort_dir.as_deref(),
            basis,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_top_sessions(
    app: tauri::AppHandle,
    filter: Filter,
    limit: Option<usize>,
    token_basis: Option<String>,
) -> Result<Vec<SessionRow>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let basis = crate::domain::TokenDisplayBasis::parse(token_basis.as_deref());
        query::top_sessions_for_basis(&conn, &filter, &prices, limit.unwrap_or(20), basis)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 桌面会话分页固定按最近活动倒序。空搜索保持 `search: None`，不改查询 SQL。
pub fn sessions_page_query(
    filter: Filter,
    search: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> SessionQuery {
    SessionQuery {
        filter,
        search: nonempty_search(search),
        sort_by: Some("time".into()),
        sort_dir: Some("desc".into()),
        page,
        page_size,
        include_cost: Some(true),
        token_basis: None,
    }
}

fn nonempty_search(search: Option<String>) -> Option<String> {
    let text = search?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[tauri::command]
pub async fn get_sessions_page(
    app: tauri::AppHandle,
    filter: Filter,
    search: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<SessionPage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::sessions_page(
            &conn,
            &prices,
            &sessions_page_query(filter, search, page, page_size),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 单日工作时间线：只看 `day`（本地日历日 `YYYY-MM-DD`），独立于顶栏范围筛选。
#[tauri::command]
pub async fn get_work_timeline(
    app: tauri::AppHandle,
    day: String,
) -> Result<WorkTimelineDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        query::work_timeline(&conn, &day, &state.effective_prices())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_filter_options(app: tauri::AppHandle) -> Result<FilterOptions, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        query::filter_options(&conn)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_unpriced_diagnosis(
    app: tauri::AppHandle,
) -> Result<Vec<UnpricedGroupDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        query::unpriced_diagnosis(&conn, &prices)
    })
    .await
    .map_err(|e| e.to_string())?
}
