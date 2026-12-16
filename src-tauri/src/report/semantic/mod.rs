//! Stage 2 本机对话语义确定性蒸馏底座（ADR 0039）。
//!
//! 职责：
//! 1. 与 Stage 1 共享周期解析与规范项目匿名代号映射（`Project-01`…）；
//! 2. 经 `conversation/event_store` 只读周期内 `event_index_ready` 且排除「码表生成」自生会话的
//!    非 `Deferred` 用户消息与工具名计数（绝不读取 `tool_result` 或 `Deferred`）；
//! 3. 超 3,000 场合格会话时按「按月均匀 + 高轮次优先」执行确定性分层抽样并披露覆盖率；
//! 4. 过滤常规 Skill / 模板 / 机械指令轮次并输出双字段脱敏结果与 `vocabulary` 卡片数据；
//! 5. 按 `(period_key, session_set_fingerprint, analyzer_version)` 读写 SQLite 派生缓存表。

pub(crate) mod cache;
pub(crate) mod debug_story;
pub(crate) mod distill;
pub(crate) mod filter;
pub(crate) mod habits;
pub(crate) mod human_moments;
pub mod job;
mod lexicon;
mod patterns;
pub mod redact;
mod theme_domains;
pub(crate) mod themes;
pub(crate) mod vocabulary;
mod workflow;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Duration, Local, Timelike};
use rusqlite::Connection;

use crate::billing_window;
use crate::conversation::{
    is_bodyless_conversation_source, list_period_semantic_sessions,
    read_ready_session_semantic_input, SemanticSessionMeta,
};
use crate::domain::{
    PriceTable, ReportCardId, ReportCardManifestItem, ReportPeriod, ReportPeriodKind,
    ReportSemanticCoverage, ReportSemanticDto, ReportSemanticFilterSummary, ReportToolCount,
};
use crate::query;
use crate::store::ConnectionSource;
use crate::work_notes::GeneratedIdentity;

use super::wrapped::{format_project_alias, is_placeholder_project, rank_projects};
use super::{period_filter, resolve_period_with_fallback};

use self::cache::{compute_fingerprint, load_cached, save_cached, ANALYZER_VERSION};
use self::debug_story::analyze_debug_story;
use self::distill::{build_distilled_pack_and_fingerprint, DistillInput};
use self::filter::{classify_user_turn, TurnDisposition};
use self::human_moments::analyze_human_moments;
use self::job::ReportSemanticJob;
use self::redact::{redact_baseline, redact_tool_name};
use self::themes::analyze_themes;
use self::vocabulary::analyze_vocabulary;

/// 单场有效会话卡（剔除常规 Skill / 模板 / 机械轮次且已完成基线密钥脱敏）。
pub(crate) struct SemanticSessionCard {
    pub(crate) source: String,
    pub(crate) session_id: String,
    pub(crate) project: String,
    pub(crate) canonical_project: String,
    pub(crate) local_date: String,
    pub(crate) local_hour: Option<u8>,
    pub(crate) turns: Vec<String>,
}

impl SemanticSessionCard {
    pub(crate) fn primary_project(&self) -> &str {
        if !self.canonical_project.trim().is_empty() {
            self.canonical_project.trim()
        } else {
            self.project.trim()
        }
    }
}

/// 单周期合格已就绪会话的确定性分层抽样上限（ADR 0039）。
pub const MAX_SAMPLED_SESSIONS: usize = 3_000;
const READ_BATCH_SIZE: usize = 32;
const TOP_TOOLS_LIMIT: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticError {
    Cancelled,
    Failed(String),
}

impl From<String> for SemanticError {
    fn from(value: String) -> Self {
        Self::Failed(value)
    }
}

struct PreparedSemanticScan {
    period_kind: ReportPeriodKind,
    period_key: String,
    start_date: String,
    end_date: String,
    fingerprint: String,
    project_aliases: BTreeMap<String, String>,
    coverage_base: ReportSemanticCoverage,
    sampled: Vec<SemanticSessionMeta>,
    cached: Option<ReportSemanticDto>,
}

