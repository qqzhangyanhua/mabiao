//! OpenCode 目标的官方 CLI 委托导入（ADR 0037：严禁直写 `opencode.db`）。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::work_notes::{extra_bin_dirs, merge_search_dirs, which_in_dirs};

const OPENCODE_BINARY: &str = "opencode";
const OPENCODE_IMPORT_TIMEOUT: Duration = Duration::from_secs(30);
const OPENCODE_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// OpenCode 官方 CLI 探测与 `opencode session import <file>` 可注入执行器。
pub trait OpenCodeImportExecutor: Sync {
    /// 只读探测本机 `opencode` 可执行文件路径，不得在探测阶段 spawn 进程。
    fn find_opencode_binary(&self) -> Option<PathBuf>;

    /// 调用固定官方命令 `opencode session import <json_path>` 并返回 stdout。
    fn run_import(&self, program: &Path, json_path: &Path) -> Result<String, String>;
}

#[derive(Debug, Default)]
pub struct SystemOpenCodeImportExecutor;

impl OpenCodeImportExecutor for SystemOpenCodeImportExecutor {
    fn find_opencode_binary(&self) -> Option<PathBuf> {
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|raw| std::env::split_paths(&raw).collect())
            .unwrap_or_default();
        let search_dirs = merge_search_dirs(path_dirs, extra_bin_dirs());
        which_in_dirs(OPENCODE_BINARY, &search_dirs)
    }

    fn run_import(&self, program: &Path, json_path: &Path) -> Result<String, String> {
        let mut command = Command::new(program);
        command
            .args(["session", "import"])
            .arg(json_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|raw| std::env::split_paths(&raw).collect())
            .unwrap_or_default();
        if let Ok(joined) = std::env::join_paths(merge_search_dirs(path_dirs, extra_bin_dirs())) {
            command.env("PATH", joined);
        }

        let mut child = command
            .spawn()
            .map_err(|error| format!("启动 opencode session import 失败：{error}"))?;
        let mut stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| "无法读取 opencode session import 输出".to_string())?;
        let mut stderr_pipe = child
            .stderr
            .take()
            .ok_or_else(|| "无法读取 opencode session import 错误输出".to_string())?;

        let (out_tx, out_rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            let _ = out_tx.send(buf);
        });
        let (err_tx, err_rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = stderr_pipe.read_to_string(&mut buf);
            let _ = err_tx.send(buf);
        });

        let deadline = Instant::now() + OPENCODE_IMPORT_TIMEOUT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err("opencode session import 执行超时（30 秒）".to_string());
                    }
                    thread::sleep(OPENCODE_POLL_INTERVAL);
                }
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("等待 opencode session import 失败：{error}"));
                }
            }
        };

        let stdout = out_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_default();
        let stderr = err_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_default();
        if !status.success() {
            let detail = stderr.trim();
            let detail = if detail.is_empty() {
                stdout.trim()
            } else {
                detail
            };
            return Err(if detail.is_empty() {
                format!("opencode session import 返回非零退出码（{status}）")
            } else {
                format!("opencode session import 导入失败：{detail}")
            });
        }
        Ok(stdout)
    }
}

/// 从 `opencode session import` 标准输出提取并校验返回的新会话 ID。
pub fn parse_opencode_import_session_id(stdout: &str) -> Result<String, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("opencode session import 未返回会话 ID".to_string());
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        for pointer in ["/id", "/sessionId", "/session_id", "/info/id"] {
            if let Some(id) = value.pointer(pointer).and_then(Value::as_str) {
                return validate_opencode_session_id(id);
            }
        }
    }

    for line in trimmed.lines().rev() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((_, rest)) = line.split_once(':') {
            let candidate = rest
                .trim()
                .trim_matches(|ch| matches!(ch, '"' | '\'' | '`'));
            if let Some(token) = candidate.split_whitespace().next() {
                if validate_opencode_session_id(token).is_ok()
                    && (line.to_ascii_lowercase().contains("session")
                        || line.to_ascii_lowercase().contains("imported"))
                {
                    return validate_opencode_session_id(token);
                }
            }
        }
    }

    // 单 token 直接返回场景（如 `ses_abc123`）
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() == 1 {
        return validate_opencode_session_id(tokens[0]);
    }
    if let Some(found) = tokens
        .iter()
        .rev()
        .find(|token| token.starts_with("ses_") && validate_opencode_session_id(token).is_ok())
    {
        return validate_opencode_session_id(found);
    }

    Err(format!(
        "无法从 opencode session import 输出解析合法会话 ID：{trimmed}"
    ))
}

fn validate_opencode_session_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err("OpenCode 返回的会话 ID 长度无效".to_string());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(format!("OpenCode 返回的会话 ID 包含非法字符：{trimmed}"));
    }
    if trimmed.starts_with('.') || trimmed.contains("..") {
        return Err(format!("OpenCode 返回的会话 ID 格式不合法：{trimmed}"));
    }
    Ok(trimmed.to_string())
}
