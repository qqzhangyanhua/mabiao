use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::domain::{
    ConversationAgentRelations, ConversationSessionRow, CursorSessionRecord, Source, UsageRecord,
};

mod agent_graph;
mod agy;
mod aider;
mod alma;
mod amp;
pub(crate) mod attachments;
mod attribution;
mod backfill;
mod buddy_jsonl;
mod catalog;
mod catalog_search;
mod catalog_sort;
mod cherry;
mod claude;
mod cline;
mod cline_ide;
mod codebuddy;
mod codebuddy_ide;
mod codex;
mod context_cache;
mod context_content;
mod context_first_use;
mod context_manifest;
mod context_series;
mod continue_dev;
mod copilot;
mod copilot_chat;
mod crush;
mod cursor;
mod cursor_bridge;
mod cursor_inject;
mod discover;
mod droid;
mod dsh;
mod event_store;
mod export;
mod extension_tasks;
mod gemini;
mod goose;
mod grok;
mod grok_inject;
mod hermes;
mod hydrate;
mod incremental;
mod kilo;
mod kimi;
mod kiro;
mod line_direct;
mod lineage;
mod merge;
mod normalize;
mod omp;
mod openclaw;
mod opencode;
mod parameter_tuning;
pub(crate) mod parameter_tuning_replay;
mod pi;
mod push_source;
mod qoder;
mod qwen;
mod read;
mod refresh;
mod responses_wire;
mod revisions;
mod roo;
mod scan_roots;
pub(crate) mod session_checkup;
mod session_store;
mod trae;
pub(crate) mod trusted_path;
mod warp;
mod windsurf;
mod workbuddy;
mod zcode;
mod zed;

use merge::merge_parsed_conversations;
use normalize::{FileIndexCursor, ParsedConversation};

pub(crate) use attachments::load_event_images;
pub use attachments::{load_attachment, load_attachment_thumbnail};
pub(crate) use attribution::{attribution_sessions, edit_events};
pub use backfill::{
    backfill_event_index, backfill_event_index_step, backfill_event_index_step_prioritized,
    event_index_progress, session_needs_event_backfill,
};
pub use catalog::{
    catalog_export_rows, catalog_tool_names, latest_openable_session, sessions_page,
    sessions_page_with_prices, usage_records_page, usage_records_page_with_prices,
    OpenableConversationRef,
};
pub(crate) use catalog::{catalog_filter_sql, source_has_conversation_body};
pub use context_content::load_context_item_content;
#[cfg(test)]
pub(crate) use context_manifest::{assemble, for_session};
pub(crate) use context_series::{context_series, input_window, window_table};
pub(crate) use cursor_bridge::cursor_hash_models_by_session;
pub(crate) use discover::{
    detail_claude, detail_gemini, detail_omp, detail_pi, diagnostic_detail, diagnostic_index,
    discover_codex, discover_droid, discover_dsh, discover_extension, discover_gemini,
    discover_jsonl, discover_opencode, index_claude, index_gemini, index_omp, index_pi,
    regular_source_revision, single_detail,
};
#[cfg(test)]
pub(crate) use event_store::event_index_ready;
pub use event_store::{
    adopt_text_references, indexed_events, load_events_with_category, search_session_events,
};
pub(crate) use event_store::{
    catalog_event_count, find_first_session_event_match, find_match_span,
    finish_prepared_session_search, is_bodyless_conversation_source, list_period_semantic_sessions,
    load_session_events, prepare_session_search, read_ready_session_semantic_input,
    SemanticSessionMeta,
};
pub use line_direct::{load_event_content, parse_session_events, rebuild_events_from_line};
pub use parameter_tuning::run as run_parameter_tuning;
#[cfg(test)]
pub(crate) use parameter_tuning::snapshot_windows;
pub use push_source::{
    finish_push_session, list_sessions as list_push_sessions, read_session as read_push_session,
    stage_push_session,
};
pub use push_source::{PushContext, PushSessionSource};
pub use read::{detail_state, load_detail, load_parsed_detail};
pub(crate) use read::{finish_prepared_detail, prepare_detail, prepare_detail_read};
#[cfg(test)]
pub(crate) use read::{load_prepared_parsed, read_consistent_snapshot};
pub(crate) use revisions::source_revision_for;
#[cfg(test)]
pub(crate) use scan_roots::catalog_roots;
pub(crate) use scan_roots::catalog_roots_with_env;
pub use session_checkup::run as run_session_checkup;
pub use session_store::load_session;
pub(crate) use session_store::load_session_files;
pub(crate) use session_store::remove_trashed_session_from_catalog;

