//! Stage 2 报告对话语义派生缓存（SQLite `report_semantic_cache`）。
//!
//! 按 `(period_key, session_set_fingerprint, analyzer_version)` 缓存确定性蒸馏结果。
//! 表内容为纯派生数据，已纳入 `backup.rs::strip_conversation_event_index` 清单（ADR 0039）。

use std::collections::BTreeMap;

use chrono::{DateTime, Local, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::conversation::SemanticSessionMeta;
use crate::domain::ReportSemanticDto;

pub const ANALYZER_VERSION: u32 = 2;

/// 根据周期键、参与会话集合元信息、排除自生会话数、无正文来源和项目别名映射计算确定性指纹。
pub(crate) fn compute_fingerprint(
    period_key: &str,
    sessions: &[SemanticSessionMeta],
    excluded_generated: u32,
    bodyless_sources: &[String],
    project_aliases: &BTreeMap<String, String>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("v{ANALYZER_VERSION}|{period_key}|gen={excluded_generated}|").as_bytes());
    for source in bodyless_sources {
        hasher.update(source.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"|aliases=");
    for (project, alias) in project_aliases {
        hasher.update(project.as_bytes());
        hasher.update(b"=");
        hasher.update(alias.as_bytes());
        hasher.update(b";");
    }
    hasher.update(b"|sessions=");

    let mut ordered: Vec<&SemanticSessionMeta> = sessions.iter().collect();
    ordered.sort_by(|a, b| {
        a.source
            .cmp(&b.source)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    for session in ordered {
        hasher.update(session.source.as_bytes());
        hasher.update(b":");
        hasher.update(session.session_id.as_bytes());
        hasher.update(b":");
        if let Some(generation) = session.event_index_generation {
            hasher.update(generation.to_string().as_bytes());
        } else {
            hasher.update(b"none");
        }
        hasher.update(b":");
        hasher.update(if session.event_index_ready {
            b"1"
        } else {
            b"0"
        });
        hasher.update(b":");
        hasher.update(session.event_count.to_string().as_bytes());
        hasher.update(b":");
        hasher.update(session.source_revision.as_bytes());
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn load_cached(
    conn: &Connection,
    period_key: &str,
    fingerprint: &str,
) -> Result<Option<ReportSemanticDto>, String> {
    let json: Option<String> = conn
        .query_row(
            r#"
            SELECT payload_json
            FROM report_semantic_cache
            WHERE period_key = ?1
              AND session_set_fingerprint = ?2
              AND analyzer_version = ?3
            "#,
            params![period_key, fingerprint, i64::from(ANALYZER_VERSION)],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(json) = json else {
        return Ok(None);
    };
    let Ok(mut dto) = serde_json::from_str::<ReportSemanticDto>(&json) else {
        return Ok(None);
    };
    dto.from_cache = true;
    Ok(Some(dto))
}

/// 读取当前周期最新一份已缓存的 Stage 2 对话语义结果，供 Stage 3 复用脱敏蒸馏包与指纹。
pub(crate) fn load_latest_for_period(
    conn: &Connection,
    period_key: &str,
) -> Result<Option<ReportSemanticDto>, String> {
    let json: Option<String> = conn
        .query_row(
            r#"
            SELECT payload_json
            FROM report_semantic_cache
            WHERE period_key = ?1
              AND analyzer_version = ?2
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            params![period_key, i64::from(ANALYZER_VERSION)],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(json) = json else {
        return Ok(None);
    };
    let Ok(mut dto) = serde_json::from_str::<ReportSemanticDto>(&json) else {
        return Ok(None);
    };
    dto.from_cache = true;
    Ok(Some(dto))
}

pub(crate) fn save_cached(
    conn: &Connection,
    period_key: &str,
    fingerprint: &str,
    dto: &ReportSemanticDto,
    now: DateTime<Local>,
) -> Result<(), String> {
    let mut stored = dto.clone();
    stored.from_cache = false;
    let payload_json = serde_json::to_string(&stored).map_err(|error| error.to_string())?;
    let created_at = now
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Secs, true);
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    // 同周期旧指纹行立即覆盖清理，避免派生缓存无限增长。
    tx.execute(
        "DELETE FROM report_semantic_cache WHERE period_key = ?1",
        params![period_key],
    )
    .map_err(|error| error.to_string())?;
    tx.execute(
        r#"
        INSERT OR REPLACE INTO report_semantic_cache(
            period_key, session_set_fingerprint, analyzer_version, payload_json, created_at
        )
        VALUES(?1, ?2, ?3, ?4, ?5)
        "#,
        params![
            period_key,
            fingerprint,
            i64::from(ANALYZER_VERSION),
            payload_json,
            created_at
        ],
    )
    .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())
}
