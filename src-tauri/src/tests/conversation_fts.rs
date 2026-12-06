use crate::domain::{ConversationEventAnchor, ConversationMatchField, ConversationQuery};
use crate::test_support::*;

fn search(conn: &rusqlite::Connection, term: &str) -> crate::domain::ConversationPage {
    crate::conversation::sessions_page(
        conn,
        &ConversationQuery {
            search: Some(term.to_string()),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap()
}

fn write_codex_session(
    home: &std::path::Path,
    file_name: &str,
    session_id: &str,
    title: &str,
    body: &str,
) {
    let records = [
        serde_json::json!({
            "type": "session_meta",
            "timestamp": "2026-08-20T00:00:00Z",
            "payload": {"id": session_id, "cwd": "/workspace/example-project", "model_provider": "openai"}
        }),
        serde_json::json!({
            "type": "turn_context",
            "timestamp": "2026-08-20T00:00:02Z",
            "payload": {"cwd": "/workspace/example-project", "model": "gpt-5.6-sol"}
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": "2026-08-20T00:00:03Z",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{"type": "input_text", "text": title}]
            }
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": "2026-08-20T00:00:10Z",
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": body}]
            }
        }),
    ];
    let path = home.join(".codex/sessions/2026/08").join(file_name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = records
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(path, format!("{content}\n")).unwrap();
}

fn mark_unready(conn: &rusqlite::Connection, source: &str, session_id: &str) {
    conn.execute(
        "DELETE FROM conversation_events WHERE source = ?1 AND session_id = ?2",
        rusqlite::params![source, session_id],
    )
    .unwrap();
    conn.execute(
        r#"
        UPDATE conversation_sessions
        SET adapter_version = 0, event_index_generation = NULL
        WHERE source = ?1 AND session_id = ?2
        "#,
        rusqlite::params![source, session_id],
    )
    .unwrap();
}

#[test]
fn catalog_search_ranks_title_hits_before_body_hits() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-title.jsonl",
        "conv-title",
        "UniqueAuthKey helper",
        "unrelated body text here",
    );
    write_codex_session(
        home,
        "rollout-body.jsonl",
        "conv-body",
        "something else entirely",
        "we changed UniqueAuthKey in login",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let page = search(&conn, "UniqueAuthKey");
    assert_eq!(page.total, 2);
    assert_eq!(page.rows[0].session_id, "conv-title");
    assert_eq!(
        page.rows[0].match_field,
        Some(ConversationMatchField::Title)
    );
    assert_eq!(page.rows[1].session_id, "conv-body");
    assert_eq!(page.rows[1].match_field, Some(ConversationMatchField::Body));
    assert!(page.rows[1].match_event_id.is_some());
    assert!(page.rows[1].match_sequence.is_some());
    assert!(page.rows[1]
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("UniqueAuthKey")));
}

#[test]
fn catalog_search_matches_tool_name_and_output_not_details() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_home_fixture(
        home,
        ".codex/sessions/2026/08/rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let by_name = search(&conn, "read_file");
    assert_eq!(by_name.total, 1);
    assert_eq!(
        by_name.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );

    let by_output = search(&conn, "fn main");
    assert_eq!(by_output.total, 1);
    assert_eq!(
        by_output.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
}

#[test]
fn catalog_search_skips_unindexed_bodies_and_marks_title_only() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-conv-1.jsonl",
        "conv-1",
        "Tray catalog title",
        "secret body phrase xyz",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    mark_unready(&conn, "codex", "conv-1");

    let body = search(&conn, "secret body phrase xyz");
    assert_eq!(body.total, 0);

    let title = search(&conn, "Tray catalog title");
    assert_eq!(title.total, 1);
    assert!(!title.rows[0].event_index_ready);
    assert_eq!(
        title.rows[0].match_field,
        Some(ConversationMatchField::Title)
    );
}

