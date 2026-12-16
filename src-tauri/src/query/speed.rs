//! 出字速度样本只从明细读取。不按「有没有耗时」过滤，这样缺值原因也能归到每一行。

use std::collections::BTreeMap;

use rusqlite::{params_from_iter, Connection};

use crate::domain::{call_latency_metrics, CallLatencyMetrics, Filter, Source, SpeedGroup};

use super::sql::{filter_clauses, where_sql};

pub(crate) struct LatencySample {
    pub source: String,
    pub model: String,
    pub provider: String,
    pub metrics: CallLatencyMetrics,
}

pub(crate) fn load_latency_samples(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<LatencySample>, String> {
    read_latency_samples(conn, filter, false)
}

pub(crate) fn load_timed_latency_samples(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<LatencySample>, String> {
    read_latency_samples(conn, filter, true)
}

fn read_latency_samples(
    conn: &Connection,
    filter: &Filter,
    timed_only: bool,
) -> Result<Vec<LatencySample>, String> {
    let (mut clauses, params) = filter_clauses(filter);
    if timed_only {
        clauses.push("(r.ttft_ms IS NOT NULL OR r.decode_ms IS NOT NULL)".to_string());
    }
    let sql = format!(
        "SELECT r.source, r.model, r.provider, r.ttft_ms, r.decode_ms, r.output_tokens, r.reasoning_tokens
         FROM usage_records r {}",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            let source: String = row.get(0)?;
            let metrics = call_latency_metrics(
                Source::parse(&source),
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            );
            Ok(LatencySample {
                source,
                model: row.get(1)?,
                provider: row.get(2)?,
                metrics,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub(crate) struct SourceSpeedGroups {
    pub by_source: BTreeMap<String, SpeedGroup>,
    pub summary: SpeedGroup,
}

/// 按来源分桶，汇总是各来源直方图的合并，不是另一套均值。
pub(crate) fn source_speed_groups(
    conn: &Connection,
    filter: &Filter,
) -> Result<SourceSpeedGroups, String> {
    let mut by_source: BTreeMap<String, SpeedGroup> = BTreeMap::new();
    for sample in load_latency_samples(conn, filter)? {
        by_source.entry(sample.source).or_default().observe_speed(
            sample.metrics.tokens_per_second,
            sample.metrics.speed_absent_reason,
        );
    }
    let summary = SpeedGroup::merged(by_source.values());
    Ok(SourceSpeedGroups { by_source, summary })
}
