use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::adapters::project::decode_dashed_dir;
use crate::adapters::{
    finish, has_billable_tokens, i64_field, parse_rfc3339_ms, text_field, LineFactory,
};
use crate::domain::{Source, UsageRecord};

const CLAUDE_KEY_CACHE_MAX_ENTRIES: usize = 4_096;

type MessageIdSet = Arc<HashSet<String>>;
type RequestKeyMap = Arc<HashMap<String, Vec<String>>>;
type ClaudeKeyPair = (MessageIdSet, RequestKeyMap);

struct CachedClaudeKeys {
    fingerprint: String,
    assistant_message_ids: MessageIdSet,
    assistant_request_keys: RequestKeyMap,
}

#[derive(Default)]
struct OwnClaudeKeys {
    message_ids: HashSet<String>,
    request_keys: HashMap<String, Vec<String>>,
}

fn claude_key_cache() -> &'static Mutex<HashMap<PathBuf, CachedClaudeKeys>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedClaudeKeys>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    crate::session_files::validate_jsonl_file(path)?;
    let loc = path.to_string_lossy();
    let fingerprint = fs::metadata(path)
        .ok()
        .map(|meta| crate::session_files::fingerprint_from_metadata(&meta));
    let parent_ids = parent_assistant_message_ids(path);
    let sibling_keys = sibling_claimed_request_keys(path);
    let factory: &LineFactory<'_> = &|| crate::usage_json::open_usage_jsonl_lines(path);
    let mut own_keys = fingerprint.as_ref().map(|_| OwnClaudeKeys::default());
    let records = parse_claude_shaped_jsonl_with(
        factory,
        loc.as_ref(),
        Source::Claude,
        &parent_ids,
        &sibling_keys,
        own_keys.as_mut(),
    );
    if let (Some(fingerprint), Some(own_keys)) = (fingerprint, own_keys) {
        store_claude_keys(
            path,
            fingerprint,
            own_keys.message_ids,
            own_keys.request_keys,
        );
    }
    Ok(records)
}

struct ClaudeTurn {
    record: UsageRecord,
    stop_reason: Option<String>,
    is_sidechain: bool,
    trigger_ms: Option<i64>,
    first_chunk_ms: Option<i64>,
    timed_chunk_count: usize,
}

/// 下面两轮扫描都通过 `lines()` 重新拿一份新的行迭代器，配合磁盘流式读取场景，
/// 不需要先把整份文件内容读进内存再扫两遍。
pub fn parse_claude_jsonl(lines: &LineFactory<'_>, source_file: &str) -> Vec<UsageRecord> {
    parse_claude_shaped_jsonl(lines, source_file, Source::Claude)
}

/// Claude Code 形态的 jsonl：`type=assistant` + `message.usage`。
/// 去重键是 `(message.id, requestId)`：有 `requestId` 时同一响应的流式块收成一条，
/// 不同请求即使共用 message.id 也分开；跨 transcript 拷贝只留路径更前的一份。
/// Qoder / Qoder CN 复用同一套归一化，只改 `source`。
pub fn parse_claude_shaped_jsonl(
    lines: &LineFactory<'_>,
    source_file: &str,
    source: Source,
) -> Vec<UsageRecord> {
    parse_claude_shaped_jsonl_with(lines, source_file, source, &[], &[], None)
}

fn contains_parent_id(sets: &[Arc<HashSet<String>>], message_id: &str) -> bool {
    sets.iter().any(|set| set.contains(message_id))
}

fn contains_sibling_key(
    sets: &[Arc<HashMap<String, Vec<String>>>],
    message_id: &str,
    request_id: &str,
) -> bool {
    sets.iter().any(|map| {
        map.get(message_id)
            .is_some_and(|requests| requests.iter().any(|item| item == request_id))
    })
}

fn push_request_key(
    map: &mut HashMap<String, Vec<String>>,
    message_id: String,
    request_id: String,
) {
    let entry = map.entry(message_id).or_default();
    if !entry.iter().any(|item| item == &request_id) {
        entry.push(request_id);
    }
}