/// 生成周期稳定键，供派生缓存与前端轮询匹配。
pub fn period_key_for(kind: ReportPeriodKind, start_date: &str, end_date: &str) -> String {
    let kind_str = match kind {
        ReportPeriodKind::Week => "week",
        ReportPeriodKind::Month => "month",
        ReportPeriodKind::Year => "year",
        ReportPeriodKind::Custom => "custom",
    };
    format!("{kind_str}:{start_date}:{end_date}")
}

/// 异步分析任务的运行上下文（避免过长位置参数列表）。
pub struct SemanticRunContext<'a> {
    pub home: &'a Path,
    pub prices: &'a PriceTable,
    pub period: ReportPeriod,
    pub now: DateTime<Local>,
    pub run_id: u64,
    pub cancel: &'a AtomicBool,
    pub job: Option<&'a ReportSemanticJob>,
}

/// 异步后台入口：分阶段短持读锁、无锁蒸馏、仅在结果有效且未取消时短持写锁落派生缓存。
pub fn analyze_with_source(
    conns: &dyn ConnectionSource,
    ctx: SemanticRunContext<'_>,
) -> Result<ReportSemanticDto, SemanticError> {
    check_cancelled(ctx.cancel)?;
    let prepared = {
        let conn = conns.read().map_err(SemanticError::Failed)?;
        prepare_scan(
            &conn,
            ctx.prices,
            &ctx.period,
            ctx.now,
            MAX_SAMPLED_SESSIONS,
        )?
    };
    if let Some(job) = ctx.job {
        job.set_period_key(ctx.run_id, prepared.period_key.clone());
    }
    if let Some(cached) = prepared.cached {
        return Ok(cached);
    }
    check_cancelled(ctx.cancel)?;
    let total = u32::try_from(prepared.sampled.len()).unwrap_or(u32::MAX);
    if let Some(job) = ctx.job {
        job.set_total(ctx.run_id, total);
    }

    let fingerprint = prepared.fingerprint.clone();
    let fallback_date = prepared.start_date.clone();
    let mut accumulator = SessionAccumulator::default();
    let mut done = 0u32;
    for chunk in prepared.sampled.chunks(READ_BATCH_SIZE) {
        check_cancelled(ctx.cancel)?;
        let batch_inputs = {
            let conn = conns.read().map_err(SemanticError::Failed)?;
            let mut items = Vec::with_capacity(chunk.len());
            for session in chunk {
                check_cancelled(ctx.cancel)?;
                if let Some(input) = read_ready_session_semantic_input(
                    &conn,
                    ctx.home,
                    &session.source,
                    &session.session_id,
                )
                .map_err(SemanticError::Failed)?
                {
                    items.push((session, input));
                }
            }
            items
        };
        for (session, input) in batch_inputs {
            check_cancelled(ctx.cancel)?;
            accumulator.ingest_session(
                session,
                &fallback_date,
                input.user_messages,
                input.assistant_messages,
                input.tool_counts,
                input.skill_counts,
            );
        }
        done = done.saturating_add(u32::try_from(chunk.len()).unwrap_or(u32::MAX));
        if let Some(job) = ctx.job {
            job.set_done(ctx.run_id, done);
        }
    }

    check_cancelled(ctx.cancel)?;
    let dto = finalize_dto(prepared, accumulator);
    check_cancelled(ctx.cancel)?;
    {
        let conn = conns.write().map_err(SemanticError::Failed)?;
        save_cached(&conn, &dto.period_key, &fingerprint, &dto, ctx.now)
            .map_err(SemanticError::Failed)?;
    }
    Ok(dto)
}

