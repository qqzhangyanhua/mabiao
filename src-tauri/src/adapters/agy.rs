//! Antigravity（`agy`）Usage Source。
//!
//! 两个默认根（同一产品、同一套库结构、同一个账号额度池）：
//! CLI `~/.gemini/antigravity-cli` 与 IDE `~/.gemini/antigravity-ide`，
//! 各自再进 `conversations/`。`AGY_DATA_DIR` 整体覆盖两个根（Claude Code 先例）。
//! 与官方额度 provider `antigravity` 分属两个维度，不合并。
//!
//! 一条消耗记录 = `steps.metadata`（`CortexStepMetadata`）里的一次模型用量：
//! 字段 9 是 `ModelUsageStats`（服务端计费六元组 + request id），字段 1 是创建时间。
//! 模型名（字段 19）、首字等待（字段 11）与流式出字时长（字段 12）从 `gen_metadata.data`
//! 的 `ChatModelMetadata` 按 request id 拼接；那里的字段 4 用量是客户端 prompt 估算，
//! 不进消耗记录。
//!
//! 项目取 `trajectory_metadata_blob.data` 会话级元数据里的 workspace URI
//!（字段号来自 agy 二进制内 FileDescriptorProto，与 step/gen 同一权威）：
//! **字段 1 → 嵌套字段 1**（string）。值为该 URI 的最后一段（可先剥 `file://`，
//! 以及 Windows `file:///C:/…` 多出来的前导斜杠）。路径能 `canonicalize` 时
//! 用磁盘真实大小写；失败则原样保留 URI 最后一段。不读 blob 里的 git remote，
//! 也不做小写化。URI 缺失、空串或 blob 畸形时项目留空，用量行仍解析。
//!
//! 摄取边界：只读打开跟随 WAL；sidecar 指纹含 `-wal`（不含 `-shm`）；前置校验失败视为
//! 非 agy 数据（`Ok([])`，不抬 `files_failed`）；过了前置却中途失败则软失败，
//! 写诊断、保留上次正确缓存，但不阻断该来源的归档对账。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::adapters::finish;
use crate::adapters::project::session_id_from_source_file;
use crate::domain::{Source, UsageRecord};
use crate::proto_wire;
use crate::session_files;
use crate::source_sqlite;

/// `CortexStepMetadata` 字段号（agy 二进制 Go protobuf tag）。
const STEP_CREATED_AT: u32 = 1;
const STEP_USAGE: u32 = 9;

/// `google.protobuf.Timestamp`
const TS_SECONDS: u32 = 1;
const TS_NANOS: u32 = 2;

/// `ModelUsageStats`：2/3/4/5/9/10/11。reasoning 是 output 的子集，不进 total。
const USAGE_INPUT: u32 = 2;
const USAGE_OUTPUT: u32 = 3;
const USAGE_CACHE_WRITE: u32 = 4;
const USAGE_CACHE_READ: u32 = 5;
const USAGE_THINKING: u32 = 9;
const USAGE_REQUEST_ID: u32 = 11;

/// `ChatModelMetadata`：模型名、request id 与两段 `Duration` 耗时，不用字段 4 的估算用量。
const GEN_USAGE: u32 = 4;
const GEN_TIME_TO_FIRST_TOKEN: u32 = 11;
const GEN_STREAMING_DURATION: u32 = 12;
const GEN_MODEL: u32 = 19;

/// `google.protobuf.Duration`
const DURATION_SECONDS: u32 = 1;
const DURATION_NANOS: u32 = 2;

/// `trajectory_metadata_blob.data`：会话级 workspace。
/// FileDescriptorProto：字段 1（嵌套消息）→ 字段 1（workspace URI string）。
const TRAJECTORY_WORKSPACE: u32 = 1;
const WORKSPACE_URI: u32 = 1;

/// 只白名单 `.db`。同目录旧版加密 `.pb` 必须显式排除：尝试解析失败会计入
/// `files_failed`，进而按既有对账规则拖停整个来源。
pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        paths.extend(session_files::walk_files(root, "db")?);
    }
    Ok(paths)
}

