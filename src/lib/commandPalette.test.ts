import { describe, expect, it } from "vitest";
import { BODYLESS_CONVERSATION_SOURCES, DISPLAY_NAMES } from "../generated/displayIdentity";
import type { ConversationSessionRow, Filter, FilterOptions } from "../types";
import { PALETTE_BUILTIN_ACTION_KINDS } from "./commandPaletteCommands";
import {
  buildCommandPaletteModel,
  isOpenableConversation,
  RECENT_CONVERSATION_LIMIT,
  resolveDimensionQuickFilter,
  SEARCH_CONVERSATION_LIMIT,
  stepCommandIndex,
} from "./commandPalette";
import type { FilterPreset } from "./filterPresets";
import { NAV_VIEWS } from "./nav";
import { SETTINGS_TABS } from "./settingsTabs";

const SAMPLE_OPTIONS: FilterOptions = {
  projects: ["/Users/dev/mabiao", "/Users/dev/api-server"],
  sources: ["codex", "claude", "cursor_agent"],
  models: ["gpt-5", "claude-opus-4-1"],
  providers: ["openai", "anthropic"],
};

const SAMPLE_PRESETS: FilterPreset[] = [
  {
    id: "preset-1",
    name: "本月主力",
    preset: "month",
    projects: ["/Users/dev/mabiao"],
    sources: ["claude"],
    models: [],
    providers: [],
  },
];

function makeConversation(
  overrides: Partial<ConversationSessionRow> & { source: string; session_id: string },
): ConversationSessionRow {
  return {
    title: `会话 ${overrides.session_id}`,
    project: "/Users/dev/mabiao",
    model: "gpt-5",
    started_at: "2026-08-18T08:00:00.000Z",
    ended_at: "2026-08-18T09:00:00.000Z",
    source_file: `/tmp/${overrides.session_id}.jsonl`,
    source_files: [`/tmp/${overrides.session_id}.jsonl`],
    capabilities: ["events", "messages"],
    support_status: "stable",
    file_available: true,
    total_tokens: 1200,
    cost: 0.05,
    unpriced: false,
    generated_by_work_notes: false,
    ...overrides,
  };
}