pub use export::build_export;
#[cfg(test)]
pub(crate) use export::parsed_export;
pub(crate) use export::{export_default_name, write_conversation_export};

pub(super) const DEFAULT_PAGE_SIZE: u32 = 20;
pub(super) const MAX_PAGE_SIZE: u32 = 200;
pub(crate) const DETAIL_READ_ATTEMPTS: usize = 3;
pub(crate) const CONVERSATION_ADAPTER_VERSION: i64 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationIndexIssue {
    pub path: String,
    pub message: String,
    pub event_type: Option<String>,
    pub line: Option<u64>,
}

pub(crate) struct CachedConversationFingerprint {
    session_id: String,
    source_file_mtime_ns: i64,
    source_file_size: i64,
    adapter_version: i64,
    source_revision: String,
    indexed_byte_offset: i64,
    indexed_line: i64,
    has_live_generation: bool,
}

pub(crate) struct SessionFileCursorWrite<'a> {
    path: &'a Path,
    cursor: FileIndexCursor,
    max_sequence: Option<u32>,
    mtime_ns: i64,
    size: i64,
    source_revision: &'a str,
}

pub(crate) struct ConversationIndexBatch {
    pub(crate) conversations: Vec<ParsedConversation>,
    diagnostics: Vec<ConversationIndexIssue>,
}

pub(crate) type ConversationDiscoverFn = fn(&[PathBuf]) -> Result<Vec<PathBuf>, String>;
pub(crate) type ConversationIndexFn =
    fn(&Path) -> Result<ConversationIndexBatch, ConversationIndexIssue>;
pub(crate) type ConversationIndexSuffixFn =
    fn(&Path, u64, u32, &str) -> Result<ParsedConversation, ConversationIndexIssue>;
pub(crate) type ConversationDetailFn = fn(&Path, &str, bool) -> Result<ParsedConversation, String>;
pub(crate) type ConversationRevisionFn = fn(&Path) -> Result<String, String>;

pub(crate) struct ConversationAdapter {
    pub(crate) source: Source,
    discover: ConversationDiscoverFn,
    pub(crate) index: ConversationIndexFn,
    /// 只解析后缀、不写库。未填则刷新时一律全量 index。
    index_suffix: Option<ConversationIndexSuffixFn>,
    detail: ConversationDetailFn,
    revision: ConversationRevisionFn,
    raw_extension: Option<&'static str>,
    /// 目录阶段整份解析时照常写事件、不标待补建。只给一个源文件装着全部会话、
    /// 详情又只能整份读的来源（OpenCode 整库快照）：标待补建的话，补建要为每个会话
    /// 各读一遍整库。
    catalog_writes_events: bool,
    /// 该来源本机是否存储会话正文；为 false 时目录按设计为空（驱动前端生成元数据）。
    pub(crate) has_conversation_body: bool,
}

