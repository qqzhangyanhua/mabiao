//! 可信摄取：发现、比指纹、解析、验证、落库、对账、同步预聚合。
//!
//! 各来源的扫描目录、发现规则、辅助指纹、解析与展示文案由适配器表提供。
//! 本模块只负责缓存命中、失败不覆盖、追加型日志截断检测（当前 adapter_version 下）、删除对账与预聚合同步。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::Connection;

use crate::adapters::usage_adapter;
use crate::conversation::ConversationIndexIssue;
use crate::cursor_session;
use crate::domain::{IngestIssue, IngestReport, Source, SourceDiagnostic, UsageIngestProgressDto};
use crate::ingest_schedule::IngestPriority;
use crate::ingest_usage_batch::{ingest_all_sources, ingest_source};
use crate::scan_paths::ScanEnv;
use crate::store;

const INTRA_SOURCE_CATALOG_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const INTRA_SOURCE_CATALOG_PROGRESS_BYTES: u64 = 2 * 1024 * 1024;

pub use crate::session_files::default_home;

/// 环境变量覆盖表：键为环境变量名，值为解析后的根目录列表。
/// 新代码与测试请优先直接构造 [`ScanEnv`] 快照。
pub(crate) type PathOverrides = BTreeMap<&'static str, Vec<PathBuf>>;

/// 设置页覆盖叠在环境变量上：同一来源以设置页为准，未填写的来源仍走环境变量。
#[cfg(test)]
pub(crate) fn merge_path_overrides(mut env: PathOverrides, file: PathOverrides) -> PathOverrides {
    for (key, paths) in file {
        env.insert(key, paths);
    }
    env
}

#[cfg(test)]
pub(crate) fn source_scan_dirs(home: &Path, source: Source) -> Vec<PathBuf> {
    ScanEnv::capture_for_home(home).usage_scan_dirs(source)
}

/// 每个来源实际要扫描的目录（可能不止一个），统一走 [`ScanEnv`] 的声明式路径解析。
#[cfg(test)]
pub(crate) fn source_scan_dirs_with(
    overrides: &PathOverrides,
    home: &Path,
    source: Source,
) -> Vec<PathBuf> {
    ScanEnv::from_overrides(home, overrides).usage_scan_dirs(source)
}

/// 用量阶段与对话目录阶段串行同步跑完，结果与一次完整摄取相同。
pub fn ingest_all(conn: &Connection, home: &Path) -> Result<IngestReport, String> {
    ingest_all_with_mode(conn, home, CatalogMode::Full)
}

/// 与 [`ingest_all`] 相同，但对话目录阶段按 `mode` 刷新。
pub fn ingest_all_with_mode(
    conn: &Connection,
    home: &Path,
    mode: CatalogMode,
) -> Result<IngestReport, String> {
    let env = ScanEnv::capture_for_home(home);
    ingest_all_with_env_timed(conn, &env, mode).map(|(report, _)| report)
}

pub fn ingest_all_with_env(conn: &Connection, env: &ScanEnv) -> Result<IngestReport, String> {
    ingest_all_with_env_timed(conn, env, CatalogMode::Full).map(|(report, _)| report)
}

/// 用量阶段各步耗时。
#[derive(Debug, Default, Clone)]
pub struct UsagePhaseTimings {
    pub remove_unknown_ms: u128,
    pub records_ms: u128,
    pub cursor_ms: u128,
    pub rollup_ms: u128,
    pub commit_ms: u128,
    pub total_ms: u128,
}

/// 对话目录阶段耗时：各来源的刷新与提交累加，外加收尾的一次正文倒排合并。
#[derive(Debug, Default, Clone)]
pub struct CatalogPhaseTimings {
    pub refresh_ms: u128,
    pub commit_ms: u128,
    pub fts_merge_ms: u128,
    pub total_ms: u128,
    /// 每个来源从拿到连接到提交结束的耗时，按处理顺序。
    pub per_source_ms: Vec<(Source, u128)>,
}

