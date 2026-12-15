use serde::Serialize;

use crate::conversation::find_match_span;
use crate::domain::{ConversationEvent, ConversationEventPage};

pub(crate) const DEFAULT_MAX_CHARS: usize = 20_000;
pub(crate) const MAX_MAX_CHARS: usize = 100_000;
pub(crate) const FIND_CONTEXT_BEFORE: u32 = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CharBudgetMeta {
    pub(crate) max_chars: usize,
    pub(crate) returned_chars: usize,
    pub(crate) truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct FindWindowMeta {
    pub(crate) query: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) matched: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) match_event_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) match_sequence: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) context_before: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) ignored_due_to_after: bool,
}

pub(crate) fn event_content_chars(event: &ConversationEvent) -> usize {
    event.text.as_deref().map_or(0, |s| s.chars().count())
        + event.name.as_deref().map_or(0, |s| s.chars().count())
}

/// 常规分页（无 `find` 或显式 `after` 优先）的前向字符预算裁剪。
pub(crate) fn apply_forward_budget(
    page: ConversationEventPage,
    max_chars: usize,
) -> (ConversationEventPage, CharBudgetMeta) {
    let ConversationEventPage {
        events,
        has_more_before,
        mut has_more_after,
        total_count,
    } = page;
    let total_input = events.len();
    let mut selected = Vec::with_capacity(total_input);
    let mut used = 0usize;
    let mut truncated = false;

    for (index, mut event) in events.into_iter().enumerate() {
        let chars = event_content_chars(&event);
        if selected.is_empty() && chars > max_chars {
            truncate_event_head(&mut event, max_chars);
            used = event_content_chars(&event);
            selected.push(event);
            truncated = true;
            if index + 1 < total_input {
                has_more_after = true;
            }
            break;
        }
        if used + chars > max_chars {
            truncated = true;
            has_more_after = true;
            break;
        }
        used += chars;
        selected.push(event);
    }

    (
        ConversationEventPage {
            events: selected,
            has_more_before,
            has_more_after,
            total_count,
        },
        CharBudgetMeta {
            max_chars,
            returned_chars: used,
            truncated,
        },
    )
}

/// 围绕首个命中事件居中截窗：
/// 1. 命中事件及其命中段落绝不因头部截断丢失；
/// 2. 预算允许时完整保留前 `before_page`（最多 6 条上下文）再向后填充；
/// 3. 若前置上下文加命中超出预算，优先保住命中事件并向前后相邻事件对称扩展；
/// 4. 若单条命中事件本身超过预算，在保留可容纳的前置短上下文后，围绕命中字节区间居中裁剪。
pub(crate) fn build_centered_find_window(
    before_page: ConversationEventPage,
    around_page: ConversationEventPage,
    query: &str,
    max_chars: usize,
) -> (ConversationEventPage, CharBudgetMeta, u32) {
    let total_count = around_page.total_count;
    let around_has_more_before = around_page.has_more_before;
    let around_has_more_after = around_page.has_more_after;
    let mut around_iter = around_page.events.into_iter();
    let Some(hit) = around_iter.next() else {
        return (
            ConversationEventPage {
                events: Vec::new(),
                has_more_before: around_has_more_before,
                has_more_after: around_has_more_after,
                total_count,
            },
            CharBudgetMeta {
                max_chars,
                returned_chars: 0,
                truncated: false,
            },
            0,
        );
    };
    let after: Vec<ConversationEvent> = around_iter.collect();
    let before = before_page.events;
    let before_has_earlier = if before.is_empty() {
        around_has_more_before
    } else {
        before_page.has_more_before
    };
    let edges = WindowEdges {
        before_has_earlier,
        around_has_more_after,
        total_count,
        max_chars,
    };

    let hit_chars = event_content_chars(&hit);
    let before_chars: usize = before.iter().map(event_content_chars).sum();

    if hit_chars > max_chars {
        return build_oversized_hit_window(before, hit, !after.is_empty(), query, edges);
    }
    if before_chars + hit_chars <= max_chars {
        return build_full_context_window(before, hit, after, before_chars + hit_chars, edges);
    }
    build_balanced_window(before, hit, after, hit_chars, edges)
}

#[derive(Clone, Copy)]
struct WindowEdges {
    before_has_earlier: bool,
    around_has_more_after: bool,
    total_count: u32,
    max_chars: usize,
}

