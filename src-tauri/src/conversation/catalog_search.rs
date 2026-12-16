use std::path::Path;

use rusqlite::{params_from_iter, Connection};

use crate::domain::{
    ConversationMatchField, ConversationPage, ConversationQuery, ConversationSessionRow,
    PriceTable, Source,
};
use crate::store::{
    build_trigram_match_query, build_unicode61_match_query, conversation_fts_tokenizer,
    decode_percent_text, encode_non_ascii_and_spaces, ConversationFtsTokenizer,
};

use super::catalog_sort;
use super::event_store::{
    event_index_ready_sql, excerpt_span, referenced_text, restore_event_id, CompiledSearchNeedle,
    ReferencedLine, TextRef,
};
use super::hydrate;
use super::session_store::row_from_sql;
use super::DEFAULT_PAGE_SIZE;
use crate::query::sql::install_prices;

const TITLE_LIKE_FIELDS: usize = 8;
const SNIPPET_RADIUS: usize = 48;
/// 每个会话最多回源文件复核这么多条倒排候选；再往后仍找不到真命中就不给片段。
const MAX_REFERENCED_CANDIDATES: usize = 32;

struct BodySearchPlan {
    match_query: String,
    like_patterns: Vec<String>,
}

fn plan_body_search(conn: &Connection, search: &str) -> Result<Option<BodySearchPlan>, String> {
    let Some(tokenizer) = conversation_fts_tokenizer(conn)? else {
        return Ok(None);
    };
    let (match_query, like_patterns) = match tokenizer {
        ConversationFtsTokenizer::Unicode61 => {
            let Some(query) = build_unicode61_match_query(search) else {
                return Ok(None);
            };
            (query, body_like_patterns(search))
        }
        ConversationFtsTokenizer::Trigram => {
            let Some(query) = build_trigram_match_query(search) else {
                return Ok(None);
            };
            (query, vec![like_pattern(search)])
        }
    };
    Ok(Some(BodySearchPlan {
        match_query,
        like_patterns,
    }))
}

fn body_like_patterns(search: &str) -> Vec<String> {
    let mut patterns = vec![like_pattern(search)];
    let mut push_candidate = |candidate: &str| {
        if !candidate.is_empty() {
            let pattern = like_pattern(candidate);
            if !patterns.contains(&pattern) {
                patterns.push(pattern);
            }
        }
    };
    let canonical = decode_percent_text(search).filter(|s| !s.contains('\u{FFFD}'));
    if let Some(decoded) = canonical.as_deref() {
        push_candidate(decoded);
    }
    let encode_source = canonical.as_deref().unwrap_or(search);
    let encoded = urlencoding::encode(encode_source);
    push_candidate(&encoded);
    let path_encoded = encode_non_ascii_and_spaces(encode_source);
    push_candidate(&path_encoded);
    patterns
}

