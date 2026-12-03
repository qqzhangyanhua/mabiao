//! 推送：把选定区间内的对话记录与消耗记录单向送到远程服务（ADR 0026）。
//!
//! 这是码表唯一的出站数据通道，只在用户显式发起时运行。读会话在 `conversation::push_source`，
//! 转协议类型与打码在 `payload` / `redact`，联网在 `remote_server::client`。
//!
//! 编排：选会话 → 逐场「读 → 打码 → 一个请求」→ 消耗记录分批 → 记历史。读连接只在读一场会话
//! 的那一刻持有，联网时已放开，不挡摄取。`now`、路径、连接都由调用方注入。

pub mod auto;
pub mod git_remote;
pub mod history;
pub mod ledger;
pub mod payload;
pub mod redact;
mod usage;

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};
use push_protocol::{DeviceInfo, PushUsageRequest, UsageRecordPayload, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};

use crate::conversation;
use crate::domain::{ConversationQuery, ConversationSessionRow, PriceTable};
use crate::remote_server::client::{self, RemoteError};
use crate::remote_server::store::{self, RemoteServerPaths};
use crate::remote_server::{self, PushCredentials};
use crate::store::ConnectionSource;
use history::PushHistoryEntry;

/// 预览里给成员的知情告知（ADR 0026「脱敏」「推送流程」）。
pub const ADMIN_NOTICE: &str = "管理员可以查看你推送的全部正文";
/// 与 `server/src/push.rs` 的 `PUSH_BODY_LIMIT_BYTES` 一致：超了服务端会直接拒收。
const MAX_SESSION_BODY_BYTES: u64 = 64 * 1024 * 1024;
/// 与 `server/src/push.rs` 的 `MAX_USAGE_RECORDS_PER_REQUEST` 一致。
const USAGE_BATCH: usize = 5000;

/// 区间与来源筛选。`from` / `to` 是 RFC 3339，两端都含；`sources` 为空表示全部来源。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushRange {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub sources: Vec<String>,
}