fn build_oversized_hit_window(
    before: Vec<ConversationEvent>,
    mut hit: ConversationEvent,
    has_after_candidates: bool,
    query: &str,
    edges: WindowEdges,
) -> (ConversationEventPage, CharBudgetMeta, u32) {
    let name_chars = hit.name.as_deref().map_or(0, |s| s.chars().count());
    let match_span = hit
        .text
        .as_deref()
        .and_then(|text| find_match_span(query, text));
    let min_hit_chars = name_chars
        + match_span.map_or(16, |(start, end)| {
            let text = hit.text.as_deref().unwrap_or("");
            text[start..end].chars().count() + 2
        });
    let max_before_budget =
        (edges.max_chars / 3).min(edges.max_chars.saturating_sub(min_hit_chars));

    let mut kept_before_rev = Vec::new();
    let mut before_used = 0usize;
    for event in before.iter().rev() {
        let chars = event_content_chars(event);
        if before_used + chars > max_before_budget {
            break;
        }
        before_used += chars;
        kept_before_rev.push(event.clone());
    }
    kept_before_rev.reverse();
    let context_before = kept_before_rev.len() as u32;
    let dropped_before = kept_before_rev.len() < before.len();

    let hit_budget = edges.max_chars.saturating_sub(before_used);
    let text_budget = hit_budget.saturating_sub(name_chars);
    if let Some(text) = hit.text.as_deref() {
        let sliced = match match_span {
            Some((start, end)) => center_truncate_text(text, start, end, text_budget),
            None => head_truncate_text(text, text_budget),
        };
        hit.text = Some(sliced);
    }

    let mut selected = kept_before_rev;
    selected.push(hit);
    let returned_chars: usize = selected.iter().map(event_content_chars).sum();
    (
        ConversationEventPage {
            events: selected,
            has_more_before: edges.before_has_earlier || dropped_before,
            has_more_after: edges.around_has_more_after || has_after_candidates,
            total_count: edges.total_count,
        },
        CharBudgetMeta {
            max_chars: edges.max_chars,
            returned_chars,
            truncated: true,
        },
        context_before,
    )
}

fn build_full_context_window(
    before: Vec<ConversationEvent>,
    hit: ConversationEvent,
    after: Vec<ConversationEvent>,
    used_before_and_hit: usize,
    edges: WindowEdges,
) -> (ConversationEventPage, CharBudgetMeta, u32) {
    let context_before = before.len() as u32;
    let mut remaining = edges.max_chars - used_before_and_hit;
    let mut kept_after = Vec::new();
    let mut dropped_after = false;
    for event in after {
        let chars = event_content_chars(&event);
        if chars > remaining {
            dropped_after = true;
            break;
        }
        remaining -= chars;
        kept_after.push(event);
    }
    let mut selected = before;
    selected.push(hit);
    selected.extend(kept_after);
    let returned_chars: usize = selected.iter().map(event_content_chars).sum();
    (
        ConversationEventPage {
            events: selected,
            has_more_before: edges.before_has_earlier,
            has_more_after: edges.around_has_more_after || dropped_after,
            total_count: edges.total_count,
        },
        CharBudgetMeta {
            max_chars: edges.max_chars,
            returned_chars,
            truncated: dropped_after,
        },
        context_before,
    )
}

/// 命中本身可完整放入，但前 6 条上下文总长超预算：从命中向两侧相邻事件对称扩展。
fn build_balanced_window(
    before: Vec<ConversationEvent>,
    hit: ConversationEvent,
    after: Vec<ConversationEvent>,
    hit_chars: usize,
    edges: WindowEdges,
) -> (ConversationEventPage, CharBudgetMeta, u32) {
    let mut remaining = edges.max_chars - hit_chars;
    let mut before_cursor = before.len();
    let mut after_cursor = 0usize;
    let mut before_open = before_cursor > 0;
    let mut after_open = after_cursor < after.len();
    let mut kept_before_rev = Vec::new();
    let mut kept_after = Vec::new();

    while before_open || after_open {
        if before_open {
            let candidate = &before[before_cursor - 1];
            let chars = event_content_chars(candidate);
            if chars <= remaining {
                remaining -= chars;
                kept_before_rev.push(candidate.clone());
                before_cursor -= 1;
                before_open = before_cursor > 0;
            } else {
                before_open = false;
            }
        }
        if after_open {
            let candidate = &after[after_cursor];
            let chars = event_content_chars(candidate);
            if chars <= remaining {
                remaining -= chars;
                kept_after.push(candidate.clone());
                after_cursor += 1;
                after_open = after_cursor < after.len();
            } else {
                after_open = false;
            }
        }
    }

    kept_before_rev.reverse();
    let context_before = kept_before_rev.len() as u32;
    let dropped_before = kept_before_rev.len() < before.len();
    let dropped_after = kept_after.len() < after.len();

    let mut selected = kept_before_rev;
    selected.push(hit);
    selected.extend(kept_after);
    let returned_chars: usize = selected.iter().map(event_content_chars).sum();
    (
        ConversationEventPage {
            events: selected,
            has_more_before: edges.before_has_earlier || dropped_before,
            has_more_after: edges.around_has_more_after || dropped_after,
            total_count: edges.total_count,
        },
        CharBudgetMeta {
            max_chars: edges.max_chars,
            returned_chars,
            truncated: dropped_before || dropped_after,
        },
        context_before,
    )
}

