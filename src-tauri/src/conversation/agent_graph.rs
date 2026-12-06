//! agent 父子图读写：父子链、断链判定、子 agent 目录可达性。
//!
//! 改这部分关系怎么算出来时，只看这里。按会话 id 反查会话行走兄弟模块
//! `session_store`，不经模块根。

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::{
    ConversationAgentCapabilityStatus as AgentCapabilityStatus, ConversationAgentLink,
    ConversationAgentLinkKind as AgentLinkKind, ConversationAgentLinkStatus as AgentLinkStatus,
    ConversationAgentRelations, ConversationEvent, ConversationSessionRow, Source,
};

use super::lineage::folded_copies;
use super::merge::{extract_agent_metadata, IndexedAgentMetadata};
use super::session_store::row_from_sql;

pub(crate) fn load_agent_relations(
    conn: &Connection,
    source: Source,
    current_session_id: &str,
    current_events: &[ConversationEvent],
) -> Result<ConversationAgentRelations, String> {
    let mut catalog = load_agent_catalog(conn, source)?;
    if !current_events.is_empty() {
        catalog
            .entry(current_session_id.to_string())
            .and_modify(|(_, metadata)| *metadata = extract_agent_metadata(current_events));
    }

    // 纯前缀副本折进了更长的那场会话：副本上派出的子会话也归后者，免得同一个子会话被两边认领成冲突。
    let folded = folded_copies(conn, source.as_str())?;
    let keeper_of = |session_id: &String| folded.get(session_id).unwrap_or(session_id).clone();
    let mut parent_claims = BTreeMap::<String, BTreeSet<String>>::new();
    for (session_id, (_, metadata)) in &catalog {
        for parent_id in &metadata.parent_session_ids {
            parent_claims
                .entry(session_id.clone())
                .or_default()
                .insert(keeper_of(parent_id));
        }
        for attempt in &metadata.spawn_attempts {
            if let Some(child_id) = &attempt.child_session_id {
                parent_claims
                    .entry(child_id.clone())
                    .or_default()
                    .insert(keeper_of(session_id));
            }
        }
    }

    let current_metadata = &catalog
        .get(current_session_id)
        .ok_or_else(|| "未找到该对话记录".to_string())?
        .1;
    let copy_attempts = folded
        .iter()
        .filter(|(_, keeper)| keeper.as_str() == current_session_id)
        .filter_map(|(copy, _)| catalog.get(copy))
        .flat_map(|(_, metadata)| metadata.spawn_attempts.iter());
    let mut child_launches = BTreeMap::<String, Option<String>>::new();
    for attempt in current_metadata.spawn_attempts.iter().chain(copy_attempts) {
        if let Some(child_id) = &attempt.child_session_id {
            child_launches
                .entry(child_id.clone())
                .or_insert_with(|| Some(attempt.launch_event_id.clone()));
        }
    }
    for (child_id, parents) in &parent_claims {
        if parents.contains(current_session_id) {
            child_launches.entry(child_id.clone()).or_insert(None);
        }
    }

    let mut children = child_launches
        .into_iter()
        .map(|(child_id, launch_event_id)| {
            let status = agent_link_status(current_session_id, &child_id, &catalog, &parent_claims);
            let session = (status == AgentLinkStatus::Linked)
                .then(|| catalog.get(&child_id).map(|(session, _)| session.clone()))
                .flatten();
            ConversationAgentLink {
                kind: AgentLinkKind::Subagent,
                relationship_id: launch_event_id
                    .clone()
                    .unwrap_or_else(|| format!("metadata:{current_session_id}:{child_id}")),
                session_id: Some(child_id),
                launch_event_id,
                status,
                session,
            }
        })
        .collect::<Vec<_>>();
    children.extend(
        current_metadata
            .spawn_attempts
            .iter()
            .filter(|attempt| attempt.child_session_id.is_none())
            .map(|attempt| ConversationAgentLink {
                kind: AgentLinkKind::Subagent,
                relationship_id: attempt.launch_event_id.clone(),
                session_id: None,
                launch_event_id: Some(attempt.launch_event_id.clone()),
                status: AgentLinkStatus::Unresolved,
                session: None,
            }),
    );
    children.sort_by(|left, right| left.relationship_id.cmp(&right.relationship_id));

    let (branch_parent, branches) = load_branch_links(conn, source, current_session_id)?;
    children.extend(branches);
    let mut parent =
        build_parent_link(current_session_id, &catalog, &parent_claims).or(branch_parent);
    let links = parent.iter_mut().chain(children.iter_mut());
    hydrate_linked_sessions(conn, links)?;
    let mut folded_into = folded
        .get(current_session_id)
        .and_then(|keeper| catalog.get(keeper))
        .map(|(session, _)| session.clone())
        .into_iter()
        .collect::<Vec<_>>();
    super::hydrate::sessions(conn, None, &mut folded_into)?;
    let statuses = parent
        .iter()
        .map(|link| link.status)
        .chain(children.iter().map(|link| link.status))
        .collect::<Vec<_>>();
    let has_linked = statuses.contains(&AgentLinkStatus::Linked);
    let has_unavailable = statuses
        .iter()
        .any(|status| *status != AgentLinkStatus::Linked);
    let capability_status = match (has_linked, has_unavailable) {
        (true, true) => AgentCapabilityStatus::Partial,
        (false, true) => AgentCapabilityStatus::Unavailable,
        _ => AgentCapabilityStatus::Complete,
    };

    Ok(ConversationAgentRelations {
        capability_status,
        parent,
        children,
        folded_into: folded_into.pop(),
    })
}

