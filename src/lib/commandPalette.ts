import { BODYLESS_CONVERSATION_SOURCES } from "../generated/displayIdentity";
import type { IconName } from "../icons";
import type { ConversationSessionRow, Filter, FilterOptions, View } from "../types";
import { conversationDetailSummary } from "./conversationDisplay";
import { withModelFilter, withProjectFilter, withSourceFilter } from "./filterChips";
import {
  describeFilterPreset,
  viewHasSharedFilters,
  type FilterPreset,
} from "./filterPresets";
import { projectLabel, shortId, sourceLabel } from "./format";
import { NAV_GROUPS, shortcutKeyForView } from "./nav";
import { SETTINGS_TABS } from "./settingsTabs";
import { navLabel, viewTitle } from "./viewTitle";

export const RECENT_CONVERSATION_LIMIT = 5;
export const RECENT_CONVERSATION_FETCH_SIZE = 20;
export const SEARCH_CONVERSATION_LIMIT = 8;
export const CONVERSATION_SEARCH_DEBOUNCE_MS = 150;

export type CommandPaletteCategory =
  | "navigation"
  | "actions"
  | "dimensions"
  | "conversations";

export type CommandPaletteDimensionAction =
  | { kind: "filter-project"; value: string }
  | { kind: "filter-source"; value: string }
  | { kind: "filter-model"; value: string };

export type CommandPaletteAction =
  | { kind: "view"; view: View }
  | { kind: "settings-anchor"; anchor: string }
  | { kind: "refresh" }
  | { kind: "clear-filters" }
  | { kind: "restore-onboarding" }
  | { kind: "filter-preset"; preset: FilterPreset }
  | CommandPaletteDimensionAction
  | { kind: "conversation"; source: string; session_id: string };

export type CommandPaletteItem = {
  id: string;
  category: CommandPaletteCategory;
  label: string;
  subtitle: string;
  badge?: string;
  shortcut?: string;
  icon?: IconName;
  sourceSlug?: string;
  snippet?: string | null;
  keywords: readonly string[];
  action: CommandPaletteAction;
};

export type CommandPaletteGroup = {
  id: CommandPaletteCategory;
  label: string;
  items: CommandPaletteItem[];
};

export type CommandPaletteModelInput = {
  query: string;
  isMac?: boolean;
  options: FilterOptions;
  filterPresets: readonly FilterPreset[];
  hasActiveFilters: boolean;
  conversations: readonly ConversationSessionRow[];
};

const BODYLESS_SOURCE_SET: ReadonlySet<string> = new Set(BODYLESS_CONVERSATION_SOURCES);

type SettingsAnchorMeta = {
  label: string;
  icon: IconName;
  keywords: readonly string[];
};

const SETTINGS_ANCHOR_META: Record<string, SettingsAnchorMeta> = {
  "settings-appearance": {
    label: "外观与自动刷新",
    icon: "monitor",
    keywords: ["通用", "主题", "深色", "浅色", "自动刷新", "appearance", "theme"],
  },
  "settings-overview": {
    label: "概览显示",
    icon: "overview",
    keywords: ["通用", "概览", "布局", "模块", "隐藏", "overview"],
  },
  "settings-remote-server": {
    label: "远程服务",
    icon: "share",
    keywords: ["通用", "远程", "团队", "推送", "自动推送", "登录", "remote", "server", "push"],
  },
  "settings-scan-paths": {
    label: "扫描路径",
    icon: "source",
    keywords: ["数据", "扫描", "目录", "路径", "环境变量", "scan", "paths"],
  },
  "settings-diagnostics": {
    label: "数据源健康",
    icon: "alertTriangle",
    keywords: ["数据", "健康", "诊断", "重建缓存", "归档", "diagnostics"],
  },
  "settings-conversation-index": {
    label: "对话索引",
    icon: "chat",
    keywords: ["数据", "对话", "索引", "正文", "补建", "index"],
  },
  "settings-work-notes-engines": {
    label: "纪要引擎",
    icon: "notes",
    keywords: ["数据", "工作纪要", "引擎", "CLI", "检测", "engines"],
  },
  "settings-backup": {
    label: "数据备份与恢复",
    icon: "download",
    keywords: ["数据", "备份", "恢复", "导出", "导入", "backup", "restore"],
  },
  "settings-official-quota": {
    label: "官方额度与多账号",
    icon: "cost",
    keywords: ["额度", "官方额度", "多账号", "订阅", "告警", "quota"],
  },
  "settings-custom-quota": {
    label: "自定义提供商",
    icon: "provider",
    keywords: ["额度", "自定义", "提供商", "中转", "余额", "LiteLLM Proxy", "custom"],
  },
  "settings-budget": {
    label: "预算与提醒",
    icon: "cost",
    keywords: ["费用", "月度预算", "预算", "提醒", "超支", "budget"],
  },
  "settings-litellm": {
    label: "LiteLLM 价目快照",
    icon: "tokens",
    keywords: ["费用", "LiteLLM", "价目", "快照", "单价", "snapshot"],
  },
  "settings-unpriced": {
    label: "未定价诊断",
    icon: "alertTriangle",
    keywords: ["费用", "未定价", "缺价", "诊断", "模型", "unpriced"],
  },
  "settings-presets": {
    label: "从预设导入单价",
    icon: "download",
    keywords: ["费用", "单价", "预设", "导入", "价格", "presets"],
  },
  "settings-prices": {
    label: "单价配置",
    icon: "tokens",
    keywords: ["费用", "单价", "配置", "模型价格", "prices"],
  },
  "settings-cursor-account": {
    label: "Cursor 账号用量",
    icon: "cursor",
    keywords: ["Cursor", "账号", "用量", "自动刷新", "缓存", "cursor-account"],
  },
};

