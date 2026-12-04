use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{json, Value};

use crate::adapters::{
    finish, has_billable_tokens, i64_field, strict_three_anchor_timing, text_field,
};
use crate::domain::{Source, UsageRecord};
use crate::session_files;
use crate::source_sqlite::{self, column_exists, open_plain_readonly, table_exists};

/// 有 `opencode.db` / `opencode-*.db`（或 `OPENCODE_DB`）就只读库。库不在时才读
/// 1.2 以前留在 `storage/session/<项目>/<id>.json` 的会话；库是从这些文件迁出来的，两边都在时只读库。
pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        if root.is_file() {
            paths.push(root.clone());
            continue;
        }
        let Some(data_dir) = root.parent() else {
            continue;
        };
        paths.extend(legacy_sessions(&data_dir.join("storage"))?);
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    if is_legacy_session(path) {
        return legacy_sidecar(path);
    }
    source_sqlite::wal_fingerprint(path)
}

pub(crate) fn is_legacy_session(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()) == Some("json")
        && ancestor_name(path, 2) == Some("session")
        && ancestor_name(path, 3) == Some("storage")
}

pub(crate) fn legacy_sidecar(path: &Path) -> String {
    let mut prints = Vec::new();
    let Some(storage) = legacy_storage(path) else {
        return String::new();
    };
    let session_id = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    collect_json_fingerprints(&storage.join("message").join(session_id), &mut prints);
    if let Ok(entries) = fs::read_dir(storage.join("message").join(session_id)) {
        let mut messages: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        messages.sort();
        for message in messages {
            if let Some(id) = message.file_stem().and_then(|name| name.to_str()) {
                collect_json_fingerprints(&storage.join("part").join(id), &mut prints);
            }
        }
    }
    prints.join("|")
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    if is_legacy_session(path) {
        return parse_legacy_session(path);
    }
    let source_db = open_plain_readonly(path)?;
    let loc = path.to_string_lossy().into_owned();
    let mut messages = Vec::new();
    if table_exists(&source_db, "session_message") {
        messages.extend(read_v2_messages(&source_db, &loc)?);
    }
    if table_exists(&source_db, "message") {
        let skip = v1_session_ids_to_skip(&source_db)?;
        messages.extend(read_v1_messages(&source_db, &loc, &skip)?);
    }
    Ok(parse_opencode_entries(&messages))
}

pub fn parse_opencode_messages(rows: &[OpencodeMessage]) -> Vec<UsageRecord> {
    rows.iter()
        .filter_map(|row| parse_one_with_timing(row, None, None))
        .collect()
}

