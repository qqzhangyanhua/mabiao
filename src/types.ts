import type { UsageSource } from "./generated/displayIdentity";

export type Filter = {
  from: string | null;
  to: string | null;
  sources: string[];
  models: string[];
  projects: string[];
  providers: string[];
};

export type OverviewCostBreakdown = {
  input: number | null;
  output: number | null;
  cache_read: number | null;
  cache_creation: number | null;
};

export type OverviewCostSources = {
  native: number | null;
  user: number | null;
  snapshot: number | null;
  unpriced_records: number;
};

export type OverviewDto = {
  total_tokens: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  session_count: number;
  cost: number | null;
  cache_savings_usd: number | null;
  unpriced: boolean;
  cost_breakdown: OverviewCostBreakdown;
  cost_sources: OverviewCostSources;
  speed_premium_usd: number;
  speed_tier_unmet: boolean;
  non_cache_tokens?: number;
};

export type OverviewBundleRequest = {
  filter: Filter;
  previous_filter: Filter | null;
  heatmap_filter: Filter;
  grain: Grain;
  top_sessions_limit?: number | null;
  include_options: boolean;
  token_basis?: string | null;
};

export type OverviewBundleDto = {
  options: FilterOptions | null;
  overview: OverviewDto;
  previous: OverviewDto | null;
  trend: SeriesPoint[];
  heatmap: SeriesPoint[];
  models: NamedAmount[];
  projects: NamedAmount[];
  sessions: SessionRow[];
  billing_windows: BillingWindowsDto;
  cursor_account_usage: CursorAccountUsageDto;
  budget_status: BudgetStatusDto;
};

export type BurnRateDto = {
  tokens_per_minute: number;
  cost_per_hour: number | null;
};

export type ProjectionDto = {
  total_tokens: number;
  cost: number | null;
};

export type BillingWindowDto = {
  source: string;
  application: string;
  start: string;
  end: string;
  last_activity: string;
  is_active: boolean;
  elapsed_minutes: number;
  remaining_minutes: number | null;
  total_tokens: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  session_count: number;
  cost: number | null;
  unpriced: boolean;
  burn: BurnRateDto | null;
  projection: ProjectionDto | null;
};

export type WeeklyWindowDto = {
  source: string;
  application: string;
  window_days: number;
  start: string;
  end: string;
  total_tokens: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  session_count: number;
  cost: number | null;
  unpriced: boolean;
  daily_average_tokens: number;
  daily_average_cost: number | null;
};

export type BillingWindowsDto = {
  now: string;
  window_hours: number;
  current: BillingWindowDto[];
  recent: BillingWindowDto[];
  weekly_window_days: number;
  weekly: WeeklyWindowDto[];
};

export type OfficialQuotaFreshness = "official" | "stale" | "unavailable";

export type QuotaExhaustKind = "hits" | "will_not_hit" | "exhausted";

export type QuotaExhaustDto = {
  kind: QuotaExhaustKind;
  /** 预计打满时刻。hits 才有。 */
  at: string | null;
};

export type QuotaLocalEstimatePeriod = "current" | "previous";

export type QuotaLocalEstimateDto = {
  period: QuotaLocalEstimatePeriod;
  estimated_window_tokens: number;
  estimated_api_usd?: number | null;
  partial_pricing?: boolean;
  window_start: string;
  window_end: string;
  local_tokens: number;
  local_api_usd?: number | null;
  used_percent: number;
};

export type OfficialQuotaWindow = {
  kind: string;
  label: string;
  used_percent: number | null;
  resets_at: string | null;
  /** 已知固定窗口的长度（秒）。没有重置时间时为空，旧缓存可以缺这个字段。 */
  window_seconds?: number | null;
  /** 金额口径。充值制的自定义提供商给的是钱不是百分比，两种口径可以并存。 */
  used_amount: number | null;
  limit_amount: number | null;
  /** ISO 4217 代码，例如 USD。取不到时为 null，只显示数字。 */
  currency: string | null;
  /** 纯余额窗口的剩余金额。百分比窗口可以不带。 */
  remaining_amount?: number | null;
  /** 按最近两次官方快照估计的撞线。不是官方给出的时间。 */
  exhaust: QuotaExhaustDto | null;
  /** 基于本机同品牌消耗反推的固定窗口整窗吞吐与等效 API 标价参考。 */
  local_estimate?: QuotaLocalEstimateDto | null;
};

export type OfficialQuotaRow = {
  provider: string;
  application: string;
  windows: OfficialQuotaWindow[];
  freshness: OfficialQuotaFreshness;
  captured_at: string | null;
  error: string | null;
  /** 待办提示，不是取数失败。恢复备份后缺密钥走这里。 */
  todo: string | null;
  /** 账号套餐展示名。Cursor / Grok 能拿到；其余账号和自定义提供商为 null。 */
  plan: string | null;
  /** 额度账号归属的内置提供方 slug。自定义提供商和旧缓存没有这个字段。 */
  base_provider?: string | null;
  /** 额度账号展示标签。没有时标题仍是提供方显示名。 */
  account_label?: string | null;
  /** 这条行是当前本机正在使用的登录态。缺省当 false。 */
  is_active_local?: boolean;
  /** 该额度账号是否绑定了隔离配置目录（用于概览页展示 IDE 隔离启动入口）。缺省当 false。 */
  has_profile_dir?: boolean;
  /** 最近一次切换到该账号的时刻（RFC3339）。 */
  last_switched_at?: string | null;
  /** Antigravity / Google One AI 可用积分余额。 */
  available_credits?: number | null;
};

export type OfficialQuotaConfig = {
  alerts_enabled: boolean;
  /** 主窗口「配置显示」里关掉的官方额度账号，托盘额度面板复用同一份配置。 */
  hidden_providers: string[];
  /** 百分比告警档位。缺省 80、100。 */
  alert_thresholds: number[];
  /** 重置前多少小时内提醒「还剩很多」。0 表示关闭。默认 12。 */
  reset_reminder_hours: number;
  /** 「还剩很多」：已用百分比低于此值才提醒。默认 50。 */
  reset_reminder_max_used_percent: number;
  /** `used` 显示已用百分比；`remaining` 显示剩余。缺字段视为已用。 */
  display_mode?: "used" | "remaining";
};

export type OfficialQuotaConfigPatch = Partial<OfficialQuotaConfig>;

export type OfficialQuotaDto = {
  rows: OfficialQuotaRow[];
  alerts_enabled: boolean;
  stale_after_minutes: number;
  /** 本机没检测到登录态、因而没出现在 rows 里的账号（provider id）。 */
  undetected: string[];
  /** 与 OfficialQuotaConfig.hidden_providers 一致，供本地状态对齐用。 */
  hidden_providers: string[];
  /** 与配置文件的显示口径一致。缺字段视为已用。 */
  display_mode?: "used" | "remaining";
};

export type OfficialQuotaHookDto = {
  modified_at: string | null;
  settings_path: string;
  command: string;
  snippet: string;
  already_configured: boolean;
  conflict: boolean;
  conflict_command: string | null;
};

export type InstructionLoadStatus =
  "loaded" | "present_unloaded" | "locally_invisible" | "not_created";

export type InstructionEvidence = "verified" | "inferred" | "no_mechanism";

export type InstructionEntryKind = "file" | "directory";

export type GlobalInstructionFile = {
  kind: InstructionEntryKind;
  display_path: string;
  abs_path: string;
  byte_size: number;
  modified_at: string | null;
  load_status: InstructionLoadStatus;
  evidence: InstructionEvidence;
  content: string;
  error: string | null;
  note: string | null;
  action: string | null;
  editable: boolean;
};

export type GlobalInstructionSourceRow = {
  source: string;
  application: string;
  files: GlobalInstructionFile[];
};

export type InstructionCheckupKind =
  | "empty"
  | "present_unloaded"
  | "override_shields"
  | "near_limit"
  | "over_limit"
  | "orphan_memories"
  | "auto_memory";

export type InstructionCheckupSeverity = "low" | "medium" | "high" | "critical";

export type InstructionCheckupFinding = {
  kind: InstructionCheckupKind;
  severity: InstructionCheckupSeverity;
  source: string;
  application: string;
  display_path: string;
  problem: string;
  consequence: string;
};

export type InstructionOverlapHint = {
  keyword: string;
  global_application: string;
  global_display_path: string;
  global_snippet: string;
  project_display_path: string;
  project_snippet: string;
};

export type InstructionCrossDiff = {
  theme: string;
  present_in: string[];
  absent_in: string[];
};

export type InstructionInvestment = {
  source: string;
  application: string;
  loaded_bytes: number;
  modified_at: string | null;
  total_tokens: number;
};

export type InstructionImbalance = {
  source: string;
  application: string;
  note: string;
};

export type ClaudeAutoMemoryFile = {
  name: string;
  abs_path: string;
  byte_size: number;
  modified_at: string | null;
  content: string;
};

export type ClaudeAutoMemoryRepo = {
  repo: string;
  display_path: string;
  abs_path: string;
  byte_size: number;
  modified_at: string | null;
  files: ClaudeAutoMemoryFile[];
};

