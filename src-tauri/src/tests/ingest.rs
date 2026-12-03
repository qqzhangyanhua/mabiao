use crate::test_support::*;

#[test]
fn ingest_skips_unchanged_file_on_second_pass() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    let first = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(first.files_parsed, 1);
    assert_eq!(first.files_skipped, 0);
    assert_eq!(first.records_written, 2);
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, 1);
    assert_eq!(second.records_written, 0);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records.iter().map(|r| r.total_tokens).sum::<i64>(), 19113);
}

#[test]
fn ingest_rewrites_changed_file_without_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    let mut changed = fixture("codex.jsonl");
    changed.push('\n');
    std::fs::write(&path, changed).unwrap();
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 1);
    assert_eq!(second.files_skipped, 0);
    assert_eq!(second.records_written, 2);

    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records.iter().map(|r| r.total_tokens).sum::<i64>(), 19113);
}

#[test]
fn ingest_keeps_last_good_records_when_changed_jsonl_has_a_bad_line() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    let broken = format!("{}\n{{not-json", fixture("codex.jsonl"));
    std::fs::write(&path, broken).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.files_parsed, 0);
    assert!(report.partial_success);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].source, "codex");
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records.iter().map(|r| r.total_tokens).sum::<i64>(), 19113);
}

#[test]
fn ingest_keeps_last_good_records_when_valid_jsonl_loses_usage_events() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    let original = fixture("codex.jsonl");
    std::fs::write(&path, &original).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    let partial = original.lines().take(4).collect::<Vec<_>>().join("\n");
    std::fs::write(&path, partial).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        19113
    );
}

#[test]
fn ingest_allows_record_count_drop_when_adapter_version_is_stale() {
    // ADAPTER_VERSION 升级后新适配器可能产出更少记录；条数下降保护只防截断，
    // 不该挡住版本升级触发的合法覆盖，否则会每轮重解析却永远卡在旧 version。
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    // `join(".codex/sessions")` 在 Windows 上会把正斜杠留在路径字符串里，
    // 目录扫描返回的是反斜杠，按字符串对账就会对不上。
    let session_dir = home.join(".codex").join("sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);

    let source_file = path.to_string_lossy().to_string();
    let mut extra = rec(
        "2025-11-18T16:35:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "codex",
        "legacy-extra",
        "legacy-session",
        2,
    );
    extra.source_file = source_file.clone();
    store::insert_records(&conn, &[extra]).unwrap();
    assert_eq!(
        store::record_count_for_file(&conn, &source_file).unwrap(),
        3
    );
    conn.execute(
        "UPDATE ingested_files SET adapter_version = ?1 WHERE path = ?2",
        rusqlite::params![store::ADAPTER_VERSION - 1, source_file],
    )
    .unwrap();

    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);
    assert_eq!(report.files_parsed, 1);
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);
    let cached = store::cached_ingested_files(&conn).unwrap();
    let row = cached
        .iter()
        .find(|row| row.path == source_file)
        .expect("ingested file row");
    assert_eq!(row.adapter_version, store::ADAPTER_VERSION);

    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_skipped, 1);
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_failed, 0);
}

#[test]
fn ingest_keeps_last_good_records_when_changed_file_has_no_usage_records() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    std::fs::write(&path, "{}\n").unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);
}

#[test]
fn source_with_a_failed_file_defers_deleted_file_reconciliation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let first = session_dir.join("one.jsonl");
    let second = session_dir.join("two.jsonl");
    std::fs::write(&first, fixture("codex.jsonl")).unwrap();
    std::fs::write(&second, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 4);

    std::fs::write(&first, "{not-json").unwrap();
    std::fs::remove_file(second).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.records_removed, 0);
    assert_eq!(store::load_all(&conn).unwrap().len(), 4);
}

#[test]
fn ingest_archives_records_after_a_source_file_is_deleted() {
    // ADR 0004：源文件消失（工具自身清理/轮转）不再物理删除历史记录，只归档；
    // 归档记录仍然计入统计，直到用户显式清理。
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    std::fs::remove_file(path).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.records_removed, 0);
    assert_eq!(report.records_archived, 2);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2, "archived records still count in totals");
    assert_eq!(records.iter().map(|r| r.total_tokens).sum::<i64>(), 19113);

    // 幂等：再摄取一次不会重复归档同一批记录。
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.records_archived, 0);
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);

    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    let codex = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "codex")
        .unwrap();
    assert_eq!(codex.archived_record_count, 2);
    assert_eq!(codex.record_count, 2);
}

#[test]
fn ingest_replaces_archived_records_when_the_same_path_reappears() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let path = session_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    std::fs::remove_file(&path).unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);

    // 文件在同一路径重新出现（比如从备份恢复），不应和归档快照重复计数。
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_parsed, 1);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(
        records.len(),
        2,
        "reappearing file replaces its archived snapshot"
    );
    assert!(records.iter().all(|r| r.total_tokens > 0));
}

#[test]
fn purge_archived_permanently_deletes_only_archived_records() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_dir = home.join(".codex/sessions");
    let claude_dir = home.join(".claude/projects/project");
    std::fs::create_dir_all(&codex_dir).unwrap();
    std::fs::create_dir_all(&claude_dir).unwrap();
    let codex_path = codex_dir.join("one.jsonl");
    std::fs::write(&codex_path, fixture("codex.jsonl")).unwrap();
    std::fs::write(claude_dir.join("one.jsonl"), fixture("claude.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    std::fs::remove_file(&codex_path).unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    // 按来源清理：只删 codex 的归档记录，claude 的活跃记录不受影响。
    let removed = store::purge_archived(&conn, Some(Source::Codex)).unwrap();
    assert_eq!(removed, 2);
    let records = store::load_all(&conn).unwrap();
    assert!(records.iter().all(|r| r.source == Source::Claude));

    let removed_again = store::purge_archived(&conn, Some(Source::Codex)).unwrap();
    assert_eq!(removed_again, 0);

    let removed_all = store::purge_archived(&conn, None).unwrap();
    assert_eq!(removed_all, 0, "claude records were never archived");
}

#[test]
fn kimi_sidecar_change_invalidates_unchanged_session_file() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_id = "bd1ab6fc-768d-4cff-b4c4-221a583c3af8";
    let wire = home.join(format!(".kimi/sessions/hash/{session_id}/wire.jsonl"));
    std::fs::create_dir_all(wire.parent().unwrap()).unwrap();
    std::fs::write(&wire, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(
        home.join(".kimi/kimi.json"),
        format!(r#"{{"work_dirs":[{{"last_session_id":"{session_id}","path":"/project/one"}}]}}"#),
    )
    .unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.project == "/project/one"));

    std::fs::write(
        home.join(".kimi/kimi.json"),
        format!(r#"{{"work_dirs":[{{"last_session_id":"{session_id}","path":"/project/two"}}]}}"#),
    )
    .unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_parsed, 1);
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.project == "/project/two"));
}

#[test]
fn invalid_kimi_sidecar_keeps_last_good_project_mapping() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_id = "bd1ab6fc-768d-4cff-b4c4-221a583c3af8";
    let wire = home.join(format!(".kimi/sessions/hash/{session_id}/wire.jsonl"));
    let sidecar = home.join(".kimi/kimi.json");
    std::fs::create_dir_all(wire.parent().unwrap()).unwrap();
    std::fs::write(&wire, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(
        &sidecar,
        format!(r#"{{"work_dirs":[{{"last_session_id":"{session_id}","path":"/project/good"}}]}}"#),
    )
    .unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    std::fs::write(&sidecar, "{not-json").unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.records_archived, 0);
    assert!(
        report.issues.iter().any(|issue| {
            issue.source == "kimi"
                && issue.path.ends_with("kimi.json")
                && issue.message.contains("Kimi 项目映射无效")
        }),
        "派生上下文失败应记为来源级诊断，实际 {:?}",
        report.issues
    );
    assert!(records
        .iter()
        .all(|record| record.project == "/project/good"));
}

#[test]
fn invalid_kimi_sidecar_defers_deleted_file_reconciliation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let first_id = "bd1ab6fc-768d-4cff-b4c4-221a583c3af8";
    let second_id = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    let first = home.join(format!(".kimi/sessions/hash/{first_id}/wire.jsonl"));
    let second = home.join(format!(".kimi/sessions/hash/{second_id}/wire.jsonl"));
    let sidecar = home.join(".kimi/kimi.json");
    std::fs::create_dir_all(first.parent().unwrap()).unwrap();
    std::fs::create_dir_all(second.parent().unwrap()).unwrap();
    std::fs::write(&first, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(&second, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(
        &sidecar,
        format!(r#"{{"work_dirs":[{{"last_session_id":"{first_id}","path":"/project/good"}}]}}"#),
    )
    .unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 4);

    std::fs::write(&sidecar, "{not-json").unwrap();
    std::fs::remove_file(&second).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.records_archived, 0);
    assert_eq!(store::load_all(&conn).unwrap().len(), 4);
}

#[test]
fn invalid_kimi_sidecar_fails_once_per_scan_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let first = home.join(".kimi/sessions/hash/sess-a/wire.jsonl");
    let second = home.join(".kimi/sessions/hash/sess-b/wire.jsonl");
    std::fs::create_dir_all(first.parent().unwrap()).unwrap();
    std::fs::create_dir_all(second.parent().unwrap()).unwrap();
    std::fs::write(&first, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(&second, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(home.join(".kimi/kimi.json"), "{not-json").unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let kimi = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Kimi.as_str())
        .unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(kimi.files_seen, 0);
    assert_eq!(kimi.files_failed, 1);
    assert!(report
        .issues
        .iter()
        .all(|issue| issue.path.ends_with("kimi.json")));
}

#[test]
fn invalid_kimi_sidecar_does_not_abort_other_sources() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_id = "bd1ab6fc-768d-4cff-b4c4-221a583c3af8";
    let wire = home.join(format!(".kimi/sessions/hash/{session_id}/wire.jsonl"));
    std::fs::create_dir_all(wire.parent().unwrap()).unwrap();
    std::fs::write(&wire, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(home.join(".kimi/kimi.json"), "{not-json").unwrap();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_failed, 1);
    assert!(records.iter().any(|record| record.source == Source::Codex));
    assert!(records.iter().all(|record| record.source != Source::Kimi));
}

#[test]
fn grok_summary_model_change_rewrites_cached_records() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let updates = write_grok_session(home, "sess-a", "grok-one");
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.model == "grok-one"));

    std::fs::write(
        updates.parent().unwrap().join("summary.json"),
        r#"{"current_model_id":"grok-two"}"#,
    )
    .unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_parsed, 1);
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.model == "grok-two"));
}

#[test]
fn invalid_grok_summary_keeps_last_good_model_and_skips_current_file() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let updates = write_grok_session(home, "sess-a", "grok-good");
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.model == "grok-good"));

    std::fs::write(updates.parent().unwrap().join("summary.json"), "{not-json").unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();
    let grok = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Grok.as_str())
        .unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(grok.files_failed, 1);
    assert_eq!(grok.files_parsed, 0);
    assert_eq!(report.records_archived, 0);
    assert!(
        report.issues.iter().any(|issue| {
            issue.source == "grok" && issue.message.contains("Grok 模型摘要无效")
        }),
        "摘要失败应记为来源级诊断，实际 {:?}",
        report.issues
    );
    assert!(records.iter().all(|record| record.model == "grok-good"));
}

#[test]
fn invalid_grok_summary_is_diagnosed_on_sidecar_and_not_counted_as_seen() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let updates = write_grok_session(home, "sess-a", "grok-good");
    std::fs::write(updates.parent().unwrap().join("summary.json"), "{not-json").unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let grok = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Grok.as_str())
        .unwrap();

    assert_eq!(grok.files_seen, 0);
    assert_eq!(grok.files_failed, 1);
    assert!(
        report.issues.iter().any(|issue| {
            issue.source == "grok"
                && issue.path.ends_with("summary.json")
                && issue.message.contains("Grok 模型摘要无效")
        }),
        "摘要失败应记在 summary.json 上，实际 {:?}",
        report.issues
    );
}

#[test]
fn invalid_grok_summary_skips_current_file_without_failing_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let bad = write_grok_session(home, "sess-bad", "grok-bad");
    write_grok_session(home, "sess-good", "grok-good");
    std::fs::write(bad.parent().unwrap().join("summary.json"), "{not-json").unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();
    let grok = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Grok.as_str())
        .unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(grok.files_failed, 1);
    assert_eq!(grok.files_seen, 1);
    assert_eq!(grok.files_parsed, 1);
    assert!(records.iter().all(|record| record.source == Source::Grok));
    assert!(records.iter().all(|record| record.model == "grok-good"));
    assert!(records
        .iter()
        .all(|record| record.session_id == "sess-good"));
}