/// 单连接同步入口（供测试与需要显式指定抽样上限的场景直接验证）。
pub fn analyze(
    conn: &Connection,
    home: &Path,
    prices: &PriceTable,
    period: ReportPeriod,
    now: DateTime<Local>,
    cancel: &AtomicBool,
) -> Result<ReportSemanticDto, SemanticError> {
    check_cancelled(cancel)?;
    let prepared = prepare_scan(conn, prices, &period, now, MAX_SAMPLED_SESSIONS)?;
    if let Some(cached) = prepared.cached {
        return Ok(cached);
    }
    let fingerprint = prepared.fingerprint.clone();
    let fallback_date = prepared.start_date.clone();
    let mut accumulator = SessionAccumulator::default();
    for session in &prepared.sampled {
        check_cancelled(cancel)?;
        if let Some(input) =
            read_ready_session_semantic_input(conn, home, &session.source, &session.session_id)
                .map_err(SemanticError::Failed)?
        {
            accumulator.ingest_session(
                session,
                &fallback_date,
                input.user_messages,
                input.assistant_messages,
                input.tool_counts,
                input.skill_counts,
            );
        }
    }
    check_cancelled(cancel)?;
    let dto = finalize_dto(prepared, accumulator);
    check_cancelled(cancel)?;
    save_cached(conn, &dto.period_key, &fingerprint, &dto, now).map_err(SemanticError::Failed)?;
    Ok(dto)
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), SemanticError> {
    if cancel.load(Ordering::SeqCst) {
        Err(SemanticError::Cancelled)
    } else {
        Ok(())
    }
}

fn prepare_scan(
    conn: &Connection,
    prices: &PriceTable,
    period: &ReportPeriod,
    now: DateTime<Local>,
    sample_cap: usize,
) -> Result<PreparedSemanticScan, SemanticError> {
    let resolved =
        resolve_period_with_fallback(conn, period, now).map_err(SemanticError::Failed)?;
    let end_inclusive = resolved.end_exclusive - Duration::days(1);
    let start_date = resolved.start.format("%Y-%m-%d").to_string();
    let end_date = end_inclusive.format("%Y-%m-%d").to_string();
    let period_key = period_key_for(period.kind, &start_date, &end_date);
    let filter = period_filter(resolved.start, resolved.end_exclusive);
    let from = filter.from.as_deref().unwrap_or("");
    let to = filter.to.as_deref().unwrap_or("");

    let totals = query::overview(conn, &filter, prices).map_err(SemanticError::Failed)?;
    let project_rows =
        query::project_usage_summary(conn, &filter, prices).map_err(SemanticError::Failed)?;
    let ranked_projects = rank_projects(&project_rows, totals.total_tokens);

    let mut bodyless_sources: Vec<String> = query::breakdown(conn, &filter, prices, "source")
        .map_err(SemanticError::Failed)?
        .into_iter()
        .filter(|row| row.total_tokens > 0 && is_bodyless_conversation_source(&row.name))
        .map(|row| row.name)
        .collect();
    bodyless_sources.sort();
    bodyless_sources.dedup();

    let all_sessions =
        list_period_semantic_sessions(conn, from, to).map_err(SemanticError::Failed)?;
    let generated = GeneratedIdentity::load(conn).map_err(SemanticError::Failed)?;

    let mut non_generated = Vec::with_capacity(all_sessions.len());
    let mut excluded_generated_sessions = 0u32;
    for session in all_sessions {
        if generated.contains(&session.source, &session.session_id, &session.project) {
            excluded_generated_sessions = excluded_generated_sessions.saturating_add(1);
            continue;
        }
        if is_bodyless_conversation_source(&session.source) {
            if !bodyless_sources.iter().any(|s| s == &session.source) {
                bodyless_sources.push(session.source.clone());
                bodyless_sources.sort();
            }
            continue;
        }
        non_generated.push(session);
    }

    let mut project_aliases = ranked_projects.aliases;
    augment_session_project_aliases(&mut project_aliases, &non_generated);

    let fingerprint = compute_fingerprint(
        &period_key,
        &non_generated,
        excluded_generated_sessions,
        &bodyless_sources,
        &project_aliases,
    );

    if let Some(cached) =
        load_cached(conn, &period_key, &fingerprint).map_err(SemanticError::Failed)?
    {
        let coverage_base = cached.coverage.clone();
        return Ok(PreparedSemanticScan {
            period_kind: period.kind,
            period_key,
            start_date,
            end_date,
            fingerprint,
            project_aliases,
            coverage_base,
            sampled: Vec::new(),
            cached: Some(cached),
        });
    }

    let total_sessions = u32::try_from(non_generated.len()).unwrap_or(u32::MAX);
    let ready: Vec<SemanticSessionMeta> = non_generated
        .into_iter()
        .filter(|session| session.event_index_ready)
        .collect();
    let ready_sessions = u32::try_from(ready.len()).unwrap_or(u32::MAX);
    let unready_sessions = total_sessions.saturating_sub(ready_sessions);
    let sampled = stratified_sample(ready, sample_cap);
    let sampled_sessions = u32::try_from(sampled.len()).unwrap_or(u32::MAX);

    let coverage_base = ReportSemanticCoverage {
        total_sessions,
        ready_sessions,
        sampled_sessions,
        unready_sessions,
        excluded_generated_sessions,
        bodyless_source_count: u32::try_from(bodyless_sources.len()).unwrap_or(u32::MAX),
        bodyless_sources,
        is_sampled: ready_sessions > sampled_sessions,
        sample_cap: u32::try_from(sample_cap).unwrap_or(u32::MAX),
        filter_summary: ReportSemanticFilterSummary::default(),
    };

    Ok(PreparedSemanticScan {
        period_kind: period.kind,
        period_key,
        start_date,
        end_date,
        fingerprint,
        project_aliases,
        coverage_base,
        sampled,
        cached: None,
    })
}