export type GlobalInstructionDto = {
  sources: GlobalInstructionSourceRow[];
  findings: InstructionCheckupFinding[];
  selected_project: string | null;
  projects: string[];
  hints: InstructionOverlapHint[];
  cross_tool: InstructionCrossDiff[];
  investments: InstructionInvestment[];
  imbalances: InstructionImbalance[];
  claude_memories: ClaudeAutoMemoryRepo[];
};

export type WriteUserFileRequest = {
  abs_path: string;
  content: string;
  expected_mtime: string | null;
};

export type WriteUserFileResult = {
  modified_at: string | null;
  byte_size: number;
};

export type InstructionBackupEntry = {
  id: string;
  byte_size: number;
  created_at: string | null;
};

export type RollbackInstructionRequest = {
  abs_path: string;
  backup_id: string;
  expected_mtime: string | null;
};

export type BudgetScope = "source" | "project";

export type SubBudget = {
  scope: BudgetScope;
  key: string;
  daily_usd?: number | null;
  weekly_usd?: number | null;
  monthly_usd?: number | null;
};

export type BudgetConfig = {
  monthly_usd: number | null;
  daily_usd?: number | null;
  weekly_usd?: number | null;
  sub_budgets?: SubBudget[];
  alert_percents?: number[];
  warn_month_end_overrun?: boolean;
  display_symbol?: string | null;
  display_fx?: number | null;
};

export type BudgetStatusDto = {
  monthly_budget: number | null;
  month: string;
  days_elapsed: number;
  days_in_month: number;
  month_to_date_cost: number;
  unpriced: boolean;
  projected_month_cost: number | null;
  percent_used: number | null;
  percent_projected: number | null;
  thresholds: number[];
  daily_budget?: number | null;
  weekly_budget?: number | null;
  sub_budgets?: SubBudget[];
  alert_percents?: number[];
  warn_month_end_overrun?: boolean;
  display_symbol?: string | null;
  display_fx?: number | null;
  display_month_to_date_cost?: number | null;
  display_monthly_budget?: number | null;
};

export type Grain = "hour" | "day" | "week" | "month";

export type View =
  | "overview"
  | "trend"
  | "application"
  | "model"
  | "provider"
  | "project"
  | "worktime"
  | "report"
  | "conversations"
  | "work-notes"
  | "cursor"
  | "cursor-sessions"
  | "instructions"
  | "settings";

export type ConversationFocus = {
  source: string;
  session_id: string;
};

export type TrayQuickAction = "show_main" | "today_work_timeline" | "recent_conversation";

export type TrayNavigationTarget =
  | { kind: "work_timeline"; day: string }
  | { kind: "conversation_detail"; source: string; session_id: string }
  | { kind: "conversation_catalog" };

export type LatencyQuantiles = {
  sample_count: number;
  mean: number | null;
  median: number | null;
  p95: number | null;
};

/** 出字速度留空的原因。顺序与后端优先级一致。 */
export type SpeedAbsentReason =
  | "failed_or_cancelled"
  | "source_without_first_token_anchor"
  | "missing_stream_anchors"
  | "decode_below_min"
  | "reasoning_only"
  | "output_below_min"
  | "above_speed_cap";

/** 2% 对数分箱。`count === 1` 时 `exact` 是原速度。 */
export type SpeedHistBin = {
  bin: number;
  count: number;
};

export type SpeedHist = {
  bins?: SpeedHistBin[];
  exact?: number | null;
  count?: number;
};

export type ModelLatencyBenchmark = {
  model: string;
  ttft_ms: LatencyQuantiles;
  tokens_per_second: LatencyQuantiles;
  speed_hist?: SpeedHist;
  speed_absent_reason?: SpeedAbsentReason | null;
};

export type ModelTrendPoint = {
  bucket: string;
  model_count: number;
  total_tokens: number;
  cost: number | null;
  cache_savings_usd?: number | null;
};

export type SeriesPoint = {
  bucket: string;
  total_tokens: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  cost: number | null;
  cache_savings_usd: number | null;
  non_cache_tokens?: number;
};

export type NamedAmount = {
  name: string;
  total_tokens: number;
  share: number;
  cost: number | null;
  cache_savings_usd: number | null;
  unpriced: boolean;
  /** 已定价记录的 Token。未定价行不计入，综合百万均价用它做分母。 */
  priced_tokens: number;
  non_cache_tokens?: number;
  non_cache_share?: number;
};

export type UsageCallRow = {
  occurred_at: string;
  source: string;
  model: string;
  provider: string;
  project: string;
  session_id: string;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  non_cache_tokens?: number;
  cost: number | null;
  unpriced: boolean;
  ttft_ms: number | null;
  tokens_per_second: number | null;
  speed_absent_reason?: SpeedAbsentReason | null;
};

export type UsageCallPage = {
  rows: UsageCallRow[];
  total: number;
};

export type EfficiencyMetrics = {
  total_tokens: number;
  session_count: number;
  cache_hit_rate: number | null;
  average_session_tokens: number | null;
  reasoning_share: number | null;
  non_cache_tokens?: number;
  cache_savings_usd: number | null;
  /** 已定价记录的 Token。来源页顶摘要只含本机消耗，不含 Cursor 账号用量。 */
  priced_tokens: number;
  cost: number | null;
  unpriced: boolean;
  speed_hist?: SpeedHist;
  speed_median?: number | null;
  speed_absent_reason?: SpeedAbsentReason | null;
};

export type ApplicationEfficiency = {
  source: string;
  application: string;
  metrics: EfficiencyMetrics;
};

export type ApplicationTrendPoint = {
  bucket: string;
  total_tokens: number;
  values: Record<string, number>;
  non_cache_tokens?: number;
  non_cache_values?: Record<string, number>;
};

export type ProjectApplicationRow = {
  project: string;
  total_tokens: number;
  values: Record<string, number>;
  non_cache_tokens?: number;
  non_cache_values?: Record<string, number>;
};

export type ApplicationAnalyticsDto = {
  summary: EfficiencyMetrics;
  by_application: ApplicationEfficiency[];
  trend: ApplicationTrendPoint[];
  projects: ProjectApplicationRow[];
};

export type BehaviorIndexCoverageDto = {
  indexed_sessions: number;
  total_sessions: number;
  bodyless_sessions: number;
  pending_sessions: number;
};

export type BehaviorHistogramBinDto = {
  key: string;
  label: string;
  count: number;
  is_mode: boolean;
};

export type BehaviorHistogramDto = {
  bins: BehaviorHistogramBinDto[];
  sample_count: number;
  median: number | null;
};

export type BehaviorToolCategory =
  | "read"
  | "write"
  | "search"
  | "shell"
  | "web"
  | "agent"
  | "plan"
  | "mcp"
  | "other";

export type BehaviorTopToolDto = {
  name: string;
  category: BehaviorToolCategory;
  call_count: number;
  failure_count: number;
  session_count: number;
  share: number;
};

export type BehaviorToolCategoryTotalDto = {
  category: BehaviorToolCategory;
  call_count: number;
};

export type BehaviorToolWeekDto = {
  week: string;
  total_calls: number;
  categories: Record<string, number>;
};

export type BehaviorTopSkillDto = {
  name: string;
  call_count: number;
  session_count: number;
  sources: string[];
};

export type LeanStartMethod = "injected_snapshot" | "first_turn_prompt_estimate";

export type ContextHealthTag =
  | "cache_friendly"
  | "cache_misses"
  | "heavy_start"
  | "mcp_heavy"
  | "fills_fast"
  | "runs_near_full"
  | "compacts"
  | "steady"
  | "flaky";

export type SourceContextHealthDto = {
  source: string;
  application: string;
  session_count: number;
  indexed_session_count: number;
  overall_score: number | null;
  available_dimensions: number;
  total_dimensions: number;
  cache_score: number | null;
  cache_hit_rate: number | null;
  lean_start_score: number | null;
  lean_start_ratio: number | null;
  lean_start_method: LeanStartMethod | null;
  pace_score: number | null;
  median_growth_per_turn_ratio: number | null;
  p90_peak_fill_ratio: number | null;
  compaction_session_rate: number | null;
  reliability_score: number | null;
  tool_failure_rate: number | null;
  mcp_share: number | null;
  tags: ContextHealthTag[];
};

/** 来源统计「行为画像与健康」。活跃分钟已按 5 分钟间隙合并重叠，不含 Cursor 账号用量。 */
export type BehaviorPortraitDto = {
  active_minutes: number;
  heatmap_minutes: number[];
  busiest_weekday: number | null;
  busiest_hour: number | null;
  busiest_minutes: number;
  streak_days: number;
  session_count: number;
  session_token_median: number | null;
  session_token_p90: number | null;
  index_coverage: BehaviorIndexCoverageDto;
  message_histogram: BehaviorHistogramDto;
  active_duration_histogram: BehaviorHistogramDto;
  autonomy_histogram: BehaviorHistogramDto;
  total_tool_calls: number;
  top_tools: BehaviorTopToolDto[];
  tool_categories: BehaviorToolCategoryTotalDto[];
  tool_trend_weeks: BehaviorToolWeekDto[];
  top_skills: BehaviorTopSkillDto[];
  context_health: SourceContextHealthDto[];
};

export type ProviderChannel = "official" | "relay" | "unlabeled";

