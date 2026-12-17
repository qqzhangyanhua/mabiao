import type { ThemeMode } from "../hooks/useTheme";
import type { IconName } from "../icons";
import type { ClaudeRelocateCandidate } from "../lib/claudeRelocate";
import type { CatalogViewMode } from "../lib/conversationCatalogGrouping";
import type { TurnOutlineItem } from "../lib/conversationSplitPrefs";
import type { OfficialQuotaProviderId } from "../lib/overviewLayout";
import type { SettingsTabId } from "../lib/type";
import type {
  CatalogSortKey,
  ConversationIndexProgressDto,
  ConversationPage,
  ConversationSessionRow,
  CursorSessionDetailDto,
  CursorSessionListRow,
  OfficialQuotaRow,
  SessionTrashEligibility,
  SessionTrashTargetRef,
  SortDir,
  SessionResumeDto,
} from "../types";

export type ThemeOption = {
  value: ThemeMode;
  label: string;
  icon: IconName;
  note: string;
};

export type SettingsTabIcon = Record<SettingsTabId, IconName>;

export type ConversationExportFormat = "markdown" | "markdown_messages" | "json";

export type ConversationTurnNavProps = {
  activeTurnIndex: number;
  totalTurns: number;
  enabled: boolean;
  canPrev: boolean;
  canNext: boolean;
  onPrev: () => void;
  onNext: () => void;
  items?: readonly TurnOutlineItem[];
  onJumpToTurn?: (index: number) => void;
};

export type ConversationSessionNavProps = {
  index: number;
  total: number;
  canPrev: boolean;
  canNext: boolean;
  onPrev: () => void;
  onNext: () => void;
};

export type ConversationJumpBarProps = {
  atTop: boolean;
  atBottom: boolean;
  unseenCount: number;
  onJumpTop: () => void;
  onJumpBottom: () => void;
  turnNav?: ConversationTurnNavProps;
};

export type SourceIconProps = {
  source: string;
  size?: number;
};

export type SourceLabelProps = {
  source: string;
  fallback?: string;
  size?: number;
};

export type ConversationCatalogRowProps = {
  row: ConversationSessionRow;
  maxTotal: number;
  searching?: boolean;
  highlightQuery?: string;
  selectionMode?: boolean;
  selected?: boolean;
  trashEligible?: boolean;
  trashDisabledReason?: string | null;
  onToggleSelect?: (row: ConversationSessionRow) => void;
  onOpen: (row: ConversationSessionRow) => void;
  onSummarize: (row: ConversationSessionRow) => void;
  onViewSummary: (row: ConversationSessionRow) => void;
};

export type ConversationCatalogTrashProps = {
  trashCount: number;
  selectionMode: boolean;
  selectedMap: ReadonlyMap<string, SessionTrashTargetRef>;
  disabledSourceReasons: Readonly<Record<string, string>>;
  inspectedByKey: ReadonlyMap<string, SessionTrashEligibility>;
  quickSelectBusy: boolean;
  quickSelectNotice: string | null;
  catalogNotice: string | null;
  onToggleSelectionMode: () => void;
  onToggleSelectRow: (row: ConversationSessionRow) => void;
  onToggleSelectPage: () => void;
  onClearSelection: () => void;
  onQuickSelectLowToken: (maxTokens: number, label: string) => void;
  onPreviewMoveToTrash: () => void;
  onOpenTrash: () => void;
};

export type ConversationCatalogProps = {
  searchInput: string;
  onSearchInput: (value: string) => void;
  search: string;
  page: number;
  onPage: (page: number) => void;
  pageData: ConversationPage;
  loading: boolean;
  error: string | null;
  indexProgress: ConversationIndexProgressDto | null;
  indexProgressVisible?: boolean;
  indexEtaSeconds?: number | null;
  toolNames: string[];
  toolNameOptions: string[];
  toolFailed: boolean;
  sortBy: CatalogSortKey;
  sortDir: SortDir;
  sortExplicit: boolean;
  viewMode?: CatalogViewMode;
  onViewModeChange?: (mode: CatalogViewMode) => void;
  pageSize?: number;
  onSort: (column: CatalogSortKey) => void;
  loadExportRows: () => Promise<(string | number)[][]>;
  onToolNames: (names: string[]) => void;
  onToolFailed: (failed: boolean) => void;
  onPush: () => void;
  onOpen: (row: ConversationSessionRow) => void;
  onSummarize: (row: ConversationSessionRow) => void;
  onViewSummary: (row: ConversationSessionRow) => void;
  sources: string[];
  trash?: ConversationCatalogTrashProps;
  relocateNotice?: string | null;
  onRelocateCandidates?: (candidates: ClaudeRelocateCandidate[]) => void;
};

export type CursorSessionDetailProps = {
  detail: CursorSessionDetailDto;
  embedded?: boolean;
};

export type CursorSessionTableSelect = (row: CursorSessionListRow) => void;

export type ConversationOpenRequest = {
  id: string;
  source: string;
};

export type QuotaRefreshFeedback = "ok" | "error";

export type OfficialQuotaListProps = {
  rows: OfficialQuotaRow[];
  staleAfterMinutes?: number;
  compactReset?: boolean;
  arrangeable?: boolean;
  /** 首页按内置提供方加汇总条。托盘窄弹窗不传。 */
  summarize?: boolean;
  /** 是否在固定窗口下展示本机整窗吞吐与等效 API 估值行。托盘弹窗显式关闭。 */
  showLocalEstimate?: boolean;
  busyProvider?: string | null;
  busyProviders?: ReadonlySet<string>;
  switchingAccountId?: string | null;
  launchingAccountId?: string | null;
  recommendedAccountIds?: ReadonlySet<string>;
  refreshFeedback?: Readonly<Record<string, QuotaRefreshFeedback>>;
  onRefresh?: (provider: string) => void;
  onForceRefresh?: (provider: string) => void;
  onRecoverAccount?: (provider: OfficialQuotaProviderId) => void;
  onSwitchAccount?: (accountId: string) => void;
  onLaunchInstance?: (accountId: string) => void;
  onOpenSettings?: (provider: string) => void;
  onArrange?: () => void;
};

export type ConversationDetailHeadProps = {
  session: ConversationSessionRow;
  fileAvailable: boolean;
  breadcrumb: string | null;
  parentAvailable: boolean;
  exportFormat: ConversationExportFormat | null;
  exportStatus: string | null;
  exportError: boolean;
  exportDisabled: boolean;
  rawExportUnavailable?: string | null;
  resume?: SessionResumeDto | null;
  splitMode?: boolean;
  masterCollapsed?: boolean;
  onToggleMasterCollapsed?: () => void;
  focusMode?: boolean;
  onToggleFocusMode?: () => void;
  sessionNav?: ConversationSessionNavProps | null;
  onBack: () => void;
  onExport: (format: ConversationExportFormat) => void;
  onSummarize: () => void;
  onViewSummary: () => void;
};
