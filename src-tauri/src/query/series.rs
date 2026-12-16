use std::collections::HashMap;

use rusqlite::{params_from_iter, Connection};

use crate::cursor_account;
use crate::domain::{
    non_cache_tokens, token_share, CursorUsageEvent, Filter, ModelLatencyAccumulator,
    ModelLatencyBenchmark, ModelTrendPoint, NamedAmount, PriceTable, ProjectUsageRow, SeriesPoint,
    Source, TokenDisplayBasis,
};
use crate::rollup_source::rollup_source;
use crate::rollup_split::rollup_plan;

use super::sql::*;

pub fn trend(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
) -> Result<Vec<SeriesPoint>, String> {
    install_prices(conn, prices)?;
    let events = cursor_account::events_for_application_analytics(conn, filter)?;
    trend_installed_with_cursor(conn, filter, prices, grain, &events)
}

pub(super) fn trend_installed_with_cursor(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
    cursor_events: &[CursorUsageEvent],
) -> Result<Vec<SeriesPoint>, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some(grain),
        ),
        filter,
    );
    let bucket = bucket_expr(grain);
    let sql = format!(
        "SELECT {bucket} AS bucket,
            SUM(d.total_tokens),
            SUM(d.input_tokens),
            SUM(d.output_tokens),
            SUM(d.cache_read_tokens),
            SUM(d.cache_creation_tokens),
            SUM(d.reasoning_tokens),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR})
        FROM ({}) d
        {ROLLUP_PRICE_JOINS}
        GROUP BY 1
        ORDER BY 1",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            let total_tokens: i64 = row.get(1)?;
            let cache_read_tokens: i64 = row.get(4)?;
            let cache_creation_tokens: i64 = row.get(5)?;
            Ok(SeriesPoint {
                bucket: row.get(0)?,
                total_tokens,
                input_tokens: row.get(2)?,
                output_tokens: row.get(3)?,
                cache_read_tokens,
                cache_creation_tokens,
                reasoning_tokens: row.get(6)?,
                cost: row.get(7)?,
                cache_savings_usd: row.get(8)?,
                non_cache_tokens: non_cache_tokens(
                    total_tokens,
                    cache_read_tokens,
                    cache_creation_tokens,
                ),
            })
        })
        .map_err(|e| e.to_string())?;
    let points = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(crate::cursor_overlay::attach_cursor_trend(
        points,
        cursor_events,
        prices,
        grain,
    ))
}

/// 模型统计页顶部 KPI 微折线趋势：仅统计本机消耗记录（与 `breakdown("model")` 同口径，不叠加 Cursor 账号用量）。
pub fn model_trend(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
) -> Result<Vec<ModelTrendPoint>, String> {
    install_prices(conn, prices)?;
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some(grain),
        ),
        filter,
    );
    let bucket = bucket_expr(grain);
    let sql = format!(
        "SELECT {bucket} AS bucket,
            COUNT(DISTINCT d.model),
            COALESCE(SUM(d.total_tokens), 0),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR})
        FROM ({}) d
        {ROLLUP_PRICE_JOINS}
        GROUP BY 1
        ORDER BY 1",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok(ModelTrendPoint {
                bucket: row.get(0)?,
                model_count: row.get::<_, u32>(1)?,
                total_tokens: row.get(2)?,
                cost: row.get(3)?,
                cache_savings_usd: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// 按本地一天中的第几个小时（0–23）跨天汇总 token。
///
/// 与 `trend(grain="hour")` 不同：这里合并所有日期的同一小时，不保留时间轴。
/// 小时无法从日级预聚合还原，强制走明细。
pub fn hour_of_day(conn: &Connection, filter: &Filter) -> Result<[i64; 24], String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some("hour"),
        ),
        filter,
    );
    let sql = format!(
        "SELECT CAST(strftime('%H', d.first_at, 'localtime') AS INTEGER),
                COALESCE(SUM(d.total_tokens), 0)
         FROM ({}) d
         GROUP BY 1",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut hours = [0i64; 24];
    for row in rows {
        let (hour, tokens) = row.map_err(|e| e.to_string())?;
        let Some(hour) = hour else {
            continue;
        };
        if (0..24).contains(&hour) {
            hours[hour as usize] = tokens;
        }
    }
    Ok(hours)
}