export type ProviderChannelSummary = {
  channel: ProviderChannel;
  provider_count: number;
  call_count: number;
  total_tokens: number;
  share: number;
  non_cache_tokens?: number;
  non_cache_share?: number;
  cost: number | null;
  unpriced: boolean;
};

export type ProviderSummary = {
  provider_count: number;
  call_count: number;
  session_count: number;
  total_tokens: number;
  non_cache_tokens?: number;
  cost: number | null;
  cache_savings_usd: number | null;
  unpriced_count: number;
  cache_hit_rate: number | null;
  channels: ProviderChannelSummary[];
};

export type ProviderRow = {
  provider: string;
  display_name: string;
  channel: ProviderChannel;
  call_count: number;
  session_count: number;
  model_count: number;
  source_count: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  share: number;
  non_cache_tokens?: number;
  non_cache_share?: number;
  cost: number | null;
  cache_savings_usd: number | null;
  unpriced: boolean;
  cache_hit_rate: number | null;
  ttft_ms: number | null;
  tokens_per_second: number | null;
  speed_absent_reason?: SpeedAbsentReason | null;
  speed_hist?: SpeedHist;
  top_models: NamedAmount[];
  sources: string[];
};

export type ProviderTrendPoint = {
  bucket: string;
  total_tokens: number;
  total_cost: number | null;
  total_cache_savings_usd?: number | null;
  token_values: Record<string, number>;
  cost_values: Record<string, number>;
  non_cache_tokens?: number;
  non_cache_token_values?: Record<string, number>;
};

export type ProviderAnalyticsDto = {
  summary: ProviderSummary;
  by_provider: ProviderRow[];
  trend: ProviderTrendPoint[];
};

export type ResponseTiming = {
  ttft_ms?: number | null;
  tokens_per_second?: number | null;
  speed_absent_reason?: SpeedAbsentReason | null;
};

export type LowCacheHitSessionRow = ResponseTiming & {
  session_id: string;
  source: string;
  project: string;
  model: string;
  input_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  total_tokens: number;
  cache_hit_rate: number | null;
  started_at: string;
  ended_at: string;
};

export type LowCacheHitSessionsDto = {
  source: string;
  computable: boolean;
  rows: LowCacheHitSessionRow[];
};

export type SessionRow = ResponseTiming & {
  session_id: string;
  source: string;
  project: string;
  model: string;
  total_tokens: number;
  non_cache_tokens?: number;
  started_at: string;
  ended_at: string;
  source_file: string;
  cost: number | null;
  unpriced: boolean;
};

export type SessionPage = {
  rows: SessionRow[];
  total: number;
  total_tokens: number;
  non_cache_tokens?: number;
  last_ended: string | null;
};

export type SortDir = "asc" | "desc";

export type ConversationQuery = {
  search?: string | null;
  page?: number;
  page_size?: number;
  sources?: string[];
  projects?: string[];
  models?: string[];
  providers?: string[];
  from?: string | null;
  to?: string | null;
  tool_names?: string[];
  tool_failed?: boolean;
  sort_by?: CatalogSortKey | null;
  sort_dir?: SortDir | null;
  token_basis?: string | null;
};

export type CatalogSortKey = "ended_at" | "tokens" | "cost" | "speed" | "ttft";

export type ConversationCatalogExportRow = {
  source: string;
  session_id: string;
  title: string;
  project: string;
  model: string;
  started_at: string;
  ended_at: string;
  total_tokens: number;
  cost: number | null;
  unpriced: boolean;
  ttft_ms: number | null;
  tokens_per_second: number | null;
};

export type SessionCheckupKind =
  "tool_loop" | "cache_drop" | "high_reasoning_zero_edit" | "context_noise" | "unused_install";

export type SessionCheckupFinding = {
  kind: SessionCheckupKind;
  source: string;
  session_id: string;
  session_title: string;
  summary: string;
  event_id?: string | null;
  event_sequence?: number | null;
  context_item_key?: string | null;
  clues?: string[];
};

export type SessionCheckupReport = {
  findings: SessionCheckupFinding[];
};

export type CacheTtlRole = "main" | "subagent";

export type CacheTtlRecommendation = "insufficient" | "keep" | "use_5m" | "use_1h";

export type CacheTtlLane = {
  role: CacheTtlRole;
  call_count: number;
  pauses_within_5m: number;
  pauses_5m_to_1h: number;
  pauses_over_1h: number;
  fallback_5m: boolean;
  fallback_1h: boolean;
  weighted_5m: number;
  weighted_1h: number;
  savings_ratio: number;
  recommendation: CacheTtlRecommendation;
};

export type CacheTtlReplay = {
  lanes: CacheTtlLane[];
};

export type AutoCompactRecommendation = "insufficient" | "window_unknown" | "keep" | "threshold";

export type AutoCompactPoint = {
  threshold_tokens: number;
  weighted_cost: number;
  compaction_count: number;
};

export type AutoCompactGroup = {
  source: string;
  model: string;
  call_count: number;
  base_context_tokens: number;
  median_growth_tokens: number;
  compaction_peak_tokens: number | null;
  post_baseline_tokens: number | null;
  rework_tokens: number;
  observed_compactions: number;
  priced: boolean;
  window_tokens: number | null;
  points: AutoCompactPoint[];
  savings_ratio: number;
  recommended_threshold: number | null;
  recommendation: AutoCompactRecommendation;
};

export type ParameterTuningReport = {
  cache_ttl: CacheTtlReplay;
  auto_compact: AutoCompactGroup[];
};

export type ConversationMatchField = "title" | "body";

export type ConversationSessionRow = ResponseTiming & {
  source: string;
  session_id: string;
  title: string;
  project: string;
  canonical_project?: string;
  model: string;
  started_at: string;
  ended_at: string;
  source_file: string;
  source_files: string[];
  capabilities: string[];
  support_status: string;
  file_available: boolean;
  total_tokens: number;
  non_cache_tokens?: number;
  cost: number | null;
  unpriced: boolean;
  event_index_ready?: boolean;
  match_field?: ConversationMatchField | null;
  match_snippet?: string | null;
  match_event_id?: string | null;
  match_sequence?: number | null;
  generated_by_work_notes?: boolean;
  work_notes_summaries?: WorkNotesSessionSummary[];
  /** 从这场会话分叉出去的分支数（纯前缀副本已折叠，不算）。老后端没有该字段。 */
  branch_count?: number;
  /** 由这场会话派出、仍在库里的 subagent 数。 */
  subagent_count?: number;
};

export type WorkNotesSessionSummary = {
  engine: string;
  model: string;
  summary: string;
  created_at: string;
};

export type ConversationPage = {
  rows: ConversationSessionRow[];
  total: number;
};

export type ConversationMessage = {
  role: string;
  occurred_at: string;
  text: string;
};

export type ConversationEventKind =
  | "message"
  | "plan"
  | "tool_call"
  | "tool_result"
  | "model_change"
  | "error"
  | "system_status"
  | "unadapted";

export type ConversationEventActor = "user" | "assistant" | "tool";

export type ConversationEventCapabilityStatus =
  "complete" | "missing_timestamp" | "unadapted" | "unadapted_missing_timestamp";

export type ConversationEventContentStatus = "complete" | "deferred";

export type ConversationAttachmentKind = "image" | "file";

export type ConversationAttachmentStatus = "available" | "missing" | "embedded" | "unsupported";

export type ConversationAttachment = {
  id: string;
  kind: ConversationAttachmentKind;
  name: string;
  original_path: string;
  media_type: string;
  size_bytes: number | null;
  status: ConversationAttachmentStatus;
};

export type ConversationEvent = {
  event_id: string;
  sequence: number;
  source_file: string;
  source_sequence: number;
  kind: ConversationEventKind;
  occurred_at: string | null;
  actor: ConversationEventActor | null;
  name: string | null;
  text: string | null;
  details: unknown;
  attachments: ConversationAttachment[];
  capability_status: ConversationEventCapabilityStatus;
  content_status: ConversationEventContentStatus;
  /** 用户侧输入不是人敲的时标明来由；人写的提示没有该字段。 */
  prompt_origin?: ConversationPromptOrigin;
};

export type ConversationPromptOrigin =
  | "meta"
  | "system_reminder"
  | "task_notification"
  | "command_output";

export type ConversationEventContentDto = {
  event_id: string;
  text: string | null;
  details: unknown;
};

export type ConversationAttachmentContentDto = {
  attachment: ConversationAttachment;
  data_url: string;
};

export type ConversationUsagePage = {
  rows: ConversationUsageRecord[];
  total: number;
};

export type ConversationUsageRecord = {
  occurred_at: string;
  source: string;
  model: string;
  provider: string;
  project: string;
  session_id: string;
  source_file: string;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  native_cost: number | null;
  ttft_ms: number | null;
  tokens_per_second: number | null;
  speed_absent_reason?: SpeedAbsentReason | null;
  cost: number | null;
  unpriced: boolean;
  cost_source: CostSource;
  service_tier: string;
  speed_tier_unmet: boolean;
};

export type ConversationContextTurn = {
  occurred_at: string;
  model: string;
  active_tokens: number;
  max_input_tokens: number | null;
  percent: number | null;
  service_tier: string;
};