/// 三元组 AND 的召回是子串语义的超集：正文里 `aut` 和 `uth` 各自出现、但不相邻，
/// 也会被 FTS 召回。库内正文回表 LIKE 复核把这类命中挡掉。
#[test]
fn catalog_search_body_hit_requires_real_substring_in_stored_text() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-scattered.jsonl",
        "conv-scattered",
        "plain title one",
        "aut zzz uth apart",
    );
    write_codex_session(
        home,
        "rollout-real.jsonl",
        "conv-real",
        "plain title two",
        "we changed auth in login",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    conn.execute_batch(
        r#"
        UPDATE conversation_events SET text = 'aut zzz uth apart'
        WHERE session_id = 'conv-scattered' AND text_hash IS NOT NULL;
        UPDATE conversation_events SET text = 'we changed auth in login'
        WHERE session_id = 'conv-real' AND text_hash IS NOT NULL;
        UPDATE conversation_events SET text_hash = NULL, line_offset = NULL
        WHERE text_hash IS NOT NULL;
        "#,
    )
    .unwrap();

    let page = search(&conn, "auth");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].session_id, "conv-real");
    assert_eq!(page.rows[0].match_field, Some(ConversationMatchField::Body));
}

/// 外置正文不回表复核，会话级可能多计假阳性（ADR 0025）；片段回源文件复核，只给真命中。
#[test]
fn catalog_search_snippet_requires_real_substring_in_referenced_text() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-scattered.jsonl",
        "conv-scattered",
        "plain title one",
        "aut zzz uth apart",
    );
    write_codex_session(
        home,
        "rollout-real.jsonl",
        "conv-real",
        "plain title two",
        "we changed auth in login",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let page = search(&conn, "auth");
    let real = page
        .rows
        .iter()
        .find(|row| row.session_id == "conv-real")
        .expect("真命中会话必须在结果里");
    assert_eq!(real.match_field, Some(ConversationMatchField::Body));
    assert!(real
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("auth")));
    if let Some(scattered) = page
        .rows
        .iter()
        .find(|row| row.session_id == "conv-scattered")
    {
        assert_eq!(scattered.match_snippet, None, "假阳性会话不得给片段");
        assert_eq!(scattered.match_event_id, None);
    }
}

#[test]
fn catalog_search_matches_cjk_substring_in_body() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-cjk.jsonl",
        "conv-cjk",
        "plain title three",
        "这次重构了鉴权中间件",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let page = search(&conn, "鉴权中间件");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].match_field, Some(ConversationMatchField::Body));
}