fn inline_like_predicate(pattern_count: usize) -> String {
    (0..pattern_count)
        .map(|_| "(e.text LIKE ? ESCAPE '\\' OR e.name LIKE ? ESCAPE '\\')")
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn push_inline_like_params(params: &mut Vec<rusqlite::types::Value>, patterns: &[String]) {
    for pattern in patterns {
        params.push(rusqlite::types::Value::Text(pattern.clone()));
        params.push(rusqlite::types::Value::Text(pattern.clone()));
    }
}

pub(super) fn sessions_page_with_search(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    predicate: &str,
    filter_params: Vec<rusqlite::types::Value>,
    cap: u32,
) -> Result<ConversationPage, String> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, cap);
    let offset = i64::from((page - 1) * page_size);
    let search = query.search.as_deref().unwrap_or("").trim();
    let body_plan = plan_body_search(conn, search)?;
    let with_sql = ranked_with_sql(predicate, body_plan.as_ref());
    let mut params = filter_params;
    push_search_params(&mut params, search, body_plan.as_ref());

    if catalog_sort::needs_metric_sort(query) {
        return metric_search_page(
            conn,
            query,
            prices,
            MetricSearch {
                with_sql: &with_sql,
                params,
                search,
                body_plan: body_plan.as_ref(),
                cap,
            },
        );
    }

    let total = conn
        .query_row(
            &format!("{with_sql} SELECT COUNT(*) FROM ranked"),
            params_from_iter(params.iter()),
            |row| row.get::<_, i64>(0),
        )
        .map_err(|error| error.to_string())? as u32;

    params.push(rusqlite::types::Value::Integer(i64::from(page_size)));
    params.push(rusqlite::types::Value::Integer(offset));
    let order_by = if catalog_sort::is_default_catalog_order(query) {
        "ranked.match_rank ASC, filtered.ended_at DESC, filtered.source ASC, filtered.session_id ASC"
            .to_string()
    } else {
        catalog_sort::ended_order_sql(
            "filtered.ended_at",
            "filtered.source",
            "filtered.session_id",
            catalog_sort::catalog_order(query).dir,
        )
    };
    let sql = format!(
        r#"
        {with_sql}
        SELECT filtered.source, filtered.session_id, filtered.title, filtered.project, filtered.model,
               filtered.started_at, filtered.ended_at, filtered.source_file, filtered.capabilities_json,
               filtered.support_status, filtered.file_available, filtered.event_index_ready,
               ranked.match_rank, filtered.canonical_project
        FROM ranked
        JOIN filtered
          ON filtered.source = ranked.source AND filtered.session_id = ranked.session_id
        ORDER BY {order_by}
        LIMIT ? OFFSET ?
        "#
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let mut rows = statement
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    hydrate_body_matches(conn, search, body_plan.as_ref(), &mut rows)?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;
    Ok(ConversationPage { rows, total })
}

struct MetricSearch<'a> {
    with_sql: &'a str,
    params: Vec<rusqlite::types::Value>,
    search: &'a str,
    body_plan: Option<&'a BodySearchPlan>,
    cap: u32,
}

fn metric_search_page(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    ranked: MetricSearch<'_>,
) -> Result<ConversationPage, String> {
    let order = catalog_sort::catalog_order(query);
    if order.key == catalog_sort::CatalogSortKey::Cost {
        install_prices(conn, prices)?;
    }
    let rollup_ready = crate::store::rollup_is_ready(conn);
    let (metric_cols, joins) =
        catalog_sort::metric_select_and_joins("ranked", order.key, rollup_ready);
    let sql = format!(
        r#"
        {with_sql}
        SELECT ranked.source, ranked.session_id, ranked.match_rank, filtered.ended_at,
               {metric_cols}
        FROM ranked
        JOIN filtered
          ON filtered.source = ranked.source AND filtered.session_id = ranked.session_id
        {joins}
        "#,
        with_sql = ranked.with_sql,
    );
    let mut keys = catalog_sort::query_sort_rows(conn, &sql, &ranked.params)?;
    let basis = crate::domain::TokenDisplayBasis::parse(query.token_basis.as_deref());
    keys.sort_by(|left, right| catalog_sort::cmp_catalog_rows(left, right, order, basis));
    let (mut rows, total) = catalog_sort::rows_for_sorted_keys(conn, keys, query, ranked.cap)?;
    hydrate_body_matches(conn, ranked.search, ranked.body_plan, &mut rows)?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;
    Ok(ConversationPage { rows, total })
}

