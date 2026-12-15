use rusqlite::{params_from_iter, types::Value, Connection};
use serde::Serialize;

use crate::conversation::catalog_filter_sql;
use crate::conversation::cursor_hash_models_by_session;
use crate::domain::{ConversationQuery, Source};

use super::args;
use super::format;
use super::mcp_self::{CallerSession, ExcludedSelfReport};
use super::readonly::with_readonly;
use super::{fail, usage_error, CommandError, Env, Io};

const HELP: &str = "\
用法: mabiao search [--query <文本>] [--source <id>] [--limit <n>] [--format json|table]
  检索本机对话目录的元数据（标题、项目、模型、会话 id），不返回正文。
  --source 可重复。默认最多 20 条。
";

const DEFAULT_LIMIT: u32 = 20;
const MAX_LIMIT: u32 = 100;

#[derive(Debug, Serialize)]
struct CatalogHit {
    source: String,
    session_id: String,
    title: String,
    project: String,
    model: String,
    started_at: String,
    ended_at: String,
}

#[derive(Debug, Serialize)]
struct CatalogPage {
    rows: Vec<CatalogHit>,
    total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    excluded_self: Option<ExcludedSelfReport>,
}

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    args::reject_unknown(&args, &["help", "query", "source", "limit", "format"])
        .map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    let table_format = match args::one(&args, "format").map_err(usage_error)? {
        None | Some("json") => false,
        Some("table") => true,
        Some(other) => {
            return Err(usage_error(format!(
                "未知格式：{other}（可用：json、table）"
            )));
        }
    };
    let query = args::one(&args, "query")
        .map_err(usage_error)?
        .unwrap_or("")
        .trim();
    let sources = args::many(&args, "source");
    let limit = args::limit(&args, DEFAULT_LIMIT, MAX_LIMIT).map_err(usage_error)?;
    let page = page(env, query, sources, limit, &[]).map_err(fail)?;
    if table_format {
        io.write_stdout_text(&table(&page));
        return Ok(());
    }
    format::write_pretty(io, &page).map_err(fail)
}

pub(crate) fn page_json_excluding(
    env: &Env,
    query: Option<&str>,
    limit: u32,
    excluded: &[CallerSession],
) -> Result<String, String> {
    format::write_compact(&page(
        env,
        query.unwrap_or("").trim(),
        &[],
        limit,
        excluded,
    )?)
}

fn page(
    env: &Env,
    query: &str,
    sources: &[String],
    limit: u32,
    excluded: &[CallerSession],
) -> Result<CatalogPage, String> {
    with_readonly(
        env,
        || CatalogPage {
            rows: Vec::new(),
            total: 0,
            excluded_self: ExcludedSelfReport::from_sessions(excluded, 0),
        },
        |conn| query_catalog(conn, query, sources, limit, excluded),
    )
}

fn query_catalog(
    conn: &Connection,
    query: &str,
    sources: &[String],
    limit: u32,
    excluded: &[CallerSession],
) -> Result<CatalogPage, String> {
    let (base_filter, base_params) = predicate(query, sources);
    let (filter, params, excluded_self) = if excluded.is_empty() {
        (base_filter, base_params, None)
    } else {
        let (self_clause, self_params) = self_match_predicate(excluded);
        let mut count_params = base_params.clone();
        count_params.extend(self_params.iter().cloned());
        let excluded_count: i64 = conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM conversation_sessions AS sessions WHERE ({base_filter}) AND ({self_clause})"
                ),
                params_from_iter(count_params.iter()),
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        let mut filtered_params = base_params;
        filtered_params.extend(self_params);
        (
            format!("({base_filter}) AND NOT ({self_clause})"),
            filtered_params,
            ExcludedSelfReport::from_sessions(
                excluded,
                u32::try_from(excluded_count.max(0)).unwrap_or(u32::MAX),
            ),
        )
    };
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM conversation_sessions AS sessions WHERE {filter}"),
            params_from_iter(params.iter()),
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let mut params = params;
    params.push(Value::from(i64::from(limit)));
    let sql = format!(
        "SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
                COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
                COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at
         FROM conversation_sessions AS sessions
         LEFT JOIN cursor_sessions AS cursor_times
           ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
         WHERE {filter}
         ORDER BY COALESCE(
             NULLIF(sessions.ended_at, ''),
             NULLIF(sessions.started_at, ''),
             cursor_times.last_seen_at,
             cursor_times.first_seen_at,
             ''
         ) DESC, sessions.source ASC, sessions.session_id ASC
         LIMIT ?"
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(CatalogHit {
                source: row.get(0)?,
                session_id: row.get(1)?,
                title: row.get(2)?,
                project: row.get(3)?,
                model: row.get(4)?,
                started_at: row.get(5)?,
                ended_at: row.get(6)?,
            })
        })
        .map_err(|error| error.to_string())?;
    let mut hits = Vec::new();
    for row in rows {
        hits.push(row.map_err(|error| error.to_string())?);
    }
    fill_cursor_models(conn, &mut hits)?;
    Ok(CatalogPage {
        rows: hits,
        total: u32::try_from(total).unwrap_or(u32::MAX),
        excluded_self,
    })
}

fn self_match_predicate(excluded: &[CallerSession]) -> (String, Vec<Value>) {
    let mut clauses = Vec::with_capacity(excluded.len());
    let mut params = Vec::with_capacity(excluded.len() * 2);
    for item in excluded {
        clauses.push("(sessions.source = ? AND sessions.session_id = ?)");
        params.push(Value::from(item.source.as_str().to_string()));
        params.push(Value::from(item.session_id.clone()));
    }
    (clauses.join(" OR "), params)
}

fn fill_cursor_models(conn: &Connection, hits: &mut [CatalogHit]) -> Result<(), String> {
    let cursor = Source::CursorAgent.as_str();
    let ids = hits
        .iter()
        .filter(|hit| hit.source == cursor && hit.model.is_empty())
        .map(|hit| hit.session_id.as_str())
        .collect::<Vec<_>>();
    let models = cursor_hash_models_by_session(conn, &ids)?;
    for hit in hits.iter_mut() {
        if hit.source == cursor && hit.model.is_empty() {
            if let Some(model) = models.get(&hit.session_id) {
                hit.model.clone_from(model);
            }
        }
    }
    Ok(())
}

fn predicate(query: &str, sources: &[String]) -> (String, Vec<Value>) {
    let catalog = ConversationQuery {
        sources: sources.to_vec(),
        ..ConversationQuery::default()
    };
    let (filter, mut params) = catalog_filter_sql(&catalog);
    if query.is_empty() {
        return (filter, params);
    }
    let pattern = like_pattern(query);
    params.extend([
        Value::from(pattern.clone()),
        Value::from(pattern.clone()),
        Value::from(pattern.clone()),
        Value::from(pattern),
    ]);
    (
        format!(
            "{filter} AND (sessions.title LIKE ? ESCAPE '\\' OR sessions.project LIKE ? ESCAPE '\\' OR sessions.session_id LIKE ? ESCAPE '\\' OR sessions.model LIKE ? ESCAPE '\\')"
        ),
        params,
    )
}

fn like_pattern(query: &str) -> String {
    let mut escaped = String::new();
    for ch in query.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    format!("%{escaped}%")
}

fn table(page: &CatalogPage) -> String {
    let mut lines = vec![
        format!("total: {}", page.total),
        "source\tsession_id\ttitle\tproject\tmodel\tstarted_at\tended_at".to_string(),
    ];
    for row in &page.rows {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.source,
            row.session_id,
            row.title,
            row.project,
            row.model,
            row.started_at,
            row.ended_at
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}