#[test]
fn catalog_search_matches_two_char_cjk_camel_case_and_url_encoded_terms() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();

    // Codex (ADR 0025 text-by-reference)
    write_codex_session(
        home,
        "rollout-cjk-ref.jsonl",
        "codex-cjk-ref",
        "plain codex title",
        "本次重构了用户登录与鉴权缓存，调用 useAuthToken 和 getHTTPResponse，文档见 https://example.com/docs/%E7%99%BB%E5%BD%95?q=hello%20world",
    );

    // Claude (inline text in SQLite)
    let claude_path = home.join(".claude/projects/example-project/claude-url.jsonl");
    std::fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    let claude_records = [
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-url",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T01:00:00Z",
            "uuid": "u-1",
            "message": {"role": "user", "content": "plain claude title"}
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-url",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T01:00:05Z",
            "uuid": "a-1",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4",
                "content": [{
                    "type": "text",
                    "text": "内联链接 https://example.com/docs/%E7%BC%93%E5%AD%98?tag=hello%20world 与 parseURLPayload"
                }]
            }
        }),
    ];
    std::fs::write(
        &claude_path,
        format!(
            "{}\n",
            claude_records
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    crate::conversation::refresh_claude(&conn, home).unwrap();

    // All four 2-char CJK terms hit indexed body with snippets
    for term in ["登录", "重构", "鉴权", "缓存"] {
        let page = search(&conn, term);
        assert!(
            page.rows.iter().any(|row| {
                row.session_id == "codex-cjk-ref"
                    && row.match_field == Some(ConversationMatchField::Body)
                    && row
                        .match_snippet
                        .as_deref()
                        .is_some_and(|snippet| snippet.contains(term))
            }),
            "2 字中文词 {term:?} 应命中外置正文并生成片段：{:?}",
            page.rows
        );
    }

    // 1-char queries remain title-only (not hitting body-only characters)
    assert_eq!(search(&conn, "登").total, 0);
    assert_eq!(search(&conn, "q").total, 0);
    // Punctuation-only query never triggers an FTS5 syntax error
    assert_eq!(search(&conn, "()").total, 0);

    // camelCase fragments hit both referenced and inline bodies
    for (term, expected_session, expected_snippet_part) in [
        ("auth", "codex-cjk-ref", "useAuthToken"),
        ("AuthToken", "codex-cjk-ref", "useAuthToken"),
        ("http", "codex-cjk-ref", "getHTTPResponse"),
        ("payload", "claude-url", "parseURLPayload"),
    ] {
        let page = search(&conn, term);
        assert!(
            page.rows.iter().any(|row| {
                row.session_id == expected_session
                    && row.match_field == Some(ConversationMatchField::Body)
                    && row
                        .match_snippet
                        .as_deref()
                        .is_some_and(|snippet| snippet.contains(expected_snippet_part))
            }),
            "camelCase 片段 {term:?} 应命中 {expected_session}：{:?}",
            page.rows
        );
    }

    // URL-encoded body matched by decoded query (inline & referenced)
    let inline_url_decoded = search(&conn, "缓存");
    let claude_hit = inline_url_decoded
        .rows
        .iter()
        .find(|row| row.session_id == "claude-url")
        .expect("解码词「缓存」应命中内联 URL 编码正文");
    assert_eq!(claude_hit.match_field, Some(ConversationMatchField::Body));
    assert!(
        claude_hit
            .match_snippet
            .as_deref()
            .is_some_and(|snippet| snippet.contains("%E7%BC%93%E5%AD%98")),
        "片段应包含原始 URL 编码片段：{:?}",
        claude_hit.match_snippet
    );

    let space_decoded = search(&conn, "hello world");
    assert_eq!(space_decoded.total, 2);
    assert!(space_decoded.rows.iter().all(|row| row
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("hello%20world"))));

    // Percent-encoded query matches both percent-encoded body and decoded plain body
    let encoded_query = search(&conn, "%E7%99%BB%E5%BD%95");
    assert_eq!(encoded_query.total, 1);
    assert_eq!(encoded_query.rows[0].session_id, "codex-cjk-ref");
    assert_eq!(
        encoded_query.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
    assert!(encoded_query.rows[0].match_snippet.is_some());

    let encoded_against_plain = search(&conn, "%E9%87%8D%E6%9E%84");
    assert_eq!(encoded_against_plain.total, 1);
    assert_eq!(encoded_against_plain.rows[0].session_id, "codex-cjk-ref");
    assert!(encoded_against_plain.rows[0]
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("重构")));
}

#[test]
fn catalog_search_ascii_two_char_exact_word_vs_three_char_prefix() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-s1.jsonl",
        "conv-s1",
        "plain one",
        "open db connection pool",
    );
    write_codex_session(
        home,
        "rollout-s2.jsonl",
        "conv-s2",
        "plain two",
        "call useDbPool helper",
    );
    write_codex_session(
        home,
        "rollout-s3.jsonl",
        "conv-s3",
        "plain three",
        "inspect dbstat page counts",
    );
    write_codex_session(
        home,
        "rollout-s4.jsonl",
        "conv-s4",
        "plain four",
        "check authorization header",
    );

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    // 2-char ASCII matches exact word & camelCase segment in body, NOT prefix-only `dbstat`
    let db_page = search(&conn, "db");
    let db_ids: Vec<&str> = db_page
        .rows
        .iter()
        .map(|row| row.session_id.as_str())
        .collect();
    assert_eq!(db_page.total, 2, "{db_ids:?}");
    assert!(db_ids.contains(&"conv-s1"), "{db_ids:?}");
    assert!(db_ids.contains(&"conv-s2"), "{db_ids:?}");
    assert!(
        !db_ids.contains(&"conv-s3"),
        "2 字符 ASCII 不应发宽前缀通配命中 dbstat：{db_ids:?}"
    );
    assert!(db_page
        .rows
        .iter()
        .all(|row| row.match_field == Some(ConversationMatchField::Body)));

    // >= 3-char ASCII uses prefix match and hits `authorization` in body
    let aut_page = search(&conn, "aut");
    assert_eq!(aut_page.total, 1);
    assert_eq!(aut_page.rows[0].session_id, "conv-s4");
    assert_eq!(
        aut_page.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
}