export type ConversationCompactionMark = {
  occurred_at: string;
  name: string;
};

export type ConversationContextSeries = {
  turns: ConversationContextTurn[];
  compactions: ConversationCompactionMark[];
};

export type ConversationAgentLinkStatus =
  "linked" | "missing_source" | "unresolved" | "conflict" | "cycle";

export type ConversationAgentCapabilityStatus = "complete" | "partial" | "unavailable";

/** subagent：派出的子会话；branch：同一段历史分叉出的另一场会话。 */
export type ConversationAgentLinkKind = "subagent" | "branch";

export type ConversationAgentLink = {
  relationship_id: string;
  /** 老后端没有该字段，按 subagent 读。 */
  kind?: ConversationAgentLinkKind;
  session_id: string | null;
  launch_event_id: string | null;
  status: ConversationAgentLinkStatus;
  session: ConversationSessionRow | null;
};

export type ConversationAgentRelations = {
  capability_status: ConversationAgentCapabilityStatus;
  parent: ConversationAgentLink | null;
  children: ConversationAgentLink[];
  /** 当前会话是纯前缀副本时，它折进去的那场会话（目录只列那一条）。老后端没有该字段。 */
  folded_into?: ConversationSessionRow | null;
};

export type ConversationEventAnchor =
  | { type: "first" }
  | { type: "last" }
  | { type: "before"; sequence: number }
  | { type: "after"; sequence: number }
  | { type: "around"; sequence: number };

export type ConversationEventCategory = "all" | "user" | "assistant" | "tool" | "error";

export type ConversationEventSearchHit = {
  event_id: string;
  sequence: number;
  snippet: string;
};

export type ConversationEventPage = {
  events: ConversationEvent[];
  has_more_before: boolean;
  has_more_after: boolean;
  total_count: number;
};

export type ConversationContextLayer = "injected" | "observed" | "on_disk_possible";

export type ConversationContextLoadMode =
  "always" | "on_match" | "on_demand" | "manual" | "observed";

export type ConversationContextInjectionStatus =
  "connected" | "failed" | "auth_required" | "disabled";

export type ConversationContextKind =
  "tool" | "system_status" | "error" | "skill" | "instruction" | "rule" | "mcp_server";

export type ConversationContextItem = {
  layer: ConversationContextLayer;
  kind: ConversationContextKind;
  id: string;
  label: string;
  path?: string | null;
  load_mode?: ConversationContextLoadMode | null;
  injection_status?: ConversationContextInjectionStatus | null;
  char_count?: number | null;
  is_noise?: boolean;
  is_unused_install?: boolean;
  meta?: Record<string, unknown> | null;
};

export type ConversationContextManifest = {
  items: ConversationContextItem[];
  injected_note?: string | null;
  observed_note?: string | null;
  on_disk_note?: string | null;
  mcp_init_summary?: string | null;
  has_injected_snapshot?: boolean;
  metrics_from_cache?: boolean;
  volume_is_estimate?: boolean;
  completeness_note?: string | null;
  first_uses?: ConversationContextFirstUse[];
};

export type ConversationContextFirstUse = {
  event_id: string;
  sequence: number;
  item_id: string;
  item_kind: ConversationContextKind;
  item_layer: ConversationContextLayer;
  label: string;
};

export type ConversationContextItemContentDto = {
  item_id: string;
  content: string;
};
export type ConversationTurnAnchor = {
  event_id: string;
  sequence: number;
};

export interface ConversationDetailDto {
  raw_export_unavailable?: string | null;
  revision: string;
  session: ConversationSessionRow;
  event_count: number;
  usage_record_count: number;
  agent_relations: ConversationAgentRelations;
  cursor_behavior?: CursorSessionDetailDto | null;
  context_manifest?: ConversationContextManifest | null;
  /** 整场会话的人类提问轮次锚点（按 sequence 升序，排除非人类提示与工具结果影子消息）。 */
  turn_anchors?: ConversationTurnAnchor[];
  resume?: SessionResumeDto | null;
}

export type ConversationDetailStateDto = {
  revision: string;
  changed: boolean;
  file_available: boolean;
};

export type ConversationIndexProgressDto = {
  indexed: number;
  total: number;
  index_bytes?: number;
  bytes_done?: number;
  bytes_total?: number;
};

export type CostSource = "native" | "user" | "snapshot" | "none";

export type PriceOrigin = "user" | "snapshot";

export type PriceEntry = {
  model: string;
  provider: string | null;
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
  /** 1h 缓存创建单价；缺省时计价回落到 2×input。 */
  cache_creation_1h?: number;
  input_above_200k?: number;
  output_above_200k?: number;
  cache_read_above_200k?: number;
  cache_creation_above_200k?: number;
  cache_creation_1h_above_200k?: number;
  /** 可选嵌套档位费率。缺省表示没有独立的加速或弹性单价。 */
  service_tiers?: ServiceTiers | null;
  /** 只读输入上下文上限。缺省为空，不从 max_tokens 推断。 */
  max_input_tokens?: number | null;
  /** 映射到的标准模型。有值时与手工单价互斥。 */
  alias_of?: string | null;
  origin?: PriceOrigin;
};

export type ServiceTierRate = {
  input: number;
  output: number;
  cache_read?: number;
  cache_creation?: number;
  cache_creation_1h?: number;
  input_above_200k?: number;
  output_above_200k?: number;
  cache_read_above_200k?: number;
  cache_creation_above_200k?: number;
  cache_creation_1h_above_200k?: number;
};

export type ServiceTiers = {
  priority?: ServiceTierRate | null;
  fast?: ServiceTierRate | null;
  ultrafast?: ServiceTierRate | null;
  flex?: ServiceTierRate | null;
};

export type PriceTable = {
  prices: PriceEntry[];
};

export type UnpricedReason = "pricable" | "structurally_unbillable";

export type UnpricedGroupDto = {
  model: string;
  provider: string;
  sources: string[];
  total_tokens: number;
  record_count: number;
  reason: UnpricedReason;
  /** 签名兼容的候选价目；来源多为 LiteLLM 快照。精确已命中或完全对不上时为空。 */
  candidate?: PriceEntry | null;
};

export type PriceSnapshotMeta = {
  as_of: string;
  source: string;
  count: number;
  bundled: boolean;
};

export type CodeVolumeCommit = {
  commit_hash: string;
  branch: string;
  scored_at: string;
  commit_message: string;
  lines_added: number;
  lines_deleted: number;
  composer_lines_added: number;
  composer_lines_deleted: number;
  human_lines_added: number;
  human_lines_deleted: number;
  tab_lines_added: number;
  tab_lines_deleted: number;
  ai_percentage: number | null;
};

export type CodeVolumeDailyPoint = {
  bucket: string;
  lines_added: number;
  lines_deleted: number;
  composer_lines_added: number;
  tab_lines_added: number;
  human_lines_added: number;
};

export type CodeVolumeBranchRow = {
  name: string;
  commit_count: number;
  lines_added: number;
  composer_lines_added: number;
};

export type CodeVolumeSummary = {
  commit_count: number;
  lines_added: number;
  lines_deleted: number;
  net_lines: number;
  composer_lines_added: number;
  composer_lines_deleted: number;
  human_lines_added: number;
  human_lines_deleted: number;
  tab_lines_added: number;
  tab_lines_deleted: number;
  ai_percentage: number | null;
  total_cost: number | null;
  cost_unpriced: boolean;
  cost_per_thousand_ai_lines: number | null;
  daily: CodeVolumeDailyPoint[];
  by_branch: CodeVolumeBranchRow[];
  commits: CodeVolumeCommit[];
};

export type CursorAccountUsageDto = {
  as_of: string | null;
  event_count: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  total_tokens: number;
  daily: SeriesPoint[];
  by_model: NamedAmount[];
  headless_tokens: number;
  interactive_tokens: number;
  headless_share: number | null;
};

export type CursorSessionSortKey =
  "session" | "project" | "model" | "turns" | "errors" | "tools" | "files" | "time";

export type CursorSessionListRow = ResponseTiming & {
  session_id: string;
  project: string;
  turn_count: number;
  success_count: number;
  error_count: number;
  aborted_count: number;
  user_prompt_count: number;
  subagent_count: number;
  models: string[];
  sources: string[];
  tool_call_count: number;
  first_seen_at: string | null;
  last_seen_at: string | null;
  files_touched: number;
  source_file: string;
};

export type CursorSessionProjectRow = {
  name: string;
  session_count: number;
  turn_count: number;
  error_count: number;
  files_touched: number;
  last_seen_at: string | null;
};

export type CursorSessionDailyPoint = {
  bucket: string;
  session_count: number;
  turn_count: number;
};

export type CursorSessionModelRow = {
  name: string;
  session_count: number;
};

export type CursorSessionToolRow = {
  name: string;
  call_count: number;
};

export type CursorSessionSourceRow = {
  name: string;
  session_count: number;
};

export type CursorSessionExtensionRow = {
  name: string;
  file_count: number;
};