impl PushRange {
    fn session_query(&self) -> ConversationQuery {
        ConversationQuery {
            sources: self.sources.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionKey {
    pub source: String,
    pub session_id: String,
}

/// 一场没推成的会话。`skipped` 是本机读不全（不重试也不会好），`failed` 是联网失败（可重试）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSessionIssue {
    pub source: String,
    pub session_id: String,
    pub title: String,
    pub reason: String,
}

impl PushSessionIssue {
    fn new(row: &ConversationSessionRow, reason: impl Into<String>) -> Self {
        Self {
            source: row.source.clone(),
            session_id: row.session_id.clone(),
            title: row.title.clone(),
            reason: reason.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushPreviewDto {
    /// 这次会真正发送的会话数（不含「没变化」的）。
    pub sessions: u32,
    pub events: u32,
    /// 上次已推成功且内容没变、这次会跳过的会话数。
    #[serde(default)]
    pub unchanged_sessions: u32,
    /// 这次会真正发送的消耗记录数（不含已推过的）。
    pub usage_records: u32,
    /// 本机台账里已推过、这次会跳过的消耗记录数。
    #[serde(default)]
    pub usage_already_pushed: u32,
    /// `occurred_at` 不是合法时间而不会推的消耗记录数。
    pub usage_skipped_invalid_time: u32,
    pub estimated_bytes: u64,
    /// 本次正文与注入原文被打码的处数。
    pub redactions: u32,
    pub skipped: Vec<PushSessionIssue>,
    pub notice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushRunInput {
    pub range: PushRange,
    /// 只重试这些会话；为空表示区间内全部。
    #[serde(default)]
    pub only: Vec<SessionKey>,
    /// 重试时可以只补会话，不再发消耗记录。
    #[serde(default = "default_true")]
    pub include_usage: bool,
    /// 忽略本机台账，没变化的会话也重推（比如服务端那边删过）。
    #[serde(default)]
    pub force: bool,
    /// 只在自动推送时生效：项目路径等于前缀，或以 `前缀/`、`前缀\` 开头，则这场会话和消耗记录不离开本机。
    #[serde(default)]
    pub exclude_project_prefixes: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushOutcome {
    pub sessions_succeeded: u32,
    /// 与上次推成功时内容一致而没有重复发送的会话数。
    #[serde(default)]
    pub sessions_unchanged: u32,
    pub failed: Vec<PushSessionIssue>,
    pub skipped: Vec<PushSessionIssue>,
    pub usage_inserted: u32,
    pub usage_duplicates: u32,
    /// 本机台账里已推过而没有重复发送的消耗记录数。
    #[serde(default)]
    pub usage_unchanged: u32,
    pub usage_skipped_invalid_time: u32,
    pub usage_error: Option<String>,
    /// 途中服务端不再认这次登录：剩下的会话都记成失败，设置页会提示重新登录。
    pub login_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushProgress {
    pub done: u32,
    pub total: u32,
    pub title: String,
}

/// 推送要的一切外部依赖，全部由调用方注入。
pub struct PushEnv<'a> {
    pub conns: &'a dyn ConnectionSource,
    pub home: &'a Path,
    pub prices: &'a PriceTable,
    pub remote: &'a RemoteServerPaths,
    pub history: &'a Path,
    pub now: DateTime<Utc>,
}

enum ReadError {
    /// 这一场读不全，整场跳过。
    Skip(String),
    /// 连接都拿不到，没必要继续。
    Fatal(String),
}

/// 同一时刻只允许一次推送（含自动推送）：进程内原子加跨进程文件锁。预览只读本机，不占它。
/// 由命令层持有；`preview` / `run` 自己不碰它，测试才能并行。
pub struct RunGuard {
    lock: FileLock,
}

static RUNNING: AtomicBool = AtomicBool::new(false);

impl RunGuard {
    pub fn acquire(ledger_path: &Path) -> Result<Self, String> {
        if RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("正在推送中，请等这一次结束".to_string());
        }
        match FileLock::acquire(&ledger_path.with_extension("lock")) {
            Ok(lock) => Ok(Self { lock }),
            Err(error) => {
                RUNNING.store(false, Ordering::Release);
                Err(error)
            }
        }
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        self.lock.unlock();
        RUNNING.store(false, Ordering::Release);
    }
}

struct FileLock {
    file: File,
}

impl FileLock {
    fn acquire(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|error| format!("无法锁定推送：{error}"))?;
        lock_exclusive(&file)?;
        Ok(Self { file })
    }

    fn unlock(&self) {
        let _ = unlock_exclusive(&self.file);
    }
}

#[cfg(unix)]
fn lock_exclusive(file: &File) -> Result<(), String> {
    use std::os::unix::io::AsRawFd;
    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;
    extern "C" {
        fn flock(fd: i32, op: i32) -> i32;
    }
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if rc == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.kind() == std::io::ErrorKind::WouldBlock {
        Err("正在推送中，请等这一次结束".to_string())
    } else {
        Err(format!("无法锁定推送：{error}"))
    }
}

#[cfg(unix)]
fn unlock_exclusive(file: &File) -> Result<(), String> {
    use std::os::unix::io::AsRawFd;
    const LOCK_UN: i32 = 8;
    extern "C" {
        fn flock(fd: i32, op: i32) -> i32;
    }
    if unsafe { flock(file.as_raw_fd(), LOCK_UN) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

#[cfg(windows)]
fn lock_exclusive(file: &File) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn LockFileEx(
            file: *mut core::ffi::c_void,
            flags: u32,
            reserved: u32,
            low: u32,
            high: u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }
    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: *mut core::ffi::c_void,
    }
    let mut overlapped = Overlapped {
        internal: 0,
        internal_high: 0,
        offset: 0,
        offset_high: 0,
        event: std::ptr::null_mut(),
    };
    let ok = unsafe {
        LockFileEx(
            file.as_raw_handle(),
            1 | 2,
            0,
            1,
            0,
            &mut overlapped as *mut Overlapped as *mut core::ffi::c_void,
        )
    };
    if ok != 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(33) {
        Err("正在推送中，请等这一次结束".to_string())
    } else {
        Err(format!("无法锁定推送：{error}"))
    }
}

#[cfg(windows)]
fn unlock_exclusive(file: &File) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn UnlockFileEx(
            file: *mut core::ffi::c_void,
            reserved: u32,
            low: u32,
            high: u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }
    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: *mut core::ffi::c_void,
    }
    let mut overlapped = Overlapped {
        internal: 0,
        internal_high: 0,
        offset: 0,
        offset_high: 0,
        event: std::ptr::null_mut(),
    };
    let ok = unsafe {
        UnlockFileEx(
            file.as_raw_handle(),
            0,
            1,
            0,
            &mut overlapped as *mut Overlapped as *mut core::ffi::c_void,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

fn read_session(
    env: &PushEnv<'_>,
    row: &ConversationSessionRow,
    device: &DeviceInfo,
    custom: Option<&regex::Regex>,
) -> Result<payload::BuiltSession, ReadError> {
    let staged = {
        let conn = env.conns.read().map_err(ReadError::Fatal)?;
        conversation::stage_push_session(&conn, row).map_err(ReadError::Skip)?
    };
    let source = conversation::finish_push_session(env.home, staged).map_err(ReadError::Skip)?;
    let built = payload::build_session(source, device, custom).map_err(ReadError::Fatal)?;
    if built.bytes > MAX_SESSION_BODY_BYTES {
        return Err(ReadError::Skip(format!(
            "这一场打包后 {} MiB，超过服务端单场 {} MiB 的上限",
            built.bytes / (1024 * 1024),
            MAX_SESSION_BODY_BYTES / (1024 * 1024)
        )));
    }
    Ok(built)
}

fn list_sessions(
    env: &PushEnv<'_>,
    range: &PushRange,
) -> Result<Vec<ConversationSessionRow>, String> {
    let conn = env.conns.read()?;
    conversation::list_push_sessions(&conn, &range.session_query())
}

fn build_usage(env: &PushEnv<'_>, range: &PushRange) -> Result<payload::BuiltUsage, String> {
    let records = {
        let conn = env.conns.read()?;
        usage::load_usage_in_range(&conn, range)?
    };
    Ok(payload::build_usage(&records, env.prices))
}

fn saved_redaction(env: &PushEnv<'_>) -> Result<Option<regex::Regex>, String> {
    redact::load_rule(&redact::config_beside_history(env.history))
}

/// 预览：数出会推什么，不联网。会把每场会话真的读一遍、打一遍码，好让数字与实际发送一致。
pub fn preview(env: &PushEnv<'_>, range: &PushRange) -> Result<PushPreviewDto, String> {
    let custom = saved_redaction(env)?;
    let config = store::load_config(&env.remote.config);
    let device = DeviceInfo {
        device_id: config.device_id,
        device_name: config.device_name,
    };
    let ledger = open_ledger(env);
    let mut dto = PushPreviewDto {
        sessions: 0,
        events: 0,
        unchanged_sessions: 0,
        usage_records: 0,
        usage_already_pushed: 0,
        usage_skipped_invalid_time: 0,
        estimated_bytes: 0,
        redactions: 0,
        skipped: Vec::new(),
        notice: ADMIN_NOTICE.to_string(),
    };
    for row in list_sessions(env, range)? {
        match read_session(env, &row, &device, custom.as_ref()) {
            Ok(built)
                if ledger.as_ref().is_some_and(|ledger| {
                    ledger.is_current(&row.source, &row.session_id, &built.content_fingerprint())
                }) =>
            {
                dto.unchanged_sessions += 1;
            }
            Ok(built) => {
                dto.sessions += 1;
                dto.events += built.event_count;
                dto.redactions += built.redactions;
                dto.estimated_bytes += built.bytes;
            }
            Err(ReadError::Skip(reason)) => dto.skipped.push(PushSessionIssue::new(&row, reason)),
            Err(ReadError::Fatal(error)) => return Err(error),
        }
    }
    let usage = build_usage(env, range)?;
    let (fresh, already_pushed) =
        split_pushed_usage(open_usage_ledger(env).as_ref(), usage.records, false);
    dto.usage_records = fresh.len() as u32;
    dto.usage_already_pushed = already_pushed;
    dto.usage_skipped_invalid_time = usage.skipped_invalid_time;
    dto.estimated_bytes += serde_json::to_vec(&fresh).map_or(0, |body| body.len() as u64);
    Ok(dto)
}

/// 真推。每场会话一个请求，失败的单独列出来；消耗记录按批发。结束时记一条本机历史。
pub fn run(
    env: &PushEnv<'_>,
    input: &PushRunInput,
    progress: &dyn Fn(PushProgress),
) -> Result<PushOutcome, String> {
    run_with(env, input, false, progress)
}

/// `automatic` 为真时才套用项目路径排除；打码、整场跳过和历史与手动推送同一套。
pub fn run_with(
    env: &PushEnv<'_>,
    input: &PushRunInput,
    automatic: bool,
    progress: &dyn Fn(PushProgress),
) -> Result<PushOutcome, String> {
    let custom = saved_redaction(env)?;
    let credentials = remote_server::push_credentials(env.remote, env.now)?;

    let mut rows = list_sessions(env, &input.range)?;
    if !input.only.is_empty() {
        rows.retain(|row| {
            input
                .only
                .iter()
                .any(|key| key.source == row.source && key.session_id == row.session_id)
        });
    }
    if automatic {
        rows.retain(|row| !auto::project_excluded(&row.project, &input.exclude_project_prefixes));
    }
    let total = rows.len() as u32;
    let mut ledger = open_ledger(env);
    let mut outcome = PushOutcome {
        sessions_succeeded: 0,
        sessions_unchanged: 0,
        failed: Vec::new(),
        skipped: Vec::new(),
        usage_inserted: 0,
        usage_duplicates: 0,
        usage_unchanged: 0,
        usage_skipped_invalid_time: 0,
        usage_error: None,
        login_required: false,
    };

    for (index, row) in rows.iter().enumerate() {
        progress(PushProgress {
            done: index as u32,
            total,
            title: row.title.clone(),
        });
        if outcome.login_required {
            outcome
                .failed
                .push(PushSessionIssue::new(row, client::TOKEN_REJECTED));
            continue;
        }
        match read_session(env, row, &credentials.device, custom.as_ref()) {
            Err(ReadError::Skip(reason)) => {
                outcome.skipped.push(PushSessionIssue::new(row, reason))
            }
            Err(ReadError::Fatal(error)) => {
                save_ledger(&ledger);
                return Err(error);
            }
            Ok(built) => {
                let fingerprint = built.content_fingerprint();
                let unchanged = !input.force
                    && ledger.as_ref().is_some_and(|ledger| {
                        ledger.is_current(&row.source, &row.session_id, &fingerprint)
                    });
                if unchanged {
                    outcome.sessions_unchanged += 1;
                } else if push_one(env, &credentials, row, &built, &mut outcome) {
                    if let Some(ledger) = ledger.as_mut() {
                        ledger.record(&row.source, &row.session_id, fingerprint);
                    }
                }
            }
        }
    }
    save_ledger(&ledger);
    progress(PushProgress {
        done: total,
        total,
        title: String::new(),
    });

    if input.include_usage && !outcome.login_required {
        push_usage(env, &credentials, input, automatic, &mut outcome)?;
    }

    // 历史是回看用的，写不进去不该把已经成功的推送报成失败。
    let _ = history::append(env.history, history_entry(env, input, &outcome, automatic));
    Ok(outcome)
}

/// 服务端不再认这次登录：清掉本机 token、标成需要重登，之后的请求都不用发了。
fn token_rejected(env: &PushEnv<'_>, outcome: &mut PushOutcome) {
    let _ = remote_server::mark_token_rejected(env.remote);
    outcome.login_required = true;
}

fn push_one(
    env: &PushEnv<'_>,
    credentials: &PushCredentials,
    row: &ConversationSessionRow,
    built: &payload::BuiltSession,
    outcome: &mut PushOutcome,
) -> bool {
    match client::push_session(&credentials.base_url, &credentials.token, &built.request) {
        Ok(_) => {
            outcome.sessions_succeeded += 1;
            true
        }
        Err(RemoteError::TokenRejected) => {
            token_rejected(env, outcome);
            outcome
                .failed
                .push(PushSessionIssue::new(row, client::TOKEN_REJECTED));
            false
        }
        Err(other) => {
            outcome
                .failed
                .push(PushSessionIssue::new(row, other.into_message()));
            false
        }
    }
}

/// 台账的范围：服务地址 + 账号 + 设备。没登录、读不到配置就没有台账，全部照常推。
fn ledger_scope(env: &PushEnv<'_>) -> Option<(String, String, String)> {
    let credentials = remote_server::push_credentials(env.remote, env.now).ok()?;
    let account = store::load_config(&env.remote.config).account;
    Some((credentials.base_url, account, credentials.device.device_id))
}

fn open_ledger(env: &PushEnv<'_>) -> Option<ledger::Ledger> {
    let (base_url, account, device_id) = ledger_scope(env)?;
    Some(ledger::Ledger::load(
        &ledger::path_beside(env.history),
        &base_url,
        &account,
        &device_id,
    ))
}

fn open_usage_ledger(env: &PushEnv<'_>) -> Option<ledger::UsageLedger> {
    let (base_url, account, device_id) = ledger_scope(env)?;
    Some(ledger::UsageLedger::load(
        &ledger::usage_path_beside(env.history),
        &base_url,
        &account,
        &device_id,
    ))
}

/// 台账写不进去不该把已经成功的推送报成失败，最坏是下次多推一遍。
fn save_ledger(ledger: &Option<ledger::Ledger>) {
    if let Some(ledger) = ledger {
        let _ = ledger.save();
    }
}

fn push_usage(
    env: &PushEnv<'_>,
    credentials: &PushCredentials,
    input: &PushRunInput,
    automatic: bool,
    outcome: &mut PushOutcome,
) -> Result<(), String> {
    let mut usage = build_usage(env, &input.range)?;
    if automatic {
        usage.records.retain(|record| {
            !auto::project_excluded(&record.project, &input.exclude_project_prefixes)
        });
    }
    outcome.usage_skipped_invalid_time = usage.skipped_invalid_time;
    let mut ledger = open_usage_ledger(env);
    let (fresh, already_pushed) = split_pushed_usage(ledger.as_ref(), usage.records, input.force);
    outcome.usage_unchanged = already_pushed;
    for batch in fresh.chunks(USAGE_BATCH) {
        let request = PushUsageRequest {
            protocol_version: PROTOCOL_VERSION,
            device: credentials.device.clone(),
            records: batch.to_vec(),
        };
        match client::push_usage(&credentials.base_url, &credentials.token, &request) {
            Ok(response) => {
                outcome.usage_inserted += response.inserted;
                outcome.usage_duplicates += response.duplicates;
                if let Some(ledger) = ledger.as_mut() {
                    ledger.record(batch.iter().map(|record| record.fingerprint.as_str()));
                }
            }
            Err(RemoteError::TokenRejected) => {
                token_rejected(env, outcome);
                outcome.usage_error = Some(client::TOKEN_REJECTED.to_string());
                break;
            }
            Err(other) => {
                outcome.usage_error = Some(other.into_message());
                break;
            }
        }
    }
    // 台账写不进去不该把已经成功的推送报成失败，最坏是下次多推一遍。
    if let Some(ledger) = &ledger {
        let _ = ledger.save();
    }
    Ok(())
}

/// 把本机台账里已推过的消耗记录分出去：返回（要发的，已推过的条数）。`force` 或没有台账时全发。
fn split_pushed_usage(
    ledger: Option<&ledger::UsageLedger>,
    records: Vec<UsageRecordPayload>,
    force: bool,
) -> (Vec<UsageRecordPayload>, u32) {
    let Some(ledger) = ledger.filter(|_| !force) else {
        return (records, 0);
    };
    let total = records.len();
    let fresh: Vec<_> = records
        .into_iter()
        .filter(|record| !ledger.contains(&record.fingerprint))
        .collect();
    let already_pushed = (total - fresh.len()) as u32;
    (fresh, already_pushed)
}

fn history_entry(
    env: &PushEnv<'_>,
    input: &PushRunInput,
    outcome: &PushOutcome,
    automatic: bool,
) -> PushHistoryEntry {
    PushHistoryEntry {
        at: env.now.to_rfc3339(),
        from: input.range.from.clone(),
        to: input.range.to.clone(),
        sources: input.range.sources.clone(),
        sessions_succeeded: outcome.sessions_succeeded,
        sessions_failed: outcome.failed.len() as u32,
        sessions_skipped: outcome.skipped.len() as u32,
        usage_inserted: outcome.usage_inserted,
        usage_duplicates: outcome.usage_duplicates,
        usage_failed: outcome.usage_error.is_some(),
        automatic,
    }
}

#[cfg(test)]
mod guard_tests {
    use super::RunGuard;

    #[test]
    fn a_second_acquire_of_the_same_ledger_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = dir.path().join("push_ledger.json");
        let first = RunGuard::acquire(&ledger).expect("第一次应锁上");
        assert!(ledger.with_extension("lock").is_file());
        let busy = match RunGuard::acquire(&ledger) {
            Ok(_guard) => panic!("第二次不应锁上"),
            Err(error) => error,
        };
        assert!(busy.contains("正在推送中"), "{busy}");
        drop(first);
        let third = RunGuard::acquire(&ledger).expect("放开后应能再锁");
        drop(third);
    }
}
