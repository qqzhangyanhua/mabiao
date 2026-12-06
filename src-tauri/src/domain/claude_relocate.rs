use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRelocatePreviewRequest {
    pub source_project_path: String,
    pub target_project_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_storage_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRelocatePreviewDto {
    pub source_project_path: String,
    pub target_project_path: String,
    pub source_storage_dir: String,
    pub target_storage_dir: String,
    pub affected_sessions: u32,
    pub file_count: u32,
    pub jsonl_file_count: u32,
    pub total_bytes: u64,
    pub usage_record_count: u64,
    pub archived_usage_record_count: u64,
    pub confirm_token: String,
    pub remote_server_configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_fingerprint_warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRelocateConfirmRequest {
    pub source_project_path: String,
    pub target_project_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_storage_dir: Option<String>,
    pub confirm_token: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRelocateTableCounts {
    pub ingested_files: u64,
    pub usage_records: u64,
    pub archived_usage_records: u64,
    pub conversation_sessions: u64,
    pub conversation_session_files: u64,
    pub conversation_files: u64,
    pub usage_rollup_rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRelocateResultDto {
    pub source_project_path: String,
    pub target_project_path: String,
    pub source_storage_dir: String,
    pub target_storage_dir: String,
    pub backup_dir: String,
    pub affected_sessions: u32,
    pub file_count: u32,
    pub total_bytes: u64,
    pub rewritten_jsonl_files: u32,
    pub rewritten_index_file: bool,
    pub table_counts: ClaudeRelocateTableCounts,
}
