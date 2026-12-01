//! 单场会话内跨分页全文搜索（大小写不敏感子串匹配，支持 1–2 字短词与特殊符号）。
//!
//! 复用 `readiness::is_session_ready` + `query_live_indexed_events_by_category`（含 ADR-0025
//! 外置正文回水与 `event_id` 还原）+ `load_prepared_parsed` 整份解析回退，确保内联索引、
//! 外置正文回水与待补建回退三种状态返回完全一致的命中序列与摘要。

use std::path::Path;

use rusqlite::Connection;

use crate::domain::{ConversationEvent, ConversationEventCategory, ConversationEventSearchHit};

use super::super::read::{load_prepared_parsed, prepare_detail};
use super::super::PreparedConversationDetail;
use super::query::query_live_indexed_events_by_category;
use super::readiness::is_session_ready;

const SNIPPET_RADIUS_BYTES: usize = 48;

pub(crate) enum PreparedSessionSearch {
    Ready(Vec<ConversationEvent>),
    NeedsParse(Box<PreparedConversationDetail>),
}

pub fn search_session_events(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    query: &str,
    category: ConversationEventCategory,
) -> Result<Vec<ConversationEventSearchHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let prepared = prepare_session_search(conn, home, source, session_id, category)?;
    finish_prepared_session_search(home, prepared, trimmed, category)
}

pub(crate) fn prepare_session_search(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    category: ConversationEventCategory,
) -> Result<PreparedSessionSearch, String> {
    let prepared = prepare_detail(conn, source, session_id)?;
    if is_session_ready(conn, home, prepared.source, &prepared.session)? {
        if let Some(events) = query_live_indexed_events_by_category(
            conn,
            prepared.source.as_str(),
            &prepared.session.session_id,
            category,
        )? {
            return Ok(PreparedSessionSearch::Ready(events));
        }
    }
    Ok(PreparedSessionSearch::NeedsParse(Box::new(prepared)))
}

pub(crate) fn finish_prepared_session_search(
    home: &Path,
    read: PreparedSessionSearch,
    query: &str,
    category: ConversationEventCategory,
) -> Result<Vec<ConversationEventSearchHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let events = match read {
        PreparedSessionSearch::Ready(events) => events,
        PreparedSessionSearch::NeedsParse(prepared) => {
            load_prepared_parsed(home, *prepared)?.events
        }
    };
    Ok(match_session_events(&events, trimmed, category))
}

fn match_session_events(
    events: &[ConversationEvent],
    needle: &str,
    category: ConversationEventCategory,
) -> Vec<ConversationEventSearchHit> {
    let needle_lower: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if needle_lower.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for event in events {
        if !category.matches(event) {
            continue;
        }
        let snippet = event
            .text
            .as_deref()
            .and_then(|text| {
                find_case_insensitive_span(text, needle, &needle_lower)
                    .map(|(start, end)| excerpt_span(text, start, end, SNIPPET_RADIUS_BYTES))
            })
            .or_else(|| {
                event.name.as_deref().and_then(|name| {
                    find_case_insensitive_span(name, needle, &needle_lower)
                        .map(|(start, end)| excerpt_span(name, start, end, SNIPPET_RADIUS_BYTES))
                })
            });
        if let Some(snippet) = snippet {
            hits.push(ConversationEventSearchHit {
                event_id: event.event_id.clone(),
                sequence: event.sequence,
                snippet,
            });
        }
    }
    hits
}

/// 在 `haystack` 中执行 Unicode 安全的大小写不敏感子串查找，返回命中的原始 UTF-8 字节区间。
fn find_case_insensitive_span(
    haystack: &str,
    needle: &str,
    needle_lower: &[char],
) -> Option<(usize, usize)> {
    let needle_len = needle_lower.len();
    if needle_len == 0 || haystack.is_empty() {
        return None;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle.as_bytes();
        return h
            .windows(n.len())
            .position(|window| window.eq_ignore_ascii_case(n))
            .map(|start| (start, start + n.len()));
    }
    let mut folded: Vec<(char, usize, usize)> = Vec::with_capacity(haystack.len());
    for (byte_start, ch) in haystack.char_indices() {
        let byte_end = byte_start + ch.len_utf8();
        for lower in ch.to_lowercase() {
            folded.push((lower, byte_start, byte_end));
        }
    }
    if folded.len() < needle_len {
        return None;
    }
    for start in 0..=(folded.len() - needle_len) {
        if folded[start..start + needle_len]
            .iter()
            .zip(needle_lower.iter())
            .all(|((ch, _, _), expected)| ch == expected)
        {
            return Some((folded[start].1, folded[start + needle_len - 1].2));
        }
    }
    None
}

pub(in crate::conversation) fn excerpt_span(
    text: &str,
    match_start: usize,
    match_end: usize,
    radius_bytes: usize,
) -> String {
    let start = floor_char_boundary(text, match_start.saturating_sub(radius_bytes));
    let end = ceil_char_boundary(text, (match_end + radius_bytes).min(text.len()));
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.push_str(&text[start..end]);
    if end < text.len() {
        out.push('…');
    }
    out
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    if index >= text.len() {
        return text.len();
    }
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn ceil_char_boundary(text: &str, mut index: usize) -> usize {
    if index >= text.len() {
        return text.len();
    }
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}
