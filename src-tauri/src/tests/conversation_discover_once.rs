use std::path::{Path, PathBuf};

use crate::domain::{ConversationQuery, ConversationSessionRow, Source};
use crate::test_support::*;

fn write_rollout(dir: &Path, name: &str, session_id: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let body = fixture("codex-conversation.jsonl").replace("conv-1", session_id);
    let path = dir.join(name);
    if name.ends_with(".jsonl.zst") {
        std::fs::write(&path, zstd::encode_all(body.as_bytes(), 0).unwrap()).unwrap();
    } else {
        std::fs::write(&path, body).unwrap();
    }
    path
}

fn catalog_row(
    conn: &rusqlite::Connection,
    source: &str,
    session_id: &str,
) -> ConversationSessionRow {
    let page = crate::conversation::sessions_page(
        conn,
        &ConversationQuery {
            sources: vec![source.to_string()],
            page_size: Some(50),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    page.rows
        .into_iter()
        .find(|row| row.session_id == session_id)
        .unwrap_or_else(|| panic!("目录里没有 {source}/{session_id}"))
}

fn indexed_len(conn: &rusqlite::Connection, source: &str, session_id: &str) -> usize {
    crate::conversation::indexed_events(conn, source, session_id)
        .unwrap()
        .len()
}

#[test]
fn codex_refresh_tombstones_a_session_that_lives_only_in_a_skipped_compressed_twin() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = home.join(".codex/sessions/2026/08");
    write_rollout(&dir, "rollout-twin.jsonl.zst", "zst-only");
    let conn = store::open_memory().unwrap();

    let indexed = crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(indexed.is_empty(), "首次刷新不该有阻塞问题：{indexed:?}");
    assert!(catalog_row(&conn, "codex", "zst-only").file_available);
    assert!(indexed_len(&conn, "codex", "zst-only") > 0);

    write_rollout(&dir, "rollout-twin.jsonl", "plain-session");
    let issues = crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(issues.is_empty(), "无阻塞问题的刷新才墓碑：{issues:?}");

    let skipped = catalog_row(&conn, "codex", "zst-only");
    assert!(!skipped.file_available);
    assert_eq!(indexed_len(&conn, "codex", "zst-only"), 0);
    let plain = catalog_row(&conn, "codex", "plain-session");
    assert!(plain.file_available);
    assert!(indexed_len(&conn, "codex", "plain-session") > 0);
}

#[test]
fn codex_refresh_keeps_the_session_id_still_visible_in_the_plaintext_twin() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = home.join(".codex/sessions/2026/08");
    write_rollout(&dir, "rollout-twin.jsonl.zst", "shared-session");
    let conn = store::open_memory().unwrap();

    let indexed = crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(indexed.is_empty(), "{indexed:?}");
    assert!(indexed_len(&conn, "codex", "shared-session") > 0);

    write_rollout(&dir, "rollout-twin.jsonl", "shared-session");
    let issues = crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(issues.is_empty(), "{issues:?}");

    let kept = catalog_row(&conn, "codex", "shared-session");
    assert!(kept.file_available);
    assert!(indexed_len(&conn, "codex", "shared-session") > 0);
}

#[test]
fn codex_refresh_does_not_tombstone_when_the_refresh_has_a_blocking_issue() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = home.join(".codex/sessions/2026/08");
    write_rollout(&dir, "rollout-twin.jsonl.zst", "zst-only");
    let conn = store::open_memory().unwrap();
    assert!(crate::conversation::refresh_codex(&conn, home)
        .unwrap()
        .is_empty());
    let events_before = indexed_len(&conn, "codex", "zst-only");
    assert!(events_before > 0);

    write_rollout(&dir, "rollout-twin.jsonl", "plain-session");
    std::fs::write(dir.join("rollout-broken.jsonl"), "{not-json\n").unwrap();
    let issues = crate::conversation::refresh_codex(&conn, home).unwrap();
    assert!(!issues.is_empty(), "前提：坏文件让这次刷新有阻塞问题");

    let kept = catalog_row(&conn, "codex", "zst-only");
    assert!(kept.file_available);
    assert_eq!(indexed_len(&conn, "codex", "zst-only"), events_before);
}

#[test]
fn trae_refresh_still_indexes_a_compressed_twin_beside_plaintext() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = home.join(".trae/cli/sessions/2026/08");
    write_rollout(&dir, "rollout-twin.jsonl", "plain-session");
    write_rollout(&dir, "rollout-twin.jsonl.zst", "zst-only");
    let conn = store::open_memory().unwrap();
    let roots =
        crate::scan_paths::ScanEnv::capture_for_home(home).conversation_catalog_roots(Source::Trae);

    let issues = crate::conversation::refresh(&conn, Source::Trae, &roots).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert!(catalog_row(&conn, "trae", "plain-session").file_available);
    assert!(catalog_row(&conn, "trae", "zst-only").file_available);
    assert!(indexed_len(&conn, "trae", "zst-only") > 0);
}

fn write_kimi_wire(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        concat!(
            "{\"type\":\"metadata\",\"protocol_version\":1}\n",
            "{\"timestamp\":1787000000.0,\"message\":{\"type\":\"UserMessage\",\"payload\":{\"message_id\":\"user-1\",\"content\":[{\"type\":\"text\",\"text\":\"Inspect the Kimi wire\"}]}}}\n",
            "{\"timestamp\":1787000003.0,\"message\":{\"type\":\"AssistantMessage\",\"payload\":{\"message_id\":\"assistant-1\",\"content\":[{\"type\":\"text\",\"text\":\"The wire is readable\"}]}}}\n",
        ),
    )
    .unwrap();
}

#[test]
fn kimi_catalog_refresh_ignores_wire_jsonl_outside_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_kimi_wire(&home.join(".kimi/sessions/project-hash/inside-session/wire.jsonl"));
    write_kimi_wire(&home.join(".kimi/backup/sessions/project-hash/outside-session/wire.jsonl"));
    std::fs::write(home.join(".kimi/kimi.json"), "{}\n").unwrap();
    let conn = store::open_memory().unwrap();

    let issues = ingest::refresh_conversation_catalogs(
        || Ok::<_, String>(&conn),
        home,
        ingest::CatalogMode::Full,
        |_| {},
    )
    .unwrap();
    assert!(
        issues.iter().all(|issue| issue.source != "kimi"),
        "Kimi 目录刷新不该被 sessions 外的 wire 挡住：{issues:?}"
    );

    assert!(catalog_row(&conn, "kimi", "inside-session").file_available);
    let page = crate::conversation::sessions_page(
        &conn,
        &ConversationQuery {
            sources: vec!["kimi".to_string()],
            page_size: Some(50),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert!(
        page.rows
            .iter()
            .all(|row| row.session_id != "outside-session"),
        "sessions 之外的 wire.jsonl 不该进目录：{page:?}"
    );
}
