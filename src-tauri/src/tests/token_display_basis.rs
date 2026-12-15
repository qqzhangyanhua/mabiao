use crate::domain::{non_cache_tokens, ConversationQuery, TokenDisplayBasis};
use crate::test_support::*;

fn cached(
    source: Source,
    provider: &str,
    session_id: &str,
    total: i64,
) -> crate::domain::UsageRecord {
    let mut record = rec(
        "2026-08-05T10:00:00Z",
        source,
        "model",
        provider,
        "/proj",
        session_id,
        total,
    );
    record.input_tokens = 0;
    record.output_tokens = 0;
    record
}

fn records() -> Vec<crate::domain::UsageRecord> {
    let mut claude = cached(Source::Claude, "anthropic", "claude-session", 1000);
    claude.input_tokens = 50;
    claude.output_tokens = 50;
    claude.cache_read_tokens = 900;

    let mut agy = cached(Source::Agy, "google", "agy-session", 200);
    agy.input_tokens = 80;
    agy.output_tokens = 120;
    agy.reasoning_tokens = 80;

    let mut overflow = cached(Source::Codex, "openai", "overflow-session", 10);
    overflow.cache_read_tokens = 40;
    overflow.cache_creation_tokens = 5;
    vec![claude, agy, overflow]
}

#[test]
fn without_cache_subtracts_only_cache_and_clamps_at_zero() {
    assert_eq!(non_cache_tokens(1000, 900, 0), 100);
    assert_eq!(non_cache_tokens(200, 0, 0), 200);
    assert_eq!(non_cache_tokens(10, 40, 5), 0);
    assert_eq!(non_cache_tokens(10, -4, 0), 10);
}

#[test]
fn overview_trend_and_breakdown_share_the_same_non_cache_numbers() {
    let conn = store::open_memory().unwrap();
    let records = records();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();
    let filter = Filter::default();

    let sql = query::overview(&conn, &filter, &prices).unwrap();
    let mem = aggregate::overview(&records, &filter, &prices);
    assert_eq!(sql.total_tokens, 1210);
    // 总览按整段合计套公式：1210 - 940 - 5 = 265。单条超出总量的缓存只在该来源行上夹到 0。
    assert_eq!(sql.non_cache_tokens, 265);
    assert_eq!(mem.non_cache_tokens, 265);
    assert_eq!(sql.reasoning_tokens, 80);

    let sql_trend = query::trend(&conn, &filter, &prices, "day").unwrap();
    let mem_trend = aggregate::trend(&records, &filter, &prices, "day");
    assert_eq!(sql_trend.len(), 1);
    assert_eq!(sql_trend[0].non_cache_tokens, 265);
    assert_eq!(sql_trend, mem_trend);

    let sql_sources = query::breakdown_for_basis(
        &conn,
        &filter,
        &prices,
        "source",
        TokenDisplayBasis::WithoutCache,
    )
    .unwrap();
    let mem_sources = aggregate::by_name_for_basis(
        &records,
        &filter,
        &prices,
        TokenDisplayBasis::WithoutCache,
        |record| record.source.as_str().to_string(),
    );
    assert_eq!(
        sql_sources
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        vec!["agy", "claude", "codex"]
    );
    assert_eq!(
        sql_sources
            .iter()
            .map(|row| row.non_cache_tokens)
            .collect::<Vec<_>>(),
        vec![200, 100, 0]
    );
    assert!((sql_sources[0].non_cache_share - 200.0 / 300.0).abs() < 1e-9);
    assert!((sql_sources[1].non_cache_share - 100.0 / 300.0).abs() < 1e-9);
    assert_eq!(sql_sources[2].non_cache_share, 0.0);
    assert_eq!(sql_sources, mem_sources);

    let with_cache = query::breakdown(&conn, &filter, &prices, "source").unwrap();
    assert_eq!(
        with_cache
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        vec!["claude", "agy", "codex"]
    );
}