/// 本机性能探测用：与 [`ingest_all`] 同路径，分别回报两个阶段的耗时。
#[derive(Debug, Default, Clone)]
pub struct IngestPhaseTimings {
    pub usage: UsagePhaseTimings,
    pub catalog: CatalogPhaseTimings,
    pub total_ms: u128,
}

pub fn ingest_all_timed(
    conn: &Connection,
    home: &Path,
) -> Result<(IngestReport, IngestPhaseTimings), String> {
    let env = ScanEnv::capture_for_home(home);
    ingest_all_with_env_timed(conn, &env, CatalogMode::Full)
}

/// 用量阶段：清理未知来源、全部来源的消耗记录、Cursor 会话、预聚合，一个事务提交。
///
/// 不碰对话记录，所以报告里 `conversation_issues` 恒为空，`partial_success` 只看消耗记录。
pub fn ingest_usage(conn: &Connection, home: &Path) -> Result<IngestReport, String> {
    ingest_usage_timed(conn, home).map(|(report, _)| report)
}

#[cfg(test)]
pub(crate) fn ingest_usage_with_progress(
    conn: &Connection,
    home: &Path,
    on_progress: impl FnMut(UsageIngestProgressDto),
) -> Result<IngestReport, String> {
    ingest_usage_with_priority_and_progress(conn, home, IngestPriority::Foreground, on_progress)
}

pub(crate) fn ingest_usage_with_priority_and_progress(
    conn: &Connection,
    home: &Path,
    priority: IngestPriority,
    on_progress: impl FnMut(UsageIngestProgressDto),
) -> Result<IngestReport, String> {
    let env = ScanEnv::capture_for_home(home);
    ingest_usage_with_env_timed(conn, &env, priority, on_progress).map(|(report, _)| report)
}

pub fn ingest_usage_timed(
    conn: &Connection,
    home: &Path,
) -> Result<(IngestReport, UsagePhaseTimings), String> {
    let env = ScanEnv::capture_for_home(home);
    ingest_usage_with_env_timed(conn, &env, IngestPriority::Foreground, |_| {})
}

pub fn ingest_usage_with_env(conn: &Connection, env: &ScanEnv) -> Result<IngestReport, String> {
    ingest_usage_with_env_timed(conn, env, IngestPriority::Foreground, |_| {})
        .map(|(report, _)| report)
}

/// 单个纯文件来源从回收站恢复后的定向对账：先在单事务内重扫该来源消耗记录并同步预聚合
/// （ADR 0004 归档记录被原路径重新解析的结果直接替换，零双计），再在独立事务内刷新该来源对话目录。
pub(crate) fn reconcile_restored_source_with_env(
    conn: &Connection,
    env: &ScanEnv,
    source: Source,
) -> Result<IngestReport, String> {
    let mut report = IngestReport::default();
    {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        ingest_source(&tx, env, source, &mut report, IngestPriority::Foreground)?;
        report.partial_success = report.files_failed > 0 || !report.issues.is_empty();
        sync_rollup(&tx, &report)?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    if crate::conversation::CONVERSATION_SOURCES.contains(&source) {
        let mut issues = Vec::new();
        let mut timings = CatalogPhaseTimings::default();
        refresh_source_catalog_committed(
            conn,
            env,
            source,
            CatalogMode::Full,
            IngestPriority::Foreground.max_workers(),
            &mut |_, _| {},
            &mut issues,
            &mut timings,
        );
        merge_conversation_fts_after_commit(conn);
        report.conversation_issues = issues;
        report.partial_success = report.partial_success || !report.conversation_issues.is_empty();
    }
    Ok(report)
}

/// 供测试直接注入路径覆盖表。
#[cfg(test)]
pub(crate) fn ingest_usage_with_overrides(
    conn: &Connection,
    home: &Path,
    overrides: &PathOverrides,
) -> Result<IngestReport, String> {
    let env = ScanEnv::from_overrides(home, overrides);
    ingest_usage_with_env_timed(conn, &env, IngestPriority::Foreground, |_| {})
        .map(|(report, _)| report)
}

/// 对话目录阶段怎样对待需要整份解析的会话。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogMode {
    /// 整份解析时同时写事件与正文倒排。
    Full,
    /// 只保证会话行与会话文件清单是新的，事件重建交给事件补建。
    Deferred,
}

