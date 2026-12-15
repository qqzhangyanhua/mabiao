import { describe, expect, it } from "vitest";
import type { Filter } from "../types";
import { customRangeFilter, rangeFromPreset } from "./format";
import { views } from "./viewHash";
import {
  FILTER_PRESETS_STORAGE_KEY,
  MAX_FILTER_PRESETS,
  SHARED_FILTER_VIEWS,
  deleteFilterPreset,
  describeFilterPreset,
  findMatchingFilterPreset,
  matchesFilterPreset,
  parseFilterPresets,
  readFilterPresets,
  resolveFilterPreset,
  saveFilterPreset,
  viewHasSharedFilters,
  writeFilterPresets,
  type FilterPreset,
} from "./filterPresets";

function makeFilter(partial: Partial<Filter> = {}): Filter {
  return {
    from: null,
    to: null,
    projects: [],
    sources: [],
    models: [],
    providers: [],
    ...partial,
  };
}

function makeMemoryStorage(initial: Record<string, string> = {}): Storage {
  const store = new Map<string, string>(Object.entries(initial));
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key) {
      return store.get(key) ?? null;
    },
    key(index) {
      return [...store.keys()][index] ?? null;
    },
    removeItem(key) {
      store.delete(key);
    },
    setItem(key, value) {
      store.set(key, value);
    },
  };
}

describe("viewHasSharedFilters", () => {
  it("returns true for the 7 views with shared topbar filters and false for the other 7 views", () => {
    const shown = views.filter((view) => viewHasSharedFilters(view));
    const hidden = views.filter((view) => !viewHasSharedFilters(view));
    expect(shown).toEqual([
      "overview",
      "trend",
      "application",
      "model",
      "provider",
      "project",
      "conversations",
    ]);
    expect(hidden).toEqual([
      "report",
      "work-notes",
      "cursor",
      "cursor-sessions",
      "worktime",
      "instructions",
      "settings",
    ]);
    expect(SHARED_FILTER_VIEWS).toHaveLength(7);
  });
});

describe("parseFilterPresets & storage round-trip", () => {
  it("falls back safely to an empty array for null, empty, corrupt JSON, or non-array payloads", () => {
    expect(parseFilterPresets(null)).toEqual([]);
    expect(parseFilterPresets("")).toEqual([]);
    expect(parseFilterPresets("{broken")).toEqual([]);
    expect(parseFilterPresets("{}")).toEqual([]);
    expect(parseFilterPresets('"text"')).toEqual([]);
    expect(parseFilterPresets("123")).toEqual([]);
  });

  it("sanitizes stored items, strips custom dates from relative presets, preserves unlabeled empty strings, and caps at 20", () => {
    const raw = JSON.stringify([
      {
        id: "p-1",
        name: "  本月主力  ",
        preset: "month",
        customFrom: "2026-08-01",
        customTo: "2026-08-31",
        projects: ["/repo/a", "", "/repo/a", 42],
        sources: ["claude", "codex"],
        models: ["claude-opus-4"],
        providers: ["", "anthropic"],
      },
      {
        id: "p-2",
        name: "八月复盘",
        preset: "custom",
        customFrom: "2026-08-01",
        customTo: "2026-08-15",
        projects: [],
        sources: ["codex"],
        models: [],
        providers: [],
      },
      // Invalid entries that must be dropped safely
      {
        id: "bad-empty-name",
        name: "   ",
        preset: "7",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      },
      {
        id: "bad-preset",
        name: "未知预设",
        preset: "year",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      },
      {
        id: "bad-custom-missing",
        name: "缺日期",
        preset: "custom",
        customFrom: "2026-08-01",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      },
      {
        id: "bad-custom-order",
        name: "反序日期",
        preset: "custom",
        customFrom: "2026-08-15",
        customTo: "2026-08-01",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      },
      // Duplicate trimmed name ignored on parse
      {
        id: "p-dup-name",
        name: "本月主力",
        preset: "today",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      },
      null,
      "not-an-object",
    ]);

    const parsed = parseFilterPresets(raw);
    expect(parsed).toEqual([
      {
        id: "p-1",
        name: "本月主力",
        preset: "month",
        projects: ["/repo/a", ""],
        sources: ["claude", "codex"],
        models: ["claude-opus-4"],
        providers: ["", "anthropic"],
      },
      {
        id: "p-2",
        name: "八月复盘",
        preset: "custom",
        customFrom: "2026-08-01",
        customTo: "2026-08-15",
        projects: [],
        sources: ["codex"],
        models: [],
        providers: [],
      },
    ]);
    expect("customFrom" in parsed[0]).toBe(false);
    expect("customTo" in parsed[0]).toBe(false);

    const overflow = Array.from({ length: 25 }, (_, i) => ({
      id: `id-${i}`,
      name: `预设 ${i + 1}`,
      preset: "7",
      projects: [],
      sources: [],
      models: [],
      providers: [],
    }));
    expect(parseFilterPresets(JSON.stringify(overflow))).toHaveLength(MAX_FILTER_PRESETS);
  });

  it("persists and reloads presets via localStorage key mabiao:filter-presets", () => {
    const storage = makeMemoryStorage();
    const items: FilterPreset[] = [
      {
        id: "p-1",
        name: "近 7 天 Claude",
        preset: "7",
        projects: ["/repo/app"],
        sources: ["claude"],
        models: [],
        providers: [],
      },
    ];
    expect(FILTER_PRESETS_STORAGE_KEY).toBe("mabiao:filter-presets");
    writeFilterPresets(items, storage);
    expect(readFilterPresets(storage)).toEqual(items);

    storage.setItem(FILTER_PRESETS_STORAGE_KEY, "{corrupt");
    expect(readFilterPresets(storage)).toEqual([]);
  });
});