describe("commandPalette empty-query defaults", () => {
  it("lists all 14 main views, all 17 settings sub-anchors, common actions, saved presets, and up to 5 openable recent conversations", () => {
    const bodylessSource = BODYLESS_CONVERSATION_SOURCES[0] ?? "aider";
    const recentRows: ConversationSessionRow[] = [
      makeConversation({ source: "codex", session_id: "s1", title: "修复导航快捷键" }),
      makeConversation({
        source: "claude",
        session_id: "s-deleted",
        title: "已删除文件",
        file_available: false,
      }),
      makeConversation({
        source: "codex",
        session_id: "s-worknotes",
        title: "自动纪要会话",
        generated_by_work_notes: true,
      }),
      makeConversation({
        source: bodylessSource,
        session_id: "s-bodyless",
        title: "无正文来源",
      }),
      makeConversation({ source: "claude", session_id: "s2", title: "排查预算预警" }),
      makeConversation({ source: "cursor_agent", session_id: "s3", title: "工作时间线缩放" }),
      makeConversation({ source: "codex", session_id: "s4", title: "筛选预设持久化" }),
      makeConversation({ source: "claude", session_id: "s5", title: "托盘快捷直达" }),
      makeConversation({ source: "codex", session_id: "s6", title: "第六条应截断" }),
    ];

    const model = buildCommandPaletteModel({
      query: "",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: SAMPLE_PRESETS,
      hasActiveFilters: true,
      conversations: recentRows,
    });

    const navGroup = model.groups.find((group) => group.id === "navigation");
    expect(navGroup).toBeDefined();

    const viewActions = navGroup!.items.filter((item) => item.action.kind === "view");
    expect(viewActions).toHaveLength(14);
    expect(viewActions.map((item) => item.action.kind === "view" && item.action.view)).toEqual([
      ...NAV_VIEWS,
    ]);
    const settingsItem = viewActions.find(
      (item) => item.action.kind === "view" && item.action.view === "settings",
    );
    expect(settingsItem?.shortcut).toBe("⌘,");

    const anchorActions = navGroup!.items.filter((item) => item.action.kind === "settings-anchor");
    const expectedAnchors = SETTINGS_TABS.flatMap((tab) => tab.anchors);
    expect(expectedAnchors).toHaveLength(17);
    expect(anchorActions).toHaveLength(17);
    expect(
      anchorActions.map((item) => item.action.kind === "settings-anchor" && item.action.anchor),
    ).toEqual(expectedAnchors);

    const actionsGroup = model.groups.find((group) => group.id === "actions");
    expect(actionsGroup).toBeDefined();
    expect(actionsGroup!.items.map((item) => item.action.kind)).toEqual([
      ...PALETTE_BUILTIN_ACTION_KINDS,
      "filter-preset",
    ]);
    expect(actionsGroup!.items.find((item) => item.label === "本月主力")).toBeDefined();

    // Dimensions are not shown on empty query
    expect(model.groups.find((group) => group.id === "dimensions")).toBeUndefined();

    // Conversations capped at 5 openable rows
    const convGroup = model.groups.find((group) => group.id === "conversations");
    expect(convGroup).toBeDefined();
    expect(convGroup!.items).toHaveLength(RECENT_CONVERSATION_LIMIT);
    expect(
      convGroup!.items.map((item) => item.action.kind === "conversation" && item.action.session_id),
    ).toEqual(["s1", "s2", "s3", "s4", "s5"]);

    expect(model.flatItems).toEqual(model.groups.flatMap((group) => group.items));
  });

  it("shows Ctrl+, shortcut badge for settings on non-macOS", () => {
    const model = buildCommandPaletteModel({
      query: "",
      isMac: false,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    const settingsItem = model.flatItems.find(
      (item) => item.action.kind === "view" && item.action.view === "settings",
    );
    expect(settingsItem?.shortcut).toBe("Ctrl+,");
  });

  it("checks conversation openability using file_available, work-notes flag, and generated bodyless sources", () => {
    const bodylessSource = BODYLESS_CONVERSATION_SOURCES[0] ?? "aider";
    expect(
      isOpenableConversation({
        source: "codex",
        file_available: true,
        generated_by_work_notes: false,
      }),
    ).toBe(true);
    expect(
      isOpenableConversation({
        source: "codex",
        file_available: false,
        generated_by_work_notes: false,
      }),
    ).toBe(false);
    expect(
      isOpenableConversation({
        source: "codex",
        file_available: true,
        generated_by_work_notes: true,
      }),
    ).toBe(false);
    expect(
      isOpenableConversation({
        source: bodylessSource,
        file_available: true,
        generated_by_work_notes: false,
      }),
    ).toBe(false);
  });
});

describe("commandPalette search & filtering", () => {
  it("matches views, settings sub-anchors, actions, presets, and observed dimensions without false positives", () => {
    // Search by display name from DISPLAY_NAMES (e.g. "Claude Code") and slug ("cursor_agent")
    const claudeModel = buildCommandPaletteModel({
      query: DISPLAY_NAMES.claude,
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: SAMPLE_PRESETS,
      hasActiveFilters: false,
      conversations: [],
    });
    const dimItems = claudeModel.groups.find((group) => group.id === "dimensions")?.items ?? [];
    expect(
      dimItems.some((item) => item.action.kind === "filter-source" && item.action.value === "claude"),
    ).toBe(true);

    // Search by source slug matches the source quick filter even when display name differs
    const slugModel = buildCommandPaletteModel({
      query: "cursor_agent",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    const slugDims = slugModel.groups.find((group) => group.id === "dimensions")?.items ?? [];
    expect(slugDims.map((item) => item.action)).toEqual([
      { kind: "filter-source", value: "cursor_agent" },
    ]);

    // Searching "codex" matches source "codex" and NOT unrelated "settings-conversation-index"
    const codexModel = buildCommandPaletteModel({
      query: "codex",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(
      codexModel.flatItems.some(
        (item) => item.action.kind === "settings-anchor" && item.action.anchor === "settings-conversation-index",
      ),
    ).toBe(false);
    expect(
      codexModel.flatItems.some(
        (item) => item.action.kind === "filter-source" && item.action.value === "codex",
      ),
    ).toBe(true);

    // Searching observed project and model
    const projectModel = buildCommandPaletteModel({
      query: "api-server",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(projectModel.groups.find((group) => group.id === "dimensions")?.items.map((i) => i.action)).toEqual([
      { kind: "filter-project", value: "/Users/dev/api-server" },
    ]);

    const modelSearch = buildCommandPaletteModel({
      query: "gpt-5",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(modelSearch.groups.find((group) => group.id === "dimensions")?.items.map((i) => i.action)).toEqual([
      { kind: "filter-model", value: "gpt-5" },
    ]);

    const providerSearch = buildCommandPaletteModel({
      query: "接口 anthropic",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(
      providerSearch.groups.find((group) => group.id === "dimensions")?.items.map((item) => item.action),
    ).toEqual([{ kind: "filter-provider", value: "anthropic" }]);

    const rangeSearch = buildCommandPaletteModel({
      query: "时间范围",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(
      rangeSearch.flatItems
        .filter((item) => item.action.kind === "range-preset")
        .map((item) => item.action.kind === "range-preset" && item.action.preset),
    ).toEqual(["today", "7", "30", "month", "all"]);

    // Searching settings sub-anchor by multi-term Chinese query
    const budgetSearch = buildCommandPaletteModel({
      query: "设置 预算",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: [],
    });
    expect(
      budgetSearch.flatItems.some(
        (item) => item.action.kind === "settings-anchor" && item.action.anchor === "settings-budget",
      ),
    ).toBe(true);
  });

  it("keeps up to 8 backend-matched conversations during search including body-snippet matches", () => {
    const matchedRows = Array.from({ length: 10 }, (_, index) =>
      makeConversation({
        source: "codex",
        session_id: `hit-${index + 1}`,
        title: `无关标题 ${index + 1}`,
        match_field: "body",
        match_snippet: `...命中关键词 alpha #${index + 1}...`,
      }),
    );

    const model = buildCommandPaletteModel({
      query: "alpha",
      isMac: true,
      options: SAMPLE_OPTIONS,
      filterPresets: [],
      hasActiveFilters: false,
      conversations: matchedRows,
    });

    const convItems = model.groups.find((group) => group.id === "conversations")?.items ?? [];
    expect(convItems).toHaveLength(SEARCH_CONVERSATION_LIMIT);
    expect(convItems[0]?.snippet).toBe("...命中关键词 alpha #1...");
  });
});

describe("resolveDimensionQuickFilter & stepCommandIndex", () => {
  const baseFilter: Filter = {
    from: "2026-08-01T00:00:00.000Z",
    to: "2026-08-18T23:59:59.999Z",
    sources: ["claude"],
    models: ["gpt-5"],
    projects: ["/Users/dev/a"],
    providers: ["openai"],
  };

  it("switches to overview when applying a dimension quick filter from a non-shared-filter view", () => {
    for (const nonFilterView of [
      "settings",
      "worktime",
      "report",
      "cursor",
      "cursor-sessions",
      "work-notes",
      "instructions",
    ] as const) {
      const resolved = resolveDimensionQuickFilter(nonFilterView, baseFilter, {
        kind: "filter-project",
        value: "/Users/dev/b",
      });
      expect(resolved.targetView).toBe("overview");
      expect(resolved.switchedToOverview).toBe(true);
      expect(resolved.nextFilter.projects).toEqual(["/Users/dev/b"]);
      expect(resolved.nextFilter.sources).toEqual(["claude"]);
    }
  });

  it("keeps the current view when applying a dimension quick filter on a shared-filter view", () => {
    const resolvedSource = resolveDimensionQuickFilter("model", baseFilter, {
      kind: "filter-source",
      value: "codex",
    });
    expect(resolvedSource.targetView).toBe("model");
    expect(resolvedSource.switchedToOverview).toBe(false);
    expect(resolvedSource.nextFilter.sources).toEqual(["codex"]);

    const resolvedModel = resolveDimensionQuickFilter("overview", baseFilter, {
      kind: "filter-model",
      value: "claude-opus-4-1",
    });
    expect(resolvedModel.targetView).toBe("overview");
    expect(resolvedModel.switchedToOverview).toBe(false);
    expect(resolvedModel.nextFilter.models).toEqual(["claude-opus-4-1"]);

    const resolvedProvider = resolveDimensionQuickFilter("worktime", baseFilter, {
      kind: "filter-provider",
      value: "anthropic",
    });
    expect(resolvedProvider.targetView).toBe("overview");
    expect(resolvedProvider.nextFilter.providers).toEqual(["anthropic"]);
  });

  it("wraps selection index forward and backward cleanly", () => {
    expect(stepCommandIndex(0, 0, 1)).toBe(-1);
    expect(stepCommandIndex(0, 3, 1)).toBe(1);
    expect(stepCommandIndex(2, 3, 1)).toBe(0);
    expect(stepCommandIndex(0, 3, -1)).toBe(2);
    expect(stepCommandIndex(-1, 3, 1)).toBe(0);
    expect(stepCommandIndex(-1, 3, -1)).toBe(2);
  });
});
