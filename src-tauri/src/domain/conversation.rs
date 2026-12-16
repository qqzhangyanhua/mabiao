use serde::{Deserialize, Serialize};

use super::cursor::CursorSessionDetailDto;
use super::price::CostSource;
use super::usage::{call_latency_metrics, Source, UsageRecord};

/// 与 Topbar 共用时间 / 模型 / provider / 项目；来源仍与用量筛选隔离。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConversationQuery {
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub providers: Vec<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub tool_names: Vec<String>,
    #[serde(default)]
    pub tool_failed: bool,
    /// `ended_at` | `tokens` | `cost` | `ttft` | `speed`。缺省保持结束时间倒序。
    #[serde(default)]
    pub sort_by: Option<String>,
    /// `asc` | `desc`。缺省倒序。空值始终排在有效值之后。
    #[serde(default)]
    pub sort_dir: Option<String>,
    /// `with_cache` | `without_cache`。只在按 Token 排序时改变分页顺序。
    #[serde(default)]
    pub token_basis: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationMatchField {
    Title,
    Body,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConversationSessionRow {
    pub source: String,
    pub session_id: String,
    pub title: String,
    pub project: String,
    /// 规范主仓库路径。空串表示与 `project` 相同。目录筛选用它，恢复命令仍用 `project`。
    #[serde(default)]
    pub canonical_project: String,
    pub model: String,
    pub started_at: String,
    pub ended_at: String,
    pub source_file: String,
    pub source_files: Vec<String>,
    pub capabilities: Vec<String>,
    pub support_status: String,
    pub file_available: bool,
    /// 用量侧按 `(source, session_id)` 聚合；无消耗记录时为 0。
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub non_cache_tokens: i64,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub unpriced: bool,
    #[serde(flatten)]
    pub timing: super::usage::SessionLatencyMetrics,
    /// 事件索引已发布当前适配器版本的代次。目录搜索在 false 时只保证标题可搜。
    #[serde(default)]
    pub event_index_ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_field: Option<ConversationMatchField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_sequence: Option<u32>,
    /// 由工作纪要引擎写回的自造会话。只作展示与后续纪要输入剔除，不从 token KPI 扣除。
    #[serde(default)]
    pub generated_by_work_notes: bool,
    /// 工作纪要 map 阶段为该会话写下的一句话摘要。只挂当前指纹仍匹配的缓存。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub work_notes_summaries: Vec<WorkNotesSessionSummary>,
    /// 从这场会话分叉出去、仍单列在目录里的分支数（纯前缀副本已折叠，不算）。
    #[serde(default)]
    pub branch_count: u32,
    /// 由这场会话派出、仍在库里的 subagent 数。
    #[serde(default)]
    pub subagent_count: u32,
}

/// 某次纪要引擎给单会话写出的摘要。同一会话可有多引擎/多模型各一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkNotesSessionSummary {
    pub engine: String,
    pub model: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationPage {
    pub rows: Vec<ConversationSessionRow>,
    pub total: u32,
}

/// 对话目录导出只带目录元数据，不含正文、源文件路径或事件片段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationCatalogExportRow {
    pub source: String,
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub model: String,
    pub started_at: String,
    pub ended_at: String,
    pub total_tokens: i64,
    pub cost: Option<f64>,
    pub unpriced: bool,
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
}

