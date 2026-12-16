use std::collections::HashMap;

use rusqlite::{params_from_iter, types::Value, Connection, Statement};

use crate::domain::{
    call_latency_metrics, Filter, SessionLatencyAccumulator, SessionLatencyMetrics, Source,
};

use super::sql::{filter_clauses, where_sql};

/// 只读取分页或排名选出的会话。带时间筛选时仍按 `(source, session_id)` 复合索引定位，
/// 避免每行重复扫整个时段。
pub(crate) struct SessionTimingQuery<'conn> {
    statement: Statement<'conn>,
    params: Vec<Value>,
}

impl<'conn> SessionTimingQuery<'conn> {
    pub(crate) fn new(conn: &'conn Connection, filter: &Filter) -> Result<Self, String> {
        let (mut clauses, params) = filter_clauses(filter);
        clauses.push("r.source = ? AND r.session_id = ?".to_string());
        let statement = conn
            .prepare(&format!(
                "SELECT r.ttft_ms, r.decode_ms, r.output_tokens, r.reasoning_tokens
                 FROM usage_records r INDEXED BY idx_usage_source_session {}",
                where_sql(&clauses),
            ))
            .map_err(|error| error.to_string())?;
        Ok(Self { statement, params })
    }

    pub(crate) fn get(
        &mut self,
        source: &str,
        session_id: &str,
    ) -> Result<SessionLatencyMetrics, String> {
        let key = [
            Value::from(source.to_owned()),
            Value::from(session_id.to_owned()),
        ];
        let source = Source::parse(source);
        let samples = self
            .statement
            .query_map(params_from_iter(self.params.iter().chain(&key)), |row| {
                Ok(call_latency_metrics(
                    source,
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                ))
            })
            .map_err(|error| error.to_string())?;
        let mut timing = SessionLatencyAccumulator::default();
        for sample in samples {
            timing.add(sample.map_err(|error| error.to_string())?);
        }
        Ok(timing.finish())
    }

    /// 批量拉取一整页会话的耗时指标，把 N 次往返收束为按块查询。
    pub(crate) fn load_batch(
        conn: &Connection,
        filter: &Filter,
        keys: &[(String, String)],
    ) -> Result<HashMap<(String, String), SessionLatencyMetrics>, String> {
        let mut out = HashMap::with_capacity(keys.len());
        if keys.is_empty() {
            return Ok(out);
        }
        let (base_clauses, base_params) = filter_clauses(filter);
        let mut accs: HashMap<(String, String), SessionLatencyAccumulator> =
            HashMap::with_capacity(keys.len());
        for chunk in keys.chunks(200) {
            let mut clauses = base_clauses.clone();
            let placeholders = chunk
                .iter()
                .map(|_| "(r.source = ? AND r.session_id = ?)")
                .collect::<Vec<_>>()
                .join(" OR ");
            clauses.push(format!("({placeholders})"));
            let mut params = Vec::with_capacity(base_params.len() + chunk.len() * 2);
            params.extend(base_params.iter().cloned());
            for (source, session_id) in chunk {
                params.push(Value::Text(source.clone()));
                params.push(Value::Text(session_id.clone()));
            }
            let sql = format!(
                "SELECT r.source, r.session_id, r.ttft_ms, r.decode_ms, r.output_tokens, r.reasoning_tokens
                 FROM usage_records r {}",
                where_sql(&clauses),
            );
            let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
            let mut rows = stmt
                .query(params_from_iter(params.iter()))
                .map_err(|error| error.to_string())?;
            while let Some(row) = rows.next().map_err(|error| error.to_string())? {
                let source = row
                    .get_ref(0)
                    .and_then(|v| Ok(v.as_str()?))
                    .map_err(|e| e.to_string())?;
                let session_id = row
                    .get_ref(1)
                    .and_then(|v| Ok(v.as_str()?))
                    .map_err(|e| e.to_string())?;
                let sample = call_latency_metrics(
                    Source::parse(source),
                    row.get(2).map_err(|e| e.to_string())?,
                    row.get(3).map_err(|e| e.to_string())?,
                    row.get(4).map_err(|e| e.to_string())?,
                    row.get(5).map_err(|e| e.to_string())?,
                );
                if let Some(acc) = accs.get_mut(&(source.to_owned(), session_id.to_owned())) {
                    acc.add(sample);
                } else {
                    let mut acc = SessionLatencyAccumulator::default();
                    acc.add(sample);
                    accs.insert((source.to_owned(), session_id.to_owned()), acc);
                }
            }
        }
        for (key, acc) in accs {
            out.insert(key, acc.finish());
        }
        Ok(out)
    }
}