describe("saveFilterPreset & deleteFilterPreset", () => {
  it("saves relative presets without custom dates and saves custom presets with local YYYY-MM-DD bounds", () => {
    const relativeRange = rangeFromPreset("last_week", new Date(2026, 7, 19, 10, 0, 0));
    const first = saveFilterPreset([], {
      name: "  上周复盘  ",
      preset: "last_week",
      filter: makeFilter({
        ...relativeRange,
        projects: ["/repo/a", "/repo/a", ""],
        sources: ["claude"],
        models: ["claude-opus-4"],
        providers: ["anthropic"],
      }),
    });

    expect(first.saved).not.toBeNull();
    expect(first.overwritten).toBe(false);
    expect(first.presets).toHaveLength(1);
    expect(first.saved).toMatchObject({
      name: "上周复盘",
      preset: "last_week",
      projects: ["/repo/a", ""],
      sources: ["claude"],
      models: ["claude-opus-4"],
      providers: ["anthropic"],
    });
    expect("customFrom" in (first.saved ?? {})).toBe(false);
    expect("customTo" in (first.saved ?? {})).toBe(false);

    // Custom range built from local dates must survive ISO round-trip in any local timezone
    const customRange = customRangeFilter("2026-08-01", "2026-08-05");
    const second = saveFilterPreset(first.presets, {
      name: "八月初冲刺",
      preset: "custom",
      filter: makeFilter({
        ...customRange,
        sources: ["codex"],
      }),
    });
    expect(second.saved).toMatchObject({
      name: "八月初冲刺",
      preset: "custom",
      customFrom: "2026-08-01",
      customTo: "2026-08-05",
      sources: ["codex"],
    });
    expect(second.presets).toHaveLength(2);
  });

  it("rejects empty names and invalid or unapplied custom date ranges", () => {
    const emptyName = saveFilterPreset([], {
      name: "   ",
      preset: "7",
      filter: makeFilter(),
    });
    expect(emptyName.saved).toBeNull();
    expect(emptyName.reason).toBe("empty_name");
    expect(emptyName.presets).toEqual([]);

    const missingCustom = saveFilterPreset([], {
      name: "未选区间",
      preset: "custom",
      filter: makeFilter({ from: null, to: null }),
    });
    expect(missingCustom.saved).toBeNull();
    expect(missingCustom.reason).toBe("invalid_custom_range");

    const reversedCustom = saveFilterPreset([], {
      name: "倒置区间",
      preset: "custom",
      filter: makeFilter(customRangeFilter("2026-08-10", "2026-08-02")),
    });
    expect(reversedCustom.saved).toBeNull();
    expect(reversedCustom.reason).toBe("invalid_custom_range");
  });

  it("overwrites on duplicate trimmed name, caps new distinct presets at 20, and frees capacity on delete", () => {
    let list: FilterPreset[] = [];
    for (let i = 1; i <= MAX_FILTER_PRESETS; i += 1) {
      const res = saveFilterPreset(list, {
        name: `预设 ${i}`,
        preset: "7",
        filter: makeFilter({ projects: [`/repo/${i}`] }),
      });
      expect(res.saved).not.toBeNull();
      list = res.presets;
    }
    expect(list).toHaveLength(MAX_FILTER_PRESETS);

    // 21st distinct name rejected at cap without losing existing entries
    const blocked = saveFilterPreset(list, {
      name: "预设 21",
      preset: "today",
      filter: makeFilter(),
    });
    expect(blocked.saved).toBeNull();
    expect(blocked.reason).toBe("limit_reached");
    expect(blocked.presets).toHaveLength(MAX_FILTER_PRESETS);

    // Duplicate trimmed name overwrites in place even at cap, preserving id
    const targetBefore = list[4];
    const overwritten = saveFilterPreset(list, {
      name: "  预设 5  ",
      preset: "month",
      filter: makeFilter({ sources: ["codex"], models: ["gpt-5"] }),
    });
    expect(overwritten.saved).not.toBeNull();
    expect(overwritten.overwritten).toBe(true);
    expect(overwritten.saved?.id).toBe(targetBefore.id);
    expect(overwritten.saved?.preset).toBe("month");
    expect(overwritten.saved?.sources).toEqual(["codex"]);
    expect(overwritten.presets).toHaveLength(MAX_FILTER_PRESETS);

    // Deleting a single preset removes only that entry and frees a slot
    const afterDelete = deleteFilterPreset(overwritten.presets, targetBefore.id);
    expect(afterDelete).toHaveLength(MAX_FILTER_PRESETS - 1);
    expect(afterDelete.some((item) => item.id === targetBefore.id)).toBe(false);
    expect(deleteFilterPreset(afterDelete, "missing-id")).toBe(afterDelete);

    const addedAfterDelete = saveFilterPreset(afterDelete, {
      name: "新预设",
      preset: "yesterday",
      filter: makeFilter({ providers: ["openai"] }),
    });
    expect(addedAfterDelete.saved).not.toBeNull();
    expect(addedAfterDelete.presets).toHaveLength(MAX_FILTER_PRESETS);
  });
});