/// 为仅出现在对话目录、未出现在同期消耗记录中的项目补齐确定性 `Project-NN` 匿名代号，
/// 避免隐私打码模式下漏出对话会话的原始项目名或 worktree 路径。
fn augment_session_project_aliases(
    aliases: &mut BTreeMap<String, String>,
    sessions: &[SemanticSessionMeta],
) {
    let mut extras = BTreeSet::new();
    for session in sessions {
        let canonical = session.canonical_project.trim();
        let raw = session.project.trim();
        let primary = if !canonical.is_empty() {
            canonical
        } else {
            raw
        };
        if !primary.is_empty() && !is_placeholder_project(primary) && !aliases.contains_key(primary)
        {
            extras.insert(primary.to_string());
        }
        if !raw.is_empty()
            && raw != primary
            && !is_placeholder_project(raw)
            && !aliases.contains_key(raw)
        {
            if let Some(existing) = aliases.get(primary).cloned() {
                aliases.insert(raw.to_string(), existing);
            } else {
                extras.insert(raw.to_string());
            }
        }
    }
    let mut next_rank = aliases.len() + 1;
    for project in extras {
        if let std::collections::btree_map::Entry::Vacant(slot) = aliases.entry(project) {
            slot.insert(format_project_alias(next_rank));
            next_rank += 1;
        }
    }
}

/// 确定性分层抽样：单周期合格会话超过上限时，按「按月均匀 + 高轮次优先」封顶。
pub(crate) fn stratified_sample(
    mut ready: Vec<SemanticSessionMeta>,
    cap: usize,
) -> Vec<SemanticSessionMeta> {
    if cap == 0 {
        return Vec::new();
    }
    if ready.len() <= cap {
        ready.sort_by(compare_session_priority);
        return ready;
    }

    let mut by_month: BTreeMap<String, Vec<SemanticSessionMeta>> = BTreeMap::new();
    for session in ready {
        let month = session_local_month(&session);
        by_month.entry(month).or_default().push(session);
    }
    for bucket in by_month.values_mut() {
        bucket.sort_by(compare_session_priority);
    }

    let months: Vec<String> = by_month.keys().cloned().collect();
    let mut quotas: BTreeMap<String, usize> =
        months.iter().map(|month| (month.clone(), 0usize)).collect();
    let mut remaining = cap;

    while remaining > 0 {
        let active: Vec<String> = months
            .iter()
            .filter(|month| {
                let used = quotas.get(*month).copied().unwrap_or(0);
                let available = by_month.get(*month).map_or(0, Vec::len);
                used < available
            })
            .cloned()
            .collect();
        if active.is_empty() {
            break;
        }
        let share = remaining / active.len();
        if share == 0 {
            for month in active.into_iter().take(remaining) {
                *quotas.entry(month).or_insert(0) += 1;
            }
            break;
        }
        for month in active {
            let available = by_month.get(&month).map_or(0, Vec::len);
            let used = quotas.get(&month).copied().unwrap_or(0);
            let take = (available - used).min(share);
            *quotas.entry(month).or_insert(0) += take;
            remaining = remaining.saturating_sub(take);
        }
    }

    let mut sampled = Vec::with_capacity(cap);
    for (month, mut bucket) in by_month {
        let take = quotas.get(&month).copied().unwrap_or(0);
        bucket.truncate(take);
        sampled.extend(bucket);
    }
    sampled.sort_by(compare_session_priority);
    sampled
}