fn parse_claude_shaped_jsonl_with(
    lines: &LineFactory<'_>,
    source_file: &str,
    source: Source,
    parent_message_ids: &[Arc<HashSet<String>>],
    sibling_request_keys: &[Arc<HashMap<String, Vec<String>>>],
    mut own_keys: Option<&mut OwnClaudeKeys>,
) -> Vec<UsageRecord> {
    let mut project = String::new();
    let mut session_id = String::new();
    let mut in_file_parent_ids: HashSet<String> = HashSet::new();
    for line in lines() {
        if !project.is_empty()
            && !session_id.is_empty()
            && !line.contains("assistant")
            && !line.contains("\\u")
        {
            continue;
        }
        let Some(value) = crate::usage_json::value_from_usage_line(&line) else {
            continue;
        };
        if project.is_empty() {
            project = text_field(&value, &["cwd"]);
        }
        if session_id.is_empty() {
            session_id = text_field(&value, &["sessionId", "session_id"]);
        }
        if value.get("type").and_then(|v| v.as_str()) == Some("assistant") {
            let Some(message) = value.get("message") else {
                continue;
            };
            let message_id = text_field(message, &["id"]);
            if message_id.is_empty() {
                continue;
            }
            let request_id = text_field(&value, &["requestId", "request_id"]);
            if let Some(own) = own_keys.as_deref_mut() {
                if !request_id.is_empty() {
                    push_request_key(
                        &mut own.request_keys,
                        message_id.clone(),
                        request_id.clone(),
                    );
                }
                own.message_ids.insert(message_id.clone());
            }
            if !is_sidechain_row(&value) {
                if let Some(usage) = message.get("usage").filter(|u| !u.is_null()) {
                    if usage_has_billable_tokens(usage)
                        && (request_id.is_empty()
                            || !contains_sibling_key(
                                sibling_request_keys,
                                &message_id,
                                &request_id,
                            ))
                    {
                        in_file_parent_ids.insert(message_id);
                    }
                }
            }
        }
    }
    if project.is_empty() {
        project = project_from_path(source_file);
    }
    if session_id.is_empty() {
        session_id = crate::adapters::project::session_id_from_source_file(source_file);
    }

    let mut by_id: HashMap<(String, String), ClaudeTurn> = HashMap::new();
    let mut order: Vec<(String, String)> = Vec::new();
    let mut anonymous = Vec::new();
    let mut pending_main_trigger_ms: Option<i64> = None;
    let mut pending_sidechain_trigger_ms: Option<i64> = None;

    for line in lines() {
        if !line.contains("assistant") && !line.contains("user") && !line.contains("\\u") {
            continue;
        }
        let Some(value) = crate::usage_json::value_from_usage_line(&line) else {
            continue;
        };
        let row_type = value.get("type").and_then(|v| v.as_str());
        if row_type == Some("user") {
            if is_trigger_user_row(&value) {
                let trigger_ms = parse_rfc3339_ms(&text_field(&value, &["timestamp"]));
                if is_sidechain_row(&value) {
                    pending_sidechain_trigger_ms = trigger_ms;
                } else {
                    pending_main_trigger_ms = trigger_ms;
                }
            }
            continue;
        }
        if row_type != Some("assistant") {
            continue;
        }
        let Some(message) = value.get("message") else {
            continue;
        };
        let Some(usage) = message.get("usage").filter(|u| !u.is_null()) else {
            continue;
        };
        let is_sidechain = is_sidechain_row(&value);
        let cache_creation = cache_creation_from_usage(usage);
        let agent_id = text_field(&value, &["agentId", "agent_id"]);
        let record_session_id = if agent_id.is_empty() {
            session_id.clone()
        } else {
            agent_id
        };
        let message_id = text_field(message, &["id"]);
        let request_id = text_field(&value, &["requestId", "request_id"]);
        // subagents/ 里或同文件里会把父会话同一 message.id 再写一遍（含父级 cache-read）。
        // 对齐 ccusage：有 isSidechain 且父文件或同文件已有该 id 时丢掉回放，避免吞掉 sidechain 触发锚点，子代理自己的 id 仍计入。
        if is_sidechain
            && !message_id.is_empty()
            && (contains_parent_id(parent_message_ids, &message_id)
                || in_file_parent_ids.contains(&message_id))
        {
            continue;
        }
        // 跨 transcript 拷贝带同一 requestId：只让字典序更前的文件入账。
        if !request_id.is_empty()
            && contains_sibling_key(sibling_request_keys, &message_id, &request_id)
        {
            continue;
        }
        anonymous.extend(advisor_records_from_usage(
            usage,
            &value,
            source,
            &project,
            &record_session_id,
            source_file,
        ));
        let record = UsageRecord {
            occurred_at: text_field(&value, &["timestamp"]),
            source,
            model: text_field(message, &["model"]),
            provider: String::new(),
            project: project.clone(),
            session_id: record_session_id,
            source_file: source_file.to_string(),
            input_tokens: i64_field(usage, &["input_tokens"]),
            output_tokens: i64_field(usage, &["output_tokens"]),
            cache_read_tokens: i64_field(usage, &["cache_read_input_tokens"]),
            cache_creation_tokens: cache_creation.0,
            cache_creation_1h_tokens: cache_creation.1,
            reasoning_tokens: 0,
            total_tokens: 0,
            native_cost: native_cost_from_event(&value),
            ttft_ms: None,
            decode_ms: None,
            service_tier: crate::domain::normalize_service_tier(
                usage
                    .get("speed")
                    .and_then(|value| value.as_str())
                    .unwrap_or(""),
            ),
        };
        if !has_billable_tokens(&record) {
            continue;
        }
        let stop_reason = message
            .get("stop_reason")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if message_id.is_empty() {
            if is_sidechain {
                pending_sidechain_trigger_ms = None;
            } else {
                pending_main_trigger_ms = None;
            }
            anonymous.push(finish(record));
            continue;
        }
        let chunk_ts_ms = parse_rfc3339_ms(&record.occurred_at);
        let key = (message_id, request_id);
        match by_id.get_mut(&key) {
            None => {
                let trigger_ms = if is_sidechain {
                    pending_sidechain_trigger_ms.take()
                } else {
                    pending_main_trigger_ms.take()
                };
                order.push(key.clone());
                by_id.insert(
                    key,
                    ClaudeTurn {
                        record,
                        stop_reason,
                        is_sidechain,
                        trigger_ms,
                        first_chunk_ms: chunk_ts_ms,
                        timed_chunk_count: usize::from(chunk_ts_ms.is_some()),
                    },
                );
            }
            Some(existing) => match (existing.is_sidechain, is_sidechain) {
                // 父条目已存在时，sidechain 回放完全忽略，避免污染父条目的耗时锚点。
                (false, true) => {}
                // 非 sidechain 父条目晚于同键 sidechain 回放到达时，重置耗时锚点到父条目自身。
                (true, false) => {
                    *existing = ClaudeTurn {
                        record,
                        stop_reason,
                        is_sidechain: false,
                        trigger_ms: pending_main_trigger_ms.take(),
                        first_chunk_ms: chunk_ts_ms,
                        timed_chunk_count: usize::from(chunk_ts_ms.is_some()),
                    };
                }
                _ => {
                    if let Some(ts) = chunk_ts_ms {
                        existing.timed_chunk_count += 1;
                        existing.first_chunk_ms =
                            Some(existing.first_chunk_ms.map_or(ts, |prev| prev.min(ts)));
                    }
                    let next = ClaudeTurn {
                        record,
                        stop_reason,
                        is_sidechain,
                        trigger_ms: existing.trigger_ms,
                        first_chunk_ms: existing.first_chunk_ms,
                        timed_chunk_count: existing.timed_chunk_count,
                    };
                    if should_replace_claude(existing, &next) {
                        existing.record = next.record;
                        existing.stop_reason = next.stop_reason;
                    }
                }
            },
        }
    }

    let kept_parent_ids: HashSet<String> = by_id
        .iter()
        .filter(|(_, turn)| !turn.is_sidechain)
        .map(|((id, _), _)| id.clone())
        .collect();
    by_id.retain(|(id, _), turn| {
        !turn.is_sidechain
            || (!kept_parent_ids.contains(id) && !contains_parent_id(parent_message_ids, id))
    });

    let mut records: Vec<UsageRecord> = order
        .into_iter()
        .filter_map(|id| {
            by_id.remove(&id).map(|mut turn| {
                let winning_ms = parse_rfc3339_ms(&turn.record.occurred_at);
                let (ttft_ms, decode_ms) = compute_turn_timing(
                    turn.trigger_ms,
                    turn.first_chunk_ms,
                    winning_ms,
                    turn.timed_chunk_count,
                );
                turn.record.ttft_ms = ttft_ms;
                turn.record.decode_ms = decode_ms;
                finish(turn.record)
            })
        })
        .collect();
    records.extend(anonymous);
    records
}