fn parse_opencode_entries(rows: &[OpencodeMessageEntry]) -> Vec<UsageRecord> {
    rows.iter()
        .filter_map(|entry| {
            parse_one_with_timing(&entry.message, entry.time_created, entry.first_part_ms)
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct OpencodeMessage {
    pub session_id: String,
    pub source_file: String,
    pub data: Value,
}

#[derive(Debug, Clone)]
struct OpencodeMessageEntry {
    message: OpencodeMessage,
    time_created: Option<i64>,
    first_part_ms: Option<i64>,
}

fn parse_one_with_timing(
    row: &OpencodeMessage,
    message_time_created: Option<i64>,
    first_part_ms: Option<i64>,
) -> Option<UsageRecord> {
    let role = row.data.get("role").and_then(|v| v.as_str());
    let compaction = row.data.get("type").and_then(|v| v.as_str()) == Some("compaction");
    if role != Some("assistant") && !compaction {
        return None;
    }
    let tokens = row.data.get("tokens").cloned().unwrap_or_default();
    if !tokens.is_object() {
        return None;
    }
    let time = row.data.get("time").cloned().unwrap_or(Value::Null);
    // 进行中的助手消息只有半截 token；compaction 往往只有 created。
    if time.get("completed").is_none() && !compaction {
        return None;
    }
    let cache = tokens.get("cache").cloned().unwrap_or_default();
    let path = row.data.get("path").cloned().unwrap_or_default();
    let project = text_field(&path, &["root", "cwd"]);
    let model = {
        let nested = row.data.get("model").cloned().unwrap_or(Value::Null);
        let id = text_field(&row.data, &["modelID", "modelId"]);
        if id.is_empty() {
            text_field(&nested, &["id"])
        } else {
            id
        }
    };
    let provider = {
        let nested = row.data.get("model").cloned().unwrap_or(Value::Null);
        let id = text_field(&row.data, &["providerID", "providerId"]);
        if id.is_empty() {
            text_field(&nested, &["providerID", "providerId"])
        } else {
            id
        }
    };
    let created_ms = time.get("created").and_then(|v| v.as_i64());
    let completed_ms = time.get("completed").and_then(|v| v.as_i64());
    let occurred = created_ms.map(millis_to_rfc3339).unwrap_or_default();
    let (ttft_ms, decode_ms) = if role == Some("assistant") && !compaction {
        strict_three_anchor_timing(
            created_ms.or(message_time_created),
            first_part_ms,
            completed_ms,
        )
    } else {
        (None, None)
    };
    let native_cost = row
        .data
        .get("cost")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_i64().map(|n| n as f64))
                .or_else(|| v.get("total").and_then(|n| n.as_f64()))
        })
        .filter(|amount| *amount > 0.0);
    let record = finish(UsageRecord {
        occurred_at: occurred,
        source: Source::Opencode,
        model,
        provider,
        project,
        session_id: row.session_id.clone(),
        source_file: row.source_file.clone(),
        input_tokens: i64_field(&tokens, &["input"]),
        output_tokens: i64_field(&tokens, &["output"]),
        cache_read_tokens: i64_field(&cache, &["read"]),
        cache_creation_tokens: i64_field(&cache, &["write"]),
        cache_creation_1h_tokens: 0,
        reasoning_tokens: i64_field(&tokens, &["reasoning"]),
        total_tokens: 0,
        native_cost,
        ttft_ms,
        decode_ms,
        service_tier: String::new(),
    });
    has_billable_tokens(&record).then_some(record)
}

fn substantive_part_timestamp_ms(data: &Value, sql_time_created: Option<i64>) -> Option<i64> {
    if data.get("synthetic").and_then(Value::as_bool) == Some(true)
        || data.get("ignored").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let kind = data.get("type").and_then(Value::as_str)?;
    if !matches!(kind, "text" | "reasoning" | "tool" | "tool-invocation") {
        return None;
    }
    let time = data.get("time");
    let state_time = data.get("state").and_then(|s| s.get("time"));
    [
        time.and_then(|t| t.get("start")).and_then(Value::as_i64),
        time.and_then(|t| t.get("created")).and_then(Value::as_i64),
        state_time
            .and_then(|t| t.get("start"))
            .and_then(Value::as_i64),
        state_time
            .and_then(|t| t.get("created"))
            .and_then(Value::as_i64),
        sql_time_created,
    ]
    .into_iter()
    .flatten()
    .filter(|&ts| ts > 0)
    .min()
}

fn record_earliest_timestamp(slot: &mut Option<i64>, candidate: i64) {
    *slot = Some(slot.map_or(candidate, |existing| existing.min(candidate)));
}

struct V1PartIndex {
    earliest: HashMap<String, HashMap<String, i64>>,
}

impl V1PartIndex {
    fn empty() -> Self {
        Self {
            earliest: HashMap::new(),
        }
    }

    fn first_part_ms(&self, session_id: &str, message_id: &str) -> Option<i64> {
        self.earliest.get(session_id)?.get(message_id).copied()
    }
}

