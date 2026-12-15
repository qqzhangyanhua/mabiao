use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::overview::Filter;
use super::speed_hist::{SpeedAbsentReason, SpeedGroup, SpeedHist};
use super::usage::{LatencyQuantiles, SessionLatencyMetrics};

/// 桌面「不含缓存」展示口径。
///
/// 只减缓存读和缓存写。推理已含在输出里的来源（如 Antigravity）不再另减，
/// 因此结果不会把推理算两次，也不会超过非负的总量。
pub fn non_cache_tokens(
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
) -> i64 {
    let total = total_tokens.max(0);
    let cache = cache_read_tokens
        .max(0)
        .saturating_add(cache_creation_tokens.max(0));
    if total > cache {
        total - cache
    } else {
        0
    }
}

pub fn token_share(part: i64, whole: i64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

/// 桌面 Token 展示口径。缺省是含缓存，和入账、计价、报告、推送一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenDisplayBasis {
    #[default]
    WithCache,
    WithoutCache,
}

impl TokenDisplayBasis {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("without_cache") => Self::WithoutCache,
            _ => Self::WithCache,
        }
    }

    pub fn rank(self, total_tokens: i64, non_cache_tokens: i64) -> i64 {
        match self {
            Self::WithCache => total_tokens,
            Self::WithoutCache => non_cache_tokens,
        }
    }
}

