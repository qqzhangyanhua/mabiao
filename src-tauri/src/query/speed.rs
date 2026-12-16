//! 出字速度样本只从明细读取。不按「有没有耗时」过滤，这样缺值原因也能归到每一行。

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params_from_iter, Connection};

use crate::domain::{call_latency_metrics, CallLatencyMetrics, Filter, Source, SpeedGroup};

use super::sql::{filter_clauses, where_sql};

/// 流式扫描耗时样本：直接借用 SQLite 行缓冲中的 `&str`，避免为每行分配 3 个堆 `String`。
pub(crate) fn for_each_latency_sample(
    conn: &Connection,
    filter: &Filter,
    timed_only: bool,
    mut on_sample: impl FnMut(&str, &str, &str, CallLatencyMetrics),
) -> Result<(), String> {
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
    let mut rows = stmt
        .query(params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let source = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let model = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let metrics = call_latency_metrics(
            Source::parse(source),
            row.get(3).map_err(|e| e.to_string())?,
            row.get(4).map_err(|e| e.to_string())?,
            row.get(5).map_err(|e| e.to_string())?,
            row.get(6).map_err(|e| e.to_string())?,
        );
        on_sample(source, model, provider, metrics);
    }
    Ok(())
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
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, SpeedGroup)> = Vec::new();
    for_each_latency_sample(conn, filter, false, |source, _, _, metrics| {
        let slot = if let Some(&idx) = index.get(source) {
            idx
        } else {
            let idx = groups.len();
            let owned = source.to_owned();
            index.insert(owned.clone(), idx);
            groups.push((owned, SpeedGroup::default()));
            idx
        };
        groups[slot]
            .1
            .observe_speed(metrics.tokens_per_second, metrics.speed_absent_reason);
    })?;
    let by_source: BTreeMap<String, SpeedGroup> = groups.into_iter().collect();
    let summary = SpeedGroup::merged(by_source.values());
    Ok(SourceSpeedGroups { by_source, summary })
}
