use serde::{Deserialize, Serialize};

use super::terminal::SessionResumeDto;
use super::usage::Source;

/// 会话流转目标的写入方式：纯文件原子新建，或 OpenCode 官方 CLI 委托导入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionCarryMode {
    PureFile,
    OpencodeCli,
}

/// 单个可流转目标工具及其本机可用状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarryTargetOptionDto {
    pub target: Source,
    pub available: bool,
    pub mode: SessionCarryMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
}

/// 统一中间表示提取后的内容统计，用于预览确认与结果摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarryStatsDto {
    pub message_count: u32,
    pub user_message_count: u32,
    pub assistant_message_count: u32,
    pub shell_call_count: u32,
    pub tool_note_count: u32,
    pub image_count: u32,
    pub truncated_tool_results: u32,
    pub dropped_thinking_count: u32,
}

/// 跨工具会话流转的预览结果（只读，不落盘、不调用外部 CLI）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarryPreviewDto {
    pub source: Source,
    pub source_session_id: String,
    pub target: Source,
    pub target_mode: SessionCarryMode,
    pub title: String,
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_root: Option<String>,
    pub stats: SessionCarryStatsDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub already_carried_session_id: Option<String>,
    pub source_fingerprint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// 跨工具会话流转执行完成后的返回结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarryResultDto {
    pub source: Source,
    pub source_session_id: String,
    pub target: Source,
    pub target_mode: SessionCarryMode,
    pub target_session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    pub cwd: String,
    #[serde(default)]
    pub cached: bool,
    pub resume: SessionResumeDto,
    pub stats: SessionCarryStatsDto,
}
