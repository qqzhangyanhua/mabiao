//! Stage 3 固定 3-Call 编排执行器（Call 1 & 2 并行 ≤2，Call 1 完成后顺序执行 Call 3）。
//!
//! 关键不变量：
//! - 复用 `work_notes::build_engine_command`（只读禁工具 + 专用空目录 + 结构化 schema）与
//!   `work_notes::RecordingRunner`（落盘引擎「码表生成」身份登记，绝不遗漏）；
//! - 复用 `work_notes::split_output` 与 `work_notes::parse_structured` 宽松 JSON 解析；
//! - 任一 Call 失败 / 超时 / 非法 JSON 仅独立回退该区块为 `None`（纯本地确定性文案），
//!   并把原始 `stderr` 透传进 `call_reports`；
//! - 随时响应取消标志，中止执行并照常落盘已触发的落盘引擎身份记录。

use std::path::Path;
use std::sync::atomic::Ordering;
use std::thread;

use chrono::{DateTime, Local, SecondsFormat, Utc};
use serde::de::DeserializeOwned;

use crate::domain::{
    EngineProfile, PriceTable, ReportDistilledPack, ReportNarrativeCallId,
    ReportNarrativeCallReport, ReportNarrativeCallStatus, ReportNarrativeDto,
    ReportNarrativeHighlightsSection, ReportNarrativePersonaSection, ReportNarrativeThemesSection,
};
use crate::report::semantic::distill::truncate_chars;
use crate::work_notes::{
    build_engine_command, ensure_engine_work_dir, parse_structured, price_tokens, split_output,
    write_report_narrative_schemas, EngineError, EngineRunner, EngineSchemaKind, EngineUsage,
    GeneratedRecord, RecordingRunner, CANCELLED_MESSAGE,
};

use super::job::ReportNarrativeJob;
use super::prompt::{
    build_call1_prompt, build_call2_prompt, build_call3_prompt, NarrativeQuantContext,
};

pub(crate) struct PreparedNarrative {
    pub(crate) period_key: String,
    pub(crate) start_date: String,
    pub(crate) end_date: String,
    pub(crate) distilled_fingerprint: String,
    pub(crate) has_semantic_pack: bool,
    pub(crate) pack: ReportDistilledPack,
    pub(crate) quant: NarrativeQuantContext,
    pub(crate) engine_id: String,
    pub(crate) model: String,
    pub(crate) language: String,
    pub(crate) profile: EngineProfile,
    pub(crate) cached: Option<ReportNarrativeDto>,
}

pub(crate) struct ExecutionEnv<'a> {
    pub(crate) prices: &'a PriceTable,
    pub(crate) runner: &'a dyn EngineRunner,
    pub(crate) app_data_dir: &'a Path,
    pub(crate) now: DateTime<Local>,
    pub(crate) job: &'a ReportNarrativeJob,
    pub(crate) run_id: u64,
    pub(crate) force: bool,
}

pub(crate) struct NarrativeRunOutput {
    pub(crate) result: Result<ReportNarrativeDto, String>,
    pub(crate) generated: Vec<GeneratedRecord>,
    pub(crate) cache_dto: Option<ReportNarrativeDto>,
}

impl NarrativeRunOutput {
    pub(crate) fn needs_persist(&self) -> bool {
        !self.generated.is_empty() || self.cache_dto.is_some()
    }
}

enum SingleCallOutcome<T> {
    Success(T, EngineUsage),
    Fallback(String, EngineUsage),
    Cancelled(EngineUsage),
}

struct CallTarget<'a> {
    runner: &'a dyn EngineRunner,
    engine_id: &'a str,
    model: Option<&'a str>,
    work_dir: &'a Path,
    job: &'a ReportNarrativeJob,
}

pub(crate) fn run(prepared: &PreparedNarrative, env: ExecutionEnv<'_>) -> NarrativeRunOutput {
    if !env.force {
        if let Some(cached) = &prepared.cached {
            return NarrativeRunOutput {
                result: Ok(cached.clone()),
                generated: Vec::new(),
                cache_dto: None,
            };
        }
    }

    let recorder = RecordingRunner::new(env.runner, &prepared.engine_id);
    let mut cache_dto = None;
    let result = run_three_calls(prepared, &recorder, &env, &mut cache_dto);
    NarrativeRunOutput {
        result,
        generated: recorder.take(),
        cache_dto,
    }
}

