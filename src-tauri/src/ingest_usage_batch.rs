//! 单来源消耗记录批量摄取：预规划（发现 + 元数据 + 缓存命中检查）、LFF 排序、
//! 受配额限制的纯磁盘并行解析、单事务确定性落库与归档对账。

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::adapters::{usage_adapter, UsageAdapter};
use crate::domain::{
    IngestIssue, IngestReport, Source, SourceIngestReport, UsageIngestProgressDto, UsageRecord,
};
use crate::ingest::{cache_key_from_metadata, modified_millis};
use crate::ingest_schedule::{run_parallel_lff, sort_lff, IngestPriority};
use crate::scan_paths::ScanEnv;
use crate::store;

const INTRA_SOURCE_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const INTRA_SOURCE_PROGRESS_BYTES: u64 = 2 * 1024 * 1024;

struct PendingUsageFile {
    path: PathBuf,
    root: PathBuf,
    loc: String,
    size: u64,
    mtime_ms: i64,
    cache_fingerprint: String,
    cached_adapter_version: Option<i64>,
}

struct PlannedUsageSource {
    source: Source,
    detected: bool,
    seen: BTreeSet<String>,
    files_seen: u64,
    files_skipped: u64,
    plan_failures: Vec<(String, String)>,
    pending: Vec<PendingUsageFile>,
    skip_reconcile: bool,
}

impl PlannedUsageSource {
    fn pending_bytes(&self) -> u64 {
        self.pending
            .iter()
            .fold(0u64, |sum, file| sum.saturating_add(file.size))
    }
}

pub(crate) fn ingest_all_sources(
    conn: &Connection,
    env: &ScanEnv,
    report: &mut IngestReport,
    priority: IngestPriority,
    on_progress: &mut impl FnMut(UsageIngestProgressDto),
) -> Result<u64, String> {
    let mut planned_sources = Vec::with_capacity(Source::ALL.len());
    for source in Source::ALL {
        let adapter = usage_adapter(source);
        let dirs = env.usage_scan_dirs(source);
        planned_sources.push(plan_usage_source(conn, adapter, &dirs)?);
    }
    let bytes_total = planned_sources
        .iter()
        .fold(0u64, |sum, item| sum.saturating_add(item.pending_bytes()));
    let total = Source::ALL.len();
    let max_workers = priority.max_workers();
    let mut bytes_done = 0u64;

    for (done, planned) in planned_sources.into_iter().enumerate() {
        let source = planned.source;
        let source_end_bytes = bytes_done.saturating_add(planned.pending_bytes());
        on_progress(UsageIngestProgressDto {
            source: Some(source.as_str()),
            done,
            total,
            bytes_done,
            bytes_total,
        });
        let mut last_emit = Instant::now();
        let adapter = usage_adapter(source);
        execute_planned_source(conn, adapter, planned, max_workers, report, |file_bytes| {
            bytes_done = bytes_done.saturating_add(file_bytes);
            if bytes_done < source_end_bytes
                && (last_emit.elapsed() >= INTRA_SOURCE_PROGRESS_INTERVAL
                    || file_bytes >= INTRA_SOURCE_PROGRESS_BYTES)
            {
                last_emit = Instant::now();
                on_progress(UsageIngestProgressDto {
                    source: Some(source.as_str()),
                    done,
                    total,
                    bytes_done,
                    bytes_total,
                });
            }
        })?;
    }
    Ok(bytes_total)
}

pub(crate) fn ingest_source(
    conn: &Connection,
    env: &ScanEnv,
    source: Source,
    report: &mut IngestReport,
    priority: IngestPriority,
) -> Result<(), String> {
    let adapter = usage_adapter(source);
    let dirs = env.usage_scan_dirs(source);
    let planned = plan_usage_source(conn, adapter, &dirs)?;
    execute_planned_source(
        conn,
        adapter,
        planned,
        priority.max_workers(),
        report,
        |_| {},
    )
}

