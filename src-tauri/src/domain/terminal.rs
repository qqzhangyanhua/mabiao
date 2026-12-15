use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalPlatform {
    Macos,
    Windows,
    Linux,
}

impl TerminalPlatform {
    pub fn current() -> Self {
        Self::from_os(std::env::consts::OS)
    }

    pub fn from_os(os: &str) -> Self {
        match os {
            "macos" => Self::Macos,
            "windows" => Self::Windows,
            _ => Self::Linux,
        }
    }
}

/// 单个平台终端模拟器选项及本机可用性探测结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalOptionDto {
    pub id: String,
    pub label: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_path: Option<String>,
    /// 终端不支持通过 CLI 直接执行命令（如 macOS Warp），拉起目录后需由前端复制命令供粘贴。
    #[serde(default)]
    pub manual_paste_required: bool,
}

/// 落盘在应用数据目录的终端偏好。`None` 表示自动选择当前平台首个可用终端。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalPrefs {
    #[serde(default)]
    pub preferred_terminal: Option<String>,
}

/// 设置页「会话终端」面板视图 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalPrefsView {
    pub platform: TerminalPlatform,
    pub preferred_terminal: Option<String>,
    pub effective_terminal: Option<String>,
    pub terminals: Vec<TerminalOptionDto>,
}

/// Codex rollout `model_provider` 与当前 `config.toml` 默认供应商的只读比对结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexProviderResolutionStatus {
    Matched,
    Overridden,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodexProviderResolutionDto {
    pub status: CodexProviderResolutionStatus,
    pub rollout_provider: String,
    pub current_provider: String,
}

/// 会话恢复命令的统一解析结果，供对话详情展示/复制与一键终端拉起共用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResumeDto {
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_provider: Option<CodexProviderResolutionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_distro: Option<String>,
}

/// 点击「在终端中打开」的返回结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenTerminalResultDto {
    pub terminal_id: String,
    pub terminal_name: String,
    pub command: String,
    #[serde(default)]
    pub manual_paste_required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_provider: Option<CodexProviderResolutionDto>,
}