#[test]
fn invalid_grok_summary_defers_deleted_file_reconciliation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let first = write_grok_session(home, "sess-a", "grok-a");
    let second = write_grok_session(home, "sess-b", "grok-b");
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);

    std::fs::write(first.parent().unwrap().join("summary.json"), "{not-json").unwrap();
    std::fs::remove_file(&second).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.records_archived, 0);
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);
}

#[test]
fn invalid_grok_summary_does_not_abort_other_sources() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let updates = write_grok_session(home, "sess-a", "grok-good");
    std::fs::write(updates.parent().unwrap().join("summary.json"), "{not-json").unwrap();
    let session_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_failed, 1);
    assert!(records.iter().any(|record| record.source == Source::Codex));
    assert!(records.iter().all(|record| record.source != Source::Grok));
}

#[test]
fn grok_ingest_ignores_jsonl_that_is_not_updates() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_dir = home.join(".grok/sessions/proj/sess-a");
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(
        session_dir.join("updates.jsonl"),
        fixture("grok-updates.jsonl"),
    )
    .unwrap();
    std::fs::write(
        session_dir.join("other.jsonl"),
        fixture("grok-updates.jsonl"),
    )
    .unwrap();
    std::fs::write(
        home.join(".grok/sessions/orphan.jsonl"),
        fixture("grok-updates.jsonl"),
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();
    let grok = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Grok.as_str())
        .unwrap();

    assert_eq!(grok.files_seen, 1);
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .all(|record| record.source_file.ends_with("updates.jsonl")));
}

#[test]
fn grok_record_count_drop_is_not_treated_as_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let updates = home.join(".grok/sessions/proj/sess-a/updates.jsonl");
    std::fs::create_dir_all(updates.parent().unwrap()).unwrap();
    std::fs::write(&updates, fixture("grok-updates.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);

    let partial = fixture("grok-updates.jsonl")
        .lines()
        .take(3)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&updates, partial).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_failed, 0);
    assert_eq!(report.files_parsed, 1);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].total_tokens, 26857);
}

fn write_grok_session(home: &std::path::Path, session: &str, model: &str) -> PathBuf {
    let updates = home.join(format!(".grok/sessions/proj/{session}/updates.jsonl"));
    std::fs::create_dir_all(updates.parent().unwrap()).unwrap();
    // 不带 modelUsage / modelId，消耗记录的模型名只能来自 summary.json。
    std::fs::write(
        &updates,
        r#"{"timestamp":1785938172913,"method":"_x.ai/session/update","params":{"update":{"sessionUpdate":"turn_completed","prompt_id":"p1","usage":{"inputTokens":10,"outputTokens":2,"totalTokens":12}}}}
"#,
    )
    .unwrap();
    std::fs::write(
        updates.parent().unwrap().join("summary.json"),
        format!(r#"{{"current_model_id":"{model}"}}"#),
    )
    .unwrap();
    updates
}

#[test]
fn kimi_ingest_ignores_jsonl_that_is_not_wire() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session_id = "bd1ab6fc-768d-4cff-b4c4-221a583c3af8";
    let session_dir = home.join(format!(".kimi/sessions/hash/{session_id}"));
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("wire.jsonl"), fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(session_dir.join("other.jsonl"), fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(
        home.join(".kimi/sessions/orphan.jsonl"),
        fixture("kimi-wire.jsonl"),
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let records = store::load_all(&conn).unwrap();
    let kimi = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Kimi.as_str())
        .unwrap();

    assert_eq!(kimi.files_seen, 1);
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .all(|record| record.source_file.ends_with("wire.jsonl")));
}

#[test]
fn rebuilding_one_source_keeps_other_sources_and_reparses_target() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_dir = home.join(".codex/sessions");
    let claude_dir = home.join(".claude/projects/project");
    std::fs::create_dir_all(&codex_dir).unwrap();
    std::fs::create_dir_all(&claude_dir).unwrap();
    std::fs::write(codex_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();
    std::fs::write(claude_dir.join("one.jsonl"), fixture("claude.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    let report = ingest::rebuild_cache(&conn, home, Some(Source::Codex)).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_parsed, 1);
    assert!(records.iter().any(|record| record.source == Source::Codex));
    assert!(records.iter().any(|record| record.source == Source::Claude));
}

#[test]
fn rebuild_keeps_last_good_records_when_target_file_is_broken() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&codex_dir).unwrap();
    let path = codex_dir.join("one.jsonl");
    std::fs::write(&path, fixture("codex.jsonl")).unwrap();
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    std::fs::write(&path, "{not-json").unwrap();

    let report = ingest::rebuild_cache(&conn, home, Some(Source::Codex)).unwrap();
    let records = store::load_all(&conn).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(records.len(), 2);
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        19113
    );
}

#[test]
fn rebuilding_all_removes_unknown_source_records() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let conn = store::open_memory().unwrap();
    conn.execute_batch(
        r#"
        INSERT INTO usage_records (
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens, native_cost
        ) VALUES ('2026-01-01T00:00:00Z', 'future-source', '', '', '', 's', '/future', 1, 0, 0, 0, 0, 1, NULL);
        INSERT INTO ingested_files(path, mtime_ms, size, source, fingerprint, adapter_version)
        VALUES('/future', 1, 1, 'future-source', '', 1);
        "#,
    )
    .unwrap();
    assert!(store::load_all(&conn).is_err());

    let report = ingest::rebuild_cache(&conn, home, None).unwrap();

    assert_eq!(report.records_removed, 1);
    assert!(store::load_all(&conn).unwrap().is_empty());
}

#[test]
fn remove_unknown_sources_keeps_every_registered_source() {
    let conn = store::open_memory().unwrap();
    for source in Source::ALL {
        conn.execute(
            r#"
            INSERT INTO usage_records (
                occurred_at, source, model, provider, project, session_id, source_file,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                reasoning_tokens, total_tokens, native_cost
            ) VALUES ('2026-01-01T00:00:00Z', ?1, '', '', '', ?1, ?2, 1, 0, 0, 0, 0, 1, NULL)
            "#,
            rusqlite::params![source.as_str(), format!("/{}.jsonl", source.as_str())],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO ingested_files(path, mtime_ms, size, source, fingerprint, adapter_version)
            VALUES(?1, 1, 1, ?2, '', 1)
            "#,
            rusqlite::params![format!("/{}.jsonl", source.as_str()), source.as_str()],
        )
        .unwrap();
    }

    let removed = store::remove_unknown_sources(&conn).unwrap();
    assert_eq!(removed, 0);

    for source in Source::ALL {
        let (cached_files, record_count, _, _) = store::source_cache_stats(&conn, source).unwrap();
        assert_eq!(
            cached_files,
            1,
            "{} cached files were wiped",
            source.as_str()
        );
        assert_eq!(record_count, 1, "{} records were wiped", source.as_str());
    }
}

#[test]
fn source_diagnostics_explain_detection_cache_and_usage_coverage() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&codex_dir).unwrap();
    std::fs::write(codex_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();
    // 根目录在、适配器钩子不认：诊断不得把 kimi 标成已检测。
    std::fs::create_dir_all(home.join(".kimi")).unwrap();
    // 原生 Cursor 目录不是消耗记录扫描根：诊断不得把 cursor_agent 标成已检测。
    std::fs::create_dir_all(home.join(".cursor/chats")).unwrap();
    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();

    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    assert_eq!(diagnostics.len(), Source::ALL.len());
    for source in Source::ALL {
        let diagnostic = diagnostics
            .iter()
            .find(|row| row.source == source.as_str())
            .unwrap_or_else(|| panic!("{} missing from diagnostics", source.as_str()));
        let ingest_row = report
            .sources
            .iter()
            .find(|row| row.source == source.as_str())
            .unwrap_or_else(|| panic!("{} missing from ingest report", source.as_str()));
        assert_eq!(
            diagnostic.detected,
            ingest_row.detected,
            "{} diagnostics.detected must equal ingest report.detected",
            source.as_str()
        );
    }
    let codex = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "codex")
        .unwrap();
    let qwen = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "qwen")
        .unwrap();

    assert!(codex.detected);
    assert_eq!(codex.cached_files, 1);
    assert_eq!(codex.record_count, 2);
    assert_eq!(codex.total_tokens, 19113);
    assert_eq!(codex.coverage, "轮级 Token");
    assert!(!qwen.detected);
    assert_eq!(qwen.coverage, "轮级 Token");
    let kimi = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "kimi")
        .unwrap();
    assert_eq!(kimi.coverage, "轮级 Token");
    assert!(
        !kimi.detected,
        "kimi root without sessions/ must not count as detected"
    );
    assert!(
        kimi.root_path.contains(".kimi"),
        "kimi path text stays the display root: {}",
        kimi.root_path
    );
    let grok = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "grok")
        .unwrap();
    assert_eq!(grok.coverage, "轮级 Token");
    let opencode = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "opencode")
        .unwrap();
    assert_eq!(opencode.coverage, "轮级 Token");

    let cursor_agent = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "cursor_agent")
        .unwrap();
    assert!(
        !cursor_agent.detected,
        "native Cursor dirs must not count as a usage scan root"
    );
    assert_eq!(
        cursor_agent.root_path,
        format!(
            "{}, {}",
            home.join(".cursor/chats").display(),
            home.join(".cursor/projects").display()
        )
    );
    assert_eq!(
        cursor_agent.coverage,
        "会话与 IDE 共用本机目录；token 仅包装落盘"
    );
}

#[test]
fn cursor_agent_diagnostics_detect_usage_scan_root_not_shared_cursor_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::create_dir_all(home.join(".cursor/chats")).unwrap();
    let conn = store::open_memory().unwrap();

    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    let cursor_agent = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "cursor_agent")
        .unwrap();
    assert!(
        !cursor_agent.detected,
        "native Cursor dirs are display-only; usage scan root is absent"
    );
    assert!(cursor_agent.root_path.contains(".cursor/chats"));
    assert!(cursor_agent.root_path.contains(".cursor/projects"));
    assert!(
        !cursor_agent.root_path.contains(".cursor-agent-usage"),
        "usage capture dir is optional and must not be advertised when absent"
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&ingest::PathOverrides::new(), home, Source::CursorAgent),
        vec![home.join(".cursor-agent-usage")],
    );

    std::fs::create_dir_all(home.join(".cursor-agent-usage")).unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    let cursor_agent = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "cursor_agent")
        .unwrap();
    let ingest_row = report
        .sources
        .iter()
        .find(|row| row.source == "cursor_agent")
        .unwrap();
    assert!(cursor_agent.detected);
    assert_eq!(cursor_agent.detected, ingest_row.detected);
    assert_eq!(
        cursor_agent.root_path,
        format!(
            "{}, {}, {}",
            home.join(".cursor/chats").display(),
            home.join(".cursor/projects").display(),
            home.join(".cursor-agent-usage").display()
        )
    );
}

#[test]
fn kimi_diagnostics_ignore_root_without_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::create_dir_all(home.join(".kimi")).unwrap();
    let conn = store::open_memory().unwrap();

    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    let kimi = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "kimi")
        .unwrap();
    assert!(
        !kimi.detected,
        "kimi root without sessions/ is not a usage scan root"
    );
    assert!(
        kimi.root_path.contains(".kimi"),
        "path text still shows the display root: {}",
        kimi.root_path
    );

    let custom = home.join("elsewhere-kimi");
    std::fs::create_dir_all(custom.join("sessions")).unwrap();
    let overrides = ingest::PathOverrides::from([("KIMI_DATA_DIR", vec![custom])]);
    let report = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    let diagnostics = ingest::source_diagnostics_with(&conn, home, &overrides).unwrap();
    let kimi = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.source == "kimi")
        .unwrap();
    let ingest_row = report
        .sources
        .iter()
        .find(|row| row.source == "kimi")
        .unwrap();
    assert!(kimi.detected);
    assert_eq!(kimi.detected, ingest_row.detected);
    assert!(
        kimi.root_path.contains("elsewhere-kimi"),
        "override must be what detection and path text both see: {}",
        kimi.root_path
    );
}

