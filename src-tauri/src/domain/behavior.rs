use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 行为画像事件索引覆盖率：区分已就绪会话、待补建/未索引会话与无正文来源会话。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorIndexCoverageDto {
    /// 已就绪（事件代次已发布、非脏且汇总已落库）的顶层非折叠会话数 N。
    pub indexed_sessions: i64,
    /// 当前筛选范围内全部顶层非折叠本机会话数 M（不含 Cursor 账号用量）。
    pub total_sessions: i64,
    /// 无对话正文来源（如 Aider / Warp / Windsurf）或仅消耗记录会话数。
    pub bodyless_sessions: i64,
    /// 有正文能力但尚未索引或待补建（脏索引）的会话数。
    pub pending_sessions: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorHistogramBinDto {
    pub key: String,
    pub label: String,
    pub count: i64,
    pub is_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BehaviorHistogramDto {
    pub bins: Vec<BehaviorHistogramBinDto>,
    pub sample_count: i64,
    pub median: Option<f64>,
}

/// 全来源工具 9 大分类，跨 39 个来源统一归类着色与 16 周堆叠趋势。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorToolCategory {
    Read,
    Write,
    Search,
    Shell,
    Web,
    Agent,
    Plan,
    Mcp,
    Other,
}

impl BehaviorToolCategory {
    pub const ALL: [Self; 9] = [
        Self::Read,
        Self::Write,
        Self::Search,
        Self::Shell,
        Self::Web,
        Self::Agent,
        Self::Plan,
        Self::Mcp,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Search => "search",
            Self::Shell => "shell",
            Self::Web => "web",
            Self::Agent => "agent",
            Self::Plan => "plan",
            Self::Mcp => "mcp",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BehaviorTopToolDto {
    pub name: String,
    pub category: BehaviorToolCategory,
    pub call_count: i64,
    pub failure_count: i64,
    pub session_count: i64,
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorToolCategoryTotalDto {
    pub category: BehaviorToolCategory,
    pub call_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorToolWeekDto {
    /// 本地 ISO 周键（`YYYY-Www`）。
    pub week: String,
    pub total_calls: i64,
    pub categories: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorTopSkillDto {
    pub name: String,
    pub call_count: i64,
    pub session_count: i64,
    pub sources: Vec<String>,
}

/// `Lean start` 维度的数据来源：真实首轮注入快照，或缺失快照时用首轮 prompt 估算。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeanStartMethod {
    InjectedSnapshot,
    FirstTurnPromptEstimate,
}

/// 来源级上下文健康的 9 类确定性行为标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextHealthTag {
    CacheFriendly,
    CacheMisses,
    HeavyStart,
    McpHeavy,
    FillsFast,
    RunsNearFull,
    Compacts,
    Steady,
    Flaky,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceContextHealthDto {
    pub source: String,
    pub application: String,
    pub session_count: i64,
    pub indexed_session_count: i64,
    /// 按可用维度权重重归一化后的 0–100 总分；4 维全缺时为空。
    pub overall_score: Option<f64>,
    pub available_dimensions: u8,
    pub total_dimensions: u8,
    pub cache_score: Option<f64>,
    pub cache_hit_rate: Option<f64>,
    pub lean_start_score: Option<f64>,
    pub lean_start_ratio: Option<f64>,
    pub lean_start_method: Option<LeanStartMethod>,
    pub pace_score: Option<f64>,
    pub median_growth_per_turn_ratio: Option<f64>,
    pub p90_peak_fill_ratio: Option<f64>,
    pub compaction_session_rate: Option<f64>,
    pub reliability_score: Option<f64>,
    pub tool_failure_rate: Option<f64>,
    pub mcp_share: Option<f64>,
    pub tags: Vec<ContextHealthTag>,
}

/// 来源统计「行为画像与健康」：只读本机消耗记录与已就绪事件索引。
///
/// 活跃时长按会话把间隔不超过 5 分钟的调用连成墙钟，再把重叠区间并成一份。
/// 星期和小时用本地日历，与工作时间线同一套日界，不用 UTC 切日。
/// Cursor 账号用量不在这张 DTO 里。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BehaviorPortraitDto {
    /// 合并重叠后的活跃时长，单位分钟。
    pub active_minutes: f64,
    /// 周一=0 … 周日=6，每行 24 小时，单位分钟。长度 168。
    pub heatmap_minutes: Vec<f64>,
    pub busiest_weekday: Option<u8>,
    pub busiest_hour: Option<u8>,
    pub busiest_minutes: f64,
    /// 本地日历日上，至少有一条计入记录的最长连续天数。
    pub streak_days: i64,
    pub session_count: i64,
    /// 每个 `(source, session_id)` 的 Token 合计，线性插值中位数。没有会话时为空。
    pub session_token_median: Option<f64>,
    /// 同上口径的 P90。
    pub session_token_p90: Option<f64>,
    #[serde(default)]
    pub index_coverage: BehaviorIndexCoverageDto,
    pub message_histogram: BehaviorHistogramDto,
    pub active_duration_histogram: BehaviorHistogramDto,
    pub autonomy_histogram: BehaviorHistogramDto,
    #[serde(default)]
    pub total_tool_calls: i64,
    #[serde(default)]
    pub top_tools: Vec<BehaviorTopToolDto>,
    #[serde(default)]
    pub tool_categories: Vec<BehaviorToolCategoryTotalDto>,
    #[serde(default)]
    pub tool_trend_weeks: Vec<BehaviorToolWeekDto>,
    #[serde(default)]
    pub top_skills: Vec<BehaviorTopSkillDto>,
    #[serde(default)]
    pub context_health: Vec<SourceContextHealthDto>,
}

impl BehaviorPortraitDto {
    pub fn empty() -> Self {
        Self {
            active_minutes: 0.0,
            heatmap_minutes: vec![0.0; 168],
            busiest_weekday: None,
            busiest_hour: None,
            busiest_minutes: 0.0,
            streak_days: 0,
            session_count: 0,
            session_token_median: None,
            session_token_p90: None,
            index_coverage: BehaviorIndexCoverageDto::default(),
            message_histogram: crate::behavior_health::build_message_histogram(&[]),
            active_duration_histogram: crate::behavior_health::build_active_duration_histogram(&[]),
            autonomy_histogram: crate::behavior_health::build_autonomy_histogram(&[]),
            total_tool_calls: 0,
            top_tools: Vec::new(),
            tool_categories: Vec::new(),
            tool_trend_weeks: Vec::new(),
            top_skills: Vec::new(),
            context_health: Vec::new(),
        }
    }
}
