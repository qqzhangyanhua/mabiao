use crate::domain::Source;

pub const ADAPTER_VERSION: i64 = 46;

/// v46 只改 Codex 分叉去重，以及共用这套 rollout 解析的 Trae CLI。
/// v45 仍接受除 Codex / Claude / Copilot Chat 以外来源的 v44 缓存，那些行可能还写着 44。
pub fn usage_adapter_version_is_current(source: Source, version: i64) -> bool {
    if version == ADAPTER_VERSION {
        return true;
    }
    if ADAPTER_VERSION == 46 && version == 45 {
        return !matches!(source, Source::Codex | Source::Trae);
    }
    if ADAPTER_VERSION == 46 && version == 44 {
        return !matches!(
            source,
            Source::Codex | Source::Claude | Source::CopilotChat | Source::Trae
        );
    }
    false
}

/// `user_version` 记账：1 = usage_records.model 已归一化成小写。
pub(crate) const LOWERCASE_MODEL_VERSION: i64 = 1;
/// `user_version` 记账：2 = 正文倒排的维护已改为整份重灌，老库的维护基准已清空过一次。
pub(crate) const FTS_REBUILD_VERSION: i64 = 2;
/// `user_version` 记账：3 = 消耗、会话已回填规范项目，预聚合主键含该列。
pub(crate) const CANONICAL_PROJECT_VERSION: i64 = 3;
/// `user_version` 记账：4 = 消耗记录已回填加速档位，预聚合主键含该列。
pub(crate) const SERVICE_TIER_VERSION: i64 = 4;

mod canonical_migrate;
mod connect;
pub(crate) mod conversation_fts;
mod conversation_summaries;
pub mod cursor_account;
pub mod cursor_session;
pub(crate) mod fts_tokenizer;
pub mod official_quota;
pub mod records;
pub mod rollup;
mod schema;
mod service_tier_migrate;

pub use connect::{open_db, open_memory, open_readonly, shrink_memory, vacuum, ConnectionSource};
pub(crate) use conversation_fts::{
    compact_conversation_fts, conversation_fts_is_contentless, conversation_fts_needs_migration,
    conversation_fts_needs_optimize, conversation_fts_tokenizer, conversation_fts_write_mode,
    database_vacuum_is_due, measure_conversation_index_bytes, merge_conversation_fts_step,
    migrate_conversation_events_fts, store_conversation_index_bytes,
    stored_conversation_index_bytes, ConversationFtsTokenizer, ConversationFtsWriteMode,
    ConversationFtsWriter, STORAGE_STALE_ADAPTER_VERSION,
};
pub(crate) use conversation_summaries::{
    backfill_conversation_session_summaries, conversation_session_summary_needs_backfill,
    conversation_session_tools_sql, refresh_session_skills, refresh_session_stats,
};
pub use cursor_account::*;
pub use cursor_session::*;
pub(crate) use fts_tokenizer::{
    build_trigram_match_query, build_unicode61_match_query, decode_percent_byte,
    decode_percent_text, encode_non_ascii_and_spaces,
};
pub use official_quota::*;
pub use records::*;
pub use rollup::*;
#[cfg(test)]
pub(crate) use schema::init_schema;
pub(crate) use schema::{
    conversation_events_needs_layout_migration, migrate_conversation_events_layout,
    CONVERSATION_EVENT_COLUMN_LIST,
};