/// 对话目录阶段的进度。开始处理每个来源前回报一次（`done` 为已完成的来源数，
/// `source` 为即将处理的来源），全部结束后再回报一次 `finished = true`、`source = None`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogProgress {
    pub done: usize,
    pub total: usize,
    pub source: Option<Source>,
    pub finished: bool,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// 对话目录阶段：按 `CONVERSATION_SOURCES` 逐个来源刷新对话记录目录。
///
/// 每个来源单独 `acquire` 一次连接、开一个事务、刷新、提交，然后释放连接再处理下一个，
/// 这样别处等写锁最多等一个来源。某个来源失败只回滚它自己，记一条问题后继续。
/// 全部来源结束后做一次正文倒排小步合并（ADR 0024）。只有 `acquire` 失败才整体返回错误。
pub fn refresh_conversation_catalogs<C, A, P>(
    acquire: A,
    home: &Path,
    mode: CatalogMode,
    on_progress: P,
) -> Result<Vec<IngestIssue>, String>
where
    C: Deref<Target = Connection>,
    A: FnMut() -> Result<C, String>,
    P: FnMut(CatalogProgress),
{
    refresh_conversation_catalogs_with_priority(
        acquire,
        home,
        mode,
        IngestPriority::Background,
        on_progress,
    )
}

pub(crate) fn refresh_conversation_catalogs_with_priority<C, A, P>(
    acquire: A,
    home: &Path,
    mode: CatalogMode,
    priority: IngestPriority,
    on_progress: P,
) -> Result<Vec<IngestIssue>, String>
where
    C: Deref<Target = Connection>,
    A: FnMut() -> Result<C, String>,
    P: FnMut(CatalogProgress),
{
    let env = ScanEnv::capture_for_home(home);
    refresh_conversation_catalogs_timed(acquire, &env, mode, priority, on_progress)
        .map(|(issues, _)| issues)
}

pub fn refresh_conversation_catalogs_with_env<C, A, P>(
    acquire: A,
    env: &ScanEnv,
    mode: CatalogMode,
    on_progress: P,
) -> Result<Vec<IngestIssue>, String>
where
    C: Deref<Target = Connection>,
    A: FnMut() -> Result<C, String>,
    P: FnMut(CatalogProgress),
{
    refresh_conversation_catalogs_timed(acquire, env, mode, IngestPriority::Background, on_progress)
        .map(|(issues, _)| issues)
}

/// 供测试直接注入路径覆盖表。
#[cfg(test)]
pub(crate) fn refresh_conversation_catalogs_with_overrides<C, A, P>(
    acquire: A,
    home: &Path,
    overrides: &PathOverrides,
    mode: CatalogMode,
    on_progress: P,
) -> Result<Vec<IngestIssue>, String>
where
    C: Deref<Target = Connection>,
    A: FnMut() -> Result<C, String>,
    P: FnMut(CatalogProgress),
{
    let env = ScanEnv::from_overrides(home, overrides);
    refresh_conversation_catalogs_timed(
        acquire,
        &env,
        mode,
        IngestPriority::Foreground,
        on_progress,
    )
    .map(|(issues, _)| issues)
}