fn hydrate_linked_sessions<'a>(
    conn: &Connection,
    links: impl Iterator<Item = &'a mut ConversationAgentLink>,
) -> Result<(), String> {
    let mut targets = Vec::new();
    let mut sessions = Vec::new();
    for link in links {
        if let Some(session) = link.session.take() {
            sessions.push(session);
            targets.push(&mut link.session);
        }
    }
    super::hydrate::sessions(conn, None, &mut sessions)?;
    for (target, session) in targets.into_iter().zip(sessions) {
        *target = Some(session);
    }
    Ok(())
}

/// 会话族谱里的分支关系（见 `lineage`）：库里记着它从哪场会话分出、又有哪些分支从它分出。
/// 只在刷新时对两端都在、都单列的会话写下，所以读出来一律是 `Linked`。
fn load_branch_links(
    conn: &Connection,
    source: Source,
    session_id: &str,
) -> Result<(Option<ConversationAgentLink>, Vec<ConversationAgentLink>), String> {
    let branch_link =
        |parent_id: &str, child_id: &str, session: ConversationSessionRow| ConversationAgentLink {
            kind: AgentLinkKind::Branch,
            relationship_id: format!("branch:{parent_id}:{child_id}"),
            session_id: Some(session.session_id.clone()),
            launch_event_id: None,
            status: AgentLinkStatus::Linked,
            session: Some(session),
        };
    let select = "SELECT source, session_id, title, project, model, started_at, ended_at,
                         source_file, capabilities_json, support_status, file_available,
                         0, -1, canonical_project
                  FROM conversation_sessions";
    let parent = conn
        .query_row(
            &format!(
                "{select} WHERE source = ?1 AND session_id = (
                     SELECT branch_parent FROM conversation_sessions
                     WHERE source = ?1 AND session_id = ?2 AND branch_parent != ''
                 )"
            ),
            params![source.as_str(), session_id],
            row_from_sql,
        )
        .optional()
        .map_err(|error| error.to_string())?
        .map(|session| {
            let parent_id = session.session_id.clone();
            branch_link(&parent_id, session_id, session)
        });
    let mut statement = conn
        .prepare(&format!(
            "{select} WHERE source = ?1 AND branch_parent != '' AND branch_parent = ?2
               AND folded_into = ''
             ORDER BY started_at, session_id"
        ))
        .map_err(|error| error.to_string())?;
    let children = statement
        .query_map(params![source.as_str(), session_id], row_from_sql)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|session| {
            let child_id = session.session_id.clone();
            branch_link(session_id, &child_id, session)
        })
        .collect();
    Ok((parent, children))
}