export type CursorSessionSummaryDto = {
  as_of: string | null;
  session_count: number;
  turn_count: number;
  aborted_count: number;
  user_prompt_count: number;
  subagent_count: number;
  error_rate: number | null;
  average_turns: number | null;
  single_prompt_ratio: number | null;
  average_tools_per_turn: number | null;
  write_read_ratio: number | null;
  active_project_count: number;
  by_project: CursorSessionProjectRow[];
  by_model: CursorSessionModelRow[];
  by_source: CursorSessionSourceRow[];
  by_extension: CursorSessionExtensionRow[];
  top_tools: CursorSessionToolRow[];
  tool_groups: CursorSessionToolRow[];
  daily: CursorSessionDailyPoint[];
};

export type CursorSessionQuery = {
  search?: string | null;
  project?: string | null;
  sortBy?: CursorSessionSortKey | null;
  sortDir?: SortDir | null;
  page?: number;
  pageSize?: number;
};

export type CursorSessionPage = {
  rows: CursorSessionListRow[];
  total: number;
};

export type CursorSessionHashFile = {
  path: string;
  extension: string;
  source: string;
};

export type CursorSessionDetailDto = {
  session: CursorSessionListRow;
  tools: CursorSessionToolRow[];
  hash_files: CursorSessionHashFile[];
  read_paths: string[];
  write_paths: string[];
  transcript_missing: boolean;
};

export type CursorAccountEventQuery = {
  page?: number | null;
  pageSize?: number | null;
  sortDir?: SortDir | null;
};

export type CursorAccountEventRow = {
  occurred_at: string;
  model: string;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_creation_tokens: number;
  total_tokens: number;
  is_headless: boolean;
};

export type CursorAccountEventPage = {
  rows: CursorAccountEventRow[];
  total: number;
};

/** 按本地日历日裁剪的会话区间，Token、费用和响应耗时只统计当天的消耗记录。 */
export type WorkSegment = ResponseTiming & {
  session_id: string;
  source: string;
  project: string;
  worktree_path?: string | null;
  model: string;
  start: string;
  end: string;
  total_tokens: number;
  cost: number | null;
  unpriced: boolean;
};

export type WorkTimelineDto = {
  day: string;
  total_tokens: number;
  segment_count: number;
  turn_count: number;
  ai_exec_minutes: number;
  active_minutes: number;
  peak_parallel: number;
  parallel_intensity: number | null;
  segments: WorkSegment[];
};

export type FilterOptions = {
  sources: string[];
  models: string[];
  projects: string[];
  providers: string[];
};

export type IngestIssue = {
  source: string;
  path: string;
  message: string;
  event_type?: string | null;
  line?: number | null;
};

/** 消耗记录来源 slug。由 `src/generated/displayIdentity.ts` 推导，不要在这里手写。 */
export type { UsageSource };

export type SourceIngestReport = {
  source: UsageSource;
  detected: boolean;
  files_seen: number;
  files_parsed: number;
  files_skipped: number;
  files_failed: number;
  records_written: number;
  records_removed: number;
  records_archived: number;
};

export type UsageIngestProgressDto = {
  source: UsageSource | null;
  done: number;
  total: number;
  bytes_done?: number;
  bytes_total?: number;
};

export type ConversationCatalogProgressDto = {
  done: number;
  total: number;
  source: string | null;
  finished: boolean;
  issue_count: number;
  bytes_done?: number;
  bytes_total?: number;
};

export type IngestReport = {
  files_seen: number;
  files_parsed: number;
  files_skipped: number;
  files_failed: number;
  records_written: number;
  records_removed: number;
  records_archived: number;
  partial_success: boolean;
  issues: IngestIssue[];
  conversation_issues: IngestIssue[];
  sources: SourceIngestReport[];
};

export type SourceDiagnostic = {
  source: string;
  application: string;
  detected: boolean;
  root_path: string;
  cached_files: number;
  record_count: number;
  total_tokens: number;
  coverage: string;
  archived_record_count: number;
};

export type ReportPeriodKind = "week" | "month" | "year" | "custom";

export type ReportPeriod = {
  kind: ReportPeriodKind;
  offset: number;
  include_current?: boolean;
  from?: string | null;
  to?: string | null;
};

export type ReportTopSessionBy = "cost" | "tokens";

export type ReportInsight =
  | { kind: "night_share"; night_tokens: number; total_tokens: number; pct: number }
  | { kind: "peak_hours"; start_hour: number; end_hour: number }
  | { kind: "busiest_day"; weekday: number }
  | {
      kind: "top_session";
      by: ReportTopSessionBy;
      source: string;
      session_id: string;
      project: string | null;
      project_alias?: string | null;
      cost: number | null;
      total_tokens: number;
    };

export type ReportDayPoint = {
  date: string;
  total_tokens: number;
};

export type ReportShareSlice = {
  name: string;
  pct: number;
};

export type ReportCursorAccount = {
  total_tokens: number;
  event_count: number;
  cost: number | null;
  models: string[];
  redacted_models?: ReportRedactedText[];
};

export type ReportCardId =
  | "cover"
  | "overview"
  | "rhythm"
  | "annual_review"
  | "annual_moments"
  | "annual_journey"
  | "cost_cache"
  | "response_speed"
  | "circadian"
  | "late_night"
  | "vocabulary"
  | "tool_skill_usage"
  | "themes"
  | "debug_story"
  | "human_moments"
  | "persona";

export type ReportCardManifestItem = {
  id: ReportCardId;
  enabled: boolean;
};

export type ReportProjectRank = {
  name: string;
  alias: string;
  total_tokens: number;
  session_count: number;
  share_pct: number;
  cost: number | null;
};

export type ReportPersonaId =
  | "night_architect"
  | "polyglot_orchestrator"
  | "deep_diver"
  | "cache_alchemist"
  | "sprint_builder"
  | "focused_craftsman";

export type ReportChronotypeId = "early_bird" | "daylight_builder" | "night_owl" | "always_on";

export type ReportWeekdayBalanceId =
  | "weekday_only"
  | "weekend_only"
  | "weekday_heavier"
  | "weekend_heavier"
  | "balanced";

export type ReportRhythmDaySource = {
  source: string;
  total_tokens: number;
};

export type ReportRhythmDay = {
  date: string;
  total_tokens: number;
  session_count: number;
  top_source: string | null;
  sources?: ReportRhythmDaySource[];
  level: number;
};

export type ReportRhythmMonth = {
  month: string;
  total_tokens: number;
  active_days: number;
};

export type ReportStreakSpan = {
  days: number;
  start_date: string;
  end_date: string;
};

export type ReportRhythm = {
  days: ReportRhythmDay[];
  heatmap_days?: ReportRhythmDay[] | null;
  months: ReportRhythmMonth[];
  active_days: number;
  total_days: number;
  longest_streak: ReportStreakSpan | null;
  peak_day: ReportRhythmDay | null;
};

export type ReportAnnualMetric = {
  current: number;
  previous: number;
  change_ratio: number | null;
};

export type ReportAnnualReview = {
  sparse_comparison?: boolean;
  history?: {
    year: number;
    active_months: number;
    active_days: number;
    total_tokens: number;
    daily_average: number | null;
  }[];
  highlights?: {
    date: string;
    milestone: number | null;
    sessions: number | null;
    streak: number | null;
    tied: boolean;
  }[];
  marathon?: {
    date: string;
    source: string;
    turn_count: number;
    total_tokens: number;
    duration_minutes: number;
    project?: ReportRedactedText | null;
  } | null;
  leaders?: {
    model: ReportRedactedText;
    active_days: number;
    total_tokens: number;
    share_pct: number;
    most_days: boolean;
    most_tokens: boolean;
  }[];
  projects?: { name: ReportRedactedText; monthly_days: number[]; consecutive_years: number }[];
  monthly_models?: (ReportRedactedText | null)[];
  quiz_month?: number | null;
  quarters: { quarter: number; total_tokens: number; active_days: number }[];
  comparison: {
    start_date: string;
    end_date: string;
    total_tokens: ReportAnnualMetric;
    output_tokens: ReportAnnualMetric;
    sessions: ReportAnnualMetric;
    active_days: ReportAnnualMetric;
  } | null;
};

export type ReportCircadian = {
  weekday_hour_matrix: number[][];
  hourly_tokens: number[];
  peak_start_hour: number;
  peak_end_hour: number;
  peak_window_tokens: number;
  peak_window_pct: number;
  quiet_start_hour: number;
  quiet_end_hour: number;
  quiet_window_tokens: number;
  weekday_total_tokens: number;
  weekend_total_tokens: number;
  weekday_days: number;
  weekend_days: number;
  weekday_daily_avg: number;
  weekend_daily_avg: number;
  weekday_balance: ReportWeekdayBalanceId;
  chronotype: ReportChronotypeId;
};

export type ReportLateNightKind =
  | "deep_grind"
  | "early_inspiration"
  | "golden_dawn"
  | "golden_peak";

export type ReportLateNight = {
  latest_time: string;
  latest_hour: number;
  latest_minute: number;
  calendar_date: string;
  logical_date: string;
  late_night_days: number;
  late_night_tokens: number;
  late_night_pct: number;
  kind: ReportLateNightKind;
  source: string;
  project: string | null;
  project_alias: string | null;
};

