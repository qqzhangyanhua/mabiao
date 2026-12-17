//! 菜单栏标题：今日花费，紧接着最紧的一条额度。纯余额不进这个标题。

use serde::{Deserialize, Serialize};

use crate::domain::OfficialQuotaDisplayMode;
use crate::official_quota;

/// 默认不在菜单栏写出文字，各平台均只显示图标；需要时可在设置页手动打开。
pub fn menu_bar_title_default(_os: &str) -> bool {
    false
}

pub fn menu_bar_text_enabled(pref: Option<bool>, os: &str) -> bool {
    pref.unwrap_or_else(|| menu_bar_title_default(os))
}

/// `None` 表示菜单栏不写字。打开时沿用今日花费和最紧额度那一行。
pub fn menu_bar_title_text(
    enabled: bool,
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
) -> Option<String> {
    menu_bar_title_text_in(
        enabled,
        cost,
        unpriced,
        quota,
        OfficialQuotaDisplayMode::Used,
    )
}

pub fn menu_bar_title_text_in(
    enabled: bool,
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
    mode: OfficialQuotaDisplayMode,
) -> Option<String> {
    if !enabled {
        return None;
    }
    Some(format_title_with_quota_in(cost, unpriced, quota, mode))
}

pub const LABEL_PREFS_NAME: &str = "tray_prefs.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayLabelPrefs {
    /// `None` 用默认行为（关闭，只显示图标）。`Some` 是用户在设置页拨过的开关。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_bar_text: Option<bool>,
}

pub fn label_prefs_path() -> std::path::PathBuf {
    crate::paths::app_data_dir().join(LABEL_PREFS_NAME)
}

pub fn load_label_prefs(path: &std::path::Path) -> TrayLabelPrefs {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayLabelPrefsView {
    pub menu_bar_text: Option<bool>,
    pub effective: bool,
}

pub fn label_prefs_view(path: &std::path::Path, os: &str) -> TrayLabelPrefsView {
    let prefs = load_label_prefs(path);
    TrayLabelPrefsView {
        menu_bar_text: prefs.menu_bar_text,
        effective: menu_bar_text_enabled(prefs.menu_bar_text, os),
    }
}

pub fn save_label_prefs(path: &std::path::Path, prefs: &TrayLabelPrefs) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(
        path,
        serde_json::to_string_pretty(prefs).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

pub fn format_title(cost: Option<f64>, unpriced: bool) -> String {
    format_title_with_quota(cost, unpriced, None)
}

pub fn format_title_with_quota(
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
) -> String {
    format_title_with_quota_in(cost, unpriced, quota, OfficialQuotaDisplayMode::Used)
}

pub fn format_title_with_quota_in(
    cost: Option<f64>,
    unpriced: bool,
    quota: Option<&official_quota::TightestQuota>,
    mode: OfficialQuotaDisplayMode,
) -> String {
    let cost = match (cost, unpriced) {
        (None, true) => "—".to_string(),
        (None, false) => "$0.00".to_string(),
        (Some(amount), true) => format!("${amount:.2}*"),
        (Some(amount), false) => format!("${amount:.2}"),
    };
    match quota {
        Some(item) => {
            let mark = if item.stale { "*" } else { "" };
            format!(
                "{cost} · {} {} {}{mark}",
                item.provider,
                item.label,
                quota_percent_text(item.used_percent, mode)
            )
        }
        None => cost,
    }
}

fn quota_percent_text(used_percent: f64, mode: OfficialQuotaDisplayMode) -> String {
    match mode {
        OfficialQuotaDisplayMode::Used => format!("{used_percent:.0}%"),
        OfficialQuotaDisplayMode::Remaining => {
            let left = (100.0 - used_percent).clamp(0.0, 100.0);
            format!("剩 {left:.0}%")
        }
    }
}