describe("resolveFilterPreset", () => {
  it("dynamically re-evaluates relative presets across day, week, and month boundaries", () => {
    const yesterdayPreset: FilterPreset = {
      id: "p-y",
      name: "昨日巡检",
      preset: "yesterday",
      projects: ["/work/app"],
      sources: ["claude"],
      models: [],
      providers: [],
    };
    const dayOne = resolveFilterPreset(yesterdayPreset, new Date(2026, 7, 15, 11, 30, 0));
    expect(dayOne.preset).toBe("yesterday");
    expect(dayOne.filter.from).toBe(new Date(2026, 7, 14, 0, 0, 0, 0).toISOString());
    expect(dayOne.filter.to).toBe(new Date(2026, 7, 14, 23, 59, 59, 999).toISOString());

    const dayTwo = resolveFilterPreset(yesterdayPreset, new Date(2026, 7, 16, 8, 0, 0));
    expect(dayTwo.filter.from).toBe(new Date(2026, 7, 15, 0, 0, 0, 0).toISOString());
    expect(dayTwo.filter.to).toBe(new Date(2026, 7, 15, 23, 59, 59, 999).toISOString());

    // Across week boundary (Mon Aug 10 vs Mon Aug 17, 2026)
    const lastWeekPreset: FilterPreset = {
      id: "p-w",
      name: "上周周报",
      preset: "last_week",
      projects: [],
      sources: [],
      models: [],
      providers: [],
    };
    const weekA = resolveFilterPreset(lastWeekPreset, new Date(2026, 7, 12, 9, 0, 0)); // Wed Aug 12
    expect(weekA.filter.from).toBe(new Date(2026, 7, 3, 0, 0, 0, 0).toISOString()); // Mon Aug 3
    expect(weekA.filter.to).toBe(new Date(2026, 7, 9, 23, 59, 59, 999).toISOString()); // Sun Aug 9

    const weekB = resolveFilterPreset(lastWeekPreset, new Date(2026, 7, 19, 9, 0, 0)); // Wed Aug 19
    expect(weekB.filter.from).toBe(new Date(2026, 7, 10, 0, 0, 0, 0).toISOString()); // Mon Aug 10
    expect(weekB.filter.to).toBe(new Date(2026, 7, 16, 23, 59, 59, 999).toISOString()); // Sun Aug 16

    // Across month boundary (Aug vs Sept 2026)
    const monthPreset: FilterPreset = {
      id: "p-m",
      name: "本月追踪",
      preset: "month",
      projects: [],
      sources: ["codex"],
      models: [],
      providers: [],
    };
    const inAug = resolveFilterPreset(monthPreset, new Date(2026, 7, 20, 15, 0, 0));
    expect(inAug.filter.from).toBe(new Date(2026, 7, 1, 0, 0, 0, 0).toISOString());
    expect(inAug.filter.to).toBe(new Date(2026, 7, 20, 15, 0, 0).toISOString());

    const inSept = resolveFilterPreset(monthPreset, new Date(2026, 8, 3, 12, 0, 0));
    expect(inSept.filter.from).toBe(new Date(2026, 8, 1, 0, 0, 0, 0).toISOString());
    expect(inSept.filter.to).toBe(new Date(2026, 8, 3, 12, 0, 0).toISOString());

    const lastMonthPreset: FilterPreset = {
      id: "p-lm",
      name: "上月复盘",
      preset: "last_month",
      projects: [],
      sources: [],
      models: [],
      providers: [],
    };
    const lastMonthInSept = resolveFilterPreset(lastMonthPreset, new Date(2026, 8, 3, 12, 0, 0));
    expect(lastMonthInSept.filter.from).toBe(new Date(2026, 7, 1, 0, 0, 0, 0).toISOString());
    expect(lastMonthInSept.filter.to).toBe(new Date(2026, 7, 31, 23, 59, 59, 999).toISOString());

    const allPreset: FilterPreset = {
      id: "p-all",
      name: "全量历史",
      preset: "all",
      projects: [],
      sources: [],
      models: [],
      providers: [],
    };
    expect(resolveFilterPreset(allPreset, new Date(2026, 8, 3)).filter).toEqual({
      from: null,
      to: null,
      projects: [],
      sources: [],
      models: [],
      providers: [],
    });
  });

  it("restores exact local date bounds for custom presets regardless of current date and clones arrays", () => {
    const customPreset: FilterPreset = {
      id: "p-c",
      name: "发布窗口",
      preset: "custom",
      customFrom: "2026-08-01",
      customTo: "2026-08-05",
      projects: ["/work/app"],
      sources: ["claude"],
      models: ["claude-opus-4"],
      providers: ["anthropic"],
    };

    const resolved = resolveFilterPreset(customPreset, new Date(2026, 11, 25, 12, 0, 0));
    expect(resolved.preset).toBe("custom");
    expect(resolved.filter.from).toBe(new Date(2026, 7, 1, 0, 0, 0, 0).toISOString());
    expect(resolved.filter.to).toBe(new Date(2026, 7, 5, 23, 59, 59, 999).toISOString());
    expect(resolved.filter.projects).toEqual(["/work/app"]);

    resolved.filter.projects.push("/mutated");
    expect(customPreset.projects).toEqual(["/work/app"]);
  });
});

