use super::overview::OverviewDto;
use super::ReportUsageMetrics;
use serde::{Deserialize, Serialize};

/// 报告要取的周期。`week` / `month` / `year` 用 `offset`（`include_current = false` 时 0 是最近一个
/// 已结束完整周期；`include_current = true` 且 `offset = 0` 是当前进行中自然周期）。
/// `custom` 用闭区间 `from` / `to`（`YYYY-MM-DD`，含当天，最长 366 天）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportPeriod {
    pub kind: ReportPeriodKind,
    #[serde(default)]
    pub offset: u32,
    #[serde(default)]
    pub include_current: bool,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportPeriodKind {
    Week,
    Month,
    Year,
    Custom,
}

/// 报告入口 DTO。七个槽位只来自消耗记录；`cursor_account` 是另开分区。
/// 洞察 payload 不含自然语言。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportDto {
    pub period_kind: ReportPeriodKind,
    pub offset: u32,
    /// 周期结束日是否为本地今天（即进行中周期，如本周/本月/今年至今或包含今天的区间）。
    pub is_in_progress: bool,
    /// 周期第一天（本地日历日，含）。
    pub start_date: String,
    /// 周期最后一天（本地日历日，含）。
    pub end_date: String,
    pub has_data: bool,
    pub totals: OverviewDto,
    /// 周期内每个本地日历日一根柱，零也是 0，不是缺省。
    pub days: Vec<ReportDayPoint>,
    /// 来源 token 占比。只含 token > 0 的来源；`pct` 已是整数，前端不重算。
    pub sources: Vec<ReportShareSlice>,
    /// 按 token 降序最多三条模型名；不足三条有几条列几条。
    pub models: Vec<String>,
    pub insights: Vec<ReportInsight>,
    /// 当期 Cursor 账号用量。有 token 才有值；不并入 totals / days / sources / models / insights。
    pub cursor_account: Option<ReportCursorAccount>,
    /// Wrapped 消耗记录基础扩展区块（与经典海报同一次原子查询返回）。
    pub wrapped: ReportWrappedDto,
}

/// 报告中可展示的 Wrapped 卡片 ID（见 ADR 0039）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportCardId {
    Cover,
    Overview,
    Rhythm,
    AnnualReview,
    AnnualMoments,
    AnnualJourney,
    CostCache,
    ResponseSpeed,
    Circadian,
    LateNight,
    Vocabulary,
    ToolSkillUsage,
    Themes,
    DebugStory,
    HumanMoments,
    Persona,
}

/// 初始卡片清单条目，标明卡片是否因当期数据可用而启用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportCardManifestItem {
    pub id: ReportCardId,
    pub enabled: bool,
}

/// 周期内规范项目排行（仅来自本地消耗记录，不含 Cursor 账号用量；已跳过空值与通用占位目录名）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportProjectRank {
    pub name: String,
    pub alias: String,
    pub total_tokens: i64,
    pub session_count: i64,
    pub share_pct: i64,
    pub cost: Option<f64>,
}

/// 基于消耗记录规则的编程人格枚举 ID（不含自然语言，文案在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportPersonaId {
    NightArchitect,
    PolyglotOrchestrator,
    DeepDiver,
    CacheAlchemist,
    SprintBuilder,
    FocusedCraftsman,
}

/// 确定性作息人格枚举 ID（不含自然语言，文案在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportChronotypeId {
    EarlyBird,
    DaylightBuilder,
    NightOwl,
    AlwaysOn,
}

/// 工作日 vs 周末日均对比枚举 ID（不含自然语言，文案在前端经 i18n 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportWeekdayBalanceId {
    WeekdayOnly,
    WeekendOnly,
    WeekdayHeavier,
    WeekendHeavier,
    Balanced,
}

/// 节奏热力图单日按来源拆分明细（仅含正消耗，按 `total_tokens` 降序、同值按 `source` 升序）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythmDaySource {
    pub source: String,
    pub total_tokens: i64,
}

/// 节奏热力图单日单元格。`level` 为 0–4（0 为无消耗，1–4 为非零日动态分位数色阶）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythmDay {
    pub date: String,
    pub total_tokens: i64,
    pub session_count: i64,
    pub top_source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ReportRhythmDaySource>,
    pub level: u8,
}

/// 节奏月度汇总。`month` 格式 `YYYY-MM`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythmMonth {
    pub month: String,
    pub total_tokens: i64,
    pub active_days: u32,
}

/// 最长连续活跃区间（本地 00:00 日历日）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportStreakSpan {
    pub days: u32,
    pub start_date: String,
    pub end_date: String,
}

/// 节奏卡（rhythm）结构化数据。核心数值按本地 00:00 日切，与概览 100% 一致；
/// `heatmap_days` 在周期内存在 Cursor 账号用量缓存时额外提供叠加 Cursor 后的热力图单元格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythm {
    pub days: Vec<ReportRhythmDay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heatmap_days: Option<Vec<ReportRhythmDay>>,
    pub months: Vec<ReportRhythmMonth>,
    pub active_days: u32,
    pub total_days: u32,
    pub longest_streak: Option<ReportStreakSpan>,
    pub peak_day: Option<ReportRhythmDay>,
}