fn run_three_calls(
    prepared: &PreparedNarrative,
    runner: &dyn EngineRunner,
    env: &ExecutionEnv<'_>,
    cache_dto: &mut Option<ReportNarrativeDto>,
) -> Result<ReportNarrativeDto, String> {
    if env.job.is_cancelled() {
        return Err(CANCELLED_MESSAGE.to_string());
    }
    let work_dir = ensure_engine_work_dir(env.app_data_dir)?;
    write_report_narrative_schemas(&work_dir)?;

    let target = CallTarget {
        runner,
        engine_id: &prepared.engine_id,
        model: (!prepared.model.is_empty()).then_some(prepared.model.as_str()),
        work_dir: &work_dir,
        job: env.job,
    };
    let call1_prompt = build_call1_prompt(&prepared.pack, &prepared.language);
    let call2_prompt = build_call2_prompt(&prepared.pack, &prepared.language);

    env.job
        .set_current_step(env.run_id, ReportNarrativeCallId::ThemesEvolution);

    // Call 1 & Call 2 并行执行（并发上限固定为 2）。
    let (call1_outcome, call2_outcome) = thread::scope(|scope| {
        let handle1 = scope.spawn(|| {
            let outcome = invoke_call::<ReportNarrativeThemesSection>(
                &target,
                EngineSchemaKind::ReportNarrativeThemes,
                call1_prompt,
                validate_call1,
            );
            env.job.record_call_completed(env.run_id);
            outcome
        });
        let handle2 = scope.spawn(|| {
            let outcome = invoke_call::<ReportNarrativeHighlightsSection>(
                &target,
                EngineSchemaKind::ReportNarrativeHighlights,
                call2_prompt,
                validate_call2,
            );
            env.job.record_call_completed(env.run_id);
            outcome
        });
        let out1 = handle1.join().unwrap_or_else(|_| {
            SingleCallOutcome::Fallback("Call 1 线程异常终止".to_string(), EngineUsage::default())
        });
        let out2 = handle2.join().unwrap_or_else(|_| {
            SingleCallOutcome::Fallback("Call 2 线程异常终止".to_string(), EngineUsage::default())
        });
        (out1, out2)
    });

    if env.job.is_cancelled()
        || matches!(call1_outcome, SingleCallOutcome::Cancelled(_))
        || matches!(call2_outcome, SingleCallOutcome::Cancelled(_))
    {
        return Err(CANCELLED_MESSAGE.to_string());
    }

    let mut total_usage = EngineUsage::default();
    let (themes_section, call1_report) = unpack_outcome(
        ReportNarrativeCallId::ThemesEvolution,
        call1_outcome,
        &mut total_usage,
    );
    let (highlights_section, call2_report) = unpack_outcome(
        ReportNarrativeCallId::HighlightsPolish,
        call2_outcome,
        &mut total_usage,
    );

    // Call 1 完成后顺序执行 Call 3（若 Call 1 回退，Call 3 自动退回确定性蒸馏主题摘要继续运行）。
    env.job
        .set_current_step(env.run_id, ReportNarrativeCallId::PersonaClosing);
    let call3_prompt = build_call3_prompt(
        &prepared.pack,
        &prepared.quant,
        themes_section.as_ref(),
        &prepared.language,
    );
    let call3_outcome = invoke_call::<ReportNarrativePersonaSection>(
        &target,
        EngineSchemaKind::ReportNarrativePersona,
        call3_prompt,
        validate_call3,
    );
    env.job.record_call_completed(env.run_id);

    if env.job.is_cancelled() || matches!(call3_outcome, SingleCallOutcome::Cancelled(_)) {
        return Err(CANCELLED_MESSAGE.to_string());
    }

    let (persona_section, call3_report) = unpack_outcome(
        ReportNarrativeCallId::PersonaClosing,
        call3_outcome,
        &mut total_usage,
    );

    let priced = price_tokens(
        &prepared.profile,
        total_usage.input_tokens,
        total_usage.output_tokens,
        env.prices,
    );
    let actual_unpriced = if total_usage.known {
        priced.unpriced
    } else {
        true
    };
    let actual_cost = if total_usage.known {
        priced.amount
    } else {
        None
    };

    let created_at = env
        .now
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Secs, true);
    let all_succeeded =
        themes_section.is_some() && highlights_section.is_some() && persona_section.is_some();

    let dto = ReportNarrativeDto {
        period_key: prepared.period_key.clone(),
        start_date: prepared.start_date.clone(),
        end_date: prepared.end_date.clone(),
        distilled_fingerprint: prepared.distilled_fingerprint.clone(),
        engine_id: prepared.engine_id.clone(),
        model: prepared.model.clone(),
        language: prepared.language.clone(),
        from_cache: false,
        themes: themes_section,
        highlights: highlights_section,
        persona: persona_section,
        call_reports: vec![call1_report, call2_report, call3_report],
        actual_input_tokens: total_usage.input_tokens,
        actual_output_tokens: total_usage.output_tokens,
        actual_cost,
        actual_unpriced,
        created_at,
    };

    if all_succeeded {
        *cache_dto = Some(dto.clone());
    }
    Ok(dto)
}

