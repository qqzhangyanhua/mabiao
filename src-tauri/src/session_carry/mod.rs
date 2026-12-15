//! 跨 Agent 会话流转（Session Carry，#528 / ADR 0037）。
//!
//! V1 支持矩阵：
//! - 双向纯文件 JSONL 互转：`claude`、`codex`、`grok`、`pi`、`omp`；
//! - `opencode`：只读源转出，或检测到本机 `opencode` 可执行文件时经官方
//!   `opencode session import` CLI 委托导入（严禁直写 SQLite）；
//! - `qoder` / `qoder_cn`：只读源转出至目标池。

mod cache;
mod ir;
mod opencode;
mod writers;

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use chrono::Utc;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::conversation;
use crate::domain::{
    ConversationSessionRow, SessionCarryMode, SessionCarryPreviewDto, SessionCarryResultDto,
    SessionCarryStatsDto, SessionCarryTargetOptionDto, Source, TerminalPlatform,
};
use crate::scan_paths::ScanEnv;
use crate::terminal::{self, SessionResumeTarget};
use crate::user_files;

pub use cache::{CachedCarryOutcome, CarryCacheKey, SessionCarryCache};
pub use ir::{
    extract_transcript, truncate_tool_result, CarryEntry, CarryImage, CarryTranscript,
    MAX_TOOL_RESULT_BYTES, SYNTHETIC_MODEL_TAG,
};
pub use opencode::{
    parse_opencode_import_session_id, OpenCodeImportExecutor, SystemOpenCodeImportExecutor,
};
pub use writers::{plan_pure_file_carry, render_opencode_export_json};

/// V1 支持作为流转源的 8 个来源（只读）。
pub const READABLE_CARRY_SOURCES: &[Source] = &[
    Source::Claude,
    Source::Codex,
    Source::Grok,
    Source::Pi,
    Source::Omp,
    Source::Opencode,
    Source::Qoder,
    Source::QoderCn,
];

/// V1 目标池中的 6 个来源（5 纯文件 JSONL + OpenCode CLI 委托导入）。
pub const CARRY_TARGET_SOURCES: &[Source] = &[
    Source::Claude,
    Source::Codex,
    Source::Grok,
    Source::Pi,
    Source::Omp,
    Source::Opencode,
];

pub fn is_supported_carry_source(source: Source) -> bool {
    READABLE_CARRY_SOURCES.contains(&source)
}

pub fn is_supported_carry_target(target: Source) -> bool {
    CARRY_TARGET_SOURCES.contains(&target)
}

pub fn carry_mode_for_target(target: Source) -> Option<SessionCarryMode> {
    match target {
        Source::Claude | Source::Codex | Source::Grok | Source::Pi | Source::Omp => {
            Some(SessionCarryMode::PureFile)
        }
        Source::Opencode => Some(SessionCarryMode::OpencodeCli),
        _ => None,
    }
}

pub fn list_targets(source: Source) -> Result<Vec<SessionCarryTargetOptionDto>, String> {
    list_targets_with(source, &SystemOpenCodeImportExecutor)
}

pub fn list_targets_with(
    source: Source,
    opencode_executor: &dyn OpenCodeImportExecutor,
) -> Result<Vec<SessionCarryTargetOptionDto>, String> {
    if !is_supported_carry_source(source) {
        return Err(format!(
            "来源 {} 暂不支持跨工具会话流转",
            source.application_name()
        ));
    }

    let opencode_available = opencode_executor.find_opencode_binary().is_some();
    let mut targets = Vec::new();
    for &target in CARRY_TARGET_SOURCES {
        if target == source {
            continue;
        }
        let Some(mode) = carry_mode_for_target(target) else {
            continue;
        };
        let (available, unavailable_reason) = match mode {
            SessionCarryMode::PureFile => (true, None),
            SessionCarryMode::OpencodeCli => {
                if opencode_available {
                    (true, None)
                } else {
                    (
                        false,
                        Some(
                            "未在本机检测到 opencode 可执行文件，无法通过官方 CLI 委托导入"
                                .to_string(),
                        ),
                    )
                }
            }
        };
        targets.push(SessionCarryTargetOptionDto {
            target,
            available,
            mode,
            unavailable_reason,
        });
    }
    Ok(targets)
}

