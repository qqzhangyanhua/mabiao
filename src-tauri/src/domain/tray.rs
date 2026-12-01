use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayQuickAction {
    ShowMain,
    TodayWorkTimeline,
    RecentConversation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrayNavigationTarget {
    WorkTimeline { day: String },
    ConversationDetail { source: String, session_id: String },
    ConversationCatalog,
}