impl From<ConversationSessionRow> for ConversationCatalogExportRow {
    fn from(row: ConversationSessionRow) -> Self {
        Self {
            source: row.source,
            session_id: row.session_id,
            title: row.title,
            project: row.project,
            model: row.model,
            started_at: row.started_at,
            ended_at: row.ended_at,
            total_tokens: row.total_tokens,
            cost: row.cost,
            unpriced: row.unpriced,
            ttft_ms: row.timing.ttft_ms,
            tokens_per_second: row.timing.tokens_per_second,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationUsageRow {
    pub occurred_at: String,
    pub source: Source,
    pub model: String,
    pub provider: String,
    pub project: String,
    pub session_id: String,
    pub source_file: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    #[serde(default)]
    pub cache_creation_1h_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub native_cost: Option<f64>,
    pub ttft_ms: Option<i64>,
    pub tokens_per_second: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_absent_reason: Option<super::SpeedAbsentReason>,
    pub cost: Option<f64>,
    pub unpriced: bool,
    pub cost_source: CostSource,
    pub service_tier: String,
    pub speed_tier_unmet: bool,
}

impl From<UsageRecord> for ConversationUsageRow {
    fn from(record: UsageRecord) -> Self {
        let metrics = call_latency_metrics(
            Some(record.source),
            record.ttft_ms,
            record.decode_ms,
            record.output_tokens,
            record.reasoning_tokens,
        );
        Self {
            occurred_at: record.occurred_at,
            source: record.source,
            model: record.model,
            provider: record.provider,
            project: record.project,
            session_id: record.session_id,
            source_file: record.source_file,
            input_tokens: record.input_tokens,
            output_tokens: record.output_tokens,
            cache_read_tokens: record.cache_read_tokens,
            cache_creation_tokens: record.cache_creation_tokens,
            cache_creation_1h_tokens: record.cache_creation_1h_tokens,
            reasoning_tokens: record.reasoning_tokens,
            total_tokens: record.total_tokens,
            native_cost: record.native_cost,
            ttft_ms: metrics.ttft_ms,
            tokens_per_second: metrics.tokens_per_second,
            speed_absent_reason: metrics.speed_absent_reason,
            cost: None,
            unpriced: true,
            cost_source: CostSource::None,
            service_tier: record.service_tier,
            speed_tier_unmet: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationUsagePage {
    pub rows: Vec<ConversationUsageRow>,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationMessage {
    pub role: String,
    pub occurred_at: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationEventKind {
    Message,
    Plan,
    ToolCall,
    ToolResult,
    ModelChange,
    Error,
    SystemStatus,
    Unadapted,
}

impl ConversationEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Plan => "plan",
            Self::ToolCall => "tool_call",
            Self::ToolResult => "tool_result",
            Self::ModelChange => "model_change",
            Self::Error => "error",
            Self::SystemStatus => "system_status",
            Self::Unadapted => "unadapted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationEventActor {
    User,
    Assistant,
    Tool,
}

impl ConversationEventActor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationEventCapabilityStatus {
    Complete,
    MissingTimestamp,
    Unadapted,
    UnadaptedMissingTimestamp,
}

impl ConversationEventCapabilityStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::MissingTimestamp => "missing_timestamp",
            Self::Unadapted => "unadapted",
            Self::UnadaptedMissingTimestamp => "unadapted_missing_timestamp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationEventContentStatus {
    Complete,
    Deferred,
}

impl ConversationEventContentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Deferred => "deferred",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationAttachmentKind {
    Image,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationAttachmentStatus {
    Available,
    Missing,
    Embedded,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationAttachment {
    pub id: String,
    pub kind: ConversationAttachmentKind,
    pub name: String,
    pub original_path: String,
    pub media_type: String,
    pub size_bytes: Option<u64>,
    pub status: ConversationAttachmentStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationEvent {
    pub event_id: String,
    pub sequence: u32,
    pub source_file: String,
    pub source_sequence: u32,
    pub kind: ConversationEventKind,
    pub occurred_at: Option<String>,
    pub actor: Option<ConversationEventActor>,
    pub name: Option<String>,
    pub text: Option<String>,
    pub details: serde_json::Value,
    pub attachments: Vec<ConversationAttachment>,
    pub capability_status: ConversationEventCapabilityStatus,
    pub content_status: ConversationEventContentStatus,
    /// 用户侧输入不是人敲的时标明来由（`meta`、`system_reminder`、`task_notification`、
    /// `command_output`），只凭事件本身的证据；人写的提示为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_origin: Option<String>,
}

impl ConversationEvent {
    /// 是否属于人类提问轮次：用户消息且未标非人工来源（复用 #514 `prompt_origin`）。
    pub fn is_human_turn(&self) -> bool {
        self.kind == ConversationEventKind::Message
            && !matches!(
                self.actor,
                Some(ConversationEventActor::Assistant | ConversationEventActor::Tool)
            )
            && self
                .prompt_origin
                .as_deref()
                .is_none_or(|origin| origin.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationEventContentDto {
    pub event_id: String,
    pub text: Option<String>,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationAttachmentContentDto {
    pub attachment: ConversationAttachment,
    pub data_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationExportFormat {
    Markdown,
    MarkdownMessages,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationExportDto {
    pub default_name: String,
    pub content: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationAgentLinkStatus {
    Linked,
    MissingSource,
    Unresolved,
    Conflict,
    Cycle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationAgentCapabilityStatus {
    Complete,
    Partial,
    Unavailable,
}

/// 两场会话为什么连在一起：派出的 subagent，或同一段历史分叉出的分支（branch）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationAgentLinkKind {
    #[default]
    Subagent,
    Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationAgentLink {
    pub relationship_id: String,
    /// 老版本序列化的关系没有这个字段，一律按 subagent 读。
    #[serde(default)]
    pub kind: ConversationAgentLinkKind,
    pub session_id: Option<String>,
    pub launch_event_id: Option<String>,
    pub status: ConversationAgentLinkStatus,
    pub session: Option<ConversationSessionRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationAgentRelations {
    pub capability_status: ConversationAgentCapabilityStatus,
    pub parent: Option<ConversationAgentLink>,
    pub children: Vec<ConversationAgentLink>,
    /// 当前会话是纯前缀副本时，它折进去的那场会话（目录只列那一条）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded_into: Option<ConversationSessionRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConversationEventAnchor {
    First,
    Last,
    Before {
        sequence: u32,
    },
    After {
        sequence: u32,
    },
    /// 从该序号起向后取一页，用于正文搜索命中后落到第一条匹配事件。
    Around {
        sequence: u32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationEventCategory {
    #[default]
    All,
    User,
    Assistant,
    Tool,
    Error,
}

impl ConversationEventCategory {
    pub fn matches(self, event: &ConversationEvent) -> bool {
        match self {
            Self::All => true,
            Self::User => {
                event.kind == ConversationEventKind::Message
                    && !matches!(
                        event.actor,
                        Some(ConversationEventActor::Assistant | ConversationEventActor::Tool)
                    )
            }
            Self::Assistant => {
                (event.kind == ConversationEventKind::Message
                    && event.actor == Some(ConversationEventActor::Assistant))
                    || event.kind == ConversationEventKind::Plan
            }
            Self::Tool => matches!(
                event.kind,
                ConversationEventKind::ToolCall | ConversationEventKind::ToolResult
            ),
            Self::Error => event.kind == ConversationEventKind::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationEventSearchHit {
    pub event_id: String,
    pub sequence: u32,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationEventPage {
    pub events: Vec<ConversationEvent>,
    pub has_more_before: bool,
    pub has_more_after: bool,
    #[serde(default)]
    pub total_count: u32,
}

/// 整份解析结果，供测试与分页回退对照。不是 Tauri 详情 DTO。
#[derive(Debug, Clone, PartialEq)]
pub struct ConversationParsedDetail {
    pub revision: String,
    pub session: ConversationSessionRow,
    pub events: Vec<ConversationEvent>,
    pub agent_relations: ConversationAgentRelations,
    pub cursor_behavior: Option<CursorSessionDetailDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationTurnAnchor {
    pub event_id: String,
    pub sequence: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationDetailDto {
    pub raw_export_unavailable: Option<String>,
    pub revision: String,
    pub session: ConversationSessionRow,
    pub event_count: u32,
    pub usage_record_count: u32,
    pub agent_relations: ConversationAgentRelations,
    /// Cursor 本机行为聚合；非 Cursor 或对不上 `cursor_sessions` 时为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_behavior: Option<CursorSessionDetailDto>,
    /// 会话上下文清单。Cursor、Grok、Claude Code、Codex、OpenCode 共用同一形状。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_manifest: Option<ConversationContextManifest>,
    /// 整场会话的人类提问轮次锚点（按 sequence 升序，排除非人类提示与工具结果影子消息）。
    #[serde(default)]
    pub turn_anchors: Vec<ConversationTurnAnchor>,
    /// 统一解析后的恢复命令与 Codex 供应商状态，保持复制与一键终端打开参数一致。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<super::terminal::SessionResumeDto>,
}

/// 证据层级。`injected` 层可表述为已注入；`on_disk_possible` 不得。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationContextLayer {
    Injected,
    Observed,
    OnDiskPossible,
}

impl ConversationContextLayer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Injected => "injected",
            Self::Observed => "observed",
            Self::OnDiskPossible => "on_disk_possible",
        }
    }
}

/// 条目何时进入上下文。取代抽象置信度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationContextLoadMode {
    Always,
    OnMatch,
    OnDemand,
    Manual,
    Observed,
}

impl ConversationContextLoadMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::OnMatch => "on_match",
            Self::OnDemand => "on_demand",
            Self::Manual => "manual",
            Self::Observed => "observed",
        }
    }
}

/// MCP 连接结论。仅 MCP 条目使用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationContextInjectionStatus {
    Connected,
    Failed,
    AuthRequired,
    Disabled,
}

impl ConversationContextInjectionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Failed => "failed",
            Self::AuthRequired => "auth_required",
            Self::Disabled => "disabled",
        }
    }
}

/// 清单条目种类。Cursor / Grok 共用，避免下一票另造一套。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationContextKind {
    Tool,
    SystemStatus,
    Error,
    Skill,
    Instruction,
    Rule,
    McpServer,
}

impl ConversationContextKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::SystemStatus => "system_status",
            Self::Error => "error",
            Self::Skill => "skill",
            Self::Instruction => "instruction",
            Self::Rule => "rule",
            Self::McpServer => "mcp_server",
        }
    }
}

/// 一条上下文痕迹。`id` 是稳定键；磁盘项另带 `path`。
/// 体积以 `char_count` 为权威值；token 只在展示层换算。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationContextItem {
    pub layer: ConversationContextLayer,
    pub kind: ConversationContextKind,
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_mode: Option<ConversationContextLoadMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injection_status: Option<ConversationContextInjectionStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_count: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_noise: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_unused_install: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Value>,
}

/// 三层证据的扁平清单，供对话详情复用。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationContextManifest {
    pub items: Vec<ConversationContextItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injected_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_disk_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_init_summary: Option<String>,
    /// Cursor 无注入快照时为 false，界面不得装成已注入。
    #[serde(default = "default_true")]
    pub has_injected_snapshot: bool,
    /// 源快照已不在，条目来自摄取时写入的度量缓存。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub metrics_from_cache: bool,
    /// Cursor 本机拿不到逐轮实测 token，体积只是估算。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub volume_is_estimate: bool,
    /// `requestContextCompleteness` 含 false 时点名；全 true 或缺失则不下发。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completeness_note: Option<String>,
    /// skill / MCP 工具 / 子代理第一次被调用的那一轮。不进事件表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first_uses: Vec<ConversationContextFirstUse>,
}

/// 消息流里的单行「本轮引入 X」。`item_*` 指向顶部总账对应条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationContextFirstUse {
    pub event_id: String,
    pub sequence: u32,
    pub item_id: String,
    pub item_kind: ConversationContextKind,
    pub item_layer: ConversationContextLayer,
    pub label: String,
}

/// 按需读取的注入快照正文。不进详情 DTO、不进缓存、不进备份。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationContextItemContentDto {
    pub item_id: String,
    pub content: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationDetailStateDto {
    pub revision: String,
    pub changed: bool,
    pub file_available: bool,
}

/// 对话目录阶段的进度事件（`conversation-catalog-progress`）。`done` 为已处理完的来源数，
/// `source` 为即将处理的来源；`finished` 为真时整轮结束，`issue_count` 才是本轮问题数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationCatalogProgressDto {
    pub done: u32,
    pub total: u32,
    pub source: Option<String>,
    pub finished: bool,
    pub issue_count: u32,
    #[serde(default)]
    pub bytes_done: u64,
    #[serde(default)]
    pub bytes_total: u64,
}

/// 对话事件索引补建进度：已就绪会话数 / 应索引会话数。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationIndexProgressDto {
    pub indexed: u32,
    pub total: u32,
    /// 事件表 + FTS 占用；dbstat 不可用时回落为正文字节数，补建中可能为 0。
    #[serde(default)]
    pub index_bytes: u64,
    #[serde(default)]
    pub bytes_done: u64,
    #[serde(default)]
    pub bytes_total: u64,
}
