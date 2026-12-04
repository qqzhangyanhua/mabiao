//! Kiro CLI 明文会话：`$KIRO_HOME/sessions`（默认 `~/.kiro/sessions`）。
//!
//! 用量读 `sessions/cli/<id>.json` 侧车里的 `user_turn_metadatas`，不估算字符，
//! 也不把 `context_usage_percentage` 当成 token。`metering_usage` 里的 credits
//! 不是美元，只有显式 `costUsd` / `usd` 才写入 `native_cost`。
//!
//! Cache 口径：侧车给出 `uncachedInputTokens` 时，input 就是这份不含 cache 的数；
//! 同时出现 cache 字段但没有 uncached 字段时，从 `inputTokens` / `input_token_count`
//! 里减掉 cache。只有 `input_token_count` / `output_token_count` 时，把
//! `input_token_count` 当作已经不含 cache。没有三个流式锚点时不写耗时。
//! `turn_duration` 不是这三个锚点。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{finish, has_billable_tokens, i64_field, text_field};
use crate::domain::{Source, UsageRecord};
use crate::session_files;

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        for path in session_files::walk_files(root, "json")? {
            if cli_sidecar(&path).is_some() {
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

/// 对话文件是 jsonl，标题和模型在同名 json。修订只盯 jsonl 时，侧车改动不会刷新目录。
pub(crate) fn json_sidecar_fingerprint(path: &Path) -> String {
    let Some(json) = json_sidecar_path(path) else {
        return String::new();
    };
    if json.as_path() == path {
        return String::new();
    }
    if json.exists() {
        session_files::metadata_fingerprint(&json)
    } else {
        String::new()
    }
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else {
        return String::new();
    };
    let Some(parent) = path.parent() else {
        return String::new();
    };
    let sidecar = parent.join(format!("{stem}.jsonl"));
    if sidecar.exists() {
        session_files::metadata_fingerprint(&sidecar)
    } else {
        String::new()
    }
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let Some(value) = cli_sidecar(path) else {
        return Ok(Vec::new());
    };
    Ok(records_from_sidecar(&value, path))
}

pub(crate) fn cli_sidecar(path: &Path) -> Option<Value> {
    let json = json_sidecar_path(path)?;
    let text = std::fs::read_to_string(json).ok()?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if is_child(&value) || value.get("session_state").is_none() {
        return None;
    }
    Some(value)
}

pub(crate) fn json_sidecar_path(path: &Path) -> Option<PathBuf> {
    if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
        Some(path.with_extension("json"))
    } else if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
        Some(path.to_path_buf())
    } else {
        None
    }
}

fn records_from_sidecar(sidecar: &Value, path: &Path) -> Vec<UsageRecord> {
    let source_file = path.to_string_lossy().into_owned();
    let session_id = {
        let id = text_field(sidecar, &["session_id", "sessionId"]);
        if id.is_empty() {
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            id
        }
    };
    let project = text_field(sidecar, &["cwd", "workspace"]);
    let model = text_field(
        &sidecar
            .pointer("/session_state/rts_model_state/model_info")
            .cloned()
            .unwrap_or(Value::Null),
        &["model_id", "modelId"],
    );
    if model.is_empty() {
        return Vec::new();
    }
    let turns = sidecar
        .pointer("/session_state/conversation_metadata/user_turn_metadatas")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut seen = HashSet::new();
    let mut records = Vec::new();
    for turn in turns {
        let id = text_field(turn, &["message_id", "turn_id", "id"]);
        if !id.is_empty() && !seen.insert(id) {
            continue;
        }
        let Some((input, output, cache_read, cache_write)) = turn_tokens(turn) else {
            continue;
        };
        let occurred_at = crate::adapters::amp::rfc3339_from_unix(i64_field(
            turn,
            &["end_timestamp", "timestamp"],
        ));
        if occurred_at.is_empty() {
            continue;
        }
        let record = finish(UsageRecord {
            occurred_at,
            source: Source::Kiro,
            model: model.clone(),
            provider: String::new(),
            project: project.clone(),
            session_id: session_id.clone(),
            source_file: source_file.clone(),
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_creation_tokens: cache_write,
            cache_creation_1h_tokens: 0,
            reasoning_tokens: 0,
            total_tokens: 0,
            native_cost: usd_cost(turn),
            ttft_ms: None,
            decode_ms: None,
            service_tier: String::new(),
        });
        if has_billable_tokens(&record) {
            records.push(record);
        }
    }
    records
}

/// 见模块注释。credits / `turn_duration` 不参与这条换算。
fn turn_tokens(turn: &Value) -> Option<(i64, i64, i64, i64)> {
    let metering = turn.get("metering_usage").cloned().unwrap_or(Value::Null);
    let cache_read = cache_count(&metering, turn, &["cacheReadInputTokens", "cacheReads"]);
    let cache_write = cache_count(&metering, turn, &["cacheWriteInputTokens", "cacheWrites"]);
    let output = nonzero(
        i64_field(turn, &["output_token_count", "outputTokens"]).max(0),
        i64_field(&metering, &["outputTokens", "output_token_count"]).max(0),
    );
    let uncached_present =
        turn.get("uncachedInputTokens").is_some() || metering.get("uncachedInputTokens").is_some();
    let uncached = nonzero(
        i64_field(turn, &["uncachedInputTokens"]).max(0),
        i64_field(&metering, &["uncachedInputTokens"]).max(0),
    );
    let inclusive = nonzero(
        i64_field(turn, &["inputTokens", "input_token_count"]).max(0),
        i64_field(&metering, &["inputTokens", "input_token_count"]).max(0),
    );
    let input = if uncached_present {
        uncached
    } else if cache_read > 0 || cache_write > 0 {
        (inclusive - cache_read - cache_write).max(0)
    } else {
        inclusive
    };
    if input == 0 && output == 0 && cache_read == 0 && cache_write == 0 {
        None
    } else {
        Some((input, output, cache_read, cache_write))
    }
}

fn cache_count(metering: &Value, turn: &Value, keys: &[&str]) -> i64 {
    nonzero(
        i64_field(metering, keys).max(0),
        i64_field(turn, keys).max(0),
    )
}

fn nonzero(primary: i64, fallback: i64) -> i64 {
    if primary > 0 {
        primary
    } else {
        fallback
    }
}

fn usd_cost(turn: &Value) -> Option<f64> {
    for key in ["costUsd", "usd"] {
        if let Some(cost) = turn.get(key).and_then(Value::as_f64) {
            if cost > 0.0 {
                return Some(cost);
            }
        }
    }
    None
}

fn is_child(value: &Value) -> bool {
    match value.get("parent_session_id") {
        Some(Value::String(id)) => !id.is_empty(),
        _ => false,
    }
}
