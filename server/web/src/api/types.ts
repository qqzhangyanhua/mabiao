// 与 `server/src/api.rs` 的响应形状一一对应。字段 snake_case，时间都是 RFC 3339 字符串。

export type Role = "admin" | "member";

export interface LoginResponse {
  token: string;
  expires_at: string;
  role: Role;
  account: string;
}

export interface AccountView {
  id: number;
  account: string;
  role: Role;
  active: boolean;
  created_at: string;
  deactivated_at: string | null;
}

export interface CoverageView {
  account_id: number;
  account: string;
  active: boolean;
  device_count: number;
  last_push_at: string | null;
  /** `YYYY-MM-DD`（UTC）。 */
  covered_through: string | null;
}

export interface UsageTotals {
  record_count: number;
  total_tokens: number;
  cost_snapshot_total: number;
  unified_cost_total: number;
  unified_unpriced_count: number;
}

export interface Breakdown {
  key: string;
  label: string;
  id: number | null;
  record_count: number;
  total_tokens: number;
  cost_snapshot: number;
  unified_cost: number;
  unpriced_count: number;
  /** 已推送会话数。只有按来源的行有数，其它维度是 0。 */
  session_count: number;
}

export interface SummaryResponse {
  totals: UsageTotals;
  by_day: Breakdown[];
  by_account: Breakdown[];
  by_source: Breakdown[];
  by_model: Breakdown[];
  by_project: Breakdown[];
  /** 按接口拆分。旧响应可以不带。 */
  by_provider?: Breakdown[];
  /** 模型与接口的首字、解码、输出速度。旧响应可以不带。 */
  timing?: TimingRow[];
  /** 趋势桶超过上限。小时粒度保留的是最近的桶。 */
  by_day_truncated?: boolean;
}

export interface TimingRow {
  group_name: string;
  key: string;
  ttft_mean: number | null;
  ttft_p50: number | null;
  ttft_p95: number | null;
  decode_mean: number | null;
  decode_p50: number | null;
  decode_p95: number | null;
  speed_mean: number | null;
  speed_p50: number | null;
  speed_p95: number | null;
}

export interface NoiseRow {
  class: string;
  kind: string;
  label: string;
  sessions: number;
}

export interface BudgetView {
  id: number;
  project_id: number | null;
  monthly_usd: number;
}

export interface WebhookView {
  id: number;
  provider: string;
  url: string;
}

export interface AlertSettings {
  budgets: BudgetView[];
  webhooks: WebhookView[];
}

export interface ResponseTiming {
  ttft_ms?: number | null;
  tokens_per_second?: number | null;
}

export interface SessionListItem extends ResponseTiming {
  id: number;
  account_id: number;
  account: string;
  device_name: string;
  source: string;
  session_id: string;
  title: string;
  project: string;
  project_id: number | null;
  project_name: string | null;
  model: string;
  started_at: string | null;
  ended_at: string | null;
  event_count: number;
  generated_by_work_notes: boolean;
  pushed_at: string;
}

export interface SessionListResponse {
  sessions: SessionListItem[];
  total: number;
}

export type EventKind =
  | "message"
  | "plan"
  | "tool_call"
  | "tool_result"
  | "model_change"
  | "error"
  | "system_status"
  | "unadapted";

export type EventActor = "user" | "assistant" | "tool";

/** 一条语义事件；`text` 与 `details` 推送前已按内置规则打码。 */
export interface SessionEvent {
  event_id: string;
  sequence: number;
  source_file: string;
  source_sequence: number;
  kind: EventKind;
  occurred_at: string | null;
  actor: EventActor | null;
  name: string | null;
  text: string | null;
  details?: unknown;
}

/** 证据层级。`on_disk_possible` 是磁盘现状，不是会话当时的状态。 */
export type ContextLayer = "injected" | "observed" | "on_disk_possible";

export interface ContextItem {
  layer: ContextLayer;
  kind: string;
  id: string;
  label: string;
  path?: string;
  load_mode?: string;
  injection_status?: string;
  char_count?: number;
  is_noise?: boolean;
  is_unused_install?: boolean;
  /** 注入原文，只有 `injected` 层且源快照还在时才有。 */
  content?: string;
}

export interface ContextManifest {
  items: ContextItem[];
  /** 为 false 时没有会话当时的注入快照（Cursor 按当前磁盘重建）。 */
  has_injected_snapshot: boolean;
  /** 源快照已被清理，条目只是度量，没有原文。 */
  from_cache?: boolean;
  volume_is_estimate?: boolean;
}

