//! 会话体检：跟随对话目录筛选的确定性规则。
//!
//! 结果只留条目名、次数和定位。不写注入正文、规则全文或错误全文，
//! 也不另建缓存表。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::{params_from_iter, types::Value, Connection};

use crate::domain::{
    ConversationContextInjectionStatus, ConversationContextItem, ConversationContextKind,
    ConversationQuery, PriceTable, SessionCheckupFinding, SessionCheckupKind, SessionCheckupReport,
    Source,
};
use crate::query::sql::{self, COST_EXPR, PRICE_JOINS};

use super::catalog::catalog_filter_sql;
use super::catalog_search::session_search_clause;
use super::context_manifest::{self, mcp_server_from_tool_name, skill_id_from_call};

#[path = "session_checkup_rules.rs"]
mod rules;

#[cfg(test)]
pub(crate) use rules::is_file_edit_tool;
pub(crate) use rules::{
    find_cache_drop, find_high_reasoning, find_tool_loops, rank_noise, rank_unused, CheckEvent,
    NoiseSighting, UsageSnap,
};

pub fn run(
    conn: &Connection,
    home: &Path,
    prices: &PriceTable,
    query: &ConversationQuery,
) -> Result<SessionCheckupReport, String> {
    let (predicate, params) = filtered_predicate(conn, query)?;
    let sessions = load_sessions(conn, &predicate, &params)?;
    let events = load_events(conn, &predicate, &params)?;
    let usage = load_usage(conn, prices, &predicate, &params)?;
    let metrics = load_metrics(conn, &predicate, &params)?;

    let mut findings = Vec::new();
    let mut calls: BTreeMap<(String, String), SessionCalls> = BTreeMap::new();
    for ((source, session_id), rows) in &events {
        let title = sessions
            .get(&(source.clone(), session_id.clone()))
            .map(|row| row.title.clone())
            .unwrap_or_default();
        findings.extend(find_tool_loops(source, session_id, &title, rows));
        if let Some(snap) = usage.get(&(source.clone(), session_id.clone())) {
            if let Some(found) = find_cache_drop(source, session_id, &title, snap, rows) {
                findings.push(found);
            }
            if let Some(found) = find_high_reasoning(source, session_id, &title, snap, rows) {
                findings.push(found);
            }
        }
        calls.insert((source.clone(), session_id.clone()), calls_from(rows));
    }
    for ((source, session_id), snap) in &usage {
        if events.contains_key(&(source.clone(), session_id.clone())) {
            continue;
        }
        let title = sessions
            .get(&(source.clone(), session_id.clone()))
            .map(|row| row.title.clone())
            .unwrap_or_default();
        if let Some(found) = find_cache_drop(source, session_id, &title, snap, &[]) {
            findings.push(found);
        }
        if let Some(found) = find_high_reasoning(source, session_id, &title, snap, &[]) {
            findings.push(found);
        }
    }

    findings.extend(rank_noise(&noise_sightings(&sessions, &metrics, &calls)));
    findings.extend(rank_unused(&unused_sightings(home, &sessions, &metrics)));
    sort_findings(&mut findings);
    Ok(SessionCheckupReport { findings })
}

fn sort_findings(findings: &mut [SessionCheckupFinding]) {
    findings.sort_by(|left, right| {
        kind_rank(left.kind)
            .cmp(&kind_rank(right.kind))
            .then(left.source.cmp(&right.source))
            .then(left.session_id.cmp(&right.session_id))
            .then(left.summary.cmp(&right.summary))
    });
}

fn kind_rank(kind: SessionCheckupKind) -> u8 {
    match kind {
        SessionCheckupKind::ToolLoop => 0,
        SessionCheckupKind::CacheDrop => 1,
        SessionCheckupKind::HighReasoningZeroEdit => 2,
        SessionCheckupKind::ContextNoise => 3,
        SessionCheckupKind::UnusedInstall => 4,
    }
}

struct SessionRow {
    title: String,
    project: String,
}

#[derive(Clone)]
struct SessionCalls {
    tools: BTreeSet<String>,
    skills: BTreeSet<String>,
}

fn calls_from(events: &[CheckEvent]) -> SessionCalls {
    let mut tools = BTreeSet::new();
    let mut skills = BTreeSet::new();
    for event in events {
        if event.kind != "tool_call" {
            continue;
        }
        let Some(name) = event.name.as_deref().filter(|name| !name.is_empty()) else {
            continue;
        };
        tools.insert(name.to_string());
        if let Some(id) = skill_id_from_call(name, event.tool_text.as_deref(), None) {
            skills.insert(id);
        }
    }
    SessionCalls { tools, skills }
}

