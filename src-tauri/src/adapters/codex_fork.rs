use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{i64_field, text_field};
use crate::session_files::{self, metadata_fingerprint};

type Checkpoint = (i64, i64, i64, i64, i64, i64);

/// 父 rollout 上的 `token_count` 检查点。子文件在首个非继承 `turn_id` 之前跳过与此一致的复制项。
#[derive(Default)]
pub(crate) struct ForkPrefix {
    pub incremental: HashSet<Checkpoint>,
    pub cumulative: HashSet<Checkpoint>,
    pub turn_ids: HashSet<String>,
}

pub(crate) fn prefix(path: &Path, scan_dir: &Path) -> Option<ForkPrefix> {
    let parent_id = parent_thread_id(path)?;
    // 父文件不在同一扫描根时仍锁定子会话身份，但不跳过任何检查点。
    let Some(parent) = find_parent(path, &[scan_dir.to_path_buf()], &parent_id) else {
        return Some(ForkPrefix::default());
    };
    Some(checkpoints(&parent))
}

pub(crate) fn sidecar_fingerprint(path: &Path, dirs: &[PathBuf]) -> String {
    let Some(parent_id) = parent_thread_id(path) else {
        return String::new();
    };
    find_parent(path, dirs, &parent_id)
        .map(|parent| metadata_fingerprint(&parent))
        .unwrap_or_default()
}

pub(crate) fn turn_id(value: &Value) -> Option<String> {
    non_empty(value.get("turn_id")).or_else(|| {
        value
            .get("payload")
            .and_then(|payload| non_empty(payload.get("turn_id")))
    })
}

fn parent_thread_id(path: &Path) -> Option<String> {
    let mut parent_id = None;
    for_each_line(path, |line| {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return true;
        };
        if value.get("type").and_then(|item| item.as_str()) != Some("session_meta") {
            return true;
        }
        let payload = value.get("payload").cloned().unwrap_or(Value::Null);
        parent_id = non_empty_text(&payload, &["forked_from_id"])
            .or_else(|| non_empty_text(&payload, &["parent_thread_id"]));
        false
    });
    parent_id
}

fn find_parent(child: &Path, roots: &[PathBuf], parent_id: &str) -> Option<PathBuf> {
    let mut roots: Vec<&Path> = roots.iter().map(PathBuf::as_path).collect();
    let contained: Vec<&Path> = roots
        .iter()
        .copied()
        .filter(|root| child.starts_with(root))
        .collect();
    if !contained.is_empty() {
        roots = contained;
    }
    let mut named = Vec::new();
    let mut others = Vec::new();
    for root in roots {
        for path in rollout_files(root) {
            if path == child {
                continue;
            }
            let name_hit = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains(parent_id));
            if name_hit {
                named.push(path);
            } else {
                others.push(path);
            }
        }
    }
    named
        .into_iter()
        .chain(others)
        .find(|path| thread_id(path).as_deref() == Some(parent_id))
}

fn rollout_files(root: &Path) -> Vec<PathBuf> {
    let mut files = session_files::walk_files(root, "jsonl").unwrap_or_default();
    let plain: HashSet<PathBuf> = files.iter().cloned().collect();
    let compressed = session_files::walk_suffix(root, ".jsonl.zst").unwrap_or_default();
    for path in compressed {
        if skipped_compressed_twin(&path, &plain) {
            continue;
        }
        files.push(path);
    }
    files
}

fn skipped_compressed_twin(path: &Path, plain: &HashSet<PathBuf>) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(plain_name) = name.strip_suffix(".zst") else {
        return false;
    };
    plain_name.ends_with(".jsonl") && plain.contains(&path.with_file_name(plain_name))
}

fn thread_id(path: &Path) -> Option<String> {
    let mut thread_id = None;
    for_each_line(path, |line| {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return true;
        };
        if value.get("type").and_then(|item| item.as_str()) != Some("session_meta") {
            return true;
        }
        let payload = value.get("payload").cloned().unwrap_or(Value::Null);
        thread_id =
            non_empty_text(&payload, &["id"]).or_else(|| non_empty_text(&payload, &["session_id"]));
        false
    });
    thread_id
}

fn checkpoints(path: &Path) -> ForkPrefix {
    let mut prefix = ForkPrefix::default();
    for_each_line(path, |line| {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return true;
        };
        if let Some(turn_id) = turn_id(&value) {
            prefix.turn_ids.insert(turn_id);
        }
        if value.get("type").and_then(|item| item.as_str()) != Some("event_msg") {
            return true;
        }
        let payload = value.get("payload").cloned().unwrap_or(Value::Null);
        if payload.get("type").and_then(|item| item.as_str()) != Some("token_count") {
            return true;
        }
        let info = payload.get("info").cloned().unwrap_or(Value::Null);
        if let Some(checkpoint) = usage_checkpoint(info.get("last_token_usage")) {
            prefix.incremental.insert(checkpoint);
        }
        if let Some(checkpoint) = usage_checkpoint(info.get("total_token_usage")) {
            prefix.cumulative.insert(checkpoint);
        }
        true
    });
    prefix
}

fn usage_checkpoint(value: Option<&Value>) -> Option<Checkpoint> {
    let value = value?;
    let object = value.as_object()?;
    const KEYS: [&str; 7] = [
        "input_tokens",
        "cached_input_tokens",
        "cache_read_input_tokens",
        "cache_write_input_tokens",
        "output_tokens",
        "reasoning_output_tokens",
        "total_tokens",
    ];
    if !KEYS.iter().any(|key| object.contains_key(*key)) {
        return None;
    }
    Some((
        i64_field(value, &["input_tokens"]),
        i64_field(value, &["cached_input_tokens", "cache_read_input_tokens"]),
        i64_field(value, &["cache_write_input_tokens"]),
        i64_field(value, &["output_tokens"]),
        i64_field(value, &["reasoning_output_tokens"]),
        i64_field(value, &["total_tokens"]),
    ))
}

fn non_empty_text(value: &Value, keys: &[&str]) -> Option<String> {
    let text = text_field(value, keys);
    (!text.is_empty()).then_some(text)
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn for_each_line(path: &Path, mut visit: impl FnMut(&str) -> bool) {
    if path.extension().and_then(|ext| ext.to_str()) == Some("zst") {
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let Ok(decoded) = zstd::decode_all(bytes.as_slice()) else {
            return;
        };
        let Ok(text) = String::from_utf8(decoded) else {
            return;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if !visit(line) {
                break;
            }
        }
        return;
    }
    let Ok(file) = File::open(path) else {
        return;
    };
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else {
            continue;
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !visit(line) {
            break;
        }
    }
}
