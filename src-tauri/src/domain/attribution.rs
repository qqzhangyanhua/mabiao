use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AttributedCommit {
    pub hash: String,
    pub authored_at: String,
    pub additions: u64,
    pub deletions: u64,
    pub path_overlap: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct AttributionTotals {
    pub commits: usize,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Serialize)]
pub struct AttributionGroup {
    pub name: String,
    pub totals: AttributionTotals,
}

#[derive(Debug, Serialize)]
pub struct AttributionSummary {
    pub total: AttributionTotals,
    pub by_project: Vec<AttributionGroup>,
    pub by_source: Vec<AttributionGroup>,
}
