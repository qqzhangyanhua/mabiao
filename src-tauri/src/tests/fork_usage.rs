use std::path::{Path, PathBuf};

use crate::domain::UsageRecord;
use crate::scan_paths::ScanEnv;
use crate::test_support::*;

fn write(home: &Path, relative: &str, body: &str) -> PathBuf {
    let path = home.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, body).unwrap();
    path
}

fn meta(id: &str, parent_field: &str) -> String {
    format!(
        r#"{{"type":"session_meta","timestamp":"2026-05-14T00:00:00Z","payload":{{"id":"{id}","cwd":"/work","model_provider":"openai"{parent_field}}}}}"#
    )
}

fn turn(id: &str, at: &str) -> String {
    format!(
        r#"{{"type":"turn_context","timestamp":"{at}","payload":{{"turn_id":"{id}","model":"gpt-5.4","cwd":"/work"}}}}"#
    )
}

fn last_count(at: &str, input: i64, output: i64, total: i64) -> String {
    format!(
        r#"{{"type":"event_msg","timestamp":"{at}","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":{input},"output_tokens":{output},"total_tokens":{total}}}}}}}}}"#
    )
}

fn total_count(at: &str, input: i64, output: i64, total: i64) -> String {
    format!(
        r#"{{"type":"event_msg","timestamp":"{at}","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"output_tokens":{output},"total_tokens":{total}}}}}}}}}"#
    )
}

fn by_session<'a>(records: &'a [UsageRecord], session: &str) -> Vec<&'a UsageRecord> {
    let mut rows: Vec<_> = records
        .iter()
        .filter(|record| record.session_id == session)
        .collect();
    rows.sort_by(|left, right| left.occurred_at.cmp(&right.occurred_at));
    rows
}

fn tokens(record: &UsageRecord) -> (i64, i64, i64) {
    (
        record.input_tokens,
        record.output_tokens,
        record.total_tokens,
    )
}

#[test]
fn codex_fork_and_subagent_drop_copied_parent_checkpoints_but_keep_new_turns() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let parent = [
        meta("parent-thread", ""),
        turn("t-parent", "2026-05-14T00:00:01Z"),
        last_count("2026-05-14T00:00:02Z", 100, 20, 120),
        last_count("2026-05-14T00:00:03Z", 40, 8, 48),
    ]
    .join("\n");
    let child = [
        meta("child-thread", r#","forked_from_id":"parent-thread""#),
        meta("parent-thread", ""),
        turn("t-parent", "2026-05-14T00:00:01Z"),
        last_count("2026-05-14T00:00:02Z", 100, 20, 120),
        last_count("2026-05-14T00:00:03Z", 40, 8, 48),
        turn("t-child", "2026-05-14T00:01:00Z"),
        last_count("2026-05-14T00:01:01Z", 9, 1, 10),
        last_count("2026-05-14T00:01:02Z", 100, 20, 120),
    ]
    .join("\n");
    let subagent = [
        meta("sub-thread", r#","parent_thread_id":"parent-thread""#),
        turn("t-parent", "2026-05-14T00:00:01Z"),
        last_count("2026-05-14T00:02:01Z", 100, 20, 120),
        turn("t-sub", "2026-05-14T00:02:02Z"),
        last_count("2026-05-14T00:02:03Z", 4, 2, 6),
    ]
    .join("\n");
    let cumulative_parent = [
        meta("cum-parent", ""),
        total_count("2026-05-14T00:03:00Z", 100, 10, 110),
        total_count("2026-05-14T00:03:01Z", 130, 16, 146),
    ]
    .join("\n");
    let cumulative_child = [
        meta("cum-child", r#","forked_from_id":"cum-parent""#),
        meta("cum-parent", ""),
        total_count("2026-05-14T00:03:00Z", 100, 10, 110),
        total_count("2026-05-14T00:03:01Z", 130, 16, 146),
        total_count("2026-05-14T00:03:02Z", 140, 20, 160),
    ]
    .join("\n");
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-parent-thread.jsonl",
        &parent,
    );
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-child-thread.jsonl",
        &child,
    );
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-sub-thread.jsonl",
        &subagent,
    );
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-cum-parent.jsonl",
        &cumulative_parent,
    );
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-cum-child.jsonl",
        &cumulative_child,
    );

    let conn = store::open_memory().unwrap();
    let env = ScanEnv::new(home);
    let report = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(report.files_failed, 0, "{:?}", report.issues);
    assert_eq!(report.records_archived, 0);
    let records = store::load_all(&conn).unwrap();

    let parent_rows = by_session(&records, "parent-thread");
    assert_eq!(
        parent_rows
            .iter()
            .map(|row| tokens(row))
            .collect::<Vec<_>>(),
        vec![(100, 20, 120), (40, 8, 48)]
    );
    let child_rows = by_session(&records, "child-thread");
    assert_eq!(
        child_rows.iter().map(|row| tokens(row)).collect::<Vec<_>>(),
        vec![(9, 1, 10), (100, 20, 120)]
    );
    assert!(child_rows.iter().all(|row| row.source == Source::Codex));
    let sub_rows = by_session(&records, "sub-thread");
    assert_eq!(
        sub_rows.iter().map(|row| tokens(row)).collect::<Vec<_>>(),
        vec![(4, 2, 6)]
    );
    let cumulative_parent_rows = by_session(&records, "cum-parent");
    assert_eq!(
        cumulative_parent_rows
            .iter()
            .map(|row| tokens(row))
            .collect::<Vec<_>>(),
        vec![(100, 10, 110), (30, 6, 36)]
    );
    let cumulative_child_rows = by_session(&records, "cum-child");
    assert_eq!(
        cumulative_child_rows
            .iter()
            .map(|row| tokens(row))
            .collect::<Vec<_>>(),
        vec![(10, 4, 14)]
    );
}