#[test]
fn catalog_search_unicode61_rejects_non_adjacent_false_positives_for_inline_and_referenced() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();

    // Inline false positive: all CJK bigrams of "鉴权中间件" appear, but separated
    let claude_fp = home.join(".claude/projects/example-project/claude-fp.jsonl");
    let claude_real = home.join(".claude/projects/example-project/claude-real.jsonl");
    std::fs::create_dir_all(claude_fp.parent().unwrap()).unwrap();
    let write_claude = |path: &std::path::Path, session_id: &str, body: &str| {
        let records = [
            serde_json::json!({
                "type": "user",
                "sessionId": session_id,
                "cwd": "/workspace/example-project",
                "timestamp": "2026-08-20T02:00:00Z",
                "uuid": format!("{session_id}-u1"),
                "message": {"role": "user", "content": "plain inline title"}
            }),
            serde_json::json!({
                "type": "assistant",
                "sessionId": session_id,
                "cwd": "/workspace/example-project",
                "timestamp": "2026-08-20T02:00:05Z",
                "uuid": format!("{session_id}-a1"),
                "message": {
                    "role": "assistant",
                    "model": "claude-sonnet-4",
                    "content": [{"type": "text", "text": body}]
                }
            }),
        ];
        std::fs::write(
            path,
            format!(
                "{}\n",
                records
                    .iter()
                    .map(serde_json::Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        )
        .unwrap();
    };
    write_claude(
        &claude_fp,
        "claude-fp",
        "权中 与 鉴权 与 中间 与 间件 隔开了",
    );
    write_claude(&claude_real, "claude-real", "这次修改了鉴权中间件逻辑");

    // Referenced false positive: both words of "auth login" appear, but reversed
    write_codex_session(
        home,
        "rollout-ref-fp.jsonl",
        "codex-ref-fp",
        "plain ref fp",
        "login before zzz auth",
    );
    write_codex_session(
        home,
        "rollout-ref-real.jsonl",
        "codex-ref-real",
        "plain ref real",
        "check auth login flow",
    );

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_claude(&conn, home).unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    // Inline回表复核 filters out the non-adjacent bigram false positive completely
    let cjk = search(&conn, "鉴权中间件");
    assert_eq!(cjk.total, 1);
    assert_eq!(cjk.rows[0].session_id, "claude-real");

    // Referenced snippet verification rejects the reversed-order false positive
    let multi = search(&conn, "auth login");
    let real = multi
        .rows
        .iter()
        .find(|row| row.session_id == "codex-ref-real")
        .expect("真命中会话必须在结果里");
    assert!(real
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("auth login")));
    if let Some(fp) = multi
        .rows
        .iter()
        .find(|row| row.session_id == "codex-ref-fp")
    {
        assert_eq!(fp.match_snippet, None, "外置正文假阳性不得输出片段");
        assert_eq!(fp.match_event_id, None);
    }
}

#[test]
fn deleting_punctuation_only_event_on_contentless_unicode61_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-punct.jsonl",
        "conv-punct",
        "plain title",
        "() --- !!!",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    // Deleting events whose preprocessed FTS token string was empty must not fail
    conn.execute(
        "DELETE FROM conversation_events WHERE session_id = 'conv-punct'",
        [],
    )
    .unwrap();
}

