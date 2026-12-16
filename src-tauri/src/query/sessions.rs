use rusqlite::{params_from_iter, types::Value, Connection};

use crate::domain::{
    call_latency_metrics, non_cache_tokens, CostSource, Filter, PriceTable, SessionPage,
    SessionQuery, SessionRow, Source, TokenDisplayBasis, TurnRow, UsageCallPage, UsageCallRow,
    MAX_VALID_TOKENS_PER_SECOND, MAX_VALID_TTFT_MS, MIN_VALID_DECODE_MS, MIN_VALID_DECODE_TOKENS,
};
use crate::rollup_source::rollup_source;
use crate::rollup_split::rollup_plan;

use super::session_timing::SessionTimingQuery;
use super::sql::*;

pub fn top_sessions(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    limit: usize,
) -> Result<Vec<SessionRow>, String> {
    top_sessions_for_basis(conn, filter, prices, limit, TokenDisplayBasis::WithCache)
}

pub fn top_sessions_for_basis(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    limit: usize,
    basis: TokenDisplayBasis,
) -> Result<Vec<SessionRow>, String> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    install_prices(conn, prices)?;
    top_sessions_installed(conn, filter, limit, basis)
}

pub(super) fn top_sessions_installed(
    conn: &Connection,
    filter: &Filter,
    limit: usize,
    basis: TokenDisplayBasis,
) -> Result<Vec<SessionRow>, String> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    // 先不算费用挑出 Top N 会话，把 4 路 price_rows JOIN 从数万行缩到仅这 N 场会话。
    let sql = session_rollup_sql(&inner.sql, false, true, basis);
    let mut params = inner.params.clone();
    params.push(Value::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows: Vec<SessionRow> = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(SessionRow {
                source: row.get(0)?,
                session_id: row.get(1)?,
                total_tokens: row.get(2)?,
                started_at: row.get(3)?,
                ended_at: row.get(4)?,
                project: row.get(5)?,
                model: row.get(6)?,
                source_file: row.get(7)?,
                cost: row.get(8)?,
                unpriced: row.get::<_, i64>(9)? > 0,
                non_cache_tokens: row.get(10)?,
                timing: Default::default(),
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Ok(rows);
    }

    let keys: Vec<(String, String)> = rows
        .iter()
        .map(|row| (row.source.clone(), row.session_id.clone()))
        .collect();
    let key_predicates = keys
        .iter()
        .map(|_| "(src.source = ? AND src.session_id = ?)")
        .collect::<Vec<_>>()
        .join(" OR ");
    let filtered_inner = format!("SELECT * FROM ({}) src WHERE {key_predicates}", inner.sql);
    let preagg = preagg_rollup_for_pricing(
        &filtered_inner,
        "src.source AS source, src.session_id AS session_id",
        "src.source, src.session_id",
    );
    let cost_sql = format!(
        "SELECT d.source, d.session_id,
                SUM({ROLLUP_COST_EXPR}) AS cost,
                COALESCE(SUM({ROLLUP_UNPRICED_EXPR}), 0) AS unpriced_count
         FROM ({preagg}) d
         {ROLLUP_PRICE_JOINS}
         GROUP BY d.source, d.session_id"
    );
    let mut cost_params = inner.params;
    for (source, session_id) in &keys {
        cost_params.push(Value::Text(source.clone()));
        cost_params.push(Value::Text(session_id.clone()));
    }
    let mut cost_stmt = conn.prepare(&cost_sql).map_err(|e| e.to_string())?;
    let mut costs: std::collections::HashMap<(String, String), (Option<f64>, bool)> =
        std::collections::HashMap::with_capacity(keys.len());
    for item in cost_stmt
        .query_map(params_from_iter(cost_params.iter()), |row| {
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                (row.get::<_, Option<f64>>(2)?, row.get::<_, i64>(3)? > 0),
            ))
        })
        .map_err(|e| e.to_string())?
    {
        let (key, val) = item.map_err(|e| e.to_string())?;
        costs.insert(key, val);
    }

    let mut timings = SessionTimingQuery::load_batch(conn, filter, &keys)?;
    for row in &mut rows {
        let key = (row.source.clone(), row.session_id.clone());
        if let Some((cost, unpriced)) = costs.remove(&key) {
            row.cost = cost;
            row.unpriced = unpriced;
        }
        if let Some(timing) = timings.remove(&key) {
            row.timing = timing;
        }
    }
    Ok(rows)
}

