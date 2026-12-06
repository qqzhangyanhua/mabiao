use serde::{Deserialize, Serialize};

use super::{
    BillingWindowsDto, BudgetStatusDto, CursorAccountUsageDto, FilterOptions, NamedAmount,
    SeriesPoint, SessionRow,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub sources: Vec<String>,
    pub models: Vec<String>,
    pub projects: Vec<String>,
    #[serde(default)]
    pub providers: Vec<String>,
}

/// 用户单价 / LiteLLM 快照按 token 口径拆出的费用。来源自带整笔不进这四档。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverviewCostBreakdown {
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub cache_read: Option<f64>,
    pub cache_creation: Option<f64>,
}

/// 概览费用按来源分层：金额给已计价三档，未配置只计记录条数。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverviewCostSources {
    pub native: Option<f64>,
    pub user: Option<f64>,
    pub snapshot: Option<f64>,
    pub unpriced_records: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverviewDto {
    pub total_tokens: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub session_count: i64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    pub unpriced: bool,
    pub cost_breakdown: OverviewCostBreakdown,
    pub cost_sources: OverviewCostSources,
    /// 非自带费用里，命中档位单价且高于标准价的差额。没有溢价时为 0。
    #[serde(default)]
    pub speed_premium_usd: f64,
    /// 有记录带规范档位，但价目没有该档单价。
    #[serde(default)]
    pub speed_tier_unmet: bool,
    /// 桌面不含缓存展示。费用、缓存省钱和报告仍用含缓存总量。
    #[serde(default)]
    pub non_cache_tokens: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OverviewBundleRequest {
    pub filter: Filter,
    pub previous_filter: Option<Filter>,
    pub heatmap_filter: Filter,
    pub grain: String,
    #[serde(default)]
    pub top_sessions_limit: Option<usize>,
    #[serde(default)]
    pub include_options: bool,
    /// `with_cache` | `without_cache`。缺省含缓存。只改排行与 Top 会话顺序。
    #[serde(default)]
    pub token_basis: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverviewBundleDto {
    pub options: Option<FilterOptions>,
    pub overview: OverviewDto,
    pub previous: Option<OverviewDto>,
    pub trend: Vec<SeriesPoint>,
    pub heatmap: Vec<SeriesPoint>,
    pub models: Vec<NamedAmount>,
    pub projects: Vec<NamedAmount>,
    pub sessions: Vec<SessionRow>,
    pub billing_windows: BillingWindowsDto,
    pub cursor_account_usage: CursorAccountUsageDto,
    pub budget_status: BudgetStatusDto,
}
