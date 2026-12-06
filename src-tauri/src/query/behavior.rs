//! 行为画像与来源级上下文健康查询。
//!
//! 活跃时长与用量指标读 `usage_records`；会话形态直方图、Top Tools/Skills 与 Reliability
//! 读已就绪的 `conversation_session_stats` / `conversation_session_tools` /
//! `conversation_session_skills`（不扫描百万级 `conversation_events` 行）；
//! `Lean start` 优先读 `conversation_context_metrics` 注入快照缓存，缺失时以首轮 prompt
//! 中位数 ÷ `max_input_tokens` 估算并显式标明口径。
//! 绝不读 `cursor_account_usage`，Cursor 账号用量保持严格隔离。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use rusqlite::{params, params_from_iter, types::Value, Connection};

use crate::activity::{portrait, ActivitySample};
use crate::behavior_health::{
    build_autonomy_histogram, build_message_histogram, build_tool_trend_weeks,
    classify_tool_category,
};
use crate::billing_window::parse_occurred_at;
use crate::conversation::{
    catalog_filter_sql, source_has_conversation_body, window_table, CONVERSATION_ADAPTER_VERSION,
};
use crate::domain::{
    BehaviorIndexCoverageDto, BehaviorPortraitDto, BehaviorToolCategory,
    BehaviorToolCategoryTotalDto, BehaviorTopSkillDto, BehaviorTopToolDto, ConversationQuery,
    Filter, PriceEntry, PriceTable, Source, SourceContextHealthDto,
};

use super::behavior_health::{
    build_context_health, load_scoped_context_metrics, load_scoped_cursor_models,
    ContextHealthScope,
};
use super::sql::filter_clauses;

const TOP_TOOLS_LIMIT: usize = 15;
const TOP_SKILLS_LIMIT: usize = 15;

pub fn behavior_portrait(
    conn: &Connection,
    filter: &Filter,
) -> Result<BehaviorPortraitDto, String> {
    behavior_portrait_with_windows(conn, filter, &PriceTable::default(), &[])
}

pub fn behavior_portrait_with_windows(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    snapshot: &[PriceEntry],
) -> Result<BehaviorPortraitDto, String> {
    let (clauses, params) = filter_clauses(filter);
    let usage_rows = load_usage_rows(conn, &clauses, &params)?;
    let samples: Vec<ActivitySample> = usage_rows
        .iter()
        .map(|row| ActivitySample {
            at: row.at,
            source: row.source.clone(),
            session_id: row.session_id.clone(),
            total_tokens: row.total_tokens,
        })
        .collect();
    let mut dto = portrait(&samples);

    let catalog_keys = load_catalog_session_keys(conn, filter)?;
    let mut scope_sessions: BTreeSet<(String, String)> = BTreeSet::new();
    for row in &usage_rows {
        if Source::parse(&row.source).is_some() {
            scope_sessions.insert((row.source.clone(), row.session_id.clone()));
        }
    }
    for key in catalog_keys {
        if Source::parse(&key.0).is_some() {
            scope_sessions.insert(key);
        }
    }
    if scope_sessions.is_empty() {
        return Ok(dto);
    }

    let windows = window_table(prices, snapshot);
    let enriched = with_behavior_scope(conn, &scope_sessions, || {
        enrich_behavior_portrait(conn, filter, &usage_rows, &scope_sessions, &windows)
    })?;

    dto.index_coverage = enriched.index_coverage;
    dto.message_histogram = enriched.message_histogram;
    dto.autonomy_histogram = enriched.autonomy_histogram;
    dto.total_tool_calls = enriched.total_tool_calls;
    dto.top_tools = enriched.top_tools;
    dto.tool_categories = enriched.tool_categories;
    dto.tool_trend_weeks = enriched.tool_trend_weeks;
    dto.top_skills = enriched.top_skills;
    dto.context_health = enriched.context_health;
    Ok(dto)
}

