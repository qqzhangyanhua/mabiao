//! Claude Code、Codex、OpenCode 的「可能生效」磁盘扫描。
//!
//! 这三家不在会话里落盘首轮注入快照。本模块只列用户级与会话项目目录里、
//! 按各自加载链会读的指令、规则、Skill 与 MCP。同名 MCP 后者覆盖前者。
//! 不把文件正文放进返回值。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::project::decode_dashed_dir;
use crate::domain::{
    ConversationContextItem, ConversationContextKind, ConversationContextLayer,
    ConversationContextLoadMode, Source,
};

use super::project_walk::{file_stat, is_skill_file, walk_files};

#[path = "cli_context_mcp.rs"]
mod mcp;
use mcp::{insert_json_mcp, insert_opencode_mcp, insert_toml_mcp};

pub(crate) fn scan(source: Source, home: &Path, project: &Path) -> Vec<ConversationContextItem> {
    match source {
        Source::Claude => scan_claude(home, project),
        Source::Codex => scan_codex(home, project),
        Source::Opencode => scan_opencode(home, project),
        _ => Vec::new(),
    }
}

fn scan_claude(home: &Path, project: &Path) -> Vec<ConversationContextItem> {
    let mut items = Vec::new();
    push_file(
        &mut items,
        ConversationContextKind::Instruction,
        &home.join(".claude/CLAUDE.md"),
        "~/.claude/CLAUDE.md",
        "user",
        Some(ConversationContextLoadMode::Always),
    );
    push_rules(
        &mut items,
        &home.join(".claude/rules"),
        "user",
        "~/.claude/rules",
    );
    push_skills(&mut items, &home.join(".claude/skills"), "user");
    if let Some(path) = claude_memory_file(home, project) {
        push_file(
            &mut items,
            ConversationContextKind::Instruction,
            &path,
            "MEMORY.md",
            "project",
            Some(ConversationContextLoadMode::Always),
        );
    }

    let mut mcp = BTreeMap::<String, ConversationContextItem>::new();
    insert_json_mcp(
        &mut mcp,
        &home.join(".claude.json"),
        "user",
        "~/.claude.json",
    );
    insert_json_mcp(
        &mut mcp,
        &home.join(".claude/settings.json"),
        "user",
        "~/.claude/settings.json",
    );
    if project_ready(project) {
        for name in ["CLAUDE.md", "CLAUDE.local.md"] {
            push_file(
                &mut items,
                ConversationContextKind::Instruction,
                &project.join(name),
                name,
                "project",
                Some(ConversationContextLoadMode::Always),
            );
        }
        push_file(
            &mut items,
            ConversationContextKind::Instruction,
            &project.join(".claude/CLAUDE.md"),
            ".claude/CLAUDE.md",
            "project",
            Some(ConversationContextLoadMode::Always),
        );
        push_rules(
            &mut items,
            &project.join(".claude/rules"),
            "project",
            ".claude/rules",
        );
        push_skills(&mut items, &project.join(".claude/skills"), "project");
        insert_json_mcp(&mut mcp, &project.join(".mcp.json"), "project", ".mcp.json");
        insert_json_mcp(
            &mut mcp,
            &project.join(".claude/settings.json"),
            "project",
            ".claude/settings.json",
        );
        insert_json_mcp(
            &mut mcp,
            &project.join(".claude/settings.local.json"),
            "project",
            ".claude/settings.local.json",
        );
    }
    items.extend(mcp.into_values());
    items
}

fn scan_codex(home: &Path, project: &Path) -> Vec<ConversationContextItem> {
    let mut items = Vec::new();
    push_agents_pair(&mut items, &home.join(".codex"), "user", "~/.codex");
    push_skills(&mut items, &home.join(".codex/skills"), "user");
    let mut mcp = BTreeMap::<String, ConversationContextItem>::new();
    insert_toml_mcp(
        &mut mcp,
        &home.join(".codex/config.toml"),
        "user",
        "~/.codex/config.toml",
    );
    if project_ready(project) {
        push_agents_pair(&mut items, project, "project", "");
        push_skills(&mut items, &project.join(".codex/skills"), "project");
        push_skills(&mut items, &project.join(".agents/skills"), "project");
        insert_toml_mcp(
            &mut mcp,
            &project.join(".codex/config.toml"),
            "project",
            ".codex/config.toml",
        );
    }
    items.extend(mcp.into_values());
    items
}

fn scan_opencode(home: &Path, project: &Path) -> Vec<ConversationContextItem> {
    let mut items = Vec::new();
    let user_agents = home.join(".config/opencode/AGENTS.md");
    if user_agents.is_file() {
        push_file(
            &mut items,
            ConversationContextKind::Instruction,
            &user_agents,
            "~/.config/opencode/AGENTS.md",
            "user",
            Some(ConversationContextLoadMode::Always),
        );
    } else {
        push_file(
            &mut items,
            ConversationContextKind::Instruction,
            &home.join(".claude/CLAUDE.md"),
            "~/.claude/CLAUDE.md",
            "claude",
            Some(ConversationContextLoadMode::Always),
        );
    }
    push_skills(&mut items, &home.join(".config/opencode/skills"), "user");
    push_skills(&mut items, &home.join(".claude/skills"), "claude");
    let mut mcp = BTreeMap::<String, ConversationContextItem>::new();
    insert_opencode_mcp(
        &mut mcp,
        &home.join(".config/opencode/opencode.json"),
        "user",
        "~/.config/opencode/opencode.json",
    );
    if project_ready(project) {
        push_file(
            &mut items,
            ConversationContextKind::Instruction,
            &project.join("AGENTS.md"),
            "AGENTS.md",
            "project",
            Some(ConversationContextLoadMode::Always),
        );
        push_skills(&mut items, &project.join(".opencode/skills"), "project");
        push_skills(&mut items, &project.join(".claude/skills"), "claude");
        insert_opencode_mcp(
            &mut mcp,
            &project.join("opencode.json"),
            "project",
            "opencode.json",
        );
        insert_opencode_mcp(
            &mut mcp,
            &project.join(".opencode/opencode.json"),
            "project",
            ".opencode/opencode.json",
        );
    }
    items.extend(mcp.into_values());
    items
}

