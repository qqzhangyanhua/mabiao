import type { IconName } from "../icons";
import type { View } from "../types";
import { navLabel } from "./viewTitle";

export type NavItem = {
  id: View;
  icon: IconName;
};

export type NavGroup = {
  label: string;
  items: readonly NavItem[];
};

/** 全部一级路由分组（与 1-0 快捷键、命令面板一一对应）。 */
export const NAV_GROUPS: readonly NavGroup[] = [
  {
    label: "用量",
    items: [
      { id: "overview", icon: "overview" },
      { id: "trend", icon: "trend" },
      { id: "model", icon: "model" },
      { id: "project", icon: "project" },
      { id: "application", icon: "source" },
      { id: "provider", icon: "provider" },
      { id: "worktime", icon: "clock" },
      { id: "report", icon: "share" },
    ],
  },
  {
    label: "对话",
    items: [
      { id: "conversations", icon: "chat" },
      { id: "work-notes", icon: "notes" },
    ],
  },
  {
    label: "Cursor",
    items: [
      { id: "cursor", icon: "cursor" },
      { id: "cursor-sessions", icon: "sessions" },
    ],
  },
  {
    label: "系统",
    items: [
      { id: "instructions", icon: "instruction" },
      { id: "settings", icon: "settings" },
    ],
  },
];

export const NAV_VIEWS: readonly View[] = NAV_GROUPS.flatMap((group) =>
  group.items.map((item) => item.id),
);

export type AnalyticsSubview = "trend" | "model" | "project" | "application" | "provider";
export type CursorSubview = "cursor" | "cursor-sessions";

export const ANALYTICS_SUBVIEWS: readonly { id: AnalyticsSubview; label: string; icon: IconName }[] =
  [
    { id: "trend", label: "使用统计", icon: "trend" },
    { id: "model", label: "模型统计", icon: "model" },
    { id: "project", label: "项目统计", icon: "project" },
    { id: "application", label: "来源统计", icon: "source" },
    { id: "provider", label: "接口统计", icon: "provider" },
  ];

export const CURSOR_SUBVIEWS: readonly { id: CursorSubview; label: string; icon: IconName }[] = [
  { id: "cursor", label: "账号用量与代码量", icon: "cursor" },
  { id: "cursor-sessions", label: "会话行为", icon: "sessions" },
];

export function isAnalyticsView(view: View): view is AnalyticsSubview {
  return (
    view === "trend" ||
    view === "model" ||
    view === "project" ||
    view === "application" ||
    view === "provider"
  );
}

export function isCursorView(view: View): view is CursorSubview {
  return view === "cursor" || view === "cursor-sessions";
}

export type SidebarEntryId =
  | "overview"
  | "worktime"
  | "conversations"
  | "analytics"
  | "report"
  | "work-notes"
  | "cursor-hub"
  | "instructions"
  | "settings";

export type SidebarEntry = {
  id: SidebarEntryId;
  label: string;
  icon: IconName;
  targetView: View;
  matches: (view: View) => boolean;
  shortcut?: string;
};

export type SidebarGroup = {
  label: string;
  items: readonly SidebarEntry[];
};

/** 收敛后的侧边栏一级工作区（无滚动溢出；深度分析与 Cursor 专区通过页顶 Tab 切换子维）。 */
export const SIDEBAR_GROUPS: readonly SidebarGroup[] = [
  {
    label: "工作台",
    items: [
      {
        id: "overview",
        label: "概览",
        icon: "overview",
        targetView: "overview",
        matches: (view) => view === "overview",
        shortcut: "1",
      },
      {
        id: "worktime",
        label: "工作时间线",
        icon: "clock",
        targetView: "worktime",
        matches: (view) => view === "worktime",
        shortcut: "7",
      },
      {
        id: "conversations",
        label: "对话记录",
        icon: "chat",
        targetView: "conversations",
        matches: (view) => view === "conversations",
        shortcut: "9",
      },
    ],
  },
  {
    label: "分析与洞察",
    items: [
      {
        id: "analytics",
        label: "深度分析",
        icon: "barChart",
        targetView: "trend",
        matches: isAnalyticsView,
        shortcut: "2",
      },
      {
        id: "report",
        label: "报告",
        icon: "share",
        targetView: "report",
        matches: (view) => view === "report",
        shortcut: "8",
      },
      {
        id: "work-notes",
        label: "工作纪要",
        icon: "notes",
        targetView: "work-notes",
        matches: (view) => view === "work-notes",
        shortcut: "0",
      },
      {
        id: "cursor-hub",
        label: "Cursor 专区",
        icon: "cursor",
        targetView: "cursor",
        matches: isCursorView,
      },
    ],
  },
  {
    label: "系统",
    items: [
      {
        id: "instructions",
        label: "全局指令",
        icon: "instruction",
        targetView: "instructions",
        matches: (view) => view === "instructions",
      },
      {
        id: "settings",
        label: "设置",
        icon: "settings",
        targetView: "settings",
        matches: (view) => view === "settings",
      },
    ],
  },
];

const SHORTCUT_SLOT_COUNT = 10;

export function shortcutKeyAt(index: number): string | null {
  if (index < 0 || index >= SHORTCUT_SLOT_COUNT) {
    return null;
  }
  return index === 9 ? "0" : String(index + 1);
}

export function shortcutKeyForView(view: View): string | null {
  return shortcutKeyAt(NAV_VIEWS.indexOf(view));
}

export function viewForShortcutKey(key: string): View | undefined {
  if (key.length !== 1) {
    return undefined;
  }
  const index = key === "0" ? 9 : Number(key) - 1;
  if (!Number.isInteger(index) || index < 0 || index >= SHORTCUT_SLOT_COUNT) {
    return undefined;
  }
  return NAV_VIEWS[index];
}

export function shortcutRangeLabel(): string {
  const count = Math.min(NAV_VIEWS.length, SHORTCUT_SLOT_COUNT);
  if (count <= 0) {
    return "";
  }
  if (count === 1) {
    return "1";
  }
  return count === SHORTCUT_SLOT_COUNT ? "1-0" : `1-${count}`;
}

export function shortcutLegend(): string {
  return NAV_VIEWS.slice(0, SHORTCUT_SLOT_COUNT)
    .map((view, index) => `${shortcutKeyAt(index)} ${navLabel(view)}`)
    .join(" · ");
}