fn noise_sightings(
    sessions: &BTreeMap<(String, String), SessionRow>,
    metrics: &[(String, String, Vec<ConversationContextItem>)],
    calls: &BTreeMap<(String, String), SessionCalls>,
) -> Vec<NoiseSighting> {
    let mut rows = Vec::new();
    for (source, session_id, items) in metrics {
        let title = sessions
            .get(&(source.clone(), session_id.clone()))
            .map(|row| row.title.clone())
            .unwrap_or_default();
        let empty = SessionCalls {
            tools: BTreeSet::new(),
            skills: BTreeSet::new(),
        };
        let called = calls
            .get(&(source.clone(), session_id.clone()))
            .unwrap_or(&empty);
        for item in items {
            if !counts_as_noise_candidate(item) {
                continue;
            }
            let used = item_called(item, called);
            rows.push(NoiseSighting {
                kind: item.kind.as_str().to_string(),
                item_id: item.id.clone(),
                label: item.label.clone(),
                source: source.clone(),
                session_id: session_id.clone(),
                session_title: title.clone(),
                injected: true,
                called: used,
            });
        }
    }
    rows
}

fn counts_as_noise_candidate(item: &ConversationContextItem) -> bool {
    match item.kind {
        ConversationContextKind::Skill => true,
        ConversationContextKind::McpServer => {
            item.injection_status == Some(ConversationContextInjectionStatus::Connected)
        }
        _ => false,
    }
}

fn item_called(item: &ConversationContextItem, calls: &SessionCalls) -> bool {
    match item.kind {
        ConversationContextKind::Skill => {
            calls.skills.contains(&item.id) || calls.skills.contains(&item.label)
        }
        ConversationContextKind::McpServer => {
            calls.tools.iter().any(|name| mcp_call_matches(name, item))
        }
        _ => false,
    }
}

fn mcp_call_matches(name: &str, item: &ConversationContextItem) -> bool {
    if name == item.label
        || name == item.id
        || mcp_server_from_tool_name(name).as_deref() == Some(item.label.as_str())
        || mcp_server_from_tool_name(name).as_deref() == Some(item.id.as_str())
    {
        return true;
    }
    let Some(tools) = item
        .meta
        .as_ref()
        .and_then(|meta| meta.get("tools"))
        .and_then(|value| value.as_array())
    else {
        return false;
    };
    tools.iter().any(|tool| {
        let Some(tool) = tool.as_str() else {
            return false;
        };
        name == tool
            || name == format!("{}__{tool}", item.label)
            || name == format!("{}__{tool}", item.id)
    })
}

fn unused_sightings(
    home: &Path,
    sessions: &BTreeMap<(String, String), SessionRow>,
    metrics: &[(String, String, Vec<ConversationContextItem>)],
) -> Vec<NoiseSighting> {
    let mut rows = Vec::new();
    for (source, session_id, injected) in metrics {
        let Some(session) = sessions.get(&(source.clone(), session_id.clone())) else {
            continue;
        };
        let Some(source_id) = Source::parse(source) else {
            continue;
        };
        for item in context_manifest::unused_installs(
            home,
            source_id,
            Path::new(&session.project),
            injected,
        ) {
            if !matches!(
                item.kind,
                ConversationContextKind::Skill | ConversationContextKind::McpServer
            ) {
                continue;
            }
            rows.push(NoiseSighting {
                kind: item.kind.as_str().to_string(),
                item_id: item.id.clone(),
                label: item.label.clone(),
                source: source.clone(),
                session_id: session_id.clone(),
                session_title: session.title.clone(),
                injected: true,
                called: false,
            });
        }
    }
    rows
}

