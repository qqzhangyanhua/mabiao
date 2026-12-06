use std::fs;
use std::path::Path;

use serde_json::Value;

use super::normalize::ParsedConversation;
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::session_files;

#[cfg(test)]
#[path = "opencode_test.rs"]
mod tests;

#[path = "opencode_json.rs"]
mod json_store;

#[path = "opencode_snapshot.rs"]
mod snapshot;

#[path = "opencode_project.rs"]
mod project;

#[derive(Debug)]
struct SessionRow {
    id: String,
    title: String,
    directory: String,
    parent_id: String,
    created_at: Option<i64>,
    updated_at: Option<i64>,
}

#[derive(Debug)]
struct MessageRow {
    id: String,
    session_id: String,
    created_at: Option<i64>,
    data: Option<Value>,
}

#[derive(Debug)]
struct PartRow {
    id: String,
    message_id: String,
    session_id: String,
    created_at: Option<i64>,
    data: Option<Value>,
}

struct DatabaseSnapshot {
    sessions: Vec<SessionRow>,
    messages: Vec<MessageRow>,
    parts: Vec<PartRow>,
    capabilities: Vec<String>,
    diagnostics: Vec<ConversationIndexIssue>,
}

pub(super) fn index(path: &Path) -> Result<ConversationIndexBatch, ConversationIndexIssue> {
    if crate::adapters::opencode::is_legacy_session(path) {
        return json_store::index(path);
    }
    let snapshot = snapshot::read_snapshot(path).map_err(|message| fatal_issue(path, message))?;
    let diagnostics = snapshot.diagnostics.clone();
    let conversations = project::project_snapshot(path, snapshot, None, false)
        .map_err(|message| fatal_issue(path, message))?;
    Ok(ConversationIndexBatch {
        conversations,
        diagnostics,
    })
}

pub(super) fn detail(
    path: &Path,
    session_id: &str,
    include_deferred_content: bool,
) -> Result<ParsedConversation, String> {
    if crate::adapters::opencode::is_legacy_session(path) {
        return json_store::detail(path, session_id, include_deferred_content);
    }
    let snapshot = snapshot::read_snapshot(path)?;
    project::project_snapshot(path, snapshot, Some(session_id), include_deferred_content)?
        .into_iter()
        .next()
        .ok_or_else(|| "OpenCode 数据库中未找到该会话".to_string())
}

pub(super) fn read_attachment_payload(
    path: &Path,
    session_id: &str,
    source_sequence: u32,
) -> Result<Value, String> {
    let snapshot = if crate::adapters::opencode::is_legacy_session(path) {
        json_store::read_snapshot(path)?
    } else {
        snapshot::read_snapshot(path)?
    };
    project::read_attachment_payload(snapshot, session_id, source_sequence)
}

/// 进修订号的 OpenCode 归一化代次。库没变时目录同步直接跳过，所以 OpenCode 的事件或会话
/// 归一化输出变了要改它，让已有缓存整份重解析一次；不必递增全来源共用的
/// `CONVERSATION_ADAPTER_VERSION`。
const INDEX_REVISION: &str = "opencode-index-1";

pub(super) fn source_revision(path: &Path) -> Result<String, String> {
    if crate::adapters::opencode::is_legacy_session(path) {
        fs::metadata(path).map_err(|error| format!("读取 OpenCode 会话文件元数据失败：{error}"))?;
        let main = session_files::metadata_fingerprint(path);
        let extra = crate::adapters::opencode::legacy_sidecar(path);
        return Ok(format!("{main}|{extra}|{INDEX_REVISION}"));
    }
    fs::metadata(path).map_err(|error| format!("读取 OpenCode 数据库元数据失败：{error}"))?;
    let main = session_files::metadata_fingerprint(path);
    let wal_path = crate::source_sqlite::sqlite_sidecar_path(path, "-wal");
    let wal = match fs::metadata(&wal_path) {
        Ok(_) => session_files::metadata_fingerprint(&wal_path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => "missing".to_string(),
        Err(error) => return Err(format!("读取 OpenCode WAL 元数据失败：{error}")),
    };
    serde_json::to_string(&(main, wal, INDEX_REVISION)).map_err(|error| error.to_string())
}

fn fatal_issue(path: &Path, message: String) -> ConversationIndexIssue {
    ConversationIndexIssue {
        path: path.to_string_lossy().to_string(),
        message,
        event_type: Some("opencode_schema".to_string()),
        line: None,
    }
}

fn diagnostic(path: &Path, message: &str, event_type: &str) -> ConversationIndexIssue {
    ConversationIndexIssue {
        path: path.to_string_lossy().to_string(),
        message: message.to_string(),
        event_type: Some(event_type.to_string()),
        line: None,
    }
}
