use serde::{Deserialize, Serialize};

use super::report::ReportPeriod;
use super::report_semantic::ReportDebugActKind;
use super::work_notes::work_notes_language;

/// Stage 3 可选报告叙事增强后台任务状态（ADR 0039）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportNarrativeStatus {
    Idle,
    Running,
    Done,
    Cancelled,
    Error,
}

/// 固定 3-Call 叙事增强阶段标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportNarrativeCallId {
    ThemesEvolution,
    HighlightsPolish,
    PersonaClosing,
}

/// 单个 Call 的执行结果状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportNarrativeCallStatus {
    Success,
    Fallback,
    Cancelled,
}

/// Dry-Run 脱敏审计单轮外发负载与 token 预估。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeDryRunCall {
    pub call_id: ReportNarrativeCallId,
    pub prompt: String,
    pub estimated_input_tokens: i64,
    pub estimated_output_tokens: i64,
}

/// Call 1 润色后的单个探索方向条目（仅文案槽位，不改动任何数值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeThemeItem {
    pub id: String,
    pub title: String,
    pub summary: String,
}

/// Call 1 输出：探索方向标题/短评与阶段演进摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeThemesSection {
    pub section_title: String,
    pub evolution_summary: String,
    #[serde(default)]
    pub themes: Vec<ReportNarrativeThemeItem>,
}

/// Call 2 润色后的排障三幕剧单幕文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeDebugAct {
    pub kind: ReportDebugActKind,
    pub title: String,
    pub narration: String,
}

/// Call 2 润色后的排障三幕剧文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeDebugStory {
    pub title: String,
    pub subtitle: String,
    pub verdict_title: String,
    pub verdict_summary: String,
    #[serde(default)]
    pub acts: Vec<ReportNarrativeDebugAct>,
}

/// Call 2 润色后的单条人类高光点评（原话 quote 保持确定性脱敏文本，仅润色标签与点评）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeHumanMoment {
    pub id: String,
    pub badge: String,
    pub note: String,
}

/// Call 2 输出：排障三幕剧润色与人类高光点评。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeHighlightsSection {
    pub debug_story: Option<ReportNarrativeDebugStory>,
    pub human_moments_title: Option<String>,
    pub human_moments_subtitle: Option<String>,
    #[serde(default)]
    pub human_moments: Vec<ReportNarrativeHumanMoment>,
}

/// Call 3 输出：编程人格称号、特质文案与收官金句。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativePersonaSection {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub language_habits: Option<String>,
    #[serde(default)]
    pub traits: Vec<String>,
    pub closing_quote: String,
}

/// 单 Call 执行状态与透传原始 stderr（失败/超时/非法 JSON 时保留原文，供界面诊断）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeCallReport {
    pub call_id: ReportNarrativeCallId,
    pub status: ReportNarrativeCallStatus,
    pub error: Option<String>,
}

/// Stage 3 报告叙事增强产出 DTO（派生缓存与前端叠加共用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportNarrativeDto {
    pub period_key: String,
    pub start_date: String,
    pub end_date: String,
    pub distilled_fingerprint: String,
    pub engine_id: String,
    pub model: String,
    pub language: String,
    pub from_cache: bool,
    pub themes: Option<ReportNarrativeThemesSection>,
    pub highlights: Option<ReportNarrativeHighlightsSection>,
    pub persona: Option<ReportNarrativePersonaSection>,
    pub call_reports: Vec<ReportNarrativeCallReport>,
    pub actual_input_tokens: i64,
    pub actual_output_tokens: i64,
    pub actual_cost: Option<f64>,
    pub actual_unpriced: bool,
    pub created_at: String,
}

/// Stage 3 Dry-Run 审计与费用预估 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportNarrativePreviewDto {
    pub period_key: String,
    pub start_date: String,
    pub end_date: String,
    pub distilled_fingerprint: String,
    pub has_semantic_pack: bool,
    pub engine_id: String,
    pub model: String,
    pub language: String,
    pub writes_session_dir: bool,
    pub estimated_calls: i64,
    pub estimated_secs: i64,
    pub estimated_input_tokens: i64,
    pub estimated_output_tokens: i64,
    pub estimated_cost: Option<f64>,
    pub estimated_unpriced: bool,
    pub dry_run_calls: Vec<ReportNarrativeDryRunCall>,
    pub cache_hit: bool,
    pub cached: Option<ReportNarrativeDto>,
}

/// Stage 3 后台任务轮询进度 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportNarrativeProgressDto {
    pub run_id: u64,
    pub period_key: String,
    pub status: ReportNarrativeStatus,
    pub completed_calls: u32,
    pub total_calls: u32,
    pub current_step: Option<ReportNarrativeCallId>,
    pub error: String,
    pub result: Option<ReportNarrativeDto>,
}

/// Stage 3 预览 / 生成请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportNarrativeParams {
    pub period: ReportPeriod,
    pub engine_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub force: bool,
}

impl ReportNarrativeParams {
    pub fn engine_id(&self) -> &str {
        let trimmed = self.engine_id.trim();
        if trimmed.is_empty() {
            "codex"
        } else {
            trimmed
        }
    }

    pub fn model_id(&self) -> &str {
        self.model.trim()
    }

    pub fn language_id(&self) -> &'static str {
        work_notes_language(&self.language)
    }
}
