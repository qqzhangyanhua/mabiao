use std::path::Path;

use crate::conversation::for_session;
use crate::domain::{
    ConversationContextItem, ConversationContextKind, ConversationContextLayer,
    ConversationContextLoadMode, ConversationSessionRow, Source,
};
use crate::instructions::cli_context_disk;

const SECRET: &str = "RULEBODY482";

fn write_text(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn session(project: &Path) -> ConversationSessionRow {
    ConversationSessionRow {
        project: project.to_string_lossy().into_owned(),
        ended_at: "2000-01-01T00:00:00Z".to_string(),
        source_file: String::new(),
        ..ConversationSessionRow::default()
    }
}

fn observed(kind: ConversationContextKind, id: &str) -> ConversationContextItem {
    ConversationContextItem {
        layer: ConversationContextLayer::Observed,
        kind,
        id: id.to_string(),
        label: id.to_string(),
        path: None,
        load_mode: Some(ConversationContextLoadMode::Observed),
        injection_status: None,
        char_count: None,
        is_noise: false,
        is_unused_install: false,
        meta: None,
    }
}

#[test]
fn claude_disk_list_stays_possible_and_does_not_invent_injection() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write_text(
        &home.path().join(".claude/CLAUDE.md"),
        &format!("甲乙\n{SECRET}"),
    );
    write_text(
        &home.path().join(".claude/rules/style.md"),
        "---\nglobs: src/**\n---\n只在命中路径加载\n",
    );
    write_text(
        &home.path().join(".claude/skills/deploy/SKILL.md"),
        "name: deploy\n",
    );
    write_text(
        &home.path().join(".claude.json"),
        r#"{"mcpServers":{"docs":{"command":"old"}}}"#,
    );
    write_text(
        &project.path().join(".claude/settings.local.json"),
        r#"{"mcpServers":{"docs":{"command":"new","disabled":true}}}"#,
    );
    let canonical = project.path().canonicalize().unwrap();
    let wrote_memory = dashed_slug(&canonical)
        .map(|slug| {
            write_text(
                &home
                    .path()
                    .join(".claude/projects")
                    .join(slug)
                    .join("memory/MEMORY.md"),
                "memory\n",
            );
        })
        .is_some();

    let manifest = for_session(
        home.path(),
        Source::Claude,
        &session(project.path()),
        vec![
            observed(ConversationContextKind::McpServer, "docs"),
            observed(ConversationContextKind::Skill, "deploy"),
        ],
        None,
    )
    .unwrap();
    let dumped = serde_json::to_string(&manifest).unwrap();
    assert!(!dumped.contains(SECRET));
    assert!(manifest
        .items
        .iter()
        .all(|item| item.layer != ConversationContextLayer::Injected));
    assert_eq!(
        manifest.injected_note.as_deref(),
        Some("该来源未落盘首轮注入快照")
    );
    assert!(!manifest.has_injected_snapshot);
    assert!(!manifest.metrics_from_cache);
    assert!(!manifest.volume_is_estimate);
    assert!(manifest
        .items
        .iter()
        .any(|item| item.kind == ConversationContextKind::McpServer && item.id == "docs"));
    assert!(manifest
        .items
        .iter()
        .any(|item| item.kind == ConversationContextKind::Skill && item.id == "deploy"));

    let instruction = manifest
        .items
        .iter()
        .find(|item| item.id == "~/.claude/CLAUDE.md")
        .unwrap();
    assert_eq!(instruction.layer, ConversationContextLayer::OnDiskPossible);
    assert_eq!(
        instruction.char_count,
        Some("甲乙\nRULEBODY482".chars().count() as u64)
    );
    assert!(!instruction.is_unused_install);
    assert_eq!(
        instruction.meta.as_ref().unwrap()["changed_after_session"],
        true
    );

    let rule = manifest
        .items
        .iter()
        .find(|item| item.kind == ConversationContextKind::Rule)
        .unwrap();
    assert_eq!(rule.load_mode, Some(ConversationContextLoadMode::OnMatch));

    let skill = manifest
        .items
        .iter()
        .find(|item| item.id == "user:deploy")
        .unwrap();
    assert_eq!(skill.label, "deploy");
    assert_eq!(skill.load_mode, Some(ConversationContextLoadMode::OnDemand));
    assert!(skill.char_count.is_some());

    let docs: Vec<_> = manifest
        .items
        .iter()
        .filter(|item| {
            item.layer == ConversationContextLayer::OnDiskPossible && item.label == "docs"
        })
        .collect();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].id, "project:docs");
    assert!(docs[0].char_count.is_none());
    assert_eq!(docs[0].meta.as_ref().unwrap()["disabled"], true);
    assert_eq!(
        docs[0].meta.as_ref().unwrap()["config_path"],
        ".claude/settings.local.json"
    );
    if wrote_memory {
        assert!(manifest.items.iter().any(|item| item.id == "MEMORY.md"));
    }
}