#[test]
fn rebuild_cursor_agent_cache_refreshes_local_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed_cursor_transcript(
        home,
        "Users-test-project",
        "sess-1",
        &fixture("cursor-session-transcript.jsonl"),
    );
    let conn = store::open_memory().unwrap();
    ingest::rebuild_cache(&conn, home, Some(Source::CursorAgent)).unwrap();
    let summary = crate::cursor_session::load_summary(&conn).unwrap();
    assert_eq!(summary.session_count, 1);
}

#[test]
fn cursor_agent_conversation_index_uses_projects_dir_not_usage_override() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed_cursor_transcript(
        home,
        "Users-test-project",
        "sess-1",
        &fixture("cursor-session-transcript.jsonl"),
    );
    let usage_dir = home.join("elsewhere-usage");
    std::fs::create_dir_all(&usage_dir).unwrap();
    let overrides = ingest::PathOverrides::from([("CURSOR_AGENT_USAGE_DIR", vec![usage_dir])]);
    let conn = store::open_memory().unwrap();
    ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    let page =
        crate::conversation::sessions_page(&conn, &crate::domain::ConversationQuery::default())
            .unwrap();
    assert!(
        page.rows
            .iter()
            .any(|row| row.source == Source::CursorAgent.as_str() && row.session_id == "sess-1"),
        "对话目录必须读 ~/.cursor/projects，不能被 token 包装目录覆盖带走：{:?}",
        page.rows
            .iter()
            .map(|row| (row.source.as_str(), row.session_id.as_str()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn claude_ingest_reads_desktop_cowork_nested_projects() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session = home.join(
        ".config/Claude/local-agent-mode-sessions/acct/org/local_cowork/.claude/projects/-workspace-app/session.jsonl",
    );
    std::fs::create_dir_all(session.parent().unwrap()).unwrap();
    std::fs::write(&session, fixture("claude.jsonl")).unwrap();

    let conn = store::open_memory().unwrap();
    let report =
        ingest::ingest_all_with_overrides(&conn, home, &ingest::PathOverrides::new()).unwrap();
    let claude = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Claude.as_str())
        .expect("claude ingest report");
    assert!(claude.detected, "{claude:?}");
    assert_eq!(claude.files_seen, 1);
    assert_eq!(claude.files_parsed, 1);
    assert_eq!(claude.records_written, 2);

    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.source == Source::Claude));
    assert!(records
        .iter()
        .all(|record| record.source_file.contains("local_cowork")));
}

