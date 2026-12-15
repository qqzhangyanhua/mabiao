use serde::{Deserialize, Serialize};

use super::report::ReportCardManifestItem;

/// Stage 2 本机对话语义分析后台任务状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportSemanticStatus {
    Idle,
    Running,
    Done,
    Cancelled,
    Error,
}

/// 基线密钥脱敏 + 隐私全打码成对文本，供前端零正则 0ms 切换（ADR 0039）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRedactedText {
    pub baseline: String,
    pub privacy: String,
}

/// 常规 Skill / 模板 / 机械指令过滤摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSemanticFilterSummary {
    pub total_user_turns: u32,
    pub kept_user_turns: u32,
    pub filtered_slash_commands: u32,
    pub filtered_template_turns: u32,
    pub filtered_mechanical_turns: u32,
}

/// 本机对话语义分析覆盖率与抽样披露元信息。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSemanticCoverage {
    pub total_sessions: u32,
    pub ready_sessions: u32,
    pub sampled_sessions: u32,
    pub unready_sessions: u32,
    pub excluded_generated_sessions: u32,
    pub bodyless_sources: Vec<String>,
    pub bodyless_source_count: u32,
    pub is_sampled: bool,
    pub sample_cap: u32,
    pub filter_summary: ReportSemanticFilterSummary,
}

/// 高频技术词条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportVocabularyTerm {
    pub key: String,
    pub text: ReportRedactedText,
    pub count: u32,
    pub session_count: u32,
    /// 视觉权重分层（1 = 常规，2 = 较热，3 = 核心）。
    pub weight_tier: u8,
}

/// AI 口头禅条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportCatchphrase {
    pub id: String,
    pub text: ReportRedactedText,
    pub count: u32,
    pub session_count: u32,
}

/// 编程语言提及统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportMentionedLanguage {
    pub name: String,
    pub count: u32,
    pub session_count: u32,
    pub share_pct: i64,
}

/// 提问风格画像枚举 ID（不含自然语言，文案在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportPromptStyleId {
    ConciseCommander,
    DetailedArchitect,
    CuriousExplorer,
    PoliteCollaborator,
    IterativeRefiner,
}

/// 提问风格画像结构化证据负载。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportPromptStyleProfile {
    pub id: ReportPromptStyleId,
    pub avg_prompt_chars: u32,
    pub median_prompt_chars: u32,
    pub question_pct: i64,
    pub polite_pct: i64,
    pub code_block_pct: i64,
    pub kept_turn_count: u32,
    pub avg_turns_per_session: f64,
}

/// 对话工具调用名计数摘要（仅读 `tool_call.name`，不读 `tool_result` 或 `Deferred` 正文；名称经双字段脱敏）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportToolCount {
    pub name: ReportRedactedText,
    pub count: u32,
    pub session_count: u32,
}

/// 第 7 张条件卡片「高频词与口头禅（vocabulary）」结构化数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportVocabularyDto {
    pub top_terms: Vec<ReportVocabularyTerm>,
    pub catchphrases: Vec<ReportCatchphrase>,
    pub languages: Vec<ReportMentionedLanguage>,
    pub prompt_style: ReportPromptStyleProfile,
}

/// Stage 2 本机对话语义确定性蒸馏结果 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportSemanticDto {
    pub period_key: String,
    pub start_date: String,
    pub end_date: String,
    pub analyzer_version: u32,
    pub from_cache: bool,
    pub coverage: ReportSemanticCoverage,
    pub top_tools: Vec<ReportToolCount>,
    pub vocabulary: Option<ReportVocabularyDto>,
    pub cards_manifest: Vec<ReportCardManifestItem>,
}

/// Stage 2 异步分析轮询进度 DTO。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportSemanticProgressDto {
    pub run_id: u64,
    pub period_key: String,
    pub status: ReportSemanticStatus,
    pub done: u32,
    pub total: u32,
    pub error: String,
    pub result: Option<ReportSemanticDto>,
}