/// 会话列表的分页查询：搜索（session/项目/模型/应用/原始文件）、排序、分页均在 SQL 层完成。
/// 汇总与当前页共用一次 MATERIALIZED 聚合，避免对消耗记录扫两遍。
pub fn sessions_page(
    conn: &Connection,
    prices: &PriceTable,
    query: &SessionQuery,
) -> Result<SessionPage, String> {
    let include_cost = query.include_cost.unwrap_or(false);
    if include_cost {
        install_prices(conn, prices)?;
    }
    let inner = rollup_source(
        &rollup_plan(
            query.filter.from.as_deref(),
            query.filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        &query.filter,
    );
    let sessions_cte = session_rollup_sql(
        &inner.sql,
        include_cost,
        false,
        TokenDisplayBasis::WithCache,
    );
    let mut params = inner.params;

    let search_clause = match query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(search) => {
            let pattern = format!("%{}%", escape_like(search));
            for _ in 0..5 {
                params.push(Value::Text(pattern.clone()));
            }
            "WHERE (session_id LIKE ? ESCAPE '\\' OR project LIKE ? ESCAPE '\\'
                OR model LIKE ? ESCAPE '\\' OR source LIKE ? ESCAPE '\\'
                OR source_file LIKE ? ESCAPE '\\')"
                .to_string()
        }
        None => String::new(),
    };

    let basis = TokenDisplayBasis::parse(query.token_basis.as_deref());
    let sort_column = match query.sort_by.as_deref() {
        Some("session") => "session_id",
        Some("application") => "source",
        Some("project") => "project",
        Some("model") => "model",
        Some("cost") => "cost",
        Some("time") => "ended_at",
        _ => match basis {
            TokenDisplayBasis::WithoutCache => "non_cache_tokens",
            TokenDisplayBasis::WithCache => "total_tokens",
        },
    };
    let sort_dir = if query.sort_dir.as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 20_000);
    let offset = (page - 1) * page_size;
    params.push(Value::Integer(page_size as i64));
    params.push(Value::Integer(offset as i64));

    let sql = format!(
        "WITH sessions AS MATERIALIZED ({sessions_cte}),
            filtered AS MATERIALIZED (
                SELECT * FROM sessions {search_clause}
            ),
            summary AS (
                SELECT COUNT(*) AS match_count,
                    COALESCE(SUM(total_tokens), 0) AS match_tokens,
                    MAX(ended_at) AS match_last_ended,
                    COALESCE(SUM(non_cache_tokens), 0) AS match_non_cache
                FROM filtered
            ),
            page AS (
                SELECT session_id, source, project, model, total_tokens, started_at, ended_at,
                    source_file, cost, unpriced_count, non_cache_tokens
                FROM filtered
                ORDER BY {sort_column} {sort_dir}, session_id ASC
                LIMIT ? OFFSET ?
            )
         SELECT summary.match_count, summary.match_tokens, summary.match_last_ended,
            page.session_id, page.source, page.project, page.model, page.total_tokens,
            page.started_at, page.ended_at, page.source_file, page.cost, page.unpriced_count,
            summary.match_non_cache, page.non_cache_tokens
         FROM summary
         LEFT JOIN page ON 1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let raw = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, u32>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<f64>>(11)?,
                row.get::<_, Option<i64>>(12)?,
                row.get::<_, i64>(13)?,
                row.get::<_, Option<i64>>(14)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut total = 0;
    let mut total_tokens = 0;
    let mut non_cache_tokens = 0;
    let mut last_ended = None;
    let mut rows = Vec::new();
    let mut timing = SessionTimingQuery::new(conn, &query.filter)?;
    for (
        match_count,
        match_tokens,
        match_last_ended,
        session_id,
        source,
        project,
        model,
        row_tokens,
        started_at,
        ended_at,
        source_file,
        cost,
        unpriced_count,
        match_non_cache,
        row_non_cache,
    ) in raw
    {
        total = match_count;
        total_tokens = match_tokens;
        non_cache_tokens = match_non_cache;
        last_ended = match_last_ended;
        let Some(session_id) = session_id else {
            continue;
        };
        let source = source.unwrap_or_default();
        rows.push(SessionRow {
            timing: timing.get(&source, &session_id)?,
            session_id,
            source,
            project: project.unwrap_or_default(),
            model: model.unwrap_or_default(),
            total_tokens: row_tokens.unwrap_or(0),
            started_at: started_at.unwrap_or_default(),
            ended_at: ended_at.unwrap_or_default(),
            source_file: source_file.unwrap_or_default(),
            cost,
            unpriced: unpriced_count.unwrap_or(0) > 0,
            non_cache_tokens: row_non_cache.unwrap_or(0),
        });
    }

    Ok(SessionPage {
        rows,
        total,
        total_tokens,
        non_cache_tokens,
        last_ended,
    })
}

