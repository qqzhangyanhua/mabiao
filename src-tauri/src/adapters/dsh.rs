use std::path::{Path, PathBuf};

use crate::adapters::{discover_suffix, finish, i64_field, parse_jsonl_values, text_field};
use crate::domain::{Source, UsageRecord};

pub(crate) const LEGACY_SESSION_FILE: &str = "session.jsonl.zstd";
pub(crate) const V4_SESSION_FILE: &str = "session.v4.jsonl.zstd";

/// dsh 升级到 v4 后会话改写为 `session.v4.jsonl.zstd`，旧版 `session.jsonl.zstd` 留在原目录不再更新。
pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = discover_suffix(roots, LEGACY_SESSION_FILE)?;
    paths.extend(discover_suffix(roots, V4_SESSION_FILE)?);
    paths.sort();
    Ok(paths)
}

/// v4 文件是同一会话迁移后的完整副本。旧文件的记录已按 ADR 0004 留在库里（归档仍计数），
/// 若两份都解析就会重复计数；旧文件保持“被发现”（不触发归档），但解析为空，由 v4 接手。
pub(crate) fn has_v4_sibling(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some(LEGACY_SESSION_FILE)
        && path.with_file_name(V4_SESSION_FILE).is_file()
}

/// 旧文件旁边出现 v4 副本会改变它的解析结果（由原记录变为空）。把这一点放进缓存键，
/// 只有这几份旧文件会重新解析，不必递增全局 `ADAPTER_VERSION` 让所有来源整库重建。
pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    if has_v4_sibling(path) {
        "v4-sibling".to_string()
    } else {
        String::new()
    }
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    if has_v4_sibling(path) {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    parse_dsh_zstd(&bytes, path.to_string_lossy().as_ref())
}

pub fn parse_dsh_jsonl(content: &str, source_file: &str) -> Vec<UsageRecord> {
    let mut session_id = String::new();
    let mut project = String::new();
    let mut provider = String::new();
    let mut model = String::new();
    let mut pending_request_ms: Option<i64> = None;
    let mut first_chunk_ms: Option<i64> = None;
    let mut records = Vec::new();

    for value in parse_jsonl_values(content) {
        match value.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "session" => {
                session_id = text_field(&value, &["id"]);
                project = text_field(&value, &["cwd"]);
            }
            "request/header" => {
                pending_request_ms = value.get("time").and_then(|v| v.as_i64());
                first_chunk_ms = None;
                let header = value
                    .get("data")
                    .and_then(|d| d.get("header"))
                    .and_then(|h| h.get("config"))
                    .cloned()
                    .unwrap_or_default();
                let next_provider = text_field(&header, &["provider"]);
                let next_model = text_field(&header, &["model"]);
                if !next_provider.is_empty() {
                    provider = next_provider;
                }
                if !next_model.is_empty() {
                    model = next_model;
                }
            }
            "assistant/chunk" => {
                if pending_request_ms.is_some() && first_chunk_ms.is_none() {
                    first_chunk_ms = value.get("time").and_then(|v| v.as_i64());
                }
            }
            "assistant/message" => {
                let request_ms = pending_request_ms.take();
                let chunk_ms = first_chunk_ms.take();
                let data = value.get("data").cloned().unwrap_or_default();
                let usage = data.get("usage").cloned().unwrap_or_default();
                if usage.is_null() {
                    continue;
                }
                let source = data
                    .get("message")
                    .and_then(|m| m.get("source"))
                    .cloned()
                    .unwrap_or_default();
                let msg_model = text_field(&source, &["model"]);
                let msg_provider = text_field(&source, &["provider"]);
                let message_ms = value.get("time").and_then(|v| v.as_i64());
                let occurred = message_ms.map(millis_to_rfc3339).unwrap_or_default();
                let (ttft_ms, decode_ms) = match (request_ms, chunk_ms, message_ms) {
                    (Some(t0), Some(t1), Some(t2)) if t0 < t1 && t1 < t2 => {
                        (t1.checked_sub(t0), t2.checked_sub(t1))
                    }
                    _ => (None, None),
                };
                records.push(finish(UsageRecord {
                    occurred_at: occurred,
                    source: Source::Dsh,
                    model: if msg_model.is_empty() {
                        model.clone()
                    } else {
                        msg_model
                    },
                    provider: if msg_provider.is_empty() {
                        provider.clone()
                    } else {
                        msg_provider
                    },
                    project: project.clone(),
                    session_id: session_id.clone(),
                    source_file: source_file.to_string(),
                    input_tokens: i64_field(&usage, &["inputTokens"]),
                    output_tokens: i64_field(&usage, &["outputTokens"]),
                    cache_read_tokens: i64_field(&usage, &["cacheReadTokens"]),
                    cache_creation_tokens: i64_field(
                        &usage,
                        &["cacheWriteTokens", "cacheCreationTokens"],
                    ),
                    cache_creation_1h_tokens: 0,
                    reasoning_tokens: i64_field(&usage, &["reasoningTokens"]),
                    total_tokens: 0,
                    native_cost: None,
                    ttft_ms,
                    decode_ms,
                }));
            }
            _ => {}
        }
    }

    records
}

pub fn parse_dsh_zstd(bytes: &[u8], source_file: &str) -> Result<Vec<UsageRecord>, String> {
    let decoded = zstd::decode_all(bytes).map_err(|e| e.to_string())?;
    let content = String::from_utf8(decoded).map_err(|e| e.to_string())?;
    for (index, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        serde_json::from_str::<serde_json::Value>(line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", index + 1))?;
    }
    Ok(parse_dsh_jsonl(&content, source_file))
}

fn millis_to_rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}
