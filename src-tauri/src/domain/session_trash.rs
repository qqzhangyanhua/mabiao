use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::user_files::{SessionTrashStatus, TrashedItemKind};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SessionTrashTargetRef {
    pub source: String,
    pub session_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionTrashSkipReason {
    ReadonlyDatabase,
    NoStandaloneFiles,
    UnsupportedSource,
    FileUnavailable,
    ActiveWrite,
    Locked,
    SharedFile,
    UntrustedPath,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashEligibility {
    pub source: String,
    pub session_id: String,
    pub eligible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<SessionTrashSkipReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashSkippedSummary {
    pub readonly_database: u32,
    pub no_standalone_files: u32,
    pub active_write: u32,
    pub locked: u32,
    pub file_unavailable: u32,
    pub shared_file: u32,
    pub other: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashCandidate {
    pub source: String,
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub total_tokens: i64,
    pub file_count: u32,
    pub total_bytes: u64,
    pub target_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashSkippedItem {
    pub source: String,
    pub session_id: String,
    pub title: String,
    pub reason: SessionTrashSkipReason,
    pub reason_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashSourceCount {
    pub source: String,
    pub count: u32,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashQuickSelectResult {
    pub max_tokens: i64,
    pub eligible: Vec<SessionTrashCandidate>,
    pub skipped: SessionTrashSkippedSummary,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashPreviewDto {
    pub eligible: Vec<SessionTrashCandidate>,
    pub skipped: Vec<SessionTrashSkippedItem>,
    pub by_source: Vec<SessionTrashSourceCount>,
    pub total_files: u32,
    pub total_bytes: u64,
    pub total_tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveSessionsToTrashResult {
    pub moved_count: u32,
    pub moved_files: u32,
    pub moved_bytes: u64,
    pub archived_usage_records: u64,
    pub entries: Vec<TrashedSessionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedSessionItemDto {
    pub original_path: String,
    pub kind: TrashedItemKind,
    pub byte_size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_mtime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedSessionDto {
    pub entry_id: String,
    pub source: String,
    pub session_id: String,
    pub trashed_at: String,
    pub status: SessionTrashStatus,
    pub planned_count: u32,
    pub total_bytes: u64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub project: String,
    pub original_paths: Vec<String>,
    pub items: Vec<TrashedSessionItemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashListDto {
    pub entries: Vec<TrashedSessionDto>,
    pub trash_root: String,
    pub pure_file_sources: Vec<String>,
    pub disabled_source_reasons: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreTrashedSessionResult {
    pub source: String,
    pub session_id: String,
    pub restored_paths: Vec<String>,
    pub records_written: u64,
}
