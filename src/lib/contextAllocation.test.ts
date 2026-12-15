import { describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/index";
import type { ConversationContextManifest } from "../types";
import { NO_INJECTION_SNAPSHOT_NOTE, contextItemKey } from "./conversationContext";
import {
  CONTEXT_GRID_CELL_COUNT,
  buildContextAllocation,
  contextAllocationCategoryLabel,
  layoutContextTreemap,
} from "./contextAllocation";

const CLAUDE_DISK_ONLY_FIXTURE: ConversationContextManifest = {
  items: [
    {
      layer: "observed",
      kind: "tool",
      id: "Read",
      label: "Read",
      load_mode: "observed",
      meta: { call_count: 5 },
    },
    {
      layer: "on_disk_possible",
      kind: "instruction",
      id: "/workspace/proj/CLAUDE.md",
      label: "CLAUDE.md",
      path: "/workspace/proj/CLAUDE.md",
      load_mode: "always",
      char_count: 4_800,
    },
    {
      layer: "on_disk_possible",
      kind: "skill",
      id: "user:review",
      label: "review",
      path: "/home/dev/.claude/skills/review/SKILL.md",
      load_mode: "on_demand",
      char_count: 2_400,
    },
  ],
  has_injected_snapshot: false,
  injected_note: NO_INJECTION_SNAPSHOT_NOTE,
  on_disk_note: "下列文件与 MCP server 名来自磁盘扫描，可能生效 / 磁盘存在，不是本轮一定进了上下文。",
};

const CURSOR_EXPIRED_DEGRADED_FIXTURE: ConversationContextManifest = {
  items: [
    {
      layer: "on_disk_possible",
      kind: "rule",
      id: ".cursor/rules/style.mdc",
      label: "style.mdc",
      path: "/workspace/proj/.cursor/rules/style.mdc",
      load_mode: "always",
      char_count: 3_200,
    },
  ],
  has_injected_snapshot: false,
  metrics_from_cache: false,
  volume_is_estimate: true,
  injected_note: "注入快照已过期（Cursor 只保留约 40 天），以下为按当前磁盘状态重建",
};

const CURSOR_LIVE_FIXTURE: ConversationContextManifest = {
  items: [
    {
      layer: "injected",
      kind: "instruction",
      id: "user_info",
      label: "环境信息",
      load_mode: "always",
      char_count: 1_000,
    },
    {
      layer: "injected",
      kind: "rule",
      id: ".cursor/rules/core.mdc",
      label: "core.mdc",
      path: ".cursor/rules/core.mdc",
      load_mode: "always",
      char_count: 2_000,
    },
    {
      layer: "injected",
      kind: "skill",
      id: "/home/dev/.cursor/skills/deploy/SKILL.md",
      label: "deploy",
      path: "/home/dev/.cursor/skills/deploy/SKILL.md",
      load_mode: "always",
      char_count: 3_000,
      is_noise: true,
    },
    {
      layer: "injected",
      kind: "mcp_server",
      id: "docs",
      label: "docs",
      load_mode: "always",
      injection_status: "connected",
      char_count: 1_000,
      meta: { tool_count: 4 },
    },
    {
      layer: "injected",
      kind: "instruction",
      id: "unrecognized",
      label: "未识别 1000 字符",
      char_count: 1_000,
    },
    {
      layer: "observed",
      kind: "tool",
      id: "docs__search",
      label: "docs__search",
      load_mode: "observed",
      meta: { call_count: 2 },
    },
    {
      layer: "on_disk_possible",
      kind: "instruction",
      id: "AGENTS.md",
      label: "AGENTS.md",
      path: "/workspace/proj/AGENTS.md",
      load_mode: "always",
      char_count: 50_000,
    },
  ],
  has_injected_snapshot: true,
  metrics_from_cache: false,
  volume_is_estimate: true,
  injected_note: "下列条目已注入本会话首轮上下文。",
};

const GROK_MIXED_MCP_FIXTURE: ConversationContextManifest = {
  items: [
    {
      layer: "injected",
      kind: "instruction",
      id: "/workspace/proj/AGENTS.md",
      label: "AGENTS.md",
      path: "/workspace/proj/AGENTS.md",
      load_mode: "always",
      char_count: 3_000,
    },
    {
      layer: "injected",
      kind: "mcp_server",
      id: "github",
      label: "github",
      load_mode: "always",
      injection_status: "connected",
      char_count: 1_000,
      is_noise: true,
      meta: { tool_count: 12 },
    },
    {
      layer: "injected",
      kind: "mcp_server",
      id: "figma",
      label: "figma",
      injection_status: "auth_required",
      char_count: null,
      meta: { error_type: "auth_required" },
    },
    {
      layer: "injected",
      kind: "mcp_server",
      id: "broken",
      label: "broken",
      injection_status: "failed",
      char_count: 500,
    },
    {
      layer: "on_disk_possible",
      kind: "skill",
      id: "user:unused",
      label: "unused",
      load_mode: "on_demand",
      char_count: 9_000,
      is_unused_install: true,
    },
  ],
  has_injected_snapshot: true,
  metrics_from_cache: false,
  volume_is_estimate: false,
  injected_note: "下列条目已注入本会话首轮上下文。",
};

describe("buildContextAllocation (ADR 0022 evidence gating)", () => {
  it("returns null for sources without an injection snapshot even when disk items have char_count", () => {
    expect(buildContextAllocation(CLAUDE_DISK_ONLY_FIXTURE)).toBeNull();
  });

  it("returns null for expired Cursor sessions degraded to disk rebuild", () => {
    expect(buildContextAllocation(CURSOR_EXPIRED_DEGRADED_FIXTURE)).toBeNull();
  });

  it("returns null when a manifest only has on_disk_possible items even if has_injected_snapshot is omitted", () => {
    expect(
      buildContextAllocation({
        items: [
          {
            layer: "on_disk_possible",
            kind: "instruction",
            id: "AGENTS.md",
            label: "AGENTS.md",
            char_count: 8_000,
          },
        ],
      }),
    ).toBeNull();
  });

  it("returns null when injected items have zero quantifiable characters or are all disconnected MCPs", () => {
    expect(
      buildContextAllocation({
        items: [
          {
            layer: "injected",
            kind: "mcp_server",
            id: "figma",
            label: "figma",
            injection_status: "auth_required",
            char_count: null,
          },
          {
            layer: "injected",
            kind: "instruction",
            id: "empty",
            label: "empty",
            char_count: 0,
          },
          {
            layer: "on_disk_possible",
            kind: "instruction",
            id: "disk-only",
            label: "disk-only",
            char_count: 4_000,
          },
        ],
        has_injected_snapshot: true,
      }),
    ).toBeNull();
  });

  it("includes only quantifiable injected items, excludes on_disk_possible and disconnected MCPs, and uses shared item keys", () => {
    const cursor = buildContextAllocation(CURSOR_LIVE_FIXTURE);
    if (!cursor) {
      throw new Error("expected allocation for live Cursor snapshot");
    }
    // Total injected chars = 1000 + 2000 + 3000 + 1000 + 1000 = 8000 (50_000 disk AGENTS.md MUST be excluded!)
    expect(cursor.totalChars).toBe(8_000);
    expect(cursor.totalEstimatedTokens).toBe(2_000);
    expect(cursor.volumeIsEstimate).toBe(true);
    expect(cursor.fromCache).toBe(false);
    expect(cursor.items).toHaveLength(5);
    expect(cursor.items.every((entry) => entry.item.layer === "injected")).toBe(true);
    expect(cursor.items.some((entry) => entry.itemKey.startsWith("on_disk_possible:"))).toBe(false);
    expect(cursor.items.some((entry) => entry.itemKey.startsWith("observed:"))).toBe(false);
    expect(cursor.items.map((entry) => entry.itemKey)).toEqual([
      contextItemKey("injected", "instruction", "user_info"),
      contextItemKey("injected", "rule", ".cursor/rules/core.mdc"),
      contextItemKey("injected", "skill", "/home/dev/.cursor/skills/deploy/SKILL.md"),
      contextItemKey("injected", "mcp_server", "docs"),
      contextItemKey("injected", "instruction", "unrecognized"),
    ]);
    expect(cursor.items.map((entry) => entry.category)).toEqual([
      "instruction",
      "rule",
      "skill",
      "mcp_server",
      "unrecognized",
    ]);

    const grok = buildContextAllocation(GROK_MIXED_MCP_FIXTURE);
    if (!grok) {
      throw new Error("expected allocation for Grok snapshot");
    }
    expect(grok.totalChars).toBe(4_000);
    expect(grok.items.map((entry) => entry.itemKey)).toEqual([
      contextItemKey("injected", "instruction", "/workspace/proj/AGENTS.md"),
      contextItemKey("injected", "mcp_server", "github"),
    ]);
    expect(grok.items[1]?.isNoise).toBe(true);
  });

  it("preserves cached-metrics honesty flag when snapshot was cleaned up", () => {
    const cached = buildContextAllocation({
      items: [
        {
          layer: "injected",
          kind: "skill",
          id: "review",
          label: "review",
          char_count: 400,
        },
      ],
      has_injected_snapshot: true,
      metrics_from_cache: true,
      volume_is_estimate: true,
      injected_note: "注入快照已清理，下列度量结果来自缓存。",
    });
    expect(cached?.fromCache).toBe(true);
    expect(cached?.volumeIsEstimate).toBe(true);
    expect(cached?.cells).toHaveLength(CONTEXT_GRID_CELL_COUNT);
  });
});

describe("400-cell grid allocation", () => {
  it("apportions exact proportional cells summing to 400", () => {
    // 1000 / 8000 = 50 cells, 2000 = 100, 3000 = 150, 1000 = 50, 1000 = 50 -> exact 400
    const allocation = buildContextAllocation(CURSOR_LIVE_FIXTURE);
    if (!allocation) {
      throw new Error("expected allocation");
    }
    expect(allocation.cells).toHaveLength(400);
    expect(allocation.items.map((entry) => entry.cellCount)).toEqual([50, 100, 150, 50, 50]);
    expect(allocation.categories.map((cat) => [cat.category, cat.cellCount])).toEqual([
      ["instruction", 50],
      ["rule", 100],
      ["skill", 150],
      ["mcp_server", 50],
      ["unrecognized", 50],
    ]);
    expect(allocation.cells.map((cell) => cell.index)).toEqual(
      Array.from({ length: 400 }, (_, i) => i),
    );
  });

  it("guarantees at least 1 cell for tiny injected items while keeping total strictly 400", () => {
    const allocation = buildContextAllocation({
      items: [
        {
          layer: "injected",
          kind: "rule",
          id: "huge",
          label: "huge",
          char_count: 99_900,
        },
        {
          layer: "injected",
          kind: "mcp_server",
          id: "tiny",
          label: "tiny",
          injection_status: "connected",
          char_count: 100,
        },
      ],
      has_injected_snapshot: true,
    });
    if (!allocation) {
      throw new Error("expected allocation");
    }
    expect(allocation.cells).toHaveLength(400);
    expect(allocation.items.map((entry) => [entry.item.id, entry.cellCount])).toEqual([
      ["huge", 399],
      ["tiny", 1],
    ]);
  });
});

describe("layoutContextTreemap", () => {
  it("covers 100% of [0, 100] x [0, 100] with non-overlapping proportional rectangles", () => {
    const allocation = buildContextAllocation(CURSOR_LIVE_FIXTURE);
    if (!allocation) {
      throw new Error("expected allocation");
    }
    const rects = layoutContextTreemap(allocation);
    expect(rects).toHaveLength(allocation.items.length);

    let totalArea = 0;
    for (const rect of rects) {
      expect(rect.left).toBeGreaterThanOrEqual(-1e-6);
      expect(rect.top).toBeGreaterThanOrEqual(-1e-6);
      expect(rect.width).toBeGreaterThan(0);
      expect(rect.height).toBeGreaterThan(0);
      expect(rect.left + rect.width).toBeLessThanOrEqual(100 + 1e-6);
      expect(rect.top + rect.height).toBeLessThanOrEqual(100 + 1e-6);
      const area = rect.width * rect.height;
      totalArea += area;
      expect(area / 10_000).toBeCloseTo(rect.share, 3);
    }
    expect(totalArea).toBeCloseTo(10_000, 2);

    // Multi-item per category also preserves exact area and non-overlap
    const multiCat = buildContextAllocation({
      items: [
        { layer: "injected", kind: "rule", id: "r1", label: "r1", char_count: 3_000 },
        { layer: "injected", kind: "rule", id: "r2", label: "r2", char_count: 1_000 },
        { layer: "injected", kind: "skill", id: "s1", label: "s1", char_count: 2_500 },
        { layer: "injected", kind: "skill", id: "s2", label: "s2", char_count: 1_500 },
        { layer: "injected", kind: "skill", id: "s3", label: "s3", char_count: 500 },
        {
          layer: "injected",
          kind: "mcp_server",
          id: "m1",
          label: "m1",
          injection_status: "connected",
          char_count: 1_500,
        },
      ],
      has_injected_snapshot: true,
    });
    const multiRects = layoutContextTreemap(multiCat!);
    expect(multiRects).toHaveLength(6);
    const multiArea = multiRects.reduce((sum, rect) => sum + rect.width * rect.height, 0);
    expect(multiArea).toBeCloseTo(10_000, 2);
    for (const rect of multiRects) {
      expect((rect.width * rect.height) / 10_000).toBeCloseTo(rect.share, 3);
    }

    // Pairwise non-overlap check
    for (let i = 0; i < rects.length; i += 1) {
      for (let j = i + 1; j < rects.length; j += 1) {
        const a = rects[i];
        const b = rects[j];
        const overlapX = Math.min(a.left + a.width, b.left + b.width) - Math.max(a.left, b.left);
        const overlapY = Math.min(a.top + a.height, b.top + b.height) - Math.max(a.top, b.top);
        const overlapArea = Math.max(0, overlapX) * Math.max(0, overlapY);
        expect(overlapArea).toBeLessThan(1e-4);
      }
    }
  });

  it("translates category labels across zh-CN and en", () => {
    expect(contextAllocationCategoryLabel("instruction")).toBe("指令");
    expect(contextAllocationCategoryLabel("rule")).toBe("规则");
    expect(contextAllocationCategoryLabel("skill")).toBe("Skill");
    expect(contextAllocationCategoryLabel("mcp_server")).toBe("MCP");
    expect(contextAllocationCategoryLabel("unrecognized")).toBe("未识别");
    setActiveLocale("en");
    try {
      expect(contextAllocationCategoryLabel("instruction")).toBe("Instruction");
      expect(contextAllocationCategoryLabel("rule")).toBe("Rule");
      expect(contextAllocationCategoryLabel("unrecognized")).toBe("Unrecognized");
    } finally {
      setActiveLocale("zh-CN");
    }
  });
});