#[test]
fn source_scan_dirs_default_to_home_relative_paths() {
    let home = std::path::Path::new("/home/example");
    let overrides = ingest::PathOverrides::new();

    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Codex),
        vec![
            home.join(".codex/sessions"),
            home.join(".codex/archived_sessions"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Kimi),
        vec![home.join(".kimi"), home.join(".kimi-code")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Grok),
        vec![home.join(".grok/sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Opencode),
        vec![home.join(".local/share/opencode/opencode.db")],
    );
    // Claude Code 有的安装方式写到 XDG 目录而不是 ~/.claude，默认两个都扫。
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Claude),
        vec![
            home.join(".claude/projects"),
            home.join(".config/claude/projects"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Copilot),
        vec![home.join(".copilot/session-state")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Omp),
        vec![home.join(".omp/agent/sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Hermes),
        vec![home.join(".hermes")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Agy),
        vec![
            home.join(".gemini/antigravity-cli/conversations"),
            home.join(".gemini/antigravity-ide/conversations"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Qoder),
        vec![home.join(".qoder/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::QoderCn),
        vec![home.join(".qoder-cn/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Cline),
        vec![home.join(".cline/data/sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::WorkBuddy),
        vec![
            home.join(".workbuddy/projects"),
            home.join(".workbuddy-ai/projects"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Zcode),
        vec![home.join(".zcode/cli/db/db.sqlite")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Alma),
        vec![
            home.join(".config/alma"),
            home.join("Library/Application Support/alma"),
            home.join("AppData/Roaming/alma"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::CodeBuddy),
        vec![home.join(".codebuddy/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Trae),
        vec![
            home.join(".trae/cli/sessions"),
            home.join(".trae/cli/archived_sessions"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::CodeBuddyIde),
        vec![
            home.join(".config/CodeBuddyExtension/Data"),
            home.join("Library/Application Support/CodeBuddyExtension/Data"),
            home.join("AppData/Roaming/CodeBuddyExtension/Data"),
            home.join("AppData/Local/CodeBuddyExtension/Data"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Goose),
        vec![
            home.join(".local/share/goose/sessions"),
            home.join("Library/Application Support/goose/sessions"),
            home.join("Library/Application Support/Block/goose/sessions"),
            home.join(".local/share/Block/goose/sessions"),
            home.join("AppData/Roaming/Block/goose/data/sessions"),
        ],
    );
    let roo_dirs = ingest::source_scan_dirs_with(&overrides, home, Source::Roo);
    assert!(roo_dirs
        .contains(&home.join(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks")));
    let kilo_dirs = ingest::source_scan_dirs_with(&overrides, home, Source::Kilo);
    assert!(
        kilo_dirs.contains(&home.join(".config/Code/User/globalStorage/kilocode.kilo-code/tasks"))
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Amp),
        vec![
            home.join(".local/share/amp/threads"),
            home.join("Library/Application Support/amp/threads"),
            home.join("AppData/Roaming/amp/threads"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Zed),
        vec![
            home.join(".local/share/zed/threads"),
            home.join("Library/Application Support/Zed/threads"),
            home.join("AppData/Local/Zed/threads"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Cherry),
        vec![
            home.join(".config/CherryStudio"),
            home.join("Library/Application Support/CherryStudio"),
            home.join("AppData/Roaming/CherryStudio"),
            home.join(".config/Cherry Studio"),
            home.join("Library/Application Support/Cherry Studio"),
            home.join("AppData/Roaming/Cherry Studio"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::OpenClaw),
        vec![home.join(".openclaw/agents"), home.join(".clawdbot/agents"),],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Crush),
        vec![
            home.join(".local/share/crush"),
            home.join("AppData/Local/crush"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Aider),
        vec![home.join(".aider")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Warp),
        vec![
            home.join(".local/state/warp-terminal"),
            home.join("Library/Group Containers/2BBY89MBSN.dev.warp/Library/Application Support/dev.warp.Warp-Stable"),
            home.join("Library/Group Containers/2BBY89MBSN.dev.warp/Library/Application Support/dev.warp.Warp-Preview"),
            home.join("AppData/Local/warp/Warp/data"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Windsurf),
        vec![
            home.join(".config/Devin/User/acp-events"),
            home.join("Library/Application Support/Devin/User/acp-events"),
            home.join("AppData/Roaming/Devin/User/acp-events"),
            home.join(".config/Windsurf/User/acp-events"),
            home.join("Library/Application Support/Windsurf/User/acp-events"),
            home.join("AppData/Roaming/Windsurf/User/acp-events"),
        ],
    );
}

#[test]
fn source_scan_dirs_env_override_replaces_defaults_with_same_leaf_join_rule() {
    let home = std::path::Path::new("/home/example");
    let overrides = ingest::PathOverrides::from([
        ("CODEX_HOME", vec![PathBuf::from("/custom/codex")]),
        ("KIMI_DATA_DIR", vec![PathBuf::from("/custom/kimi")]),
        (
            "CLAUDE_CONFIG_DIR",
            vec![
                PathBuf::from("/custom/claude-a"),
                PathBuf::from("/custom/claude-b"),
            ],
        ),
        ("GROK_HOME", vec![PathBuf::from("/custom/grok")]),
        ("OPENCODE_DATA_DIR", vec![PathBuf::from("/custom/opencode")]),
        ("HERMES_HOME", vec![PathBuf::from("/custom/hermes")]),
        (
            "AGY_DATA_DIR",
            vec![
                PathBuf::from("/custom/agy-a"),
                PathBuf::from("/custom/agy-b"),
            ],
        ),
        ("QODER_CONFIG_DIR", vec![PathBuf::from("/custom/qoder")]),
        (
            "QODERCN_CONFIG_DIR",
            vec![PathBuf::from("/custom/qoder-cn")],
        ),
        (
            "CLINE_SESSION_DATA_DIR",
            vec![PathBuf::from("/custom/cline-sessions")],
        ),
        (
            "WORKBUDDY_CONFIG_DIR",
            vec![PathBuf::from("/custom/workbuddy")],
        ),
        ("ZCODE_HOME", vec![PathBuf::from("/custom/zcode")]),
        ("ALMA_HOME", vec![PathBuf::from("/custom/alma")]),
        ("CODEBUDDY_DIR", vec![PathBuf::from("/custom/codebuddy")]),
        (
            "CODEBUDDY_IDE_DIR",
            vec![PathBuf::from("/custom/codebuddy-ide")],
        ),
        ("TRAE_HOME", vec![PathBuf::from("/custom/trae")]),
        ("GOOSE_PATH_ROOT", vec![PathBuf::from("/custom/goose")]),
        ("ROO_TASKS_DIR", vec![PathBuf::from("/custom/roo-tasks")]),
        ("KILO_TASKS_DIR", vec![PathBuf::from("/custom/kilo-tasks")]),
        ("AMP_DATA_DIR", vec![PathBuf::from("/custom/amp")]),
        ("ZED_DATA_DIR", vec![PathBuf::from("/custom/zed")]),
        (
            "CHERRY_STUDIO_DATA_DIR",
            vec![PathBuf::from("/custom/cherry")],
        ),
        (
            "OPENCLAW_STATE_DIR",
            vec![PathBuf::from("/custom/openclaw")],
        ),
        ("CRUSH_GLOBAL_DATA", vec![PathBuf::from("/custom/crush")]),
        ("AIDER_ANALYTICS_LOG", vec![PathBuf::from("/custom/aider")]),
        ("WARP_HOME", vec![PathBuf::from("/custom/warp")]),
        ("WINDSURF_ACP_HOME", vec![PathBuf::from("/custom/windsurf")]),
    ]);

    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Codex),
        vec![
            PathBuf::from("/custom/codex/sessions"),
            PathBuf::from("/custom/codex/archived_sessions"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Kimi),
        vec![PathBuf::from("/custom/kimi")],
    );
    // 覆盖后不再回退到默认的 XDG 双路径，只扫用户显式给出的目录。
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Claude),
        vec![
            PathBuf::from("/custom/claude-a/projects"),
            PathBuf::from("/custom/claude-b/projects"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Grok),
        vec![PathBuf::from("/custom/grok/sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Opencode),
        vec![PathBuf::from("/custom/opencode/opencode.db")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Hermes),
        vec![PathBuf::from("/custom/hermes")],
    );
    // 覆盖后不再回退到默认的 CLI/IDE 双路径，只扫用户显式给出的目录。
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Agy),
        vec![
            PathBuf::from("/custom/agy-a/conversations"),
            PathBuf::from("/custom/agy-b/conversations"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Qoder),
        vec![PathBuf::from("/custom/qoder/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::QoderCn),
        vec![PathBuf::from("/custom/qoder-cn/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Cline),
        vec![PathBuf::from("/custom/cline-sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::WorkBuddy),
        vec![PathBuf::from("/custom/workbuddy/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Zcode),
        vec![PathBuf::from("/custom/zcode/cli/db/db.sqlite")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Alma),
        vec![PathBuf::from("/custom/alma")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::CodeBuddy),
        vec![PathBuf::from("/custom/codebuddy/projects")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::CodeBuddyIde),
        vec![PathBuf::from("/custom/codebuddy-ide")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Trae),
        vec![
            PathBuf::from("/custom/trae/cli/sessions"),
            PathBuf::from("/custom/trae/cli/archived_sessions"),
        ],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Goose),
        vec![PathBuf::from("/custom/goose/data/sessions")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Roo),
        vec![PathBuf::from("/custom/roo-tasks")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Kilo),
        vec![PathBuf::from("/custom/kilo-tasks")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Amp),
        vec![PathBuf::from("/custom/amp/threads")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Zed),
        vec![PathBuf::from("/custom/zed/threads")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Cherry),
        vec![PathBuf::from("/custom/cherry")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::OpenClaw),
        vec![PathBuf::from("/custom/openclaw/agents")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Crush),
        vec![PathBuf::from("/custom/crush")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Aider),
        vec![PathBuf::from("/custom/aider")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Warp),
        vec![PathBuf::from("/custom/warp")],
    );
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Windsurf),
        vec![PathBuf::from("/custom/windsurf")],
    );
    // 未覆盖的 Source 仍然用默认路径。
    assert_eq!(
        ingest::source_scan_dirs_with(&overrides, home, Source::Pi),
        vec![home.join(".pi/agent/sessions")],
    );
}

#[test]
fn opencode_scan_uses_xdg_data_home_and_opencode_db() {
    let home = std::path::Path::new("/home/example");
    let xdg = crate::scan_paths::ScanEnv::new(home)
        .with_xdg_data_home("/xdg")
        .with_opencode_db("sessions.db");
    assert_eq!(
        xdg.usage_scan_dirs(Source::Opencode),
        vec![PathBuf::from("/xdg/opencode/sessions.db")],
    );

    // Windows 上以 `/` 开头的路径 `is_absolute()` 为 false，但 `join` 仍会把它当成根路径。
    // 用本机绝对路径才能测到「库文件还不存在 → 回退到数据目录的 opencode.db」。
    let missing_dir = tempfile::tempdir().unwrap();
    let missing_db = missing_dir.path().join("custom.db");
    assert!(missing_db.is_absolute());
    assert!(!missing_db.exists());
    let missing_absolute = crate::scan_paths::ScanEnv::new(home).with_opencode_db(&missing_db);
    assert_eq!(
        missing_absolute.usage_scan_dirs(Source::Opencode),
        vec![home.join(".local/share/opencode/opencode.db")],
    );

    let settings = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("OPENCODE_DATA_DIR", vec![PathBuf::from("/custom/opencode")])
        .with_xdg_data_home("/xdg")
        .with_opencode_db("custom.db");
    assert_eq!(
        settings.usage_scan_dirs(Source::Opencode),
        vec![PathBuf::from("/custom/opencode/custom.db")],
    );
}

#[test]
fn ingest_scans_multiple_overridden_directories_for_one_source() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    // 默认路径 home/.codex/sessions 放一份数据，用来验证覆盖后它不会再被扫到。
    let default_sessions = home.join(".codex/sessions");
    std::fs::create_dir_all(&default_sessions).unwrap();
    std::fs::write(
        default_sessions.join("ignored.jsonl"),
        fixture("codex.jsonl"),
    )
    .unwrap();

    // CODEX_HOME 覆盖为两个自定义根目录（逗号分隔多个），两个都要按同样的
    // sessions 与 archived_sessions 规则拼接。这里只放了 sessions，缺的目录不加文件。
    let root_a = home.join("codex-root-a");
    let root_b = home.join("codex-root-b");
    std::fs::create_dir_all(root_a.join("sessions")).unwrap();
    std::fs::create_dir_all(root_b.join("sessions")).unwrap();
    std::fs::write(root_a.join("sessions/a.jsonl"), fixture("codex.jsonl")).unwrap();
    std::fs::write(root_b.join("sessions/b.jsonl"), fixture("codex.jsonl")).unwrap();

    let overrides =
        ingest::PathOverrides::from([("CODEX_HOME", vec![root_a.clone(), root_b.clone()])]);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();

    assert_eq!(report.files_parsed, 2);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 4);
    assert!(records.iter().all(|r| r.source == Source::Codex));
    assert!(records
        .iter()
        .all(|r| !r.source_file.contains("ignored.jsonl")));

    // 删掉其中一个根目录下的文件，reconcile 应该只处理那一份，另一份不受影响——
    // 说明多目录是合并到同一次对账里的，而不是互相独立、互不感知。
    // 按 ADR 0004，消失的文件只归档、不物理删除，归档记录仍计入统计。
    std::fs::remove_file(root_a.join("sessions/a.jsonl")).unwrap();
    let second = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    assert_eq!(second.records_removed, 0);
    assert_eq!(second.records_archived, 2);
    assert_eq!(
        store::load_all(&conn).unwrap().len(),
        4,
        "archived records still count in totals"
    );

    // 被归档的正好是 root_a 那一份：显式清理归档记录后，剩下的应当只有 root_b 的记录。
    assert_eq!(
        store::purge_archived(&conn, Some(Source::Codex)).unwrap(),
        2
    );
    let remaining = store::load_all(&conn).unwrap();
    assert_eq!(remaining.len(), 2);
    assert!(remaining
        .iter()
        .all(|r| r.source_file.contains("codex-root-b")));
}

#[test]
fn overview_matches_source_model_project_and_session_rollups() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let records = store::load_all(&conn).unwrap();
    assert_rollups_match_overview(&records, &Filter::default());

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::overview(&records, &from_aug2, &PriceTable::default());
    assert_eq!(filtered.total_tokens, 350);
    assert_rollups_match_overview(&records, &from_aug2);
}

#[test]
fn write_all_source_fixtures_covers_every_registered_source() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);
    let overrides = ingest::PathOverrides::new();

    assert_eq!(Source::ALL.len(), 39);
    let opencode_fixture = fixture("opencode.json");
    assert!(
        !opencode_fixture.contains("zhangyanhua") && !opencode_fixture.contains("/Users/"),
        "OpenCode 夹具必须脱敏，不能含真实用户路径"
    );
    let cursor_agent_written = std::fs::read_dir(home.join(".cursor-agent-usage"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .find(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("jsonl"))
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .expect("Cursor Agent jsonl written");
    assert!(
        !cursor_agent_written.contains("zhangyanhua") && !cursor_agent_written.contains("/Users/"),
        "Cursor Agent 夹具必须脱敏，不能含真实用户路径"
    );
    for source in Source::ALL {
        let dirs = ingest::source_scan_dirs_with(&overrides, home, source);
        assert!(
            dirs.iter().any(|path| path.exists()),
            "{} 扫描路径在铺满夹具后不存在：{dirs:?}",
            source.as_str()
        );
    }

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    assert_eq!(report.sources.len(), Source::ALL.len());
    for source in Source::ALL {
        let entry = report
            .sources
            .iter()
            .find(|entry| entry.source == source.as_str())
            .expect("ingest report has every registered source");
        assert!(
            entry.detected,
            "{} 铺满夹具后的摄取报告未标记 detected",
            source.as_str()
        );
        assert!(
            entry.files_seen >= 1,
            "{} 铺满夹具后的摄取报告 files_seen=0",
            source.as_str()
        );
    }
}

#[test]
fn ingest_all_fixtures_is_stable_on_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);
    let conn = store::open_memory().unwrap();
    let overrides = ingest::PathOverrides::new();
    let first = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    let stored = store::load_all(&conn).unwrap();

    // 旧夹具覆盖 10 个来源时的常量；差值必须能归因到新增来源。
    const PREV_FILES: u64 = 10;
    const PREV_RECORDS: usize = 17;
    const PREV_TOKENS: i64 = 605147;
    const QWEN_CHAT_FILES: u64 = 1;
    const QWEN_CHAT_RECORDS: usize = 2;
    const QWEN_CHAT_TOKENS: i64 = 240;
    const OPENCODE_FILES: u64 = 1;
    const OPENCODE_RECORDS: usize = 1;
    const OPENCODE_TOKENS: i64 = 20;
    const CURSOR_AGENT_FILES: u64 = 1;
    const CURSOR_AGENT_RECORDS: usize = 2;
    const CURSOR_AGENT_TOKENS: i64 = 19886;
    const OMP_FILES: u64 = 1;
    const OMP_RECORDS: usize = 2;
    const OMP_TOKENS: i64 = 199;
    const HERMES_FILES: u64 = 1;
    const HERMES_RECORDS: usize = 3;
    const HERMES_TOKENS: i64 = 232;
    const AGY_FILES: u64 = 1;
    const AGY_RECORDS: usize = 0;
    const AGY_TOKENS: i64 = 0;
    const QODER_FILES: u64 = 1;
    const QODER_RECORDS: usize = 2;
    const QODER_TOKENS: i64 = 703;
    const QODER_CN_FILES: u64 = 1;
    const QODER_CN_RECORDS: usize = 2;
    const QODER_CN_TOKENS: i64 = 489;
    const CLINE_FILES: u64 = 1;
    const CLINE_RECORDS: usize = 2;
    const CLINE_TOKENS: i64 = 265;
    const WORKBUDDY_FILES: u64 = 1;
    const WORKBUDDY_RECORDS: usize = 2;
    const WORKBUDDY_TOKENS: i64 = 12167;
    const ZCODE_FILES: u64 = 1;
    const ZCODE_RECORDS: usize = 2;
    const ZCODE_TOKENS: i64 = 1540;
    const ALMA_FILES: u64 = 1;
    const ALMA_RECORDS: usize = 2;
    const ALMA_TOKENS: i64 = 1570;
    const CODEBUDDY_FILES: u64 = 1;
    const CODEBUDDY_RECORDS: usize = 2;
    const CODEBUDDY_TOKENS: i64 = 6650;
    const TRAE_FILES: u64 = 1;
    const TRAE_RECORDS: usize = 2;
    const TRAE_TOKENS: i64 = 19113;
    const GOOSE_FILES: u64 = 1;
    const GOOSE_RECORDS: usize = 1;
    const GOOSE_TOKENS: i64 = 1200;
    const ROO_FILES: u64 = 1;
    const ROO_RECORDS: usize = 2;
    const ROO_TOKENS: i64 = 1820;
    const KILO_FILES: u64 = 1;
    const KILO_RECORDS: usize = 2;
    const KILO_TOKENS: i64 = 1820;
    const AMP_FILES: u64 = 1;
    const AMP_RECORDS: usize = 2;
    const AMP_TOKENS: i64 = 865;
    const ZED_FILES: u64 = 1;
    const ZED_RECORDS: usize = 2;
    const CHERRY_FILES: u64 = 1;
    const CHERRY_RECORDS: usize = 2;
    const OPENCLAW_FILES: u64 = 1;
    const OPENCLAW_RECORDS: usize = 2;
    const OPENCLAW_TOKENS: i64 = 195;
    const CODEBUDDY_IDE_FILES: u64 = 1;
    const CODEBUDDY_IDE_RECORDS: usize = 1;
    const CODEBUDDY_IDE_TOKENS: i64 = 290;
    const CRUSH_FILES: u64 = 1;
    const CRUSH_RECORDS: usize = 1;
    const CRUSH_TOKENS: i64 = 250;
    const AIDER_FILES: u64 = 1;
    const AIDER_RECORDS: usize = 1;
    const AIDER_TOKENS: i64 = 250;
    const WARP_FILES: u64 = 1;
    const WARP_RECORDS: usize = 1;
    const WARP_TOKENS: i64 = 250;
    const WINDSURF_FILES: u64 = 1;
    const WINDSURF_RECORDS: usize = 1;
    const WINDSURF_TOKENS: i64 = 470;
    const CLINE_IDE_FILES: u64 = 1;
    const CLINE_IDE_RECORDS: usize = 2;
    const CLINE_IDE_TOKENS: i64 = 1820;
    const CONTINUE_FILES: u64 = 1;
    const CONTINUE_RECORDS: usize = 2;
    const CONTINUE_TOKENS: i64 = 1060;
    const COPILOT_CHAT_FILES: u64 = 1;
    const COPILOT_CHAT_RECORDS: usize = 3;
    const COPILOT_CHAT_TOKENS: i64 = 1185;
    const KIRO_FILES: u64 = 1;
    const KIRO_RECORDS: usize = 2;
    const KIRO_TOKENS: i64 = 735;

    let opencode = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Opencode.as_str())
        .unwrap();
    let cursor_agent = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::CursorAgent.as_str())
        .unwrap();
    let omp = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Omp.as_str())
        .unwrap();
    let hermes = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Hermes.as_str())
        .unwrap();
    let agy = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Agy.as_str())
        .unwrap();
    let qoder = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Qoder.as_str())
        .unwrap();
    let qoder_cn = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::QoderCn.as_str())
        .unwrap();
    let cline = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Cline.as_str())
        .unwrap();
    let workbuddy = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::WorkBuddy.as_str())
        .unwrap();
    let zcode = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Zcode.as_str())
        .unwrap();
    let alma = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Alma.as_str())
        .unwrap();
    let codebuddy = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::CodeBuddy.as_str())
        .unwrap();
    let trae = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Trae.as_str())
        .unwrap();
    let goose = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Goose.as_str())
        .unwrap();
    let roo = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Roo.as_str())
        .unwrap();
    let kilo = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Kilo.as_str())
        .unwrap();
    let amp = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Amp.as_str())
        .unwrap();
    let zed = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Zed.as_str())
        .unwrap();
    let cherry = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Cherry.as_str())
        .unwrap();
    let openclaw = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::OpenClaw.as_str())
        .unwrap();
    let codebuddy_ide = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::CodeBuddyIde.as_str())
        .unwrap();
    let crush = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Crush.as_str())
        .unwrap();
    let aider = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Aider.as_str())
        .unwrap();
    let warp = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Warp.as_str())
        .unwrap();
    let windsurf = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Windsurf.as_str())
        .unwrap();
    let cline_ide = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::ClineIde.as_str())
        .unwrap();
    let continue_dev = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::ContinueDev.as_str())
        .unwrap();
    let copilot_chat = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::CopilotChat.as_str())
        .unwrap();
    let kiro = first
        .sources
        .iter()
        .find(|entry| entry.source == Source::Kiro.as_str())
        .unwrap();
    assert_eq!(opencode.files_parsed, OPENCODE_FILES);
    assert_eq!(opencode.records_written, OPENCODE_RECORDS as u64);
    assert_eq!(cursor_agent.files_parsed, CURSOR_AGENT_FILES);
    assert_eq!(cursor_agent.records_written, CURSOR_AGENT_RECORDS as u64);
    assert_eq!(omp.files_parsed, OMP_FILES);
    assert_eq!(omp.records_written, OMP_RECORDS as u64);
    assert_eq!(hermes.files_parsed, HERMES_FILES);
    assert_eq!(hermes.records_written, HERMES_RECORDS as u64);
    assert_eq!(agy.files_parsed, AGY_FILES);
    assert_eq!(agy.records_written, AGY_RECORDS as u64);
    assert_eq!(qoder.files_parsed, QODER_FILES);
    assert_eq!(qoder.records_written, QODER_RECORDS as u64);
    assert_eq!(qoder_cn.files_parsed, QODER_CN_FILES);
    assert_eq!(qoder_cn.records_written, QODER_CN_RECORDS as u64);
    assert_eq!(cline.files_parsed, CLINE_FILES);
    assert_eq!(cline.records_written, CLINE_RECORDS as u64);
    assert_eq!(workbuddy.files_parsed, WORKBUDDY_FILES);
    assert_eq!(workbuddy.records_written, WORKBUDDY_RECORDS as u64);
    assert_eq!(zcode.files_parsed, ZCODE_FILES);
    assert_eq!(zcode.records_written, ZCODE_RECORDS as u64);
    assert_eq!(alma.files_parsed, ALMA_FILES);
    assert_eq!(alma.records_written, ALMA_RECORDS as u64);
    assert_eq!(codebuddy.files_parsed, CODEBUDDY_FILES);
    assert_eq!(codebuddy.records_written, CODEBUDDY_RECORDS as u64);
    assert_eq!(trae.files_parsed, TRAE_FILES);
    assert_eq!(trae.records_written, TRAE_RECORDS as u64);
    assert_eq!(goose.files_parsed, GOOSE_FILES);
    assert_eq!(goose.records_written, GOOSE_RECORDS as u64);
    assert_eq!(roo.files_parsed, ROO_FILES);
    assert_eq!(roo.records_written, ROO_RECORDS as u64);
    assert_eq!(kilo.files_parsed, KILO_FILES);
    assert_eq!(kilo.records_written, KILO_RECORDS as u64);
    assert_eq!(amp.files_parsed, AMP_FILES);
    assert_eq!(amp.records_written, AMP_RECORDS as u64);
    assert_eq!(zed.files_parsed, ZED_FILES);
    assert_eq!(zed.records_written, ZED_RECORDS as u64);
    assert_eq!(cherry.files_parsed, CHERRY_FILES);
    assert_eq!(cherry.records_written, CHERRY_RECORDS as u64);
    assert_eq!(openclaw.files_parsed, OPENCLAW_FILES);
    assert_eq!(openclaw.records_written, OPENCLAW_RECORDS as u64);
    assert_eq!(codebuddy_ide.files_parsed, CODEBUDDY_IDE_FILES);
    assert_eq!(codebuddy_ide.records_written, CODEBUDDY_IDE_RECORDS as u64);
    assert_eq!(crush.files_parsed, CRUSH_FILES);
    assert_eq!(crush.records_written, CRUSH_RECORDS as u64);
    assert_eq!(aider.files_parsed, AIDER_FILES);
    assert_eq!(aider.records_written, AIDER_RECORDS as u64);
    assert_eq!(warp.files_parsed, WARP_FILES);
    assert_eq!(warp.records_written, WARP_RECORDS as u64);
    assert_eq!(windsurf.files_parsed, WINDSURF_FILES);
    assert_eq!(windsurf.records_written, WINDSURF_RECORDS as u64);
    assert_eq!(cline_ide.files_parsed, CLINE_IDE_FILES);
    assert_eq!(cline_ide.records_written, CLINE_IDE_RECORDS as u64);
    assert_eq!(continue_dev.files_parsed, CONTINUE_FILES);
    assert_eq!(continue_dev.records_written, CONTINUE_RECORDS as u64);
    assert_eq!(copilot_chat.files_parsed, COPILOT_CHAT_FILES);
    assert_eq!(copilot_chat.records_written, COPILOT_CHAT_RECORDS as u64);
    assert_eq!(kiro.files_parsed, KIRO_FILES);
    assert_eq!(kiro.records_written, KIRO_RECORDS as u64);

    let opencode_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Opencode)
        .collect();
    let cursor_agent_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::CursorAgent)
        .collect();
    let omp_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Omp)
        .collect();
    let hermes_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Hermes)
        .collect();
    let agy_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Agy)
        .collect();
    let qoder_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Qoder)
        .collect();
    let qoder_cn_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::QoderCn)
        .collect();
    let cline_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Cline)
        .collect();
    let workbuddy_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::WorkBuddy)
        .collect();
    let zcode_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Zcode)
        .collect();
    let alma_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Alma)
        .collect();
    let codebuddy_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::CodeBuddy)
        .collect();
    let trae_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Trae)
        .collect();
    let goose_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Goose)
        .collect();
    let roo_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Roo)
        .collect();
    let kilo_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Kilo)
        .collect();
    let amp_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Amp)
        .collect();
    let zed_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Zed)
        .collect();
    let cherry_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Cherry)
        .collect();
    let openclaw_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::OpenClaw)
        .collect();
    let codebuddy_ide_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::CodeBuddyIde)
        .collect();
    let crush_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Crush)
        .collect();
    let aider_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Aider)
        .collect();
    let warp_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Warp)
        .collect();
    let windsurf_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Windsurf)
        .collect();
    let cline_ide_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::ClineIde)
        .collect();
    let continue_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::ContinueDev)
        .collect();
    let copilot_chat_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::CopilotChat)
        .collect();
    let kiro_rows: Vec<_> = stored
        .iter()
        .filter(|record| record.source == Source::Kiro)
        .collect();
    assert_eq!(opencode_rows.len(), OPENCODE_RECORDS);
    assert_eq!(cursor_agent_rows.len(), CURSOR_AGENT_RECORDS);
    assert_eq!(omp_rows.len(), OMP_RECORDS);
    assert_eq!(hermes_rows.len(), HERMES_RECORDS);
    assert_eq!(agy_rows.len(), AGY_RECORDS);
    assert_eq!(qoder_rows.len(), QODER_RECORDS);
    assert_eq!(qoder_cn_rows.len(), QODER_CN_RECORDS);
    assert_eq!(cline_rows.len(), CLINE_RECORDS);
    assert_eq!(workbuddy_rows.len(), WORKBUDDY_RECORDS);
    assert_eq!(zcode_rows.len(), ZCODE_RECORDS);
    assert_eq!(alma_rows.len(), ALMA_RECORDS);
    assert_eq!(codebuddy_rows.len(), CODEBUDDY_RECORDS);
    assert_eq!(trae_rows.len(), TRAE_RECORDS);
    assert_eq!(goose_rows.len(), GOOSE_RECORDS);
    assert_eq!(roo_rows.len(), ROO_RECORDS);
    assert_eq!(kilo_rows.len(), KILO_RECORDS);
    assert_eq!(amp_rows.len(), AMP_RECORDS);
    assert_eq!(zed_rows.len(), ZED_RECORDS);
    assert_eq!(cherry_rows.len(), CHERRY_RECORDS);
    assert_eq!(openclaw_rows.len(), OPENCLAW_RECORDS);
    assert_eq!(codebuddy_ide_rows.len(), CODEBUDDY_IDE_RECORDS);
    assert_eq!(crush_rows.len(), CRUSH_RECORDS);
    assert_eq!(aider_rows.len(), AIDER_RECORDS);
    assert_eq!(warp_rows.len(), WARP_RECORDS);
    assert_eq!(windsurf_rows.len(), WINDSURF_RECORDS);
    assert_eq!(cline_ide_rows.len(), CLINE_IDE_RECORDS);
    assert_eq!(continue_rows.len(), CONTINUE_RECORDS);
    assert_eq!(copilot_chat_rows.len(), COPILOT_CHAT_RECORDS);
    assert_eq!(kiro_rows.len(), KIRO_RECORDS);
    assert_eq!(
        opencode_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        OPENCODE_TOKENS
    );
    assert_eq!(
        cursor_agent_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CURSOR_AGENT_TOKENS
    );
    assert_eq!(
        omp_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        OMP_TOKENS
    );
    assert_eq!(
        hermes_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        HERMES_TOKENS
    );
    assert_eq!(
        agy_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        AGY_TOKENS
    );
    assert_eq!(
        qoder_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        QODER_TOKENS
    );
    assert_eq!(
        qoder_cn_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        QODER_CN_TOKENS
    );
    assert_eq!(
        cline_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CLINE_TOKENS
    );
    assert_eq!(
        workbuddy_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        WORKBUDDY_TOKENS
    );
    assert_eq!(
        zcode_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        ZCODE_TOKENS
    );
    assert_eq!(
        alma_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        ALMA_TOKENS
    );
    assert_eq!(
        codebuddy_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CODEBUDDY_TOKENS
    );
    assert_eq!(
        trae_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        TRAE_TOKENS
    );
    assert_eq!(
        goose_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        GOOSE_TOKENS
    );
    assert_eq!(
        roo_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        ROO_TOKENS
    );
    assert_eq!(
        kilo_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        KILO_TOKENS
    );
    assert_eq!(
        amp_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        AMP_TOKENS
    );
    assert_eq!(
        zed_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        ZED_TOKENS
    );
    assert_eq!(
        cherry_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CHERRY_TOKENS
    );
    assert_eq!(
        openclaw_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        OPENCLAW_TOKENS
    );
    assert_eq!(
        codebuddy_ide_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CODEBUDDY_IDE_TOKENS
    );
    assert_eq!(
        crush_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CRUSH_TOKENS
    );
    assert_eq!(
        aider_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        AIDER_TOKENS
    );
    assert_eq!(
        warp_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        WARP_TOKENS
    );
    assert_eq!(
        windsurf_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        WINDSURF_TOKENS
    );
    assert_eq!(
        cline_ide_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CLINE_IDE_TOKENS
    );
    assert_eq!(
        continue_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CONTINUE_TOKENS
    );
    assert_eq!(
        copilot_chat_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        COPILOT_CHAT_TOKENS
    );
    assert_eq!(
        kiro_rows
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        KIRO_TOKENS
    );

    let files = PREV_FILES
        + OPENCODE_FILES
        + CURSOR_AGENT_FILES
        + OMP_FILES
        + HERMES_FILES
        + AGY_FILES
        + QODER_FILES
        + QODER_CN_FILES
        + CLINE_FILES
        + WORKBUDDY_FILES
        + ZCODE_FILES
        + ALMA_FILES
        + CODEBUDDY_FILES
        + TRAE_FILES
        + GOOSE_FILES
        + ROO_FILES
        + KILO_FILES
        + AMP_FILES
        + ZED_FILES
        + CHERRY_FILES
        + OPENCLAW_FILES
        + CODEBUDDY_IDE_FILES
        + CRUSH_FILES
        + AIDER_FILES
        + WARP_FILES
        + WINDSURF_FILES
        + CLINE_IDE_FILES
        + CONTINUE_FILES
        + COPILOT_CHAT_FILES
        + KIRO_FILES
        + QWEN_CHAT_FILES;
    let records = PREV_RECORDS
        + OPENCODE_RECORDS
        + CURSOR_AGENT_RECORDS
        + OMP_RECORDS
        + HERMES_RECORDS
        + AGY_RECORDS
        + QODER_RECORDS
        + QODER_CN_RECORDS
        + CLINE_RECORDS
        + WORKBUDDY_RECORDS
        + ZCODE_RECORDS
        + ALMA_RECORDS
        + CODEBUDDY_RECORDS
        + TRAE_RECORDS
        + GOOSE_RECORDS
        + ROO_RECORDS
        + KILO_RECORDS
        + AMP_RECORDS
        + ZED_RECORDS
        + CHERRY_RECORDS
        + OPENCLAW_RECORDS
        + CODEBUDDY_IDE_RECORDS
        + CRUSH_RECORDS
        + AIDER_RECORDS
        + WARP_RECORDS
        + WINDSURF_RECORDS
        + CLINE_IDE_RECORDS
        + CONTINUE_RECORDS
        + COPILOT_CHAT_RECORDS
        + KIRO_RECORDS
        + QWEN_CHAT_RECORDS;
    let tokens = PREV_TOKENS
        + OPENCODE_TOKENS
        + CURSOR_AGENT_TOKENS
        + OMP_TOKENS
        + HERMES_TOKENS
        + AGY_TOKENS
        + QODER_TOKENS
        + QODER_CN_TOKENS
        + CLINE_TOKENS
        + WORKBUDDY_TOKENS
        + ZCODE_TOKENS
        + ALMA_TOKENS
        + CODEBUDDY_TOKENS
        + TRAE_TOKENS
        + GOOSE_TOKENS
        + ROO_TOKENS
        + KILO_TOKENS
        + AMP_TOKENS
        + ZED_TOKENS
        + CHERRY_TOKENS
        + OPENCLAW_TOKENS
        + CODEBUDDY_IDE_TOKENS
        + CRUSH_TOKENS
        + AIDER_TOKENS
        + WARP_TOKENS
        + WINDSURF_TOKENS
        + CLINE_IDE_TOKENS
        + CONTINUE_TOKENS
        + COPILOT_CHAT_TOKENS
        + KIRO_TOKENS
        + QWEN_CHAT_TOKENS;
    assert_eq!(first.files_parsed, files);
    assert_eq!(first.records_written, records as u64);
    assert_eq!(stored.len(), records);
    assert_eq!(stored.iter().map(|r| r.total_tokens).sum::<i64>(), tokens);
    assert_rollups_match_overview(&stored, &Filter::default());

    let second = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, files);
    assert_eq!(second.records_written, 0);
    let again = store::load_all(&conn).unwrap();
    assert_eq!(again.len(), records);
    assert_eq!(again.iter().map(|r| r.total_tokens).sum::<i64>(), tokens);
}