fn invoke_call<T: DeserializeOwned>(
    target: &CallTarget<'_>,
    schema: EngineSchemaKind,
    prompt: String,
    validate: impl Fn(&T) -> bool,
) -> SingleCallOutcome<T> {
    let cancel = target.job.cancel_flag();
    if cancel.load(Ordering::SeqCst) {
        return SingleCallOutcome::Cancelled(EngineUsage::default());
    }
    let command = match build_engine_command(
        target.engine_id,
        target.work_dir,
        schema,
        prompt,
        target.model,
    ) {
        Ok(cmd) => cmd,
        Err(error) => return SingleCallOutcome::Fallback(error, EngineUsage::default()),
    };
    let stdout = match target.runner.run(&command, cancel) {
        Ok(out) => out,
        Err(EngineError::Cancelled) => {
            return SingleCallOutcome::Cancelled(EngineUsage::default());
        }
        Err(EngineError::Failed(stderr)) => {
            return SingleCallOutcome::Fallback(stderr, EngineUsage::default());
        }
    };
    let split = split_output(&stdout);
    match parse_structured::<T>(&split.payload) {
        Some(parsed) if validate(&parsed) => SingleCallOutcome::Success(parsed, split.usage),
        _ => {
            let snippet = truncate_chars(split.payload.trim(), 240);
            let reason = if snippet.is_empty() {
                "模型输出为空，无法解析为合法 JSON".to_string()
            } else {
                format!("模型输出不是合法结构化 JSON：{snippet}")
            };
            SingleCallOutcome::Fallback(reason, split.usage)
        }
    }
}

fn unpack_outcome<T>(
    call_id: ReportNarrativeCallId,
    outcome: SingleCallOutcome<T>,
    total_usage: &mut EngineUsage,
) -> (Option<T>, ReportNarrativeCallReport) {
    match outcome {
        SingleCallOutcome::Success(value, usage) => {
            total_usage.add(&usage);
            (
                Some(value),
                ReportNarrativeCallReport {
                    call_id,
                    status: ReportNarrativeCallStatus::Success,
                    error: None,
                },
            )
        }
        SingleCallOutcome::Fallback(error, usage) => {
            total_usage.add(&usage);
            (
                None,
                ReportNarrativeCallReport {
                    call_id,
                    status: ReportNarrativeCallStatus::Fallback,
                    error: Some(error),
                },
            )
        }
        SingleCallOutcome::Cancelled(usage) => {
            total_usage.add(&usage);
            (
                None,
                ReportNarrativeCallReport {
                    call_id,
                    status: ReportNarrativeCallStatus::Cancelled,
                    error: Some(CANCELLED_MESSAGE.to_string()),
                },
            )
        }
    }
}

fn validate_call1(section: &ReportNarrativeThemesSection) -> bool {
    !section.section_title.trim().is_empty()
        || !section.evolution_summary.trim().is_empty()
        || section
            .themes
            .iter()
            .any(|item| !item.title.trim().is_empty() || !item.summary.trim().is_empty())
}

fn validate_call2(section: &ReportNarrativeHighlightsSection) -> bool {
    // Call 2 在周期无排障/无高光时合法返回全空字段；只要 JSON 结构完整即接受。
    let _ = section;
    true
}

fn validate_call3(section: &ReportNarrativePersonaSection) -> bool {
    !section.title.trim().is_empty()
        || !section.description.trim().is_empty()
        || !section.closing_quote.trim().is_empty()
}