fn project_ready(project: &Path) -> bool {
    !project.as_os_str().is_empty() && project.is_dir()
}

/// `AGENTS.override.md` 在时原生只读 override，被挡住的 `AGENTS.md` 不进清单。
fn push_agents_pair(
    items: &mut Vec<ConversationContextItem>,
    dir: &Path,
    scope: &str,
    prefix: &str,
) {
    let override_path = dir.join("AGENTS.override.md");
    if override_path.is_file() {
        let display = join_display(prefix, "AGENTS.override.md");
        push_file(
            items,
            ConversationContextKind::Instruction,
            &override_path,
            &display,
            scope,
            Some(ConversationContextLoadMode::Always),
        );
        return;
    }
    let display = join_display(prefix, "AGENTS.md");
    push_file(
        items,
        ConversationContextKind::Instruction,
        &dir.join("AGENTS.md"),
        &display,
        scope,
        Some(ConversationContextLoadMode::Always),
    );
}

fn join_display(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

fn push_rules(
    items: &mut Vec<ConversationContextItem>,
    dir: &Path,
    scope: &str,
    display_root: &str,
) {
    for path in walk_files(dir, Path::new(""), 4, is_rule_file) {
        let rel = rel_posix(dir, &path);
        let display = format!("{display_root}/{rel}");
        let mode = fs::read_to_string(&path)
            .ok()
            .map(|text| rule_load_mode(&text))
            .unwrap_or(ConversationContextLoadMode::Always);
        push_file(
            items,
            ConversationContextKind::Rule,
            &path,
            &display,
            scope,
            Some(mode),
        );
    }
}

fn push_skills(items: &mut Vec<ConversationContextItem>, dir: &Path, scope: &str) {
    for path in walk_files(dir, Path::new(""), 4, is_skill_file) {
        let name = skill_name(&path);
        let id = format!("{scope}:{name}");
        push_file(
            items,
            ConversationContextKind::Skill,
            &path,
            &id,
            scope,
            Some(ConversationContextLoadMode::OnDemand),
        );
    }
}

fn is_rule_file(name: &str) -> bool {
    name.ends_with(".md") || name.ends_with(".mdc")
}

fn skill_name(path: &Path) -> String {
    path.parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("skills"))
        .unwrap_or("SKILL.md")
        .to_string()
}

fn rule_load_mode(text: &str) -> ConversationContextLoadMode {
    let Some(front) = frontmatter(text) else {
        return ConversationContextLoadMode::Always;
    };
    if front.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("paths:") || line.starts_with("globs:")
    }) {
        ConversationContextLoadMode::OnMatch
    } else {
        ConversationContextLoadMode::Always
    }
}

fn frontmatter(text: &str) -> Option<&str> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = body.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

fn claude_memory_file(home: &Path, project: &Path) -> Option<PathBuf> {
    if !project_ready(project) {
        return None;
    }
    let project = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let entries = fs::read_dir(home.join(".claude/projects")).ok()?;
    for entry in entries.flatten() {
        let slug = entry.file_name();
        let decoded = decode_dashed_dir(&slug.to_string_lossy());
        if Path::new(&decoded) != project {
            continue;
        }
        let memory = entry.path().join("memory/MEMORY.md");
        if memory.is_file() {
            return Some(memory);
        }
    }
    None
}

fn push_file(
    items: &mut Vec<ConversationContextItem>,
    kind: ConversationContextKind,
    path: &Path,
    id: &str,
    scope: &str,
    load_mode: Option<ConversationContextLoadMode>,
) {
    let Some((byte_size, modified_at)) = file_stat(path) else {
        return;
    };
    let char_count = fs::read_to_string(path)
        .ok()
        .map(|text| text.chars().count() as u64);
    let label = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(id)
        .to_string();
    let label = if kind == ConversationContextKind::Skill {
        id.split_once(':')
            .map(|(_, name)| name.to_string())
            .unwrap_or(label)
    } else {
        label
    };
    let mut meta = serde_json::Map::new();
    meta.insert("byte_size".into(), serde_json::json!(byte_size));
    if let Some(modified_at) = modified_at {
        meta.insert("modified_at".into(), serde_json::json!(modified_at));
    }
    meta.insert("config_scope".into(), serde_json::json!(scope));
    meta.insert("display_path".into(), serde_json::json!(id));
    items.push(ConversationContextItem {
        layer: ConversationContextLayer::OnDiskPossible,
        kind,
        id: id.to_string(),
        label,
        path: Some(path.to_string_lossy().into_owned()),
        load_mode,
        injection_status: None,
        char_count,
        is_noise: false,
        is_unused_install: false,
        meta: Some(Value::Object(meta)),
    });
}

fn rel_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