export type ReportPersonaTrait =
  | { kind: "active_cadence"; active_days: number; total_days: number }
  | { kind: "longest_streak"; days: number }
  | { kind: "chronotype"; chronotype: ReportChronotypeId }
  | { kind: "night_owl_ratio"; night_pct: number }
  | { kind: "peak_focus_window"; start_hour: number; end_hour: number }
  | { kind: "source_diversity"; source_count: number; top_source: string; top_source_pct: number }
  | {
      kind: "model_diversity";
      model_count: number;
      top_model: ReportRedactedText;
      top_model_pct: number;
    }
  | { kind: "single_source_loyalty"; source: string; pct: number }
  | { kind: "cache_efficiency"; cache_hit_pct: number }
  | { kind: "session_depth"; avg_tokens: number; session_count: number }
  | { kind: "project_focus"; project_count: number; top_project_pct: number };

export type ReportPersonaSpectrum = {
  orchestration: number;
  depth: number;
  night_flow: number;
  cache_craft: number;
  cadence: number;
};

export type ReportPersona = {
  id: ReportPersonaId;
  secondary_id?: ReportPersonaId | null;
  traits: ReportPersonaTrait[];
  active_days: number;
  total_days: number;
  longest_streak_days: number;
  chronotype: ReportChronotypeId;
  avg_tokens_per_session: number;
  cache_hit_pct: number | null;
  source_count: number;
  model_count?: number;
  top_source?: string | null;
  top_model?: ReportRedactedText | null;
  project_count: number;
  night_pct: number;
  spectrum?: ReportPersonaSpectrum;
};

export type ReportWrappedDto = {
  top_projects: ReportProjectRank[];
  models?: ReportRedactedText[];
  rhythm: ReportRhythm | null;
  annual_review?: ReportAnnualReview;
  metrics?: ReportUsageMetrics;
  circadian: ReportCircadian | null;
  late_night: ReportLateNight | null;
  persona: ReportPersona | null;
  cards_manifest: ReportCardManifestItem[];
};

export type ReportUsageMetrics = {
  cost_leaders: { kind: "model" | "project"; name: ReportRedactedText; cost: number }[];
  response_speed: {
    source: string;
    model: ReportRedactedText;
    ttft_ms: LatencyQuantiles;
    tokens_per_second: LatencyQuantiles;
  }[];
};

export type ReportUsageChange<T> = { item: T; calls: [number, number] };

export type ReportToolSkillUsage = {
  split_date: string;
  sessions: [number, number];
  tools: ReportUsageChange<BehaviorToolCategory>[];
  skills: ReportUsageChange<ReportRedactedText>[];
};

export type WrappedReportTable = {
  labelRatio?: number;
  monthlyActivity?: boolean;
  barRatios?: number[];
  changeTrends?: ("up" | "down" | "flat" | null)[];
  highlightRowIndex?: number;
  title: string;
  columns: string[];
  rows: string[][];
};

export type ReportDto = {
  period_kind: ReportPeriodKind;
  offset: number;
  is_in_progress: boolean;
  start_date: string;
  end_date: string;
  has_data: boolean;
  totals: OverviewDto;
  days: ReportDayPoint[];
  sources: ReportShareSlice[];
  models: string[];
  insights: ReportInsight[];
  cursor_account: ReportCursorAccount | null;
  wrapped: ReportWrappedDto;
};

export type ReportSemanticStatus = "idle" | "running" | "done" | "cancelled" | "error";

export type ReportRedactedText = {
  baseline: string;
  privacy: string;
};

export type ReportSemanticFilterSummary = {
  total_user_turns: number;
  kept_user_turns: number;
  filtered_slash_commands: number;
  filtered_template_turns: number;
  filtered_mechanical_turns: number;
};

export type ReportSemanticCoverage = {
  total_sessions: number;
  ready_sessions: number;
  sampled_sessions: number;
  unready_sessions: number;
  excluded_generated_sessions: number;
  bodyless_sources: string[];
  bodyless_source_count: number;
  is_sampled: boolean;
  sample_cap: number;
  filter_summary: ReportSemanticFilterSummary;
};

export type ReportVocabularyTerm = {
  key: string;
  text: ReportRedactedText;
  count: number;
  session_count: number;
  weight_tier: number;
};

export type ReportCatchphrase = {
  id: string;
  text: ReportRedactedText;
  count: number;
  session_count: number;
};

export type ReportMentionedLanguage = {
  name: string;
  count: number;
  session_count: number;
  share_pct: number;
};

export type ReportPromptStyleId =
  | "concise_commander"
  | "detailed_architect"
  | "curious_explorer"
  | "polite_collaborator"
  | "iterative_refiner";

export type ReportPromptStyleProfile = {
  id: ReportPromptStyleId;
  avg_prompt_chars: number;
  median_prompt_chars: number;
  question_pct: number;
  polite_pct: number;
  code_block_pct: number;
  kept_turn_count: number;
  avg_turns_per_session: number;
};

export type ReportToolCount = {
  name: ReportRedactedText;
  count: number;
  session_count: number;
};

export type ReportFrequentPromptKind = "nudge" | "command" | "phrase";

export type ReportFrequentPrompt = {
  text: ReportRedactedText;
  kind: ReportFrequentPromptKind;
  count: number;
  session_count: number;
};

export type ReportSlashCommandCount = {
  command: ReportRedactedText;
  count: number;
  session_count: number;
};

export type ReportDialogueHabits = {
  total_user_turns: number;
  assistant_turn_count: number;
  nudge_turn_count: number;
  nudge_pct: number;
  slash_command_count: number;
  longest_session_turns: number;
};

export type ReportVocabularyDto = {
  top_terms: ReportVocabularyTerm[];
  catchphrases: ReportCatchphrase[];
  ai_catchphrases?: ReportCatchphrase[];
  frequent_prompts?: ReportFrequentPrompt[];
  slash_commands?: ReportSlashCommandCount[];
  dialogue_habits?: ReportDialogueHabits | null;
  languages: ReportMentionedLanguage[];
  prompt_style: ReportPromptStyleProfile;
};

export type ReportThemeDomainId =
  | "frontend_ui"
  | "backend_api"
  | "data_storage"
  | "systems_performance"
  | "testing_quality"
  | "debugging_ops"
  | "devops_build"
  | "ai_workflow"
  | "architecture_refactor"
  | "general_engineering";

export type ReportEvolutionGranularity = "none" | "quarter" | "month_week" | "month";

export type ReportThemeProjectRef = {
  name: ReportRedactedText;
  alias: string;
  session_count: number;
};

export type ReportThemeCluster = {
  id: string;
  domain: ReportThemeDomainId;
  session_count: number;
  share_pct: number;
  keywords: ReportRedactedText[];
  peak_bucket: string | null;
  peak_hour: number | null;
  projects: ReportThemeProjectRef[];
};

export type ReportThemeBucketCount = {
  theme_id: string;
  session_count: number;
};

export type ReportThemeEvolutionPoint = {
  bucket: string;
  total_sessions: number;
  dominant_theme_id: string | null;
  dominant_domain: ReportThemeDomainId | null;
  theme_counts: ReportThemeBucketCount[];
};

export type ReportThemesDto = {
  clustered_sessions: number;
  themes: ReportThemeCluster[];
  evolution_granularity: ReportEvolutionGranularity;
  evolution: ReportThemeEvolutionPoint[];
};

export type ReportDebugActKind = "setup" | "twist" | "resolution";

export type ReportDebugVerdictId =
  | "marathon_debug"
  | "root_cause_hunter"
  | "clean_breakthrough"
  | "late_night_rescue";

export type ReportDebugAct = {
  kind: ReportDebugActKind;
  turn_index: number;
  excerpt: ReportRedactedText;
};

export type ReportDebugStoryDto = {
  date: string;
  source: string;
  project: ReportRedactedText | null;
  project_alias: string | null;
  turn_count: number;
  error_signal_count: number;
  verdict_id: ReportDebugVerdictId;
  acts: ReportDebugAct[];
  candidate_count: number;
};

export type ReportHumanMomentTagId =
  | "eureka"
  | "plot_twist"
  | "soul_question"
  | "strict_constraint"
  | "humorous_banter"
  | "meltdown";

export type ReportHumanMomentItem = {
  id: string;
  tag: ReportHumanMomentTagId;
  quote: ReportRedactedText;
  date: string;
  source: string;
  project: ReportRedactedText | null;
  project_alias: string | null;
};

export type ReportHumanMomentsDto = {
  moments: ReportHumanMomentItem[];
  meltdown_moments?: ReportHumanMomentItem[];
  meltdown_count?: number;
  candidate_count: number;
};

export type ReportDistilledTheme = {
  id: string;
  domain: ReportThemeDomainId;
  session_count: number;
  share_pct: number;
  keywords: string[];
  peak_bucket: string | null;
  project_aliases: string[];
};

export type ReportDistilledEvolutionBucket = {
  bucket: string;
  total_sessions: number;
  dominant_theme_id: string | null;
  dominant_domain: ReportThemeDomainId | null;
};

export type ReportDistilledDebugAct = {
  kind: ReportDebugActKind;
  excerpt: string;
};

export type ReportDistilledDebugStory = {
  date: string;
  project_alias: string | null;
  turn_count: number;
  verdict_id: ReportDebugVerdictId;
  acts: ReportDistilledDebugAct[];
};

