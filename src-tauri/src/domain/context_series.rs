use serde::{Deserialize, Serialize};

/// 一场会话的上下文水位：每一轮用量，外加按时间对齐的压缩边界。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationContextSeries {
    pub turns: Vec<ConversationContextTurn>,
    pub compactions: Vec<ConversationCompactionMark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationContextTurn {
    pub occurred_at: String,
    pub model: String,
    /// 输入 + 缓存读 + 缓存写。1h 缓存写已含在缓存写里，不再加一次。
    pub active_tokens: i64,
    pub max_input_tokens: Option<i64>,
    pub percent: Option<f64>,
    pub service_tier: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationCompactionMark {
    pub occurred_at: String,
    pub name: String,
}
