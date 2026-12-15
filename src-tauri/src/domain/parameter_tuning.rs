use serde::{Deserialize, Serialize};

/// 会话体检里按需计算的参数调优回放。不调用模型，不改配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterTuningReport {
    pub cache_ttl: CacheTtlReplay,
    pub auto_compact: Vec<AutoCompactGroup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheTtlReplay {
    pub lanes: Vec<CacheTtlLane>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheTtlRole {
    Main,
    Subagent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheTtlRecommendation {
    Insufficient,
    Keep,
    #[serde(rename = "use_5m")]
    Use5m,
    #[serde(rename = "use_1h")]
    Use1h,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheTtlLane {
    pub role: CacheTtlRole,
    pub call_count: u64,
    pub pauses_within_5m: u64,
    pub pauses_5m_to_1h: u64,
    pub pauses_over_1h: u64,
    pub fallback_5m: bool,
    pub fallback_1h: bool,
    pub weighted_5m: f64,
    pub weighted_1h: f64,
    pub savings_ratio: f64,
    pub recommendation: CacheTtlRecommendation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoCompactRecommendation {
    Insufficient,
    WindowUnknown,
    Keep,
    Threshold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoCompactPoint {
    pub threshold_tokens: u64,
    pub weighted_cost: f64,
    pub compaction_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoCompactGroup {
    pub source: String,
    pub model: String,
    pub call_count: u64,
    pub base_context_tokens: u64,
    pub median_growth_tokens: u64,
    pub compaction_peak_tokens: Option<u64>,
    pub post_baseline_tokens: Option<u64>,
    pub rework_tokens: f64,
    pub observed_compactions: u64,
    pub priced: bool,
    pub window_tokens: Option<u64>,
    pub points: Vec<AutoCompactPoint>,
    pub savings_ratio: f64,
    pub recommended_threshold: Option<u64>,
    pub recommendation: AutoCompactRecommendation,
}
