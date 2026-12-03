use serde::{Deserialize, Serialize};

/// 对话记录页里的会话体检。确定性规则，不调用模型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionCheckupReport {
    pub findings: Vec<SessionCheckupFinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionCheckupKind {
    ToolLoop,
    CacheDrop,
    HighReasoningZeroEdit,
    ContextNoise,
    UnusedInstall,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionCheckupFinding {
    pub kind: SessionCheckupKind,
    pub source: String,
    pub session_id: String,
    pub session_title: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_sequence: Option<u32>,
    /// `layer:kind:id`，与上下文清单行的定位键一致。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_item_key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clues: Vec<String>,
}