export function isOpenableConversation(
  row: Pick<ConversationSessionRow, "source" | "file_available" | "generated_by_work_notes">,
): boolean {
  return (
    row.file_available &&
    !row.generated_by_work_notes &&
    !BODYLESS_SOURCE_SET.has(row.source)
  );
}

function buildNavigationItems(isMac: boolean): CommandPaletteItem[] {
  const settingsShortcut = isMac ? "⌘," : "Ctrl+,";
  const viewItems: CommandPaletteItem[] = NAV_GROUPS.flatMap((group) =>
    group.items.map((item) => {
      const { title, subtitle } = viewTitle(item.id);
      const shortName = navLabel(item.id);
      const digit = shortcutKeyForView(item.id);
      return {
        id: `view:${item.id}`,
        category: "navigation" as const,
        label: title,
        subtitle: `${group.label} · ${subtitle}`,
        badge: "视图",
        shortcut: item.id === "settings" ? settingsShortcut : (digit ?? undefined),
        icon: item.icon,
        keywords: [title, shortName, item.id, group.label, subtitle],
        action: { kind: "view", view: item.id },
      };
    }),
  );

  const anchorItems: CommandPaletteItem[] = SETTINGS_TABS.flatMap((tab) =>
    tab.anchors.map((anchor) => {
      const meta = SETTINGS_ANCHOR_META[anchor];
      const label = meta?.label ?? anchor;
      return {
        id: `settings:${anchor}`,
        category: "navigation" as const,
        label,
        subtitle: `设置 · ${tab.label}`,
        badge: "设置",
        icon: meta?.icon ?? "settings",
        keywords: [label, "设置", tab.label, tab.id, anchor, ...(meta?.keywords ?? [])],
        action: { kind: "settings-anchor", anchor },
      };
    }),
  );

  return [...viewItems, ...anchorItems];
}

function buildActionItems(
  filterPresets: readonly FilterPreset[],
  hasActiveFilters: boolean,
): CommandPaletteItem[] {
  const commonActions: CommandPaletteItem[] = [
    {
      id: "action:refresh",
      category: "actions",
      label: "刷新数据",
      subtitle: "重新扫描本机消耗记录与对话目录",
      badge: "操作",
      shortcut: "R",
      icon: "refresh",
      keywords: ["刷新", "同步", "摄取", "重新扫描", "refresh", "ingest", "reload"],
      action: { kind: "refresh" },
    },
    {
      id: "action:clear-filters",
      category: "actions",
      label: "清空当前维度筛选",
      subtitle: hasActiveFilters
        ? "清除已选项目、来源、模型与接口筛选"
        : "当前无已选维度筛选",
      badge: "操作",
      shortcut: "Esc",
      icon: "filter",
      keywords: ["清空", "清除", "重置", "维度", "筛选", "clear", "reset", "filters"],
      action: { kind: "clear-filters" },
    },
    {
      id: "action:restore-onboarding",
      category: "actions",
      label: "显示快速上手检查卡",
      subtitle: "恢复概览页的新手配置检查清单并前往概览",
      badge: "操作",
      icon: "check",
      keywords: ["快速上手", "检查卡", "新手", "引导", "恢复", "概览", "onboarding", "checklist"],
      action: { kind: "restore-onboarding" },
    },
  ];

  const presetItems: CommandPaletteItem[] = filterPresets.map((preset) => {
    const description = describeFilterPreset(preset);
    return {
      id: `preset:${preset.id}`,
      category: "actions" as const,
      label: preset.name,
      subtitle: description,
      badge: "筛选预设",
      icon: "bookmark" as const,
      keywords: [
        preset.name,
        description,
        "筛选预设",
        "预设",
        "preset",
        ...preset.projects,
        ...preset.projects.map(projectLabel),
        ...preset.sources,
        ...preset.sources.map(sourceLabel),
        ...preset.models,
        ...preset.providers,
      ],
      action: { kind: "filter-preset", preset },
    };
  });

  return [...commonActions, ...presetItems];
}

