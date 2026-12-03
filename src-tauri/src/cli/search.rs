use rusqlite::{params_from_iter, types::Value, Connection};
use serde::Serialize;

use super::args::{self, Args};
use super::format;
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
    args::limit(&args, DEFAULT_LIMIT, MAX_LIMIT).map_err(usage_error)?;
    let page = page(env, &args).map_err(fail)?;
    match args::one(&args, "format").map_err(usage_error)? {
        None | Some("json") => format::write_pretty(io, &page).map_err(fail),
        Some("table") => {
            io.write_stdout_text(&table(&page));
            Ok(())
        }
        Some(other) => Err(usage_error(format!(
            "未知格式：{other}（可用：json、table）"
        ))),
    }
}

pub(crate) fn page_json(env: &Env, query: Option<&str>, limit: u32) -> Result<String, String> {
    let mut opts = Args {
        rest: Vec::new(),
        opts: Default::default(),
    };
    if let Some(query) = query {
        opts.opts
            .insert("query".to_string(), vec![query.to_string()]);
    }
    opts.opts
        .insert("limit".to_string(), vec![limit.to_string()]);
    format::write_compact(&page(env, &opts)?)
}

fn page(env: &Env, args: &Args) -> Result<CatalogPage, String> {
    let query = args::one(args, "query")?.unwrap_or("").trim().to_string();
    let sources = args::many(args, "source").to_vec();
    let limit = args::limit(args, DEFAULT_LIMIT, MAX_LIMIT)?;
    with_readonly(
        env,
        || CatalogPage {
            rows: Vec::new(),
            total: 0,
        },
        |conn| query_catalog(conn, &query, &sources, limit),
    )
}

fn query_catalog(
    conn: &Connection,
    query: &str,
    sources: &[String],
    limit: u32,
) -> Result<CatalogPage, String> {
    let (filter, params) = predicate(query, sources);
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM conversation_sessions WHERE {filter}"),
            params_from_iter(params.iter()),
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let mut params = params;
    params.push(Value::from(i64::from(limit)));
    let sql = format!(
        "SELECT source, session_id, title, project, model, started_at, ended_at
         FROM conversation_sessions
         WHERE {filter}
         ORDER BY ended_at DESC, source, session_id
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
    Ok(CatalogPage {
        rows: hits,
        total: u32::try_from(total).unwrap_or(u32::MAX),
    })
}

fn predicate(query: &str, sources: &[String]) -> (String, Vec<Value>) {
    let mut clauses = Vec::new();
    let mut params = Vec::new();
    if !query.is_empty() {
        let pattern = like_pattern(query);
        clauses.push(
            "(title LIKE ? ESCAPE '\\' OR project LIKE ? ESCAPE '\\' OR session_id LIKE ? ESCAPE '\\' OR model LIKE ? ESCAPE '\\')"
                .to_string(),
        );
        params.extend([
            Value::from(pattern.clone()),
            Value::from(pattern.clone()),
            Value::from(pattern.clone()),
            Value::from(pattern),
        ]);
    }
    if !sources.is_empty() {
        let marks = vec!["?"; sources.len()].join(", ");
        clauses.push(format!("source IN ({marks})"));
        params.extend(sources.iter().cloned().map(Value::from));
    }
    if clauses.is_empty() {
        ("1 = 1".to_string(), params)
    } else {
        (clauses.join(" AND "), params)
    }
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
