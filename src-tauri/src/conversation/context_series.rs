use std::path::Path;

use pricing::find_price;
use rusqlite::Connection;

use crate::domain::{
    ConversationCompactionMark, ConversationContextSeries, ConversationContextTurn,
    ConversationEvent, ConversationEventKind, PriceEntry, PriceOrigin, PriceTable, Source,
    UsageRecord,
};

use super::CONVERSATION_SOURCES;

/// 整场用量，不分页。输入上限只认快照（别名跟着目标），不用用户改过的那条单价。
pub(crate) fn context_series(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    prices: &PriceTable,
    snapshot: &[PriceEntry],
) -> Result<ConversationContextSeries, String> {
    let parsed = Source::parse(source)
        .filter(|source| CONVERSATION_SOURCES.contains(source))
        .ok_or_else(|| "该来源尚未支持对话详情".to_string())?;
    let windows = window_table(prices, snapshot);
    let turns = super::session_store::load_usage_records(conn, parsed, session_id)?
        .into_iter()
        .map(|record| context_turn(&record, &windows))
        .collect();
    let compactions = compaction_marks(conn, home, parsed.as_str(), session_id)?;
    Ok(ConversationContextSeries { turns, compactions })
}

/// 用户别名（含空目标）在前，快照副本在后。非别名的用户单价整行排除，避免盖住快照上限。
pub(crate) fn window_table(prices: &PriceTable, snapshot: &[PriceEntry]) -> PriceTable {
    let mut rows = Vec::new();
    for entry in &prices.prices {
        if entry.alias_of.is_some() {
            rows.push(entry.clone());
        }
    }
    for entry in snapshot {
        let mut copy = entry.clone();
        copy.origin = PriceOrigin::Snapshot;
        rows.push(copy);
    }
    PriceTable { prices: rows }
}

fn context_turn(record: &UsageRecord, windows: &PriceTable) -> ConversationContextTurn {
    let active_tokens = record
        .input_tokens
        .saturating_add(record.cache_read_tokens)
        .saturating_add(record.cache_creation_tokens);
    let max_input_tokens = input_window(&record.model, &record.provider, windows);
    let percent = max_input_tokens.map(|max| active_tokens as f64 / max as f64 * 100.0);
    ConversationContextTurn {
        occurred_at: record.occurred_at.clone(),
        model: record.model.clone(),
        active_tokens,
        max_input_tokens,
        percent,
        service_tier: record.service_tier.clone(),
    }
}

pub(crate) fn input_window(model: &str, provider: &str, windows: &PriceTable) -> Option<i64> {
    let max = find_price(model, provider, windows)?.max_input_tokens?;
    let max = i64::try_from(max).ok()?;
    (max > 0).then_some(max)
}

fn compaction_marks(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
) -> Result<Vec<ConversationCompactionMark>, String> {
    if super::session_store::load_session(conn, source, session_id)?.is_none() {
        return Ok(Vec::new());
    }
    let mut marks = super::load_session_events(conn, home, source, session_id)?
        .into_iter()
        .filter(is_compaction)
        .map(|event| ConversationCompactionMark {
            occurred_at: event.occurred_at.unwrap_or_default(),
            name: event.name.unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    marks.sort_by(|left, right| left.occurred_at.cmp(&right.occurred_at));
    Ok(marks)
}

fn is_compaction(event: &ConversationEvent) -> bool {
    if event.kind != ConversationEventKind::SystemStatus {
        return false;
    }
    let Some(name) = event.name.as_deref() else {
        return false;
    };
    matches!(
        name,
        "compact_boundary"
            | "compact"
            | "compaction"
            | "compaction_checkpoint"
            | "auto_compact_started"
            | "auto_compact_completed"
            | "compression"
            | "compaction_state"
            | "compacted"
            | "context_compacted"
    ) || name.starts_with("compaction/")
}