#[test]
fn heartbeat_enumeration_matches_ingested_file_cache_for_all_sources() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);
    let conn = store::open_memory().unwrap();
    let overrides = ingest::PathOverrides::new();
    ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();

    let cached = store::cached_ingested_files(&conn).unwrap();
    let mut cached_by_source: std::collections::BTreeMap<&str, Vec<&str>> =
        std::collections::BTreeMap::new();
    for row in &cached {
        cached_by_source
            .entry(row.source.as_str())
            .or_default()
            .push(row.path.as_str());
    }
    for source in Source::ALL {
        let source_paths = cached_by_source
            .get(source.as_str())
            .cloned()
            .unwrap_or_default();
        let expected = if source == Source::Qwen { 2 } else { 1 };
        assert_eq!(
            source_paths.len(),
            expected,
            "{} 全量摄取后 ingested_files 应为 {expected} 条，实际 {:?}",
            source.as_str(),
            source_paths
        );
    }

    let cached_paths: std::collections::BTreeSet<String> =
        cached.iter().map(|row| row.path.clone()).collect();
    let watched_paths: std::collections::BTreeSet<String> =
        ingest::watched_usage_paths(home, &overrides)
            .unwrap()
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
    assert_eq!(
        watched_paths, cached_paths,
        "心跳枚举路径集合必须与 ingested_files 逐项相等（同一份 PathOverrides）"
    );

    // 夹具不含 Cursor 会话，会话侧新鲜度不会把过期判定从路径集合里带走。
    let cache = ingest::load_scan_cache(&conn).unwrap();
    assert!(
        !ingest::scan_is_stale_with_overrides(&cache, home, &overrides).unwrap(),
        "全量摄取后心跳必须不过期。缓存路径：{cached_paths:?}"
    );
}