function dedupeStrings(values: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const value of values) {
    if (seen.has(value)) {
      continue;
    }
    seen.add(value);
    out.push(value);
  }
  return out;
}

function buildDimensionItems(options: FilterOptions): CommandPaletteItem[] {
  const projects: CommandPaletteItem[] = dedupeStrings(options.projects).map((project) => {
    const label = projectLabel(project);
    return {
      id: `filter:project:${project}`,
      category: "dimensions" as const,
      label,
      subtitle: project && project !== label ? `按项目筛选 · ${project}` : "按项目筛选",
      badge: "项目",
      icon: "project" as const,
      keywords: [label, project, "项目", "project", "筛选"],
      action: { kind: "filter-project", value: project },
    };
  });

  const sources: CommandPaletteItem[] = dedupeStrings(options.sources).map((source) => {
    const label = sourceLabel(source);
    return {
      id: `filter:source:${source}`,
      category: "dimensions" as const,
      label,
      subtitle: label !== source ? `按来源筛选 · ${source}` : "按来源筛选",
      badge: "来源",
      sourceSlug: source,
      keywords: [label, source, "来源", "source", "筛选"],
      action: { kind: "filter-source", value: source },
    };
  });

  const models: CommandPaletteItem[] = dedupeStrings(options.models).map((model) => {
    const label = model || "（未标注）";
    return {
      id: `filter:model:${model}`,
      category: "dimensions" as const,
      label,
      subtitle: "按模型筛选",
      badge: "模型",
      icon: "model" as const,
      keywords: [label, model, "模型", "model", "筛选"],
      action: { kind: "filter-model", value: model },
    };
  });

  return [...projects, ...sources, ...models];
}

function buildConversationItems(
  rows: readonly ConversationSessionRow[],
  mode: "recent" | "search",
): CommandPaletteItem[] {
  const filtered =
    mode === "recent"
      ? rows.filter(isOpenableConversation).slice(0, RECENT_CONVERSATION_LIMIT)
      : rows
          .filter((row) => !BODYLESS_SOURCE_SET.has(row.source))
          .slice(0, SEARCH_CONVERSATION_LIMIT);

  return filtered.map((row) => {
    const title = row.title.trim() || shortId(row.session_id);
    return {
      id: `conversation:${row.source}:${row.session_id}`,
      category: "conversations" as const,
      label: title,
      subtitle: conversationDetailSummary(row),
      badge: "对话",
      sourceSlug: row.source,
      snippet: mode === "search" ? (row.match_snippet ?? null) : null,
      keywords: [title, row.session_id, row.project, projectLabel(row.project), row.source, sourceLabel(row.source)],
      action: { kind: "conversation", source: row.source, session_id: row.session_id },
    };
  });
}

function matchesWordInitials(field: string, term: string): boolean {
  if (term.length < 2 || !/^[a-z0-9]+$/i.test(term)) {
    return false;
  }
  const tokens = field.split(/[\s\-_/·.:()（）]+/).filter(Boolean);
  if (tokens.length < term.length) {
    return false;
  }
  let termIdx = 0;
  for (const token of tokens) {
    if (token[0] === term[termIdx]) {
      termIdx += 1;
      if (termIdx === term.length) {
        return true;
      }
    }
  }
  return false;
}