fn refresh_conversation_catalogs_timed<C, A, P>(
    mut acquire: A,
    env: &ScanEnv,
    mode: CatalogMode,
    priority: IngestPriority,
    mut on_progress: P,
) -> Result<(Vec<IngestIssue>, CatalogPhaseTimings), String>
where
    C: Deref<Target = Connection>,
    A: FnMut() -> Result<C, String>,
    P: FnMut(CatalogProgress),
{
    let total_started = Instant::now();
    let mut timings = CatalogPhaseTimings::default();
    let sources = crate::conversation::CONVERSATION_SOURCES;
    let total = sources.len();
    let max_workers = priority.max_workers();
    let mut bytes_total = {
        let conn = acquire()?;
        let snapshot = crate::conversation::load_catalog_fingerprint_snapshot(&conn)?;
        drop(conn);
        crate::conversation::estimate_pending_catalog_bytes(&snapshot, env)
    };
    let mut bytes_done = 0u64;
    let mut issues = Vec::new();
    for (done, &source) in sources.iter().enumerate() {
        on_progress(CatalogProgress {
            done,
            total,
            source: Some(source),
            finished: false,
            bytes_done,
            bytes_total,
        });
        let conn = acquire()?;
        let started = Instant::now();
        let mut last_emit = Instant::now();
        refresh_source_catalog_committed(
            &conn,
            env,
            source,
            mode,
            max_workers,
            &mut |delta, autocommit| {
                bytes_done = bytes_done.saturating_add(delta);
                if bytes_done > bytes_total {
                    bytes_total = bytes_done;
                }
                if autocommit
                    && (last_emit.elapsed() >= INTRA_SOURCE_CATALOG_PROGRESS_INTERVAL
                        || delta >= INTRA_SOURCE_CATALOG_PROGRESS_BYTES)
                {
                    last_emit = Instant::now();
                    on_progress(CatalogProgress {
                        done,
                        total,
                        source: Some(source),
                        finished: false,
                        bytes_done,
                        bytes_total,
                    });
                }
            },
            &mut issues,
            &mut timings,
        );
        drop(conn);
        timings
            .per_source_ms
            .push((source, started.elapsed().as_millis()));
    }

    let started = Instant::now();
    match acquire() {
        Ok(conn) => merge_conversation_fts_after_commit(&conn),
        Err(error) => eprintln!("对话正文索引小步合并取连接失败：{error}"),
    }
    timings.fts_merge_ms = started.elapsed().as_millis();

    on_progress(CatalogProgress {
        done: total,
        total,
        source: None,
        finished: true,
        bytes_done: bytes_total,
        bytes_total,
    });
    timings.total_ms = total_started.elapsed().as_millis();
    Ok((issues, timings))
}

/// 一个来源一个事务：刷新出错或提交失败都整体回滚，库里留的是上一次的目录。
/// 延后目录模式下（非整库快照来源），纯磁盘 LFF 并行解析先于写事务完成，
/// 解析期间既保持连接无活跃事务，也能按字节实时上报进度。
#[allow(clippy::too_many_arguments)]
fn refresh_source_catalog_committed(
    conn: &Connection,
    env: &ScanEnv,
    source: Source,
    mode: CatalogMode,
    max_workers: usize,
    on_bytes: &mut dyn FnMut(u64, bool),
    issues: &mut Vec<IngestIssue>,
    timings: &mut CatalogPhaseTimings,
) {
    let dirs = crate::conversation::catalog_roots_with_env(env, source);
    if mode == CatalogMode::Deferred {
        let outcome = crate::conversation::refresh_catalog_committed_with_workers(
            conn,
            source,
            &dirs,
            max_workers,
            on_bytes,
            &mut timings.refresh_ms,
            &mut timings.commit_ms,
        );
        match outcome {
            Ok(found) => issues.extend(catalog_issues(source, found)),
            Err(message) => issues.push(catalog_source_failure(source, &dirs, message)),
        }
        return;
    }

    let transaction = match conn.unchecked_transaction() {
        Ok(transaction) => transaction,
        Err(error) => {
            issues.push(catalog_source_failure(
                source,
                &dirs,
                format!("开启对话目录事务失败：{error}"),
            ));
            return;
        }
    };

    let started = Instant::now();
    let refreshed = refresh_catalog_with_mode(
        &transaction,
        source,
        &dirs,
        mode,
        max_workers,
        &mut |delta| on_bytes(delta, false),
    );
    timings.refresh_ms += started.elapsed().as_millis();
    let found = match refreshed {
        Ok(found) => found,
        Err(message) => {
            drop(transaction);
            issues.push(catalog_source_failure(source, &dirs, message));
            return;
        }
    };

    let started = Instant::now();
    let committed = transaction.commit();
    timings.commit_ms += started.elapsed().as_millis();
    match committed {
        Ok(()) => issues.extend(catalog_issues(source, found)),
        Err(error) => issues.push(catalog_source_failure(
            source,
            &dirs,
            format!("提交对话目录失败：{error}"),
        )),
    }
}

