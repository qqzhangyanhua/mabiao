//! Claude Code 会话族谱：前缀副本折叠、分支（branch）与 subagent 区分、非人类提示标注，
//! 全部走真实刷新、目录与详情入口。

use std::io::Write;
use std::path::Path;

use serde_json::{json, Value};

use crate::conversation;
use crate::domain::{
    ConversationAgentLink, ConversationAgentLinkKind, ConversationEventAnchor,
    ConversationEventKind, ConversationQuery, ConversationSessionRow,
};
use crate::test_support::store;

const PROJECT: &str = ".claude/projects/-workspace";

fn line(session_id: &str, uuid: &str, parent: Option<&str>, minute: u32, text: &str) -> Value {
    json!({
        "type": "user",
        "sessionId": session_id,
        "uuid": uuid,
        "parentUuid": parent,
        "timestamp": format!("2026-09-01T10:{minute:02}:00Z"),
        "cwd": "/workspace",
        "message": { "role": "user", "content": text }
    })
}

/// 一条 uuid 链：`uuids[i]` 的父是 `uuids[i-1]`。时间按 `start_minute` 递增。
fn chain(session_id: &str, uuids: &[&str], start_minute: u32) -> Vec<Value> {
    uuids
        .iter()
        .enumerate()
        .map(|(index, uuid)| {
            let parent = index.checked_sub(1).map(|previous| uuids[previous]);
            line(
                session_id,
                uuid,
                parent,
                start_minute + index as u32,
                &format!("prompt {uuid}"),
            )
        })
        .collect()
}

fn write_session(home: &Path, relative: &str, lines: &[Value]) {
    let path = home.join(PROJECT).join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut content = String::new();
    for line in lines {
        content.push_str(&line.to_string());
        content.push('\n');
    }
    std::fs::write(path, content).unwrap();
}

fn append_session(home: &Path, relative: &str, lines: &[Value]) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.join(PROJECT).join(relative))
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn catalog(conn: &rusqlite::Connection) -> Vec<ConversationSessionRow> {
    conversation::sessions_page(conn, &ConversationQuery::default())
        .unwrap()
        .rows
}

fn catalog_ids(conn: &rusqlite::Connection) -> Vec<String> {
    let mut ids = catalog(conn)
        .into_iter()
        .map(|row| row.session_id)
        .collect::<Vec<_>>();
    ids.sort();
    ids
}

fn row<'a>(rows: &'a [ConversationSessionRow], session_id: &str) -> &'a ConversationSessionRow {
    rows.iter()
        .find(|row| row.session_id == session_id)
        .unwrap_or_else(|| panic!("catalog is missing `{session_id}`"))
}

fn link_target(link: &ConversationAgentLink) -> (ConversationAgentLinkKind, &str) {
    (link.kind, link.session_id.as_deref().unwrap_or(""))
}

#[test]
fn pure_prefix_copy_is_folded_into_a_single_catalog_entry() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3", "u4"], 0),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(catalog_ids(&conn), vec!["resumed".to_string()]);
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "resumed").branch_count, 0);
    // 副本本身仍可直接打开，内容不丢。
    let folded = conversation::load_detail(&conn, home, "claude", "original").unwrap();
    assert_eq!(folded.session.session_id, "original");
}

#[test]
fn parent_uuid_fork_is_a_branch_with_two_way_navigation() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "main.jsonl", &chain("main", &["u1", "u2", "u3"], 0));
    let mut fork = chain("fork", &["u1", "u2"], 0);
    fork.push(line("fork", "x3", Some("u2"), 30, "try another way"));
    write_session(home, "fork.jsonl", &fork);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(
        catalog_ids(&conn),
        vec!["fork".to_string(), "main".to_string()]
    );
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "main").branch_count, 1);
    assert_eq!(row(&rows, "main").subagent_count, 0);
    assert_eq!(row(&rows, "fork").branch_count, 0);

    let main = conversation::load_detail(&conn, home, "claude", "main").unwrap();
    assert!(main.agent_relations.parent.is_none());
    assert_eq!(
        main.agent_relations
            .children
            .iter()
            .map(link_target)
            .collect::<Vec<_>>(),
        vec![(ConversationAgentLinkKind::Branch, "fork")]
    );
    assert_eq!(
        main.agent_relations.children[0]
            .session
            .as_ref()
            .map(|session| session.title.as_str()),
        Some("prompt u1")
    );
    assert_eq!(main.session.branch_count, 1);

    let fork = conversation::load_detail(&conn, home, "claude", "fork").unwrap();
    let parent = fork.agent_relations.parent.as_ref().unwrap();
    assert_eq!(
        link_target(parent),
        (ConversationAgentLinkKind::Branch, "main")
    );
    assert!(parent.session.is_some());
}