/// 旧库的正文倒排是 `detail=full`。迁移前后搜索结果必须一致——迁移在后台跑，期间旧表
/// 还在服务查询，两种形态只要有一种搜不到就是用户可见的空窗。
#[test]
fn migrating_legacy_fts_keeps_body_search_results() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_codex_session(
        home,
        "rollout-legacy.jsonl",
        "conv-legacy",
        "plain title four",
        "body mentions UniqueAuthKey once",
    );
    let conn = store::open_memory().unwrap();
    conn.execute_batch(
        r#"
        DROP TRIGGER conversation_events_ad;
        DROP TABLE conversation_events_fts;
        CREATE VIRTUAL TABLE conversation_events_fts USING fts5(
            text,
            name,
            content='conversation_events',
            content_rowid='rowid',
            tokenize='trigram'
        );
        CREATE TRIGGER conversation_events_ai AFTER INSERT ON conversation_events BEGIN
            INSERT INTO conversation_events_fts(rowid, text, name)
            VALUES (new.rowid, COALESCE(new.text, ''), COALESCE(new.name, ''));
        END;
        CREATE TRIGGER conversation_events_ad AFTER DELETE ON conversation_events BEGIN
            INSERT INTO conversation_events_fts(conversation_events_fts, rowid, text, name)
            VALUES ('delete', old.rowid, COALESCE(old.text, ''), COALESCE(old.name, ''));
        END;
        "#,
    )
    .unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(store::conversation_fts_needs_migration(&conn).unwrap());

    let before = search(&conn, "UniqueAuthKey");
    assert_eq!(before.total, 1);
    assert_eq!(
        before.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );

    store::migrate_conversation_events_fts(&conn).unwrap();
    assert!(!store::conversation_fts_needs_migration(&conn).unwrap());

    let after = search(&conn, "UniqueAuthKey");
    assert_eq!(after.total, 1);
    assert_eq!(
        after.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
    assert_eq!(after.rows[0].match_event_id, before.rows[0].match_event_id);
    assert_eq!(after.rows[0].match_snippet, before.rows[0].match_snippet);
}

#[test]
fn fresh_cache_needs_no_fts_migration() {
    let conn = store::open_memory().unwrap();
    assert!(!store::conversation_fts_needs_migration(&conn).unwrap());
    let sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'conversation_events_fts'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(sql.contains("content=''"), "{sql}");
    assert!(sql.contains("contentless_delete=1"), "{sql}");
    assert!(sql.contains("detail='none'"), "{sql}");
    assert!(
        sql.contains("tokenize='unicode61 remove_diacritics 2'"),
        "{sql}"
    );
}

