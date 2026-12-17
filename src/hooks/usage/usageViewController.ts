import { heatmapFilter } from "../../lib/calendar";
import {
  clearDimensionFilters as clearAllDimensions,
  removeFilterChip as removeExplicitFilterChip,
  type FilterChip,
} from "../../lib/filterChips";
import { normalizeAliasPrices } from "../../lib/priceAlias";
import { customRangeFilter, humanStatus, previousFilter, rangeFromPreset } from "../../lib/format";
import {
  dropAllLentDimensions,
  dropLentDimension,
  dropLentRange,
  effectiveViewScope,
  mergeLentFilter,
  removeLentChip,
  withExplicitDimension,
  type LentDimensionKind,
  type LentFilterOrigin,
  type LentFilterPatch,
  type LentFilterState,
} from "../../lib/lentFilters";
import {
  cacheRebuildDoneStatus,
  cacheRebuildFailedStatus,
  cacheRebuildRunningStatus,
  ingestFailureStatus,
  purgeRunningStatus,
  usageProgressStatus,
  usageRunningStatus,
  usageStageStatus,
} from "../../lib/ingestStatus";
import {
  createEwmaByteRate,
  estimateRemainingSeconds,
  PROGRESS_REVEAL_DELAY_MS,
  progressPercent,
  recordByteProgress,
} from "../../lib/progressEta";
import { sanitizeHiddenOfficialProviders } from "../../lib/overviewLayout";
import {
  popRangeHistory,
  pushRangeHistory,
  rangeSnapshot,
  sameRange,
  type RangeSnapshot,
} from "../../lib/rangeHistory";
import { hashForConversation, worktimeHashForDay } from "../../lib/viewHash";
import type {
  ApplicationAnalyticsDto,
  BillingWindowsDto,
  BudgetConfig,
  BudgetStatusDto,
  CodeVolumeSummary,
  ConversationFocus,
  CursorAccountUsageDto,
  CursorSessionSummaryDto,
  Filter,
  FilterOptions,
  Grain,
  IngestIssue,
  IngestReport,
  NamedAmount,
  OfficialQuotaDto,
  OverviewDto,
  PriceTable,
  ProviderAnalyticsDto,
  SeriesPoint,
  SessionRow,
  SourceDiagnostic,
  TrayNavigationTarget,
  UsageIngestProgressDto,
  View,
} from "../../types";
import { emptyFilter } from "./constants";
import { LegacyQuotaVisibilityMigrator } from "./legacyQuotaVisibility";
import type { IngestRunOptions, UsageBackend } from "./usageBackend";
import {
  createFreshnessEntry,
  CURSOR_OVERLAY_VIEW_SET,
  DEFAULT_RANGE_PRESET,
  emptyViewScope,
  evictCursorOverlayViews,
  evictIdleViews,
  filtersEqual,
  initialViewScopes,
  isEntryFresh,
  LOCAL_ONLY_VIEWS,
  retainedDerivedFieldsForView,
  scopesEqual,
  stampHydratedViews,
  syncSharedFilters,
  VIEW_DEPENDENCIES,
  viewsInvalidatedBy,
  viewsWarmedBy,
  type FreshnessRevisions,
  type ViewFreshnessMap,
  type ViewScope,
} from "./viewFreshness";
import { t } from "../../i18n/index";
import type { TokenDisplayBasis } from "../../lib/tokenDisplayBasis";

export {
  emptyViewScope,
  filtersEqual,
  initialViewScopes,
  scopesEqual,
  syncSharedFilters,
  viewsInvalidatedBy,
  viewsWarmedBy,
  type FreshnessRevisions,
  type ViewScope,
};

const OVERVIEW_TOP_SESSIONS_LIMIT = 8;
const OFFICIAL_QUOTA_REFRESH_COOLDOWN_MS = 60_000;

type StateUpdater<T> = T | ((prev: T) => T);

function resolveUpdater<T>(current: T, next: StateUpdater<T>): T {
  return typeof next === "function" ? (next as (prev: T) => T)(current) : next;
}

export type UsageControllerSnapshot = {
  view: View;
  filter: Filter;
  explicitFilter: Filter;
  lentFilter: LentFilterState | null;
  preset: string;
  grain: Grain;
  options: FilterOptions;
  overview: OverviewDto | null;
  billingWindows: BillingWindowsDto | null;
  officialQuota: OfficialQuotaDto | null;
  officialQuotaError: string | null;
  cursorAccountUsage: CursorAccountUsageDto | null;
  previous: OverviewDto | null;
  trend: SeriesPoint[];
  heatmap: SeriesPoint[];
  heatmapRange: { from: string; to: string };
  applicationAnalytics: ApplicationAnalyticsDto | null;
  providerAnalytics: ProviderAnalyticsDto | null;
  models: NamedAmount[];
  projects: NamedAmount[];
  breakdown: NamedAmount[];
  sessions: SessionRow[];
  prices: PriceTable;
  budgetStatus: BudgetStatusDto | null;
  diagnostics: SourceDiagnostic[];
  codeVolume: CodeVolumeSummary | null;
  codeVolumeLoading: boolean;
  cursorSessionSummary: CursorSessionSummaryDto | null;
  cursorSessionLoading: boolean;
  loading: boolean;
  updatedAt: string | null;
  viewHasData: boolean;
  sessionsRevision: number;
  pricingRevision: number;
  cursorAccountRevision: number;
  restoreRevision: number;
  cursorAccountRefreshError: string | null;
  conversationFocus: ConversationFocus | null;
  conversationsResetKey: number;
  worktimeDay: string | null;
  worktimeNavigationKey: number;
  savingBudget: boolean;
  lastIngestReport: IngestReport | null;
  conversationIssues: IngestIssue[];
  busy: boolean;
  ingestProgressVisible: boolean;
  ingestProgressPercent: number | null;
  rebuilding: string | null;
  purging: string | null;
  status: string;
  connected: boolean;
  canGoBack: boolean;
};

type InternalState = Omit<
  UsageControllerSnapshot,
  "filter" | "explicitFilter" | "lentFilter" | "preset" | "breakdown" | "viewHasData"
>;

export type UsageControllerOptions = {
  backend: UsageBackend;
  initialView?: View;
  initialPreset?: string;
  initialConversationFocus?: ConversationFocus | null;
  initialWorktimeDay?: string | null;
  initialTokenBasis?: TokenDisplayBasis;
  storage?: Storage | null;
  onSyncLocationHash?: (hash: string) => void;
  onClearSessionDetailCache?: () => void;
  onBeginUsageStage?: () => void;
  onPublishUsageStatus?: (text: string) => void;
};

function defaultControllerStorage(): Storage | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage : null;
  } catch {
    return null;
  }
}

