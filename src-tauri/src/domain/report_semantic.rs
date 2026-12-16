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

/// 口头禅条目（用户口头禅或 AI 助手口头禅）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportCatchphrase {
    pub id: String,
    pub text: ReportRedactedText,
    pub count: u32,
    pub session_count: u32,
}

/// 用户高频常发消息类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportFrequentPromptKind {
    Nudge,
    Command,
    Phrase,
}

/// 用户最常发给 AI 的高频短消息条目（经基线/隐私双字段脱敏）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportFrequentPrompt {
    pub text: ReportRedactedText,
    pub kind: ReportFrequentPromptKind,
    pub count: u32,
    pub session_count: u32,
}

/// 用户高频触发的斜杠命令条目（如 `/commit`、`/plan`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSlashCommandCount {
    pub command: ReportRedactedText,
    pub count: u32,
    pub session_count: u32,
}

/// 对话互动习惯摘要（不含原始正文）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDialogueHabits {
    pub total_user_turns: u32,
    pub assistant_turn_count: u32,
    pub nudge_turn_count: u32,
    pub nudge_pct: i64,
    pub slash_command_count: u32,
    pub longest_session_turns: u32,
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
    #[serde(default)]
    pub ai_catchphrases: Vec<ReportCatchphrase>,
    #[serde(default)]
    pub frequent_prompts: Vec<ReportFrequentPrompt>,
    #[serde(default)]
    pub slash_commands: Vec<ReportSlashCommandCount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue_habits: Option<ReportDialogueHabits>,
    pub languages: Vec<ReportMentionedLanguage>,
    pub prompt_style: ReportPromptStyleProfile,
}

/// 探索方向确定性领域分类枚举 ID（不含自然语言，文案与摘要在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportThemeDomainId {
    FrontendUi,
    BackendApi,
    DataStorage,
    SystemsPerformance,
    TestingQuality,
    DebuggingOps,
    DevopsBuild,
    AiWorkflow,
    ArchitectureRefactor,
    GeneralEngineering,
}

/// 阶段演进时间轴粒度（按周期长度自适应）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportEvolutionGranularity {
    #[default]
    None,
    Quarter,
    MonthWeek,
    Month,
}

/// 探索方向关联项目（成对基线脱敏展示名 + 周期匿名代号）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportThemeProjectRef {
    pub name: ReportRedactedText,
    pub alias: String,
    pub session_count: u32,
}

/// 单个核心探索方向聚类条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportThemeCluster {
    pub id: String,
    pub domain: ReportThemeDomainId,
    pub session_count: u32,
    pub share_pct: i64,
    pub keywords: Vec<ReportRedactedText>,
    /// 演进轴上该主题最活跃的阶段槽（如 `Q2` / `W3` / `2026-04`），无演进轴时为 `None`。
    pub peak_bucket: Option<String>,
    /// 该主题最活跃的本地小时（0–23）。
    pub peak_hour: Option<u8>,
    pub projects: Vec<ReportThemeProjectRef>,
}

/// 演进时间轴单个槽位内某探索方向的会话数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportThemeBucketCount {
    pub theme_id: String,
    pub session_count: u32,
}

/// 周期演进时间轴单个阶段槽位（Q1–Q4 / W1–W5 / YYYY-MM）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportThemeEvolutionPoint {
    pub bucket: String,
    pub total_sessions: u32,
    pub dominant_theme_id: Option<String>,
    pub dominant_domain: Option<ReportThemeDomainId>,
    pub theme_counts: Vec<ReportThemeBucketCount>,
}

/// 第 8 张条件卡片「探索方向与阶段演进（themes）」结构化数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportThemesDto {
    pub clustered_sessions: u32,
    pub themes: Vec<ReportThemeCluster>,
    pub evolution_granularity: ReportEvolutionGranularity,
    pub evolution: Vec<ReportThemeEvolutionPoint>,
}

/// 排障三幕剧分幕类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportDebugActKind {
    Setup,
    Twist,
    Resolution,
}

/// 排障三幕剧收官短评骨架枚举 ID（文案在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportDebugVerdictId {
    MarathonDebug,
    RootCauseHunter,
    CleanBreakthrough,
    LateNightRescue,
}

/// 排障三幕剧单幕摘录（无代码块、基线/隐私双字段脱敏）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDebugAct {
    pub kind: ReportDebugActKind,
    pub turn_index: u32,
    pub excerpt: ReportRedactedText,
}

/// 第 9 张条件卡片「硬核排障三幕剧（debug_story）」结构化数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDebugStoryDto {
    pub date: String,
    pub source: String,
    pub project: Option<ReportRedactedText>,
    pub project_alias: Option<String>,
    pub turn_count: u32,
    pub error_signal_count: u32,
    pub verdict_id: ReportDebugVerdictId,
    pub acts: Vec<ReportDebugAct>,
    pub candidate_count: u32,
}