/// 按所选口径降序。平手时交给调用方的名称比较。
pub fn cmp_token_rank_desc(
    basis: TokenDisplayBasis,
    left_total: i64,
    left_non_cache: i64,
    right_total: i64,
    right_non_cache: i64,
) -> Ordering {
    basis
        .rank(right_total, right_non_cache)
        .cmp(&basis.rank(left_total, left_non_cache))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelLatencyBenchmark {
    pub model: String,
    pub ttft_ms: LatencyQuantiles,
    pub tokens_per_second: LatencyQuantiles,
    /// 可合并的出字速度直方图。中位数取它，均值和 P95 仍来自原始样本。
    #[serde(default, skip_serializing_if = "SpeedHist::is_empty")]
    pub speed_hist: SpeedHist,
    /// 没有任何有效出字速度时的主导原因。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelTrendPoint {
    pub bucket: String,
    pub model_count: u32,
    pub total_tokens: i64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesPoint {
    pub bucket: String,
    pub total_tokens: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    /// `max(0, total - cache_read - cache_creation)`。含缓存总量仍是 `total_tokens`。
    #[serde(default)]
    pub non_cache_tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedAmount {
    pub name: String,
    pub total_tokens: i64,
    pub share: f64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    pub unpriced: bool,
    /// 已定价记录的 Token。未定价行不计入，综合百万均价用它做分母。
    #[serde(default)]
    pub priced_tokens: i64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    /// 不含缓存 Token 占当前结果不含缓存合计的比例。含缓存占比仍是 `share`。
    #[serde(default)]
    pub non_cache_share: f64,
}

/// Provider / 模型等聚合页下的单条消耗记录（一次调用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageCallRow {
    pub occurred_at: String,
    pub source: String,
    pub model: String,
    pub provider: String,
    pub project: String,
    pub session_id: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    pub cost: Option<f64>,
    pub unpriced: bool,
    pub ttft_ms: Option<i64>,
    pub tokens_per_second: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageCallPage {
    pub rows: Vec<UsageCallRow>,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EfficiencyMetrics {
    pub total_tokens: i64,
    pub session_count: i64,
    pub cache_hit_rate: Option<f64>,
    pub average_session_tokens: Option<f64>,
    pub reasoning_share: Option<f64>,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    /// 已定价记录的 Token。来源页顶摘要只含本机消耗，不含 Cursor 账号用量。
    #[serde(default)]
    pub priced_tokens: i64,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub unpriced: bool,
    /// 该来源（或汇总）全部有效出字速度的对数直方图，供折叠桶再池化。
    #[serde(default, skip_serializing_if = "SpeedHist::is_empty")]
    pub speed_hist: SpeedHist,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_median: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

impl EfficiencyMetrics {
    pub(crate) fn apply_speed(&mut self, group: &SpeedGroup) {
        self.speed_hist = group.hist.clone();
        self.speed_median = group.median();
        self.speed_absent_reason = group.absent_reason();
    }
}

/// 缓存命中率：`cache_read / (input + cache_read)`。
///
/// 读、写都是 0 时视为没有缓存口径，返回 `None`（界面「无法计算」，不是 0%）。
/// 只在同一来源内比较；Grok / Codex 的 input 含不含 cache 不同，不能跨来源排名。
pub fn cache_hit_rate(cache_read: i64, cache_creation: i64, input: i64) -> Option<f64> {
    if cache_read <= 0 && cache_creation <= 0 {
        return None;
    }
    let denominator = input + cache_read;
    if denominator <= 0 {
        None
    } else {
        Some(cache_read as f64 / denominator as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplicationEfficiency {
    pub source: String,
    pub application: String,
    pub metrics: EfficiencyMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplicationTrendPoint {
    pub bucket: String,
    pub total_tokens: i64,
    pub values: std::collections::BTreeMap<String, i64>,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub non_cache_values: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectApplicationRow {
    pub project: String,
    pub total_tokens: i64,
    pub values: std::collections::BTreeMap<String, i64>,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub non_cache_values: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplicationAnalyticsDto {
    pub summary: EfficiencyMetrics,
    pub by_application: Vec<ApplicationEfficiency>,
    pub trend: Vec<ApplicationTrendPoint>,
    pub projects: Vec<ProjectApplicationRow>,
}

/// 某一来源命中率最低的会话，供来源页下钻进对话记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LowCacheHitSessionRow {
    pub session_id: String,
    pub source: String,
    pub project: String,
    pub model: String,
    pub input_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub total_tokens: i64,
    pub cache_hit_rate: Option<f64>,
    pub started_at: String,
    pub ended_at: String,
    #[serde(flatten)]
    pub timing: SessionLatencyMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LowCacheHitSessionsDto {
    pub source: String,
    /// 该来源在当前筛选下能否算出命中率。false 时界面显示「无法计算」，`rows` 为空。
    pub computable: bool,
    pub rows: Vec<LowCacheHitSessionRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRow {
    pub session_id: String,
    pub source: String,
    pub project: String,
    pub model: String,
    pub total_tokens: i64,
    pub started_at: String,
    pub ended_at: String,
    pub source_file: String,
    pub cost: Option<f64>,
    pub unpriced: bool,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(flatten)]
    pub timing: SessionLatencyMetrics,
}

/// 会话列表分页查询参数：搜索/排序/分页均下沉到 SQL 层执行。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionQuery {
    pub filter: Filter,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default)]
    pub sort_dir: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
    /// 列表与导出都可打开；打开后对聚合结果做价目 JOIN。
    #[serde(default)]
    pub include_cost: Option<bool>,
    /// `with_cache` | `without_cache`。缺省含缓存。只影响 Token 排序，不改费用。
    #[serde(default)]
    pub token_basis: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionPage {
    pub rows: Vec<SessionRow>,
    pub total: u32,
    pub total_tokens: i64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    pub last_ended: Option<String>,
}

/// 接口渠道归类：官方直连、第三方中转/聚合、未标注。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderChannel {
    Official,
    Relay,
    Unlabeled,
}

const OFFICIAL_PROVIDERS: &[&str] = &[
    "official",
    "anthropic",
    "openai",
    "google",
    "gemini",
    "xai",
    "grok",
    "codex_local_access",
    "deepseek",
    "deepseek-official",
    "moonshot",
    "kimi",
    "qwen",
    "meta",
    "mistral",
    "cognition",
    "warp",
    "copilot",
    "github-copilot",
];

/// 判断接口属于「官方 / 中转 / 未标注」，大小写不敏感，与前端 `providerChannel` 保持同口径。
pub fn classify_provider_channel(raw: &str) -> ProviderChannel {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "（未标注）" {
        return ProviderChannel::Unlabeled;
    }
    let lower = trimmed.to_ascii_lowercase();
    if OFFICIAL_PROVIDERS.contains(&lower.as_str()) {
        ProviderChannel::Official
    } else {
        ProviderChannel::Relay
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderChannelSummary {
    pub channel: ProviderChannel,
    pub provider_count: u32,
    pub call_count: i64,
    pub total_tokens: i64,
    pub share: f64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub non_cache_share: f64,
    pub cost: Option<f64>,
    pub unpriced: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderSummary {
    pub provider_count: u32,
    pub call_count: i64,
    pub session_count: i64,
    pub total_tokens: i64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    pub unpriced_count: u32,
    pub cache_hit_rate: Option<f64>,
    pub channels: Vec<ProviderChannelSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderRow {
    pub provider: String,
    pub display_name: String,
    pub channel: ProviderChannel,
    pub call_count: i64,
    pub session_count: i64,
    pub model_count: u32,
    pub source_count: u32,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub share: f64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub non_cache_share: f64,
    pub cost: Option<f64>,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    pub unpriced: bool,
    pub cache_hit_rate: Option<f64>,
    #[serde(flatten)]
    pub timing: SessionLatencyMetrics,
    /// 展示用出字速度是这份直方图的池化中位数，不是样本均值。
    #[serde(default, skip_serializing_if = "SpeedHist::is_empty")]
    pub speed_hist: SpeedHist,
    pub top_models: Vec<NamedAmount>,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderTrendPoint {
    pub bucket: String,
    pub total_tokens: i64,
    pub total_cost: Option<f64>,
    #[serde(default)]
    pub total_cache_savings_usd: Option<f64>,
    pub token_values: BTreeMap<String, i64>,
    pub cost_values: BTreeMap<String, f64>,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub non_cache_token_values: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderAnalyticsDto {
    pub summary: ProviderSummary,
    pub by_provider: Vec<ProviderRow>,
    pub trend: Vec<ProviderTrendPoint>,
}