fn read_v1_first_part_times(
    db: &Connection,
    skip: &HashSet<String>,
) -> Result<V1PartIndex, String> {
    if !table_exists(db, "part")
        || !column_exists(db, "part", "message_id")
        || !column_exists(db, "part", "data")
        || !column_exists(db, "message", "session_id")
        || !column_exists(db, "message", "data")
    {
        return Ok(V1PartIndex::empty());
    }
    let has_session_id = column_exists(db, "part", "session_id");
    let has_time_created = column_exists(db, "part", "time_created");
    let time_created_expr = if has_time_created {
        "CASE WHEN typeof(p.time_created) = 'integer' THEN p.time_created END"
    } else {
        "NULL"
    };
    let session_filter = if has_session_id {
        "AND (p.session_id IS NULL OR p.session_id = m.session_id)"
    } else {
        ""
    };
    let sql = format!(
        "SELECT
            m.session_id,
            p.message_id,
            {time_created_expr},
            CASE WHEN typeof(json_extract(p.data, '$.time.start')) = 'integer'
                 THEN json_extract(p.data, '$.time.start') END,
            CASE WHEN typeof(json_extract(p.data, '$.time.created')) = 'integer'
                 THEN json_extract(p.data, '$.time.created') END,
            CASE WHEN typeof(json_extract(p.data, '$.state.time.start')) = 'integer'
                 THEN json_extract(p.data, '$.state.time.start') END,
            CASE WHEN typeof(json_extract(p.data, '$.state.time.created')) = 'integer'
                 THEN json_extract(p.data, '$.state.time.created') END
         FROM part AS p
         JOIN message AS m ON m.id = p.message_id
         WHERE m.session_id IS NOT NULL
           AND p.message_id IS NOT NULL
           AND p.message_id != ''
           AND (CASE WHEN json_valid(m.data) = 1 THEN
                    json_extract(m.data, '$.role') = 'assistant'
                    AND json_extract(m.data, '$.time.completed') IS NOT NULL
                ELSE 0 END) = 1
           AND (CASE WHEN json_valid(p.data) = 1 THEN
                    json_extract(p.data, '$.type') IN ('text', 'reasoning', 'tool', 'tool-invocation')
                    AND COALESCE(json_extract(p.data, '$.synthetic'), 0) != 1
                    AND COALESCE(json_extract(p.data, '$.ignored'), 0) != 1
                ELSE 0 END) = 1
           {session_filter}",
    );
    let mut stmt = db.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<i64>>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut earliest = HashMap::<String, HashMap<String, i64>>::new();
    for row in rows {
        let (
            session_id,
            message_id,
            sql_time_created,
            time_start,
            time_created_json,
            state_start,
            state_created,
        ) = row.map_err(|e| e.to_string())?;
        if skip.contains(&session_id) {
            continue;
        }
        let Some(ts) = [
            time_start,
            time_created_json,
            state_start,
            state_created,
            sql_time_created,
        ]
        .into_iter()
        .flatten()
        .filter(|&ts| ts > 0)
        .min() else {
            continue;
        };
        earliest
            .entry(session_id)
            .or_default()
            .entry(message_id)
            .and_modify(|existing| *existing = (*existing).min(ts))
            .or_insert(ts);
    }
    Ok(V1PartIndex { earliest })
}

fn read_v1_messages(
    db: &Connection,
    loc: &str,
    skip: &HashSet<String>,
) -> Result<Vec<OpencodeMessageEntry>, String> {
    let has_id = column_exists(db, "message", "id");
    let has_time_created = column_exists(db, "message", "time_created");
    let part_index = if has_id {
        read_v1_first_part_times(db, skip)?
    } else {
        V1PartIndex::empty()
    };
    let sql = format!(
        "SELECT {}, session_id, {}, data FROM message",
        if has_id { "id" } else { "NULL" },
        if has_time_created {
            "time_created"
        } else {
            "NULL"
        },
    );
    let mut stmt = db.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut messages = Vec::new();
    for row in rows {
        let (msg_id, session_id, time_created, data) = row.map_err(|e| e.to_string())?;
        if skip.contains(&session_id) {
            continue;
        }
        let data = serde_json::from_str(&data)
            .map_err(|error| format!("OpenCode message JSON 无效：{error}"))?;
        let first_part_ms = msg_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|id| part_index.first_part_ms(&session_id, id));
        messages.push(OpencodeMessageEntry {
            message: OpencodeMessage {
                session_id,
                source_file: loc.to_string(),
                data,
            },
            time_created,
            first_part_ms,
        });
    }
    Ok(messages)
}