describe("matchesFilterPreset & findMatchingFilterPreset", () => {
  const presets: FilterPreset[] = [
    {
      id: "p-rel",
      name: "本月主力",
      preset: "month",
      projects: ["/work/a", "/work/b"],
      sources: ["claude", "codex"],
      models: ["claude-opus-4"],
      providers: ["", "anthropic"],
    },
    {
      id: "p-custom",
      name: "八月初",
      preset: "custom",
      customFrom: "2026-08-01",
      customTo: "2026-08-05",
      projects: [],
      sources: ["codex"],
      models: [],
      providers: [],
    },
  ];

  it("matches presets order-insensitively across all 4 dimensions and drops match on any single change", () => {
    const activeFilter = makeFilter({
      from: new Date(2026, 7, 1, 0, 0, 0, 0).toISOString(),
      to: new Date(2026, 7, 10, 9, 0, 0).toISOString(),
      projects: ["/work/b", "/work/a", "/work/a"],
      sources: ["codex", "claude"],
      models: ["claude-opus-4"],
      providers: ["anthropic", ""],
    });

    expect(findMatchingFilterPreset(presets, "month", activeFilter)?.id).toBe("p-rel");

    // Changing time preset drops match
    expect(findMatchingFilterPreset(presets, "7", activeFilter)).toBeNull();
    // Changing any single dimension drops match
    expect(
      findMatchingFilterPreset(presets, "month", { ...activeFilter, projects: ["/work/a"] }),
    ).toBeNull();
    expect(
      findMatchingFilterPreset(presets, "month", { ...activeFilter, sources: ["claude"] }),
    ).toBeNull();
    expect(findMatchingFilterPreset(presets, "month", { ...activeFilter, models: [] })).toBeNull();
    expect(
      findMatchingFilterPreset(presets, "month", { ...activeFilter, providers: ["anthropic"] }),
    ).toBeNull();
  });

  it("matches custom presets by exact local YYYY-MM-DD start and end dates", () => {
    const matching = makeFilter({
      ...customRangeFilter("2026-08-01", "2026-08-05"),
      sources: ["codex"],
    });
    expect(findMatchingFilterPreset(presets, "custom", matching)?.id).toBe("p-custom");

    const shiftedEnd = makeFilter({
      ...customRangeFilter("2026-08-01", "2026-08-06"),
      sources: ["codex"],
    });
    expect(matchesFilterPreset(presets[1], "custom", shiftedEnd)).toBe(false);

    const shiftedStart = makeFilter({
      ...customRangeFilter("2026-08-02", "2026-08-05"),
      sources: ["codex"],
    });
    expect(matchesFilterPreset(presets[1], "custom", shiftedStart)).toBe(false);
  });

  it("formats concise Chinese summaries for relative and custom presets", () => {
    expect(describeFilterPreset(presets[0])).toBe(
      "本月 · 2 个项目 · 2 个来源 · claude-opus-4 · 2 个接口",
    );
    expect(describeFilterPreset(presets[1])).toBe("2026-08-01 ~ 2026-08-05 · Codex");
    expect(
      describeFilterPreset({
        id: "p-empty",
        name: "全量近一周",
        preset: "7",
        projects: [],
        sources: [],
        models: [],
        providers: [],
      }),
    ).toBe("近 7 天 · 全部维度");
  });

  it("saves, persists, resolves, matches, and describes rolling last:Nh and 90-day presets", () => {
    const now = new Date("2026-08-15T18:00:00.000Z");
    const saved = saveFilterPreset([], {
      name: "近 24 小时 Claude",
      preset: "last:24h",
      filter: makeFilter({
        ...rangeFromPreset("last:24h", now),
        sources: ["claude"],
      }),
    });
    expect(saved.saved).not.toBeNull();
    expect(saved.saved?.preset).toBe("last:24h");

    const reparsed = parseFilterPresets(JSON.stringify(saved.presets));
    expect(reparsed).toHaveLength(1);
    expect(reparsed[0]?.preset).toBe("last:24h");
    expect(describeFilterPreset(reparsed[0])).toBe("最近 24 小时 · Claude Code");

    const resolved = resolveFilterPreset(reparsed[0], now);
    expect(resolved.preset).toBe("last:24h");
    expect(resolved.filter.from).toBe("2026-08-14T18:00:00.000Z");
    expect(resolved.filter.to).toBe("2026-08-15T18:00:00.000Z");

    expect(matchesFilterPreset(reparsed[0], "last:24h", resolved.filter)).toBe(true);
    expect(matchesFilterPreset(reparsed[0], "last:12h", resolved.filter)).toBe(false);

    const saved90 = saveFilterPreset(reparsed, {
      name: "季度回顾",
      preset: "90",
      filter: makeFilter(rangeFromPreset("90", now)),
    });
    expect(saved90.saved?.preset).toBe("90");
    expect(describeFilterPreset(saved90.saved!)).toBe("近 90 天 · 全部维度");
  });
});
