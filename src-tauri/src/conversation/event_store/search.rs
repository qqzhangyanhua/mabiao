//! 单场会话内跨分页全文搜索（大小写不敏感子串匹配，支持 1–2 字短词、特殊符号与 URL 编码片段）。
//!
//! 复用 `readiness::is_session_ready` + `query_live_indexed_events_by_category`（含 ADR-0025
//! 外置正文回水与 `event_id` 还原）+ `load_prepared_parsed` 整份解析回退，确保内联索引、
//! 外置正文回水与待补建回退三种状态返回完全一致的命中序列与摘要。

use std::path::Path;

use rusqlite::{params, Connection};

use crate::domain::{
    ConversationEvent, ConversationEventCategory, ConversationEventSearchHit, Source,
};
use crate::store::{
    build_trigram_match_query, build_unicode61_match_query, conversation_fts_tokenizer,
    ConversationFtsTokenizer,
};

use super::super::read::{load_prepared_parsed, prepare_detail};
use super::super::PreparedConversationDetail;
use super::query::query_live_indexed_events_by_category;
use super::read::{indexed_event_count, read_session_events, ReadOptions};
use super::readiness::{is_session_ready, session_generation};
use super::storage::{referenced_text, restore_event_id, ReferencedLine, TextRef};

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

pub(crate) fn find_match_span(query: &str, text: &str) -> Option<(usize, usize)> {
    CompiledSearchNeedle::new(query)?.find_span(text)
}

/// 定位单场会话中首个命中 `query` 的事件及其会话事件总数（供 `mabiao mcp --allow-body` `find` 使用）。
///
/// 索引就绪时优先复用 ADR 0038 FTS5（`unicode61` CJK 2-gram / camelCase / URL 解码）与
/// ADR 0025 外置正文回水按 `sequence ASC` 定位首个真命中；若查询不走 FTS（如单字/符号/旧
/// trigram 表）、命中落在 `Deferred` 延迟尾部、索引未就绪或外置指纹失配，则回落完整权威事件扫描。
pub(crate) fn find_first_session_event_match(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    query: &str,
) -> Result<(Option<ConversationEventSearchHit>, u32), String> {
    let prepared = prepare_detail(conn, source, session_id)?;
    let Some(needle) = CompiledSearchNeedle::new(query) else {
        let total = if is_session_ready(conn, home, prepared.source, &prepared.session)? {
            indexed_event_count(conn, prepared.source.as_str(), &prepared.session.session_id)?
        } else {
            read_session_events(
                conn,
                home,
                prepared.source.as_str(),
                &prepared.session.session_id,
                ReadOptions::full_with_fallback(),
            )?
            .len() as u32
        };
        return Ok((None, total));
    };

    if is_session_ready(conn, home, prepared.source, &prepared.session)? {
        let total_count =
            indexed_event_count(conn, prepared.source.as_str(), &prepared.session.session_id)?;
        if let Some(hit) = fts_first_verified_hit(
            conn,
            prepared.source,
            &prepared.session.session_id,
            query,
            &needle,
        )? {
            return Ok((Some(hit), total_count));
        }
    }

    let events = read_session_events(
        conn,
        home,
        prepared.source.as_str(),
        &prepared.session.session_id,
        ReadOptions::full_with_fallback(),
    )?;
    let total_count = events.len() as u32;
    let first_hit = first_match_in_events(&events, &needle);
    Ok((first_hit, total_count))
}

