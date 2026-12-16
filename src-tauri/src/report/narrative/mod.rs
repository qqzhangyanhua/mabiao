//! Stage 3 可选固定 3-Call 本机 CLI 报告叙事增强（ADR 0039 / ADR 0021 约束二、三）。
//!
//! 对外仅暴露两个入口：
//! - `preview`：只读（收 `&Connection`），基于 Stage 2 脱敏蒸馏包构造 3 轮 Dry-Run 审计负载与费用预估，不 spawn CLI；
//! - `generate`：收 `&dyn ConnectionSource` 与 `NarrativeRunContext`，严格遵循「读连接取输入 → 放开连接调 CLI → 有东西可写才取写连接」。

pub(crate) mod cache;
pub mod job;
mod orchestrate;
pub(crate) mod prompt;

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Local};
use rusqlite::Connection;

use crate::domain::{
    PriceTable, ReportNarrativeDto, ReportNarrativeParams, ReportNarrativePreviewDto,
};
use crate::query;
use crate::report::semantic::cache::load_latest_for_period;
use crate::report::semantic::distill::{build_distilled_pack_and_fingerprint, DistillInput};
use crate::report::semantic::period_key_for;
use crate::report::wrapped::rank_projects;
use crate::report::{period_filter, resolve_period_with_fallback};
use crate::store::ConnectionSource;
use crate::work_notes::{
    default_engine_profile, engine_profile, flush_generated, price_tokens, require_engine,
    writes_session_dir, EngineRunner,
};

use self::cache::{load_cached, save_cached, NarrativeCacheKey};
use self::orchestrate::{ExecutionEnv, PreparedNarrative};
use self::prompt::{build_dry_run_calls, sanitize_distilled_pack, NarrativeQuantContext};

pub use self::job::ReportNarrativeJob;

const FIXED_CALL_COUNT: i64 = 3;
/// Call 1 & 2 并行（1 轮）+ Call 3 顺序（1 轮）= 固定 2 轮耗时。
const FIXED_EXECUTION_ROUNDS: i64 = 2;

/// Stage 3 叙事增强执行上下文（同形于 `SemanticRunContext`）。
pub struct NarrativeRunContext<'a> {
    pub prices: &'a PriceTable,
    pub params: &'a ReportNarrativeParams,
    pub now: DateTime<Local>,
    pub runner: &'a dyn EngineRunner,
    pub app_data_dir: &'a Path,
    pub job: &'a ReportNarrativeJob,
    pub run_id: u64,
}

/// 只读 Dry-Run 预览与费用预估：不 spawn 任何本机 CLI。
pub fn preview(
    conn: &Connection,
    prices: &PriceTable,
    params: &ReportNarrativeParams,
    now: DateTime<Local>,
) -> Result<ReportNarrativePreviewDto, String> {
    let prepared = prepare(conn, prices, params, now, true)?;
    let dry_run_calls = build_dry_run_calls(&prepared.pack, &prepared.quant, &prepared.language);
    let estimated_input_tokens: i64 = dry_run_calls
        .iter()
        .map(|call| call.estimated_input_tokens)
        .sum();
    let estimated_output_tokens: i64 = dry_run_calls
        .iter()
        .map(|call| call.estimated_output_tokens)
        .sum();
    let priced = price_tokens(
        &prepared.profile,
        estimated_input_tokens,
        estimated_output_tokens,
        prices,
    );
    let estimated_secs = FIXED_EXECUTION_ROUNDS * i64::from(prepared.profile.secs_per_call);
    let cache_hit = prepared.cached.is_some();

    Ok(ReportNarrativePreviewDto {
        period_key: prepared.period_key,
        start_date: prepared.start_date,
        end_date: prepared.end_date,
        distilled_fingerprint: prepared.distilled_fingerprint,
        has_semantic_pack: prepared.has_semantic_pack,
        engine_id: prepared.engine_id.clone(),
        model: prepared.model,
        language: prepared.language,
        writes_session_dir: writes_session_dir(&prepared.engine_id),
        estimated_calls: FIXED_CALL_COUNT,
        estimated_secs,
        estimated_input_tokens,
        estimated_output_tokens,
        estimated_cost: priced.amount,
        estimated_unpriced: priced.unpriced,
        dry_run_calls,
        cache_hit,
        cached: prepared.cached,
    })
}