#[test]
fn migrating_contentless_trigram_fts_dual_dispatches_and_migrates_inline_plus_referenced() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    // Inline session (Claude does not externalize text under ADR 0025)
    let claude_path = home.join(".claude/projects/example-project/claude-inline.jsonl");
    std::fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    let claude_records = [
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-inline",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T00:00:00Z",
            "uuid": "u-1",
            "message": {"role": "user", "content": "plain inline title"}
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-inline",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T00:00:05Z",
            "uuid": "a-1",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4",
                "content": [{
                    "type": "text",
                    "text": "内联会话里重构了 useAuth 并指向 https://example.com/%E7%BC%93%E5%AD%98 与鉴权中间件"
                }]
            }
        }),
    ];
    let claude_content = claude_records
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&claude_path, format!("{claude_content}\n")).unwrap();

    // Referenced session (Codex externalizes message text under ADR 0025)
    write_codex_session(
        home,
        "rollout-ref-1.jsonl",
        "codex-ref-1",
        "plain referenced title",
        "外置会话里处理登录流程与 UniqueAuthKey",
    );

    let conn = store::open_memory().unwrap();
    // Simulate an existing ADR 0025 contentless trigram DB whose PRAGMA user_version is already >= 4
    conn.execute_batch(
        r#"
        DROP TRIGGER conversation_events_ad;
        DROP TABLE conversation_events_fts;
        CREATE VIRTUAL TABLE conversation_events_fts USING fts5(
            text,
            name,
            content='',
            contentless_delete=1,
            tokenize='trigram',
            detail='none'
        );
        CREATE TRIGGER conversation_events_ad AFTER DELETE ON conversation_events BEGIN
            DELETE FROM conversation_events_fts WHERE rowid = old.rowid;
            UPDATE conversation_fts_maintenance
            SET deleted_since_optimize = deleted_since_optimize + 1;
        END;
        PRAGMA user_version = 4;
        "#,
    )
    .unwrap();

    // Detection must read sqlite_master tokenizer, NOT FTS_REBUILD_VERSION / user_version
    assert!(store::conversation_fts_needs_migration(&conn).unwrap());
    assert!(!store::conversation_fts_needs_optimize(&conn).unwrap());

    // Writes during migration window must follow the live trigram table (raw text, not bigram-spaced)
    crate::conversation::refresh_claude(&conn, home).unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    // Before migration finishes, old trigram search keeps working seamlessly for >= 3-char queries
    let pre_cjk = search(&conn, "鉴权中间件");
    assert_eq!(pre_cjk.total, 1);
    assert_eq!(pre_cjk.rows[0].session_id, "claude-inline");
    let pre_ascii = search(&conn, "UniqueAuthKey");
    assert_eq!(pre_ascii.total, 1);
    assert_eq!(pre_ascii.rows[0].session_id, "codex-ref-1");

    // Verify ADR 0025 actually externalized Codex body while Claude stayed inline
    let codex_ref_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_events WHERE session_id = 'codex-ref-1' AND text_hash IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(codex_ref_count > 0);
    let claude_ref_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_events WHERE session_id = 'claude-inline' AND text_hash IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(claude_ref_count, 0);

    // Run background migration (and confirm idempotency on second call)
    crate::migrate_conversation_cache(&conn).unwrap();
    assert!(!store::conversation_fts_needs_migration(&conn).unwrap());
    crate::migrate_conversation_cache(&conn).unwrap();

    // Inline historical session is immediately searchable via Rust-preprocessed CJK 2-gram, camelCase & URL
    let inline_cjk = search(&conn, "重构");
    assert_eq!(inline_cjk.total, 1);
    assert_eq!(inline_cjk.rows[0].session_id, "claude-inline");
    assert_eq!(
        inline_cjk.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );

    let inline_camel = search(&conn, "auth");
    assert!(
        inline_camel
            .rows
            .iter()
            .any(|row| row.session_id == "claude-inline"
                && row.match_field == Some(ConversationMatchField::Body)),
        "内联历史事件经迁移后应能按 camelCase 片段命中：{:?}",
        inline_camel.rows
    );

    let inline_url = search(&conn, "缓存");
    assert_eq!(inline_url.total, 1);
    assert_eq!(inline_url.rows[0].session_id, "claude-inline");

    // Inline-only session was NOT marked stale; ADR 0025 referenced session WAS marked stale
    let claude_ver: i64 = conn
        .query_row(
            "SELECT adapter_version FROM conversation_sessions WHERE session_id = 'claude-inline'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_ne!(claude_ver, store::STORAGE_STALE_ADAPTER_VERSION);
    let codex_ver: i64 = conn
        .query_row(
            "SELECT adapter_version FROM conversation_sessions WHERE session_id = 'codex-ref-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(codex_ver, store::STORAGE_STALE_ADAPTER_VERSION);

    // Background backfill re-indexes the ADR 0025 referenced session from source file
    assert_eq!(
        crate::conversation::backfill_event_index(&conn, home).unwrap(),
        1
    );
    let ref_cjk = search(&conn, "登录");
    assert_eq!(ref_cjk.total, 1);
    assert_eq!(ref_cjk.rows[0].session_id, "codex-ref-1");
    assert_eq!(
        ref_cjk.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
    assert!(ref_cjk.rows[0]
        .match_snippet
        .as_deref()
        .is_some_and(|snippet| snippet.contains("登录")));
}

#[test]
fn opening_existing_cache_rebuilds_missing_fts() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let db_path = dir.path().join("usage.sqlite");
    write_codex_session(
        &home,
        "rollout-conv-1.jsonl",
        "conv-1",
        "visible title here",
        "rebuildable body phrase 与重构逻辑",
    );
    let claude_path = home.join(".claude/projects/example-project/claude-rebuild.jsonl");
    std::fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    let claude_records = [
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-rebuild",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T03:00:00Z",
            "uuid": "u-1",
            "message": {"role": "user", "content": "inline rebuild title"}
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-rebuild",
            "cwd": "/workspace/example-project",
            "timestamp": "2026-08-20T03:00:05Z",
            "uuid": "a-1",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4",
                "content": [{"type": "text", "text": "内联登录与 useAuth 重建测试"}]
            }
        }),
    ];
    std::fs::write(
        &claude_path,
        format!(
            "{}\n",
            claude_records
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )
    .unwrap();

    let conn = store::open_db(db_path.to_str().unwrap()).unwrap();
    crate::conversation::refresh_codex(&conn, &home).unwrap();
    crate::conversation::refresh_claude(&conn, &home).unwrap();
    conn.execute_batch("DROP TABLE conversation_events_fts;")
        .unwrap();
    drop(conn);

    let reopened = store::open_db(db_path.to_str().unwrap()).unwrap();
    // 内联会话在建表补灌阶段即经 Rust 预处理入倒排，无需等待补建即可命中双字中文与 camelCase。
    let inline_cjk = search(&reopened, "登录");
    assert_eq!(inline_cjk.total, 1);
    assert_eq!(inline_cjk.rows[0].session_id, "claude-rebuild");
    assert_eq!(
        inline_cjk.rows[0].match_field,
        Some(ConversationMatchField::Body)
    );
    let inline_camel = search(&reopened, "auth");
    assert_eq!(inline_camel.total, 1);
    assert_eq!(inline_camel.rows[0].session_id, "claude-rebuild");

    // 外置正文灌不回重建的倒排，会话被标成待补建，补建回源文件重写后才搜得到正文。
    assert_eq!(
        crate::conversation::backfill_event_index(&reopened, &home).unwrap(),
        1
    );
    let page = search(&reopened, "rebuildable body phrase");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].match_field, Some(ConversationMatchField::Body));
    let ref_cjk = search(&reopened, "重构");
    assert_eq!(ref_cjk.total, 1);
    assert_eq!(ref_cjk.rows[0].session_id, "conv-1");
}