#[test]
fn subagents_and_branches_are_counted_separately() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "main.jsonl", &chain("main", &["u1", "u2"], 0));
    write_session(
        home,
        "fork.jsonl",
        &[
            line("fork", "u1", None, 0, "prompt u1"),
            line("fork", "y2", Some("u1"), 40, "branch here"),
        ],
    );
    let mut subagent = line("main", "s1", None, 5, "inspect the repo");
    subagent["agentId"] = json!("agent-a1");
    subagent["isSidechain"] = json!(true);
    write_session(home, "main/subagents/agent-a1.jsonl", &[subagent]);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let rows = catalog(&conn);
    let main_row = row(&rows, "main");
    assert_eq!(
        (main_row.branch_count, main_row.subagent_count),
        (1, 1),
        "catalog keeps branch and subagent counts apart"
    );

    let main = conversation::load_detail(&conn, home, "claude", "main").unwrap();
    let mut kinds = main
        .agent_relations
        .children
        .iter()
        .map(link_target)
        .collect::<Vec<_>>();
    kinds.sort_by_key(|(_, id)| id.to_string());
    assert_eq!(
        kinds,
        vec![
            (ConversationAgentLinkKind::Subagent, "agent-a1"),
            (ConversationAgentLinkKind::Branch, "fork"),
        ]
    );
    let subagent = conversation::load_detail(&conn, home, "claude", "agent-a1").unwrap();
    assert_eq!(
        subagent.agent_relations.parent.as_ref().map(link_target),
        Some((ConversationAgentLinkKind::Subagent, "main"))
    );
}

#[test]
fn appended_divergence_unfolds_a_copy_into_a_branch() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3"], 10),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();
    assert_eq!(catalog_ids(&conn), vec!["resumed".to_string()]);

    // 旧会话又接着聊了，不再是新会话的前缀：两份都单列，新会话是旧会话的分支。
    append_session(
        home,
        "original.jsonl",
        &[line(
            "original",
            "z3",
            Some("u2"),
            50,
            "continue the old one",
        )],
    );
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(
        catalog_ids(&conn),
        vec!["original".to_string(), "resumed".to_string()]
    );
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "original").branch_count, 1);
    let resumed = conversation::load_detail(&conn, home, "claude", "resumed").unwrap();
    assert_eq!(
        resumed.agent_relations.parent.as_ref().map(link_target),
        Some((ConversationAgentLinkKind::Branch, "original"))
    );
}

fn subagent_of(parent_session: &str, agent: &str, minute: u32) -> Value {
    let mut subagent = line(parent_session, "s1", None, minute, "inspect the repo");
    subagent["agentId"] = json!(agent);
    subagent["isSidechain"] = json!(true);
    subagent
}

#[test]
fn subagents_of_a_folded_copy_count_and_navigate_on_its_keeper() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "original/subagents/agent-a1.jsonl",
        &[subagent_of("original", "agent-a1", 1)],
    );
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3"], 0),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(catalog_ids(&conn), vec!["resumed".to_string()]);
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "resumed").subagent_count, 1);

    let resumed = conversation::load_detail(&conn, home, "claude", "resumed").unwrap();
    assert_eq!(resumed.session.subagent_count, 1);
    let child = resumed
        .agent_relations
        .children
        .iter()
        .find(|link| link.session_id.as_deref() == Some("agent-a1"))
        .expect("keeper lists the folded copy's subagent");
    assert_eq!(child.kind, ConversationAgentLinkKind::Subagent);
    assert!(child.session.is_some(), "the subagent link opens");

    let subagent = conversation::load_detail(&conn, home, "claude", "agent-a1").unwrap();
    let parent = subagent.agent_relations.parent.as_ref().unwrap();
    assert_eq!(
        link_target(parent),
        (ConversationAgentLinkKind::Subagent, "resumed")
    );
    assert!(
        parent.session.is_some(),
        "back navigation lands on a listed session"
    );
}

#[test]
fn opening_a_folded_copy_points_at_the_session_it_folded_into() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3"], 0),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let folded = conversation::load_detail(&conn, home, "claude", "original").unwrap();
    assert_eq!(
        folded
            .agent_relations
            .folded_into
            .as_ref()
            .map(|session| session.session_id.as_str()),
        Some("resumed")
    );
    let keeper = conversation::load_detail(&conn, home, "claude", "resumed").unwrap();
    assert!(keeper.agent_relations.folded_into.is_none());
}

#[test]
fn compaction_continuation_in_a_new_file_is_not_a_branch() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "before.jsonl", &chain("before", &["u1", "u2"], 0));
    let boundary = json!({
        "type": "system",
        "subtype": "compact_boundary",
        "sessionId": "after",
        "timestamp": "2026-09-01T10:30:00Z",
        "uuid": "c1",
        "parentUuid": null,
        "logicalParentUuid": "u2",
        "content": "Conversation compacted"
    });
    write_session(
        home,
        "after.jsonl",
        &[boundary, line("after", "c2", Some("c1"), 31, "go on")],
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(
        catalog_ids(&conn),
        vec!["after".to_string(), "before".to_string()]
    );
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "before").branch_count, 0);
    let after = conversation::load_detail(&conn, home, "claude", "after").unwrap();
    assert!(after.agent_relations.parent.is_none());
}