fn is_truthy_flag(value: &serde_json::Value, keys: &[&str]) -> bool {
    keys.iter()
        .any(|key| value.get(*key).and_then(|v| v.as_bool()) == Some(true))
}

fn is_sidechain_row(value: &serde_json::Value) -> bool {
    is_truthy_flag(value, &["isSidechain", "is_sidechain"])
}

fn is_trigger_user_row(value: &serde_json::Value) -> bool {
    !is_truthy_flag(value, &["isReplay", "is_replay", "isMeta", "is_meta"])
}

fn usage_has_billable_tokens(usage: &serde_json::Value) -> bool {
    i64_field(usage, &["input_tokens"]) > 0
        || i64_field(usage, &["output_tokens"]) > 0
        || i64_field(usage, &["cache_read_input_tokens"]) > 0
        || cache_creation_from_usage(usage).0 > 0
}

fn compute_turn_timing(
    trigger_ms: Option<i64>,
    first_chunk_ms: Option<i64>,
    winning_ms: Option<i64>,
    timed_chunk_count: usize,
) -> (Option<i64>, Option<i64>) {
    if timed_chunk_count < 2 {
        return (None, None);
    }
    let (Some(t1), Some(t2)) = (first_chunk_ms, winning_ms) else {
        return (None, None);
    };
    if t1 >= t2 {
        return (None, None);
    }
    let decode_ms = t2.checked_sub(t1);
    let ttft_ms = match trigger_ms {
        Some(t0) if t0 < t1 => t1.checked_sub(t0),
        _ => None,
    };
    (ttft_ms, decode_ms)
}