fn filtered_predicate(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<(String, Vec<Value>), String> {
    let (predicate, mut params) = catalog_filter_sql(query);
    let Some((clause, search_params)) = session_search_clause(conn, query.search.as_deref())?
    else {
        return Ok((predicate, params));
    };
    params.extend(search_params);
    Ok((format!("{predicate} AND {clause}"), params))
}

fn load_sessions(
    conn: &Connection,
    predicate: &str,
    params: &[Value],
) -> Result<BTreeMap<(String, String), SessionRow>, String> {
    let sql = format!(
        "SELECT sessions.source, sessions.session_id, sessions.title, sessions.project \
         FROM conversation_sessions AS sessions WHERE {predicate}"
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut sessions = BTreeMap::new();
    for row in rows {
        let (source, session_id, title, project) = row.map_err(|error| error.to_string())?;
        sessions.insert((source, session_id), SessionRow { title, project });
    }
    Ok(sessions)
}

fn load_events(
    conn: &Connection,
    predicate: &str,
    params: &[Value],
) -> Result<BTreeMap<(String, String), Vec<CheckEvent>>, String> {
    let sql = format!(
        "SELECT e.source, e.session_id, e.event_id, e.sequence, e.kind, e.actor, e.name, e.occurred_at, \
         CASE WHEN e.kind = 'tool_call' THEN e.text ELSE NULL END \
         FROM conversation_events e \
         JOIN conversation_sessions AS sessions \
           ON sessions.source = e.source AND sessions.session_id = e.session_id \
          AND sessions.event_index_generation = e.index_generation \
         WHERE {predicate} AND e.kind IN ('tool_call', 'tool_result', 'message', 'error') \
         ORDER BY e.source, e.session_id, e.sequence"
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                CheckEvent {
                    event_id: row.get(2)?,
                    sequence: u32::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
                    kind: row.get(4)?,
                    actor: row.get(5)?,
                    name: row.get(6)?,
                    occurred_at: row.get(7)?,
                    tool_text: row.get(8)?,
                },
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut grouped: BTreeMap<(String, String), Vec<CheckEvent>> = BTreeMap::new();
    for row in rows {
        let (source, session_id, event) = row.map_err(|error| error.to_string())?;
        grouped.entry((source, session_id)).or_default().push(event);
    }
    Ok(grouped)
}

fn load_usage(
    conn: &Connection,
    prices: &PriceTable,
    predicate: &str,
    params: &[Value],
) -> Result<BTreeMap<(String, String), UsageSnap>, String> {
    sql::install_prices(conn, prices)?;
    let sql = format!(
        "SELECT r.source, r.session_id, \
            COALESCE(SUM(r.input_tokens), 0), \
            COALESCE(SUM(r.cache_read_tokens), 0), \
            COALESCE(SUM(r.cache_creation_tokens), 0), \
            COALESCE(SUM(r.reasoning_tokens), 0), \
            COALESCE(SUM(r.total_tokens), 0), \
            SUM({COST_EXPR}) \
         FROM usage_records r \
         JOIN conversation_sessions AS sessions \
           ON sessions.source = r.source AND sessions.session_id = r.session_id \
         {PRICE_JOINS} \
         WHERE {predicate} \
         GROUP BY r.source, r.session_id"
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                UsageSnap {
                    input: row.get(2)?,
                    cache_read: row.get(3)?,
                    cache_creation: row.get(4)?,
                    reasoning: row.get(5)?,
                    total: row.get(6)?,
                    cost: row.get(7)?,
                },
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut usage = BTreeMap::new();
    for row in rows {
        let (source, session_id, snap) = row.map_err(|error| error.to_string())?;
        usage.insert((source, session_id), snap);
    }
    Ok(usage)
}

fn load_metrics(
    conn: &Connection,
    predicate: &str,
    params: &[Value],
) -> Result<Vec<(String, String, Vec<ConversationContextItem>)>, String> {
    let sql = format!(
        "SELECT m.source, m.session_id, m.items_json \
         FROM conversation_context_metrics m \
         JOIN conversation_sessions AS sessions \
           ON sessions.source = m.source AND sessions.session_id = m.session_id \
         WHERE {predicate}"
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut metrics = Vec::new();
    for row in rows {
        let (source, session_id, json) = row.map_err(|error| error.to_string())?;
        let items = serde_json::from_str::<Vec<ConversationContextItem>>(&json).unwrap_or_default();
        metrics.push((source, session_id, items));
    }
    Ok(metrics)
}

#[cfg(test)]
mod noise_match_tests {
    use std::collections::{BTreeMap, BTreeSet};

    use crate::domain::{
        ConversationContextInjectionStatus, ConversationContextItem, ConversationContextKind,
        ConversationContextLayer,
    };

    use super::{noise_sightings, rank_noise, SessionCalls, SessionRow};

    fn mcp(
        id: &str,
        status: ConversationContextInjectionStatus,
        tools: &[&str],
    ) -> ConversationContextItem {
        ConversationContextItem {
            layer: ConversationContextLayer::Injected,
            kind: ConversationContextKind::McpServer,
            id: id.to_string(),
            label: id.to_string(),
            path: None,
            load_mode: None,
            injection_status: Some(status),
            char_count: None,
            is_noise: false,
            is_unused_install: false,
            meta: Some(serde_json::json!({ "tools": tools })),
        }
    }

    #[test]
    fn connected_mcp_called_by_tool_name_is_not_noise_and_failed_mcp_is_ignored() {
        let sessions = BTreeMap::from([
            (
                ("cursor_agent".to_string(), "a".to_string()),
                SessionRow {
                    title: "a".to_string(),
                    project: "/p".to_string(),
                },
            ),
            (
                ("cursor_agent".to_string(), "b".to_string()),
                SessionRow {
                    title: "b".to_string(),
                    project: "/p".to_string(),
                },
            ),
        ]);
        let docs = mcp(
            "docs",
            ConversationContextInjectionStatus::Connected,
            &["search_docs"],
        );
        let figma = mcp("figma", ConversationContextInjectionStatus::Failed, &[]);
        let metrics = vec![
            (
                "cursor_agent".to_string(),
                "a".to_string(),
                vec![docs.clone(), figma.clone()],
            ),
            (
                "cursor_agent".to_string(),
                "b".to_string(),
                vec![docs, figma],
            ),
        ];
        let called = SessionCalls {
            tools: BTreeSet::from(["search_docs".to_string()]),
            skills: BTreeSet::new(),
        };
        let calls = BTreeMap::from([
            (
                ("cursor_agent".to_string(), "a".to_string()),
                called.clone(),
            ),
            (("cursor_agent".to_string(), "b".to_string()), called),
        ]);
        let rows = noise_sightings(&sessions, &metrics, &calls);
        assert!(rows.iter().all(|row| row.label != "figma"));
        assert!(rows.iter().any(|row| row.label == "docs" && row.called));
        assert!(rank_noise(&rows).is_empty());
    }
}