pub(crate) const CONVERSATION_ADAPTERS: &[ConversationAdapter] = &[
    ConversationAdapter {
        source: Source::Codex,
        discover: crate::adapters::codex::discover,
        index: codex::index,
        index_suffix: Some(codex::index_suffix),
        detail: codex::detail,
        revision: revisions::codex_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Claude,
        discover: discover_jsonl,
        index: index_claude,
        index_suffix: Some(claude::index_suffix),
        detail: detail_claude,
        revision: revisions::claude_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::CursorAgent,
        discover: cursor::discover,
        index: cursor::index,
        index_suffix: None,
        detail: cursor::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Dsh,
        discover: discover_dsh,
        index: dsh::index,
        index_suffix: None,
        detail: dsh::detail,
        revision: dsh::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Factory,
        discover: discover_droid,
        index: droid::index,
        index_suffix: None,
        detail: droid::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Kimi,
        discover: crate::adapters::kimi::discover,
        index: kimi::index,
        index_suffix: None,
        detail: kimi::detail,
        revision: kimi::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Grok,
        discover: grok::discover,
        index: grok::index,
        index_suffix: None,
        detail: grok::detail,
        revision: grok::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Pi,
        discover: discover_jsonl,
        index: index_pi,
        index_suffix: None,
        detail: detail_pi,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Omp,
        discover: discover_jsonl,
        index: index_omp,
        index_suffix: None,
        detail: detail_omp,
        revision: omp::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Gemini,
        discover: discover_gemini,
        index: index_gemini,
        index_suffix: None,
        detail: detail_gemini,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Opencode,
        discover: discover_opencode,
        index: opencode::index,
        index_suffix: None,
        detail: opencode::detail,
        revision: opencode::source_revision,
        raw_extension: None,
        catalog_writes_events: true,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Qwen,
        discover: qwen::discover,
        index: qwen::index,
        index_suffix: None,
        detail: qwen::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Copilot,
        discover: copilot::discover,
        index: copilot::index,
        index_suffix: None,
        detail: copilot::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Qoder,
        discover: discover_jsonl,
        index: qoder::index,
        index_suffix: Some(qoder::index_suffix),
        detail: qoder::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::QoderCn,
        discover: discover_jsonl,
        index: qoder::index_cn,
        index_suffix: Some(qoder::index_suffix_cn),
        detail: qoder::detail_cn,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Cline,
        discover: cline::discover,
        index: cline::index,
        index_suffix: None,
        detail: cline::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::WorkBuddy,
        discover: discover_jsonl,
        index: workbuddy::index,
        index_suffix: None,
        detail: workbuddy::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Zcode,
        discover: zcode::discover,
        index: zcode::index,
        index_suffix: None,
        detail: zcode::detail,
        revision: zcode::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Alma,
        discover: alma::discover,
        index: alma::index,
        index_suffix: None,
        detail: alma::detail,
        revision: alma::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::CodeBuddy,
        discover: discover_jsonl,
        index: codebuddy::index,
        index_suffix: None,
        detail: codebuddy::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::CodeBuddyIde,
        discover: codebuddy_ide::discover,
        index: codebuddy_ide::index,
        index_suffix: None,
        detail: codebuddy_ide::detail,
        revision: codebuddy_ide::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Trae,
        discover: discover_codex,
        index: trae::index,
        index_suffix: Some(trae::index_suffix),
        detail: trae::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Goose,
        discover: goose::discover,
        index: goose::index,
        index_suffix: None,
        detail: goose::detail,
        revision: goose::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Amp,
        discover: amp::discover,
        index: amp::index,
        index_suffix: None,
        detail: amp::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Zed,
        discover: zed::discover,
        index: zed::index,
        index_suffix: None,
        detail: zed::detail,
        revision: zed::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Warp,
        discover: warp::discover,
        index: warp::index,
        index_suffix: None,
        detail: warp::detail,
        revision: warp::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: false,
    },
    ConversationAdapter {
        source: Source::Crush,
        discover: crush::discover,
        index: crush::index,
        index_suffix: None,
        detail: crush::detail,
        revision: crush::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Cherry,
        discover: cherry::discover,
        index: cherry::index,
        index_suffix: None,
        detail: cherry::detail,
        revision: cherry::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::OpenClaw,
        discover: openclaw::discover,
        index: openclaw::index,
        index_suffix: None,
        detail: openclaw::detail,
        revision: openclaw::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Aider,
        discover: aider::discover,
        index: aider::index,
        index_suffix: None,
        detail: aider::detail,
        revision: aider::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: false,
    },
    ConversationAdapter {
        source: Source::Windsurf,
        discover: windsurf::discover,
        index: windsurf::index,
        index_suffix: None,
        detail: windsurf::detail,
        revision: windsurf::source_revision,
        raw_extension: Some("ndjson"),
        catalog_writes_events: false,
        has_conversation_body: false,
    },
    ConversationAdapter {
        source: Source::Hermes,
        discover: hermes::discover,
        index: hermes::index,
        index_suffix: None,
        detail: hermes::detail,
        revision: hermes::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Agy,
        discover: agy::discover,
        index: agy::index,
        index_suffix: None,
        detail: agy::detail,
        revision: agy::source_revision,
        raw_extension: None,
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Roo,
        discover: roo::discover,
        index: roo::index,
        index_suffix: None,
        detail: roo::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Kilo,
        discover: kilo::discover,
        index: kilo::index,
        index_suffix: None,
        detail: kilo::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::ClineIde,
        discover: cline_ide::discover,
        index: cline_ide::index,
        index_suffix: None,
        detail: cline_ide::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::ContinueDev,
        discover: continue_dev::discover,
        index: continue_dev::index,
        index_suffix: None,
        detail: continue_dev::detail,
        revision: regular_source_revision,
        raw_extension: Some("json"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::CopilotChat,
        discover: copilot_chat::discover,
        index: copilot_chat::index,
        index_suffix: None,
        detail: copilot_chat::detail,
        revision: regular_source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
    ConversationAdapter {
        source: Source::Kiro,
        discover: kiro::discover,
        index: kiro::index,
        index_suffix: None,
        detail: kiro::detail,
        revision: kiro::source_revision,
        raw_extension: Some("jsonl"),
        catalog_writes_events: false,
        has_conversation_body: true,
    },
];

const CONVERSATION_SOURCE_COUNT: usize = CONVERSATION_ADAPTERS.len();

/// 对话记录覆盖的来源。从对话记录适配器表 [`CONVERSATION_ADAPTERS`] 推导，顺序与该表一致。
pub(crate) const CONVERSATION_SOURCES: &[Source] = &{
    let mut sources = [Source::Codex; CONVERSATION_SOURCE_COUNT];
    let mut index = 0;
    while index < CONVERSATION_SOURCE_COUNT {
        sources[index] = CONVERSATION_ADAPTERS[index].source;
        index += 1;
    }
    sources
};

pub(crate) fn conversation_adapter(source: Source) -> Result<&'static ConversationAdapter, String> {
    CONVERSATION_ADAPTERS
        .iter()
        .find(|adapter| adapter.source == source)
        .ok_or_else(|| "该来源尚未支持对话详情".to_string())
}

pub(super) fn raw_export_extension(source: Source) -> Result<Option<&'static str>, String> {
    Ok(conversation_adapter(source)?.raw_extension)
}

