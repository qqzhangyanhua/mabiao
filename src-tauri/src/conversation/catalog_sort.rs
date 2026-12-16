//! 对话目录排序。结束时间仍走 SQL；Token、费用、首字、出字速度先取出排序键再分页，
//! 空值一律排在有效值之后。展示值仍由 `hydrate` 注水，这里只决定顺序。

use std::cmp::Ordering;
use std::collections::HashMap;

use rusqlite::{params_from_iter, types::Value, Connection};

use crate::domain::{
    ConversationPage, ConversationQuery, ConversationSessionRow, PriceTable, Source,
    MAX_VALID_TOKENS_PER_SECOND, MAX_VALID_TTFT_MS, MIN_VALID_DECODE_MS, MIN_VALID_DECODE_TOKENS,
};
use crate::query::sql::{
    install_prices, preagg_rollup_for_pricing, COST_EXPR, PRICE_JOINS, ROLLUP_COST_EXPR,
    ROLLUP_PRICE_JOINS,
};

use super::event_store::event_index_ready_sql;
use super::hydrate;
use super::session_store::row_from_sql;
use super::DEFAULT_PAGE_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CatalogSortKey {
    EndedAt,
    Tokens,
    Cost,
    Ttft,
    Speed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CatalogSortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CatalogOrder {
    pub key: CatalogSortKey,
    pub dir: CatalogSortDir,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct CatalogSortRow {
    pub source: String,
    pub session_id: String,
    pub match_rank: i64,
    pub ended_at: String,
    pub total_tokens: Option<i64>,
    pub non_cache_tokens: Option<i64>,
    pub cost: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
}

pub(super) fn catalog_order(query: &ConversationQuery) -> CatalogOrder {
    let key = match query.sort_by.as_deref() {
        Some("tokens") => CatalogSortKey::Tokens,
        Some("cost") => CatalogSortKey::Cost,
        Some("ttft") => CatalogSortKey::Ttft,
        Some("speed") => CatalogSortKey::Speed,
        Some("ended_at") => CatalogSortKey::EndedAt,
        _ => CatalogSortKey::EndedAt,
    };
    let dir = if query.sort_dir.as_deref() == Some("asc") {
        CatalogSortDir::Asc
    } else {
        CatalogSortDir::Desc
    };
    CatalogOrder { key, dir }
}

/// 未声明排序时保持原先的结束时间倒序（含开始时间回退），避免改动既有目录顺序。
pub(super) fn is_default_catalog_order(query: &ConversationQuery) -> bool {
    query.sort_by.as_deref().unwrap_or("").is_empty() && query.sort_dir.as_deref() != Some("asc")
}

pub(super) fn needs_metric_sort(query: &ConversationQuery) -> bool {
    !matches!(catalog_order(query).key, CatalogSortKey::EndedAt)
}

pub(super) fn displayed_ended_expr() -> &'static str {
    "COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '')"
}

pub(super) fn ended_order_sql(
    ended_expr: &str,
    source_expr: &str,
    id_expr: &str,
    dir: CatalogSortDir,
) -> String {
    let direction = match dir {
        CatalogSortDir::Asc => "ASC",
        CatalogSortDir::Desc => "DESC",
    };
    format!(
        "CASE WHEN ({ended_expr}) = '' THEN 1 ELSE 0 END ASC, ({ended_expr}) {direction}, {source_expr} ASC, {id_expr} ASC"
    )
}

pub(super) fn page_window(query: &ConversationQuery, cap: u32) -> (u32, usize) {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, cap);
    let start = usize::try_from((page - 1) * page_size).unwrap_or(usize::MAX);
    (page_size, start)
}

pub(super) fn cmp_catalog_rows(
    left: &CatalogSortRow,
    right: &CatalogSortRow,
    order: CatalogOrder,
    basis: crate::domain::TokenDisplayBasis,
) -> Ordering {
    let primary = match order.key {
        CatalogSortKey::EndedAt => cmp_text(&left.ended_at, &right.ended_at, order.dir),
        CatalogSortKey::Tokens => {
            let (left_tokens, right_tokens) = match basis {
                crate::domain::TokenDisplayBasis::WithoutCache => {
                    (left.non_cache_tokens, right.non_cache_tokens)
                }
                crate::domain::TokenDisplayBasis::WithCache => {
                    (left.total_tokens, right.total_tokens)
                }
            };
            cmp_optional(left_tokens, right_tokens, order.dir)
        }
        CatalogSortKey::Cost => cmp_optional_f64(left.cost, right.cost, order.dir),
        CatalogSortKey::Ttft => cmp_optional_f64(left.ttft_ms, right.ttft_ms, order.dir),
        CatalogSortKey::Speed => {
            cmp_optional_f64(left.tokens_per_second, right.tokens_per_second, order.dir)
        }
    };
    primary
        .then_with(|| left.source.cmp(&right.source))
        .then_with(|| left.session_id.cmp(&right.session_id))
}

fn cmp_text(left: &str, right: &str, dir: CatalogSortDir) -> Ordering {
    let left = nonempty(left);
    let right = nonempty(right);
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => directed(left.cmp(right), dir),
    }
}