/// 从 SQLite 预取的源会话元数据与原始路径列表（允许调用方先释放读锁再执行文件/CLI IO）。
#[derive(Debug, Clone)]
pub struct PreparedCarrySource {
    pub source: Source,
    pub session: ConversationSessionRow,
    pub raw_paths: Vec<PathBuf>,
}

/// 在持有 SQLite 只读连接期间加载源会话元数据与源文件清单。
pub fn prepare_source_session(
    conn: &Connection,
    source: Source,
    session_id: &str,
) -> Result<PreparedCarrySource, String> {
    if !is_supported_carry_source(source) {
        return Err(format!(
            "来源 {} 暂不支持跨工具会话流转",
            source.application_name()
        ));
    }
    let session = conversation::load_session(conn, source.as_str(), session_id)?
        .ok_or_else(|| "未找到该对话记录".to_string())?;
    let mut raw_paths = conversation::load_session_files(conn, source.as_str(), session_id)?;
    let representative = PathBuf::from(&session.source_file);
    if raw_paths.is_empty() {
        raw_paths.push(representative);
    } else if !raw_paths.iter().any(|path| path == &representative) {
        return Err("会话索引的代表文件与来源清单不一致".to_string());
    }
    Ok(PreparedCarrySource {
        source,
        session,
        raw_paths,
    })
}

/// 只读预览跨工具会话流转：不落盘、不修改源会话、绝不调用外部 CLI。
pub fn preview_session_carry_with(
    conn: &Connection,
    scan_env: &ScanEnv,
    source: Source,
    session_id: &str,
    target: Source,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
) -> Result<SessionCarryPreviewDto, String> {
    let prepared = prepare_source_session(conn, source, session_id)?;
    preview_session_carry_prepared(&prepared, scan_env, target, cache, opencode_executor)
}

pub fn preview_session_carry_prepared(
    prepared: &PreparedCarrySource,
    scan_env: &ScanEnv,
    target: Source,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
) -> Result<SessionCarryPreviewDto, String> {
    let mode = validate_carry_pair(prepared.source, target, opencode_executor)?;
    let trusted_paths =
        verify_trusted_source_paths(scan_env, prepared.source, &prepared.raw_paths)?;
    let snapshot = capture_source_snapshot(prepared.source, &trusted_paths)?;
    let now = Utc::now().to_rfc3339();
    let transcript = load_transcript(prepared.source, &prepared.session, &trusted_paths, &now)?;

    let target_root = match mode {
        SessionCarryMode::PureFile => Some(
            primary_pure_file_target_root(scan_env, target)?
                .to_string_lossy()
                .into_owned(),
        ),
        SessionCarryMode::OpencodeCli => None,
    };

    let cache_key = CarryCacheKey::new(
        snapshot.entries.clone(),
        prepared.session.session_id.clone(),
        target,
    );
    let already_carried_session_id = cache.peek(&cache_key).map(|hit| hit.target_session_id);
    let warnings = build_preview_warnings(mode, &transcript.stats);

    Ok(SessionCarryPreviewDto {
        source: prepared.source,
        source_session_id: prepared.session.session_id.clone(),
        target,
        target_mode: mode,
        title: transcript.title,
        cwd: transcript.cwd,
        target_root,
        stats: transcript.stats,
        already_carried_session_id,
        source_fingerprint: snapshot.fingerprint,
        warnings,
    })
}