export type ReportDistilledHumanMoment = {
  id: string;
  tag: ReportHumanMomentTagId;
  date: string;
  project_alias: string | null;
  quote: string;
};

export type ReportUserIntent =
  | "plan_first"
  | "limit_scope"
  | "verify"
  | "investigate"
  | "simplify"
  | "review"
  | "implement";

export type ReportAnnualDialogue = {
  top_intents: { intent: ReportUserIntent; sessions: number }[];
  sessions: number;
  user_turns: number;
  question_pct: number;
  polite_pct: number;
  avg_prompt_chars: number;
  longest_session_turns: number;
  recurring_phrase: { label: string; turns: number; sessions: number } | null;
};

export type ReportDistilledPack = {
  period_key: string;
  start_date: string;
  end_date: string;
  sampled_sessions: number;
  top_terms: string[];
  catchphrases: string[];
  ai_catchphrases?: string[];
  frequent_prompts?: string[];
  slash_commands?: string[];
  languages: string[];
  prompt_style: ReportPromptStyleId | null;
  annual_dialogue?: ReportAnnualDialogue | null;
  themes: ReportDistilledTheme[];
  evolution_granularity: ReportEvolutionGranularity;
  evolution_buckets: ReportDistilledEvolutionBucket[];
  debug_story: ReportDistilledDebugStory | null;
  human_moments: ReportDistilledHumanMoment[];
};

export type ReportSemanticDto = {
  period_key: string;
  start_date: string;
  end_date: string;
  analyzer_version: number;
  from_cache: boolean;
  coverage: ReportSemanticCoverage;
  top_tools: ReportToolCount[];
  tool_skill_usage?: ReportToolSkillUsage;
  vocabulary: ReportVocabularyDto | null;
  themes: ReportThemesDto | null;
  debug_story: ReportDebugStoryDto | null;
  human_moments: ReportHumanMomentsDto | null;
  distilled_fingerprint: string;
  distilled_pack: ReportDistilledPack;
  cards_manifest: ReportCardManifestItem[];
};

export type ReportSemanticProgressDto = {
  run_id: number;
  period_key: string;
  status: ReportSemanticStatus;
  done: number;
  total: number;
  error: string;
  result: ReportSemanticDto | null;
};

export type ReportNarrativeStatus = "idle" | "running" | "done" | "cancelled" | "error";

export type ReportNarrativeCallId =
  | "themes_evolution"
  | "highlights_polish"
  | "persona_closing";

export type ReportNarrativeCallStatus = "success" | "fallback" | "cancelled";

export type ReportNarrativeDryRunCall = {
  call_id: ReportNarrativeCallId;
  prompt: string;
  estimated_input_tokens: number;
  estimated_output_tokens: number;
};

export type ReportNarrativeThemeItem = {
  id: string;
  title: string;
  summary: string;
};

export type ReportNarrativeThemesSection = {
  section_title: string;
  evolution_summary: string;
  themes: ReportNarrativeThemeItem[];
};

export type ReportNarrativeDebugAct = {
  kind: ReportDebugActKind;
  title: string;
  narration: string;
};

export type ReportNarrativeDebugStory = {
  title: string;
  subtitle: string;
  verdict_title: string;
  verdict_summary: string;
  acts: ReportNarrativeDebugAct[];
};

export type ReportNarrativeHumanMoment = {
  id: string;
  badge: string;
  note: string;
};

export type ReportNarrativeHighlightsSection = {
  debug_story: ReportNarrativeDebugStory | null;
  human_moments_title: string | null;
  human_moments_subtitle: string | null;
  human_moments: ReportNarrativeHumanMoment[];
};

export type ReportNarrativePersonaSection = {
  title: string;
  description: string;
  language_habits?: string | null;
  traits: string[];
  closing_quote: string;
};

export type ReportNarrativeCallReport = {
  call_id: ReportNarrativeCallId;
  status: ReportNarrativeCallStatus;
  error: string | null;
};

export type ReportNarrativeDto = {
  period_key: string;
  start_date: string;
  end_date: string;
  distilled_fingerprint: string;
  engine_id: string;
  model: string;
  language: string;
  from_cache: boolean;
  themes: ReportNarrativeThemesSection | null;
  highlights: ReportNarrativeHighlightsSection | null;
  persona: ReportNarrativePersonaSection | null;
  call_reports: ReportNarrativeCallReport[];
  actual_input_tokens: number;
  actual_output_tokens: number;
  actual_cost: number | null;
  actual_unpriced: boolean;
  created_at: string;
};

export type ReportNarrativePreviewDto = {
  period_key: string;
  start_date: string;
  end_date: string;
  distilled_fingerprint: string;
  has_semantic_pack: boolean;
  engine_id: string;
  model: string;
  language: string;
  writes_session_dir: boolean;
  estimated_calls: number;
  estimated_secs: number;
  estimated_input_tokens: number;
  estimated_output_tokens: number;
  estimated_cost: number | null;
  estimated_unpriced: boolean;
  dry_run_calls: ReportNarrativeDryRunCall[];
  cache_hit: boolean;
  cached: ReportNarrativeDto | null;
};

export type ReportNarrativeProgressDto = {
  run_id: number;
  period_key: string;
  status: ReportNarrativeStatus;
  completed_calls: number;
  total_calls: number;
  current_step: ReportNarrativeCallId | null;
  error: string;
  result: ReportNarrativeDto | null;
};

export type ReportNarrativeParams = {
  period: ReportPeriod;
  engine_id: string;
  model?: string;
  language?: string;
  force?: boolean;
};

export type WorkNotesRangeKind = "today" | "this_week" | "this_month" | "custom";

export type WorkNotesRange = {
  kind: WorkNotesRangeKind;
  from?: string | null;
  to?: string | null;
};

export type WorkNotesEntry = {
  title: string;
  detail: string;
  project: string;
};

export type WorkNotesFailure = {
  title: string;
  error: string;
};

export type WorkNotesDto = {
  range_kind: WorkNotesRangeKind;
  start_date: string;
  end_date: string;
  has_data: boolean;
  skipped_sparse: number;
  session_count: number;
  project_count: number;
  active_days: number;
  total_tokens: number;
  headline: string;
  entries: WorkNotesEntry[];
  closing: string;
  extra_instructions: string;
  failed_count: number;
  failures: WorkNotesFailure[];
  actual_input_tokens: number;
  actual_output_tokens: number;
  actual_cost: number | null;
  actual_unpriced: boolean;
  language?: string;
};

export type WorkNotesGate = "ok" | "confirm" | "rejected";

export type WorkNotesSessionRef = {
  source: string;
  session_id: string;
};

export type WorkNotesSessionChoice = {
  source: string;
  session_id: string;
  title: string;
  project: string;
  started_at: string;
  total_tokens: number;
  cached: boolean;
};

export type WorkNotesPreviewDto = {
  range_kind: WorkNotesRangeKind;
  start_date: string;
  end_date: string;
  session_count: number;
  skipped_sparse: number;
  gate: WorkNotesGate;
  message: string;
  estimated_calls: number;
  estimated_secs: number;
  estimated_input_tokens: number;
  estimated_cost: number | null;
  estimated_unpriced: boolean;
  cached?: WorkNotesDto | null;
  sessions?: WorkNotesSessionChoice[];
};

export type WorkNotesHistoryQuery = {
  engine?: string | null;
  page?: number | null;
  page_size?: number | null;
};

export type WorkNotesHistoryRow = {
  id: number;
  created_at: string;
  range_kind: WorkNotesRangeKind;
  start_date: string;
  end_date: string;
  engine: string;
  model: string;
  extra_instructions: string;
  session_count: number;
  headline: string;
};

export type WorkNotesHistoryPage = {
  rows: WorkNotesHistoryRow[];
  total: number;
};

export type WorkNotesJobStatus = "idle" | "running" | "done" | "cancelled" | "error";

export type WorkNotesProgressDto = {
  status: WorkNotesJobStatus;
  done: number;
  total: number;
  current_title: string;
  error: string;
  result: WorkNotesDto | null;
};

export type DetectedEngine = {
  id: string;
  program: string;
  writes_session_dir: boolean;
  installed: boolean;
  version: string | null;
};

export type RemoteSessionState = "not_logged_in" | "logged_in" | "expired" | "rejected";

/** 设置页「远程服务」。不含密码与 token：它们只在 Rust 侧存在。 */
export type RemoteServerDto = {
  base_url: string;
  account: string;
  /** 首次登录前为 null。 */
  device_id: string | null;
  device_name: string;
  state: RemoteSessionState;
  role: "admin" | "member" | null;
  expires_at: string | null;
  /** 过期或被拒时的一句中文提示。 */
  notice: string | null;
};

/** 推送区间：RFC 3339，两端都含；`sources` 为空表示全部来源。 */
export type PushRange = {
  from: string | null;
  to: string | null;
  sources: string[];
};

export type PushSessionKey = {
  source: string;
  session_id: string;
};

/** 一场没推成的会话。`skipped` 是本机读不全，`failed` 是联网失败（可重试）。 */
export type PushSessionIssue = PushSessionKey & {
  title: string;
  reason: string;
};