fn read_v2_messages(db: &Connection, loc: &str) -> Result<Vec<OpencodeMessageEntry>, String> {
    let has_session_v2 = table_exists(db, "session_v2");
    let has_seq = column_exists(db, "session_message", "seq");
    let has_fork = has_session_v2
        && column_exists(db, "session_v2", "fork_session_id")
        && column_exists(db, "session_v2", "fork_boundary");
    let sql = if has_session_v2 && has_seq && has_fork {
        "SELECT m.session_id, m.type, m.data, COALESCE(s.directory, ''),
                m.seq, COALESCE(s.fork_session_id, ''), COALESCE(s.fork_boundary, -1)
         FROM session_message m
         LEFT JOIN session_v2 s ON s.id = m.session_id
         WHERE m.type IN ('assistant', 'compaction')"
    } else if has_session_v2 {
        "SELECT m.session_id, m.type, m.data, COALESCE(s.directory, ''),
                0, '', -1
         FROM session_message m
         LEFT JOIN session_v2 s ON s.id = m.session_id
         WHERE m.type IN ('assistant', 'compaction')"
    } else {
        "SELECT session_id, type, data, '', 0, '', -1 FROM session_message
         WHERE type IN ('assistant', 'compaction')"
    };
    let mut stmt = db.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut messages = Vec::new();
    for row in rows {
        let (session_id, typ, raw, directory, seq, fork_session_id, fork_boundary) =
            row.map_err(|e| e.to_string())?;
        if !fork_session_id.is_empty() && fork_boundary >= 0 && seq <= fork_boundary {
            continue;
        }
        let mut data: Value = serde_json::from_str(&raw)
            .map_err(|error| format!("OpenCode session_message JSON 无效：{error}"))?;
        if let Some(object) = data.as_object_mut() {
            object.entry("role").or_insert(json!("assistant"));
            object.insert("type".into(), json!(typ));
            if !directory.is_empty() && !object.contains_key("path") {
                object.insert(
                    "path".into(),
                    json!({ "cwd": directory, "root": directory }),
                );
            }
        }
        messages.push(OpencodeMessageEntry {
            message: OpencodeMessage {
                session_id,
                source_file: loc.to_string(),
                data,
            },
            time_created: None,
            first_part_ms: None,
        });
    }
    Ok(messages)
}

fn v1_session_ids_to_skip(db: &Connection) -> Result<HashSet<String>, String> {
    if !table_exists(db, "session_v2") {
        return Ok(HashSet::new());
    }
    if migration_completed(db) {
        let mut stmt = db
            .prepare("SELECT DISTINCT session_id FROM message")
            .map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        return ids
            .collect::<Result<HashSet<_>, _>>()
            .map_err(|e| e.to_string());
    }
    let mut stmt = db
        .prepare("SELECT id FROM session_v2")
        .map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    ids.collect::<Result<HashSet<_>, _>>()
        .map_err(|e| e.to_string())
}

fn migration_completed(db: &Connection) -> bool {
    if !table_exists(db, "kv") {
        return false;
    }
    let Ok(raw) = db.query_row(
        "SELECT value FROM kv WHERE key = 'migration.v1-v2'",
        [],
        |row| row.get::<_, String>(0),
    ) else {
        return false;
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|value| value.get("phase")?.as_str().map(str::to_string))
        .is_some_and(|phase| phase == "completed")
}