/// 仅年报展示。季度范围截至报告结束日，同比使用上年同一日历区间。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportAnnualReview {
    pub quarters: Vec<ReportAnnualQuarter>,
    pub comparison: Option<ReportAnnualComparison>,
    pub sparse_comparison: bool,
    pub history: Vec<AnnualPeriod>,
    pub highlights: Vec<AnnualHighlight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marathon: Option<AnnualMarathon>,
    pub leaders: Vec<AnnualLeader>,
    pub projects: Vec<AnnualProject>,
    pub monthly_models: Vec<Option<super::ReportRedactedText>>,
    pub quiz_month: Option<u32>,
}

/// 年报单场最长马拉松会话（仅来自本机消耗记录）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnualMarathon {
    pub date: String,
    pub source: String,
    pub turn_count: i64,
    pub total_tokens: i64,
    pub duration_minutes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<super::ReportRedactedText>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnualPeriod {
    pub year: i32,
    pub active_months: usize,
    pub active_days: u32,
    pub total_tokens: i64,
    pub daily_average: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnualHighlight {
    pub date: String,
    pub milestone: Option<u32>,
    pub sessions: Option<i64>,
    pub tied: bool,
    pub streak: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnualLeader {
    pub model: super::ReportRedactedText,
    pub active_days: usize,
    pub total_tokens: i64,
    pub share_pct: i64,
    pub most_days: bool,
    pub most_tokens: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnualProject {
    pub name: super::ReportRedactedText,
    pub monthly_days: Vec<u32>,
    pub consecutive_years: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportAnnualQuarter {
    pub quarter: u8,
    pub total_tokens: i64,
    pub active_days: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportAnnualComparison {
    pub start_date: String,
    pub end_date: String,
    pub total_tokens: ReportAnnualMetric,
    pub output_tokens: ReportAnnualMetric,
    pub sessions: ReportAnnualMetric,
    pub active_days: ReportAnnualMetric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportAnnualMetric {
    pub current: i64,
    pub previous: i64,
    /// 相对变化率。上年同期为零时无变化率。
    pub change_ratio: Option<f64>,
}

/// 24 小时生物钟卡（circadian）结构化数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportCircadian {
    /// 7×24 本地星期（0 = 周一 … 6 = 周日）× 小时（0–23）token 矩阵。
    pub weekday_hour_matrix: [[i64; 24]; 7],
    /// 24 小时径向分布（与 `hour_of_day` 一致）。
    pub hourly_tokens: [i64; 24],
    pub peak_start_hour: u8,
    pub peak_end_hour: u8,
    pub peak_window_tokens: i64,
    pub peak_window_pct: i64,
    pub quiet_start_hour: u8,
    pub quiet_end_hour: u8,
    pub quiet_window_tokens: i64,
    pub weekday_total_tokens: i64,
    pub weekend_total_tokens: i64,
    pub weekday_days: u32,
    pub weekend_days: u32,
    pub weekday_daily_avg: i64,
    pub weekend_daily_avg: i64,
    pub weekday_balance: ReportWeekdayBalanceId,
    pub chronotype: ReportChronotypeId,
}

/// 凌晨 / 黄金时刻性质：跨午夜连轴转、凌晨早醒新起灵感，以及年报无熬夜时的晨光首单与巅峰心流兜底。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportLateNightKind {
    DeepGrind,
    EarlyInspiration,
    GoldenDawn,
    GoldenPeak,
}

/// 深夜最晚时刻卡（late_night）结构化数据。仅采用 05:00 逻辑编码日切分；无 00:00–04:59 活跃记录时为 `None`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportLateNight {
    pub latest_time: String,
    pub latest_hour: u8,
    pub latest_minute: u8,
    pub calendar_date: String,
    pub logical_date: String,
    pub late_night_days: u32,
    pub late_night_tokens: i64,
    pub late_night_pct: i64,
    pub kind: ReportLateNightKind,
    pub source: String,
    pub project: Option<String>,
    pub project_alias: Option<String>,
}

/// 编程人格的数据实证特质（仅含枚举 ID 与数值/来源标识，不含自然语言）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReportPersonaTrait {
    ActiveCadence {
        active_days: u32,
        total_days: u32,
    },
    LongestStreak {
        days: u32,
    },
    Chronotype {
        chronotype: ReportChronotypeId,
    },
    NightOwlRatio {
        night_pct: i64,
    },
    PeakFocusWindow {
        start_hour: u8,
        end_hour: u8,
    },
    SourceDiversity {
        source_count: u32,
        top_source: String,
        top_source_pct: i64,
    },
    ModelDiversity {
        model_count: u32,
        top_model: super::ReportRedactedText,
        top_model_pct: i64,
    },
    SingleSourceLoyalty {
        source: String,
        pct: i64,
    },
    CacheEfficiency {
        cache_hit_pct: i64,
    },
    SessionDepth {
        avg_tokens: i64,
        session_count: i64,
    },
    ProjectFocus {
        project_count: u32,
        top_project_pct: i64,
    },
}

/// 编程人格五维开发风格光谱（各项 0–100 整数，用于多维打分竞选与光谱条渲染）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportPersonaSpectrum {
    pub orchestration: u8,
    pub depth: u8,
    pub night_flow: u8,
    pub cache_craft: u8,
    pub cadence: u8,
}

/// 编程人格结构化证据负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportPersona {
    pub id: ReportPersonaId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_id: Option<ReportPersonaId>,
    pub traits: Vec<ReportPersonaTrait>,
    pub active_days: u32,
    pub total_days: u32,
    pub longest_streak_days: u32,
    pub chronotype: ReportChronotypeId,
    pub avg_tokens_per_session: i64,
    pub cache_hit_pct: Option<i64>,
    pub source_count: u32,
    #[serde(default)]
    pub model_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_model: Option<super::ReportRedactedText>,
    pub project_count: u32,
    pub night_pct: i64,
    #[serde(default)]
    pub spectrum: ReportPersonaSpectrum,
}