pub(crate) struct PreparedConversationDetail {
    source: Source,
    session: ConversationSessionRow,
    usage_records: Vec<UsageRecord>,
    agent_relations: ConversationAgentRelations,
    cursor_session_stats: Option<CursorSessionRecord>,
}

pub(crate) enum PreparedDetailRead {
    Indexed {
        prepared: PreparedConversationDetail,
        event_count: u32,
        turn_anchors: Vec<crate::domain::ConversationTurnAnchor>,
        observed_context: Vec<crate::domain::ConversationContextItem>,
        context_metrics: Option<context_cache::CachedContextMetrics>,
        first_use_events: Vec<context_first_use::Candidate>,
    },
    Parsed {
        prepared: PreparedConversationDetail,
        context_metrics: Option<context_cache::CachedContextMetrics>,
    },
}

pub fn load_events(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    anchor: crate::domain::ConversationEventAnchor,
    limit: u32,
) -> Result<crate::domain::ConversationEventPage, String> {
    event_store::load_events(conn, home, source, session_id, anchor, limit)
}

/// 只给 `mabiao mcp --allow-body`：分页仍走可信路径，延迟正文按整份源文件展开。
pub fn load_events_full(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    anchor: crate::domain::ConversationEventAnchor,
    limit: u32,
) -> Result<crate::domain::ConversationEventPage, String> {
    use crate::domain::ConversationEventContentStatus;
    let mut page = load_events(conn, home, source, session_id, anchor, limit)?;
    if !page
        .events
        .iter()
        .any(|event| event.content_status == ConversationEventContentStatus::Deferred)
    {
        return Ok(page);
    }
    let (parsed_source, session, paths) =
        session_store::load_trusted_session_files(conn, home, source, session_id)?;
    let parsed = parse_conversation_files(parsed_source, &paths, session_id, true)?;
    session_store::ensure_matching_session(&parsed, &session)?;
    for event in &mut page.events {
        if event.content_status != ConversationEventContentStatus::Deferred {
            continue;
        }
        let Some(full) = parsed
            .events
            .iter()
            .find(|item| item.event_id == event.event_id)
        else {
            return Err("大段正文在源文件里找不到了（源文件在索引之后变了）".to_string());
        };
        event.text.clone_from(&full.text);
        event.content_status = ConversationEventContentStatus::Complete;
    }
    Ok(page)
}