fn fts_first_verified_hit(
    conn: &Connection,
    source: Source,
    session_id: &str,
    query: &str,
    needle: &CompiledSearchNeedle,
) -> Result<Option<ConversationEventSearchHit>, String> {
    let Some(match_query) = fts_match_query(conn, query)? else {
        return Ok(None);
    };
    let Some(generation) = session_generation(conn, source.as_str(), session_id)? else {
        return Ok(None);
    };
    let mut statement = conn
        .prepare(
            r#"
            SELECT e.event_id, f.path, e.source_sequence, e.sequence, e.text, e.name,
                   e.line_offset, e.text_hash
            FROM conversation_events_fts
            JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid
            JOIN conversation_files AS f ON f.file_id = e.file_id
            WHERE e.source = ?1
              AND e.session_id = ?2
              AND e.index_generation = ?3
              AND conversation_events_fts MATCH ?4
            ORDER BY e.sequence ASC
            "#,
        )
        .map_err(|error| error.to_string())?;
    let mut rows = statement
        .query(params![
            source.as_str(),
            session_id,
            generation,
            match_query
        ])
        .map_err(|error| error.to_string())?;
    while let Some(row) = rows.next().map_err(|error| error.to_string())? {
        let stored_event_id: String = row.get(0).map_err(|error| error.to_string())?;
        let source_file: String = row.get(1).map_err(|error| error.to_string())?;
        let source_sequence: u32 = row.get(2).map_err(|error| error.to_string())?;
        let sequence: u32 = row.get(3).map_err(|error| error.to_string())?;
        let text: Option<String> = row.get(4).map_err(|error| error.to_string())?;
        let name: Option<String> = row.get(5).map_err(|error| error.to_string())?;
        let line_offset: Option<i64> = row.get(6).map_err(|error| error.to_string())?;
        let text_hash: Option<i64> = row.get(7).map_err(|error| error.to_string())?;
        let event_id = restore_event_id(stored_event_id, &source_file, source_sequence);
        let hydrated_text = match (line_offset, text_hash) {
            (Some(line_offset), Some(text_hash)) => {
                let Some(loaded) = referenced_text(
                    &ReferencedLine {
                        source,
                        session_id,
                        path: Path::new(&source_file),
                        event_id: &event_id,
                        source_sequence,
                    },
                    TextRef {
                        line_offset,
                        text_hash,
                    },
                ) else {
                    return Ok(None);
                };
                Some(loaded)
            }
            _ => text,
        };
        if let Some(snippet) = match_snippet(needle, hydrated_text.as_deref(), name.as_deref()) {
            if has_deferred_event_before(conn, source.as_str(), session_id, generation, sequence)? {
                return Ok(None);
            }
            return Ok(Some(ConversationEventSearchHit {
                event_id,
                sequence,
                snippet,
            }));
        }
    }
    Ok(None)
}

fn has_deferred_event_before(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
    sequence: u32,
) -> Result<bool, String> {
    conn.query_row(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM conversation_events
            WHERE source = ?1
              AND session_id = ?2
              AND index_generation = ?3
              AND content_status = 'deferred'
              AND sequence < ?4
        )
        "#,
        params![source, session_id, generation, sequence],
        |row| row.get::<_, bool>(0),
    )
    .map_err(|error| error.to_string())
}

fn fts_match_query(conn: &Connection, query: &str) -> Result<Option<String>, String> {
    let Some(tokenizer) = conversation_fts_tokenizer(conn)? else {
        return Ok(None);
    };
    Ok(match tokenizer {
        ConversationFtsTokenizer::Unicode61 => build_unicode61_match_query(query),
        ConversationFtsTokenizer::Trigram => build_trigram_match_query(query),
    })
}

fn first_match_in_events(
    events: &[ConversationEvent],
    needle: &CompiledSearchNeedle,
) -> Option<ConversationEventSearchHit> {
    for event in events {
        if let Some(snippet) = match_snippet(needle, event.text.as_deref(), event.name.as_deref()) {
            return Some(ConversationEventSearchHit {
                event_id: event.event_id.clone(),
                sequence: event.sequence,
                snippet,
            });
        }
    }
    None
}

fn match_snippet(
    needle: &CompiledSearchNeedle,
    text: Option<&str>,
    name: Option<&str>,
) -> Option<String> {
    text.and_then(|value| {
        needle
            .find_span(value)
            .map(|(start, end)| excerpt_span(value, start, end, SNIPPET_RADIUS_BYTES))
    })
    .or_else(|| {
        name.and_then(|value| {
            needle
                .find_span(value)
                .map(|(start, end)| excerpt_span(value, start, end, SNIPPET_RADIUS_BYTES))
        })
    })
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
        if let Some(snippet) =
            match_snippet(&compiled, event.text.as_deref(), event.name.as_deref())
        {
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
