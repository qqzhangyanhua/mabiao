import {
  Activity,
  AlertTriangle,
  ArrowUpDown,
  BarChart3,
  Bookmark,
  Box,
  Calendar,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleDollarSign,
  Clock,
  Columns2,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  FileCode2,
  FileText,
  Filter,
  FolderKanban,
  Globe,
  Inbox,
  Info,
  Layers,
  LayoutDashboard,
  MessageSquare,
  MessageSquareText,
  Monitor,
  Moon,
  MoreHorizontal,
  Network,
  PanelLeft,
  Pin,
  Play,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Share2,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Table2,
  Terminal,
  Trash2,
  TrendingUp,
  Undo2,
  X,
  XCircle,
  Zap,
  type LucideIcon,
} from "lucide-react";

export type IconName =
  | "overview"
  | "trend"
  | "source"
  | "model"
  | "provider"
  | "project"
  | "sessions"
  | "cursor"
  | "settings"
  | "instruction"
  | "refresh"
  | "calendar"
  | "filter"
  | "tokens"
  | "chat"
  | "notes"
  | "cost"
  | "daily"
  | "clock"
  | "sun"
  | "moon"
  | "monitor"
  | "download"
  | "chevron"
  | "chevronDown"
  | "chevronRight"
  | "check"
  | "checkCircle"
  | "close"
  | "xCircle"
  | "search"
  | "copy"
  | "share"
  | "inbox"
  | "alertTriangle"
  | "trash"
  | "bookmark"
  | "bolt"
  | "terminal"
  | "pin"
  | "sliders"
  | "sparkles"
  | "layers"
  | "arrowUpDown"
  | "moreHorizontal"
  | "externalLink"
  | "panelLeft"
  | "columns"
  | "table"
  | "undo"
  | "info"
  | "barChart"
  | "activity"
  | "cpu"
  | "globe"
  | "play"
  | "plus";

const ICONS: Record<IconName, LucideIcon> = {
  overview: LayoutDashboard,
  trend: TrendingUp,
  source: Layers,
  model: Cpu,
  provider: Network,
  project: FolderKanban,
  sessions: MessageSquareText,
  cursor: Sparkles,
  instruction: FileCode2,
  settings: Settings,
  refresh: RefreshCw,
  calendar: Calendar,
  filter: Filter,
  tokens: Box,
  chat: MessageSquare,
  notes: FileText,
  cost: CircleDollarSign,
  daily: BarChart3,
  clock: Clock,
  sun: Sun,
  moon: Moon,
  monitor: Monitor,
  download: Download,
  chevron: ChevronLeft,
  chevronDown: ChevronDown,
  chevronRight: ChevronRight,
  check: Check,
  checkCircle: CheckCircle2,
  close: X,
  xCircle: XCircle,
  search: Search,
  copy: Copy,
  share: Share2,
  inbox: Inbox,
  alertTriangle: AlertTriangle,
  trash: Trash2,
  bookmark: Bookmark,
  bolt: Zap,
  terminal: Terminal,
  pin: Pin,
  sliders: SlidersHorizontal,
  sparkles: Sparkles,
  layers: Layers,
  arrowUpDown: ArrowUpDown,
  moreHorizontal: MoreHorizontal,
  externalLink: ExternalLink,
  panelLeft: PanelLeft,
  columns: Columns2,
  table: Table2,
  undo: Undo2,
  info: Info,
  barChart: BarChart3,
  activity: Activity,
  cpu: Cpu,
  globe: Globe,
  play: Play,
  plus: Plus,
};

export function Icon({
  name,
  size = 16,
  className,
}: {
  name: IconName;
  size?: number;
  className?: string;
}) {
  const Component = ICONS[name];
  return (
    <Component
      size={size}
      strokeWidth={1.75}
      className={className}
      aria-hidden="true"
    />
  );
}