pub(crate) fn prepare_events_read(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    anchor: &crate::domain::ConversationEventAnchor,
    limit: u32,
    category: crate::domain::ConversationEventCategory,
) -> Result<event_store::PreparedEventsRead, String> {
    event_store::prepare_events_read(conn, home, source, session_id, anchor, limit, category)
}

pub(crate) fn finish_prepared_events(
    home: &Path,
    read: event_store::PreparedEventsRead,
    anchor: &crate::domain::ConversationEventAnchor,
    limit: u32,
    category: crate::domain::ConversationEventCategory,
) -> Result<crate::domain::ConversationEventPage, String> {
    event_store::finish_prepared_events(home, read, anchor, limit, category)
}

pub(crate) use incremental::{
    plan_conversation_file_index, ConversationFileFingerprint, ConversationFileIndexPlan,
};
pub use refresh::refresh_claude;
pub use refresh::refresh_codex;
pub use refresh::refresh_dsh;
pub(crate) use refresh::{
    estimate_pending_catalog_bytes, load_catalog_fingerprint_snapshot,
    refresh_catalog_committed_with_workers, refresh_catalog_with_workers, refresh_with_workers,
};
#[cfg(test)]
pub(crate) use refresh::{refresh, refresh_catalog};

/// 本机 bench 用：只跑 Codex 对话整文件 index，返回事件数。
pub fn codex_index_for_bench(path: &Path) -> Result<usize, String> {
    match codex::index(path) {
        Ok(batch) => Ok(batch
            .conversations
            .iter()
            .map(|conversation| conversation.events.len())
            .sum()),
        Err(issue) => Err(issue.message),
    }
}

/// 本机 bench 用：只跑 Codex 对话后缀 index，返回新事件数。
pub fn codex_index_suffix_for_bench(
    path: &Path,
    byte_offset: u64,
    start_line: u32,
    expected_session_id: &str,
) -> Result<usize, String> {
    match codex::index_suffix(path, byte_offset, start_line, expected_session_id) {
        Ok(parsed) => Ok(parsed.events.len()),
        Err(issue) => Err(issue.message),
    }
}

pub(crate) fn parse_conversation_file(
    source: Source,
    path: &Path,
    session_id: &str,
    include_deferred_content: bool,
) -> Result<ParsedConversation, String> {
    (conversation_adapter(source)?.detail)(path, session_id, include_deferred_content)
}

pub(crate) fn parse_conversation_files(
    source: Source,
    paths: &[PathBuf],
    session_id: &str,
    include_deferred_content: bool,
) -> Result<ParsedConversation, String> {
    let parsed = paths
        .iter()
        .map(|path| parse_conversation_file(source, path, session_id, include_deferred_content))
        .collect::<Result<Vec<_>, _>>()?;
    if parsed.is_empty() {
        return Err("对话没有可读取的原始文件".to_string());
    }
    Ok(merge_parsed_conversations(parsed))
}