export interface SessionUsage {
  totals: UsageTotals;
  by_model: Breakdown[];
}

export interface SessionDetail {
  session: SessionListItem;
  source_files: string[];
  redaction_count: number;
  events: SessionEvent[];
  context_manifest: ContextManifest | null;
  usage: SessionUsage;
}

export interface Project {
  id: number;
  name: string;
  key: string;
  /** 归一后的 remote（`host/owner/repo`）；目录兜底的项目为空。 */
  git_remote: string | null;
  created_at: string;
}

export interface ProjectDetail {
  project: Project;
  summary: SummaryResponse;
}

export interface AdminProject extends Project {
  session_count: number;
  usage_record_count: number;
  /** 已经合并进它的项目个数。 */
  merged_count: number;
}

export interface MergeProjectResponse {
  project: Project;
  sessions_moved: number;
  usage_records_moved: number;
}

export interface UsageTokens {
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
  reasoning: number;
  total: number;
}

export interface UsageRecord extends ResponseTiming {
  id: number;
  account_id: number;
  account: string;
  occurred_at: string;
  source: string;
  model: string;
  provider: string;
  project: string;
  project_id: number | null;
  session_id: string;
  /** 对上已推送会话时是会话主键。 */
  session_pk: number | null;
  tokens: UsageTokens;
  native_cost: number | null;
  cost_snapshot: number | null;
  pricing_source: string;
  unified_cost: number | null;
  unified_pricing_source: string | null;
  unified_cost_source: string | null;
}

export interface UsageResponse {
  records: UsageRecord[];
  totals: UsageTotals;
}

export interface TokenParts {
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
  reasoning: number;
}

export interface CompositionBucket extends TokenParts {
  key: string;
}

export interface UnpricedModel {
  model: string;
  count: number;
}

export interface UsageComposition {
  totals: TokenParts;
  by_model: CompositionBucket[];
  by_source: CompositionBucket[];
  by_project: CompositionBucket[];
  unpriced_models: UnpricedModel[];
}

export interface DeviceView {
  device_id: string;
  device_name: string;
  first_seen_at: string;
  last_seen_at: string;
  revoked_at?: string;
}

export interface ToolStat {
  name: string;
  calls: number;
  failures: number;
}

export interface BehaviorReport {
  tool_calls: number;
  tool_failures: number;
  other_errors: number;
  failure_rate: number | null;
  tools: ToolStat[];
  tools_truncated: boolean;
}

export interface TeamPrice {
  id: number;
  model: string;
  provider: string | null;
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
  cache_creation_1h?: number;
  input_above_200k?: number;
  output_above_200k?: number;
  cache_read_above_200k?: number;
  cache_creation_above_200k?: number;
  cache_creation_1h_above_200k?: number;
  updated_at: string;
}

export interface PricingOverview {
  prices: TeamPrice[];
  snapshot: { as_of: string; source: string; count: number };
}

export interface SetTeamPriceResponse {
  price: TeamPrice;
  recomputed: number;
}

export interface RecomputeResponse {
  recomputed: number;
}

/** 工作时间线里裁到当天的一根横条。`id` 是远端会话主键。 */
export interface WorkSegment {
  id: number;
  account_id: number;
  account: string;
  source: string;
  session_id: string;
  title: string;
  project: string;
  project_id: number | null;
  project_name: string | null;
  model: string;
  start: string;
  end: string;
  total_tokens: number;
  cost_snapshot: number;
  unified_cost: number;
}

export interface WorkDay {
  day: string;
  segment_count: number;
  total_tokens: number;
  cost_snapshot: number;
  unified_cost: number;
  segments: WorkSegment[];
}

export interface WorkTimelineResponse {
  days: WorkDay[];
  segment_count: number;
  total_tokens: number;
  cost_snapshot: number;
  unified_cost: number;
  truncated: boolean;
}

/** 服务端统一错误体（`push_protocol::ApiError`）。 */
export interface ApiErrorBody {
  code: string;
  message: string;
  /** 比 `code` 更细的稳定原因。没有时网页退回 `code`。 */
  reason?: string;
}

export interface LoginTokenView {
  id: number;
  created_at: string;
  expires_at: string;
  current: boolean;
}

export interface ServiceKeyView {
  id: number;
  name: string;
  created_by: number;
  created_at: string;
  expires_at: string | null;
  revoked_at: string | null;
}

export interface CreatedServiceKey {
  key: ServiceKeyView;
  secret: string;
}

export interface AuditLogView {
  id: number;
  occurred_at: string;
  action: string;
  actor_account_id: number | null;
  target: string;
  client_address: string | null;
}
