//! 推送入库时同步维护检索文本、工具行为预聚合和上下文噪音条目。
//!
//! 与会话行同一事务。查询行为统计和噪音排行只读这些表，不再展开 `sessions.events`。

use std::collections::{HashMap, HashSet};

use push_protocol::{ContextKind, ContextLayer, EventKind, SessionPayload};
use serde::Serialize;
use sqlx::types::Json;
use sqlx::PgConnection;

use crate::error::AppError;

const SEARCH_TEXT_LIMIT: usize = 200_000;

#[derive(Debug, Serialize)]
struct ToolCount {
    name: String,
    calls: i64,
    failures: i64,
}

struct ContextRow {
    class: &'static str,
    kind: String,
    item_id: String,
    label: String,
}

pub fn search_text(session: &SessionPayload) -> String {
    let mut parts = Vec::with_capacity(session.events.len() + 1);
    parts.push(session.title.clone());
    for event in &session.events {
        if let Some(text) = event.text.as_deref().filter(|text| !text.is_empty()) {
            parts.push(text.to_string());
        }
        if let Some(name) = event.name.as_deref().filter(|name| !name.is_empty()) {
            parts.push(name.to_string());
        }
    }
    let mut text = parts.join(" ");
    let mut end = text.len().min(SEARCH_TEXT_LIMIT);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

fn tool_name(name: &Option<String>) -> String {
    name.as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("未命名")
        .to_string()
}

fn tool_counts(session: &SessionPayload) -> (i64, i64, i64, Vec<ToolCount>) {
    let mut calls = 0_i64;
    let mut failures = 0_i64;
    let mut other_errors = 0_i64;
    let mut by_name: HashMap<String, (i64, i64)> = HashMap::new();
    for event in &session.events {
        match event.kind {
            EventKind::ToolCall => {
                calls += 1;
                by_name.entry(tool_name(&event.name)).or_default().0 += 1;
            }
            EventKind::Error if event.actor == Some(push_protocol::EventActor::Tool) => {
                failures += 1;
                by_name.entry(tool_name(&event.name)).or_default().1 += 1;
            }
            EventKind::Error => other_errors += 1,
            _ => {}
        }
    }
    let mut tools: Vec<ToolCount> = by_name
        .into_iter()
        .map(|(name, (calls, failures))| ToolCount {
            name,
            calls,
            failures,
        })
        .collect();
    tools.sort_by(|a, b| {
        b.calls
            .cmp(&a.calls)
            .then(b.failures.cmp(&a.failures))
            .then(a.name.cmp(&b.name))
    });
    (calls, failures, other_errors, tools)
}

fn context_rows(session: &SessionPayload) -> Vec<ContextRow> {
    let Some(manifest) = session.context_manifest.as_ref() else {
        return Vec::new();
    };
    let called: HashSet<&str> = session
        .events
        .iter()
        .filter(|event| event.kind == EventKind::ToolCall)
        .filter_map(|event| event.name.as_deref())
        .collect();
    let injected: HashSet<&str> = manifest
        .items
        .iter()
        .filter(|item| item.layer == ContextLayer::Injected)
        .map(|item| item.id.as_str())
        .collect();
    let mut rows = Vec::new();
    for item in &manifest.items {
        if !matches!(item.kind, ContextKind::McpServer | ContextKind::Skill) {
            continue;
        }
        let called_this = called.contains(item.label.as_str()) || called.contains(item.id.as_str());
        let class = match item.layer {
            ContextLayer::Injected if !called_this => "unused_injected",
            ContextLayer::OnDiskPossible
                if item.is_unused_install || !injected.contains(item.id.as_str()) =>
            {
                "on_disk_unused"
            }
            _ => continue,
        };
        rows.push(ContextRow {
            class,
            kind: serde_json::to_value(item.kind)
                .ok()
                .and_then(|value| value.as_str().map(str::to_string))
                .unwrap_or_default(),
            item_id: item.id.clone(),
            label: if item.label.is_empty() {
                item.id.clone()
            } else {
                item.label.clone()
            },
        });
    }
    rows
}

/// 覆盖这一场会话的派生行。调用方持有写入会话的同一个事务。
pub async fn sync(
    conn: &mut PgConnection,
    session_pk: i64,
    session: &SessionPayload,
) -> Result<(), AppError> {
    let text = search_text(session);
    sqlx::query("UPDATE sessions SET search_text = $2 WHERE id = $1")
        .bind(session_pk)
        .bind(text)
        .execute(&mut *conn)
        .await?;
    let (calls, failures, other_errors, tools) = tool_counts(session);
    sqlx::query(
        "INSERT INTO session_tool_stats (session_pk, tool_calls, tool_failures, other_errors, tools)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (session_pk) DO UPDATE SET
             tool_calls = EXCLUDED.tool_calls,
             tool_failures = EXCLUDED.tool_failures,
             other_errors = EXCLUDED.other_errors,
             tools = EXCLUDED.tools",
    )
    .bind(session_pk)
    .bind(calls)
    .bind(failures)
    .bind(other_errors)
    .bind(Json(tools))
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM session_context_items WHERE session_pk = $1")
        .bind(session_pk)
        .execute(&mut *conn)
        .await?;
    for row in context_rows(session) {
        sqlx::query(
            "INSERT INTO session_context_items (session_pk, class, kind, item_id, label)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (session_pk, class, kind, item_id) DO UPDATE SET label = EXCLUDED.label",
        )
        .bind(session_pk)
        .bind(row.class)
        .bind(row.kind)
        .bind(row.item_id)
        .bind(row.label)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
