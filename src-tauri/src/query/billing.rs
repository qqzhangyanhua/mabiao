use chrono::{DateTime, Utc};
use rusqlite::{params_from_iter, types::Value, Connection};

use crate::billing_window;
use crate::cursor_account;
use crate::domain::{BillingWindowsDto, CursorUsageEvent, Filter, PriceTable, Source};

use super::sql::*;

pub fn billing_windows(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    now: DateTime<Utc>,
) -> Result<BillingWindowsDto, String> {
    let mut lookup = super::stream::FastPriceLookup::new(prices);
    let cursor_events = cursor_account::events_for_weekly_window(conn, filter)?;
    billing_windows_with_lookup(conn, filter, prices, &mut lookup, now, &cursor_events)
}

/// 零 `price_rows` 临时表版本：用 `FastPriceLookup` 直接在 Rust 侧套价，供 `overview_bundle` 复用。
pub(super) fn billing_windows_with_lookup(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    lookup: &mut super::stream::FastPriceLookup<'_>,
    now: DateTime<Utc>,
    cursor_events: &[CursorUsageEvent],
) -> Result<BillingWindowsDto, String> {
    let scoped = Filter {
        from: None,
        to: None,
        sources: filter.sources.clone(),
        models: filter.models.clone(),
        projects: filter.projects.clone(),
        providers: filter.providers.clone(),
    };
    let (mut clauses, mut params) = filter_clauses(&scoped);
    // 日期前缀比较能走 idx_usage_occurred；substr(occurred_at) 会废掉索引。
    clauses.push("r.occurred_at >= ?".to_string());
    params.push(Value::Text(billing_window::lookback_date(now)));
    let sql = format!(
        "SELECT
            r.occurred_at, r.source, r.session_id,
            r.model, r.provider, r.service_tier, r.native_cost,
            r.input_tokens, r.output_tokens, r.cache_read_tokens,
            r.cache_creation_tokens, r.cache_creation_1h_tokens,
            r.reasoning_tokens, r.total_tokens
        FROM usage_records r
        {}",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    let mut events = Vec::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let source_str = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let source = Source::parse(source_str).ok_or_else(|| format!("未知来源：{source_str}"))?;
        let model = row
            .get_ref(3)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(4)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let service_tier = row
            .get_ref(5)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let native_cost: Option<f64> = row.get(6).map_err(|e| e.to_string())?;
        let input_tokens: i64 = row.get(7).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(8).map_err(|e| e.to_string())?;
        let cache_read_tokens: i64 = row.get(9).map_err(|e| e.to_string())?;
        let cache_creation_tokens: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cache_creation_1h_tokens: i64 = row.get(11).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(12).map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(13).map_err(|e| e.to_string())?;
        let entry = lookup.get(model, provider);
        let derived = pricing::apply_entry(
            &pricing::PricedUsage {
                model,
                provider,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_creation_tokens,
                cache_creation_1h_tokens,
                native_cost,
                service_tier,
            },
            entry,
        );
        events.push(billing_window::BillingEvent {
            occurred_at: row.get(0).map_err(|e| e.to_string())?,
            source,
            session_id: row.get(2).map_err(|e| e.to_string())?,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            reasoning_tokens,
            total_tokens,
            cost: derived.amount,
            unpriced: derived.unpriced,
        });
    }
    let dto = billing_window::summarize_events(&events, now);
    Ok(billing_window::attach_cursor_weekly(
        dto,
        cursor_events,
        prices,
        now,
    ))
}
