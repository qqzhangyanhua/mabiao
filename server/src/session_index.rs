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
    kind: &'static str,
    item_id: String,
    label: String,
}

pub fn search_text(session: &SessionPayload) -> String {
    // 边拼边截断在 200 KB 以内，避免先为 60 MB 长会话 join 出巨型 String 再截断。
    let mut out = String::with_capacity(session.title.len().min(SEARCH_TEXT_LIMIT));
    push_bounded(&mut out, &session.title, false);
    for event in &session.events {
        if out.len() >= SEARCH_TEXT_LIMIT {
            break;
        }
        if let Some(text) = event.text.as_deref().filter(|text| !text.is_empty()) {
            push_bounded(&mut out, text, true);
        }
        if out.len() >= SEARCH_TEXT_LIMIT {
            break;
        }
        if let Some(name) = event.name.as_deref().filter(|name| !name.is_empty()) {
            push_bounded(&mut out, name, true);
        }
    }
    out
}

fn push_bounded(out: &mut String, piece: &str, prepend_space: bool) {
    if prepend_space {
        if out.len() >= SEARCH_TEXT_LIMIT {
            return;
        }
        out.push(' ');
    }
    let remaining = SEARCH_TEXT_LIMIT.saturating_sub(out.len());
    if remaining == 0 {
        return;
    }
    if piece.len() <= remaining {
        out.push_str(piece);
    } else {
        let mut end = remaining;
        while end > 0 && !piece.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&piece[..end]);
    }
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
        let kind = match item.kind {
            ContextKind::McpServer => "mcp_server",
            ContextKind::Skill => "skill",
            _ => continue,
        };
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
            kind,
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

/// 覆盖这一场会话的派生行（`sessions.search_text` 已在 `sessions::upsert` 一次写入，不再二次 UPDATE）。
/// 调用方持有写入会话的同一个事务。
pub async fn sync(
    conn: &mut PgConnection,
    session_pk: i64,
    session: &SessionPayload,
) -> Result<(), AppError> {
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
    let rows = context_rows(session);
    if !rows.is_empty() {
        // 先按 (class, kind, item_id) 去重，使 UNNEST 单次批量写入与原逐行 ON CONFLICT DO UPDATE 等价。
        let mut deduped: HashMap<(&'static str, &'static str, &str), usize> =
            HashMap::with_capacity(rows.len());
        let mut classes: Vec<&str> = Vec::with_capacity(rows.len());
        let mut kinds: Vec<&str> = Vec::with_capacity(rows.len());
        let mut item_ids: Vec<&str> = Vec::with_capacity(rows.len());
        let mut labels: Vec<&str> = Vec::with_capacity(rows.len());
        for row in &rows {
            let key = (row.class, row.kind, row.item_id.as_str());
            if let Some(&idx) = deduped.get(&key) {
                labels[idx] = row.label.as_str();
            } else {
                let idx = classes.len();
                deduped.insert(key, idx);
                classes.push(row.class);
                kinds.push(row.kind);
                item_ids.push(row.item_id.as_str());
                labels.push(row.label.as_str());
            }
        }
        sqlx::query(
            "INSERT INTO session_context_items (session_pk, class, kind, item_id, label)
             SELECT $1, v.class, v.kind, v.item_id, v.label
             FROM UNNEST($2::text[], $3::text[], $4::text[], $5::text[])
                  AS v(class, kind, item_id, label)
             ON CONFLICT (session_pk, class, kind, item_id) DO UPDATE SET label = EXCLUDED.label",
        )
        .bind(session_pk)
        .bind(&classes)
        .bind(&kinds)
        .bind(&item_ids)
        .bind(&labels)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