fn cmp_optional<T: Ord>(left: Option<T>, right: Option<T>, dir: CatalogSortDir) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => directed(left.cmp(&right), dir),
    }
}

fn cmp_optional_f64(left: Option<f64>, right: Option<f64>, dir: CatalogSortDir) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => directed(left.total_cmp(&right), dir),
    }
}

fn directed(order: Ordering, dir: CatalogSortDir) -> Ordering {
    if dir == CatalogSortDir::Desc {
        order.reverse()
    } else {
        order
    }
}

fn nonempty(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// 按实际排序键生成最小必要子查询（只关联该排序键用到的表，且优先复用 `usage_rollup`）。
pub(super) fn metric_select_and_joins(
    alias: &str,
    key: CatalogSortKey,
    rollup_ready: bool,
) -> (&'static str, String) {
    match key {
        CatalogSortKey::Tokens => {
            let (table, non_cache) = if rollup_ready {
                (
                    "usage_rollup",
                    crate::query::sql::non_cache_sum_sql(
                        "SUM(r.total_tokens)",
                        "SUM(r.cache_read_tokens)",
                        "SUM(r.cache_creation_tokens)",
                    ),
                )
            } else {
                (
                    "usage_records",
                    crate::query::sql::non_cache_sum_sql(
                        "SUM(r.total_tokens)",
                        "SUM(r.cache_read_tokens)",
                        "SUM(r.cache_creation_tokens)",
                    ),
                )
            };
            let joins = format!(
                r#"
                LEFT JOIN (
                    SELECT usage.source,
                           COALESCE(NULLIF(copies.folded_into, ''), usage.session_id) AS session_id,
                           SUM(usage.total_tokens) AS total_tokens,
                           SUM(usage.non_cache_tokens) AS non_cache_tokens
                    FROM (
                        SELECT r.source, r.session_id,
                               SUM(r.total_tokens) AS total_tokens,
                               {non_cache} AS non_cache_tokens
                        FROM {table} r
                        GROUP BY r.source, r.session_id
                    ) AS usage
                    LEFT JOIN conversation_sessions AS copies
                      ON copies.source = usage.source AND copies.session_id = usage.session_id
                    GROUP BY usage.source, COALESCE(NULLIF(copies.folded_into, ''), usage.session_id)
                ) AS usage_metrics
                  ON usage_metrics.source = {alias}.source
                 AND usage_metrics.session_id = {alias}.session_id
                "#
            );
            (
                "usage_metrics.total_tokens, NULL, NULL, NULL, usage_metrics.non_cache_tokens",
                joins,
            )
        }
        CatalogSortKey::Cost => {
            let usage_subquery = if rollup_ready {
                let preagg = preagg_rollup_for_pricing(
                    "SELECT * FROM usage_rollup",
                    "src.source AS source, src.session_id AS session_id",
                    "src.source, src.session_id",
                );
                format!(
                    "SELECT d.source, d.session_id, SUM({ROLLUP_COST_EXPR}) AS cost
                     FROM ({preagg}) d
                     {ROLLUP_PRICE_JOINS}
                     GROUP BY d.source, d.session_id"
                )
            } else {
                format!(
                    "SELECT r.source, r.session_id, SUM({COST_EXPR}) AS cost
                     FROM usage_records r
                     {PRICE_JOINS}
                     GROUP BY r.source, r.session_id"
                )
            };
            let joins = format!(
                r#"
                LEFT JOIN (
                    SELECT usage.source,
                           COALESCE(NULLIF(copies.folded_into, ''), usage.session_id) AS session_id,
                           SUM(usage.cost) AS cost
                    FROM ({usage_subquery}) AS usage
                    LEFT JOIN conversation_sessions AS copies
                      ON copies.source = usage.source AND copies.session_id = usage.session_id
                    GROUP BY usage.source, COALESCE(NULLIF(copies.folded_into, ''), usage.session_id)
                ) AS usage_metrics
                  ON usage_metrics.source = {alias}.source
                 AND usage_metrics.session_id = {alias}.session_id
                "#
            );
            ("NULL, usage_metrics.cost, NULL, NULL, NULL", joins)
        }
        CatalogSortKey::Ttft | CatalogSortKey::Speed => {
            let joins = format!(
                r#"
                LEFT JOIN (
                    SELECT r.source, r.session_id,
                           AVG(CASE WHEN r.ttft_ms > 0 AND r.ttft_ms <= {max_ttft} THEN r.ttft_ms END) AS ttft_ms,
                           AVG({speed}) AS tokens_per_second
                    FROM usage_records r
                    WHERE r.ttft_ms IS NOT NULL OR r.decode_ms IS NOT NULL
                    GROUP BY r.source, r.session_id
                ) AS timing_metrics
                  ON timing_metrics.source = {alias}.source
                 AND timing_metrics.session_id = {alias}.session_id
                "#,
                speed = speed_sql(),
                max_ttft = MAX_VALID_TTFT_MS,
            );
            (
                "NULL, NULL, timing_metrics.ttft_ms, timing_metrics.tokens_per_second, NULL",
                joins,
            )
        }
        CatalogSortKey::EndedAt => ("NULL, NULL, NULL, NULL, NULL", String::new()),
    }
}

fn speed_sql() -> String {
    let sources = Source::ALL
        .into_iter()
        .filter(|source| source.speed_uses_output_tokens_only())
        .map(|source| format!("'{}'", source.as_str()))
        .collect::<Vec<_>>()
        .join(", ");
    let generated = format!(
        "CASE WHEN r.source IN ({sources}) THEN r.output_tokens ELSE r.output_tokens + r.reasoning_tokens END"
    );
    format!(
        "CASE WHEN r.decode_ms >= {MIN_VALID_DECODE_MS} \
         AND ({generated}) >= {MIN_VALID_DECODE_TOKENS} \
         AND (({generated}) * 1000.0 / r.decode_ms) <= {MAX_VALID_TOKENS_PER_SECOND} \
         THEN (({generated}) * 1000.0 / r.decode_ms) ELSE NULL END"
    )
}

pub(super) fn query_sort_rows(
    conn: &Connection,
    sql: &str,
    params: &[Value],
) -> Result<Vec<CatalogSortRow>, String> {
    let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(CatalogSortRow {
                source: row.get(0)?,
                session_id: row.get(1)?,
                match_rank: row.get(2)?,
                ended_at: row.get(3)?,
                total_tokens: row.get(4)?,
                cost: row.get(5)?,
                ttft_ms: row.get(6)?,
                tokens_per_second: row.get(7)?,
                non_cache_tokens: row.get(8)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(super) fn metric_sorted_page(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    predicate: &str,
    params: Vec<Value>,
    cap: u32,
) -> Result<ConversationPage, String> {
    let order = catalog_order(query);
    if order.key == CatalogSortKey::Cost {
        install_prices(conn, prices)?;
    }
    let rollup_ready = crate::store::rollup_is_ready(conn);
    let (metric_cols, joins) = metric_select_and_joins("sessions", order.key, rollup_ready);
    let ended = displayed_ended_expr();
    let sql = format!(
        r#"
        SELECT sessions.source, sessions.session_id, -1 AS match_rank,
               {ended} AS ended_at,
               {metric_cols}
        FROM conversation_sessions AS sessions
        LEFT JOIN cursor_sessions AS cursor_times
          ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
        {joins}
        WHERE {predicate}
        "#,
    );
    let mut keys = query_sort_rows(conn, &sql, &params)?;
    let basis = crate::domain::TokenDisplayBasis::parse(query.token_basis.as_deref());
    keys.sort_by(|left, right| cmp_catalog_rows(left, right, order, basis));
    let (mut rows, total) = rows_for_sorted_keys(conn, keys, query, cap)?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;
    Ok(ConversationPage { rows, total })
}

pub(super) fn rows_for_sorted_keys(
    conn: &Connection,
    keys: Vec<CatalogSortRow>,
    query: &ConversationQuery,
    cap: u32,
) -> Result<(Vec<ConversationSessionRow>, u32), String> {
    let total = u32::try_from(keys.len()).unwrap_or(u32::MAX);
    let (page_size, start) = page_window(query, cap);
    let slice = if start >= keys.len() {
        Vec::new()
    } else {
        keys.into_iter()
            .skip(start)
            .take(page_size as usize)
            .map(|row| (row.source, row.session_id, row.match_rank))
            .collect::<Vec<_>>()
    };
    let rows = load_rows_for_keys(conn, &slice)?;
    Ok((rows, total))
}

pub(super) fn load_rows_for_keys(
    conn: &Connection,
    keys: &[(String, String, i64)],
) -> Result<Vec<ConversationSessionRow>, String> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let ready_sql = event_index_ready_sql("sessions");
    let placeholders = keys.iter().map(|_| "(?, ?)").collect::<Vec<_>>().join(", ");
    let sql = format!(
        r#"
        SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
               COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
               COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
               sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
               {ready_sql},
               -1,
               sessions.canonical_project
        FROM conversation_sessions AS sessions
        LEFT JOIN cursor_sessions AS cursor_times
          ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
        WHERE (sessions.source, sessions.session_id) IN ({placeholders})
        "#
    );
    let mut params = Vec::with_capacity(keys.len() * 2);
    for (source, session_id, _) in keys {
        params.push(Value::Text(source.clone()));
        params.push(Value::Text(session_id.clone()));
    }
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let loaded = statement
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut by_key = HashMap::with_capacity(loaded.len());
    for row in loaded {
        by_key.insert((row.source.clone(), row.session_id.clone()), row);
    }
    let mut ordered = Vec::with_capacity(keys.len());
    for (source, session_id, match_rank) in keys {
        let Some(mut row) = by_key.remove(&(source.clone(), session_id.clone())) else {
            continue;
        };
        row.match_field = match *match_rank {
            0 => Some(crate::domain::ConversationMatchField::Title),
            1 => Some(crate::domain::ConversationMatchField::Body),
            _ => None,
        };
        ordered.push(row);
    }
    Ok(ordered)
}