fn refresh_catalog_with_mode(
    conn: &Connection,
    source: Source,
    dirs: &[PathBuf],
    mode: CatalogMode,
    max_workers: usize,
    on_bytes_done: &mut dyn FnMut(u64),
) -> Result<Vec<ConversationIndexIssue>, String> {
    match mode {
        CatalogMode::Full => crate::conversation::refresh_with_workers(
            conn,
            source,
            dirs,
            max_workers,
            on_bytes_done,
        ),
        CatalogMode::Deferred => crate::conversation::refresh_catalog_with_workers(
            conn,
            source,
            dirs,
            max_workers,
            on_bytes_done,
        ),
    }
}

fn catalog_issues(
    source: Source,
    issues: Vec<ConversationIndexIssue>,
) -> impl Iterator<Item = IngestIssue> {
    issues.into_iter().map(move |issue| IngestIssue {
        source: source.as_str().to_string(),
        path: issue.path,
        message: issue.message,
        event_type: issue.event_type,
        line: issue.line,
    })
}

fn catalog_source_failure(source: Source, dirs: &[PathBuf], message: String) -> IngestIssue {
    IngestIssue {
        source: source.as_str().to_string(),
        path: dirs
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(", "),
        message,
        event_type: None,
        line: None,
    }
}

/// 与 ingest 使用同一套 cache fingerprint（主文件 metadata + sidecar）。
/// 新文件、fingerprint 变化、或缓存路径已从磁盘消失时视为 stale。
/// 同时覆盖 Cursor 会话 transcript 与代码量 sqlite，避免托盘心跳漏扫这两类输入。
pub fn scan_is_stale(conn: &Connection, home: &Path) -> Result<bool, String> {
    let cache = load_scan_cache(conn)?;
    scan_is_stale_from_cache(&cache, home)
}

/// 只读库快照。托盘心跳先在锁内取出，再松锁扫盘。
pub struct ScanCache {
    ingested: BTreeMap<String, store::IngestedFileCacheRow>,
    cursor_files: BTreeMap<String, (i64, i64)>,
    tracking_fingerprint: String,
}

pub fn load_scan_cache(conn: &Connection) -> Result<ScanCache, String> {
    let ingested = store::cached_ingested_files(conn)?
        .into_iter()
        .map(|row| (row.path.clone(), row))
        .collect();
    let cursor_files = store::cached_cursor_session_file_stats(conn)?
        .into_iter()
        .map(|(path, mtime, size)| (path, (mtime, size)))
        .collect();
    let tracking_fingerprint = store::cursor_tracking_fingerprint(conn)?;
    Ok(ScanCache {
        ingested,
        cursor_files,
        tracking_fingerprint,
    })
}

pub fn scan_is_stale_from_cache(cache: &ScanCache, home: &Path) -> Result<bool, String> {
    let env = ScanEnv::capture_for_home(home);
    scan_is_stale_with_env(cache, &env)
}

pub fn scan_is_stale_with_env(cache: &ScanCache, env: &ScanEnv) -> Result<bool, String> {
    let watched = list_watched_inputs(env)?;
    let seen: BTreeSet<String> = watched
        .iter()
        .map(|input| input.path.to_string_lossy().into_owned())
        .collect();
    if cache.ingested.len() != seen.len() || cache.ingested.keys().any(|path| !seen.contains(path))
    {
        return Ok(true);
    }
    for input in watched {
        let loc = input.path.to_string_lossy().to_string();
        let meta = match fs::metadata(&input.path) {
            Ok(meta) => meta,
            Err(_) => return Ok(true),
        };
        let key = cache_key_from_metadata(&meta, &input.extra_fingerprint);
        let Some(row) = cache.ingested.get(&loc) else {
            return Ok(true);
        };
        if row.mtime_ms != modified_millis(&meta)
            || row.size != meta.len() as i64
            || row.source != input.source.as_str()
            || row.fingerprint != key
            || !store::usage_adapter_version_is_current(input.source, row.adapter_version)
        {
            return Ok(true);
        }
    }
    cursor_session::scan_is_stale_with_env(&cache.cursor_files, &cache.tracking_fingerprint, env)
}