export type PushPreviewDto = {
  /** 这次会真正发送的会话数（不含没变化的）。 */
  sessions: number;
  events: number;
  /** 上次已推成功且内容没变、这次会跳过的会话数。 */
  unchanged_sessions: number;
  /** 这次会真正发送的消耗记录数（不含已推过的）。 */
  usage_records: number;
  /** 本机台账里已推过、这次会跳过的消耗记录数。 */
  usage_already_pushed: number;
  usage_skipped_invalid_time: number;
  estimated_bytes: number;
  /** 正文与注入原文被打码的处数。 */
  redactions: number;
  skipped: PushSessionIssue[];
  /** 「管理员可以查看你推送的全部正文」。 */
  notice: string;
};

export type PushRunInput = {
  range: PushRange;
  only: PushSessionKey[];
  include_usage: boolean;
  /** 忽略本机台账，没变化的会话也重推。 */
  force: boolean;
};

export type PushOutcome = {
  sessions_succeeded: number;
  /** 与上次推成功时内容一致而没有重复发送的会话数。 */
  sessions_unchanged: number;
  failed: PushSessionIssue[];
  skipped: PushSessionIssue[];
  usage_inserted: number;
  usage_duplicates: number;
  /** 本机台账里已推过而没有重复发送的消耗记录数。 */
  usage_unchanged: number;
  usage_skipped_invalid_time: number;
  usage_error: string | null;
  /** 途中服务端不再认这次登录。 */
  login_required: boolean;
};

export type PushProgress = {
  done: number;
  total: number;
  title: string;
};

export type PushHistoryEntry = {
  at: string;
  from: string | null;
  to: string | null;
  sources: string[];
  sessions_succeeded: number;
  sessions_failed: number;
  sessions_skipped: number;
  usage_inserted: number;
  usage_duplicates: number;
  usage_failed: boolean;
  /** 每日自动推送发起的。 */
  automatic?: boolean;
};

/** 设置页「每日自动推送」。 */
export type AutoPushDto = {
  enabled: boolean;
  /** 本机日历日 YYYY-MM-DD：这一天（含）之前都已推完；还没推过为 null。 */
  pushed_through: string | null;
  last_attempt_at: string | null;
  /** 最近一次没推干净的原因。 */
  last_error: string | null;
  /** 自动推送跳过的项目路径前缀。手动推送不看。 */
  excluded_prefixes: string[];
  session_state: RemoteSessionState;
  /** 开着但登录不可用时的提示：自动推送不会运行。 */
  login_notice: string | null;
};

export interface NetworkConfig {
  proxy: string | null;
  no_proxy: string | null;
  root_certificate: string | null;
}

export interface AttributedCommit {
  hash: string;
  authored_at: string;
  additions: number;
  deletions: number;
  path_overlap: boolean;
}

export interface AttributionTotals {
  commits: number;
  additions: number;
  deletions: number;
}

export interface AttributionGroup {
  name: string;
  totals: AttributionTotals;
}

export interface AttributionSummary {
  total: AttributionTotals;
  by_project: AttributionGroup[];
  by_source: AttributionGroup[];
}

export type SessionTrashTargetRef = {
  source: string;
  session_id: string;
};

export type SessionTrashSkipReason =
  | "readonly_database"
  | "no_standalone_files"
  | "unsupported_source"
  | "file_unavailable"
  | "active_write"
  | "locked"
  | "shared_file"
  | "untrusted_path"
  | "other";

export type SessionTrashEligibility = {
  source: string;
  session_id: string;
  eligible: boolean;
  skip_reason?: SessionTrashSkipReason | null;
  reason_text?: string | null;
};

export type SessionTrashSkippedSummary = {
  readonly_database: number;
  no_standalone_files: number;
  active_write: number;
  locked: number;
  file_unavailable: number;
  shared_file: number;
  other: number;
};

export type SessionTrashCandidate = {
  source: string;
  session_id: string;
  title: string;
  project: string;
  total_tokens: number;
  file_count: number;
  total_bytes: number;
  target_paths: string[];
};

export type SessionTrashSkippedItem = {
  source: string;
  session_id: string;
  title: string;
  reason: SessionTrashSkipReason;
  reason_text: string;
};

export type SessionTrashSourceCount = {
  source: string;
  count: number;
  total_bytes: number;
};

export type SessionTrashQuickSelectResult = {
  max_tokens: number;
  eligible: SessionTrashCandidate[];
  skipped: SessionTrashSkippedSummary;
  truncated: boolean;
};

export type SessionTrashPreviewDto = {
  eligible: SessionTrashCandidate[];
  skipped: SessionTrashSkippedItem[];
  by_source: SessionTrashSourceCount[];
  total_files: number;
  total_bytes: number;
  total_tokens: number;
};

export type SessionTrashStatus = "moving" | "ready" | "restoring" | "partial_rollback";

export type TrashedItemKind = "file" | "directory";

export type TrashedSessionItemDto = {
  original_path: string;
  kind: TrashedItemKind;
  byte_size: number;
  original_mtime?: string | null;
};

export type TrashedSessionDto = {
  entry_id: string;
  source: string;
  session_id: string;
  trashed_at: string;
  status: SessionTrashStatus;
  planned_count: number;
  total_bytes: number;
  total_tokens: number;
  project: string;
  original_paths: string[];
  items: TrashedSessionItemDto[];
};

export type SessionTrashListDto = {
  entries: TrashedSessionDto[];
  trash_root: string;
  pure_file_sources: string[];
  disabled_source_reasons: Record<string, string>;
};

export type MoveSessionsToTrashResult = {
  moved_count: number;
  moved_files: number;
  moved_bytes: number;
  archived_usage_records: number;
  entries: TrashedSessionDto[];
};

export type RestoreTrashedSessionResult = {
  source: string;
  session_id: string;
  restored_paths: string[];
  records_written: number;
};

export type ClaudeRelocatePreviewRequest = {
  source_project_path: string;
  target_project_path: string;
  source_storage_dir?: string | null;
};

export type ClaudeRelocatePreviewDto = {
  source_project_path: string;
  target_project_path: string;
  source_storage_dir: string;
  target_storage_dir: string;
  affected_sessions: number;
  file_count: number;
  jsonl_file_count: number;
  total_bytes: number;
  usage_record_count: number;
  archived_usage_record_count: number;
  confirm_token: string;
  remote_server_configured: boolean;
  remote_fingerprint_warning?: string | null;
};

export type ClaudeRelocateConfirmRequest = {
  source_project_path: string;
  target_project_path: string;
  source_storage_dir?: string | null;
  confirm_token: string;
};

export type ClaudeRelocateTableCounts = {
  ingested_files: number;
  usage_records: number;
  archived_usage_records: number;
  conversation_sessions: number;
  conversation_session_files: number;
  conversation_files: number;
  usage_rollup_rows: number;
};

export type ClaudeRelocateResultDto = {
  source_project_path: string;
  target_project_path: string;
  source_storage_dir: string;
  target_storage_dir: string;
  backup_dir: string;
  affected_sessions: number;
  file_count: number;
  total_bytes: number;
  rewritten_jsonl_files: number;
  rewritten_index_file: boolean;
  table_counts: ClaudeRelocateTableCounts;
};

export type TerminalPlatform = "macos" | "windows" | "linux";

export type TerminalOptionDto = {
  id: string;
  label: string;
  available: boolean;
  detected_path?: string | null;
  manual_paste_required?: boolean;
};

export type TerminalPrefsView = {
  platform: TerminalPlatform;
  preferred_terminal: string | null;
  effective_terminal: string | null;
  terminals: TerminalOptionDto[];
};

export type CodexProviderResolutionStatus = "matched" | "overridden" | "unavailable";

export type CodexProviderResolutionDto = {
  status: CodexProviderResolutionStatus;
  rollout_provider: string;
  current_provider: string;
};

export type SessionResumeDto = {
  command: string | null;
  unavailable_reason?: string | null;
  codex_provider?: CodexProviderResolutionDto | null;
  wsl_distro?: string | null;
};

export type OpenTerminalResultDto = {
  terminal_id: string;
  terminal_name: string;
  command: string;
  manual_paste_required?: boolean;
  codex_provider?: CodexProviderResolutionDto | null;
};

export type SessionCarryMode = "pure_file" | "opencode_cli";

export type SessionCarryTargetOptionDto = {
  target: string;
  available: boolean;
  mode: SessionCarryMode;
  unavailable_reason?: string | null;
};

export type SessionCarryStatsDto = {
  message_count: number;
  user_message_count: number;
  assistant_message_count: number;
  shell_call_count: number;
  tool_note_count: number;
  image_count: number;
  truncated_tool_results: number;
  dropped_thinking_count: number;
};

export type SessionCarryPreviewDto = {
  source: string;
  source_session_id: string;
  target: string;
  target_mode: SessionCarryMode;
  title: string;
  cwd: string;
  target_root?: string | null;
  stats: SessionCarryStatsDto;
  already_carried_session_id?: string | null;
  source_fingerprint: string;
  warnings: string[];
};

export type SessionCarryResultDto = {
  source: string;
  source_session_id: string;
  target: string;
  target_mode: SessionCarryMode;
  target_session_id: string;
  target_path?: string | null;
  cwd: string;
  cached: boolean;
  resume: SessionResumeDto;
  stats: SessionCarryStatsDto;
};