#[test]
fn fork_without_parent_file_keeps_child_session_and_new_usage() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let child = [
        meta("orphan-child", r#","forked_from_id":"missing-parent""#),
        meta("missing-parent", ""),
        last_count("2026-05-14T00:01:01Z", 9, 1, 10),
    ]
    .join("\n");
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-orphan-child.jsonl",
        &child,
    );
    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_usage_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(report.files_failed, 0, "{:?}", report.issues);
    let records = store::load_all(&conn).unwrap();
    let rows = by_session(&records, "orphan-child");
    assert_eq!(
        rows.iter().map(|row| tokens(row)).collect::<Vec<_>>(),
        vec![(9, 1, 10)]
    );
    assert!(by_session(&records, "missing-parent").is_empty());
}

#[test]
fn parent_rollout_metadata_change_reparses_the_child() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let parent = [
        meta("parent-thread", ""),
        last_count("2026-05-14T00:00:02Z", 100, 20, 120),
    ]
    .join("\n");
    let child = [
        meta("child-thread", r#","forked_from_id":"parent-thread""#),
        last_count("2026-05-14T00:00:02Z", 100, 20, 120),
        last_count("2026-05-14T00:01:01Z", 9, 1, 10),
    ]
    .join("\n");
    write(
        home,
        ".codex/sessions/2026/05/14/rollout-parent-thread.jsonl",
        &parent,
    );
    let child_path = write(
        home,
        ".codex/sessions/2026/05/14/rollout-child-thread.jsonl",
        &child,
    );
    let conn = store::open_memory().unwrap();
    let env = ScanEnv::new(home);
    let first = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(first.files_parsed, 2);
    let second = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!((second.files_parsed, second.files_skipped), (0, 2));

    let parent_path = home.join(".codex/sessions/2026/05/14/rollout-parent-thread.jsonl");
    let mut parent_bytes = std::fs::read(&parent_path).unwrap();
    parent_bytes.push(b'\n');
    std::fs::write(&parent_path, parent_bytes).unwrap();
    let third = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(third.files_failed, 0, "{:?}", third.issues);
    assert_eq!((third.files_parsed, third.files_skipped), (2, 0));
    let loaded = store::load_all(&conn).unwrap();
    let child_rows = by_session(&loaded, "child-thread");
    assert_eq!(
        child_rows.iter().map(|row| tokens(row)).collect::<Vec<_>>(),
        vec![(9, 1, 10)]
    );
    assert_eq!(
        child_rows[0].source_file,
        child_path.to_string_lossy().as_ref()
    );
}