/// 同一 `(message.id, requestId)`：有 sidechain 回放时保留非 sidechain 父条目；
/// 否则与 cc-switch 一致，优先有 stop_reason 的，再取 output 更大的。
fn should_replace_claude(existing: &ClaudeTurn, next: &ClaudeTurn) -> bool {
    match (existing.is_sidechain, next.is_sidechain) {
        (true, false) => true,
        (false, true) => false,
        _ => match (existing.stop_reason.is_some(), next.stop_reason.is_some()) {
            (false, true) => true,
            (true, false) => false,
            _ => next.record.output_tokens > existing.record.output_tokens,
        },
    }
}

fn store_claude_keys(
    path: &Path,
    fingerprint: String,
    message_ids: HashSet<String>,
    request_keys: HashMap<String, Vec<String>>,
) -> ClaudeKeyPair {
    let message_ids = Arc::new(message_ids);
    let request_keys = Arc::new(request_keys);
    if let Ok(mut cache) = claude_key_cache().lock() {
        if cache.len() >= CLAUDE_KEY_CACHE_MAX_ENTRIES {
            cache.clear();
        }
        cache.insert(
            path.to_path_buf(),
            CachedClaudeKeys {
                fingerprint,
                assistant_message_ids: Arc::clone(&message_ids),
                assistant_request_keys: Arc::clone(&request_keys),
            },
        );
    }
    (message_ids, request_keys)
}

fn cached_claude_keys(path: &Path) -> Option<ClaudeKeyPair> {
    let meta = fs::metadata(path).ok()?;
    let fingerprint = crate::session_files::fingerprint_from_metadata(&meta);
    if let Ok(cache) = claude_key_cache().lock() {
        if let Some(entry) = cache.get(path) {
            if entry.fingerprint == fingerprint {
                return Some((
                    Arc::clone(&entry.assistant_message_ids),
                    Arc::clone(&entry.assistant_request_keys),
                ));
            }
        }
    }
    let mut message_ids = HashSet::new();
    let mut request_keys = HashMap::new();
    for line in crate::usage_json::open_usage_jsonl_lines(path) {
        if !line.contains("assistant") && !line.contains("\\u") {
            continue;
        }
        let Some(value) = crate::usage_json::value_from_usage_line(&line) else {
            continue;
        };
        if value.get("type").and_then(|v| v.as_str()) != Some("assistant") {
            continue;
        }
        let message_id = value
            .get("message")
            .map(|message| text_field(message, &["id"]))
            .unwrap_or_default();
        if message_id.is_empty() {
            continue;
        }
        let request_id = text_field(&value, &["requestId", "request_id"]);
        if !request_id.is_empty() {
            push_request_key(&mut request_keys, message_id.clone(), request_id);
        }
        message_ids.insert(message_id);
    }
    Some(store_claude_keys(
        path,
        fingerprint,
        message_ids,
        request_keys,
    ))
}