pub(crate) fn load_agent_catalog(
    conn: &Connection,
    source: Source,
) -> Result<BTreeMap<String, (ConversationSessionRow, IndexedAgentMetadata)>, String> {
    let mut statement = conn
        .prepare(
            "SELECT source, session_id, title, project, model, started_at, ended_at,
                    source_file, capabilities_json, support_status, file_available,
                    0, -1, canonical_project, agent_metadata_json
             FROM conversation_sessions WHERE source = ?1",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![source.as_str()], |row| {
            let session = row_from_sql(row)?;
            let metadata_json: String = row.get(14)?;
            let metadata = serde_json::from_str(&metadata_json).unwrap_or_default();
            Ok((session.session_id.clone(), (session, metadata)))
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

pub(crate) fn build_parent_link(
    child_id: &str,
    catalog: &BTreeMap<String, (ConversationSessionRow, IndexedAgentMetadata)>,
    parent_claims: &BTreeMap<String, BTreeSet<String>>,
) -> Option<ConversationAgentLink> {
    let claims = parent_claims.get(child_id)?;
    if claims.len() != 1 {
        return Some(ConversationAgentLink {
            kind: AgentLinkKind::Subagent,
            relationship_id: format!("conflict:{child_id}"),
            session_id: None,
            launch_event_id: None,
            status: AgentLinkStatus::Conflict,
            session: None,
        });
    }
    let parent_id = claims.iter().next()?.clone();
    let launch_event_id = catalog.get(&parent_id).and_then(|(_, metadata)| {
        metadata
            .spawn_attempts
            .iter()
            .find(|attempt| attempt.child_session_id.as_deref() == Some(child_id))
            .map(|attempt| attempt.launch_event_id.clone())
    });
    let status = agent_link_status(&parent_id, child_id, catalog, parent_claims);
    let session = (status == AgentLinkStatus::Linked)
        .then(|| catalog.get(&parent_id).map(|(session, _)| session.clone()))
        .flatten();
    Some(ConversationAgentLink {
        kind: AgentLinkKind::Subagent,
        relationship_id: launch_event_id
            .clone()
            .unwrap_or_else(|| format!("metadata:{parent_id}:{child_id}")),
        session_id: Some(parent_id),
        launch_event_id,
        status,
        session,
    })
}

pub(crate) fn agent_link_status(
    parent_id: &str,
    child_id: &str,
    catalog: &BTreeMap<String, (ConversationSessionRow, IndexedAgentMetadata)>,
    parent_claims: &BTreeMap<String, BTreeSet<String>>,
) -> AgentLinkStatus {
    if !catalog.contains_key(parent_id) || !catalog.contains_key(child_id) {
        return AgentLinkStatus::MissingSource;
    }
    if parent_claims
        .get(child_id)
        .is_some_and(|claims| claims.len() > 1)
    {
        return AgentLinkStatus::Conflict;
    }
    if parent_id == child_id || agent_path_exists(child_id, parent_id, parent_claims) {
        return AgentLinkStatus::Cycle;
    }
    AgentLinkStatus::Linked
}

pub(crate) fn agent_path_exists(
    from: &str,
    target: &str,
    parent_claims: &BTreeMap<String, BTreeSet<String>>,
) -> bool {
    let mut pending = vec![from.to_string()];
    let mut visited = BTreeSet::new();
    while let Some(parent) = pending.pop() {
        if !visited.insert(parent.clone()) {
            continue;
        }
        for (child, parents) in parent_claims {
            if parents.contains(&parent) {
                if child == target {
                    return true;
                }
                pending.push(child.clone());
            }
        }
    }
    false
}
