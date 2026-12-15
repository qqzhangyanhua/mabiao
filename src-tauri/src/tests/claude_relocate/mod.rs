//! Claude Code 项目会话目录迁移（#530 / ADR 0037）测试套件。
//!
//! 按测试接缝拆分为：
//! - `safety`：编码、确定性 SHA-256 确认 Token、安全拒绝守卫、符号链接与无永久删除静态守卫；
//! - `disk_ops`：字节级原件备份、`cwd`/`sessions-index.json` 改写、发布/回调失败回滚与远程指纹提示；
//! - `sqlite_rekey`：5 表 + `usage_rollup` 单事务改键、归档行保留、全量重扫/重建零双计与备份排除；
//! - `recovery_and_concurrency`：SQLite 事务失败双向回滚、linked git worktree `canonical_project` 重算与并发摄取串行化。

mod disk_ops;
mod recovery_and_concurrency;
mod safety;
mod sqlite_rekey;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::user_files;

pub(super) fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

pub(super) fn past_safe_now(path: &Path) -> SystemTime {
    let mtime = fs::metadata(path).unwrap().modified().unwrap();
    mtime + Duration::from_secs(user_files::ACTIVE_WRITE_WINDOW_SECS + 60)
}

pub(super) fn sample_claude_jsonl(session_id: &str, cwd: &str, body_mention: &str) -> String {
    format!(
        concat!(
            "{{\"type\":\"user\",\"sessionId\":\"{sid}\",\"timestamp\":\"2026-09-01T10:00:00Z\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"{body}\"}}}}\n",
            "{{\"type\":\"assistant\",\"sessionId\":\"{sid}\",\"timestamp\":\"2026-09-01T10:00:05Z\",\"costUSD\":0.015,\"message\":{{\"id\":\"msg-{sid}\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[{{\"type\":\"text\",\"text\":\"Done inspecting {body}\"}}],\"usage\":{{\"input_tokens\":100,\"output_tokens\":40,\"cache_read_input_tokens\":20,\"cache_creation_input_tokens\":10}}}}}}\n"
        ),
        sid = session_id,
        cwd = cwd,
        body = body_mention
    )
}