fn compare_session_priority(
    a: &SemanticSessionMeta,
    b: &SemanticSessionMeta,
) -> std::cmp::Ordering {
    b.event_count
        .cmp(&a.event_count)
        .then_with(|| b.ended_at.cmp(&a.ended_at))
        .then_with(|| a.source.cmp(&b.source))
        .then_with(|| a.session_id.cmp(&b.session_id))
}

fn session_local_month(session: &SemanticSessionMeta) -> String {
    let ts = if !session.ended_at.is_empty() {
        session.ended_at.as_str()
    } else {
        session.started_at.as_str()
    };
    if let Some(dt) = billing_window::parse_occurred_at(ts) {
        return dt.with_timezone(&Local).format("%Y-%m").to_string();
    }
    if ts.len() >= 7 {
        ts[..7].to_string()
    } else {
        "unknown".to_string()
    }
}

fn session_local_date_and_hour(
    session: &SemanticSessionMeta,
    fallback_date: &str,
) -> (String, Option<u8>) {
    let ts = if !session.ended_at.is_empty() {
        session.ended_at.as_str()
    } else {
        session.started_at.as_str()
    };
    if let Some(dt) = billing_window::parse_occurred_at(ts) {
        let local = dt.with_timezone(&Local);
        return (
            local.format("%Y-%m-%d").to_string(),
            Some(local.hour() as u8),
        );
    }
    let date = if ts.len() >= 10 {
        ts[..10].to_string()
    } else {
        fallback_date.to_string()
    };
    (date, None)
}

#[derive(Default)]
struct ToolAcc {
    count: u32,
    session_count: u32,
}

#[derive(Default)]
struct SessionAccumulator {
    filter_summary: ReportSemanticFilterSummary,
    kept_sessions: Vec<SemanticSessionCard>,
    tool_totals: BTreeMap<String, ToolAcc>,
    workflow: workflow::Workflow,
    habits: habits::HabitsAccumulator,
}

impl SessionAccumulator {
    fn ingest_session(
        &mut self,
        session: &SemanticSessionMeta,
        fallback_date: &str,
        user_messages: Vec<String>,
        assistant_messages: Vec<String>,
        tool_counts: Vec<(String, u32)>,
        skill_counts: Vec<(String, u32)>,
    ) {
        let mut kept = Vec::new();
        let mut habits_seen = habits::SessionHabitsSeen::default();
        for raw in user_messages {
            self.filter_summary.total_user_turns =
                self.filter_summary.total_user_turns.saturating_add(1);
            let disposition = classify_user_turn(&raw);
            self.habits
                .ingest_user_turn(&raw, disposition, &mut habits_seen);
            match disposition {
                TurnDisposition::Keep => {
                    // 基线密钥脱敏先于一切语义分析与返回，确保密钥永不进入词频或 DTO。
                    let baseline = redact_baseline(&raw);
                    if !baseline.trim().is_empty() {
                        self.filter_summary.kept_user_turns =
                            self.filter_summary.kept_user_turns.saturating_add(1);
                        kept.push(baseline);
                    }
                }
                TurnDisposition::SlashCommand => {
                    self.filter_summary.filtered_slash_commands = self
                        .filter_summary
                        .filtered_slash_commands
                        .saturating_add(1);
                }
                TurnDisposition::Template => {
                    self.filter_summary.filtered_template_turns = self
                        .filter_summary
                        .filtered_template_turns
                        .saturating_add(1);
                }
                TurnDisposition::Mechanical => {
                    self.filter_summary.filtered_mechanical_turns = self
                        .filter_summary
                        .filtered_mechanical_turns
                        .saturating_add(1);
                }
            }
        }
        for raw in assistant_messages {
            self.habits.ingest_assistant_turn(&raw, &mut habits_seen);
        }
        self.habits.finish_session(habits_seen);
        let (local_date, local_hour) = session_local_date_and_hour(session, fallback_date);
        self.workflow
            .ingest(&local_date, &tool_counts, skill_counts);
        if !kept.is_empty() {
            self.kept_sessions.push(SemanticSessionCard {
                source: session.source.clone(),
                session_id: session.session_id.clone(),
                project: session.project.clone(),
                canonical_project: session.canonical_project.clone(),
                local_date,
                local_hour,
                turns: kept,
            });
        }
        for (tool_name, count) in tool_counts {
            if count == 0 {
                continue;
            }
            let entry = self.tool_totals.entry(tool_name).or_default();
            entry.count = entry.count.saturating_add(count);
            entry.session_count = entry.session_count.saturating_add(1);
        }
    }
}