#[test]
fn session_checkup_filter_supports_two_char_cjk_body_search() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let claude_path = home.join(".claude/projects/example-project/claude-checkup.jsonl");
    std::fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    let mut records = vec![serde_json::json!({
        "type": "user",
        "sessionId": "claude-checkup",
        "cwd": "/workspace/example-project",
        "timestamp": "2026-08-20T04:00:00Z",
        "uuid": "u-0",
        "message": {"role": "user", "content": "plain checkup title"}
    })];
    for step in 1..=5 {
        records.push(serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-checkup",
            "cwd": "/workspace/example-project",
            "timestamp": format!("2026-08-20T04:00:0{step}Z"),
            "uuid": format!("a-{step}"),
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4",
                "content": [
                    {"type": "text", "text": "排查登录回调问题"},
                    {"type": "tool_use", "id": format!("call-{step}"), "name": "Read", "input": {"file_path": "src/a.rs"}}
                ]
            }
        }));
    }
    std::fs::write(
        &claude_path,
        format!(
            "{}\n",
            records
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_claude(&conn, home).unwrap();

    let report = crate::conversation::run_session_checkup(
        &conn,
        home,
        &crate::domain::PriceTable::default(),
        &ConversationQuery {
            search: Some("登录".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|item| item.session_id == "claude-checkup"),
        "会话体检按双字中文正文搜索应命中目标会话：{:?}",
        report.findings
    );
}

#[test]
fn event_page_around_starts_at_matching_sequence() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_home_fixture(
        home,
        ".codex/sessions/2026/08/rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    let page = crate::conversation::load_events(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::Around { sequence: 4 },
        3,
    )
    .unwrap();
    assert_eq!(
        page.events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![4, 5, 6]
    );
    assert!(page.has_more_before);
    assert!(page.has_more_after);
}