fn millis_to_rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

fn ancestor_name(path: &Path, generations: usize) -> Option<&str> {
    let mut current = path;
    for _ in 0..generations {
        current = current.parent()?;
    }
    current.file_name().and_then(|name| name.to_str())
}

fn legacy_storage(path: &Path) -> Option<PathBuf> {
    path.parent()?.parent()?.parent().map(Path::to_path_buf)
}

fn legacy_sessions(storage: &Path) -> Result<Vec<PathBuf>, String> {
    let session_root = storage.join("session");
    if !session_root.exists() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    let projects = fs::read_dir(&session_root).map_err(|error| {
        format!(
            "扫描 OpenCode 旧会话目录 {} 失败：{error}",
            session_root.display()
        )
    })?;
    for project in projects {
        let project = project.map_err(|error| {
            format!(
                "读取 OpenCode 旧会话目录 {} 失败：{error}",
                session_root.display()
            )
        })?;
        if !project.path().is_dir() {
            continue;
        }
        let files = fs::read_dir(project.path()).map_err(|error| {
            format!(
                "扫描 OpenCode 旧会话目录 {} 失败：{error}",
                project.path().display()
            )
        })?;
        for file in files {
            let file = file.map_err(|error| error.to_string())?;
            let path = file.path();
            if path.extension() == Some(OsStr::new("json")) {
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

fn collect_json_fingerprints(dir: &Path, prints: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension() == Some(OsStr::new("json")))
        .collect();
    files.sort();
    for file in files {
        prints.push(session_files::metadata_fingerprint(&file));
    }
}

fn parse_legacy_session(path: &Path) -> Result<Vec<UsageRecord>, String> {
    let session: Value = read_json(path)?;
    let session_id = session
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if session_id.is_empty() {
        return Err("OpenCode 会话文件缺少 id".to_string());
    }
    let Some(storage) = legacy_storage(path) else {
        return Err("OpenCode 旧会话不在 storage/session 下".to_string());
    };
    let message_dir = storage.join("message").join(&session_id);
    if !message_dir.exists() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&message_dir)
        .map_err(|error| format!("读取 OpenCode 旧消息目录失败：{error}"))?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| error.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    files.sort();
    let loc = path.to_string_lossy().into_owned();
    let mut messages = Vec::new();
    for file in files {
        if file.extension() != Some(OsStr::new("json")) {
            continue;
        }
        let data = read_json(&file)?;
        let first_part_ms = if data.get("role").and_then(Value::as_str) == Some("assistant")
            && data.get("time").and_then(|t| t.get("completed")).is_some()
        {
            file.file_stem()
                .and_then(|name| name.to_str())
                .and_then(|msg_id| read_legacy_first_part_ms(&storage, msg_id))
        } else {
            None
        };
        messages.push(OpencodeMessageEntry {
            message: OpencodeMessage {
                session_id: session_id.clone(),
                source_file: loc.clone(),
                data,
            },
            time_created: None,
            first_part_ms,
        });
    }
    Ok(parse_opencode_entries(&messages))
}

fn read_legacy_first_part_ms(storage: &Path, message_id: &str) -> Option<i64> {
    let part_dir = storage.join("part").join(message_id);
    let entries = fs::read_dir(&part_dir).ok()?;
    let mut earliest = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension() != Some(OsStr::new("json")) {
            continue;
        }
        let Ok(data) = read_json(&path) else {
            continue;
        };
        if let Some(ts) = substantive_part_timestamp_ms(&data, None) {
            record_earliest_timestamp(&mut earliest, ts);
        }
    }
    earliest
}

fn read_json(path: &Path) -> Result<Value, String> {
    let raw =
        fs::read_to_string(path).map_err(|error| format!("读取 OpenCode 会话文件失败：{error}"))?;
    serde_json::from_str(&raw).map_err(|error| format!("OpenCode 会话 JSON 无效：{error}"))
}