/// 有趣人类发言录标签枚举 ID（文案与短评在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportHumanMomentTagId {
    Eureka,
    PlotTwist,
    SoulQuestion,
    StrictConstraint,
    HumorousBanter,
    Meltdown,
}

/// 单条精选人类发言。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportHumanMomentItem {
    pub id: String,
    pub tag: ReportHumanMomentTagId,
    pub quote: ReportRedactedText,
    pub date: String,
    pub source: String,
    pub project: Option<ReportRedactedText>,
    pub project_alias: Option<String>,
}

/// 第 10 张条件卡片「有趣人类发言录与破防瞬间（human_moments）」结构化数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportHumanMomentsDto {
    pub moments: Vec<ReportHumanMomentItem>,
    #[serde(default)]
    pub meltdown_moments: Vec<ReportHumanMomentItem>,
    #[serde(default)]
    pub meltdown_count: u32,
    pub candidate_count: u32,
}

/// 供 Stage 3 可选 CLI 增强复用的无代码、全隐私脱敏主题摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledTheme {
    pub id: String,
    pub domain: ReportThemeDomainId,
    pub session_count: u32,
    pub share_pct: i64,
    pub keywords: Vec<String>,
    pub peak_bucket: Option<String>,
    pub project_aliases: Vec<String>,
}

/// 供 Stage 3 可选 CLI 增强复用的演进时间轴摘要槽位。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledEvolutionBucket {
    pub bucket: String,
    pub total_sessions: u32,
    pub dominant_theme_id: Option<String>,
    pub dominant_domain: Option<ReportThemeDomainId>,
}

/// 供 Stage 3 可选 CLI 增强复用的无代码脱敏排障单幕。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledDebugAct {
    pub kind: ReportDebugActKind,
    pub excerpt: String,
}

/// 供 Stage 3 可选 CLI 增强复用的无代码脱敏排障三幕剧。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledDebugStory {
    pub date: String,
    pub project_alias: Option<String>,
    pub turn_count: u32,
    pub verdict_id: ReportDebugVerdictId,
    pub acts: Vec<ReportDistilledDebugAct>,
}

/// 供 Stage 3 可选 CLI 增强复用的无代码脱敏人类发言。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledHumanMoment {
    pub id: String,
    pub tag: ReportHumanMomentTagId,
    pub date: String,
    pub project_alias: Option<String>,
    pub quote: String,
}

/// 归并近义表达后的用户口头禅，使用词表中的脱敏标签，不作为逐字引文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRecurringPhrase {
    pub label: String,
    pub turns: u32,
    pub sessions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportUserIntent {
    PlanFirst,
    LimitScope,
    Verify,
    Investigate,
    Simplify,
    Review,
    Implement,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportIntentCount {
    pub intent: ReportUserIntent,
    pub sessions: u32,
}

/// 年报的人物画像依据。只统计保留的用户发言，不含助手回复和机械确认。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportAnnualDialogue {
    pub sessions: u32,
    pub user_turns: u32,
    pub question_pct: i64,
    pub polite_pct: i64,
    pub avg_prompt_chars: u32,
    pub longest_session_turns: u32,
    pub recurring_phrase: Option<ReportRecurringPhrase>,
    #[serde(default)]
    pub top_intents: Vec<ReportIntentCount>,
}

/// 供 Stage 3 可选 CLI 叙事增强复用的无代码、全隐私脱敏蒸馏摘要包（ADR 0039）。
/// 所有文本均来自隐私全打码版，仅含匿名项目代号（`Project-01`…），不含源代码、密钥、路径、邮箱或私网 IP。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDistilledPack {
    pub period_key: String,
    pub start_date: String,
    pub end_date: String,
    pub sampled_sessions: u32,
    pub top_terms: Vec<String>,
    pub catchphrases: Vec<String>,
    #[serde(default)]
    pub ai_catchphrases: Vec<String>,
    #[serde(default)]
    pub frequent_prompts: Vec<String>,
    #[serde(default)]
    pub slash_commands: Vec<String>,
    pub languages: Vec<String>,
    pub prompt_style: Option<ReportPromptStyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annual_dialogue: Option<ReportAnnualDialogue>,
    pub themes: Vec<ReportDistilledTheme>,
    pub evolution_granularity: ReportEvolutionGranularity,
    pub evolution_buckets: Vec<ReportDistilledEvolutionBucket>,
    pub debug_story: Option<ReportDistilledDebugStory>,
    pub human_moments: Vec<ReportDistilledHumanMoment>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_skill_usage: Option<super::ReportToolSkillUsage>,
    pub vocabulary: Option<ReportVocabularyDto>,
    #[serde(default)]
    pub themes: Option<ReportThemesDto>,
    #[serde(default)]
    pub debug_story: Option<ReportDebugStoryDto>,
    #[serde(default)]
    pub human_moments: Option<ReportHumanMomentsDto>,
    #[serde(default)]
    pub distilled_fingerprint: String,
    #[serde(default)]
    pub distilled_pack: ReportDistilledPack,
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
