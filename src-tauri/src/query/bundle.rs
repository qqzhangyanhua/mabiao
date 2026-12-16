use chrono::{DateTime, Local, Utc};
use rusqlite::Connection;

use crate::budget;
use crate::cursor_account;
use crate::domain::{
    BudgetConfig, OverviewBundleDto, OverviewBundleRequest, PriceTable, TokenDisplayBasis,
};
use crate::store;

use super::billing::billing_windows_with_lookup;
use super::meta::filter_options;
use super::stream::{
    filter_matches_day_trend, stream_overview, stream_overview_primary, stream_trend_with_cursor,
    FastPriceLookup,
};

const DEFAULT_TOP_SESSIONS_LIMIT: usize = 8;

/// 概览页粗粒度聚合：在同一条只读连接上建一次 `FastPriceLookup`、读一次 Cursor 账号事件，
/// 用单趟零排序流式聚合一次产出 `overview` / `trend` / `models` / `projects` / `sessions` 等全部指标。
pub fn overview_bundle(
    conn: &Connection,
    request: &OverviewBundleRequest,
    prices: &PriceTable,
    budget_config: &BudgetConfig,
    now_utc: DateTime<Utc>,
    now_local: DateTime<Local>,
) -> Result<OverviewBundleDto, String> {
    let mut lookup = FastPriceLookup::new(prices);
    let all_cursor_events = store::load_cursor_account_events(conn)?;
    let cursor_as_of = store::cursor_account_as_of(conn)?;

    let options = if request.include_options {
        Some(filter_options(conn)?)
    } else {
        None
    };

    let trend_cursor_events = cursor_account::filter_events_for_application_analytics(
        &all_cursor_events,
        &request.filter,
    );
    let basis = TokenDisplayBasis::parse(request.token_basis.as_deref());
    let sessions_limit = request
        .top_sessions_limit
        .unwrap_or(DEFAULT_TOP_SESSIONS_LIMIT);

    // 主筛选单趟扫描同时产出 overview、trend、models、projects 与 top_sessions。
    let primary = stream_overview_primary(
        conn,
        &request.filter,
        prices,
        &mut lookup,
        &request.grain,
        basis,
        sessions_limit,
        &trend_cursor_events,
    )?;

    let previous = request
        .previous_filter
        .as_ref()
        .map(|prev| stream_overview(conn, prev, &mut lookup))
        .transpose()?;

    let heatmap =
        if filter_matches_day_trend(&request.heatmap_filter, &request.filter, &request.grain) {
            primary.trend.clone()
        } else {
            let heatmap_cursor_events = cursor_account::filter_events_for_application_analytics(
                &all_cursor_events,
                &request.heatmap_filter,
            );
            stream_trend_with_cursor(
                conn,
                &request.heatmap_filter,
                prices,
                &mut lookup,
                "day",
                &heatmap_cursor_events,
            )?
        };

    let weekly_cursor_events =
        cursor_account::filter_events_for_weekly_window(&all_cursor_events, &request.filter);
    let billing_windows = billing_windows_with_lookup(
        conn,
        &request.filter,
        prices,
        &mut lookup,
        now_utc,
        &weekly_cursor_events,
    )?;

    let cursor_account_usage = cursor_account::summarize_events_filtered(
        &all_cursor_events,
        Some(&request.filter),
        cursor_as_of,
    );

    let month_filter = budget::local_month_filter(now_local);
    let month_overview = if month_filter == request.filter {
        primary.overview.clone()
    } else {
        stream_overview(conn, &month_filter, &mut lookup)?
    };
    let budget_status = budget::status_from_overview(&month_overview, budget_config, now_local);

    Ok(OverviewBundleDto {
        options,
        overview: primary.overview,
        previous,
        trend: primary.trend,
        heatmap,
        models: primary.models,
        projects: primary.projects,
        sessions: primary.sessions,
        billing_windows,
        cursor_account_usage,
        budget_status,
    })
}
