//! 跨团队上下文噪音：高频注入但零调用的 MCP / Skill，以及未注入的白装项。
//!
//! 数字来自推送事务里写下的 `session_context_items`，不读事件 JSON，也不带路径和正文。

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::AppError;
use crate::scope::{self, Scope};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct NoiseRow {
    pub class: String,
    pub kind: String,
    pub label: String,
    pub sessions: i64,
}

pub async fn report(pool: &PgPool, filter: &Scope) -> Result<Vec<NoiseRow>, AppError> {
    let sql = format!(
        "SELECT c.class, c.kind, c.label, count(*)::bigint AS sessions
         FROM session_context_items c
         JOIN sessions s ON s.id = c.session_pk
         WHERE {session_where}
         GROUP BY c.class, c.kind, c.label
         ORDER BY sessions DESC, c.label ASC
         LIMIT 50",
        session_where = scope::SESSION_WHERE,
    );
    Ok(filter.bind_query_as(&sql).fetch_all(pool).await?)
}
