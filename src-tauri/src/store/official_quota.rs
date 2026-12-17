use std::collections::BTreeMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::domain::{finalize_windows, OfficialQuotaWindow};

pub fn upsert_official_quota(
    conn: &Connection,
    provider: &str,
    windows: &[OfficialQuotaWindow],
    captured_at: &str,
    error: Option<&str>,
    plan: Option<&str>,
) -> Result<(), String> {
    upsert_official_quota_with_credits(conn, provider, windows, captured_at, error, plan, None)
}

pub fn upsert_official_quota_with_credits(
    conn: &Connection,
    provider: &str,
    windows: &[OfficialQuotaWindow],
    captured_at: &str,
    error: Option<&str>,
    plan: Option<&str>,
    available_credits: Option<f64>,
) -> Result<(), String> {
    let existing = load_official_quota_row(conn, provider)?;
    let (prev_windows_json, prev_captured_at) = next_prev_snapshot(existing.as_ref(), captured_at)?;
    let mut stamped = windows.to_vec();
    finalize_windows(provider, &mut stamped);
    let windows_json =
        serde_json::to_string(&snapshot_windows(&stamped)).map_err(|e| e.to_string())?;
    let sanitized_credits = available_credits.filter(|value| value.is_finite() && *value >= 0.0);
    conn.execute(
        "INSERT INTO official_quota(
            provider, windows_json, captured_at, error, plan, prev_windows_json, prev_captured_at, available_credits
         )
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(provider) DO UPDATE SET
            windows_json = excluded.windows_json,
            captured_at = excluded.captured_at,
            error = excluded.error,
            plan = COALESCE(excluded.plan, official_quota.plan),
            prev_windows_json = excluded.prev_windows_json,
            prev_captured_at = excluded.prev_captured_at,
            available_credits = COALESCE(excluded.available_credits, official_quota.available_credits)",
        params![
            provider,
            windows_json,
            captured_at,
            error,
            plan,
            prev_windows_json,
            prev_captured_at,
            sanitized_credits
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 捕获时刻变了就把当前快照挪成上一拍；同一拍再写一次则原样留着上一拍。
fn next_prev_snapshot(
    existing: Option<&StoredOfficialQuota>,
    captured_at: &str,
) -> Result<(String, Option<String>), String> {
    let Some(row) = existing else {
        return Ok(("[]".into(), None));
    };
    if !row.captured_at.is_empty() && row.captured_at != captured_at && !row.windows.is_empty() {
        let json =
            serde_json::to_string(&snapshot_windows(&row.windows)).map_err(|e| e.to_string())?;
        return Ok((json, Some(row.captured_at.clone())));
    }
    let json =
        serde_json::to_string(&snapshot_windows(&row.prev_windows)).map_err(|e| e.to_string())?;
    Ok((json, row.prev_captured_at.clone()))
}

fn snapshot_windows(windows: &[OfficialQuotaWindow]) -> Vec<OfficialQuotaWindow> {
    windows
        .iter()
        .cloned()
        .map(|mut window| {
            window.exhaust = None;
            window.local_estimate = None;
            window
        })
        .collect()
}

/// 联网刷新写库路径持久化留存的单窗口有效整窗估值（按 `window.kind` 索引），
/// 供刚重置但新周期尚不满足门槛时只读对照展示；不建历史表（ADR 0008）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredQuotaLocalEstimate {
    pub estimated_window_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_api_usd: Option<f64>,
    #[serde(default)]
    pub partial_pricing: bool,
    pub window_start: String,
    pub window_end: String,
    pub local_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_api_usd: Option<f64>,
    pub used_percent: f64,
}

/// 仅在联网刷新写库路径中持久化某个提供方/账号行各固定窗口的最新有效估值。
pub fn save_official_quota_local_estimates(
    conn: &Connection,
    provider: &str,
    estimates: &BTreeMap<String, StoredQuotaLocalEstimate>,
) -> Result<(), String> {
    let json = serde_json::to_string(estimates).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE official_quota SET local_estimates_json = ?2 WHERE provider = ?1",
        params![provider, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_official_quota_error(
    conn: &Connection,
    provider: &str,
    error: &str,
) -> Result<(), String> {
    let updated = conn
        .execute(
            "UPDATE official_quota SET error = ?2 WHERE provider = ?1",
            params![provider, error],
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        conn.execute(
            "INSERT INTO official_quota(provider, windows_json, captured_at, error)
             VALUES(?1, '[]', '', ?2)",
            params![provider, error],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub struct StoredOfficialQuota {
    pub windows: Vec<OfficialQuotaWindow>,
    pub captured_at: String,
    pub error: Option<String>,
    pub plan: Option<String>,
    pub prev_windows: Vec<OfficialQuotaWindow>,
    pub prev_captured_at: Option<String>,
    pub local_estimates: BTreeMap<String, StoredQuotaLocalEstimate>,
    pub available_credits: Option<f64>,
}

#[derive(Clone, Copy)]
enum QuotaRowCols {
    FullWithCredits,
    FullWithEstimates,
    WithPrev,
    WithPlan,
    Minimal,
}

pub fn load_official_quota_row(
    conn: &Connection,
    provider: &str,
) -> Result<Option<StoredOfficialQuota>, String> {
    for cols in [
        QuotaRowCols::FullWithCredits,
        QuotaRowCols::FullWithEstimates,
        QuotaRowCols::WithPrev,
        QuotaRowCols::WithPlan,
        QuotaRowCols::Minimal,
    ] {
        match query_official_quota_row(conn, provider, cols) {
            Ok(row) => return Ok(row),
            Err(error) if error.contains("no such column") => continue,
            Err(error) => return Err(error),
        }
    }
    query_official_quota_row(conn, provider, QuotaRowCols::Minimal)
}

fn query_official_quota_row(
    conn: &Connection,
    provider: &str,
    cols: QuotaRowCols,
) -> Result<Option<StoredOfficialQuota>, String> {
    let sql = match cols {
        QuotaRowCols::FullWithCredits => {
            "SELECT windows_json, captured_at, error, plan, prev_windows_json, prev_captured_at, local_estimates_json, available_credits
             FROM official_quota WHERE provider = ?1"
        }
        QuotaRowCols::FullWithEstimates => {
            "SELECT windows_json, captured_at, error, plan, prev_windows_json, prev_captured_at, local_estimates_json
             FROM official_quota WHERE provider = ?1"
        }
        QuotaRowCols::WithPrev => {
            "SELECT windows_json, captured_at, error, plan, prev_windows_json, prev_captured_at
             FROM official_quota WHERE provider = ?1"
        }
        QuotaRowCols::WithPlan => {
            "SELECT windows_json, captured_at, error, plan FROM official_quota WHERE provider = ?1"
        }
        QuotaRowCols::Minimal => {
            "SELECT windows_json, captured_at, error FROM official_quota WHERE provider = ?1"
        }
    };
    let row = conn
        .query_row(sql, params![provider], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                match cols {
                    QuotaRowCols::Minimal => None,
                    _ => row.get::<_, Option<String>>(3)?,
                },
                match cols {
                    QuotaRowCols::FullWithCredits
                    | QuotaRowCols::FullWithEstimates
                    | QuotaRowCols::WithPrev => row.get::<_, Option<String>>(4)?,
                    _ => None,
                },
                match cols {
                    QuotaRowCols::FullWithCredits
                    | QuotaRowCols::FullWithEstimates
                    | QuotaRowCols::WithPrev => row.get::<_, Option<String>>(5)?,
                    _ => None,
                },
                match cols {
                    QuotaRowCols::FullWithCredits | QuotaRowCols::FullWithEstimates => {
                        row.get::<_, Option<String>>(6)?
                    }
                    _ => None,
                },
                match cols {
                    QuotaRowCols::FullWithCredits => row.get::<_, Option<f64>>(7)?,
                    _ => None,
                },
            ))
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((
        windows_json,
        captured_at,
        error,
        plan,
        prev_windows_json,
        prev_captured_at,
        local_estimates_json,
        available_credits,
    )) = row
    else {
        return Ok(None);
    };
    let mut windows = parse_windows_json(&windows_json)?;
    finalize_windows(provider, &mut windows);
    let mut prev_windows = parse_optional_windows_json(prev_windows_json.as_deref())?;
    finalize_windows(provider, &mut prev_windows);
    let local_estimates = parse_local_estimates_json(local_estimates_json.as_deref());
    Ok(Some(StoredOfficialQuota {
        windows,
        captured_at,
        error,
        plan,
        prev_windows,
        prev_captured_at: prev_captured_at.filter(|value| !value.is_empty()),
        local_estimates,
        available_credits: available_credits.filter(|value| value.is_finite() && *value >= 0.0),
    }))
}

fn parse_local_estimates_json(json: Option<&str>) -> BTreeMap<String, StoredQuotaLocalEstimate> {
    let Some(text) = json.map(str::trim).filter(|value| !value.is_empty()) else {
        return BTreeMap::new();
    };
    serde_json::from_str(text).unwrap_or_default()
}

fn parse_windows_json(json: &str) -> Result<Vec<OfficialQuotaWindow>, String> {
    if json.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(json).map_err(|e| format!("官方额度缓存损坏：{e}"))
}

fn parse_optional_windows_json(json: Option<&str>) -> Result<Vec<OfficialQuotaWindow>, String> {
    match json {
        None | Some("") => Ok(Vec::new()),
        Some(text) => parse_windows_json(text),
    }
}