/// 供测试注入与摄取相同的路径覆盖表，避免心跳判定偷偷读进程环境变量。
#[cfg(test)]
pub(crate) fn scan_is_stale_with_overrides(
    cache: &ScanCache,
    home: &Path,
    overrides: &PathOverrides,
) -> Result<bool, String> {
    let env = ScanEnv::from_overrides(home, overrides);
    scan_is_stale_with_env(cache, &env)
}

/// 心跳枚举出的消耗记录源文件路径。测试用同一份覆盖或 [`ScanEnv`] 与 ingested_files 对照。
#[cfg(test)]
pub(crate) fn watched_usage_paths(
    home: &Path,
    overrides: &PathOverrides,
) -> Result<Vec<PathBuf>, String> {
    let env = ScanEnv::from_overrides(home, overrides);
    watched_usage_paths_with_env(&env)
}

#[cfg(test)]
pub(crate) fn watched_usage_paths_with_env(env: &ScanEnv) -> Result<Vec<PathBuf>, String> {
    Ok(list_watched_inputs(env)?
        .into_iter()
        .map(|input| input.path)
        .collect())
}

struct WatchedInput {
    source: Source,
    path: PathBuf,
    extra_fingerprint: String,
}

pub(crate) fn cache_key(path: &Path, extra_fingerprint: &str) -> String {
    format!(
        "{}|{extra_fingerprint}",
        crate::session_files::metadata_fingerprint(path)
    )
}

pub(crate) fn cache_key_from_metadata(meta: &fs::Metadata, extra_fingerprint: &str) -> String {
    format!(
        "{}|{extra_fingerprint}",
        crate::session_files::fingerprint_from_metadata(meta)
    )
}

fn list_watched_inputs(env: &ScanEnv) -> Result<Vec<WatchedInput>, String> {
    let mut files = Vec::new();
    for source in Source::ALL {
        let adapter = usage_adapter(source);
        let dirs = env.usage_scan_dirs(source);
        for path in (adapter.discover)(&dirs)? {
            let extra_fingerprint = (adapter.sidecar_fingerprint)(&path, &dirs);
            files.push(WatchedInput {
                source,
                path,
                extra_fingerprint,
            });
        }
    }
    Ok(files)
}

/// 供测试直接注入路径覆盖表，绕开真实进程环境变量（并行跑测试改真实环境变量不安全）。
#[cfg(test)]
pub(crate) fn ingest_all_with_overrides(
    conn: &Connection,
    home: &Path,
    overrides: &PathOverrides,
) -> Result<IngestReport, String> {
    let env = ScanEnv::from_overrides(home, overrides);
    ingest_all_with_env_timed(conn, &env, CatalogMode::Full).map(|(report, _)| report)
}

fn ingest_all_with_env_timed(
    conn: &Connection,
    env: &ScanEnv,
    mode: CatalogMode,
) -> Result<(IngestReport, IngestPhaseTimings), String> {
    let total_started = Instant::now();
    let (mut report, usage) =
        ingest_usage_with_env_timed(conn, env, IngestPriority::Foreground, |_| {})?;
    let (conversation_issues, catalog) = refresh_conversation_catalogs_timed(
        || Ok::<_, String>(conn),
        env,
        mode,
        IngestPriority::Foreground,
        |_| {},
    )?;
    report.conversation_issues = conversation_issues;
    report.partial_success = report.partial_success || !report.conversation_issues.is_empty();
    let timings = IngestPhaseTimings {
        usage,
        catalog,
        total_ms: total_started.elapsed().as_millis(),
    };
    Ok((report, timings))
}