#[test]
fn token_sort_pages_after_the_selected_basis() {
    let conn = store::open_memory().unwrap();
    let records = records();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();
    let filter = Filter::default();

    let with_cache = query::top_sessions(&conn, &filter, &prices, 1).unwrap();
    let mem_with_cache = aggregate::top_sessions(&records, &filter, &prices, 1);
    assert_eq!(with_cache[0].session_id, "claude-session");
    assert_eq!(with_cache, mem_with_cache);

    let without_cache =
        query::top_sessions_for_basis(&conn, &filter, &prices, 1, TokenDisplayBasis::WithoutCache)
            .unwrap();
    let mem_without_cache = aggregate::top_sessions_for_basis(
        &records,
        &filter,
        &prices,
        1,
        TokenDisplayBasis::WithoutCache,
    );
    assert_eq!(without_cache[0].session_id, "agy-session");
    assert_eq!(without_cache[0].non_cache_tokens, 200);
    assert_eq!(without_cache, mem_without_cache);

    let page = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            page: Some(1),
            page_size: Some(1),
            token_basis: Some("without_cache".to_string()),
            ..SessionQuery::default()
        },
    )
    .unwrap();
    assert_eq!(page.rows[0].session_id, "agy-session");
    assert_eq!(page.non_cache_tokens, 300);
    let second = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            page: Some(2),
            page_size: Some(1),
            token_basis: Some("without_cache".to_string()),
            ..SessionQuery::default()
        },
    )
    .unwrap();
    assert_eq!(second.rows[0].session_id, "claude-session");

    let calls = query::usage_calls_page_for_basis(
        &conn,
        &filter,
        &prices,
        1,
        1,
        Some("tokens"),
        Some("desc"),
        TokenDisplayBasis::WithoutCache,
    )
    .unwrap();
    assert_eq!(calls.rows[0].session_id, "agy-session");
    assert_eq!(calls.rows[0].non_cache_tokens, 200);
    assert_eq!(calls.total, 3);
}

#[test]
fn conversation_catalog_token_sort_uses_the_basis_before_paging() {
    let conn = store::open_memory().unwrap();
    insert_catalog(&conn, "claude", "claude-session", 1000, 900, 0);
    insert_catalog(&conn, "agy", "agy-session", 200, 0, 0);
    insert_catalog(&conn, "codex", "blank-session", 0, 0, 0);
    conn.execute(
        "DELETE FROM usage_records WHERE session_id = 'blank-session'",
        [],
    )
    .unwrap();

    let without_cache = crate::conversation::sessions_page(
        &conn,
        &ConversationQuery {
            sort_by: Some("tokens".to_string()),
            page: Some(1),
            page_size: Some(1),
            token_basis: Some("without_cache".to_string()),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert_eq!(without_cache.rows[0].session_id, "agy-session");
    assert_eq!(without_cache.rows[0].non_cache_tokens, 200);
    assert_eq!(without_cache.total, 3);

    let with_cache = crate::conversation::sessions_page(
        &conn,
        &ConversationQuery {
            sort_by: Some("tokens".to_string()),
            page: Some(1),
            page_size: Some(1),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert_eq!(with_cache.rows[0].session_id, "claude-session");
    assert_eq!(with_cache.rows[0].total_tokens, 1000);
    assert_eq!(with_cache.rows[0].non_cache_tokens, 100);
}

#[test]
fn catalog_sorts_folded_usage_on_the_keeper_before_pagination() {
    let conn = store::open_memory().unwrap();
    insert_catalog(&conn, "claude", "kept", 100, 20, 0);
    insert_catalog(&conn, "claude", "copy", 300, 100, 0);
    insert_catalog(&conn, "claude", "other", 250, 0, 0);
    conn.execute(
        "UPDATE conversation_sessions SET folded_into = 'kept'
         WHERE source = 'claude' AND session_id = 'copy'",
        [],
    )
    .unwrap();

    for basis in [None, Some("without_cache".to_string())] {
        let page = crate::conversation::sessions_page(
            &conn,
            &ConversationQuery {
                sort_by: Some("tokens".to_string()),
                page_size: Some(1),
                token_basis: basis,
                ..ConversationQuery::default()
            },
        )
        .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.rows[0].session_id, "kept");
        assert_eq!(page.rows[0].total_tokens, 400);
        assert_eq!(page.rows[0].non_cache_tokens, 280);
    }
}

fn insert_catalog(
    conn: &rusqlite::Connection,
    source: &str,
    session_id: &str,
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
) {
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
        ) VALUES (?1, ?2, ?2, '/proj', 'model', '2026-08-05T10:00:00Z', '2026-08-05T10:00:00Z', ?3)",
        rusqlite::params![source, session_id, format!("{session_id}.jsonl")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO usage_records (
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens
        ) VALUES (
            '2026-08-05T10:00:00Z', ?1, 'model', '', '/proj', ?2, ?3,
            0, 0, ?4, ?5, 0, ?6
        )",
        rusqlite::params![
            source,
            session_id,
            format!("{session_id}.jsonl"),
            cache_read_tokens,
            cache_creation_tokens,
            total_tokens
        ],
    )
    .unwrap();
}
