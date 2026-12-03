//! Claude / Codex / OpenCode 的 MCP 配置读取。同名后者覆盖前者。不放文件正文。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::domain::{ConversationContextItem, ConversationContextKind, ConversationContextLayer};

use super::super::project_walk::file_stat;

pub(super) fn insert_json_mcp(
    out: &mut BTreeMap<String, ConversationContextItem>,
    path: &Path,
    scope: &str,
    display: &str,
) {
    insert_mcp_object(out, path, scope, display, &["mcpServers"]);
}

pub(super) fn insert_opencode_mcp(
    out: &mut BTreeMap<String, ConversationContextItem>,
    path: &Path,
    scope: &str,
    display: &str,
) {
    insert_mcp_object(out, path, scope, display, &["mcp", "mcpServers"]);
}

fn insert_mcp_object(
    out: &mut BTreeMap<String, ConversationContextItem>,
    path: &Path,
    scope: &str,
    display: &str,
    keys: &[&str],
) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let Some(servers) = keys
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_object))
    else {
        return;
    };
    let (byte_size, modified_at) = file_stat(path).unwrap_or((0, None));
    for (name, spec) in servers {
        if name.is_empty() {
            continue;
        }
        out.insert(
            name.clone(),
            mcp_item(
                name,
                path,
                scope,
                display,
                byte_size,
                modified_at.clone(),
                spec,
            ),
        );
    }
}

pub(super) fn insert_toml_mcp(
    out: &mut BTreeMap<String, ConversationContextItem>,
    path: &Path,
    scope: &str,
    display: &str,
) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return;
    };
    let Some(servers) = value.get("mcp_servers").and_then(toml::Value::as_table) else {
        return;
    };
    let (byte_size, modified_at) = file_stat(path).unwrap_or((0, None));
    for (name, spec) in servers {
        if name.is_empty() {
            continue;
        }
        let enabled = spec
            .get("enabled")
            .and_then(toml::Value::as_bool)
            .unwrap_or(true);
        let spec = serde_json::json!({ "enabled": enabled });
        out.insert(
            name.clone(),
            mcp_item(
                name,
                path,
                scope,
                display,
                byte_size,
                modified_at.clone(),
                &spec,
            ),
        );
    }
}

fn mcp_item(
    name: &str,
    path: &Path,
    scope: &str,
    display: &str,
    byte_size: u64,
    modified_at: Option<String>,
    spec: &Value,
) -> ConversationContextItem {
    let disabled = spec.get("disabled") == Some(&Value::Bool(true))
        || spec.get("enabled") == Some(&Value::Bool(false));
    let mut meta = serde_json::Map::new();
    meta.insert("byte_size".into(), serde_json::json!(byte_size));
    if let Some(modified_at) = modified_at {
        meta.insert("modified_at".into(), serde_json::json!(modified_at));
    }
    meta.insert("config_scope".into(), serde_json::json!(scope));
    meta.insert("config_path".into(), serde_json::json!(display));
    if disabled {
        meta.insert("disabled".into(), serde_json::json!(true));
    }
    ConversationContextItem {
        layer: ConversationContextLayer::OnDiskPossible,
        kind: ConversationContextKind::McpServer,
        id: format!("{scope}:{name}"),
        label: name.to_string(),
        path: Some(path.to_string_lossy().into_owned()),
        load_mode: None,
        injection_status: None,
        char_count: None,
        is_noise: false,
        is_unused_install: false,
        meta: Some(Value::Object(meta)),
    }
}