/// Wrapped 基础消耗记录扩展区块。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportWrappedDto {
    pub top_projects: Vec<ReportProjectRank>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<super::ReportRedactedText>,
    pub rhythm: Option<ReportRhythm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annual_review: Option<ReportAnnualReview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<ReportUsageMetrics>,
    pub circadian: Option<ReportCircadian>,
    pub late_night: Option<ReportLateNight>,
    pub persona: Option<ReportPersona>,
    pub cards_manifest: Vec<ReportCardManifestItem>,
}

/// 仅统计本地消耗记录的规范项目汇总（不叠加 Cursor 账号用量）。
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectUsageRow {
    pub project: String,
    pub total_tokens: i64,
    pub session_count: i64,
    pub cost: Option<f64>,
}

/// 周期内单日本地活动明细（严格按本地 00:00 日历日切分，不含 Cursor 账号用量）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalDayActivityRow {
    pub date: String,
    pub total_tokens: i64,
    pub session_count: i64,
    pub top_source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ReportRhythmDaySource>,
}

/// 深夜最晚时刻（00:00–04:59，05:00 逻辑切日）SQL/内存聚合原始结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LateNightQuerySummary {
    pub latest_calendar_date: String,
    pub latest_logical_date: String,
    pub latest_hour: u8,
    pub latest_minute: u8,
    pub latest_source: String,
    pub latest_session_id: String,
    pub latest_project: String,
    pub latest_session_crossed_midnight: bool,
    pub late_night_days: u32,
    pub late_night_tokens: i64,
}

/// 年报无 00:00–04:59 记录时的黄金时刻兜底类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldenMomentKind {
    Dawn,
    Peak,
}

/// 年报黄金时刻兜底（优先 05:00–08:59 晨光首单，否则取全年单笔心流巅峰）SQL/内存聚合原始结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenMomentQuerySummary {
    pub kind: GoldenMomentKind,
    pub calendar_date: String,
    pub hour: u8,
    pub minute: u8,
    pub source: String,
    pub session_id: String,
    pub project: String,
    pub window_days: u32,
    pub window_tokens: i64,
}

/// 单场最长马拉松会话（按调用轮数、总 Token 排序）SQL/内存聚合原始结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarathonSessionQuerySummary {
    pub local_date: String,
    pub source: String,
    pub session_id: String,
    pub turn_count: i64,
    pub total_tokens: i64,
    pub duration_minutes: u32,
    pub project: String,
}

/// 报告上单独分区的 Cursor 账号用量。云端口径，不进七个槽位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportCursorAccount {
    pub total_tokens: i64,
    pub event_count: i64,
    pub cost: Option<f64>,
    /// 按 token 降序最多三条具名模型。
    pub models: Vec<String>,
    /// 成对脱敏后的模型名（供前端 0ms 隐私打码切换）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redacted_models: Vec<super::ReportRedactedText>,
}

/// 报告占比条上的一段。`name` 是来源标识；`pct` 是整数百分比。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportShareSlice {
    pub name: String,
    pub pct: i64,
}

/// 报告按天序列上的一天。`date` 是本地日历日 `YYYY-MM-DD`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportDayPoint {
    pub date: String,
    pub total_tokens: i64,
}

/// 报告洞察。`kind` + 数值/标识符，不含文案。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReportInsight {
    NightShare {
        night_tokens: i64,
        total_tokens: i64,
        pct: i64,
    },
    PeakHours {
        start_hour: u8,
        end_hour: u8,
    },
    /// `weekday`：0 = 周一 … 6 = 周日。
    BusiestDay {
        weekday: u8,
    },
    TopSession {
        by: ReportTopSessionBy,
        source: String,
        session_id: String,
        project: Option<String>,
        #[serde(default)]
        project_alias: Option<String>,
        cost: Option<f64>,
        total_tokens: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportTopSessionBy {
    Cost,
    Tokens,
}