#[test]
fn all_source_ingest_report_matches_behavior_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);
    let conn = store::open_memory().unwrap();
    let overrides = ingest::PathOverrides::new();
    let report = ingest::ingest_all_with_overrides(&conn, home, &overrides).unwrap();
    let stored = store::load_all(&conn).unwrap();

    assert_eq!(report.files_seen, 40);
    assert_eq!(report.files_skipped, 0);
    assert_eq!(report.files_parsed, 40);
    assert_eq!(report.files_failed, 0);
    assert_eq!(report.records_written, 69);
    assert_eq!(report.records_archived, 0);
    assert_eq!(stored.len(), 69);
    assert_eq!(stored.iter().map(|r| r.total_tokens).sum::<i64>(), 681581);
    assert!(
        report.issues.is_empty(),
        "全来源夹具首次摄取不应产生诊断问题：{:?}",
        report.issues
    );

    assert_eq!(report.sources.len(), Source::ALL.len());
    for source in Source::ALL {
        let (
            files_seen,
            files_skipped,
            files_parsed,
            records_written,
            files_failed,
            records_archived,
        ) = match source {
            Source::Codex
            | Source::Claude
            | Source::Pi
            | Source::Omp
            | Source::Kimi
            | Source::Dsh
            | Source::Grok
            | Source::CursorAgent
            | Source::Qoder
            | Source::QoderCn
            | Source::Cline
            | Source::WorkBuddy
            | Source::Zcode
            | Source::Alma
            | Source::CodeBuddy
            | Source::Trae
            | Source::Roo
            | Source::Kilo
            | Source::ClineIde
            | Source::ContinueDev
            | Source::CopilotChat
            | Source::Kiro
            | Source::Amp
            | Source::Zed
            | Source::Cherry
            | Source::OpenClaw => (1, 0, 1, 2, 0, 0),
            Source::Opencode
            | Source::Gemini
            | Source::Factory
            | Source::Goose
            | Source::CodeBuddyIde
            | Source::Crush
            | Source::Aider
            | Source::Warp
            | Source::Windsurf => (1, 0, 1, 1, 0, 0),
            Source::Qwen => (2, 0, 2, 2, 0, 0),
            Source::Agy => (1, 0, 1, 0, 0, 0),
            Source::Hermes | Source::Copilot => (1, 0, 1, 3, 0, 0),
        };
        let entry = report
            .sources
            .iter()
            .find(|entry| entry.source == source.as_str())
            .expect("ingest report has every registered source");
        assert_eq!(
            (
                entry.files_seen,
                entry.files_skipped,
                entry.files_parsed,
                entry.records_written,
                entry.files_failed,
                entry.records_archived
            ),
            (
                files_seen,
                files_skipped,
                files_parsed,
                records_written,
                files_failed,
                records_archived
            ),
            "{} 每来源报告与行为基线不一致",
            source.as_str()
        );
    }
}

#[test]
fn scan_is_stale_detects_new_changed_and_deleted_source_files() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let sessions = home.join(".codex/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let first = sessions.join("one.jsonl");
    std::fs::write(&first, fixture("codex.jsonl")).unwrap();

    let conn = store::open_memory().unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "empty cache should be stale when source files exist"
    );

    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    let file = std::fs::File::options().write(true).open(&first).unwrap();
    file.set_modified(later).unwrap();
    drop(file);
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "mtime change should be stale"
    );

    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::write(sessions.join("two.jsonl"), fixture("codex.jsonl")).unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "new file should be stale"
    );

    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::remove_file(sessions.join("two.jsonl")).unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "deleted cached file should be stale"
    );
}

#[test]
fn scan_is_stale_detects_kimi_and_grok_sidecar_changes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    let wire = home.join(".kimi/sessions/hash/sess/wire.jsonl");
    std::fs::create_dir_all(wire.parent().unwrap()).unwrap();
    std::fs::write(&wire, fixture("kimi-wire.jsonl")).unwrap();
    std::fs::write(home.join(".kimi/kimi.json"), "{\"work_dirs\":[]}").unwrap();

    let updates = home.join(".grok/sessions/proj/sid/updates.jsonl");
    std::fs::create_dir_all(updates.parent().unwrap()).unwrap();
    std::fs::write(&updates, fixture("grok-updates.jsonl")).unwrap();
    std::fs::write(
        updates.parent().unwrap().join("summary.json"),
        "{\"current_model_id\":\"grok-4.5\"}",
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::write(home.join(".kimi/kimi.json"), "{\"work_dirs\":[],\"x\":1}").unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "kimi.json content change should be stale"
    );

    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::write(
        updates.parent().unwrap().join("summary.json"),
        "{\"current_model_id\":\"grok-4.5\",\"note\":\"x\"}",
    )
    .unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "grok summary.json change should be stale"
    );
}

#[test]
fn scan_is_stale_detects_opencode_wal_change() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db_path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch("CREATE TABLE message (session_id TEXT, data TEXT);")
        .unwrap();
    drop(db);

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    let wal = PathBuf::from(format!("{}-wal", db_path.to_string_lossy()));
    std::fs::write(&wal, b"wal").unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "opencode.db-wal change should be stale"
    );
}

#[test]
fn scan_is_stale_detects_hermes_wal_change_but_not_shm() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db_path = write_default_hermes_home(home);

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::write(format!("{}-shm", db_path.to_string_lossy()), b"shm").unwrap();
    assert!(
        !ingest::scan_is_stale(&conn, home).unwrap(),
        "state.db-shm is touched by every read-only open and must not mark the scan stale"
    );

    std::fs::write(format!("{}-wal", db_path.to_string_lossy()), b"wal").unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "state.db-wal change should be stale"
    );
}

#[test]
fn agy_shm_touch_does_not_reparse_usage() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let conv = home.join(".gemini/antigravity-cli/conversations");
    std::fs::create_dir_all(&conv).unwrap();
    let db_path =
        write_agy_conversation_db(&conv.join("sess.db"), &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);

    let conn = store::open_memory().unwrap();
    let first = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(first.files_parsed, 1, "unexpected first report: {first:?}");

    std::fs::write(format!("{}-shm", db_path.to_string_lossy()), b"shm").unwrap();
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(
        second.files_parsed, 0,
        "unexpected second report: {second:?}"
    );
    assert_eq!(second.files_skipped, 1);
}

