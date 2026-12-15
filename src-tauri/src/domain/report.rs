use super::overview::OverviewDto;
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

/// 报告中可展示的 Wrapped 卡片 ID（与 ADR 0039 统一 10 卡目录对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportCardId {
    Cover,
    Overview,
    Rhythm,
    Circadian,
    LateNight,
    Vocabulary,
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

/// 节奏热力图单日单元格。`level` 为 0–4（0 为无消耗，1–4 为非零日动态分位数色阶）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythmDay {
    pub date: String,
    pub total_tokens: i64,
    pub session_count: i64,
    pub top_source: Option<String>,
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

/// 节奏卡（rhythm）结构化数据。所有数值按本地 00:00 日切，与概览 100% 一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRhythm {
    pub days: Vec<ReportRhythmDay>,
    pub months: Vec<ReportRhythmMonth>,
    pub active_days: u32,
    pub total_days: u32,
    pub longest_streak: Option<ReportStreakSpan>,
    pub peak_day: Option<ReportRhythmDay>,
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

/// 凌晨编码性质：跨午夜连轴转 vs 凌晨早醒新起灵感。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportLateNightKind {
    DeepGrind,
    EarlyInspiration,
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

/// 编程人格结构化证据负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportPersona {
    pub id: ReportPersonaId,
    pub traits: Vec<ReportPersonaTrait>,
    pub active_days: u32,
    pub total_days: u32,
    pub longest_streak_days: u32,
    pub chronotype: ReportChronotypeId,
    pub avg_tokens_per_session: i64,
    pub cache_hit_pct: Option<i64>,
    pub source_count: u32,
    pub project_count: u32,
    pub night_pct: i64,
}

/// Wrapped 基础消耗记录扩展区块。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportWrappedDto {
    pub top_projects: Vec<ReportProjectRank>,
    pub rhythm: Option<ReportRhythm>,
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

/// 报告上单独分区的 Cursor 账号用量。云端口径，不进七个槽位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportCursorAccount {
    pub total_tokens: i64,
    pub event_count: i64,
    pub cost: Option<f64>,
    /// 按 token 降序最多三条具名模型。
    pub models: Vec<String>,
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