fn ingest_usage_with_env_timed(
    conn: &Connection,
    env: &ScanEnv,
    priority: IngestPriority,
    mut on_progress: impl FnMut(UsageIngestProgressDto),
) -> Result<(IngestReport, UsagePhaseTimings), String> {
    let total_started = Instant::now();
    let mut timings = UsagePhaseTimings::default();
    let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;

    let started = Instant::now();
    let removed_unknown = store::remove_unknown_sources(&transaction)?;
    timings.remove_unknown_ms = started.elapsed().as_millis();

    let mut report = IngestReport::default();
    let started = Instant::now();
    let total = Source::ALL.len();
    let bytes_total =
        ingest_all_sources(&transaction, env, &mut report, priority, &mut on_progress)?;
    on_progress(UsageIngestProgressDto {
        source: None,
        done: total,
        total,
        bytes_done: bytes_total,
        bytes_total,
    });
    timings.records_ms = started.elapsed().as_millis();

    let started = Instant::now();
    cursor_session::ingest_with_env(&transaction, env, &mut report);
    timings.cursor_ms = started.elapsed().as_millis();

    report.records_removed += removed_unknown;
    // 清理未知来源是整表 DELETE，定位不到具体是哪几天，只能整张重来。罕见路径。
    report.rollup_full_rebuild = removed_unknown > 0;
    report.partial_success = report.files_failed > 0 || !report.issues.is_empty();

    let started = Instant::now();
    sync_rollup(&transaction, &report)?;
    timings.rollup_ms = started.elapsed().as_millis();

    let started = Instant::now();
    transaction.commit().map_err(|e| e.to_string())?;
    timings.commit_ms = started.elapsed().as_millis();
    timings.total_ms = total_started.elapsed().as_millis();
    Ok((report, timings))
}

/// 把预聚合表同步到本轮摄取的结果。
///
/// 放在提交前的同一个事务里：预聚合表和 `usage_records` 必须一起可见，
/// 中间态被查询读到就是错的数字。
///
/// 优先按天重算——一次摄取通常只动到最近一两天，而全量重建在 350 万行的库上要十几秒，
/// 那会把摄取拖成跟历史数据总量成正比。只有整源清理这种定位不到天的改动才整表重来。
/// 供测试直接驱动 `sync_rollup`，验证「补建未完成时不碰预聚合表」这条约束。
#[cfg(test)]
pub(crate) fn sync_rollup_for_tests(
    conn: &Connection,
    report: &IngestReport,
) -> Result<(), String> {
    sync_rollup(conn, report)
}

fn sync_rollup(conn: &Connection, report: &IngestReport) -> Result<(), String> {
    // 还没补建完就别碰：往空表里塞进这一两天，会让它「非空却残缺」。
    // 补建本身会整表重来，这轮的改动到时一并覆盖进去。
    if !store::rollup_is_ready(conn) {
        return Ok(());
    }
    if report.rollup_full_rebuild {
        store::rebuild_rollup(conn)?;
        return Ok(());
    }
    if report.touched_days.is_empty() {
        return Ok(());
    }
    store::rebuild_rollup_days(conn, &report.touched_days)
}

/// 路径文本用展示根；`detected` 用扫描根走适配器钩子，与摄取报告同一口径。
pub fn source_diagnostics(conn: &Connection, home: &Path) -> Result<Vec<SourceDiagnostic>, String> {
    let env = ScanEnv::capture_for_home(home);
    source_diagnostics_with_env(conn, &env)
}

#[cfg(test)]
pub(crate) fn source_diagnostics_with(
    conn: &Connection,
    home: &Path,
    overrides: &PathOverrides,
) -> Result<Vec<SourceDiagnostic>, String> {
    let env = ScanEnv::from_overrides(home, overrides);
    source_diagnostics_with_env(conn, &env)
}

