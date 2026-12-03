import type {
  AccountView,
  AuditLogView,
  CreatedServiceKey,
  LoginTokenView,
  Role,
  ServiceKeyView,
  AdminProject,
  ApiErrorBody,
  BehaviorReport,
  CoverageView,
  DeviceView,
  LoginResponse,
  MergeProjectResponse,
  PricingOverview,
  Project,
  ProjectDetail,
  RecomputeResponse,
  SessionDetail,
  SessionListResponse,
  SetTeamPriceResponse,
  SummaryResponse,
  AlertSettings,
  NoiseRow,
  WebhookView,
  BudgetView,
  UsageComposition,
  UsageResponse,
  WorkTimelineResponse,
} from "./types";

/** 与 `crates/push-protocol` 的 `PROTOCOL_VERSION` 一致；登录请求要带。 */
const PROTOCOL_VERSION = 1;

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly reason?: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

/** 网页自己抛出的失败。带上稳定 code，文案由当前语言映射；服务端 `ApiError` 原样留下。 */
export function clientFailure(code: string, caught: unknown): ApiError {
  if (caught instanceof ApiError) return caught;
  const message = caught instanceof Error ? caught.message : "";
  return new ApiError(0, code, message);
}

export interface ScopeParams {
  accountId?: number;
  projectId?: number;
  /** RFC 3339，含。 */
  from?: string;
  /** RFC 3339，不含。 */
  to?: string;
}

export type SummaryGrain = "hour" | "day" | "week" | "month";

export interface SessionFilters {
  q?: string;
  source?: string;
  model?: string;
}

export function toQueryString(
  params: Record<string, string | number | boolean | undefined>,
): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined) search.set(key, String(value));
  }
  const text = search.toString();
  return text ? `?${text}` : "";
}

export interface Api {
  login(account: string, password: string): Promise<LoginResponse>;
  me(): Promise<AccountView>;
  logout(): Promise<void>;
  changePassword(accountId: number, current: string, next: string): Promise<void>;
  loginTokens(accountId: number): Promise<LoginTokenView[]>;
  revokeToken(accountId: number, tokenId: number): Promise<void>;
  revokeDevice(accountId: number, deviceId: string): Promise<void>;
  reactivate(accountId: number): Promise<AccountView>;
  setRole(accountId: number, role: Role): Promise<AccountView>;
  resetPassword(accountId: number, password: string): Promise<AccountView>;
  serviceKeys(): Promise<ServiceKeyView[]>;
  createServiceKey(name: string, expiresAt: string | null): Promise<CreatedServiceKey>;
  revokeServiceKey(id: number): Promise<void>;
  auditLogs(before?: number): Promise<AuditLogView[]>;
  accounts(): Promise<AccountView[]>;
  createMember(account: string, password: string): Promise<AccountView>;
  deactivate(accountId: number): Promise<AccountView>;
  devices(accountId: number): Promise<DeviceView[]>;
  coverage(): Promise<CoverageView[]>;
  summary(
    scope: ScopeParams,
    tzOffsetMinutes: number,
    grain?: SummaryGrain,
  ): Promise<SummaryResponse>;
  /** `generatedByWorkNotes`：`true` 只看「码表生成」的，`false` 排除它们，不传不过滤。 */
  sessions(
    scope: ScopeParams,
    limit: number,
    offset: number,
    generatedByWorkNotes?: boolean,
    filters?: SessionFilters,
  ): Promise<SessionListResponse>;
  exportSessions(filters?: SessionFilters): Promise<SessionListResponse>;
  noise(scope: ScopeParams): Promise<NoiseRow[]>;
  alertSettings(): Promise<AlertSettings>;
  saveBudget(monthlyUsd: number, projectId?: number): Promise<BudgetView>;
  saveWebhook(provider: string, url: string): Promise<WebhookView>;
  testAlert(provider: string, url: string, projectId?: number): Promise<{ budget: unknown; weekly: unknown }>;
  sessionDetail(id: number): Promise<SessionDetail>;
  deleteSession(id: number): Promise<void>;
  project(id: number, scope: ScopeParams, tzOffsetMinutes: number): Promise<ProjectDetail>;
  adminProjects(): Promise<AdminProject[]>;
  renameProject(id: number, name: string): Promise<Project>;
  mergeProject(id: number, intoProjectId: number): Promise<MergeProjectResponse>;
  usage(
    scope: ScopeParams,
    limit: number,
    offset: number,
    filters?: { source?: string; model?: string; costSource?: string },
  ): Promise<UsageResponse>;
  composition(scope: ScopeParams): Promise<UsageComposition>;
  behavior(scope: ScopeParams): Promise<BehaviorReport>;
  workTimeline(scope: ScopeParams & { source?: string }, tzOffsetMinutes: number): Promise<WorkTimelineResponse>;
  pricing(): Promise<PricingOverview>;
  setPrice(body: {
    model: string;
    provider?: string;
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
  }): Promise<SetTeamPriceResponse>;
  deletePrice(id: number): Promise<RecomputeResponse>;
  recomputePricing(): Promise<RecomputeResponse>;
  refreshPriceSnapshot(): Promise<RecomputeResponse & { snapshot: PricingOverview["snapshot"] }>;
}