/// `extra_clauses` 使用 `r.` 前缀，参数用 `?` 按顺序绑定。
/// 子代理条件固定在最前，没有对话目录行（`is_top_level` 为空）的消耗记录保留。
pub(crate) fn load_activity_samples(
    conn: &Connection,
    extra_clauses: &[String],
    params: &[Value],
) -> Result<Vec<ActivitySample>, String> {
    let rows = load_usage_rows(conn, extra_clauses, params)?;
    Ok(rows
        .into_iter()
        .map(|row| ActivitySample {
            at: row.at,
            source: row.source,
            session_id: row.session_id,
            total_tokens: row.total_tokens,
        })
        .collect())
}

pub(super) struct UsageTurnRow {
    pub(super) at: DateTime<Utc>,
    pub(super) source: String,
    pub(super) session_id: String,
    pub(super) model: String,
    pub(super) provider: String,
    pub(super) input_tokens: i64,
    pub(super) cache_read_tokens: i64,
    pub(super) cache_creation_tokens: i64,
    pub(super) total_tokens: i64,
}

fn load_usage_rows(
    conn: &Connection,
    extra_clauses: &[String],
    params: &[Value],
) -> Result<Vec<UsageTurnRow>, String> {
    let mut clauses = vec![
        "(s.is_top_level IS NULL OR s.is_top_level != 0)".to_string(),
        "(s.folded_into IS NULL OR s.folded_into = '')".to_string(),
    ];
    clauses.extend(extra_clauses.iter().cloned());
    let sql = format!(
        "SELECT r.occurred_at, r.source, r.session_id, r.model, r.provider,
                r.input_tokens, r.cache_read_tokens, r.cache_creation_tokens, r.total_tokens
         FROM usage_records r
         LEFT JOIN conversation_sessions s
           ON s.source = r.source AND s.session_id = r.session_id
         WHERE {}
         ORDER BY r.source, r.session_id, r.occurred_at, r.id",
        clauses.join(" AND ")
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (
            occurred_at,
            source,
            session_id,
            model,
            provider,
            input_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            total_tokens,
        ) = row.map_err(|error| error.to_string())?;
        let Some(at) = parse_occurred_at(&occurred_at) else {
            continue;
        };
        out.push(UsageTurnRow {
            at,
            source,
            session_id,
            model,
            provider,
            input_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            total_tokens,
        });
    }
    Ok(out)
}