/// 按本地日历日汇总 token。与 `trend(grain="day")` 不同：这里用本地日切，不叠 Cursor 账号用量。
pub fn tokens_by_local_day(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<(String, i64)>, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some("hour"),
        ),
        filter,
    );
    let sql = format!(
        "SELECT strftime('%Y-%m-%d', d.first_at, 'localtime'),
                COALESCE(SUM(d.total_tokens), 0)
         FROM ({}) d
         GROUP BY 1
         ORDER BY 1",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut days = Vec::new();
    for row in rows {
        let (date, tokens) = row.map_err(|e| e.to_string())?;
        let Some(date) = date else {
            continue;
        };
        days.push((date, tokens));
    }
    Ok(days)
}

fn breakdown_name_expr(dimension: &str) -> Result<&'static str, String> {
    match dimension {
        "application" | "source" => Ok("d.source"),
        "model" => Ok("d.model"),
        "provider" => Ok("d.provider"),
        "project" => Ok("d.project"),
        _ => Err(format!("不支持的统计维度：{dimension}")),
    }
}

fn display_name(raw: &str, dimension: &str) -> String {
    if dimension == "application" {
        Source::parse(raw)
            .map(|s| s.application_name().to_string())
            .unwrap_or_else(|| raw.to_string())
    } else if raw.is_empty() {
        "（未标注）".to_string()
    } else {
        raw.to_string()
    }
}

pub fn breakdown(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    dimension: &str,
) -> Result<Vec<NamedAmount>, String> {
    breakdown_for_basis(
        conn,
        filter,
        prices,
        dimension,
        TokenDisplayBasis::WithCache,
    )
}

pub fn breakdown_for_basis(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    dimension: &str,
    basis: TokenDisplayBasis,
) -> Result<Vec<NamedAmount>, String> {
    install_prices(conn, prices)?;
    let cursor_events = if dimension == "project" {
        Some(cursor_account::events_for_application_analytics(
            conn, filter,
        )?)
    } else {
        None
    };
    breakdown_installed_with_cursor(
        conn,
        filter,
        prices,
        dimension,
        cursor_events.as_deref(),
        basis,
    )
}

pub(crate) fn breakdown_installed_with_cursor(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    dimension: &str,
    cursor_events: Option<&[CursorUsageEvent]>,
    basis: TokenDisplayBasis,
) -> Result<Vec<NamedAmount>, String> {
    let name_expr = breakdown_name_expr(dimension)?;
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    let sql = format!(
        "SELECT {name_expr} AS name,
            SUM(d.total_tokens),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR}),
            COALESCE(SUM({ROLLUP_UNPRICED_EXPR}), 0),
            COALESCE(SUM({ROLLUP_PRICED_TOKENS_EXPR}), 0),
            COALESCE(SUM(d.cache_read_tokens), 0),
            COALESCE(SUM(d.cache_creation_tokens), 0)
        FROM ({}) d
        {ROLLUP_PRICE_JOINS}
        GROUP BY 1",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let raw = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<f64>>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, i64>(7)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let grand: i64 = raw.iter().map(|row| row.1).sum();
    let grand_non_cache: i64 = raw
        .iter()
        .map(|row| non_cache_tokens(row.1, row.6, row.7))
        .sum();
    let mut rows: Vec<NamedAmount> = raw
        .into_iter()
        .map(
            |(
                name,
                total_tokens,
                cost,
                cache_savings_usd,
                unpriced_count,
                priced_tokens,
                cache_read_tokens,
                cache_creation_tokens,
            )| {
                let non_cache =
                    non_cache_tokens(total_tokens, cache_read_tokens, cache_creation_tokens);
                NamedAmount {
                    name: display_name(&name, dimension),
                    total_tokens,
                    share: token_share(total_tokens, grand),
                    cost,
                    cache_savings_usd,
                    unpriced: unpriced_count > 0,
                    priced_tokens,
                    non_cache_tokens: non_cache,
                    non_cache_share: token_share(non_cache, grand_non_cache),
                }
            },
        )
        .collect();
    sort_named_amounts(&mut rows, basis);
    if dimension == "project" {
        if let Some(events) = cursor_events {
            return Ok(crate::cursor_overlay::attach_cursor_project_breakdown(
                rows, events, prices, basis,
            ));
        }
    }
    Ok(rows)
}