fn truncate_event_head(event: &mut ConversationEvent, max_chars: usize) {
    let name_chars = event.name.as_deref().map_or(0, |s| s.chars().count());
    let text_budget = max_chars.saturating_sub(name_chars);
    if let Some(text) = event.text.as_deref() {
        event.text = Some(head_truncate_text(text, text_budget));
    }
}

fn head_truncate_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let prefix: String = text.chars().take(max_chars - 1).collect();
    format!("{prefix}…")
}

/// 围绕 UTF-8 字节区间 `match_start..match_end` 居中截断 `text`，返回结果严格不超过 `max_chars` 字符。
fn center_truncate_text(
    text: &str,
    match_start: usize,
    match_end: usize,
    max_chars: usize,
) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let match_char_start = text[..match_start].chars().count();
    let match_char_len = text[match_start..match_end].chars().count();
    let match_char_end = match_char_start + match_char_len;

    if max_chars < match_char_len + 2 {
        return slice_chars(
            text,
            match_char_start,
            (match_char_start + max_chars).min(total),
        );
    }

    let inner_budget = max_chars - 2;
    let extra = inner_budget - match_char_len;
    let before_extra = extra / 2;
    let after_extra = extra - before_extra;
    let raw_start = match_char_start.saturating_sub(before_extra);
    let raw_end = (match_char_end + after_extra).min(total);

    let (start, end, left_ellipsis, right_ellipsis) = if raw_start == 0 {
        let target_len = max_chars - 1;
        (0, target_len.min(total), false, true)
    } else if raw_end == total {
        let target_len = max_chars - 1;
        (total.saturating_sub(target_len), total, true, false)
    } else {
        (raw_start, raw_end, true, true)
    };

    let mut out = String::new();
    if left_ellipsis {
        out.push('…');
    }
    out.push_str(&slice_chars(text, start, end));
    if right_ellipsis {
        out.push('…');
    }
    out
}

fn slice_chars(text: &str, char_start: usize, char_end: usize) -> String {
    if char_start >= char_end {
        return String::new();
    }
    text.chars()
        .skip(char_start)
        .take(char_end - char_start)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_truncate_preserves_multibyte_match_within_exact_budget() {
        let text = format!("{}鉴权核心{}", "甲".repeat(500), "乙".repeat(500));
        let start = text.find("鉴权核心").unwrap();
        let end = start + "鉴权核心".len();

        let mid = center_truncate_text(&text, start, end, 40);
        assert_eq!(mid.chars().count(), 40);
        assert!(mid.starts_with('…') && mid.ends_with('…'), "{mid}");
        assert!(mid.contains("鉴权核心"), "{mid}");

        let head_text = format!("{}鉴权{}", "甲".repeat(5), "乙".repeat(200));
        let h_start = head_text.find("鉴权").unwrap();
        let head = center_truncate_text(&head_text, h_start, h_start + "鉴权".len(), 30);
        assert_eq!(head.chars().count(), 30);
        assert!(!head.starts_with('…') && head.ends_with('…'), "{head}");
        assert!(head.contains("鉴权"), "{head}");

        let tail_text = format!("{}鉴权{}", "甲".repeat(200), "乙".repeat(5));
        let t_start = tail_text.find("鉴权").unwrap();
        let tail = center_truncate_text(&tail_text, t_start, t_start + "鉴权".len(), 30);
        assert_eq!(tail.chars().count(), 30);
        assert!(tail.starts_with('…') && !tail.ends_with('…'), "{tail}");
        assert!(tail.contains("鉴权"), "{tail}");
    }
}
