use super::cli_support::{
    self, code, open_db, refresh_codex, run, scratch, seed_catalog, seed_codex, seed_quota,
    seed_usage, BODY_CANARY,
};

#[test]
fn missing_db_returns_empty_json_and_creates_nothing() {
    let scratch = scratch();
    let env = &scratch.env;
    for args in [
        &["quota"][..],
        &["stats"],
        &["search"],
        &["export", "daily"],
    ] {
        let (outcome, stdout, stderr) = run(args, env);
        assert_eq!(code(outcome), 0, "{args:?} {stderr}");
        serde_json::from_str::<serde_json::Value>(&stdout)
            .unwrap_or_else(|error| panic!("{args:?} 不是 JSON: {error}\n{stdout}"));
        assert!(!env.db.exists(), "{args:?}");
    }
    let (_, quota, _) = run(&["quota"], env);
    let quota: serde_json::Value = serde_json::from_str(&quota).unwrap();
    assert_eq!(quota["rows"], serde_json::json!([]));
    assert_eq!(quota["alerts_enabled"], true);
    assert_eq!(quota["hidden_providers"], serde_json::json!([]));
    let (_, stats, _) = run(&["stats"], env);
    let stats: serde_json::Value = serde_json::from_str(&stats).unwrap();
    assert_eq!(stats["usage"]["total_tokens"], 0);
    assert_eq!(stats["cache_savings_usd"], serde_json::Value::Null);
    assert_eq!(stats["timing"], serde_json::json!([]));
    assert_eq!(stats["checkup"]["findings"], serde_json::json!([]));
    let (_, search, _) = run(&["search"], env);
    let search: serde_json::Value = serde_json::from_str(&search).unwrap();
    assert_eq!(search["rows"], serde_json::json!([]));
    assert_eq!(search["total"], 0);
    let (_, daily, _) = run(&["export", "daily"], env);
    let daily: serde_json::Value = serde_json::from_str(&daily).unwrap();
    assert_eq!(daily["daily"], serde_json::json!([]));
    assert!(daily["totals"]["totalTokens"].is_number());
}

#[test]
fn quota_filters_by_provider_and_prints_a_compact_line() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_quota(&conn);
    drop(conn);

    let (outcome, stdout, stderr) = run(&["quota", "--provider", "claude"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["rows"].as_array().unwrap().len(), 1);
    assert_eq!(dto["rows"][0]["provider"], "claude");
    assert!(!stdout.contains("codex"));
    assert_eq!(dto["alerts_enabled"], true);

    let (outcome, stdout, stderr) = run(
        &["quota", "--provider", "claude", "--compact"],
        &scratch.env,
    );
    assert_eq!(code(outcome), 0, "{stderr}");
    assert_eq!(stdout, "claude\t5h\t42\t2026-12-04T00:00:00Z\n");

    let (outcome, stdout, _) = run(&["quota", "--provider", "Claude"], &scratch.env);
    assert_eq!(code(outcome), 0);
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["rows"], serde_json::json!([]));

    let (outcome, _, stderr) = run(&["quota", "--refresh"], &scratch.env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知参数：--refresh"), "{stderr}");
}