#[test]
fn codex_override_hides_agents_and_project_mcp_wins() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write_text(&home.path().join(".codex/AGENTS.override.md"), "override\n");
    write_text(&home.path().join(".codex/AGENTS.md"), SECRET);
    write_text(&home.path().join(".codex/rules/nope.md"), SECRET);
    write_text(
        &home.path().join(".codex/config.toml"),
        "[mcp_servers.docs]\nenabled = true\n",
    );
    write_text(
        &project.path().join(".codex/config.toml"),
        "[mcp_servers.docs]\nenabled = false\n",
    );
    write_text(
        &home.path().join(".codex/skills/review/SKILL.md"),
        "review\n",
    );

    let items = cli_context_disk::scan(Source::Codex, home.path(), project.path());
    let dumped = serde_json::to_string(&items).unwrap();
    assert!(!dumped.contains(SECRET));
    assert!(items
        .iter()
        .any(|item| item.id == "~/.codex/AGENTS.override.md"));
    assert!(!items
        .iter()
        .any(|item| item.id.contains("AGENTS.md") && !item.id.contains("override")));
    assert!(!items.iter().any(|item| item.id.contains("rules")));
    let docs: Vec<_> = items.iter().filter(|item| item.label == "docs").collect();
    assert_eq!(docs.len(), 1);
    assert_eq!(
        docs[0].meta.as_ref().unwrap()["config_path"],
        ".codex/config.toml"
    );
    assert_eq!(docs[0].meta.as_ref().unwrap()["disabled"], true);
    assert!(items.iter().any(|item| item.id == "user:review"));
}

#[test]
fn opencode_falls_back_to_claude_and_later_mcp_wins() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write_text(&home.path().join(".claude/CLAUDE.md"), "claude fallback\n");
    write_text(&project.path().join("AGENTS.md"), "project agents\n");
    write_text(&project.path().join(".opencode/AGENTS.md"), SECRET);
    write_text(
        &home.path().join(".config/opencode/opencode.json"),
        r#"{"mcp":{"docs":{"command":"old"}}}"#,
    );
    write_text(
        &project.path().join(".opencode/opencode.json"),
        r#"{"mcpServers":{"docs":{"command":"new"}}}"#,
    );

    let manifest = for_session(
        home.path(),
        Source::Opencode,
        &session(project.path()),
        Vec::new(),
        None,
    )
    .unwrap();
    let dumped = serde_json::to_string(&manifest).unwrap();
    assert!(!dumped.contains(SECRET));
    assert_eq!(
        manifest.injected_note.as_deref(),
        Some("该来源未落盘首轮注入快照")
    );
    assert!(manifest.items.iter().any(|item| {
        item.id == "~/.claude/CLAUDE.md" && item.meta.as_ref().unwrap()["config_scope"] == "claude"
    }));
    assert!(manifest.items.iter().any(|item| item.id == "AGENTS.md"));
    assert!(!manifest
        .items
        .iter()
        .any(|item| item.id.contains(".opencode/AGENTS.md")));
    let docs: Vec<_> = manifest
        .items
        .iter()
        .filter(|item| {
            item.layer == ConversationContextLayer::OnDiskPossible && item.label == "docs"
        })
        .collect();
    assert_eq!(docs.len(), 1);
    assert_eq!(
        docs[0].meta.as_ref().unwrap()["config_path"],
        ".opencode/opencode.json"
    );
}

#[test]
fn cursor_without_snapshot_stays_degraded_and_grok_keeps_unused_installs() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let cursor = for_session(
        home.path(),
        Source::CursorAgent,
        &session(project.path()),
        Vec::new(),
        None,
    )
    .unwrap();
    let note = cursor.injected_note.unwrap();
    assert!(note.contains("40 天"));
    assert!(!note.contains("未落盘首轮注入快照"));
    assert!(cursor.volume_is_estimate);
    assert!(cursor.items.iter().all(|item| !item.is_unused_install));

    write_text(
        &home.path().join(".grok/skills/deploy/SKILL.md"),
        "deploy\n",
    );
    let grok = for_session(
        home.path(),
        Source::Grok,
        &session(project.path()),
        Vec::new(),
        None,
    )
    .unwrap();
    assert!(grok.has_injected_snapshot);
    assert!(grok.items.iter().any(|item| {
        item.layer == ConversationContextLayer::OnDiskPossible
            && item.kind == ConversationContextKind::Skill
            && item.is_unused_install
    }));
}

fn dashed_slug(path: &Path) -> Option<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.split('/').any(|part| part.contains('-')) {
        return None;
    }
    Some(text.trim_start_matches('/').replace('/', "-"))
}