#[test]
fn wal_sqlite_usage_adapters_do_not_self_invalidate_on_readonly_open_or_shm_touch() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    let agy_dir = home.join(".gemini/antigravity-cli/conversations");
    std::fs::create_dir_all(&agy_dir).unwrap();
    let agy_db =
        write_agy_conversation_db(&agy_dir.join("sess.db"), &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);
    let alma_db = write_alma_ingest_db(home);
    let cherry_db = write_default_cherry_home(home);
    let crush_db = write_default_crush_home(home);
    let goose_db = write_default_goose_home(home);
    let hermes_db = write_default_hermes_home(home);
    let warp_db = write_default_warp_home(home);
    let zed_db = write_default_zed_home(home);

    let zcode_db = home.join(".zcode/cli/db/db.sqlite");
    std::fs::create_dir_all(zcode_db.parent().unwrap()).unwrap();
    {
        let db = rusqlite::Connection::open(&zcode_db).unwrap();
        db.execute_batch(
            "CREATE TABLE session (id TEXT PRIMARY KEY);
             CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, data TEXT NOT NULL);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO message VALUES ('m1', 'ses-z', ?1)",
            [serde_json::json!({
                "role": "assistant",
                "modelID": "zcode-model",
                "tokens": { "input": 100, "output": 20, "cache": { "read": 0, "write": 0 } },
                "time": { "created": 1_780_000_000_000_i64, "completed": 1_780_000_001_000_i64 }
            })
            .to_string()],
        )
        .unwrap();
    }

    let db_paths = [
        agy_db, alma_db, cherry_db, crush_db, goose_db, hermes_db, warp_db, zed_db, zcode_db,
    ];

    // 全部切到 WAL 模式并保持写连接打开，确保真实 -wal 与 -shm 侧车并存。
    let mut writers = Vec::new();
    for db_path in &db_paths {
        let writer = rusqlite::Connection::open(db_path).unwrap();
        writer.pragma_update(None, "journal_mode", "WAL").unwrap();
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        // 触发一次真实写事务生成 -wal / -shm 侧车。
        writer
            .execute_batch("CREATE TABLE IF NOT EXISTS _wal_probe (id INTEGER PRIMARY KEY); INSERT INTO _wal_probe DEFAULT VALUES;")
            .unwrap();
        assert!(
            crate::source_sqlite::sqlite_sidecar_path(db_path, "-wal").exists(),
            "{} 应存在真实 -wal 侧车",
            db_path.display()
        );
        writers.push(writer);
    }

    let conn = store::open_memory().unwrap();
    let expected_count = db_paths.len() as u64;
    let first = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(first.files_failed, 0, "unexpected first report: {first:?}");
    assert_eq!(first.files_parsed, expected_count);
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    // 逐库只读打开并刷新 -shm，绝不能触发虚假 stale 或重解析。
    for db_path in &db_paths {
        let reader = crate::source_sqlite::open_wal_readonly(db_path).unwrap();
        let _: i64 = reader
            .query_row("SELECT COUNT(*) FROM _wal_probe", [], |row| row.get(0))
            .unwrap();
        drop(reader);
        let shm = crate::source_sqlite::sqlite_sidecar_path(db_path, "-shm");
        let existing = std::fs::read(&shm).unwrap_or_default();
        std::fs::write(&shm, &existing).unwrap();
    }

    assert!(
        !ingest::scan_is_stale(&conn, home).unwrap(),
        "只读打开或刷新 -shm 不得把任何 WAL SQLite 来源判为 stale"
    );
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(
        second.files_parsed, 0,
        "unexpected second report: {second:?}"
    );
    assert_eq!(second.files_skipped, expected_count);

    // 真实未 checkpoint 的 -wal 写入必须立即让扫描判定为 stale。
    writers[0]
        .execute("INSERT INTO _wal_probe DEFAULT VALUES", [])
        .unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "未 checkpoint 的 -wal 写入必须触发 stale"
    );
}

#[test]
fn agy_encrypted_pb_does_not_increment_failure_count() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let conv = home.join(".gemini/antigravity-cli/conversations");
    std::fs::create_dir_all(&conv).unwrap();
    std::fs::write(conv.join("legacy.pb"), b"encrypted-session").unwrap();
    std::fs::write(conv.join("also.pb"), b"another-encrypted").unwrap();

    let conn = store::open_memory().unwrap();
    let report =
        ingest::ingest_all_with_overrides(&conn, home, &ingest::PathOverrides::new()).unwrap();
    let agy = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Agy.as_str())
        .expect("agy 必须出现在摄取报告里");

    assert!(!agy.detected, "只有 .pb 时不得谎报已检测到：{agy:?}");
    assert_eq!(agy.files_seen, 0);
    assert_eq!(agy.files_failed, 0);
    assert_eq!(agy.files_parsed, 0);
    assert_eq!(report.files_failed, 0);
    assert!(
        report
            .issues
            .iter()
            .all(|issue| issue.source != Source::Agy.as_str()),
        "加密 .pb 不得写成解析失败：{:?}",
        report.issues
    );
}

fn write_agy_home_session(
    home: &std::path::Path,
    name: &str,
    steps: &[&str],
    generations: &[&str],
) -> PathBuf {
    write_agy_conversation_db(
        &home
            .join(".gemini/antigravity-cli/conversations")
            .join(name),
        steps,
        generations,
    )
}

struct AgyMidParseFailure;

impl AgyMidParseFailure {
    fn arm() -> Self {
        agy::force_mid_parse_failure(true);
        Self
    }
}

impl Drop for AgyMidParseFailure {
    fn drop(&mut self) {
        agy::force_mid_parse_failure(false);
    }
}

#[test]
fn scan_is_stale_detects_agy_wal_change() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db = write_agy_home_session(home, "sess.db", &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert!(!ingest::scan_is_stale(&conn, home).unwrap());

    std::fs::write(format!("{}-wal", db.to_string_lossy()), b"wal").unwrap();
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "agy .db-wal 变化必须让缓存失效"
    );
}

#[test]
fn agy_ingest_follows_uncheckpointed_wal_on_refresh() {
    // 写连接保持打开，第二轮用量只进 WAL、不 checkpoint。
    // sidecar 指纹含 -wal 的 mtime+size，刷新必须重解析并看到新消耗。
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db = write_agy_home_session(home, "sess-live.db", &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer.pragma_update(None, "journal_mode", "WAL").unwrap();

    let conn = store::open_memory().unwrap();
    let first = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(first.files_failed, 0, "issues={:?}", first.issues);
    assert_eq!(
        store::load_all(&conn)
            .unwrap()
            .iter()
            .filter(|record| record.source == Source::Agy)
            .count(),
        1
    );

    writer
        .execute(
            "INSERT INTO steps (idx, metadata) VALUES (?1, ?2)",
            rusqlite::params![1i64, decode_hex(STEP_REQ_B)],
        )
        .unwrap();
    assert!(
        PathBuf::from(format!("{}-wal", db.to_string_lossy())).exists(),
        "第二轮必须还停在 -wal 里"
    );
    assert!(
        ingest::scan_is_stale(&conn, home).unwrap(),
        "只改 -wal 时必须缓存未命中"
    );

    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_failed, 0, "issues={:?}", second.issues);
    let agy_rows: Vec<_> = store::load_all(&conn)
        .unwrap()
        .into_iter()
        .filter(|record| record.source == Source::Agy)
        .collect();
    assert_eq!(
        agy_rows.len(),
        2,
        "刷新后必须看到 WAL 里尚未 checkpoint 的新消耗"
    );
    assert!(agy_rows.iter().any(|row| row.input_tokens == 100));
    assert!(agy_rows.iter().any(|row| row.input_tokens == 5));
}

#[test]
fn agy_non_agy_db_is_excluded_without_incrementing_files_failed() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let conv = home.join(".gemini/antigravity-cli/conversations");
    std::fs::create_dir_all(&conv).unwrap();
    std::fs::write(conv.join("junk.db"), b"not-a-database").unwrap();
    let other = conv.join("wrong-schema.db");
    let source_db = rusqlite::Connection::open(&other).unwrap();
    source_db
        .execute_batch("CREATE TABLE message (id INTEGER);")
        .unwrap();
    drop(source_db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let agy = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Agy.as_str())
        .unwrap();

    assert_eq!(agy.files_failed, 0);
    assert_eq!(report.files_failed, 0);
    assert!(
        report
            .issues
            .iter()
            .all(|issue| issue.source != Source::Agy.as_str()),
        "非 agy 的 .db 必须静默排除：{:?}",
        report.issues
    );
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .all(|record| record.source != Source::Agy));
}

#[test]
fn agy_mid_parse_failure_does_not_block_source_reconcile() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let keep = write_agy_home_session(home, "keep.db", &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);
    let gone = write_agy_home_session(home, "gone.db", &[STEP_REQ_B], &[GEN_NO_MODEL]);

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(
        store::load_all(&conn)
            .unwrap()
            .iter()
            .filter(|record| record.source == Source::Agy)
            .count(),
        2
    );

    std::fs::remove_file(&gone).unwrap();
    // 主库 mtime 不变时第二轮会缓存命中、根本不进 parse。这里改一行让指纹失效，
    // 才能把 Level B 注入走到摄取路径上。
    let touch = rusqlite::Connection::open(&keep).unwrap();
    touch
        .execute("UPDATE steps SET idx = idx WHERE idx = 0", [])
        .unwrap();
    drop(touch);
    let _force = AgyMidParseFailure::arm();
    let report = ingest::ingest_all(&conn, home).unwrap();

    assert_eq!(
        report.files_failed, 0,
        "Level B 不得抬 files_failed，否则 ADR 0003 会跳过对账：{:?}",
        report.issues
    );
    assert!(report.partial_success);
    assert!(
        report.issues.iter().any(|issue| {
            issue.source == Source::Agy.as_str()
                && issue.path.ends_with("keep.db")
                && issue.message.contains("中途失败")
        }),
        "中途失败必须写诊断：{:?}",
        report.issues
    );
    assert_eq!(
        report.records_archived, 1,
        "已删除的 sibling 必须照常归档，实际 archived={}",
        report.records_archived
    );

    let records = store::load_all(&conn).unwrap();
    let agy_rows: Vec<_> = records
        .iter()
        .filter(|record| record.source == Source::Agy)
        .collect();
    assert_eq!(
        agy_rows.len(),
        2,
        "keep 保留上次正确缓存，gone 归档后仍计入统计"
    );
    assert!(agy_rows.iter().any(|row| row.session_id == "keep"));
    assert!(agy_rows.iter().any(|row| row.session_id == "gone"));

    let diagnostics = ingest::source_diagnostics(&conn, home).unwrap();
    let agy = diagnostics
        .iter()
        .find(|entry| entry.source == Source::Agy.as_str())
        .unwrap();
    assert_eq!(agy.archived_record_count, 1);
}

