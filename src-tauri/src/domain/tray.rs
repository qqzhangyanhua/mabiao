use serde::{Deserialize, Serialize};

use super::billing::BudgetStatusDto;

pub fn default_show_tray_title() -> bool {
    cfg!(target_os = "macos")
}

/// 托盘显示偏好：默认在 macOS 菜单栏图标旁展示今日花费与最紧额度文字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayConfig {
    #[serde(default = "default_show_tray_title")]
    pub show_tray_title: bool,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            show_tray_title: default_show_tray_title(),
        }
    }
}

/// 托盘悬浮窗顶部摘要：今日花费与当前周期预算进度。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraySummaryDto {
    pub today_cost: Option<f64>,
    pub today_unpriced: bool,
    pub budget_status: BudgetStatusDto,
}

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
