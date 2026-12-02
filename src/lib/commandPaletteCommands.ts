import type { FilterOptions } from "../types";
import type { CommandPaletteItem } from "./commandPalette";
import { describeFilterPreset, type FilterPreset } from "./filterPresets";
import { projectLabel, RANGE_PRESET_OPTIONS, sourceLabel } from "./format";

export const PALETTE_RANGE_PRESETS = ["today", "7", "30", "month", "all"] as const;

export type PaletteRangePreset = (typeof PALETTE_RANGE_PRESETS)[number];

const RANGE_LABEL = new Map(RANGE_PRESET_OPTIONS.map((option) => [option.value, option.label]));

const THEME_COMMANDS = [
  { mode: "light", label: "切换为浅色主题", icon: "sun", keywords: ["主题", "浅色", "light"] },
  { mode: "dark", label: "切换为深色主题", icon: "moon", keywords: ["主题", "深色", "dark"] },
  {
    mode: "system",
    label: "切换为跟随系统主题",
    icon: "monitor",
    keywords: ["主题", "跟随系统", "system"],
  },
] as const;

/** 空查询里、已保存预设之前的固定操作。测试用这份顺序对齐。 */
export const PALETTE_BUILTIN_ACTION_KINDS = [
  "refresh",
  "clear-filters",
  "restore-onboarding",
  ...PALETTE_RANGE_PRESETS.map(() => "range-preset" as const),
  ...THEME_COMMANDS.map(() => "theme-mode" as const),
  "refresh-official-quota",
  "open-report-share",
] as const;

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

function rangeCommands(): CommandPaletteItem[] {
  return PALETTE_RANGE_PRESETS.map((preset) => {
    const label = RANGE_LABEL.get(preset) ?? preset;
    return {
      id: `action:range:${preset}`,
      category: "actions",
      label: `时间范围：${label}`,
      subtitle: "切换全局时间范围",
      badge: "操作",
      icon: "calendar",
      keywords: ["时间范围", "范围", label, preset, "range"],
      action: { kind: "range-preset", preset },
    };
  });
}

function themeCommands(): CommandPaletteItem[] {
  return THEME_COMMANDS.map((theme) => ({
    id: `action:theme:${theme.mode}`,
    category: "actions" as const,
    label: theme.label,
    subtitle: "立即切换外观",
    badge: "操作",
    icon: theme.icon,
    keywords: [...theme.keywords, "外观", "theme"],
    action: { kind: "theme-mode" as const, mode: theme.mode },
  }));
}

export function buildActionItems(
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
      subtitle: hasActiveFilters ? "清除已选项目、来源、模型与接口筛选" : "当前无已选维度筛选",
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

  const builtinActions: CommandPaletteItem[] = [
    ...rangeCommands(),
    ...themeCommands(),
    {
      id: "action:refresh-official-quota",
      category: "actions",
      label: "刷新官方额度",
      subtitle: "重新拉取各来源官方额度",
      badge: "操作",
      icon: "refresh",
      keywords: ["官方额度", "额度", "配额", "quota", "refresh"],
      action: { kind: "refresh-official-quota" },
    },
    {
      id: "action:open-report-share",
      category: "actions",
      label: "打开报告分享",
      subtitle: "打开现有报告分享对话框",
      badge: "操作",
      icon: "share",
      keywords: ["报告", "分享", "report", "share"],
      action: { kind: "open-report-share" },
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

  return [...commonActions, ...builtinActions, ...presetItems];
}

export function buildDimensionItems(options: FilterOptions): CommandPaletteItem[] {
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

  const providers: CommandPaletteItem[] = dedupeStrings(options.providers).map((provider) => {
    const label = provider || "（未标注）";
    return {
      id: `filter:provider:${provider}`,
      category: "dimensions" as const,
      label,
      subtitle: "按接口筛选",
      badge: "接口",
      icon: "provider" as const,
      keywords: [label, provider, "接口", "provider", "筛选"],
      action: { kind: "filter-provider", value: provider },
    };
  });

  return [...projects, ...sources, ...models, ...providers];
}