function scoreFieldMatch(rawField: string, term: string, weight: number): number {
  const field = rawField.toLowerCase();
  if (!field) {
    return 0;
  }
  if (field === term) {
    return 400 + weight;
  }
  if (field.startsWith(term)) {
    return 300 + weight;
  }
  if (field.includes(term)) {
    return 200 + weight;
  }
  if (matchesWordInitials(field, term)) {
    return 100 + weight;
  }
  return 0;
}

function scoreItemMatch(item: CommandPaletteItem, terms: readonly string[]): number {
  let total = 0;
  for (const term of terms) {
    let best = scoreFieldMatch(item.label, term, 40);
    best = Math.max(best, scoreFieldMatch(item.subtitle, term, 10));
    if (item.badge) {
      best = Math.max(best, scoreFieldMatch(item.badge, term, 5));
    }
    for (const keyword of item.keywords) {
      best = Math.max(best, scoreFieldMatch(keyword, term, 25));
    }
    if (best === 0) {
      return 0;
    }
    total += best;
  }
  return total;
}

function filterAndRank(
  items: readonly CommandPaletteItem[],
  terms: readonly string[],
): CommandPaletteItem[] {
  const scored: { item: CommandPaletteItem; score: number; index: number }[] = [];
  for (let index = 0; index < items.length; index += 1) {
    const item = items[index];
    const score = scoreItemMatch(item, terms);
    if (score > 0) {
      scored.push({ item, score, index });
    }
  }
  scored.sort((left, right) => right.score - left.score || left.index - right.index);
  return scored.map((entry) => entry.item);
}

export function buildCommandPaletteModel(
  input: CommandPaletteModelInput,
): { groups: CommandPaletteGroup[]; flatItems: CommandPaletteItem[] } {
  const trimmed = input.query.trim();
  const isMac = input.isMac ?? true;
  const navItems = buildNavigationItems(isMac);
  const actionItems = buildActionItems(input.filterPresets, input.hasActiveFilters);
  const groups: CommandPaletteGroup[] = [];

  if (!trimmed) {
    groups.push({ id: "navigation", label: "导航", items: navItems });
    groups.push({ id: "actions", label: "操作与筛选预设", items: actionItems });
    const recentConversations = buildConversationItems(input.conversations, "recent");
    if (recentConversations.length > 0) {
      groups.push({ id: "conversations", label: "最近对话记录", items: recentConversations });
    }
  } else {
    const terms = trimmed.toLowerCase().split(/\s+/).filter(Boolean);
    const matchedNav = filterAndRank(navItems, terms);
    const matchedActions = filterAndRank(actionItems, terms);
    const matchedDimensions = filterAndRank(buildDimensionItems(input.options), terms);
    const matchedConversations = buildConversationItems(input.conversations, "search");

    if (matchedNav.length > 0) {
      groups.push({ id: "navigation", label: "导航", items: matchedNav });
    }
    if (matchedActions.length > 0) {
      groups.push({ id: "actions", label: "操作与筛选预设", items: matchedActions });
    }
    if (matchedDimensions.length > 0) {
      groups.push({ id: "dimensions", label: "维度快筛", items: matchedDimensions });
    }
    if (matchedConversations.length > 0) {
      groups.push({ id: "conversations", label: "对话记录", items: matchedConversations });
    }
  }

  return {
    groups,
    flatItems: groups.flatMap((group) => group.items),
  };
}

export function resolveDimensionQuickFilter(
  currentView: View,
  currentFilter: Filter,
  target: CommandPaletteDimensionAction,
): { targetView: View; nextFilter: Filter; switchedToOverview: boolean } {
  const switchedToOverview = !viewHasSharedFilters(currentView);
  const targetView: View = switchedToOverview ? "overview" : currentView;
  let nextFilter: Filter;
  switch (target.kind) {
    case "filter-project":
      nextFilter = withProjectFilter(currentFilter, target.value);
      break;
    case "filter-source":
      nextFilter = withSourceFilter(currentFilter, target.value);
      break;
    case "filter-model":
      nextFilter = withModelFilter(currentFilter, target.value);
      break;
  }
  return { targetView, nextFilter, switchedToOverview };
}

export function stepCommandIndex(currentIndex: number, total: number, delta: 1 | -1): number {
  if (total <= 0) {
    return -1;
  }
  if (currentIndex < 0 || currentIndex >= total) {
    return delta === 1 ? 0 : total - 1;
  }
  return (((currentIndex + delta) % total) + total) % total;
}