/// 执行跨工具会话流转（端到端：只读源提取 + 幂等防重单飞 + 写入前二次校验 + 受控原子创建/OpenCode CLI 导入）。
#[allow(clippy::too_many_arguments)]
pub fn execute_session_carry_with(
    conn: &Connection,
    scan_env: &ScanEnv,
    source: Source,
    session_id: &str,
    target: Source,
    expected_source_fingerprint: Option<&str>,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
    platform: TerminalPlatform,
) -> Result<SessionCarryResultDto, String> {
    let prepared = prepare_source_session(conn, source, session_id)?;
    execute_session_carry_prepared(
        &prepared,
        scan_env,
        target,
        expected_source_fingerprint,
        cache,
        opencode_executor,
        platform,
    )
}

pub fn execute_session_carry_prepared(
    prepared: &PreparedCarrySource,
    scan_env: &ScanEnv,
    target: Source,
    expected_source_fingerprint: Option<&str>,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
    platform: TerminalPlatform,
) -> Result<SessionCarryResultDto, String> {
    execute_session_carry_inner(
        prepared,
        scan_env,
        target,
        expected_source_fingerprint,
        cache,
        opencode_executor,
        platform,
        || {},
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_session_carry_with_pre_write_hook(
    prepared: &PreparedCarrySource,
    scan_env: &ScanEnv,
    target: Source,
    expected_source_fingerprint: Option<&str>,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
    platform: TerminalPlatform,
    before_write: impl FnOnce(),
) -> Result<SessionCarryResultDto, String> {
    execute_session_carry_inner(
        prepared,
        scan_env,
        target,
        expected_source_fingerprint,
        cache,
        opencode_executor,
        platform,
        before_write,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_session_carry_inner(
    prepared: &PreparedCarrySource,
    scan_env: &ScanEnv,
    target: Source,
    expected_source_fingerprint: Option<&str>,
    cache: &SessionCarryCache,
    opencode_executor: &dyn OpenCodeImportExecutor,
    platform: TerminalPlatform,
    before_write: impl FnOnce(),
) -> Result<SessionCarryResultDto, String> {
    let mode = validate_carry_pair(prepared.source, target, opencode_executor)?;
    let trusted_paths =
        verify_trusted_source_paths(scan_env, prepared.source, &prepared.raw_paths)?;
    let initial_snapshot = capture_source_snapshot(prepared.source, &trusted_paths)?;

    if let Some(expected) = expected_source_fingerprint
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if initial_snapshot.fingerprint != expected {
            return Err("源会话文件在预览后已变化，请重新预览后再流转".to_string());
        }
    }

    let cache_key = CarryCacheKey::new(
        initial_snapshot.entries.clone(),
        prepared.session.session_id.clone(),
        target,
    );

    let (outcome, cached) = cache.get_or_try_insert_with(cache_key, || {
        let now = Utc::now();
        let now_rfc3339 = now.to_rfc3339();
        let transcript = load_transcript(
            prepared.source,
            &prepared.session,
            &trusted_paths,
            &now_rfc3339,
        )?;

        match mode {
            SessionCarryMode::PureFile => {
                let target_root = primary_pure_file_target_root(scan_env, target)?;
                let new_session_id = new_uuid_v4()?;
                let plan =
                    plan_pure_file_carry(target, &target_root, &transcript, &new_session_id, now)?;

                // 写入前二次校验：确认源文件在读取与序列化期间未被修改或替换。
                before_write();
                verify_source_snapshot_unchanged(
                    scan_env,
                    prepared.source,
                    &prepared.raw_paths,
                    &initial_snapshot,
                )?;

                for file in &plan.files {
                    user_files::create_session_file(scan_env, target, &file.path, &file.bytes)?;
                }

                Ok(CachedCarryOutcome {
                    target_session_id: plan.target_session_id,
                    target_path: Some(plan.primary_path),
                    cwd: transcript.cwd,
                    stats: transcript.stats,
                })
            }
            SessionCarryMode::OpencodeCli => {
                let binary = opencode_executor.find_opencode_binary().ok_or_else(|| {
                    "未在本机检测到 opencode 可执行文件，无法通过官方 CLI 委托导入".to_string()
                })?;
                let candidate_id = format!("ses_carry_{}", new_uuid_v4()?.replace('-', ""));
                let json_bytes = render_opencode_export_json(&transcript, &candidate_id, now)?;

                // 写入前二次校验：确认源文件在调用外部导入命令前未被修改。
                before_write();
                verify_source_snapshot_unchanged(
                    scan_env,
                    prepared.source,
                    &prepared.raw_paths,
                    &initial_snapshot,
                )?;

                let mut temp = tempfile::Builder::new()
                    .prefix("mabiao-carry-opencode-")
                    .suffix(".json")
                    .tempfile()
                    .map_err(|error| format!("创建 OpenCode 临时导入文件失败：{error}"))?;
                temp.write_all(&json_bytes)
                    .and_then(|_| temp.flush())
                    .map_err(|error| format!("写入 OpenCode 临时导入文件失败：{error}"))?;
                // 先关闭句柄再传给子进程，避免 Windows 下的文件共享锁冲突；TempPath 离开作用域自动删除。
                let temp_path = temp.into_temp_path();

                let stdout = opencode_executor.run_import(&binary, &temp_path)?;
                let imported_id = parse_opencode_import_session_id(&stdout)?;

                Ok(CachedCarryOutcome {
                    target_session_id: imported_id,
                    target_path: None,
                    cwd: transcript.cwd,
                    stats: transcript.stats,
                })
            }
        }
    })?;

    let target_files: Vec<String> = outcome
        .target_path
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let resolved_resume = terminal::resolve_session_resume_with_env(
        scan_env,
        SessionResumeTarget {
            source: target,
            session_id: &outcome.target_session_id,
            cwd: (!outcome.cwd.is_empty()).then_some(outcome.cwd.as_str()),
            source_files: &target_files,
        },
        platform,
    );

    Ok(SessionCarryResultDto {
        source: prepared.source,
        source_session_id: prepared.session.session_id.clone(),
        target,
        target_mode: mode,
        target_session_id: outcome.target_session_id,
        target_path: outcome
            .target_path
            .map(|path| path.to_string_lossy().into_owned()),
        cwd: outcome.cwd,
        cached,
        resume: resolved_resume.dto,
        stats: outcome.stats,
    })
}

fn validate_carry_pair(
    source: Source,
    target: Source,
    opencode_executor: &dyn OpenCodeImportExecutor,
) -> Result<SessionCarryMode, String> {
    if !is_supported_carry_source(source) {
        return Err(format!(
            "来源 {} 暂不支持跨工具会话流转",
            source.application_name()
        ));
    }
    if source == target {
        return Err("源工具与目标工具相同，请选择其他目标工具".to_string());
    }
    let mode = carry_mode_for_target(target).ok_or_else(|| {
        format!(
            "目标 {} 暂不支持作为会话流转目标",
            target.application_name()
        )
    })?;
    if mode == SessionCarryMode::OpencodeCli && opencode_executor.find_opencode_binary().is_none() {
        return Err("未在本机检测到 opencode 可执行文件，无法通过官方 CLI 委托导入".to_string());
    }
    Ok(mode)
}

fn primary_pure_file_target_root(scan_env: &ScanEnv, target: Source) -> Result<PathBuf, String> {
    let roots = user_files::trusted_pure_file_session_roots(scan_env, target)?;
    roots
        .into_iter()
        .next()
        .ok_or_else(|| format!("未解析到 {} 的受信任会话根目录", target.application_name()))
}

fn verify_trusted_source_paths(
    scan_env: &ScanEnv,
    source: Source,
    raw_paths: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    if raw_paths.is_empty() {
        return Err("源会话缺少原始文件路径".to_string());
    }
    let trust_roots = scan_env.conversation_trust_roots(source);
    let mut verified = Vec::with_capacity(raw_paths.len());
    for path in raw_paths {
        if !path.exists() {
            return Err("原会话文件已不存在，无法执行流转".to_string());
        }
        conversation::trusted_path::ensure_trusted_path(path, &trust_roots)?;
        verified.push(path.clone());
    }
    Ok(verified)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceSnapshot {
    entries: Vec<(PathBuf, u64, i64)>,
    fingerprint: String,
}

fn capture_source_snapshot(source: Source, paths: &[PathBuf]) -> Result<SourceSnapshot, String> {
    let mut tracked: Vec<PathBuf> = Vec::with_capacity(paths.len() + 1);
    for path in paths {
        tracked.push(path.clone());
        if source == Source::Grok {
            if let Some(summary) = path.parent().map(|dir| dir.join("summary.json")) {
                if summary.is_file() {
                    tracked.push(summary);
                }
            }
        }
        if source == Source::Opencode && !crate::adapters::opencode::is_legacy_session(path) {
            let wal = crate::source_sqlite::sqlite_sidecar_path(path, "-wal");
            if wal.is_file() {
                tracked.push(wal);
            }
        }
    }

    let mut entries = Vec::with_capacity(tracked.len());
    for path in tracked {
        let canonical =
            dunce::canonicalize(&path).map_err(|error| format!("无法规范化源路径：{error}"))?;
        let meta =
            fs::metadata(&canonical).map_err(|error| format!("读取源文件状态失败：{error}"))?;
        let mtime_ns = conversation::trusted_path::modified_nanos(&meta);
        entries.push((canonical, meta.len(), mtime_ns));
    }
    entries.sort();
    entries.dedup();

    let mut hasher = Sha256::new();
    hasher.update(source.as_str().as_bytes());
    for (path, size, mtime_ns) in &entries {
        hasher.update(b"|");
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(b":");
        hasher.update(size.to_le_bytes());
        hasher.update(b":");
        hasher.update(mtime_ns.to_le_bytes());
    }
    let digest = hasher.finalize();
    let fingerprint = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    Ok(SourceSnapshot {
        entries,
        fingerprint,
    })
}

fn verify_source_snapshot_unchanged(
    scan_env: &ScanEnv,
    source: Source,
    raw_paths: &[PathBuf],
    expected: &SourceSnapshot,
) -> Result<(), String> {
    let trusted = verify_trusted_source_paths(scan_env, source, raw_paths)?;
    let latest = capture_source_snapshot(source, &trusted)?;
    if latest != *expected {
        return Err("写入前二次校验失败：源会话文件在流转期间发生了变化，已中止写入".to_string());
    }
    Ok(())
}

fn load_transcript(
    source: Source,
    session: &ConversationSessionRow,
    paths: &[PathBuf],
    fallback_now: &str,
) -> Result<CarryTranscript, String> {
    let parsed = conversation::parse_conversation_files(source, paths, &session.session_id, true)?;
    if parsed.session.session_id != session.session_id {
        return Err("原始文件中的会话 ID 与索引不一致".to_string());
    }
    extract_transcript(source, &parsed.session, &parsed.events, fallback_now)
}

fn build_preview_warnings(mode: SessionCarryMode, stats: &SessionCarryStatsDto) -> Vec<String> {
    let mut warnings = Vec::new();
    if stats.dropped_thinking_count > 0 {
        warnings.push(format!(
            "已按安全策略丢弃 {} 条思考块及厂商签名，不跨工具迁移。",
            stats.dropped_thinking_count
        ));
    }
    if stats.truncated_tool_results > 0 {
        warnings.push(format!(
            "有 {} 条超长工具输出已截断至 64 KiB 上限。",
            stats.truncated_tool_results
        ));
    }
    if mode == SessionCarryMode::OpencodeCli {
        warnings.push(
            "确认后将通过本机 opencode session import 官方命令导入，不直写 OpenCode 数据库。"
                .to_string(),
        );
    }
    warnings
}

fn new_uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "无法生成新会话 UUID".to_string())?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}