fn finalize_dto(
    prepared: PreparedSemanticScan,
    accumulator: SessionAccumulator,
) -> ReportSemanticDto {
    let mut coverage = prepared.coverage_base;
    coverage.filter_summary = accumulator.filter_summary;

    let habits_summary = accumulator.habits.finish(&prepared.project_aliases);
    let (vocabulary, annual_dialogue) = analyze_vocabulary(
        prepared.period_kind,
        &accumulator.kept_sessions,
        &prepared.project_aliases,
        habits_summary,
    );
    let themes = analyze_themes(
        &accumulator.kept_sessions,
        prepared.period_kind,
        &prepared.start_date,
        &prepared.end_date,
        &prepared.project_aliases,
    );
    let debug_story = analyze_debug_story(&accumulator.kept_sessions, &prepared.project_aliases);
    let human_moments =
        analyze_human_moments(&accumulator.kept_sessions, &prepared.project_aliases);
    let (distilled_pack, distilled_fingerprint) =
        build_distilled_pack_and_fingerprint(DistillInput {
            period_key: &prepared.period_key,
            start_date: &prepared.start_date,
            end_date: &prepared.end_date,
            sampled_sessions: coverage.sampled_sessions,
            vocabulary: vocabulary.as_ref(),
            annual_dialogue,
            themes: themes.as_ref(),
            debug_story: debug_story.as_ref(),
            human_moments: human_moments.as_ref(),
        });

    let mut top_tools: Vec<ReportToolCount> = accumulator
        .tool_totals
        .into_iter()
        .map(|(name, acc)| ReportToolCount {
            name: redact_tool_name(&name, &prepared.project_aliases),
            count: acc.count,
            session_count: acc.session_count,
        })
        .collect();
    top_tools.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.name.baseline.cmp(&b.name.baseline))
    });
    top_tools.truncate(TOP_TOOLS_LIMIT);
    let tool_skill_usage = accumulator.workflow.finish(
        &prepared.start_date,
        &prepared.end_date,
        &prepared.project_aliases,
    );

    let cards_manifest = vec![
        ReportCardManifestItem {
            id: ReportCardId::Vocabulary,
            enabled: vocabulary.is_some(),
        },
        ReportCardManifestItem {
            id: ReportCardId::ToolSkillUsage,
            enabled: tool_skill_usage.is_some(),
        },
        ReportCardManifestItem {
            id: ReportCardId::Themes,
            enabled: themes.is_some(),
        },
        ReportCardManifestItem {
            id: ReportCardId::DebugStory,
            enabled: debug_story.is_some(),
        },
        ReportCardManifestItem {
            id: ReportCardId::HumanMoments,
            enabled: human_moments.is_some(),
        },
    ];

    ReportSemanticDto {
        period_key: prepared.period_key,
        start_date: prepared.start_date,
        end_date: prepared.end_date,
        analyzer_version: ANALYZER_VERSION,
        from_cache: false,
        coverage,
        top_tools,
        tool_skill_usage,
        vocabulary,
        themes,
        debug_story,
        human_moments,
        distilled_fingerprint,
        distilled_pack,
        cards_manifest,
    }
}