fn plan_usage_source(
    conn: &Connection,
    adapter: &UsageAdapter,
    dirs: &[PathBuf],
) -> Result<PlannedUsageSource, String> {
    let cached_files = store::cached_ingested_files_for_source(conn, adapter.source)?;
    let mut planned = PlannedUsageSource {
        source: adapter.source,
        detected: adapter.roots_detected(dirs),
        seen: BTreeSet::new(),
        files_seen: 0,
        files_skipped: 0,
        plan_failures: Vec::new(),
        pending: Vec::new(),
        skip_reconcile: false,
    };

    for root in dirs {
        if let Some(prepare_dir) = adapter.prepare_dir {
            if let Err((path, error)) = prepare_dir(root) {
                planned
                    .plan_failures
                    .push((path.to_string_lossy().to_string(), error));
                continue;
            }
        }
        let discovered = match (adapter.discover)(std::slice::from_ref(root)) {
            Ok(paths) => paths,
            Err(error) if error.starts_with("扫描目录") => {
                let path = dirs
                    .iter()
                    .map(|dir| dir.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                planned.plan_failures.push((path, error));
                planned.skip_reconcile = true;
                break;
            }
            Err(error) => return Err(error),
        };
        for path in discovered {
            // 同一文件可能被多个扫描根命中（例如 Crush 的 registry + data_dir）。
            let loc = path.to_string_lossy().to_string();
            if !planned.seen.insert(loc.clone()) {
                continue;
            }
            if let Some(prepare_file) = adapter.prepare_file {
                if let Err((fail_path, error)) = prepare_file(&path) {
                    planned
                        .plan_failures
                        .push((fail_path.to_string_lossy().to_string(), error));
                    continue;
                }
            }
            planned.files_seen += 1;
            let meta = match fs::metadata(&path) {
                Ok(meta) => meta,
                Err(error) => {
                    planned.plan_failures.push((loc, error.to_string()));
                    continue;
                }
            };
            let size = meta.len();
            let mtime_ms = modified_millis(&meta);
            let fingerprint = (adapter.sidecar_fingerprint)(&path, dirs);
            let cache_fingerprint = cache_key_from_metadata(&meta, &fingerprint);
            let cached_row = cached_files.get(&loc);
            if cached_row.is_some_and(|row| {
                row.mtime_ms == mtime_ms
                    && row.size == size as i64
                    && row.fingerprint == cache_fingerprint
                    && store::usage_adapter_version_is_current(adapter.source, row.adapter_version)
            }) {
                planned.files_skipped += 1;
                continue;
            }
            planned.pending.push(PendingUsageFile {
                path,
                root: root.clone(),
                loc,
                size,
                mtime_ms,
                cache_fingerprint,
                cached_adapter_version: cached_row.map(|row| row.adapter_version),
            });
        }
    }

    sort_lff(
        &mut planned.pending,
        |file| file.size,
        |file| file.loc.as_str(),
    );
    Ok(planned)
}

fn execute_planned_source(
    conn: &Connection,
    adapter: &UsageAdapter,
    planned: PlannedUsageSource,
    max_workers: usize,
    report: &mut IngestReport,
    mut on_file_bytes: impl FnMut(u64),
) -> Result<(), String> {
    let source = planned.source;
    set_detected(report, source, planned.detected);
    if planned.files_seen > 0 {
        report.files_seen += planned.files_seen;
        increment(report, source, |source_report| {
            source_report.files_seen += planned.files_seen;
        });
    }
    if planned.files_skipped > 0 {
        report.files_skipped += planned.files_skipped;
        increment(report, source, |source_report| {
            source_report.files_skipped += planned.files_skipped;
        });
    }
    for (path, message) in &planned.plan_failures {
        record_failure(report, source, path, message);
    }

    let parse_fn = adapter.parse;
    let mut canonical_by_project = HashMap::<String, String>::new();
    run_parallel_lff(
        planned.pending,
        max_workers,
        |job| parse_fn(&job.path, &job.root),
        |job| on_file_bytes(job.size),
        |job, parsed| {
            commit_parsed_usage_file(
                conn,
                adapter,
                job,
                parsed,
                report,
                &mut canonical_by_project,
            )
        },
    )?;

    if !planned.skip_reconcile {
        reconcile_source(conn, source, &planned.seen, report)?;
    }
    Ok(())
}

/// 校验并落库单个已解析文件；纯磁盘解析已在调用前完成，这里只走单事务 SQLite 写入。
fn commit_parsed_usage_file(
    conn: &Connection,
    adapter: &UsageAdapter,
    job: &PendingUsageFile,
    parsed: Result<Vec<UsageRecord>, String>,
    report: &mut IngestReport,
    canonical_by_project: &mut HashMap<String, String>,
) -> Result<(), String> {
    let source = adapter.source;
    let loc = job.loc.as_str();
    let records = match parsed {
        Ok(records) => records,
        Err(error) => {
            if adapter.soft_parse_failure {
                record_soft_failure(report, source, loc, &error);
            } else {
                record_failure(report, source, loc, &error);
            }
            return Ok(());
        }
    };
    let previous_count = store::record_count_for_file(conn, loc)?;
    if previous_count > 0 {
        // 追加型日志条数下降通常是截断。只有旧缓存与当前解析规则不兼容时，
        // 才允许较少的记录覆盖，避免解析规则升级后永远写不进新版缓存。
        let cached_adapter_version = match job.cached_adapter_version {
            Some(version) => Some(version),
            None => store::cached_adapter_version(conn, loc)?,
        };
        if records.len() < previous_count as usize
            && adapter.append_log
            && cached_adapter_version
                .is_some_and(|version| store::usage_adapter_version_is_current(source, version))
        {
            record_failure(
                report,
                source,
                loc,
                &format!(
                    "解析记录从 {previous_count} 条降为 {} 条，已保留上次正确缓存",
                    records.len()
                ),
            );
            return Ok(());
        }
        // 必须在删除之前问：记录一删，就查不出它们原来落在哪几天了。
        let previous_days = store::days_for_file(conn, loc)?;
        report.touched_days.extend(previous_days);
        store::delete_records_for_file(conn, loc)?;
    }

    let written = store::insert_records_with_cache(conn, &records, canonical_by_project)?;
    store::mark_file(
        conn,
        loc,
        job.mtime_ms,
        job.size as i64,
        source,
        &job.cache_fingerprint,
    )?;
    // 直接从内存里的 records 收集本次涉及的天数（语义同 SQLite substr(occurred_at, 1, 10)），省掉写后再扫一次表。
    for record in &records {
        let occurred = record.occurred_at.as_str();
        if occurred.is_ascii() {
            let day = &occurred[..occurred.len().min(10)];
            if !report.touched_days.contains(day) {
                report.touched_days.insert(day.to_string());
            }
        } else {
            let day: String = occurred.chars().take(10).collect();
            report.touched_days.insert(day);
        }
    }
    report.records_written += written;
    report.files_parsed += 1;
    increment(report, source, |source_report| {
        source_report.records_written += written;
        source_report.files_parsed += 1;
    });
    Ok(())
}

fn reconcile_source(
    conn: &Connection,
    source: Source,
    seen: &BTreeSet<String>,
    report: &mut IngestReport,
) -> Result<(), String> {
    if source_report_mut(report, source).files_failed > 0 {
        return Ok(());
    }
    let archived = store::reconcile_source(conn, source, seen)?;
    report.records_archived += archived;
    increment(report, source, |source_report| {
        source_report.records_archived += archived
    });
    Ok(())
}

fn source_report_mut(report: &mut IngestReport, source: Source) -> &mut SourceIngestReport {
    report
        .sources
        .iter_mut()
        .find(|entry| entry.source == source.as_str())
        .expect("all sources are initialized")
}

fn increment(
    report: &mut IngestReport,
    source: Source,
    update: impl FnOnce(&mut SourceIngestReport),
) {
    update(source_report_mut(report, source));
}

fn set_detected(report: &mut IngestReport, source: Source, detected: bool) {
    source_report_mut(report, source).detected = detected;
}

fn record_failure(report: &mut IngestReport, source: Source, path: &str, message: &str) {
    report.files_failed += 1;
    report.partial_success = true;
    increment(report, source, |source_report| {
        source_report.files_failed += 1
    });
    push_issue(report, source, path, message);
}

/// 记诊断、标部分成功，但不抬 `files_failed`。归档对账仍按 ADR 0003 在
/// `files_failed == 0` 时继续；agy 单库中途失败走这条缝，避免整源对账停摆。
fn record_soft_failure(report: &mut IngestReport, source: Source, path: &str, message: &str) {
    report.partial_success = true;
    push_issue(report, source, path, message);
}

fn push_issue(report: &mut IngestReport, source: Source, path: &str, message: &str) {
    report.issues.push(IngestIssue {
        source: source.as_str().to_string(),
        path: path.to_string(),
        message: message.to_string(),
        event_type: None,
        line: None,
    });
}