export interface ApiOptions {
  getToken: () => string | null;
  /** 服务端明确说 token 无效（401）时调用，用来回到登录页。登录请求本身的 401 不触发。 */
  onUnauthorized: () => void;
  fetchFn?: typeof fetch;
}

async function errorOf(response: Response): Promise<ApiError> {
  let body: Partial<ApiErrorBody> = {};
  try {
    body = (await response.json()) as Partial<ApiErrorBody>;
  } catch {
    // 不是 JSON（例如反向代理的错误页）：用状态码兜底。
  }
  return new ApiError(
    response.status,
    body.code ?? "unknown",
    body.message ?? `请求失败（HTTP ${response.status}）`,
    body.reason,
  );
}

export function createApi(options: ApiOptions): Api {
  const doFetch = options.fetchFn ?? ((...args) => fetch(...args));

  async function request<T>(
    method: string,
    path: string,
    body?: unknown,
    authenticated = true,
  ): Promise<T> {
    const headers: Record<string, string> = {};
    const token = options.getToken();
    if (authenticated && token) headers.authorization = `Bearer ${token}`;
    if (body !== undefined) headers["content-type"] = "application/json";
    let response: Response;
    try {
      response = await doFetch(path, {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
      });
    } catch {
      throw new ApiError(0, "network", "连不上服务，请检查网络后重试");
    }
    if (!response.ok) {
      const error = await errorOf(response);
      if (response.status === 401 && authenticated) options.onUnauthorized();
      throw error;
    }
    // 删除成功是 204，没有响应体。
    if (response.status === 204) return undefined as T;
    return (await response.json()) as T;
  }

  const scopeQuery = (scope: ScopeParams & { source?: string }) => ({
    account_id: scope.accountId,
    project_id: scope.projectId,
    from: scope.from,
    to: scope.to,
    source: scope.source,
  });

  const filterQuery = (filters?: SessionFilters) => ({
    q: filters?.q?.trim() || undefined,
    source: filters?.source?.trim() || undefined,
    model: filters?.model?.trim() || undefined,
  });

  return {
    login: (account, password) =>
      request(
        "POST",
        "/api/v1/login",
        { protocol_version: PROTOCOL_VERSION, account, password },
        false,
      ),
    me: () => request("GET", "/api/v1/me"),
    logout: () => request("POST", "/api/v1/logout"),
    changePassword: (id, current, next) => request("PUT", `/api/v1/accounts/${id}/password`, {
      current_password: current, new_password: next,
    }),
    loginTokens: (id) => request("GET", `/api/v1/accounts/${id}/tokens`),
    revokeToken: (id, tokenId) => request("DELETE", `/api/v1/accounts/${id}/tokens/${tokenId}`),
    revokeDevice: (id, deviceId) => request("DELETE", `/api/v1/accounts/${id}/devices/${encodeURIComponent(deviceId)}`),
    reactivate: (id) => request("POST", `/api/v1/admin/accounts/${id}/reactivate`),
    setRole: (id, role) => request("PUT", `/api/v1/admin/accounts/${id}/role`, { role }),
    resetPassword: (id, password) => request("PUT", `/api/v1/admin/accounts/${id}/password`, { password }),
    serviceKeys: () => request("GET", "/api/v1/admin/service-keys"),
    createServiceKey: (name, expiresAt) => request("POST", "/api/v1/admin/service-keys", { name, expires_at: expiresAt }),
    revokeServiceKey: (id) => request("DELETE", `/api/v1/admin/service-keys/${id}`),
    auditLogs: (before) => request("GET", `/api/v1/admin/audit-logs${toQueryString({ before })}`),
    accounts: () => request("GET", "/api/v1/admin/accounts"),
    createMember: (account, password) =>
      request("POST", "/api/v1/admin/accounts", { account, password }),
    deactivate: (accountId) => request("POST", `/api/v1/admin/accounts/${accountId}/deactivate`),
    devices: (accountId) => request("GET", `/api/v1/accounts/${accountId}/devices`),
    coverage: () => request("GET", "/api/v1/admin/coverage"),
    summary: (scope, tzOffsetMinutes, grain) =>
      request(
        "GET",
        `/api/v1/usage/summary${toQueryString({
          ...scopeQuery(scope),
          tz_offset_minutes: tzOffsetMinutes,
          grain,
        })}`,
      ),
    sessions: (scope, limit, offset, generatedByWorkNotes, filters) =>
      request(
        "GET",
        `/api/v1/sessions${toQueryString({
          ...scopeQuery(scope),
          limit,
          offset,
          generated_by_work_notes: generatedByWorkNotes,
          ...filterQuery(filters),
        })}`,
      ),
    exportSessions: (filters) =>
      request("GET", `/api/v1/sessions/export${toQueryString(filterQuery(filters))}`),
    noise: (scope) => request("GET", `/api/v1/sessions/noise${toQueryString(scopeQuery(scope))}`),
    alertSettings: async () => {
      const [budgets, webhooks] = await Promise.all([
        request<BudgetView[]>("GET", "/api/v1/admin/budgets"),
        request<WebhookView[]>("GET", "/api/v1/admin/alerts/webhooks"),
      ]);
      return { budgets, webhooks };
    },
    saveBudget: (monthlyUsd, projectId) =>
      request("PUT", "/api/v1/admin/budgets", {
        monthly_usd: monthlyUsd,
        project_id: projectId ?? null,
      }),
    saveWebhook: (provider, url) =>
      request("POST", "/api/v1/admin/alerts/webhooks", { provider, url }),
    testAlert: (provider, url, projectId) =>
      request("POST", "/api/v1/admin/alerts/test", {
        provider,
        url,
        project_id: projectId ?? null,
      }),
    sessionDetail: (id) => request("GET", `/api/v1/sessions/${id}`),
    deleteSession: (id) => request("DELETE", `/api/v1/sessions/${id}`),
    project: (id, scope, tzOffsetMinutes) =>
      request(
        "GET",
        `/api/v1/projects/${id}${toQueryString({ ...scopeQuery(scope), tz_offset_minutes: tzOffsetMinutes })}`,
      ),
    adminProjects: () => request("GET", "/api/v1/admin/projects"),
    renameProject: (id, name) => request("PUT", `/api/v1/admin/projects/${id}`, { name }),
    mergeProject: (id, intoProjectId) =>
      request("POST", `/api/v1/admin/projects/${id}/merge`, { into_project_id: intoProjectId }),
    usage: (scope, limit, offset, filters) =>
      request(
        "GET",
        `/api/v1/usage${toQueryString({
          ...scopeQuery(scope),
          limit,
          offset,
          source: filters?.source,
          model: filters?.model,
          unified_cost_source: filters?.costSource,
        })}`,
      ),
    composition: (scope) => request("GET", `/api/v1/usage/composition${toQueryString(scopeQuery(scope))}`),
    behavior: (scope) => request("GET", `/api/v1/sessions/behavior${toQueryString(scopeQuery(scope))}`),
    workTimeline: (scope, tzOffsetMinutes) =>
      request(
        "GET",
        `/api/v1/work-timeline${toQueryString({
          ...scopeQuery(scope),
          tz_offset_minutes: tzOffsetMinutes,
        })}`,
      ),
    pricing: () => request("GET", "/api/v1/admin/pricing"),
    setPrice: (body) => request("PUT", "/api/v1/admin/pricing/prices", body),
    deletePrice: (id) => request("DELETE", `/api/v1/admin/pricing/prices/${id}`),
    recomputePricing: () => request("POST", "/api/v1/admin/pricing/recompute"),
    refreshPriceSnapshot: () => request("POST", "/api/v1/admin/pricing/snapshot/refresh"),
  };
}
