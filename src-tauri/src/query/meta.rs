use rusqlite::Connection;

use crate::domain::{FilterOptions, InstructionSourceUsage, InstructionUsageSummary};

use super::sql::*;

pub fn filter_options(conn: &Connection) -> Result<FilterOptions, String> {
    Ok(FilterOptions {
        // source 不过滤空串：它是枚举落库，不该有空值，真出现了也要能在筛选里看见。
        sources: distinct_values(conn, "source", false)?,
        models: distinct_values(conn, "model", true)?,
        projects: distinct_projects(conn)?,
        providers: distinct_values(conn, "provider", true)?,
    })
}

fn distinct_projects(conn: &Connection) -> Result<Vec<String>, String> {
    if crate::store::rollup_is_ready(conn) {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT canonical_project FROM usage_rollup
                 WHERE canonical_project != ''
                 ORDER BY canonical_project",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        return rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string());
    }
    // 规范项目是无索引的表达式，一次扫描去重，只排序去重后的路径。
    let project = crate::canonical_project::sql_expr("");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT project_path FROM (
                 SELECT DISTINCT {project} AS project_path FROM usage_records
                 WHERE {project} != ''
             )
             ORDER BY project_path"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub fn recent_projects(conn: &Connection) -> Result<Vec<String>, String> {
    if crate::store::rollup_is_ready(conn) {
        let mut stmt = conn
            .prepare(
                "SELECT canonical_project FROM usage_rollup
                 WHERE canonical_project != ''
                 GROUP BY canonical_project
                 ORDER BY MAX(last_at) DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        return rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string());
    }
    let project = crate::canonical_project::sql_expr("");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {project} FROM usage_records
             WHERE {project} != ''
             GROUP BY 1
             ORDER BY MAX(occurred_at) DESC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub fn source_token_totals(conn: &Connection) -> Result<InstructionUsageSummary, String> {
    let table = if crate::store::rollup_is_ready(conn) {
        "usage_rollup"
    } else {
        "usage_records"
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT source, SUM(total_tokens) FROM {table}
             GROUP BY source
             ORDER BY SUM(total_tokens) DESC, source ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(InstructionSourceUsage {
                source: row.get(0)?,
                total_tokens: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(InstructionUsageSummary {
        sources: rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
    })
}