#[test]
fn stats_prints_usage_savings_timing_and_checkup() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_usage(&conn, 100);
    drop(conn);

    let (outcome, stdout, stderr) = run(&["stats"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["usage"]["total_tokens"], 100);
    assert!(dto.get("cache_savings_usd").is_some());
    assert!(dto["timing"].as_array().unwrap().iter().any(|row| {
        row["model"].as_str().unwrap_or("").contains("gpt-5.5")
            && row["ttft_ms"]["sample_count"] == 1
    }));
    assert!(dto["checkup"]["findings"].is_array());

    let (outcome, stdout, stderr) = run(&["stats", "--format", "table"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    for section in ["用量", "缓存省钱", "耗时", "体检", "total_tokens: 100"] {
        assert!(stdout.contains(section), "{stdout}");
    }
}

#[test]
fn search_returns_catalog_metadata_and_not_event_text() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_catalog(&conn);
    drop(conn);

    let (outcome, stdout, stderr) = run(&["search", "--query", "目录标题"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["total"], 1);
    assert_eq!(dto["rows"][0]["title"], "目录标题甲");
    assert_eq!(dto["rows"][0]["session_id"], "s-search");
    assert!(!stdout.contains(BODY_CANARY), "{stdout}");

    let (outcome, stdout, stderr) = run(
        &["search", "--query", "BODY-CANARY", "--format", "table"],
        &scratch.env,
    );
    assert_eq!(code(outcome), 0, "{stderr}");
    assert!(stdout.starts_with("total: 0"), "{stdout}");
    assert!(!stdout.contains(BODY_CANARY));
}

#[test]
fn stats_prices_from_the_user_file_and_the_refreshed_snapshot() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_usage(&conn, 100);
    drop(conn);
    std::fs::write(
        scratch.env.app_data.join("litellm_prices.json"),
        r#"{"as_of":"2026-12-01","source":"litellm","entries":[{"model":"gpt-5.5","input":0.001,"output":0.0,"cache_read":0.0,"cache_creation":0.0}]}"#,
    )
    .unwrap();

    let (outcome, stdout, stderr) = run(&["stats"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    // 100 input tokens at the snapshot cap. The bundled gpt-5.5 rate is 0.0017.
    assert_eq!(dto["usage"]["cost"].as_f64(), Some(0.1));

    std::fs::write(
        scratch.env.app_data.join("prices.json"),
        r#"{"prices":[{"model":"gpt-5.5","provider":"openai","input":2.0,"output":0.0,"cache_read":0.0,"cache_creation":0.0}]}"#,
    )
    .unwrap();
    let (outcome, stdout, stderr) = run(&["stats"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["usage"]["cost"].as_f64(), Some(200.0));
}

#[test]
fn search_uses_cursor_clocks_and_does_not_write_the_model() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
         ) VALUES
         ('codex', 'older', '旧', '/proj', 'gpt', '2026-08-01T00:00:00Z', '2026-08-01T01:00:00Z', '/tmp/a'),
         ('cursor_agent', 'sess-clock', '光标', '/proj', '', '', '', '/tmp/b')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO cursor_sessions (
            source_file, session_id, project, turn_count, success_count, error_count,
            aborted_count, tool_calls_json, models_json, first_seen_at, last_seen_at
         ) VALUES ('/tmp/b', 'sess-clock', '', 0, 0, 0, 0, '[]', ?1, '2026-09-02T01:00:00Z', '2026-09-02T02:00:00Z')",
        [r#"["composer-2"]"#],
    )
    .unwrap();
    drop(conn);

    let (outcome, stdout, stderr) = run(&["search"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["rows"][0]["session_id"], "sess-clock");
    assert_eq!(dto["rows"][0]["started_at"], "2026-09-02T01:00:00Z");
    assert_eq!(dto["rows"][0]["ended_at"], "2026-09-02T02:00:00Z");
    assert_eq!(dto["rows"][0]["model"], "composer-2");
    assert_eq!(dto["rows"][1]["session_id"], "older");

    let conn = open_db(&scratch.env);
    let stored: String = conn
        .query_row(
            "SELECT model FROM conversation_sessions WHERE session_id = 'sess-clock'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "");
}

#[test]
fn export_writes_daily_json_or_one_session() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_usage(&conn, 80);
    drop(conn);
    let (outcome, stdout, stderr) = run(&["export", "daily"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let daily: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(daily["totals"]["totalTokens"].as_i64().unwrap() >= 80);

    seed_codex(
        &scratch.env.home,
        "sess-1",
        "USER-EXPORT-1",
        "ASSISTANT-EXPORT-1",
    );
    refresh_codex(&scratch.env);
    let (outcome, stdout, stderr) = run(
        &[
            "export",
            "session",
            "--source",
            "codex",
            "--session",
            "sess-1",
        ],
        &scratch.env,
    );
    assert_eq!(code(outcome), 0, "{stderr}");
    assert!(stdout.contains("USER-EXPORT-1"), "{stdout}");
    assert!(!stdout.contains(cli_support::TOKEN_CANARY));

    let (outcome, _, stderr) = run(
        &[
            "export",
            "session",
            "--source",
            "codex",
            "--session",
            "missing",
        ],
        &scratch.env,
    );
    assert_eq!(code(outcome), 1);
    assert!(!stderr.is_empty());
}

#[test]
fn readonly_stats_see_the_committed_snapshot_while_a_writer_is_open() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_usage(&conn, 100);
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    seed_usage(&conn, 999);

    let (outcome, stdout, stderr) = run(&["stats"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["usage"]["total_tokens"], 100, "{stdout}");
    assert!(!stdout.contains("1099") && !stdout.contains("999"));

    let stdin = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"mabiao_usage","arguments":{}}}"#;
    let (outcome, stdout, stderr) =
        cli_support::run_stdin(&["mcp"], &format!("{stdin}\n"), &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let message: serde_json::Value = serde_json::from_str(stdout.lines().next().unwrap()).unwrap();
    let text = message["result"]["content"][0]["text"].as_str().unwrap();
    let inner: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(inner["usage"]["total_tokens"], 100, "{text}");
    assert!(!text.contains("1099"));
    conn.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn quota_overlays_a_newer_capture_and_reads_the_config() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_quota(&conn);
    conn.execute("DELETE FROM official_quota WHERE provider = 'claude'", [])
        .unwrap();
    drop(conn);
    write_capture(&scratch.env.app_data, 88.0);
    std::fs::write(
        scratch.env.app_data.join("official_quota.json"),
        r#"{"alerts_enabled":false,"hidden_providers":["codex"]}"#,
    )
    .unwrap();

    let (outcome, stdout, stderr) = run(&["quota"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["alerts_enabled"], false);
    assert_eq!(dto["hidden_providers"], serde_json::json!(["codex"]));
    let claude = dto["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["provider"] == "claude")
        .unwrap();
    assert_eq!(claude["windows"][0]["used_percent"], 88.0);
    assert_eq!(claude["windows"][0]["kind"], "session_5h");

    let (outcome, stdout, stderr) = run(&["quota", "--provider", "codex"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(dto["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["provider"] != "claude"));
}

#[test]
fn search_skips_sessions_that_are_not_top_level() {
    let scratch = scratch();
    let conn = open_db(&scratch.env);
    seed_catalog(&conn);
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file, is_top_level
         ) VALUES('codex', 's-child', '子代理标题', '/proj', 'gpt-5.5',
                   '2026-09-01T00:00:00Z', '2026-09-01T02:00:00Z', '/tmp/child.jsonl', 0)",
        [],
    )
    .unwrap();
    drop(conn);

    let (outcome, stdout, stderr) = run(&["search"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let page: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(page["total"], 1);
    assert!(stdout.contains("目录标题甲"), "{stdout}");
    assert!(!stdout.contains("子代理标题"), "{stdout}");
    assert!(!stdout.contains(BODY_CANARY), "{stdout}");
}

fn write_capture(app: &std::path::Path, percent: f64) {
    use std::time::{Duration, SystemTime};

    let path = app.join("claude_statusline.json");
    std::fs::write(
        &path,
        format!(r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{percent}}}}}}}"#),
    )
    .unwrap();
    let stamp = chrono::DateTime::parse_from_rfc3339("2026-12-04T00:00:00Z").unwrap();
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(stamp.timestamp() as u64);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
}