#[test]
fn usage_adapter_table_covers_every_registered_source_once() {
    use crate::adapters::{usage_adapter, usage_adapters};

    let adapters = usage_adapters();
    assert_eq!(
        adapters.len(),
        Source::ALL.len(),
        "适配器表不能多行也不能少行：人为删掉一行必须使本测试失败"
    );
    for source in Source::ALL {
        let matches = adapters
            .iter()
            .filter(|adapter| adapter.source == source)
            .count();
        assert_eq!(matches, 1, "{} 应在适配器表中恰好一行", source.as_str());
        assert_eq!(usage_adapter(source).source, source);
    }

    let grok = usage_adapter(Source::Grok);
    let opencode = usage_adapter(Source::Opencode);
    let hermes = usage_adapter(Source::Hermes);
    assert!(
        !grok.append_log,
        "Grok 不是追加型日志，迁表时不能顺手补全标记"
    );
    assert!(
        !opencode.append_log,
        "OpenCode 不是追加型日志，迁表时不能顺手补全标记"
    );
    assert!(
        !hermes.append_log,
        "Hermes 不是追加型日志，迁表时不能顺手补全标记"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Hermes).path_env,
        "HERMES_HOME"
    );
    assert_eq!(hermes.coverage, "模型级 Token（含原生费用）");

    let agy = usage_adapter(Source::Agy);
    assert!(!agy.append_log, "agy 会话库是 SQLite，不是追加型日志");
    assert!(
        agy.soft_parse_failure,
        "agy 中途失败不得抬 files_failed，否则会按 ADR 0003 停掉整源对账"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Agy).path_env,
        "AGY_DATA_DIR"
    );
    assert!(
        agy.detected.is_some(),
        "agy 必须用自定义「已检测到」判定，不能用目录存在即检测到"
    );
    assert_eq!(agy.coverage, "轮级六元组（无原生费用）");

    let qoder = usage_adapter(Source::Qoder);
    assert!(qoder.append_log, "Qoder 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Qoder).path_env,
        "QODER_CONFIG_DIR"
    );
    assert_eq!(qoder.coverage, "轮级 Token");

    let qoder_cn = usage_adapter(Source::QoderCn);
    assert!(qoder_cn.append_log, "Qoder CN 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::QoderCn).path_env,
        "QODERCN_CONFIG_DIR"
    );

    let cline = usage_adapter(Source::Cline);
    assert!(!cline.append_log, "Cline 会话文件整份重写，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Cline).path_env,
        "CLINE_SESSION_DATA_DIR"
    );
    assert_eq!(cline.coverage, "轮级 Token（input 不含 cache）");

    let workbuddy = usage_adapter(Source::WorkBuddy);
    assert!(workbuddy.append_log, "WorkBuddy 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::WorkBuddy).path_env,
        "WORKBUDDY_CONFIG_DIR"
    );
    assert_eq!(workbuddy.coverage, "轮级 Token（input 不含 cache）");

    let zcode = usage_adapter(Source::Zcode);
    assert!(!zcode.append_log, "ZCode 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Zcode).path_env,
        "ZCODE_HOME"
    );
    assert_eq!(zcode.coverage, "轮级 Token（input 不含 cache）");

    let alma = usage_adapter(Source::Alma);
    assert!(!alma.append_log, "Alma 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Alma).path_env,
        "ALMA_HOME"
    );
    assert_eq!(alma.coverage, "轮级 Token（input 不含 cache）");

    let codebuddy = usage_adapter(Source::CodeBuddy);
    assert!(codebuddy.append_log, "CodeBuddy 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::CodeBuddy).path_env,
        "CODEBUDDY_DIR"
    );
    assert_eq!(codebuddy.coverage, "轮级 Token（input 不含 cache）");

    let trae = usage_adapter(Source::Trae);
    assert!(trae.append_log, "Trae CLI 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Trae).path_env,
        "TRAE_HOME"
    );
    assert_eq!(trae.coverage, "轮级 Token");

    let goose = usage_adapter(Source::Goose);
    assert!(!goose.append_log, "Goose 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Goose).path_env,
        "GOOSE_PATH_ROOT"
    );
    assert_eq!(goose.coverage, "会话级 Token");

    let roo = usage_adapter(Source::Roo);
    assert!(
        !roo.append_log,
        "Roo Code ui_messages.json 整份重写，不是追加型日志"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Roo).path_env,
        "ROO_TASKS_DIR"
    );
    assert_eq!(roo.coverage, "轮级 Token（input 不含 cache）");
    let kilo = usage_adapter(Source::Kilo);
    assert!(
        !kilo.append_log,
        "Kilo Code ui_messages.json 整份重写，不是追加型日志"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Kilo).path_env,
        "KILO_TASKS_DIR"
    );
    assert_eq!(kilo.coverage, "轮级 Token（input 不含 cache）");
    let amp = usage_adapter(Source::Amp);
    assert!(!amp.append_log, "Amp 线程 JSON 整份重写，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Amp).path_env,
        "AMP_DATA_DIR"
    );
    assert_eq!(amp.coverage, "轮级 Token（input 不含 cache）");
    let zed = usage_adapter(Source::Zed);
    assert!(!zed.append_log, "Zed 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Zed).path_env,
        "ZED_DATA_DIR"
    );
    assert_eq!(
        zed.coverage,
        "轮级 Token（input 不含 cache；有消息时间用消息时间，否则会话 updated_at；子线程不入账）"
    );
    let cherry = usage_adapter(Source::Cherry);
    assert!(
        !cherry.append_log,
        "Cherry Studio 用量库是 SQLite，不是追加型日志"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Cherry).path_env,
        "CHERRY_STUDIO_DATA_DIR"
    );
    assert_eq!(cherry.coverage, "轮级 Token（input 不含 cache）");
    let openclaw = usage_adapter(Source::OpenClaw);
    assert!(openclaw.append_log, "OpenClaw 会话 jsonl 是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::OpenClaw).path_env,
        "OPENCLAW_STATE_DIR"
    );
    assert_eq!(openclaw.coverage, "轮级 Token（input 不含 cache）");
    let codebuddy_ide = usage_adapter(Source::CodeBuddyIde);
    assert!(
        !codebuddy_ide.append_log,
        "CodeBuddy IDE 用量是会话累计快照，不是追加型日志"
    );
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::CodeBuddyIde).path_env,
        "CODEBUDDY_IDE_DIR"
    );
    assert_eq!(codebuddy_ide.coverage, "会话级 Token（input 不含 cache）");
    let crush = usage_adapter(Source::Crush);
    assert!(!crush.append_log, "Crush 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Crush).path_env,
        "CRUSH_GLOBAL_DATA"
    );
    assert_eq!(crush.coverage, "会话级 Token（含原生费用）");
    let aider = usage_adapter(Source::Aider);
    assert!(aider.append_log, "Aider analytics-log 是追加型 JSONL");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Aider).path_env,
        "AIDER_ANALYTICS_LOG"
    );
    assert_eq!(aider.coverage, "轮级 Token（含原生费用）");
    assert!(
        aider.detected.is_some(),
        "Aider 必须用 analytics.jsonl 判定已检测，不能把 ~/.aider 目录存在当成已检测"
    );
    let warp = usage_adapter(Source::Warp);
    assert!(!warp.append_log, "Warp 会话库是 SQLite，不是追加型日志");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Warp).path_env,
        "WARP_HOME"
    );
    assert_eq!(warp.coverage, "会话级 Token（无 input/output 拆分）");
    let windsurf = usage_adapter(Source::Windsurf);
    assert!(windsurf.append_log, "Windsurf ACP ndjson 是追加型事件流");
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Windsurf).path_env,
        "WINDSURF_ACP_HOME"
    );
    assert_eq!(windsurf.coverage, "会话级 Token（ACP usage_update）");
    let cline_ide = usage_adapter(Source::ClineIde);
    assert!(!cline_ide.append_log);
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::ClineIde).path_env,
        "CLINE_IDE_TASKS_DIR"
    );
    assert_eq!(cline_ide.coverage, "轮级 Token（input 不含 cache）");
    let continue_dev = usage_adapter(Source::ContinueDev);
    assert!(!continue_dev.append_log);
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::ContinueDev).path_env,
        "CONTINUE_GLOBAL_DIR"
    );
    assert_eq!(
        continue_dev.coverage,
        "轮级 Token（input 不含 cache；无原生费用时走价格表）"
    );
    let copilot_chat = usage_adapter(Source::CopilotChat);
    assert!(!copilot_chat.append_log);
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::CopilotChat).path_env,
        "COPILOT_CHAT_DIR"
    );
    assert_eq!(
        copilot_chat.coverage,
        "轮级 Token（input 不含 cache；无原生费用时走价格表）"
    );
    let kiro = usage_adapter(Source::Kiro);
    assert!(!kiro.append_log);
    assert_eq!(
        crate::scan_paths::source_path_spec(Source::Kiro).path_env,
        "KIRO_HOME"
    );
    assert_eq!(
        kiro.coverage,
        "轮级 Token（input 不含 cache；credits 不是美元）"
    );
}

#[test]
fn usage_adapter_path_env_covers_every_registered_source_once() {
    use crate::adapters::usage_adapters;
    use std::collections::BTreeSet;

    let home = std::path::Path::new("/home/example");
    let mut seen = BTreeSet::new();
    assert_eq!(usage_adapters().len(), Source::ALL.len());
    for spec in crate::scan_paths::source_path_specs() {
        assert!(
            !spec.path_env.is_empty(),
            "{} 必须登记路径覆盖环境变量",
            spec.source.as_str()
        );
        assert!(
            seen.insert(spec.path_env),
            "{} 与其它来源共用了路径环境变量 {}",
            spec.source.as_str(),
            spec.path_env
        );
        let sentinel = PathBuf::from(format!("/override/{}", spec.source.as_str()));
        let env = crate::scan_paths::ScanEnv::new(home)
            .with_env_override(spec.path_env, vec![sentinel.clone()]);
        let dirs = env.usage_scan_dirs(spec.source);
        assert!(
            dirs.iter().any(|dir| dir.starts_with(&sentinel)),
            "{} 的声明式路径规格未消费 path_env {}，实际 {:?}",
            spec.source.as_str(),
            spec.path_env,
            dirs
        );
    }
    assert_eq!(seen.len(), Source::ALL.len());
}

#[test]
fn ingest_and_diagnostics_with_scan_env_honor_wsl_and_opencode_db_suppression() {
    let dir = tempfile::tempdir().unwrap();
    let win_home = dir.path().join("win-home");
    let wsl_home = dir.path().join("wsl-home");
    std::fs::create_dir_all(&win_home).unwrap();

    // Unoverridden Codex lives in WSL home.
    let wsl_codex = wsl_home.join(".codex/sessions");
    std::fs::create_dir_all(&wsl_codex).unwrap();
    std::fs::write(wsl_codex.join("one.jsonl"), fixture("codex.jsonl")).unwrap();

    // WSL OpenCode has a DB, while OPENCODE_DB overrides with an external DB:
    // WSL OpenCode DB must NOT be ingested when OPENCODE_DB is set.
    let wsl_opencode_dir = wsl_home.join(".local/share/opencode");
    std::fs::create_dir_all(&wsl_opencode_dir).unwrap();
    let wsl_db_path = wsl_opencode_dir.join("opencode.db");
    {
        let db = rusqlite::Connection::open(&wsl_db_path).unwrap();
        db.execute_batch("CREATE TABLE message (session_id TEXT, data TEXT);")
            .unwrap();
        db.execute(
            "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
            rusqlite::params![
                "sess-wsl-ignored",
                r#"{"role":"assistant","modelID":"wsl-model","time":{"created":1787000000000,"completed":1787000001000},"tokens":{"input":99,"output":1,"reasoning":0,"cache":{"read":0,"write":0}},"path":{"cwd":"/wsl"}}"#,
            ],
        )
        .unwrap();
    }
    let custom_opencode_db = dir.path().join("external/custom-opencode.db");
    std::fs::create_dir_all(custom_opencode_db.parent().unwrap()).unwrap();
    {
        let db = rusqlite::Connection::open(&custom_opencode_db).unwrap();
        db.execute_batch("CREATE TABLE message (session_id TEXT, data TEXT);")
            .unwrap();
        db.execute(
            "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
            rusqlite::params![
                "sess-custom-db",
                r#"{"role":"assistant","modelID":"custom-model","time":{"created":1787000000000,"completed":1787000001000},"tokens":{"input":10,"output":5,"reasoning":0,"cache":{"read":0,"write":0}},"path":{"cwd":"/custom"}}"#,
            ],
        )
        .unwrap();
    }

    let custom_cursor_usage = dir.path().join("custom-cursor-usage");
    std::fs::create_dir_all(&custom_cursor_usage).unwrap();

    let env = crate::scan_paths::ScanEnv::new(&win_home)
        .with_wsl_homes([wsl_home.clone()])
        .with_opencode_db(&custom_opencode_db)
        .with_env_override("CURSOR_AGENT_USAGE_DIR", vec![custom_cursor_usage.clone()]);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let records = store::load_all(&conn).unwrap();
    assert!(records.iter().any(|r| r.source == Source::Codex));
    let opencode_records: Vec<_> = records
        .iter()
        .filter(|r| r.source == Source::Opencode)
        .collect();
    assert_eq!(opencode_records.len(), 1);
    assert_eq!(opencode_records[0].session_id, "sess-custom-db");

    let diagnostics = ingest::source_diagnostics_with_env(&conn, &env).unwrap();
    let cursor_diag = diagnostics
        .iter()
        .find(|d| d.source == "cursor_agent")
        .unwrap();
    assert!(
        cursor_diag
            .root_path
            .contains(wsl_home.join(".cursor/projects").to_string_lossy().as_ref()),
        "CursorAgent display roots must keep WSL .cursor/projects even when CURSOR_AGENT_USAGE_DIR is set: {}",
        cursor_diag.root_path
    );
    assert!(cursor_diag
        .root_path
        .contains(custom_cursor_usage.to_string_lossy().as_ref()));
}

#[test]
fn opencode_ingest_opens_source_database_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db_path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch("CREATE TABLE message (session_id TEXT, data TEXT);")
        .unwrap();
    db.execute(
        "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
        rusqlite::params![
            "sess-ro",
            r#"{"role":"assistant","modelID":"opencode-test","time":{"created":1787000000000,"completed":1787000001000},"tokens":{"input":3,"output":5,"reasoning":0,"cache":{"read":0,"write":0}},"path":{"cwd":"/workspace/opencode"}}"#,
        ],
    )
    .unwrap();
    drop(db);

    let mut permissions = std::fs::metadata(&db_path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&db_path, permissions).unwrap();
    let bytes_before = std::fs::read(&db_path).unwrap();

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    let opencode = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Opencode.as_str())
        .unwrap();

    assert_eq!(opencode.files_parsed, 1);
    assert_eq!(opencode.files_failed, 0);
    assert_eq!(store::load_all(&conn).unwrap().len(), 1);
    assert_eq!(std::fs::read(&db_path).unwrap(), bytes_before);
}

#[test]
fn opencode_record_count_drop_is_not_treated_as_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db_path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch("CREATE TABLE message (session_id TEXT, data TEXT);")
        .unwrap();
    db.execute(
        "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
        rusqlite::params![
            "sess-a",
            r#"{"role":"assistant","modelID":"opencode-test","time":{"created":1787000000000,"completed":1787000001000},"tokens":{"input":3,"output":5,"reasoning":0,"cache":{"read":0,"write":0}},"path":{"cwd":"/workspace/opencode"}}"#,
        ],
    )
    .unwrap();
    drop(db);

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(store::load_all(&conn).unwrap().len(), 1);

    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute("DELETE FROM message", []).unwrap();
    drop(db);

    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0);
    assert_eq!(report.files_parsed, 1);
    assert!(store::load_all(&conn).unwrap().is_empty());
}