/// 按规范主仓库汇总本地消耗记录（不叠加 Cursor 账号用量）。供报告 Wrapped 项目排行使用。
pub fn project_usage_summary(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
) -> Result<Vec<ProjectUsageRow>, String> {
    install_prices(conn, prices)?;
    project_usage_summary_installed(conn, filter)
}

pub(crate) fn project_usage_summary_installed(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<ProjectUsageRow>, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    let sql = format!(
        "SELECT d.project,
            COALESCE(SUM(d.total_tokens), 0),
            COUNT(DISTINCT d.source || char(31) || d.session_id),
            SUM({ROLLUP_COST_EXPR})
         FROM ({}) d
         {ROLLUP_PRICE_JOINS}
         GROUP BY d.project",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows: Vec<ProjectUsageRow> = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok(ProjectUsageRow {
                project: row.get(0)?,
                total_tokens: row.get(1)?,
                session_count: row.get(2)?,
                cost: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    rows.sort_by(|a, b| {
        b.total_tokens
            .cmp(&a.total_tokens)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.project.cmp(&b.project))
    });
    Ok(rows)
}

fn sort_named_amounts(rows: &mut [NamedAmount], basis: TokenDisplayBasis) {
    rows.sort_by(|a, b| {
        crate::domain::cmp_token_rank_desc(
            basis,
            a.total_tokens,
            a.non_cache_tokens,
            b.total_tokens,
            b.non_cache_tokens,
        )
        .then_with(|| a.name.cmp(&b.name))
    });
}

/// 按模型聚合响应耗时（首字 TTFT 与输出速度 tok/s）的中位数、P95、均值与有效样本数。
///
/// 无有效耗时样本的模型仍保留行，样本数为 0、分位数与均值为 `None`，绝不把缺失值当 0 计入。
/// 单趟流式扫描 `usage_records` 同时累计 token 与耗时，省去 `usage_rollup` 的二次扫描与 SQLite 临时排序。
pub fn model_latency_benchmarks(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<ModelLatencyBenchmark>, String> {
    let (clauses, params) = filter_clauses(filter);
    let sql = format!(
        "SELECT r.source, r.model, r.ttft_ms, r.decode_ms, r.output_tokens, r.reasoning_tokens, r.total_tokens
         FROM usage_records r {}",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    let mut index: HashMap<String, usize> = HashMap::with_capacity(32);
    let mut ranked: Vec<(String, i64, ModelLatencyAccumulator)> = Vec::with_capacity(32);
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let source = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let raw_model = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let ttft_ms: Option<i64> = row.get(2).map_err(|e| e.to_string())?;
        let decode_ms: Option<i64> = row.get(3).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(4).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(5).map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(6).map_err(|e| e.to_string())?;
        let metrics = crate::domain::call_latency_metrics(
            Source::parse(source),
            ttft_ms,
            decode_ms,
            output_tokens,
            reasoning_tokens,
        );
        let key = if raw_model.is_empty() {
            "（未标注）"
        } else {
            raw_model
        };
        let slot = if let Some(&slot) = index.get(key) {
            slot
        } else {
            let slot = ranked.len();
            let owned = key.to_owned();
            index.insert(owned.clone(), slot);
            ranked.push((owned, 0, ModelLatencyAccumulator::default()));
            slot
        };
        ranked[slot].1 += total_tokens;
        ranked[slot].2.add(metrics);
    }
    if ranked.is_empty() {
        return Ok(Vec::new());
    }

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ranked
        .into_iter()
        .map(|(model, _, acc)| {
            let finished = acc.finish();
            ModelLatencyBenchmark {
                model,
                ttft_ms: finished.ttft_ms,
                tokens_per_second: finished.tokens_per_second,
                speed_hist: finished.speed_hist,
                speed_absent_reason: finished.speed_absent_reason,
            }
        })
        .collect())
}