function deriveSnapshot(
  state: InternalState,
  viewScopes: Record<View, ViewScope>,
  lentFilter: LentFilterState | null,
  hydratedViews: ReadonlySet<View>,
): UsageControllerSnapshot {
  const activeLent = lentFilter && lentFilter.view === state.view ? lentFilter : null;
  const baseScope = viewScopes[state.view];
  const { filter, preset } = effectiveViewScope(baseScope, state.view, activeLent);
  const breakdown = state.view === "project" ? state.projects : state.models;
  return {
    ...state,
    filter,
    explicitFilter: baseScope.filter,
    lentFilter: activeLent,
    preset,
    breakdown,
    viewHasData: hydratedViews.has(state.view),
  };
}

type StoredStatus =
  | { mode: "usage"; label: string; report: IngestReport }
  | { mode: "plain"; render: () => string; text: string };

export class UsageViewController {
  private readonly backend: UsageBackend;
  private readonly legacyQuotaVisibility: LegacyQuotaVisibilityMigrator;
  private readonly onSyncLocationHash: (hash: string) => void;
  private readonly onClearSessionDetailCache: () => void;
  private onBeginUsageStage: () => void;
  private onPublishUsageStatus: (text: string) => void;
  private onRelocalizeUsage: (previous: string, next: string) => void;
  private statusRender: StoredStatus | null = null;
  private renderedUsage = "";
  private readonly listeners = new Set<() => void>();

  private viewScopes: Record<View, ViewScope>;
  private lentFilter: LentFilterState | null = null;
  private rangeHistory: RangeSnapshot[] = [];
  private hydratedViews = new Set<View>();
  private freshness: ViewFreshnessMap = {};
  private revisions: FreshnessRevisions = { data: 0, pricing: 0, cursor: 0 };
  private optionsEpoch = -1;
  private requestGeneration = 0;
  private wideRefreshGeneration: number | null = null;
  private cursorRefreshInflight: Promise<void> | null = null;
  private ingestOperationInFlight = false;
  private reclaimedActiveView = false;
  private quotaVisibilityGeneration = 0;
  private lastOfficialQuotaRefreshAt: number | null = null;
  private tokenBasis: TokenDisplayBasis;

  private state: InternalState;
  private snapshot: UsageControllerSnapshot;

  constructor(options: UsageControllerOptions) {
    this.backend = options.backend;
    this.tokenBasis = options.initialTokenBasis ?? "with_cache";
    const storage = options.storage === undefined ? defaultControllerStorage() : options.storage;
    this.legacyQuotaVisibility = new LegacyQuotaVisibilityMigrator(storage);
    this.onSyncLocationHash = options.onSyncLocationHash ?? (() => undefined);
    this.onClearSessionDetailCache = options.onClearSessionDetailCache ?? (() => undefined);
    this.onBeginUsageStage = options.onBeginUsageStage ?? (() => undefined);
    this.onPublishUsageStatus =
      options.onPublishUsageStatus ??
      ((text: string) => {
        this.patch({ status: text });
      });
    this.onRelocalizeUsage = (previous, next) => {
      if (this.state.status === previous) {
        this.patch({ status: next });
      }
    };
    const initialView = options.initialView ?? "overview";
    this.viewScopes = initialViewScopes(options.initialPreset ?? DEFAULT_RANGE_PRESET);
    const heat = heatmapFilter(emptyFilter);
    this.state = {
      view: initialView,
      grain: "day",
      options: { sources: [], models: [], projects: [], providers: [] },
      overview: null,
      billingWindows: null,
      officialQuota: null,
      officialQuotaError: null,
      cursorAccountUsage: null,
      previous: null,
      trend: [],
      heatmap: [],
      heatmapRange: { from: heat.fromDate, to: heat.toDate },
      applicationAnalytics: null,
      providerAnalytics: null,
      models: [],
      projects: [],
      sessions: [],
      prices: { prices: [] },
      budgetStatus: null,
      diagnostics: [],
      codeVolume: null,
      codeVolumeLoading: initialView === "cursor",
      cursorSessionSummary: null,
      cursorSessionLoading: initialView === "cursor-sessions",
      loading: !LOCAL_ONLY_VIEWS.has(initialView),
      updatedAt: null,
      sessionsRevision: 0,
      pricingRevision: 0,
      cursorAccountRevision: 0,
      restoreRevision: 0,
      cursorAccountRefreshError: null,
      conversationFocus: options.initialConversationFocus ?? null,
      conversationsResetKey: 0,
      worktimeDay: options.initialWorktimeDay ?? null,
      worktimeNavigationKey: 0,
      savingBudget: false,
      lastIngestReport: null,
      conversationIssues: [],
      busy: false,
      ingestProgressVisible: false,
      ingestProgressPercent: null,
      rebuilding: null,
      purging: null,
      status: t("正在连接…"),
      connected: false,
      canGoBack: false,
    };
    this.snapshot = deriveSnapshot(this.state, this.viewScopes, this.lentFilter, this.hydratedViews);
  }

  private activeScope(view: View = this.state.view): ViewScope {
    return effectiveViewScope(this.viewScopes[view], view, this.lentFilter);
  }