#[test]
fn one_session_split_across_files_still_folds_its_prefix_copy() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    // 文件名顺序与消息顺序相反：后半段的文件先被读到。
    let mut later = chain("split", &["u1", "u2", "u3", "u4"], 0);
    let earlier = later.drain(..2).collect::<Vec<_>>();
    write_session(home, "a-later/split.jsonl", &later);
    write_session(home, "b-earlier/split.jsonl", &earlier);
    write_session(home, "copy.jsonl", &chain("copy", &["u1", "u2"], 0));
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(catalog_ids(&conn), vec!["split".to_string()]);
    let rows = catalog(&conn);
    assert_eq!(row(&rows, "split").branch_count, 0);
}

#[test]
fn unchanged_refresh_keeps_family_links() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3"], 0),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    assert_eq!(catalog_ids(&conn), vec!["resumed".to_string()]);
}

#[test]
fn removed_keeper_brings_the_folded_copy_back() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "original.jsonl", &chain("original", &["u1", "u2"], 0));
    write_session(
        home,
        "resumed.jsonl",
        &chain("resumed", &["u1", "u2", "u3"], 10),
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();
    assert_eq!(catalog_ids(&conn), vec!["resumed".to_string()]);

    std::fs::remove_file(home.join(PROJECT).join("resumed.jsonl")).unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let ids = catalog(&conn)
        .into_iter()
        .filter(|row| row.file_available)
        .map(|row| row.session_id)
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["original".to_string()]);
}

#[test]
fn programmatic_prompt_marker_survives_the_event_index() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(
        home,
        "marked.jsonl",
        &[
            line("marked", "u1", None, 0, "real question"),
            line(
                "marked",
                "u2",
                Some("u1"),
                1,
                "<system-reminder>\nplan mode is on\n</system-reminder>",
            ),
        ],
    );
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let page = conversation::load_events(
        &conn,
        home,
        "claude",
        "marked",
        ConversationEventAnchor::First,
        50,
    )
    .unwrap();
    let origins = page
        .events
        .iter()
        .filter(|event| event.kind == ConversationEventKind::Message)
        .map(|event| {
            (
                event.text.clone().unwrap_or_default(),
                event.prompt_origin.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        origins,
        vec![
            ("real question".to_string(), None),
            (
                "<system-reminder>\nplan mode is on\n</system-reminder>".to_string(),
                Some("system_reminder".to_string()),
            ),
        ]
    );
    let detail = conversation::load_detail(&conn, home, "claude", "marked").unwrap();
    assert_eq!(detail.session.title, "real question");
}

#[test]
fn legacy_agent_payloads_deserialize_as_subagents_with_zero_counts() {
    let link: ConversationAgentLink = serde_json::from_value(json!({
        "relationship_id": "call-1",
        "session_id": "child",
        "launch_event_id": "call-1",
        "status": "linked",
        "session": null
    }))
    .unwrap();
    assert_eq!(link.kind, ConversationAgentLinkKind::Subagent);

    let row: ConversationSessionRow = serde_json::from_value(json!({
        "source": "claude",
        "session_id": "s",
        "title": "t",
        "project": "/p",
        "model": "",
        "started_at": "",
        "ended_at": "",
        "source_file": "/p/s.jsonl",
        "source_files": [],
        "capabilities": [],
        "support_status": "experimental",
        "file_available": true
    }))
    .unwrap();
    assert_eq!((row.branch_count, row.subagent_count), (0, 0));
}

#[test]
fn legacy_agent_metadata_rows_still_link_subagents() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_session(home, "main.jsonl", &chain("main", &["u1", "u2"], 0));
    let mut subagent = line("main", "s1", None, 5, "inspect the repo");
    subagent["agentId"] = json!("agent-a1");
    write_session(home, "main/subagents/agent-a1.jsonl", &[subagent]);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();
    // 老版本写下的 agent 元数据：缺字段、或干脆是空对象。
    conn.execute_batch(
        r#"
        UPDATE conversation_sessions SET agent_metadata_json = '{"parent_session_ids":["main"]}'
            WHERE session_id = 'agent-a1';
        UPDATE conversation_sessions SET agent_metadata_json = '{}' WHERE session_id = 'main';
        "#,
    )
    .unwrap();

    let rows = catalog(&conn);
    assert_eq!(row(&rows, "main").subagent_count, 1);
    let main = conversation::load_detail(&conn, home, "claude", "main").unwrap();
    assert_eq!(
        main.agent_relations
            .children
            .iter()
            .map(link_target)
            .collect::<Vec<_>>(),
        vec![(ConversationAgentLinkKind::Subagent, "agent-a1")]
    );
}