/// `…/<session>/subagents/*.jsonl` 的父会话助理 message.id，用来丢掉跨文件回放。
fn parent_assistant_message_ids(path: &Path) -> Vec<Arc<HashSet<String>>> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    if dir.file_name().and_then(|name| name.to_str()) != Some("subagents") {
        return Vec::new();
    }
    let Some(session_dir) = dir.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(session_dir) else {
        return Vec::new();
    };
    let mut sets = Vec::new();
    for entry in entries.flatten() {
        let candidate = entry.path();
        if candidate.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        if let Some((ids, _)) = cached_claude_keys(&candidate) {
            if !ids.is_empty() {
                sets.push(ids);
            }
        }
    }
    sets
}

/// 同目录里路径更前的 jsonl 已经入账的 `(message.id, requestId)`，用来丢掉跨文件拷贝。
fn sibling_claimed_request_keys(path: &Path) -> Vec<Arc<HashMap<String, Vec<String>>>> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let current = path.as_os_str();
    let mut sets = Vec::new();
    for entry in entries.flatten() {
        let candidate = entry.path();
        if candidate.as_os_str() >= current {
            continue;
        }
        if candidate.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        if let Some((_, keys)) = cached_claude_keys(&candidate) {
            if !keys.is_empty() {
                sets.push(keys);
            }
        }
    }
    sets
}

/// `message.usage.iterations` 里只有 `type=advisor_message` 单独入账；
/// `type=message` 与顶层 usage 重复，不再加。advisor 没有 `costUSD`。
fn advisor_records_from_usage(
    usage: &serde_json::Value,
    event: &serde_json::Value,
    source: Source,
    project: &str,
    session_id: &str,
    source_file: &str,
) -> Vec<UsageRecord> {
    let Some(iterations) = usage.get("iterations").and_then(|value| value.as_array()) else {
        return Vec::new();
    };
    iterations
        .iter()
        .filter(|iteration| {
            iteration.get("type").and_then(|value| value.as_str()) == Some("advisor_message")
        })
        .filter_map(|iteration| {
            let model = text_field(iteration, &["model"]);
            if model.is_empty() {
                return None;
            }
            let cache_creation = cache_creation_from_usage(iteration);
            let record = finish(UsageRecord {
                occurred_at: text_field(event, &["timestamp"]),
                source,
                model,
                provider: String::new(),
                project: project.to_string(),
                session_id: session_id.to_string(),
                source_file: source_file.to_string(),
                input_tokens: i64_field(iteration, &["input_tokens"]),
                output_tokens: i64_field(iteration, &["output_tokens"]),
                cache_read_tokens: i64_field(iteration, &["cache_read_input_tokens"]),
                cache_creation_tokens: cache_creation.0,
                cache_creation_1h_tokens: cache_creation.1,
                reasoning_tokens: 0,
                total_tokens: 0,
                native_cost: None,
                ttft_ms: None,
                decode_ms: None,
                service_tier: String::new(),
            });
            has_billable_tokens(&record).then_some(record)
        })
        .collect()
}

/// KPI 的 `cache_creation_tokens` 仍是 5m+1h 合计（优先 `cache_creation_input_tokens`，
/// 缺失时用嵌套 5m+1h）；1h 部分另记，计价时乘 1h 单价。
fn cache_creation_from_usage(usage: &serde_json::Value) -> (i64, i64) {
    let listed = i64_field(usage, &["cache_creation_input_tokens"]).max(0);
    let nested = usage.get("cache_creation");
    let one_h = nested
        .map(|value| i64_field(value, &["ephemeral_1h_input_tokens"]))
        .unwrap_or(0)
        .max(0);
    let five_m = nested
        .map(|value| i64_field(value, &["ephemeral_5m_input_tokens"]))
        .unwrap_or(0)
        .max(0);
    let total = if listed > 0 {
        listed
    } else {
        five_m.saturating_add(one_h)
    };
    (total, one_h.min(total))
}

fn native_cost_from_event(value: &serde_json::Value) -> Option<f64> {
    for key in ["costUSD", "costUsd", "cost_usd"] {
        if let Some(amount) = value.get(key).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_i64().map(|n| n as f64))
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        }) {
            if amount > 0.0 {
                return Some(amount);
            }
        }
    }
    None
}

fn project_from_path(source_file: &str) -> String {
    std::path::Path::new(source_file)
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(decode_dashed_dir)
        .unwrap_or_default()
}