/// 「已检测到」= 任一扫描根（已拼好的 `conversations/`）下至少有一个 `.db`。
/// 目录存在或只有加密 `.pb` 都不算检测到。
pub(crate) fn detected(dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|root| {
        session_files::walk_files(root, "db")
            .map(|files| !files.is_empty())
            .unwrap_or(false)
    })
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    source_sqlite::wal_fingerprint(path)
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let Ok(conn) = source_sqlite::open_wal_readonly(path) else {
        return Ok(Vec::new());
    };
    if !preflight(&conn) {
        return Ok(Vec::new());
    }
    #[cfg(test)]
    if mid_parse_failure_forced() {
        return Err("agy 会话库已确认是本源数据，但解析中途失败".to_string());
    }
    let generations = load_generations(&conn);
    let project = load_project(&conn);
    let session_id = session_id_from_source_file(&path.to_string_lossy());
    let source_file = path.to_string_lossy().into_owned();
    let mut records: Vec<UsageRecord> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for blob in load_step_blobs(&conn)? {
        let Some((request_id, record)) =
            record_from_step(&blob, &session_id, &source_file, &project, &generations)
        else {
            continue;
        };
        match index.get(&request_id) {
            Some(&pos) if records[pos].output_tokens >= record.output_tokens => {}
            Some(&pos) => records[pos] = record,
            None => {
                index.insert(request_id, records.len());
                records.push(record);
            }
        }
    }
    Ok(records)
}

/// 前置校验：只读已打开、`steps`/`gen_metadata` 在、且至少能解出一行生成元数据。
/// 不通过视为「不是 agy 数据」，静默排除。`trajectory_metadata_blob` 可选。
fn preflight(conn: &rusqlite::Connection) -> bool {
    source_sqlite::table_exists(conn, "steps")
        && source_sqlite::table_exists(conn, "gen_metadata")
        && decodes_at_least_one_generation(conn)
}

fn decodes_at_least_one_generation(conn: &rusqlite::Connection) -> bool {
    let Ok(mut stmt) = conn.prepare("SELECT data FROM gen_metadata WHERE data IS NOT NULL") else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0)) else {
        return false;
    };
    let blobs: Vec<Vec<u8>> = rows.filter_map(Result::ok).collect();
    blobs.iter().any(|blob| generation_row_decodes(blob))
}

/// 生成元数据行能解出嵌套的 ChatModelMetadata 形状即可；模型名可缺（留空）。
fn generation_row_decodes(blob: &[u8]) -> bool {
    let mut decoded = false;
    proto_wire::for_each_bytes_field(blob, |_field, inner| {
        if proto_wire::text_at_path(inner, &[GEN_USAGE, USAGE_REQUEST_ID]).is_some()
            || proto_wire::text_at_path(inner, &[GEN_MODEL]).is_some()
        {
            decoded = true;
        }
    });
    decoded
}

fn load_step_blobs(conn: &rusqlite::Connection) -> Result<Vec<Vec<u8>>, String> {
    let mut stmt = conn
        .prepare("SELECT metadata FROM steps WHERE metadata IS NOT NULL")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// 一次生成（request id）的元数据。耗时是 agy 自己记下的，不是本机按时间戳估算的。
#[derive(Default)]
struct Generation {
    model: Option<String>,
    ttft_ms: Option<i64>,
    decode_ms: Option<i64>,
}

pub(crate) fn load_model_names(conn: &rusqlite::Connection) -> HashMap<String, String> {
    load_generations(conn)
        .into_iter()
        .filter_map(|(request_id, generation)| Some((request_id, generation.model?)))
        .collect()
}

fn load_generations(conn: &rusqlite::Connection) -> HashMap<String, Generation> {
    let Ok(mut stmt) = conn.prepare("SELECT data FROM gen_metadata WHERE data IS NOT NULL") else {
        return HashMap::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0)) else {
        return HashMap::new();
    };
    let mut generations = HashMap::new();
    for blob in rows.filter_map(Result::ok) {
        collect_generations(&blob, &mut generations);
    }
    generations
}

pub(crate) fn load_project(conn: &rusqlite::Connection) -> String {
    let Ok(mut stmt) =
        conn.prepare("SELECT data FROM trajectory_metadata_blob WHERE data IS NOT NULL")
    else {
        return String::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0)) else {
        return String::new();
    };
    for blob in rows.filter_map(Result::ok) {
        if let Some(uri) = proto_wire::text_at_path(&blob, &[TRAJECTORY_WORKSPACE, WORKSPACE_URI]) {
            return project_from_workspace_uri(uri);
        }
    }
    String::new()
}

/// 从 agy 会话库读取首个 workspace 的完整本地目录路径，供会话恢复命令 `cd` / 设置终端工作目录。
/// 与只留末段目录名的 `load_project` 分开，避免影响消耗记录既有的项目归组口径。
pub(crate) fn load_workspace_dir(conn: &rusqlite::Connection) -> Option<String> {
    let mut stmt = conn
        .prepare("SELECT data FROM trajectory_metadata_blob WHERE data IS NOT NULL")
        .ok()?;
    let rows = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0)).ok()?;
    for blob in rows.filter_map(Result::ok) {
        if let Some(dir) = first_workspace_dir(&blob) {
            return Some(dir);
        }
    }
    None
}