  private resetLentOnLeave(nextView: View): void {
    if (nextView === this.state.view) {
      return;
    }
    this.lentFilter = null;
    if (this.rangeHistory.length > 0) {
      this.rangeHistory = [];
      this.state = { ...this.state, canGoBack: false };
    }
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getSnapshot = (): UsageControllerSnapshot => this.snapshot;

  private emit(): void {
    this.snapshot = deriveSnapshot(this.state, this.viewScopes, this.lentFilter, this.hydratedViews);
    for (const listener of this.listeners) {
      listener();
    }
  }

  private patch(update: Partial<InternalState>): void {
    this.state = { ...this.state, ...update };
    this.emit();
  }

  reportError = (error: unknown): void => {
    this.statusRender = null;
    this.patch({ status: humanStatus(error) });
  };

  setCatalogStatusHandlers = (handlers: {
    beginUsageStage: () => void;
    publishUsageStatus: (text: string) => void;
    relocalizeUsage: (previous: string, next: string) => void;
  }): void => {
    this.onBeginUsageStage = handlers.beginUsageStage;
    this.onPublishUsageStatus = handlers.publishUsageStatus;
    this.onRelocalizeUsage = handlers.relocalizeUsage;
  };

  relocalizeStatus = (): void => {
    const stored = this.statusRender;
    if (!stored) {
      return;
    }
    if (stored.mode === "usage") {
      const previous = this.renderedUsage;
      const next = usageStageStatus(stored.label, stored.report);
      this.renderedUsage = next;
      this.onRelocalizeUsage(previous, next);
      return;
    }
    const next = stored.render();
    if (this.state.status !== stored.text) {
      return;
    }
    stored.text = next;
    this.patch({ status: next });
  };

  private showPlain(render: () => string, extra?: Partial<InternalState>): void {
    const text = render();
    this.statusRender = { mode: "plain", render, text };
    this.patch({ status: text, ...extra });
  }

  private showUsageDone(label: string, report: IngestReport): void {
    this.statusRender = { mode: "usage", label, report };
    this.renderedUsage = usageStageStatus(label, report);
    this.onPublishUsageStatus(this.renderedUsage);
  }

  setStatus = (next: StateUpdater<string>): void => {
    this.patch({ status: resolveUpdater(this.state.status, next) });
  };

  setPrices = (next: StateUpdater<PriceTable>): void => {
    this.patch({ prices: resolveUpdater(this.state.prices, next) });
  };

  setOfficialQuota = (next: StateUpdater<OfficialQuotaDto | null>): void => {
    const resolved = resolveUpdater(this.state.officialQuota, next);
    this.patch({
      officialQuota: resolved,
      ...(resolved !== null ? { officialQuotaError: null } : {}),
    });
  };

  setHiddenOfficialProviders = async (hiddenProviders: readonly string[]): Promise<void> => {
    const sanitized = sanitizeHiddenOfficialProviders(hiddenProviders);
    const prevHidden = this.state.officialQuota?.hidden_providers ?? [];
    const generation = ++this.quotaVisibilityGeneration;
    if (this.state.officialQuota) {
      this.patch({
        officialQuota: {
          ...this.state.officialQuota,
          hidden_providers: sanitized,
        },
      });
    }
    try {
      const saved = await this.backend.patchOfficialQuotaConfig({
        hidden_providers: sanitized,
      });
      if (generation === this.quotaVisibilityGeneration && this.state.officialQuota) {
        this.patch({
          officialQuota: {
            ...this.state.officialQuota,
            hidden_providers: saved.hidden_providers,
            alerts_enabled: saved.alerts_enabled,
          },
        });
      }
    } catch (error) {
      if (generation === this.quotaVisibilityGeneration && this.state.officialQuota) {
        this.patch({
          officialQuota: {
            ...this.state.officialQuota,
            hidden_providers: prevHidden,
          },
        });
      }
      this.reportError(error);
    }
  };

  private reconcileLegacyOfficialProviders(quota: OfficialQuotaDto): Promise<OfficialQuotaDto> {
    return this.legacyQuotaVisibility.reconcile(quota, (patch) =>
      this.backend.patchOfficialQuotaConfig(patch),
    );
  }

  setConversationIssues = (issues: IngestIssue[]): void => {
    this.patch({ conversationIssues: issues });
  };

  bumpSessionsRevision = (): void => {
    this.patch({ sessionsRevision: this.state.sessionsRevision + 1 });
  };

  setConversationFocus = (focus: ConversationFocus | null): void => {
    this.patch({
      conversationFocus: focus,
      ...(focus === null ? { conversationsResetKey: this.state.conversationsResetKey + 1 } : {}),
    });
  };

  clearConversationFocus = (): void => {
    this.patch({ conversationFocus: null });
  };

  openWorktimeTarget = (day: string): void => {
    const hash = worktimeHashForDay(day);
    if (!hash) {
      return;
    }
    this.resetLentOnLeave("worktime");
    this.onSyncLocationHash(hash);
    this.patch({
      view: "worktime",
      worktimeDay: day,
      worktimeNavigationKey: this.state.worktimeNavigationKey + 1,
    });
  };

  private applyTrayNavigationTarget(target: TrayNavigationTarget): void {
    switch (target.kind) {
      case "work_timeline": {
        this.resetLentOnLeave("worktime");
        const hash = worktimeHashForDay(target.day);
        if (hash) {
          this.onSyncLocationHash(hash);
          this.patch({
            view: "worktime",
            worktimeDay: target.day,
            worktimeNavigationKey: this.state.worktimeNavigationKey + 1,
          });
        } else {
          this.onSyncLocationHash("worktime");
          this.patch({
            view: "worktime",
            worktimeDay: null,
            worktimeNavigationKey: this.state.worktimeNavigationKey + 1,
          });
        }
        return;
      }
      case "conversation_detail": {
        this.resetLentOnLeave("conversations");
        const focus: ConversationFocus = {
          source: target.source,
          session_id: target.session_id,
        };
        this.onSyncLocationHash(hashForConversation(focus.source, focus.session_id));
        this.patch({
          view: "conversations",
          conversationFocus: focus,
          worktimeDay: null,
        });
        return;
      }
      case "conversation_catalog": {
        this.resetLentOnLeave("conversations");
        this.onSyncLocationHash("conversations");
        this.patch({
          view: "conversations",
          conversationFocus: null,
          conversationsResetKey: this.state.conversationsResetKey + 1,
          worktimeDay: null,
        });
      }
    }
  }

  consumePendingTrayNavigation = async (): Promise<TrayNavigationTarget | null> => {
    const pending = await this.backend.takePendingTrayNavigation();
    if (!pending) {
      return null;
    }
    this.applyTrayNavigationTarget(pending);
    const nextView = this.state.view;
    const scope = this.activeScope(nextView);
    if (
      !isEntryFresh(this.freshness[nextView], nextView, scope, this.state.grain, this.revisions, {
        tokenBasis: this.tokenBasis,
      })
    ) {
      await this.refreshActiveView();
    }
    return pending;
  };

  connectAndStart = async (): Promise<void> => {
    try {
      await this.backend.ping();
      this.patch({ connected: true, status: t("正在加载缓存…") });
      try {
        const pending = await this.backend.takePendingTrayNavigation();
        if (pending) {
          this.applyTrayNavigationTarget(pending);
        }
      } catch {
        // 读取待跳转目标失败不阻断首屏加载
      }
      try {
        await this.refreshActiveView();
      } catch (error: unknown) {
        this.reportError(error);
        this.patch({ loading: false });
      }
      await this.runIngest("启动摄取");
    } catch (error: unknown) {
      this.patch({
        connected: false,
        status: humanStatus(error),
        loading: false,
      });
    }
  };

  setGrain = async (next: Grain): Promise<void> => {
    if (next === this.state.grain) {
      return;
    }
    this.patch({ grain: next });
    await this.refreshTrend();
  };

  private async applyScope(
    nextPreset: string,
    explicitRange?: { from: string | null; to: string | null },
  ): Promise<void> {
    const view = this.state.view;
    const currentFilter = this.viewScopes[view].filter;
    const range = explicitRange ?? rangeFromPreset(nextPreset);
    const nextFilter: Filter = { ...currentFilter, ...range };
    this.viewScopes = syncSharedFilters(this.viewScopes, nextFilter, nextPreset, view);
    this.emit();
    await this.refreshActiveView();
  }

  applyPreset = async (
    next: string,
    explicitRange?: { from: string | null; to: string | null },
  ): Promise<void> => {
    this.lentFilter = dropLentRange(this.lentFilter);
    if (this.rangeHistory.length > 0) {
      this.rangeHistory = [];
      this.state = { ...this.state, canGoBack: false };
    }
    await this.applyScope(next, explicitRange);
  };

  applyFilterScope = async (
    nextPreset: string,
    nextFilter: Filter,
    options?: { targetView?: View },
  ): Promise<void> => {
    const view = options?.targetView ?? this.state.view;
    const viewChanged = view !== this.state.view;
    const clonedFilter: Filter = {
      from: nextFilter.from,
      to: nextFilter.to,
      sources: [...nextFilter.sources],
      models: [...nextFilter.models],
      projects: [...nextFilter.projects],
      providers: [...nextFilter.providers],
    };
    this.lentFilter = null;
    if (this.rangeHistory.length > 0) {
      this.rangeHistory = [];
    }
    this.viewScopes = syncSharedFilters(this.viewScopes, clonedFilter, nextPreset, view);
    if (this.state.canGoBack || viewChanged) {
      this.state = {
        ...this.state,
        canGoBack: false,
        ...(viewChanged
          ? {
              view,
              ...(view !== "worktime" ? { worktimeDay: null } : {}),
            }
          : {}),
      };
    }
    this.emit();
    await this.refreshActiveView();
  };

  drillRange = async (from: string, to: string): Promise<void> => {
    const scope = this.activeScope();
    const range = customRangeFilter(from, to);
    const current = rangeSnapshot(scope.preset, scope.filter.from, scope.filter.to);
    const next = rangeSnapshot("custom", range.from, range.to);
    if (sameRange(current, next)) {
      return;
    }
    this.rangeHistory = pushRangeHistory(this.rangeHistory, current, next);
    this.lentFilter = mergeLentFilter(
      this.lentFilter,
      this.state.view,
      { range: { preset: "custom", from: range.from, to: range.to } },
      "chart",
    );
    this.patch({ canGoBack: this.rangeHistory.length > 0 });
    await this.refreshActiveView();
  };

  popRange = async (): Promise<void> => {
    const popped = popRangeHistory(this.rangeHistory);
    if (!popped.previous) {
      return;
    }
    this.rangeHistory = popped.history;
    if (this.rangeHistory.length === 0) {
      this.lentFilter = dropLentRange(this.lentFilter);
    } else {
      this.lentFilter = mergeLentFilter(
        this.lentFilter,
        this.state.view,
        { range: { ...popped.previous } },
        "chart",
      );
    }
    this.patch({ canGoBack: this.rangeHistory.length > 0 });
    await this.refreshActiveView();
  };

  applyLentFilter = async (
    patch: LentFilterPatch,
    options?: { targetView?: View; origin?: LentFilterOrigin },
  ): Promise<void> => {
    const target = options?.targetView ?? this.state.view;
    const origin = options?.origin ?? "chart";
    if (target !== this.state.view) {
      this.resetLentOnLeave(target);
      this.state = {
        ...this.state,
        view: target,
        ...(target !== "worktime" ? { worktimeDay: null } : {}),
      };
    }
    this.lentFilter = mergeLentFilter(this.lentFilter, target, patch, origin);
    this.emit();
    await this.refreshActiveView();
  };

  clearLentFilters = async (): Promise<void> => {
    if (this.lentFilter === null && this.rangeHistory.length === 0) {
      return;
    }
    this.lentFilter = null;
    if (this.rangeHistory.length > 0) {
      this.rangeHistory = [];
      this.state = { ...this.state, canGoBack: false };
    }
    this.emit();
    await this.refreshActiveView();
  };

  clearLentRange = async (): Promise<void> => {
    if (!this.lentFilter?.patch.range && this.rangeHistory.length === 0) {
      return;
    }
    this.lentFilter = dropLentRange(this.lentFilter);
    if (this.rangeHistory.length > 0) {
      this.rangeHistory = [];
      this.state = { ...this.state, canGoBack: false };
    }
    this.emit();
    await this.refreshActiveView();
  };

  applyExplicitDimension = async (kind: LentDimensionKind, values: string[]): Promise<void> => {
    const view = this.state.view;
    const nextBase = withExplicitDimension(this.viewScopes[view].filter, kind, values);
    this.viewScopes = syncSharedFilters(
      this.viewScopes,
      nextBase,
      this.viewScopes[view].preset,
      view,
    );
    this.lentFilter = dropLentDimension(this.lentFilter, kind);
    this.emit();
    await this.refreshActiveView();
  };

  removeFilterChip = async (chip: FilterChip, lent: boolean): Promise<void> => {
    if (lent) {
      this.lentFilter = removeLentChip(this.lentFilter, chip);
      this.emit();
      await this.refreshActiveView();
      return;
    }
    const view = this.state.view;
    const nextBase = removeExplicitFilterChip(this.viewScopes[view].filter, chip);
    this.viewScopes = syncSharedFilters(
      this.viewScopes,
      nextBase,
      this.viewScopes[view].preset,
      view,
    );
    this.emit();
    await this.refreshActiveView();
  };

  clearDimensionFilters = async (): Promise<void> => {
    const view = this.state.view;
    const nextBase = clearAllDimensions(this.viewScopes[view].filter);
    this.viewScopes = syncSharedFilters(
      this.viewScopes,
      nextBase,
      this.viewScopes[view].preset,
      view,
    );
    this.lentFilter = dropAllLentDimensions(this.lentFilter);
    this.emit();
    await this.refreshActiveView();
  };

  runIngest = async (label: string, options?: IngestRunOptions): Promise<void> => {
    if (this.ingestOperationInFlight) {
      return;
    }
    if (label !== "启动摄取") {
      this.lastOfficialQuotaRefreshAt = null;
    }
    this.onClearSessionDetailCache();
    this.ingestOperationInFlight = true;
    this.requestGeneration += 1;
    this.patch({
      busy: true,
      ingestProgressVisible: false,
      ingestProgressPercent: null,
    });
    this.onBeginUsageStage();

    let ewma = createEwmaByteRate(Date.now(), 0);
    let latestProgress: UsageIngestProgressDto | null = null;
    let revealed = false;

    const publishVisibleProgress = () => {
      const now = Date.now();
      const progress = latestProgress;
      const eta = progress
        ? estimateRemainingSeconds(ewma, progress.bytes_done ?? 0, progress.bytes_total ?? 0, now)
        : null;
      const percent = progress
        ? progressPercent(progress.bytes_done, progress.bytes_total, progress.done, progress.total)
        : null;
      this.showPlain(
        () => (progress ? usageProgressStatus(label, progress, eta) : usageRunningStatus(label)),
        {
          ingestProgressVisible: true,
          ingestProgressPercent: percent,
        },
      );
    };

    const revealTimer = setTimeout(() => {
      revealed = true;
      publishVisibleProgress();
    }, PROGRESS_REVEAL_DELAY_MS);

    try {
      const report = await this.backend.ingest((progress) => {
        const now = Date.now();
        ewma = recordByteProgress(ewma, progress.bytes_done ?? 0, now);
        latestProgress = progress;
        if (revealed) {
          publishVisibleProgress();
        }
      }, options);
      clearTimeout(revealTimer);
      this.revisions = { ...this.revisions, data: this.revisions.data + 1 };
      this.patch({
        sessionsRevision: this.state.sessionsRevision + 1,
        lastIngestReport: report,
        ingestProgressVisible: false,
        ingestProgressPercent: null,
      });
      this.showUsageDone(label, report);
      await this.refreshActiveView();
      try {
        await this.backend.refreshTray();
      } catch {
        // 菜单栏刷新失败不阻断主界面
      }
    } catch (error) {
      clearTimeout(revealTimer);
      const reason = humanStatus(error);
      this.showPlain(() => ingestFailureStatus(label, reason), {
        loading: false,
        ingestProgressVisible: false,
        ingestProgressPercent: null,
      });
    } finally {
      clearTimeout(revealTimer);
      this.ingestOperationInFlight = false;
      this.patch({
        busy: false,
        ingestProgressVisible: false,
        ingestProgressPercent: null,
      });
    }
  };

  runRebuild = async (source: string | null): Promise<void> => {
    if (this.ingestOperationInFlight) {
      return;
    }
    this.onClearSessionDetailCache();
    this.ingestOperationInFlight = true;
    this.requestGeneration += 1;
    const target = source ?? "all";
    this.showPlain(() => cacheRebuildRunningStatus(source), { rebuilding: target, busy: true });
    try {
      const report = await this.backend.rebuildCache(source);
      this.revisions = { ...this.revisions, data: this.revisions.data + 1 };
      this.showPlain(() => cacheRebuildDoneStatus(report), {
        sessionsRevision: this.state.sessionsRevision + 1,
        lastIngestReport: report,
        conversationIssues: report.conversation_issues,
      });
      await this.refreshActiveView();
      try {
        await this.backend.refreshTray();
      } catch {
        // 菜单栏刷新失败不阻断主界面
      }
    } catch (error) {
      const reason = humanStatus(error);
      this.showPlain(() => cacheRebuildFailedStatus(reason), { loading: false });
    } finally {
      this.ingestOperationInFlight = false;
      this.patch({ rebuilding: null, busy: false });
    }
  };

  runPurgeArchived = async (source: string | null): Promise<void> => {
    if (this.ingestOperationInFlight) {
      return;
    }
    this.ingestOperationInFlight = true;
    const target = source ?? "all";
    this.showPlain(() => purgeRunningStatus(source), { purging: target, busy: true });
    try {
      const removed = await this.backend.purgeArchivedRecords(source);
      this.revisions = { ...this.revisions, data: this.revisions.data + 1 };
      this.showPlain(() => t("已永久删除 {v0} 条归档记录", { v0: removed }), {
        sessionsRevision: this.state.sessionsRevision + 1,
      });
      await this.refreshActiveView();
    } catch (error) {
      const reason = humanStatus(error);
      this.showPlain(() => t("清理归档记录失败：{v0}", { v0: reason }));
    } finally {
      this.ingestOperationInFlight = false;
      this.patch({ purging: null, busy: false });
    }
  };

  refreshTrend = async (overrideFilter?: Filter): Promise<void> => {
    const view = this.state.view;
    if (view !== "overview" && view !== "trend" && view !== "application" && view !== "provider") {
      return;
    }
    const activeScope = this.activeScope(view);
    const nextFilter = overrideFilter ?? activeScope.filter;
    const usedScope: ViewScope = { filter: nextFilter, preset: activeScope.preset };
    const grain = this.state.grain;

    // 宽刷新在飞时升级，避免窄刷新取消它之后只补回趋势。
    if (this.wideRefreshGeneration !== null) {
      return this.refreshActiveView(nextFilter, activeScope.preset);
    }

    const capturedRevisions: FreshnessRevisions = { ...this.revisions };
    const capturedTokenBasis = this.tokenBasis;
    const overviewStampedBefore = isEntryFresh(
      this.freshness.overview,
      "overview",
      usedScope,
      grain,
      capturedRevisions,
      { ignoreGrain: true, tokenBasis: capturedTokenBasis },
    );
    const generation = ++this.requestGeneration;
    const commit = (update: Partial<InternalState>) => {
      if (generation === this.requestGeneration) {
        this.patch(update);
      }
    };

    const tasks: Array<Promise<void>> = [];
    if (view === "overview" || view === "trend") {
      tasks.push(
        this.backend.getTrend(nextFilter, grain).then((trend) => {
          commit({ trend });
        }),
      );
    }
    if (view === "application") {
      tasks.push(
        this.backend
          .getApplicationAnalytics(nextFilter, grain, this.tokenBasis)
          .then((applicationAnalytics) => {
            commit({ applicationAnalytics });
          }),
      );
    }
    if (view === "provider") {
      tasks.push(
        this.backend
          .getProviderAnalytics(nextFilter, grain, this.tokenBasis)
          .then((providerAnalytics) => {
            commit({ providerAnalytics });
          }),
      );
    }

    this.patch({ loading: true });
    try {
      await Promise.all(tasks);
    } finally {
      if (generation === this.requestGeneration) {
        this.patch({ loading: false });
        if (view === "overview" || view === "trend") {
          this.markHydrated("trend", usedScope, grain, capturedRevisions, capturedTokenBasis);
          if (overviewStampedBefore) {
            this.freshness = {
              ...this.freshness,
              overview: createFreshnessEntry(
                usedScope,
                grain,
                capturedRevisions,
                capturedTokenBasis,
              ),
            };
          }
        }
        if (view === "application") {
          this.markHydrated("application", usedScope, grain, capturedRevisions, capturedTokenBasis);
        }
        if (view === "provider") {
          this.markHydrated("provider", usedScope, grain, capturedRevisions, capturedTokenBasis);
        }
      }
    }
    if (generation === this.requestGeneration) {
      this.patch({ updatedAt: new Date().toISOString() });
    }
  };

  private bumpPricingRevision(): void {
    const nextPricing = this.revisions.pricing + 1;
    this.revisions = { ...this.revisions, pricing: nextPricing };
    this.patch({ pricingRevision: nextPricing });
  }

  private async refreshPricingActiveView(): Promise<void> {
    if (!VIEW_DEPENDENCIES[this.state.view].pricing) {
      return;
    }
    if (this.state.view === "settings") {
      const generation = ++this.requestGeneration;
      const capturedRevisions: FreshnessRevisions = { ...this.revisions };
      const activeScope = this.viewScopes.settings;
      const budgetStatus = await this.backend.getBudgetStatus();
      if (generation === this.requestGeneration) {
        this.patch({ budgetStatus });
        if (
          this.freshness.settings &&
          this.freshness.settings.revisions.data === capturedRevisions.data &&
          scopesEqual(this.freshness.settings.scope, activeScope)
        ) {
          this.freshness = {
            ...this.freshness,
            settings: {
              ...this.freshness.settings,
              revisions: { ...capturedRevisions },
            },
          };
        }
      }
      return;
    }
    await this.refreshActiveView();
  }

  loadPrices = async (): Promise<PriceTable> => {
    const prices = await this.backend.getPrices();
    this.patch({ prices });
    return prices;
  };

  savePrices = async (prices?: PriceTable): Promise<void> => {
    const nextPrices = normalizeAliasPrices(prices ?? this.state.prices);
    try {
      await this.backend.savePriceTable(nextPrices);
      this.patch({ prices: nextPrices, status: t("单价已保存") });
      this.bumpPricingRevision();
      await this.refreshPricingActiveView();
    } catch (error) {
      this.reportError(error);
      throw error;
    }
  };

  invalidatePricing = async (): Promise<void> => {
    this.bumpPricingRevision();
    await this.refreshPricingActiveView();
  };

  saveBudget = async (config: BudgetConfig): Promise<void> => {
    this.patch({ savingBudget: true });
    try {
      await this.backend.saveBudget(config);
      this.bumpPricingRevision();
      await this.refreshPricingActiveView();
      this.patch({ status: t("预算设置已保存") });
    } catch (error) {
      this.patch({ status: t("预算设置保存失败：{v0}", { v0: humanStatus(error) }) });
      throw error;
    } finally {
      this.patch({ savingBudget: false });
    }
  };

  /**
   * 备份恢复后的专用全量重载：不触发磁盘摄取，重新加载恢复后的 SQLite 数据、单价、
   * 月度预算、诊断/扫描路径与官方额度，并使全部视图缓存失效。
   */
  reloadAfterRestore = async (): Promise<void> => {
    // 备份恢复时以恢复后的 official_quota.json 为唯一权威，清理残留旧字段，禁止旧 localStorage 反盖。
    this.legacyQuotaVisibility.markRestored();
    this.onClearSessionDetailCache();
    this.revisions = {
      data: this.revisions.data + 1,
      pricing: this.revisions.pricing + 1,
      cursor: this.revisions.cursor + 1,
    };
    this.optionsEpoch = -1;
    this.freshness = {};
    this.hydratedViews = new Set();
    this.reclaimedActiveView = false;
    const generation = ++this.requestGeneration;
    this.wideRefreshGeneration = null;
    const capturedRevisions: FreshnessRevisions = { ...this.revisions };
    const activeView = this.state.view;
    const activeScope = this.activeScope(activeView);

    this.patch({
      sessionsRevision: this.state.sessionsRevision + 1,
      pricingRevision: this.revisions.pricing,
      cursorAccountRevision: this.revisions.cursor,
      restoreRevision: this.state.restoreRevision + 1,
      cursorAccountRefreshError: null,
      lastIngestReport: null,
      overview: null,
      previous: null,
      billingWindows: null,
      cursorAccountUsage: null,
      trend: [],
      heatmap: [],
      applicationAnalytics: null,
      providerAnalytics: null,
      models: [],
      projects: [],
      sessions: [],
      codeVolume: null,
      cursorSessionSummary: null,
      status: t("正在加载恢复的备份…"),
    });

    try {
      const [
        options,
        prices,
        diagnostics,
        budgetStatus,
        officialQuota,
        conversationIssues,
        cursorAccountUsage,
      ] = await Promise.all([
        this.backend.getFilterOptions(),
        this.backend.getPrices(),
        this.backend.getSourceDiagnostics(),
        this.backend.getBudgetStatus(),
        this.backend.getOfficialQuota(),
        this.backend.getConversationCatalogIssues(),
        this.backend.getCursorAccountUsage(activeScope.filter),
      ]);
      if (generation !== this.requestGeneration) {
        return;
      }
      this.optionsEpoch = capturedRevisions.data;
      this.patch({
        options,
        prices,
        diagnostics,
        budgetStatus,
        officialQuota,
        officialQuotaError: null,
        conversationIssues,
        cursorAccountUsage,
        status: t("已恢复备份"),
        updatedAt: new Date().toISOString(),
      });
      if (activeView === "settings") {
        this.markHydrated("settings", activeScope, this.state.grain, capturedRevisions);
      } else {
        await this.refreshActiveView();
      }
    } catch (error) {
      this.reportError(error);
      throw error;
    }
  };

  private markHydrated(
    target: View,
    used: ViewScope,
    grain: Grain,
    capturedRevisions: FreshnessRevisions,
    tokenBasis: TokenDisplayBasis = this.tokenBasis,
  ): void {
    const next = stampHydratedViews(
      this.freshness,
      this.hydratedViews,
      this.viewScopes,
      target,
      used,
      grain,
      capturedRevisions,
      tokenBasis,
    );
    this.freshness = next.freshness;
    this.hydratedViews = next.hydratedViews;
    this.emit();
  }

  navigate = async (next: View): Promise<void> => {
    this.resetLentOnLeave(next);
    this.patch({
      view: next,
      ...(next !== "worktime" ? { worktimeDay: null } : {}),
    });
    const scope = this.activeScope(next);
    if (
      isEntryFresh(this.freshness[next], next, scope, this.state.grain, this.revisions, {
        tokenBasis: this.tokenBasis,
      })
    ) {
      return;
    }
    await this.refreshActiveView();
  };

  applyViewFilter = async (target: View, next: Filter): Promise<void> => {
    const base = this.viewScopes[target].filter;
    if (this.lentFilter?.view === target) {
      this.lentFilter = dropAllLentDimensions(this.lentFilter);
      if (next.from !== base.from || next.to !== base.to) {
        this.lentFilter = dropLentRange(this.lentFilter);
        if (this.rangeHistory.length > 0) {
          this.rangeHistory = [];
          this.state = { ...this.state, canGoBack: false };
        }
      }
    }
    this.viewScopes = syncSharedFilters(
      this.viewScopes,
      next,
      this.viewScopes[target].preset,
      target,
    );
    this.emit();
    if (target === this.state.view) {
      await this.refreshActiveView();
    }
  };

  applyFilter = async (next: Filter): Promise<void> => {
    await this.applyViewFilter(this.state.view, next);
  };

  clearCursorAccountUsage = async (): Promise<void> => {
    const cleared = await this.backend.clearCursorAccountUsage();
    const nextCursorRevision = this.revisions.cursor + 1;
    this.revisions = { ...this.revisions, cursor: nextCursorRevision };
    // 取消此前在飞的视图查询，避免清空前查出的旧 Cursor 行回写成幽灵数据。
    this.requestGeneration += 1;
    this.wideRefreshGeneration = null;

    const activeView = this.state.view;
    const evicted = evictCursorOverlayViews(this.freshness, this.hydratedViews, activeView);
    this.freshness = evicted.freshness;
    this.hydratedViews = evicted.hydratedViews;

    this.patch({
      cursorAccountRevision: nextCursorRevision,
      cursorAccountRefreshError: null,
      cursorAccountUsage: cleared,
      ...(CURSOR_OVERLAY_VIEW_SET.has(activeView)
        ? {}
        : {
            billingWindows: null,
            trend: [],
            applicationAnalytics: null,
            projects: [],
          }),
    });

    if (CURSOR_OVERLAY_VIEW_SET.has(activeView)) {
      await this.refreshActiveView();
    }
  };

  refreshOfficialQuota = async (): Promise<void> => {
    this.lastOfficialQuotaRefreshAt = Date.now();
    const refreshed = await this.backend.refreshOfficialQuota();
    this.setOfficialQuota(refreshed);
  };

  retryOfficialQuotaLoad = async (): Promise<void> => {
    this.patch({ officialQuotaError: null });
    try {
      const officialQuota = await this.backend.getOfficialQuota();
      const reconciled = await this.reconcileLegacyOfficialProviders(officialQuota);
      this.patch({ officialQuota: reconciled, officialQuotaError: null });
      this.lastOfficialQuotaRefreshAt = Date.now();
      void this.backend
        .refreshOfficialQuota()
        .then((refreshed) => {
          this.patch({ officialQuota: refreshed, officialQuotaError: null });
        })
        .catch(() => undefined);
    } catch (error) {
      this.patch({ officialQuotaError: humanStatus(error) });
    }
  };

  refreshCursorAccount = async (): Promise<void> => {
    if (this.cursorRefreshInflight) {
      return this.cursorRefreshInflight;
    }
    const run = (async () => {
      try {
        await this.backend.refreshCursorAccountUsage();
        const nextCursorRevision = this.revisions.cursor + 1;
        this.revisions = { ...this.revisions, cursor: nextCursorRevision };
        this.patch({
          cursorAccountRevision: nextCursorRevision,
          cursorAccountRefreshError: null,
        });
        if (CURSOR_OVERLAY_VIEW_SET.has(this.state.view)) {
          await this.refreshActiveView();
        }
      } catch (error) {
        this.patch({ cursorAccountRefreshError: humanStatus(error) });
        throw error;
      } finally {
        this.cursorRefreshInflight = null;
      }
    })();
    this.cursorRefreshInflight = run;
    return run;
  };

  setTokenBasis = async (basis: TokenDisplayBasis): Promise<void> => {
    if (this.tokenBasis === basis) {
      return;
    }
    this.tokenBasis = basis;
    await this.refreshActiveView();
  };

  /**
   * 窗口隐藏或闲置达到阈值后回收瞬态派生内存缓存：
   * - `includeActiveView = false`（窗口可见但闲置）：仅清空离屏视图缓存与会话详情缓存，不白屏。
   * - `includeActiveView = true`（窗口隐藏）：回收全部瞬态派生数据（保留用户未保存的 `prices`），
   *   再次显示窗口时由 [`resumeFromIdleReclaim`] 按需重建。
   */
  reclaimIdleCaches = (options?: { includeActiveView?: boolean }): boolean => {
    if (this.ingestOperationInFlight) {
      return false;
    }
    const includeActiveView = Boolean(options?.includeActiveView);
    const activeView = this.state.view;
    this.onClearSessionDetailCache();
    void this.backend.reclaimIdleMemory?.().catch(() => undefined);

    const evicted = evictIdleViews(this.freshness, this.hydratedViews, activeView, includeActiveView);
    this.freshness = evicted.freshness;
    this.hydratedViews = evicted.hydratedViews;

    const keep =
      includeActiveView && activeView !== "settings"
        ? new Set<string>()
        : retainedDerivedFieldsForView(activeView);

    const patch: Partial<InternalState> = {};
    if (!keep.has("overview")) patch.overview = null;
    if (!keep.has("previous")) patch.previous = null;
    if (!keep.has("billingWindows")) patch.billingWindows = null;
    if (!keep.has("officialQuota")) patch.officialQuota = null;
    if (!keep.has("cursorAccountUsage")) patch.cursorAccountUsage = null;
    if (!keep.has("trend")) patch.trend = [];
    if (!keep.has("heatmap")) patch.heatmap = [];
    if (!keep.has("applicationAnalytics")) patch.applicationAnalytics = null;
    if (!keep.has("providerAnalytics")) patch.providerAnalytics = null;
    if (!keep.has("models")) patch.models = [];
    if (!keep.has("projects")) patch.projects = [];
    if (!keep.has("sessions")) patch.sessions = [];
    if (!keep.has("diagnostics")) patch.diagnostics = [];
    if (!keep.has("budgetStatus")) patch.budgetStatus = null;
    if (!keep.has("codeVolume")) patch.codeVolume = null;
    if (!keep.has("cursorSessionSummary")) patch.cursorSessionSummary = null;
    if (!keep.has("lastIngestReport")) patch.lastIngestReport = null;

    if (includeActiveView && activeView !== "settings") {
      this.optionsEpoch = -1;
      this.reclaimedActiveView = true;
      this.requestGeneration += 1;
      this.wideRefreshGeneration = null;
      patch.loading = false;
    }
    this.patch(patch);
    return true;
  };

  /** 窗口从隐藏状态恢复可见时按需重建被回收的活动视图数据。 */
  resumeFromIdleReclaim = async (): Promise<boolean> => {
    if (!this.reclaimedActiveView || !this.state.connected || this.ingestOperationInFlight) {
      return false;
    }
    this.reclaimedActiveView = false;
    await this.refreshActiveView();
    return true;
  };

  refreshActiveView = async (
    overrideFilter?: Filter,
    overridePreset?: string,
  ): Promise<void> => {
    this.reclaimedActiveView = false;
    const view = this.state.view;
    const grain = this.state.grain;
    const activeScope = this.activeScope(view);
    const nextFilter = overrideFilter ?? activeScope.filter;
    const nextPreset = overridePreset ?? activeScope.preset;
    const usedScope: ViewScope = { filter: nextFilter, preset: nextPreset };

    const generation = ++this.requestGeneration;
    this.wideRefreshGeneration = generation;
    const capturedRevisions: FreshnessRevisions = { ...this.revisions };
    const capturedTokenBasis = this.tokenBasis;

    const localOnly = LOCAL_ONLY_VIEWS.has(view);
    if (!localOnly && !this.hydratedViews.has(view)) {
      this.patch({ loading: true });
    }

    const commit = (update: Partial<InternalState>) => {
      if (generation === this.requestGeneration) {
        this.patch(update);
      }
    };

    const needsOptions = this.optionsEpoch !== capturedRevisions.data;
    const paint: Array<Promise<void>> = [];
    const tasks: Array<Promise<void>> = [];

    if (view === "overview") {
      const prev = previousFilter(nextFilter, nextPreset);
      const heat = heatmapFilter(nextFilter);
      paint.push(
        this.backend
          .getOverviewBundle({
            filter: nextFilter,
            previous_filter: prev,
            heatmap_filter: heat.filter,
            grain,
            top_sessions_limit: OVERVIEW_TOP_SESSIONS_LIMIT,
            include_options: needsOptions,
            token_basis: this.tokenBasis,
          })
          .then((bundle) => {
            if (generation !== this.requestGeneration) {
              return;
            }
            if (bundle.options !== null) {
              this.optionsEpoch = capturedRevisions.data;
            }
            commit({
              ...(bundle.options !== null ? { options: bundle.options } : {}),
              overview: bundle.overview,
              previous: bundle.previous,
              trend: bundle.trend,
              heatmap: bundle.heatmap,
              heatmapRange: { from: heat.fromDate, to: heat.toDate },
              models: bundle.models,
              projects: bundle.projects,
              sessions: bundle.sessions,
              billingWindows: bundle.billing_windows,
              cursorAccountUsage: bundle.cursor_account_usage,
              budgetStatus: bundle.budget_status,
            });
          }),
      );
      tasks.push(
        this.backend
          .getOfficialQuota()
          .then(async (officialQuota) => {
            const reconciled = await this.reconcileLegacyOfficialProviders(officialQuota);
            commit({ officialQuota: reconciled, officialQuotaError: null });
            const now = Date.now();
            if (
              this.lastOfficialQuotaRefreshAt === null ||
              now - this.lastOfficialQuotaRefreshAt >= OFFICIAL_QUOTA_REFRESH_COOLDOWN_MS
            ) {
              this.lastOfficialQuotaRefreshAt = now;
              void this.backend
                .refreshOfficialQuota()
                .then((refreshed) => {
                  commit({ officialQuota: refreshed, officialQuotaError: null });
                })
                .catch((error) => {
                  if (this.state.officialQuota === null) {
                    commit({ officialQuotaError: humanStatus(error) });
                  }
                });
            }
          })
          .catch((error) => {
            commit({ officialQuotaError: humanStatus(error) });
          }),
      );
    } else {
      if (needsOptions) {
        paint.push(
          this.backend.getFilterOptions().then((options) => {
            if (generation === this.requestGeneration) {
              this.optionsEpoch = capturedRevisions.data;
              commit({ options });
            }
          }),
        );
      }
      if (view === "trend") {
        tasks.push(
          this.backend.getTrend(nextFilter, grain).then((trend) => {
            commit({ trend });
          }),
        );
      }
      if (view === "application") {
        tasks.push(
          this.backend
            .getApplicationAnalytics(nextFilter, grain, this.tokenBasis)
            .then((applicationAnalytics) => {
              commit({ applicationAnalytics });
            }),
        );
      }
      if (view === "model") {
        tasks.push(
          this.backend.getBreakdown(nextFilter, "model", this.tokenBasis).then((models) => {
            commit({ models });
          }),
        );
      }
      if (view === "provider") {
        tasks.push(
          this.backend
            .getProviderAnalytics(nextFilter, grain, this.tokenBasis)
            .then((providerAnalytics) => {
              commit({ providerAnalytics });
            }),
        );
      }
      if (view === "project") {
        tasks.push(
          this.backend.getBreakdown(nextFilter, "project", this.tokenBasis).then((projects) => {
            commit({ projects });
          }),
        );
      }
      if (view === "cursor") {
        this.patch({ codeVolumeLoading: true });
        tasks.push(
          this.backend
            .getCodeVolume()
            .then((codeVolume) => {
              commit({ codeVolume });
            })
            .finally(() => {
              if (generation === this.requestGeneration) {
                this.patch({ codeVolumeLoading: false });
              }
            }),
        );
      }
      if (view === "cursor-sessions") {
        this.patch({ cursorSessionLoading: true });
        tasks.push(
          this.backend
            .getCursorSessionSummary()
            .then((cursorSessionSummary) => {
              commit({ cursorSessionSummary });
            })
            .finally(() => {
              if (generation === this.requestGeneration) {
                this.patch({ cursorSessionLoading: false });
              }
            }),
        );
      }
      if (view === "settings") {
        tasks.push(
          this.backend.getPrices().then((prices) => {
            commit({ prices });
          }),
          this.backend.getSourceDiagnostics().then((diagnostics) => {
            commit({ diagnostics });
          }),
          this.backend.getBudgetStatus().then((budgetStatus) => {
            commit({ budgetStatus });
          }),
          this.backend
            .getOfficialQuota()
            .then(async (officialQuota) => {
              const reconciled = await this.reconcileLegacyOfficialProviders(officialQuota);
              commit({ officialQuota: reconciled, officialQuotaError: null });
            })
            .catch((error) => {
              commit({ officialQuotaError: humanStatus(error) });
            }),
        );
      }
    }

    try {
      if (paint.length > 0) {
        await Promise.all(paint);
      }
      if (
        generation === this.requestGeneration &&
        (view === "overview" || view === "cursor" || view === "cursor-sessions")
      ) {
        this.patch({ loading: false });
      }
      if (tasks.length > 0) {
        await Promise.all(tasks);
      }
      if (generation === this.requestGeneration) {
        this.markHydrated(view, usedScope, grain, capturedRevisions, capturedTokenBasis);
      }
    } finally {
      if (this.wideRefreshGeneration === generation) {
        this.wideRefreshGeneration = null;
      }
      if (generation === this.requestGeneration) {
        this.patch({ loading: false });
      }
    }

    if (generation === this.requestGeneration) {
      this.patch({ updatedAt: new Date().toISOString() });
    }
  };
}
