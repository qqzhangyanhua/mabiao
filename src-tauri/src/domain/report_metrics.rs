use serde::{Deserialize, Serialize};

use super::{BehaviorToolCategory, LatencyQuantiles, ReportRedactedText};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportUsageMetrics {
    pub cost_leaders: Vec<ReportCostLeader>,
    pub response_speed: Vec<ReportResponseSpeed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReportCostLeader {
    Model { name: ReportRedactedText, cost: f64 },
    Project { name: ReportRedactedText, cost: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportResponseSpeed {
    pub source: String,
    pub model: ReportRedactedText,
    pub ttft_ms: LatencyQuantiles,
    pub tokens_per_second: LatencyQuantiles,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportToolSkillUsage {
    pub split_date: String,
    pub sessions: [u32; 2],
    pub tools: Vec<ReportUsageChange<BehaviorToolCategory>>,
    pub skills: Vec<ReportUsageChange<ReportRedactedText>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportUsageChange<T> {
    pub item: T,
    pub calls: [u64; 2],
}