pub fn source_diagnostics_with_env(
    conn: &Connection,
    env: &ScanEnv,
) -> Result<Vec<SourceDiagnostic>, String> {
    let all_stats = store::all_source_cache_stats(conn)?;
    Source::ALL
        .iter()
        .map(|source| {
            let adapter = usage_adapter(*source);
            let display_dirs = env.display_dirs(*source);
            let scan_dirs = env.usage_scan_dirs(*source);
            let (cached_files, record_count, total_tokens, archived_record_count) = all_stats
                .get(source.as_str())
                .copied()
                .unwrap_or((0, 0, 0, 0));
            Ok(SourceDiagnostic {
                source: source.as_str().to_string(),
                application: source.application_name().to_string(),
                detected: adapter.roots_detected(&scan_dirs),
                root_path: display_dirs
                    .iter()
                    .map(|dir| dir.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                cached_files,
                record_count,
                total_tokens,
                coverage: adapter.coverage.to_string(),
                archived_record_count,
            })
        })
        .collect()
}

pub fn rebuild_cache(
    conn: &Connection,
    home: &Path,
    source: Option<Source>,
) -> Result<IngestReport, String> {
    let env = ScanEnv::capture_for_home(home);
    rebuild_cache_with_env(conn, &env, source)
}

pub fn rebuild_cache_with_env(
    conn: &Connection,
    env: &ScanEnv,
    source: Option<Source>,
) -> Result<IngestReport, String> {
    let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut removed_unknown = 0;
    if let Some(selected) = source {
        store::invalidate_source(&transaction, selected)?;
    } else {
        removed_unknown = store::remove_unknown_sources(&transaction)?;
        for item in Source::ALL {
            store::invalidate_source(&transaction, item)?;
        }
    }

    let mut report = IngestReport {
        records_removed: removed_unknown,
        ..IngestReport::default()
    };
    if let Some(selected) = source {
        ingest_source(
            &transaction,
            env,
            selected,
            &mut report,
            IngestPriority::Foreground,
        )?;
        cursor_session::ingest_for_usage_source_with_env(
            &transaction,
            env,
            Some(selected),
            &mut report,
        );
        refresh_conversation_catalog(
            &transaction,
            env,
            std::slice::from_ref(&selected),
            &mut report,
        );
    } else {
        ingest_all_sources(
            &transaction,
            env,
            &mut report,
            IngestPriority::Foreground,
            &mut |_| {},
        )?;
        cursor_session::ingest_for_usage_source_with_env(&transaction, env, None, &mut report);
        refresh_conversation_catalog(
            &transaction,
            env,
            crate::conversation::CONVERSATION_SOURCES,
            &mut report,
        );
    }
    report.partial_success = report.files_failed > 0
        || !report.issues.is_empty()
        || !report.conversation_issues.is_empty();
    // 重建缓存必然动了记录，不走 sync_rollup 的「没变就跳过」判断。
    store::rebuild_rollup(&transaction)?;
    transaction.commit().map_err(|e| e.to_string())?;
    merge_conversation_fts_after_commit(conn);
    Ok(report)
}

/// 摄取已经提交，倒排合并失败只影响体积，不能让这轮摄取报错（ADR 0024）。
fn merge_conversation_fts_after_commit(conn: &Connection) {
    if let Err(error) = store::merge_conversation_fts_step(conn) {
        eprintln!("对话正文索引小步合并失败：{error}");
    }
}

fn refresh_conversation_catalog(
    conn: &Connection,
    env: &ScanEnv,
    sources: &[Source],
    report: &mut IngestReport,
) {
    let max_workers = IngestPriority::Foreground.max_workers();
    for &source in sources {
        if !crate::conversation::CONVERSATION_SOURCES.contains(&source) {
            continue;
        }
        let dirs = crate::conversation::catalog_roots_with_env(env, source);
        match refresh_catalog_with_mode(
            conn,
            source,
            &dirs,
            CatalogMode::Full,
            max_workers,
            &mut |_| {},
        ) {
            Ok(issues) => report
                .conversation_issues
                .extend(catalog_issues(source, issues)),
            Err(message) => report
                .conversation_issues
                .push(catalog_source_failure(source, &dirs, message)),
        }
    }
}

pub(crate) fn modified_millis(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn content_fingerprint(path: &Path) -> String {
    let Ok(bytes) = fs::read(path) else {
        return "missing".to_string();
    };
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in &bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{}:{hash:016x}", bytes.len())
}