/// 固定 3-Call 叙事增强执行入口（放锁再 spawn，仅在有落痕或缓存要写时才取写锁）。
pub fn generate(
    conns: &dyn ConnectionSource,
    ctx: NarrativeRunContext<'_>,
) -> Result<ReportNarrativeDto, String> {
    require_engine(ctx.params.engine_id())?;
    let prepared = {
        let conn = conns.read()?;
        prepare(&conn, ctx.prices, ctx.params, ctx.now, false)?
    };
    ctx.job
        .set_period_key(ctx.run_id, prepared.period_key.clone());

    let output = orchestrate::run(
        &prepared,
        ExecutionEnv {
            prices: ctx.prices,
            runner: ctx.runner,
            app_data_dir: ctx.app_data_dir,
            now: ctx.now,
            job: ctx.job,
            run_id: ctx.run_id,
            force: ctx.params.force,
        },
    );

    if output.needs_persist() {
        let conn = conns.write()?;
        flush_generated(&conn, &output.generated)?;
        if let Some(dto) = &output.cache_dto {
            let key = NarrativeCacheKey {
                period_key: &prepared.period_key,
                distilled_fingerprint: &prepared.distilled_fingerprint,
                engine: &prepared.engine_id,
                model: &prepared.model,
                language: &prepared.language,
            };
            save_cached(&conn, &key, dto, ctx.now)?;
        }
    }

    output.result
}

fn all_period_project_aliases(
    conn: &Connection,
    prices: &PriceTable,
    params: &ReportNarrativeParams,
    now: DateTime<Local>,
    total_tokens: i64,
) -> Result<BTreeMap<String, String>, String> {
    let resolved = resolve_period_with_fallback(conn, &params.period, now)?;
    let filter = period_filter(resolved.start, resolved.end_exclusive);
    let rows = query::project_usage_summary(conn, &filter, prices)?;
    Ok(rank_projects(&rows, total_tokens).aliases)
}

fn prepare(
    conn: &Connection,
    prices: &PriceTable,
    params: &ReportNarrativeParams,
    now: DateTime<Local>,
    allow_fallback_engine: bool,
) -> Result<PreparedNarrative, String> {
    let report = crate::report::build(conn, prices, params.period.clone(), now)?;
    if !report.has_data {
        return Err("当前周期没有消耗记录，无法生成报告叙事增强".to_string());
    }
    let period_key = period_key_for(report.period_kind, &report.start_date, &report.end_date);
    // 覆盖全周期全部项目（不限于 Top 5），防止排名第 6+ 的真实项目名漏入外发提示词。
    let project_aliases =
        all_period_project_aliases(conn, prices, params, now, report.totals.total_tokens)?;
    let quant = NarrativeQuantContext::from_report(&report);

    let (has_semantic_pack, raw_pack, distilled_fingerprint) =
        match load_latest_for_period(conn, &period_key)? {
            Some(semantic) if !semantic.distilled_fingerprint.trim().is_empty() => {
                let has_pack = semantic.coverage.sampled_sessions > 0
                    || semantic.themes.is_some()
                    || semantic.debug_story.is_some()
                    || semantic.human_moments.is_some();
                (
                    has_pack,
                    semantic.distilled_pack,
                    semantic.distilled_fingerprint,
                )
            }
            _ => {
                let (pack, fp) = build_distilled_pack_and_fingerprint(DistillInput {
                    period_key: &period_key,
                    start_date: &report.start_date,
                    end_date: &report.end_date,
                    sampled_sessions: 0,
                    vocabulary: None,
                    annual_dialogue: None,
                    themes: None,
                    debug_story: None,
                    human_moments: None,
                });
                (false, pack, fp)
            }
        };

    let sanitized_pack = sanitize_distilled_pack(&raw_pack, &project_aliases);
    let engine_id = params.engine_id().to_string();
    let mut profile = if allow_fallback_engine {
        engine_profile(&engine_id).unwrap_or_else(|_| default_engine_profile())
    } else {
        engine_profile(&engine_id)?
    };
    let model = params.model_id().to_string();
    if !model.is_empty() {
        profile.model = model.clone();
    }
    let language = params.language_id().to_string();

    let cache_key = NarrativeCacheKey {
        period_key: &period_key,
        distilled_fingerprint: &distilled_fingerprint,
        engine: &engine_id,
        model: &model,
        language: &language,
    };
    let cached = load_cached(conn, &cache_key)?;

    Ok(PreparedNarrative {
        period_key,
        start_date: report.start_date,
        end_date: report.end_date,
        distilled_fingerprint,
        has_semantic_pack,
        pack: sanitized_pack,
        quant,
        engine_id,
        model,
        language,
        profile,
        cached,
    })
}