pub fn session_turns(
    conn: &Connection,
    session_id: &str,
    source: Option<&str>,
    filter: &Filter,
    prices: &PriceTable,
) -> Result<Vec<TurnRow>, String> {
    install_prices(conn, prices)?;
    let (mut clauses, mut params) = filter_clauses(filter);
    clauses.push("r.session_id = ?".to_string());
    params.push(Value::Text(session_id.to_string()));
    if let Some(source) = source {
        clauses.push("r.source = ?".to_string());
        params.push(Value::Text(source.to_string()));
    }
    let sql = format!(
        "SELECT r.occurred_at, r.model, r.provider,
            r.input_tokens, r.output_tokens, r.cache_read_tokens, r.cache_creation_tokens,
            r.reasoning_tokens, r.total_tokens, r.source_file,
            {COST_EXPR},
            {UNPRICED_EXPR},
            {COST_SOURCE_EXPR}
        FROM usage_records r
        {PRICE_JOINS}
        {}
        ORDER BY r.occurred_at",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            let cost: Option<f64> = row.get(10)?;
            let unpriced: i64 = row.get(11)?;
            let cost_source = CostSource::from_sql(row.get::<_, String>(12)?.as_str());
            Ok(TurnRow {
                occurred_at: row.get(0)?,
                model: row.get(1)?,
                provider: row.get(2)?,
                input_tokens: row.get(3)?,
                output_tokens: row.get(4)?,
                cache_read_tokens: row.get(5)?,
                cache_creation_tokens: row.get(6)?,
                reasoning_tokens: row.get(7)?,
                total_tokens: row.get(8)?,
                source_file: row.get(9)?,
                cost,
                unpriced: unpriced > 0,
                cost_source,
                cost_note: Some(cost_source.note().to_string()),
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

const MAX_USAGE_CALL_PAGE_SIZE: u32 = 200;

fn usage_call_order_by(
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
    basis: TokenDisplayBasis,
) -> String {
    let dir = if sort_dir == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    match sort_by {
        Some("tokens") => {
            let rank = match basis {
                TokenDisplayBasis::WithoutCache => non_cache_sum_sql(
                    "r.total_tokens",
                    "r.cache_read_tokens",
                    "r.cache_creation_tokens",
                ),
                TokenDisplayBasis::WithCache => "r.total_tokens".to_string(),
            };
            format!("{rank} {dir}, r.occurred_at DESC, r.source ASC, r.session_id ASC")
        }
        Some("cost") => format!(
            "CASE WHEN ({COST_EXPR}) IS NULL THEN 1 ELSE 0 END ASC, ({COST_EXPR}) {dir}, r.occurred_at DESC, r.source ASC, r.session_id ASC"
        ),
        Some("ttft") => format!(
            "CASE WHEN r.ttft_ms > 0 AND r.ttft_ms <= {MAX_VALID_TTFT_MS} THEN 0 ELSE 1 END ASC, r.ttft_ms {dir}, r.occurred_at DESC, r.source ASC, r.session_id ASC"
        ),
        Some("speed") => {
            // 与 domain::call_latency_metrics 及 Source::speed_uses_output_tokens_only 保持同口径
            let generated = "CASE WHEN r.source IN ('agy', 'codex', 'trae') THEN r.output_tokens ELSE r.output_tokens + r.reasoning_tokens END";
            let speed_expr = format!(
                "CASE WHEN r.decode_ms >= {MIN_VALID_DECODE_MS} \
                 AND ({generated}) >= {MIN_VALID_DECODE_TOKENS} \
                 AND (({generated}) * 1000.0 / r.decode_ms) <= {MAX_VALID_TOKENS_PER_SECOND} \
                 THEN (({generated}) * 1000.0 / r.decode_ms) ELSE NULL END"
            );
            format!(
                "CASE WHEN ({speed_expr}) IS NULL THEN 1 ELSE 0 END ASC, ({speed_expr}) {dir}, r.occurred_at DESC, r.source ASC, r.session_id ASC"
            )
        }
        _ => format!("r.occurred_at {dir}, r.source ASC, r.session_id ASC"),
    }
}

/// 按当前筛选分页列出单条消耗记录，供 Provider 等聚合页下钻「明细调用」。
pub fn usage_calls_page(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    page: u32,
    page_size: u32,
) -> Result<UsageCallPage, String> {
    usage_calls_page_sorted(conn, filter, prices, page, page_size, None, None)
}

/// 支持按时间 / 总量 / 费用 / 速度 / 首字排序的明细调用分页查询。
pub fn usage_calls_page_sorted(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    page: u32,
    page_size: u32,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> Result<UsageCallPage, String> {
    usage_calls_page_for_basis(
        conn,
        filter,
        prices,
        page,
        page_size,
        sort_by,
        sort_dir,
        TokenDisplayBasis::WithCache,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn usage_calls_page_for_basis(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    page: u32,
    page_size: u32,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
    basis: TokenDisplayBasis,
) -> Result<UsageCallPage, String> {
    install_prices(conn, prices)?;
    let page = page.max(1);
    let page_size = page_size.clamp(1, MAX_USAGE_CALL_PAGE_SIZE);
    let (clauses, params) = filter_clauses(filter);
    let where_sql = where_sql(&clauses);
    let total = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM usage_records r {where_sql}"),
            params_from_iter(params.iter()),
            |row| row.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())? as u32;
    let offset = i64::from((page - 1) * page_size);
    let mut list_params = params;
    list_params.push(Value::Integer(i64::from(page_size)));
    list_params.push(Value::Integer(offset));
    let order_by = usage_call_order_by(sort_by, sort_dir, basis);
    let sql = format!(
        "SELECT r.occurred_at, r.source, r.model, r.provider, r.project, r.session_id,
            r.input_tokens, r.output_tokens, r.cache_read_tokens, r.cache_creation_tokens,
            r.reasoning_tokens, r.total_tokens,
            {COST_EXPR},
            {UNPRICED_EXPR},
            r.ttft_ms, r.decode_ms
        FROM usage_records r
        {PRICE_JOINS}
        {where_sql}
        ORDER BY {order_by}
        LIMIT ? OFFSET ?"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(list_params.iter()), |row| {
            let source: String = row.get(1)?;
            let output_tokens: i64 = row.get(7)?;
            let cache_read_tokens: i64 = row.get(8)?;
            let cache_creation_tokens: i64 = row.get(9)?;
            let reasoning_tokens: i64 = row.get(10)?;
            let total_tokens: i64 = row.get(11)?;
            let metrics = call_latency_metrics(
                Source::parse(&source),
                row.get(14)?,
                row.get(15)?,
                output_tokens,
                reasoning_tokens,
            );
            Ok(UsageCallRow {
                occurred_at: row.get(0)?,
                source,
                model: row.get(2)?,
                provider: row.get(3)?,
                project: row.get(4)?,
                session_id: row.get(5)?,
                input_tokens: row.get(6)?,
                output_tokens,
                cache_read_tokens,
                cache_creation_tokens,
                reasoning_tokens,
                total_tokens,
                non_cache_tokens: non_cache_tokens(
                    total_tokens,
                    cache_read_tokens,
                    cache_creation_tokens,
                ),
                cost: row.get(12)?,
                unpriced: row.get::<_, i64>(13)? > 0,
                ttft_ms: metrics.ttft_ms,
                tokens_per_second: metrics.tokens_per_second,
                speed_absent_reason: metrics.speed_absent_reason,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(UsageCallPage { rows, total })
}