fn load_catalog_session_keys(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<(String, String)>, String> {
    let query = ConversationQuery {
        sources: filter.sources.clone(),
        projects: filter.projects.clone(),
        models: filter.models.clone(),
        providers: filter.providers.clone(),
        from: filter.from.clone(),
        to: filter.to.clone(),
        ..Default::default()
    };
    let (predicate, params) = catalog_filter_sql(&query);
    let sql = format!(
        "SELECT sessions.source, sessions.session_id
         FROM conversation_sessions AS sessions
         WHERE {predicate}"
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

fn with_behavior_scope<T>(
    conn: &Connection,
    sessions: &BTreeSet<(String, String)>,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    conn.execute_batch(
        "DROP TABLE IF EXISTS temp.behavior_scope;
         CREATE TEMP TABLE behavior_scope (
             source TEXT NOT NULL,
             session_id TEXT NOT NULL,
             PRIMARY KEY (source, session_id)
         ) WITHOUT ROWID;",
    )
    .map_err(|error| error.to_string())?;
    {
        let mut insert = conn
            .prepare(
                "INSERT OR IGNORE INTO temp.behavior_scope(source, session_id) VALUES (?1, ?2)",
            )
            .map_err(|error| error.to_string())?;
        for (source, session_id) in sessions {
            insert
                .execute(params![source, session_id])
                .map_err(|error| error.to_string())?;
        }
    }
    let result = action();
    let cleanup = conn
        .execute("DROP TABLE IF EXISTS temp.behavior_scope", [])
        .map_err(|error| error.to_string());
    let result = result?;
    cleanup?;
    Ok(result)
}

pub(super) struct SessionCatalogMeta {
    pub(super) model: String,
    pub(super) started_at: String,
    pub(super) ended_at: String,
    pub(super) source_revision: String,
    pub(super) adapter_version: i64,
    pub(super) event_index_generation: Option<i64>,
    pub(super) event_index_dirty: i64,
    pub(super) stats: Option<SessionEventStats>,
}

#[derive(Clone, Copy)]
pub(super) struct SessionEventStats {
    pub(super) message_count: i64,
    pub(super) human_prompt_count: i64,
    pub(super) compaction_count: i64,
    pub(super) tool_call_count: i64,
    pub(super) tool_failure_count: i64,
}

impl SessionCatalogMeta {
    fn is_ready(&self) -> bool {
        self.adapter_version == CONVERSATION_ADAPTER_VERSION
            && self.event_index_generation.is_some()
            && self.event_index_dirty == 0
            && self.source_revision != "usage-only"
            && self.stats.is_some()
    }

    fn effective_time(&self) -> Option<DateTime<Utc>> {
        let raw = if !self.ended_at.is_empty() {
            self.ended_at.as_str()
        } else {
            self.started_at.as_str()
        };
        parse_occurred_at(raw)
    }
}

struct EnrichedPortrait {
    index_coverage: BehaviorIndexCoverageDto,
    message_histogram: crate::domain::BehaviorHistogramDto,
    autonomy_histogram: crate::domain::BehaviorHistogramDto,
    total_tool_calls: i64,
    top_tools: Vec<BehaviorTopToolDto>,
    tool_categories: Vec<BehaviorToolCategoryTotalDto>,
    tool_trend_weeks: Vec<crate::domain::BehaviorToolWeekDto>,
    top_skills: Vec<BehaviorTopSkillDto>,
    context_health: Vec<SourceContextHealthDto>,
}

fn enrich_behavior_portrait(
    conn: &Connection,
    filter: &Filter,
    usage_rows: &[UsageTurnRow],
    scope_sessions: &BTreeSet<(String, String)>,
    windows: &PriceTable,
) -> Result<EnrichedPortrait, String> {
    let catalog_meta = load_scoped_catalog_and_stats(conn)?;
    let mut index_coverage = BehaviorIndexCoverageDto::default();
    let mut message_counts = Vec::new();
    let mut autonomy_ratios = Vec::new();
    let mut indexed_keys: BTreeSet<(String, String)> = BTreeSet::new();

    for key in scope_sessions {
        let Some(source) = Source::parse(&key.0) else {
            continue;
        };
        index_coverage.total_sessions += 1;
        let meta = catalog_meta.get(key);
        let is_bodyless = !source_has_conversation_body(source)
            || meta.is_some_and(|row| row.source_revision == "usage-only");
        if is_bodyless {
            index_coverage.bodyless_sessions += 1;
            continue;
        }
        if let Some(meta) = meta.filter(|row| row.is_ready()) {
            index_coverage.indexed_sessions += 1;
            indexed_keys.insert(key.clone());
            if let Some(stats) = meta.stats {
                message_counts.push(stats.message_count);
                if stats.human_prompt_count > 0 {
                    autonomy_ratios
                        .push(stats.tool_call_count as f64 / stats.human_prompt_count as f64);
                }
            }
        } else {
            index_coverage.pending_sessions += 1;
        }
    }

    let message_histogram = build_message_histogram(&message_counts);
    let autonomy_histogram = build_autonomy_histogram(&autonomy_ratios);

    let tool_rows = load_ready_tool_rows(conn)?;
    let (total_tool_calls, top_tools, tool_categories, tool_trend_weeks, mcp_calls_by_source) =
        aggregate_tools(&tool_rows, &catalog_meta, filter.to.as_deref());

    let top_skills = load_ready_top_skills(conn)?;

    let injected_metrics = load_scoped_context_metrics(conn)?;
    let cursor_models = load_scoped_cursor_models(conn)?;
    let context_health = build_context_health(&ContextHealthScope {
        scope_sessions,
        indexed_keys: &indexed_keys,
        usage_rows,
        catalog_meta: &catalog_meta,
        injected_metrics: &injected_metrics,
        cursor_models: &cursor_models,
        mcp_calls_by_source: &mcp_calls_by_source,
        windows,
    });

    Ok(EnrichedPortrait {
        index_coverage,
        message_histogram,
        autonomy_histogram,
        total_tool_calls,
        top_tools,
        tool_categories,
        tool_trend_weeks,
        top_skills,
        context_health,
    })
}

fn load_scoped_catalog_and_stats(
    conn: &Connection,
) -> Result<BTreeMap<(String, String), SessionCatalogMeta>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT s.source, s.session_id, s.model, s.started_at, s.ended_at,
                   s.source_revision, s.adapter_version, s.event_index_generation,
                   s.event_index_dirty,
                   st.message_count, st.human_prompt_count, st.compaction_count,
                   st.tool_call_count, st.tool_failure_count
            FROM temp.behavior_scope sc
            JOIN conversation_sessions s
              ON s.source = sc.source AND s.session_id = sc.session_id
            LEFT JOIN conversation_session_stats st
              ON st.source = s.source
             AND st.session_id = s.session_id
             AND st.index_generation = s.event_index_generation
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let stats = match row.get::<_, Option<i64>>(9)? {
                Some(message_count) => Some(SessionEventStats {
                    message_count,
                    human_prompt_count: row.get::<_, i64>(10)?,
                    compaction_count: row.get::<_, i64>(11)?,
                    tool_call_count: row.get::<_, i64>(12)?,
                    tool_failure_count: row.get::<_, i64>(13)?,
                }),
                None => None,
            };
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                SessionCatalogMeta {
                    model: row.get(2)?,
                    started_at: row.get(3)?,
                    ended_at: row.get(4)?,
                    source_revision: row.get(5)?,
                    adapter_version: row.get(6)?,
                    event_index_generation: row.get(7)?,
                    event_index_dirty: row.get(8)?,
                    stats,
                },
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (key, meta) = row.map_err(|error| error.to_string())?;
        map.insert(key, meta);
    }
    Ok(map)
}

struct ReadyToolRow {
    source: String,
    session_id: String,
    name: String,
    call_count: i64,
    failure_count: i64,
}

fn load_ready_tool_rows(conn: &Connection) -> Result<Vec<ReadyToolRow>, String> {
    let sql = format!(
        r#"
        SELECT t.source, t.session_id, t.name, t.call_count, t.failure_count
        FROM temp.behavior_scope sc
        JOIN conversation_sessions s
          ON s.source = sc.source AND s.session_id = sc.session_id
        JOIN conversation_session_stats st
          ON st.source = s.source
         AND st.session_id = s.session_id
         AND st.index_generation = s.event_index_generation
        JOIN conversation_session_tools t
          ON t.source = s.source
         AND t.session_id = s.session_id
         AND t.index_generation = s.event_index_generation
        WHERE s.adapter_version = {CONVERSATION_ADAPTER_VERSION}
          AND s.event_index_generation IS NOT NULL
          AND s.event_index_dirty = 0
          AND s.source_revision != 'usage-only'
          AND t.name != ''
          AND t.call_count > 0
        "#
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ReadyToolRow {
                source: row.get(0)?,
                session_id: row.get(1)?,
                name: row.get(2)?,
                call_count: row.get(3)?,
                failure_count: row.get(4)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

#[derive(Default)]
struct ToolAcc {
    call_count: i64,
    failure_count: i64,
    sessions: BTreeSet<(String, String)>,
}

type ToolAggregation = (
    i64,
    Vec<BehaviorTopToolDto>,
    Vec<BehaviorToolCategoryTotalDto>,
    Vec<crate::domain::BehaviorToolWeekDto>,
    BTreeMap<String, i64>,
);

fn aggregate_tools(
    rows: &[ReadyToolRow],
    catalog_meta: &BTreeMap<(String, String), SessionCatalogMeta>,
    filter_to: Option<&str>,
) -> ToolAggregation {
    let mut by_name: BTreeMap<String, ToolAcc> = BTreeMap::new();
    let mut by_category: BTreeMap<BehaviorToolCategory, i64> = BTreeMap::new();
    let mut mcp_calls_by_source: BTreeMap<String, i64> = BTreeMap::new();
    let mut week_entries: Vec<(DateTime<Utc>, BehaviorToolCategory, i64)> = Vec::new();
    let mut total_calls = 0_i64;

    for row in rows {
        let Some(source) = Source::parse(&row.source) else {
            continue;
        };
        if !source_has_conversation_body(source) {
            continue;
        }
        let category = classify_tool_category(&row.name);
        total_calls += row.call_count;
        *by_category.entry(category).or_default() += row.call_count;
        if category == BehaviorToolCategory::Mcp {
            *mcp_calls_by_source.entry(row.source.clone()).or_default() += row.call_count;
        }
        let acc = by_name.entry(row.name.clone()).or_default();
        acc.call_count += row.call_count;
        acc.failure_count += row.failure_count;
        acc.sessions
            .insert((row.source.clone(), row.session_id.clone()));

        if let Some(at) = catalog_meta
            .get(&(row.source.clone(), row.session_id.clone()))
            .and_then(SessionCatalogMeta::effective_time)
        {
            week_entries.push((at, category, row.call_count));
        }
    }

    let mut top_tools: Vec<BehaviorTopToolDto> = by_name
        .into_iter()
        .map(|(name, acc)| BehaviorTopToolDto {
            category: classify_tool_category(&name),
            name,
            call_count: acc.call_count,
            failure_count: acc.failure_count,
            session_count: acc.sessions.len() as i64,
            share: if total_calls > 0 {
                acc.call_count as f64 / total_calls as f64
            } else {
                0.0
            },
        })
        .collect();
    top_tools.sort_by(|a, b| {
        b.call_count
            .cmp(&a.call_count)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.name.cmp(&b.name))
    });
    top_tools.truncate(TOP_TOOLS_LIMIT);

    let mut tool_categories: Vec<BehaviorToolCategoryTotalDto> = BehaviorToolCategory::ALL
        .into_iter()
        .filter_map(|category| {
            let call_count = by_category.get(&category).copied().unwrap_or(0);
            (call_count > 0).then_some(BehaviorToolCategoryTotalDto {
                category,
                call_count,
            })
        })
        .collect();
    tool_categories.sort_by(|a, b| {
        b.call_count
            .cmp(&a.call_count)
            .then_with(|| a.category.cmp(&b.category))
    });

    let anchor_to = filter_to.and_then(parse_occurred_at);
    let tool_trend_weeks = build_tool_trend_weeks(&week_entries, anchor_to);

    (
        total_calls,
        top_tools,
        tool_categories,
        tool_trend_weeks,
        mcp_calls_by_source,
    )
}

#[derive(Default)]
struct SkillAcc {
    call_count: i64,
    sessions: BTreeSet<(String, String)>,
    sources: BTreeSet<String>,
}

fn load_ready_top_skills(conn: &Connection) -> Result<Vec<BehaviorTopSkillDto>, String> {
    let sql = format!(
        r#"
        SELECT sk.source, sk.session_id, sk.skill, sk.call_count
        FROM temp.behavior_scope sc
        JOIN conversation_sessions s
          ON s.source = sc.source AND s.session_id = sc.session_id
        JOIN conversation_session_stats st
          ON st.source = s.source
         AND st.session_id = s.session_id
         AND st.index_generation = s.event_index_generation
        JOIN conversation_session_skills sk
          ON sk.source = s.source
         AND sk.session_id = s.session_id
         AND sk.index_generation = s.event_index_generation
        WHERE s.adapter_version = {CONVERSATION_ADAPTER_VERSION}
          AND s.event_index_generation IS NOT NULL
          AND s.event_index_dirty = 0
          AND s.source_revision != 'usage-only'
          AND sk.call_count > 0
        "#
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut by_skill: BTreeMap<String, SkillAcc> = BTreeMap::new();
    for row in rows {
        let (source, session_id, skill, call_count) = row.map_err(|error| error.to_string())?;
        if Source::parse(&source).is_none_or(|parsed| !source_has_conversation_body(parsed)) {
            continue;
        }
        let acc = by_skill.entry(skill).or_default();
        acc.call_count += call_count;
        acc.sessions.insert((source.clone(), session_id));
        acc.sources.insert(source);
    }
    let mut skills: Vec<BehaviorTopSkillDto> = by_skill
        .into_iter()
        .map(|(name, acc)| BehaviorTopSkillDto {
            name,
            call_count: acc.call_count,
            session_count: acc.sessions.len() as i64,
            sources: acc.sources.into_iter().collect(),
        })
        .collect();
    skills.sort_by(|a, b| {
        b.call_count
            .cmp(&a.call_count)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.name.cmp(&b.name))
    });
    skills.truncate(TOP_SKILLS_LIMIT);
    Ok(skills)
}
