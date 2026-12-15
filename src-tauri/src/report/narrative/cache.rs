//! Stage 3 报告叙事增强派生缓存（SQLite `report_narrative_cache`）。
//!
//! 复合键：`(period_key, distilled_fingerprint, engine, model, language)`。
//! 纯派生表，已纳入 `backup.rs::strip_conversation_event_index` 清单（不进备份、不上传，ADR 0039）。

use chrono::{DateTime, Local, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::ReportNarrativeDto;

pub(crate) struct NarrativeCacheKey<'a> {
    pub(crate) period_key: &'a str,
    pub(crate) distilled_fingerprint: &'a str,
    pub(crate) engine: &'a str,
    pub(crate) model: &'a str,
    pub(crate) language: &'a str,
}

pub(crate) fn load_cached(
    conn: &Connection,
    key: &NarrativeCacheKey<'_>,
) -> Result<Option<ReportNarrativeDto>, String> {
    let json: Option<String> = conn
        .query_row(
            r#"
            SELECT payload_json
            FROM report_narrative_cache
            WHERE period_key = ?1
              AND distilled_fingerprint = ?2
              AND engine = ?3
              AND model = ?4
              AND language = ?5
            "#,
            params![
                key.period_key,
                key.distilled_fingerprint,
                key.engine,
                key.model,
                key.language,
            ],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(json) = json else {
        return Ok(None);
    };
    let Ok(mut dto) = serde_json::from_str::<ReportNarrativeDto>(&json) else {
        return Ok(None);
    };
    dto.from_cache = true;
    Ok(Some(dto))
}

pub(crate) fn save_cached(
    conn: &Connection,
    key: &NarrativeCacheKey<'_>,
    dto: &ReportNarrativeDto,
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
    // 同 (period_key, engine, model, language) 下覆盖旧指纹，保留不同语言/引擎的独立缓存行。
    tx.execute(
        r#"
        DELETE FROM report_narrative_cache
        WHERE period_key = ?1
          AND engine = ?2
          AND model = ?3
          AND language = ?4
          AND distilled_fingerprint != ?5
        "#,
        params![
            key.period_key,
            key.engine,
            key.model,
            key.language,
            key.distilled_fingerprint,
        ],
    )
    .map_err(|error| error.to_string())?;
    tx.execute(
        r#"
        INSERT OR REPLACE INTO report_narrative_cache(
            period_key, distilled_fingerprint, engine, model, language, payload_json, created_at
        )
        VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
        "#,
        params![
            key.period_key,
            key.distilled_fingerprint,
            key.engine,
            key.model,
            key.language,
            payload_json,
            created_at,
        ],
    )
    .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())
}
