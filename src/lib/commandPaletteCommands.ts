import type { FilterOptions } from "../types";
import type { CommandPaletteItem } from "./commandPalette";
import { describeFilterPreset, type FilterPreset } from "./filterPresets";
import { projectLabel, RANGE_PRESET_OPTIONS, sourceLabel } from "./format";
import { t } from "../i18n/index";

export const PALETTE_RANGE_PRESETS = ["today", "7", "30", "month", "all"] as const;

export type PaletteRangePreset = (typeof PALETTE_RANGE_PRESETS)[number];

const RANGE_LABEL = new Map(RANGE_PRESET_OPTIONS.map((option) => [option.value, t(option.label)]));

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
    const label = t(RANGE_LABEL.get(preset) ?? preset);
    return {
      id: `action:range:${preset}`,
      category: "actions",
      label: t("时间范围：{v0}", { v0: label }),
      subtitle: t("切换全局时间范围"),
      badge: t("操作"),
      icon: "calendar",
      keywords: [t("时间范围"), t("范围"), label, preset, "range"],
      action: { kind: "range-preset", preset },
    };
  });
}

function themeCommands(): CommandPaletteItem[] {
  return THEME_COMMANDS.map((theme) => ({
    id: `action:theme:${theme.mode}`,
    category: "actions" as const,
    label: t(theme.label),
    subtitle: t("立即切换外观"),
    badge: t("操作"),
    icon: theme.icon,
    keywords: [...theme.keywords, t("外观"), "theme"],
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
      label: t("刷新数据"),
      subtitle: t("重新扫描本机消耗记录与对话目录"),
      badge: t("操作"),
      shortcut: "R",
      icon: "refresh",
      keywords: [t("刷新"), t("同步"), t("摄取"), t("重新扫描"), "refresh", "ingest", "reload"],
      action: { kind: "refresh" },
    },
    {
      id: "action:clear-filters",
      category: "actions",
      label: t("清空当前维度筛选"),
      subtitle: hasActiveFilters ? t("清除已选项目、来源、模型与接口筛选") : t("当前无已选维度筛选"),
      badge: t("操作"),
      shortcut: "Esc",
      icon: "filter",
      keywords: [t("清空"), t("清除"), t("重置"), t("维度"), t("筛选"), "clear", "reset", "filters"],
      action: { kind: "clear-filters" },
    },
    {
      id: "action:restore-onboarding",
      category: "actions",
      label: t("显示快速上手检查卡"),
      subtitle: t("恢复概览页的新手配置检查清单并前往概览"),
      badge: t("操作"),
      icon: "check",
      keywords: [t("快速上手"), t("检查卡"), t("新手"), t("引导"), t("恢复"), t("概览"), "onboarding", "checklist"],
      action: { kind: "restore-onboarding" },
    },
  ];

  const builtinActions: CommandPaletteItem[] = [
    ...rangeCommands(),
    ...themeCommands(),
    {
      id: "action:refresh-official-quota",
      category: "actions",
      label: t("刷新官方额度"),
      subtitle: t("重新拉取各来源官方额度"),
      badge: t("操作"),
      icon: "refresh",
      keywords: [t("官方额度"), t("额度"), t("配额"), "quota", "refresh"],
      action: { kind: "refresh-official-quota" },
    },
    {
      id: "action:open-report-share",
      category: "actions",
      label: t("打开报告分享"),
      subtitle: t("前往报告页查看并分享海报"),
      badge: t("操作"),
      icon: "share",
      keywords: [t("报告"), t("分享"), "report", "share"],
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
      badge: t("筛选预设"),
      icon: "bookmark" as const,
      keywords: [
        preset.name,
        description,
        t("筛选预设"),
        t("预设"),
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
      subtitle: project && project !== label ? t("按项目筛选 · {v0}", { v0: project }) : t("按项目筛选"),
      badge: t("项目"),
      icon: "project" as const,
      keywords: [label, project, t("项目"), "project", t("筛选")],
      action: { kind: "filter-project", value: project },
    };
  });

  const sources: CommandPaletteItem[] = dedupeStrings(options.sources).map((source) => {
    const label = sourceLabel(source);
    return {
      id: `filter:source:${source}`,
      category: "dimensions" as const,
      label,
      subtitle: label !== source ? t("按来源筛选 · {v0}", { v0: source }) : t("按来源筛选"),
      badge: t("来源"),
      sourceSlug: source,
      keywords: [label, source, t("来源"), "source", t("筛选")],
      action: { kind: "filter-source", value: source },
    };
  });

  const models: CommandPaletteItem[] = dedupeStrings(options.models).map((model) => {
    const label = model || t("（未标注）");
    return {
      id: `filter:model:${model}`,
      category: "dimensions" as const,
      label,
      subtitle: t("按模型筛选"),
      badge: t("模型"),
      icon: "model" as const,
      keywords: [label, model, t("模型"), "model", t("筛选")],
      action: { kind: "filter-model", value: model },
    };
  });

  const providers: CommandPaletteItem[] = dedupeStrings(options.providers).map((provider) => {
    const label = provider || t("（未标注）");
    return {
      id: `filter:provider:${provider}`,
      category: "dimensions" as const,
      label,
      subtitle: t("按接口筛选"),
      badge: t("接口"),
      icon: "provider" as const,
      keywords: [label, provider, t("接口"), "provider", t("筛选")],
      action: { kind: "filter-provider", value: provider },
    };
  });

  return [...projects, ...sources, ...models, ...providers];
}
