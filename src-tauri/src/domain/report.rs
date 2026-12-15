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