pub(crate) fn load_workspace_dir_from_path(path: &Path) -> Option<String> {
    let conn = source_sqlite::open_wal_readonly(path).ok()?;
    load_workspace_dir(&conn)
}

fn first_workspace_dir(blob: &[u8]) -> Option<String> {
    let mut found = None;
    proto_wire::for_each_bytes_field(blob, |field, inner| {
        if found.is_some() || field != u64::from(TRAJECTORY_WORKSPACE) {
            return;
        }
        if let Some(uri) = proto_wire::text_at_path(inner, &[WORKSPACE_URI]) {
            found = workspace_dir_from_uri(uri);
        }
    });
    found
}

pub(crate) fn is_absolute_workspace_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return false;
    }
    if trimmed.starts_with('/') || trimmed.starts_with(r"\\") {
        return true;
    }
    is_windows_drive_path(trimmed)
}

fn has_control_chars(value: &str) -> bool {
    value.chars().any(|ch| matches!(ch, '\0' | '\r' | '\n'))
}

fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\')
}

fn strip_file_uri_scheme(uri: &str) -> Option<&str> {
    let prefix = uri.get(..7)?;
    prefix.eq_ignore_ascii_case("file://").then(|| &uri[7..])
}

fn strip_localhost_authority(rest: &str) -> Option<&str> {
    let prefix = rest.get(..10)?;
    prefix
        .eq_ignore_ascii_case("localhost/")
        .then(|| &rest[9..])
}

