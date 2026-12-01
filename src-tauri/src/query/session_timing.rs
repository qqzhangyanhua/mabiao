use rusqlite::{params_from_iter, types::Value, Connection, Statement};

use crate::domain::{
    call_latency_metrics, Filter, SessionLatencyAccumulator, SessionLatencyMetrics, Source,
};

use super::sql::{filter_clauses, where_sql};

/// 只读取分页或排名选出的会话。带时间筛选时仍按会话索引定位，避免每行重复扫整个时段。
pub(crate) struct SessionTimingQuery<'conn> {
    statement: Statement<'conn>,
    params: Vec<Value>,
}

impl<'conn> SessionTimingQuery<'conn> {
    pub(crate) fn new(conn: &'conn Connection, filter: &Filter) -> Result<Self, String> {
        let (mut clauses, params) = filter_clauses(filter);
        clauses.extend([
            "r.source = ? AND r.session_id = ?".to_string(),
            "(r.ttft_ms IS NOT NULL OR r.decode_ms IS NOT NULL)".to_string(),
        ]);
        let statement = conn
            .prepare(&format!(
                "SELECT r.ttft_ms, r.decode_ms, r.output_tokens, r.reasoning_tokens
                 FROM usage_records r INDEXED BY idx_usage_session {}",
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
}
