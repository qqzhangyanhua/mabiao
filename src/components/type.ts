import type { ThemeMode } from "../hooks/useTheme";
import type { IconName } from "../icons";
import type { SettingsTabId } from "../lib/type";
import type {
  ConversationSessionRow,
  CursorSessionDetailDto,
  CursorSessionListRow,
  OfficialQuotaRow,
} from "../types";

export type ThemeOption = {
  value: ThemeMode;
  label: string;
  icon: IconName;
  note: string;
};

export type SettingsTabIcon = Record<SettingsTabId, IconName>;

export type ConversationExportFormat = "markdown" | "json";

export type ConversationJumpBarProps = {
  atTop: boolean;
  atBottom: boolean;
  unseenCount: number;
  onJumpTop: () => void;
  onJumpBottom: () => void;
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
  onOpen: (row: ConversationSessionRow) => void;
  onSummarize: (row: ConversationSessionRow) => void;
  onViewSummary: (row: ConversationSessionRow) => void;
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
  onRefresh?: (provider: string) => void;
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
  onBack: () => void;
  onExport: (format: ConversationExportFormat) => void;
  onSummarize: () => void;
  onViewSummary: () => void;
};