pub(crate) fn workspace_dir_from_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    let resolved = if let Some(rest) = strip_file_uri_scheme(trimmed) {
        if let Some(local) = rest
            .starts_with('/')
            .then_some(rest)
            .or_else(|| strip_localhost_authority(rest))
        {
            let raw_path = strip_windows_drive_leading_slash(local);
            let decoded_buf = crate::adapters::amp::percent_decode(local);
            let decoded_path = strip_windows_drive_leading_slash(&decoded_buf);
            if decoded_path != raw_path
                && Path::new(raw_path).exists()
                && !Path::new(decoded_path).exists()
            {
                raw_path.to_string()
            } else {
                decoded_path.to_string()
            }
        } else if !rest.is_empty() && rest.contains('/') {
            // `file://<host>/<share>/...`（例如 WSL UNC `file://wsl.localhost/Ubuntu/...`）
            let decoded = crate::adapters::amp::percent_decode(rest);
            format!(r"\\{}", decoded.replace('/', r"\"))
        } else {
            return None;
        }
    } else if is_absolute_workspace_path(trimmed) {
        trimmed.to_string()
    } else {
        return None;
    };

    normalize_workspace_dir(resolved)
}

fn normalize_workspace_dir(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    let normalized = if is_windows_drive_path(trimmed) {
        let mut win = trimmed.replace('/', r"\");
        while win.len() > 3 && win.ends_with('\\') {
            win.pop();
        }
        win
    } else if trimmed.starts_with(r"\\") {
        let mut unc = trimmed.replace('/', r"\");
        while unc.len() > 2 && unc.ends_with('\\') {
            unc.pop();
        }
        unc
    } else if trimmed.starts_with('/') {
        let mut unix = trimmed.to_string();
        while unix.len() > 1 && unix.ends_with('/') {
            unix.pop();
        }
        unix
    } else {
        return None;
    };

    is_absolute_workspace_path(&normalized).then_some(normalized)
}

/// 剥 `file://`，再处理 Windows `file:///C:/…` 留下的 `/C:/` 前导斜杠。
fn filesystem_path_from_workspace_uri(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://").unwrap_or(uri);
    let path = strip_windows_drive_leading_slash(stripped);
    if path.is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}

fn strip_windows_drive_leading_slash(path: &str) -> &str {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        &path[1..]
    } else {
        path
    }
}

fn last_path_segment(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string()
}

fn project_from_workspace_uri(uri: &str) -> String {
    let Some(fs_path) = filesystem_path_from_workspace_uri(uri) else {
        return String::new();
    };
    if let Ok(canonical) = std::fs::canonicalize(&fs_path) {
        return last_path_segment(&canonical);
    }
    last_path_segment(&fs_path)
}

fn collect_generations(blob: &[u8], generations: &mut HashMap<String, Generation>) {
    proto_wire::for_each_bytes_field(blob, |_field, inner| {
        let Some(request_id) = proto_wire::text_at_path(inner, &[GEN_USAGE, USAGE_REQUEST_ID])
        else {
            return;
        };
        let generation = generations.entry(request_id.to_string()).or_default();
        if let Some(model) = proto_wire::text_at_path(inner, &[GEN_MODEL]) {
            generation.model = Some(model.to_string());
        }
        if let Some(ms) = duration_ms_at(inner, GEN_TIME_TO_FIRST_TOKEN) {
            generation.ttft_ms = Some(ms);
        }
        if let Some(ms) = duration_ms_at(inner, GEN_STREAMING_DURATION) {
            generation.decode_ms = Some(ms);
        }
    });
}

/// 负值 Duration 按 varint 编码会超出 i64，与越界 nanos 一样当作缺失。
fn duration_ms_at(message: &[u8], field: u32) -> Option<i64> {
    let raw = proto_wire::bytes_at_path(message, &[field])?;
    let seconds =
        i64::try_from(proto_wire::varint_at_path(raw, &[DURATION_SECONDS]).unwrap_or(0)).ok()?;
    let nanos = proto_wire::varint_at_path(raw, &[DURATION_NANOS]).unwrap_or(0);
    if nanos >= 1_000_000_000 {
        return None;
    }
    seconds
        .checked_mul(1000)?
        .checked_add((nanos / 1_000_000) as i64)
}

fn record_from_step(
    blob: &[u8],
    session_id: &str,
    source_file: &str,
    project: &str,
    generations: &HashMap<String, Generation>,
) -> Option<(String, UsageRecord)> {
    let usage = proto_wire::bytes_at_path(blob, &[STEP_USAGE])?;
    let request_id = proto_wire::text_at_path(usage, &[USAGE_REQUEST_ID])?.to_string();
    let input_tokens = token(proto_wire::varint_at_path(usage, &[USAGE_INPUT]));
    let output_tokens = token(proto_wire::varint_at_path(usage, &[USAGE_OUTPUT]));
    let cache_creation_tokens = token(proto_wire::varint_at_path(usage, &[USAGE_CACHE_WRITE]));
    let cache_read_tokens = token(proto_wire::varint_at_path(usage, &[USAGE_CACHE_READ]));
    let reasoning_tokens = token(proto_wire::varint_at_path(usage, &[USAGE_THINKING]));
    if input_tokens == 0
        && output_tokens == 0
        && cache_read_tokens == 0
        && cache_creation_tokens == 0
    {
        return None;
    }
    // 必须显式写 total：领域兜底会再加 reasoning，而 thinking 已含在 output 里。
    let total_tokens = input_tokens + output_tokens + cache_read_tokens + cache_creation_tokens;
    let generation = generations.get(&request_id);
    let record = finish(UsageRecord {
        occurred_at: timestamp_at(blob, &[STEP_CREATED_AT]),
        source: Source::Agy,
        model: generation
            .and_then(|generation| generation.model.clone())
            .unwrap_or_default(),
        provider: String::new(),
        project: project.to_string(),
        session_id: session_id.to_string(),
        source_file: source_file.to_string(),
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_creation_tokens,
        cache_creation_1h_tokens: 0,
        reasoning_tokens,
        total_tokens,
        native_cost: None,
        ttft_ms: generation.and_then(|generation| generation.ttft_ms),
        decode_ms: generation.and_then(|generation| generation.decode_ms),
        service_tier: String::new(),
    });
    Some((request_id, record))
}

fn token(value: Option<u64>) -> i64 {
    value.and_then(|n| i64::try_from(n).ok()).unwrap_or(0)
}

pub(crate) fn timestamp_at(blob: &[u8], path: &[u32]) -> String {
    let Some(raw) = proto_wire::bytes_at_path(blob, path) else {
        return String::new();
    };
    let Some(seconds) = proto_wire::varint_at_path(raw, &[TS_SECONDS]) else {
        return String::new();
    };
    let Ok(seconds) = i64::try_from(seconds) else {
        return String::new();
    };
    if seconds <= 0 {
        return String::new();
    }
    let nanos = proto_wire::varint_at_path(raw, &[TS_NANOS]).unwrap_or(0);
    let nanos = u32::try_from(nanos)
        .ok()
        .filter(|value| *value < 1_000_000_000)
        .unwrap_or(0);
    chrono::DateTime::from_timestamp(seconds, nanos)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    static FORCE_MID_PARSE_FAILURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 测试注入：前置校验已通过后让 `parse` 返回 Err，走摄取的软失败路径。
#[cfg(test)]
pub(crate) fn force_mid_parse_failure(enabled: bool) {
    FORCE_MID_PARSE_FAILURE.with(|flag| flag.set(enabled));
}

#[cfg(test)]
fn mid_parse_failure_forced() -> bool {
    FORCE_MID_PARSE_FAILURE.with(std::cell::Cell::get)
}