#[test]
fn adapter_version_46_reparses_only_codex_and_trae() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write(home, ".codex/sessions/one.jsonl", &fixture("codex.jsonl"));
    write(
        home,
        ".trae/cli/sessions/one.jsonl",
        &fixture("codex.jsonl"),
    );
    write(
        home,
        ".grok/sessions/proj/sess-a/updates.jsonl",
        &fixture("grok-updates.jsonl"),
    );
    write(
        home,
        ".claude/projects/-work/session.jsonl",
        &fixture("claude.jsonl"),
    );
    let conn = store::open_memory().unwrap();
    let env = ScanEnv::new(home);
    let first = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(first.files_parsed, 4, "{:?}", first.issues);
    assert_eq!(store::ADAPTER_VERSION, 46);

    conn.execute("UPDATE ingested_files SET adapter_version = 45", [])
        .unwrap();
    let upgraded = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(upgraded.files_failed, 0, "{:?}", upgraded.issues);
    for source in ["codex", "trae"] {
        let row = upgraded
            .sources
            .iter()
            .find(|row| row.source == source)
            .unwrap();
        assert_eq!(
            (row.files_parsed, row.files_skipped),
            (1, 0),
            "{source} should reread v45"
        );
    }
    for source in ["grok", "claude"] {
        let row = upgraded
            .sources
            .iter()
            .find(|row| row.source == source)
            .unwrap();
        assert_eq!(
            (row.files_parsed, row.files_skipped),
            (0, 1),
            "{source} should keep v45"
        );
    }
}

#[test]
fn grok_explicit_zero_usage_does_not_create_records_or_unpriced_diagnosis() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let zero = r#"{"timestamp":1787100007,"method":"_x.ai/session/update","params":{"_meta":{"promptId":"p0","totalTokens":99999,"agentTimestampMs":1787100007000},"update":{"sessionUpdate":"turn_completed","prompt_id":"p0","usage":{"inputTokens":0,"outputTokens":0,"cachedReadTokens":0,"cacheCreationTokens":0,"reasoningTokens":0,"totalTokens":0,"modelUsage":{"mystery-grok-zero":{"inputTokens":0,"outputTokens":0,"totalTokens":0}}}}}}
{"timestamp":1787100008,"method":"_x.ai/session/update","params":{"update":{"sessionUpdate":"turn_completed","prompt_id":"p-clamp","usage":{"inputTokens":0,"outputTokens":0,"cachedReadTokens":0,"cacheCreationTokens":80,"reasoningTokens":0,"totalTokens":80,"modelUsage":{"mystery-grok-zero":{"inputTokens":0,"outputTokens":0,"cachedReadTokens":0,"cacheCreationTokens":80,"totalTokens":80}}}}}}
{"method":"session/update","params":{"_meta":{"promptId":"p-context","totalTokens":0,"agentTimestampMs":1787100009000}}}"#;
    let context_only = r#"{"method":"session/update","params":{"_meta":{"promptId":"p-only","totalTokens":0,"agentTimestampMs":1787100010000}}}"#;
    let real = r#"{"timestamp":1787100011,"method":"_x.ai/session/update","params":{"update":{"sessionUpdate":"turn_completed","prompt_id":"p-real","usage":{"inputTokens":12,"outputTokens":4,"totalTokens":16,"modelUsage":{"mystery-grok-real":{"inputTokens":12,"outputTokens":4,"totalTokens":16}}}}}}"#;
    write(home, ".grok/sessions/proj/zero-sess/updates.jsonl", zero);
    write(
        home,
        ".grok/sessions/proj/zero-sess/summary.json",
        r#"{"current_model_id":"mystery-grok-zero"}"#,
    );
    write(
        home,
        ".grok/sessions/proj/context-zero/updates.jsonl",
        context_only,
    );
    write(
        home,
        ".grok/sessions/proj/context-zero/summary.json",
        r#"{"current_model_id":"mystery-grok-context-zero"}"#,
    );
    write(home, ".grok/sessions/proj/real-sess/updates.jsonl", real);
    write(
        home,
        ".grok/sessions/proj/real-sess/summary.json",
        r#"{"current_model_id":"mystery-grok-real"}"#,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_usage_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(report.files_failed, 0, "{:?}", report.issues);
    let records = store::load_all(&conn).unwrap();
    assert!(
        records
            .iter()
            .all(|record| record.session_id == "real-sess"),
        "{records:?}"
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].total_tokens, 16);
    let diagnosis = query::unpriced_diagnosis(&conn, &PriceTable::default()).unwrap();
    assert_eq!(diagnosis.len(), 1, "{diagnosis:?}");
    assert_eq!(diagnosis[0].model, "mystery-grok-real");
    assert_eq!(diagnosis[0].record_count, 1);
    assert_eq!(diagnosis[0].total_tokens, 16);
}