fn ranked_with_sql(predicate: &str, body_plan: Option<&BodySearchPlan>) -> String {
    let ready_sql = event_index_ready_sql("sessions");
    let body_hits = if let Some(plan) = body_plan {
        let inline_like = inline_like_predicate(plan.like_patterns.len());
        format!(
            r#"
        body_hits AS (
            SELECT e.source, e.session_id, 1 AS match_rank
            FROM conversation_events_fts
            JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid
            JOIN filtered AS s
              ON s.source = e.source
             AND s.session_id = e.session_id
             AND e.index_generation = s.event_index_generation
            WHERE conversation_events_fts MATCH ?
              AND (e.text_hash IS NOT NULL OR {inline_like})
            GROUP BY e.source, e.session_id
        )
        "#
        )
    } else {
        "body_hits AS (SELECT NULL AS source, NULL AS session_id, 1 AS match_rank WHERE 0)"
            .to_string()
    };
    format!(
        r#"
        WITH filtered AS (
            SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
                   COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
                   COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
                   sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
                   sessions.event_index_generation,
                   {ready_sql} AS event_index_ready,
                   sessions.canonical_project
            FROM conversation_sessions AS sessions
            LEFT JOIN cursor_sessions AS cursor_times
              ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
            WHERE {predicate}
        ),
        title_hits AS (
            SELECT source, session_id, 0 AS match_rank
            FROM filtered
            WHERE title LIKE ? ESCAPE '\' OR source LIKE ? ESCAPE '\'
               OR project LIKE ? ESCAPE '\' OR canonical_project LIKE ? ESCAPE '\'
               OR model LIKE ? ESCAPE '\'
               OR session_id LIKE ? ESCAPE '\' OR started_at LIKE ? ESCAPE '\'
               OR ended_at LIKE ? ESCAPE '\'
        ),
        {body_hits},
        ranked AS (
            SELECT source, session_id, MIN(match_rank) AS match_rank
            FROM (
                SELECT source, session_id, match_rank FROM title_hits
                UNION ALL
                SELECT source, session_id, match_rank FROM body_hits
            )
            GROUP BY source, session_id
        )
        "#
    )
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn push_search_params(
    params: &mut Vec<rusqlite::types::Value>,
    search: &str,
    body_plan: Option<&BodySearchPlan>,
) {
    let pattern = like_pattern(search);
    for _ in 0..TITLE_LIKE_FIELDS {
        params.push(rusqlite::types::Value::Text(pattern.clone()));
    }
    if let Some(plan) = body_plan {
        params.push(rusqlite::types::Value::Text(plan.match_query.clone()));
        push_inline_like_params(params, &plan.like_patterns);
    }
}

fn like_pattern(search: &str) -> String {
    format!("%{}%", escape_like(search))
}

/// 目录搜索命中的会话。时间列用和目录相同的 Cursor 回退，正文走同一套 FTS 加回表复核。
pub(super) fn session_search_clause(
    conn: &Connection,
    search: Option<&str>,
) -> Result<Option<(String, Vec<rusqlite::types::Value>)>, String> {
    let search = search.unwrap_or("").trim();
    if search.is_empty() {
        return Ok(None);
    }
    let body_plan = plan_body_search(conn, search)?;
    let pattern = like_pattern(search);
    let started = super::catalog::catalog_session_start_sql();
    let ended = super::catalog::catalog_session_end_sql();
    let mut sql = format!(
        "(sessions.title LIKE ? ESCAPE '\\' OR sessions.source LIKE ? ESCAPE '\\' \
         OR sessions.project LIKE ? ESCAPE '\\' OR sessions.canonical_project LIKE ? ESCAPE '\\' \
         OR sessions.model LIKE ? ESCAPE '\\' \
         OR sessions.session_id LIKE ? ESCAPE '\\' OR {started} LIKE ? ESCAPE '\\' \
         OR {ended} LIKE ? ESCAPE '\\'"
    );
    let mut params = vec![rusqlite::types::Value::Text(pattern); TITLE_LIKE_FIELDS];
    if let Some(plan) = body_plan {
        let inline_like = inline_like_predicate(plan.like_patterns.len());
        sql.push_str(&format!(
            " OR EXISTS (\
                SELECT 1 FROM conversation_events_fts \
                JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid \
                WHERE e.source = sessions.source AND e.session_id = sessions.session_id \
                  AND e.index_generation = sessions.event_index_generation \
                  AND conversation_events_fts MATCH ? \
                  AND (e.text_hash IS NOT NULL OR {inline_like})\
            )"
        ));
        params.push(rusqlite::types::Value::Text(plan.match_query));
        push_inline_like_params(&mut params, &plan.like_patterns);
    }
    sql.push(')');
    Ok(Some((sql, params)))
}

fn hydrate_body_matches(
    conn: &Connection,
    search: &str,
    body_plan: Option<&BodySearchPlan>,
    rows: &mut [ConversationSessionRow],
) -> Result<(), String> {
    let Some(plan) = body_plan else {
        return Ok(());
    };
    let Some(needle) = CompiledSearchNeedle::new(search) else {
        return Ok(());
    };
    for row in rows.iter_mut() {
        if row.match_field != Some(ConversationMatchField::Body) {
            continue;
        }
        let Some((event_id, sequence, snippet)) =
            first_body_hit(conn, &row.source, &row.session_id, plan, &needle)?
        else {
            continue;
        };
        row.match_event_id = Some(event_id);
        row.match_sequence = Some(sequence);
        row.match_snippet = Some(snippet);
    }
    Ok(())
}

/// 倒排召回候选按序号顺次复核：外置正文回源文件读出原文，再与内联正文一起按精确子串
/// （含 URL 编码片段互匹配）复核并切出居中片段，找到第一条真命中为止。
fn first_body_hit(
    conn: &Connection,
    source: &str,
    session_id: &str,
    plan: &BodySearchPlan,
    needle: &CompiledSearchNeedle,
) -> Result<Option<(String, u32, String)>, String> {
    let inline_like = inline_like_predicate(plan.like_patterns.len());
    let mut statement = conn
        .prepare(&format!(
            r#"
            SELECT e.event_id, f.path, e.source_sequence, e.sequence, e.text, e.name,
                   e.line_offset, e.text_hash
            FROM conversation_events_fts
            JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid
            JOIN conversation_files AS f ON f.file_id = e.file_id
            JOIN conversation_sessions AS s
              ON s.source = e.source
             AND s.session_id = e.session_id
             AND e.index_generation = s.event_index_generation
            WHERE e.source = ? AND e.session_id = ?
              AND conversation_events_fts MATCH ?
              AND (e.text_hash IS NOT NULL OR {inline_like})
            ORDER BY e.sequence ASC
            LIMIT {MAX_REFERENCED_CANDIDATES}
            "#
        ))
        .map_err(|error| error.to_string())?;
    let mut params = vec![
        rusqlite::types::Value::Text(source.to_string()),
        rusqlite::types::Value::Text(session_id.to_string()),
        rusqlite::types::Value::Text(plan.match_query.clone()),
    ];
    push_inline_like_params(&mut params, &plan.like_patterns);
    let candidates = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(BodyCandidate {
                stored_event_id: row.get(0)?,
                source_file: row.get(1)?,
                source_sequence: row.get(2)?,
                sequence: row.get(3)?,
                text: row.get(4)?,
                name: row.get(5)?,
                text_ref: match (row.get(6)?, row.get(7)?) {
                    (Some(line_offset), Some(text_hash)) => Some(TextRef {
                        line_offset,
                        text_hash,
                    }),
                    _ => None,
                },
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let parsed_source = Source::parse(source);
    for candidate in candidates {
        let event_id = restore_event_id(
            candidate.stored_event_id,
            &candidate.source_file,
            candidate.source_sequence,
        );
        let text = match (candidate.text_ref, parsed_source) {
            (None, _) => candidate.text,
            (Some(text_ref), Some(parsed_source)) => referenced_text(
                &ReferencedLine {
                    source: parsed_source,
                    session_id,
                    path: Path::new(&candidate.source_file),
                    event_id: &event_id,
                    source_sequence: candidate.source_sequence,
                },
                text_ref,
            ),
            (Some(_), None) => None,
        };
        if let Some(snippet) = snippet_for(needle, text.as_deref(), candidate.name.as_deref()) {
            return Ok(Some((event_id, candidate.sequence, snippet)));
        }
    }
    Ok(None)
}

struct BodyCandidate {
    stored_event_id: String,
    source_file: String,
    source_sequence: u32,
    sequence: u32,
    text: Option<String>,
    name: Option<String>,
    text_ref: Option<TextRef>,
}

fn snippet_for(
    needle: &CompiledSearchNeedle,
    text: Option<&str>,
    name: Option<&str>,
) -> Option<String> {
    if let Some(text) = text {
        if let Some((start, end)) = needle.find_span(text) {
            return Some(excerpt_span(text, start, end, SNIPPET_RADIUS));
        }
    }
    if let Some(name) = name {
        if let Some((start, end)) = needle.find_span(name) {
            return Some(excerpt_span(name, start, end, SNIPPET_RADIUS));
        }
    }
    None
}
