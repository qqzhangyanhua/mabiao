//! 单场会话内跨分页全文搜索（大小写不敏感子串匹配，支持 1–2 字短词、特殊符号与 URL 编码片段）。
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

/// 预编译的子串匹配器：供单会话搜索与目录正文回表复核共用。
///
/// 匹配顺序：
/// 1. 直接执行 Unicode 安全的大小写不敏感子串查找；
/// 2. 若正文含 `%XX` URL 编码片段，按字节区间映射解码后匹配，返回原文精确 UTF-8 字节区间；
/// 3. 若查询本身含有效 `%XX` URL 编码片段，解码后按大小写不敏感子串匹配。
pub(in crate::conversation) struct CompiledSearchNeedle {
    raw: String,
    raw_lower: Vec<char>,
    decoded: Option<(String, Vec<char>)>,
}

impl CompiledSearchNeedle {
    pub(in crate::conversation) fn new(query: &str) -> Option<Self> {
        let trimmed = query.trim();
        let raw_lower: Vec<char> = trimmed.chars().flat_map(char::to_lowercase).collect();
        if raw_lower.is_empty() {
            return None;
        }
        let decoded = crate::store::decode_percent_text(trimmed)
            .filter(|decoded| decoded != trimmed && !decoded.contains('\u{FFFD}'))
            .and_then(|decoded| {
                let lower: Vec<char> = decoded.chars().flat_map(char::to_lowercase).collect();
                (!lower.is_empty()).then_some((decoded, lower))
            });
        Some(Self {
            raw: trimmed.to_string(),
            raw_lower,
            decoded,
        })
    }

    pub(in crate::conversation) fn find_span(&self, haystack: &str) -> Option<(usize, usize)> {
        if haystack.is_empty() {
            return None;
        }
        if let Some(span) = find_case_insensitive_span(haystack, &self.raw, &self.raw_lower) {
            return Some(span);
        }
        if haystack.contains('%') {
            if let Some(folded) = decode_percent_folded_spans(haystack) {
                if let Some(span) = find_in_folded(&folded, &self.raw_lower) {
                    return Some(span);
                }
                if let Some((_, decoded_lower)) = &self.decoded {
                    if let Some(span) = find_in_folded(&folded, decoded_lower) {
                        return Some(span);
                    }
                }
            }
        }
        if let Some((decoded, decoded_lower)) = &self.decoded {
            return find_case_insensitive_span(haystack, decoded, decoded_lower);
        }
        None
    }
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
    let Some(compiled) = CompiledSearchNeedle::new(needle) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for event in events {
        if !category.matches(event) {
            continue;
        }
        let snippet = event
            .text
            .as_deref()
            .and_then(|text| {
                compiled
                    .find_span(text)
                    .map(|(start, end)| excerpt_span(text, start, end, SNIPPET_RADIUS_BYTES))
            })
            .or_else(|| {
                event.name.as_deref().and_then(|name| {
                    compiled
                        .find_span(name)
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

fn decode_percent_folded_spans(haystack: &str) -> Option<Vec<(char, usize, usize)>> {
    let bytes = haystack.as_bytes();
    let mut folded = Vec::with_capacity(haystack.len());
    let mut changed = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && crate::store::decode_percent_byte(bytes[i + 1], bytes[i + 2]).is_some()
        {
            changed = true;
            let mut pct_bytes = Vec::new();
            let mut pct_spans = Vec::new();
            while i + 2 < bytes.len() && bytes[i] == b'%' {
                let Some(value) = crate::store::decode_percent_byte(bytes[i + 1], bytes[i + 2])
                else {
                    break;
                };
                pct_bytes.push(value);
                pct_spans.push((i, i + 3));
                i += 3;
            }
            let mut pos = 0usize;
            for chunk in pct_bytes.utf8_chunks() {
                let valid = chunk.valid();
                for (rel_start, ch) in valid.char_indices() {
                    let rel_end = rel_start + ch.len_utf8();
                    let orig_start = pct_spans[pos + rel_start].0;
                    let orig_end = pct_spans[pos + rel_end - 1].1;
                    for lower in ch.to_lowercase() {
                        folded.push((lower, orig_start, orig_end));
                    }
                }
                pos += valid.len();
                let invalid = chunk.invalid();
                if !invalid.is_empty() {
                    let orig_start = pct_spans[pos].0;
                    let orig_end = pct_spans[pos + invalid.len() - 1].1;
                    folded.push(('\u{FFFD}', orig_start, orig_end));
                    pos += invalid.len();
                }
            }
            continue;
        }
        let Some(ch) = haystack[i..].chars().next() else {
            break;
        };
        let end = i + ch.len_utf8();
        for lower in ch.to_lowercase() {
            folded.push((lower, i, end));
        }
        i = end;
    }
    changed.then_some(folded)
}

fn find_in_folded(
    folded: &[(char, usize, usize)],
    needle_lower: &[char],
) -> Option<(usize, usize)> {
    let needle_len = needle_lower.len();
    if needle_len == 0 || folded.len() < needle_len {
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
    find_in_folded(&folded, needle_lower)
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
