import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_INJECTION_SNAPSHOT_NOTE, contextItemKey } from "../lib/conversationContext";
import type { ConversationContextManifest } from "../types";
import { ConversationContextManifestPanel } from "./ConversationContextManifest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));

const unusedOnlyManifest: ConversationContextManifest = {
  items: [
    {
      layer: "on_disk_possible",
      kind: "skill",
      id: "user:deploy",
      label: "deploy",
      is_unused_install: true,
    },
  ],
  has_injected_snapshot: true,
  injected_note: "下列条目已注入本会话首轮上下文。",
};

const cursorInjectedManifest: ConversationContextManifest = {
  items: [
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
      id: "/home/dev/.cursor/skills/review/SKILL.md",
      label: "review",
      path: "/home/dev/.cursor/skills/review/SKILL.md",
      load_mode: "always",
      char_count: 1_200,
      is_noise: true,
    },
    {
      layer: "injected",
      kind: "mcp_server",
      id: "docs",
      label: "docs",
      load_mode: "always",
      injection_status: "connected",
      char_count: 800,
      meta: { tool_count: 3 },
    },
    {
      layer: "on_disk_possible",
      kind: "instruction",
      id: "AGENTS.md",
      label: "AGENTS.md",
      path: "/workspace/proj/AGENTS.md",
      load_mode: "always",
      char_count: 40_000,
    },
  ],
  has_injected_snapshot: true,
  metrics_from_cache: false,
  volume_is_estimate: true,
  injected_note: "下列条目已注入本会话首轮上下文。",
};

const claudeDiskOnlyManifest: ConversationContextManifest = {
  items: [
    {
      layer: "observed",
      kind: "tool",
      id: "Read",
      label: "Read",
      load_mode: "observed",
      meta: { call_count: 3 },
    },
    {
      layer: "on_disk_possible",
      kind: "instruction",
      id: "/workspace/proj/CLAUDE.md",
      label: "CLAUDE.md",
      path: "/workspace/proj/CLAUDE.md",
      load_mode: "always",
      char_count: 6_000,
    },
  ],
  has_injected_snapshot: false,
  injected_note: NO_INJECTION_SNAPSHOT_NOTE,
  on_disk_note: "下列文件与 MCP server 名来自磁盘扫描，可能生效 / 磁盘存在，不是本轮一定进了上下文。",
};

describe("ConversationContextManifestPanel", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it("shows disk-only installs in their own group and keeps them out of the collapsed summary", () => {
    render(
      <ConversationContextManifestPanel
        manifest={unusedOnlyManifest}
        source="grok"
        sessionId="s1"
      />,
    );
    expect(screen.getByText(/可能生效 0/)).toBeTruthy();
    expect(screen.queryByText(/白装了/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText("白装了 · 1")).toBeTruthy();
    expect(screen.getByText("deploy")).toBeTruthy();
    expect(screen.queryByRole("group", { name: "400 格上下文方块图" })).toBeNull();
  });

  it("renders a 400-cell grid and treemap toggle for real injected snapshots and excludes disk-only items", () => {
    const { container } = render(
      <ConversationContextManifestPanel
        manifest={cursorInjectedManifest}
        source="cursor_agent"
        sessionId="s-cursor"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));

    const grid = screen.getByRole("group", { name: "400 格上下文方块图" });
    const cells = within(grid).getAllByRole("button");
    expect(cells).toHaveLength(400);

    // Disk-only AGENTS.md (40,000 chars) must NEVER appear inside the injected visualization
    const diskKey = contextItemKey("on_disk_possible", "instruction", "AGENTS.md");
    expect(grid.querySelector(`[data-context-item-key="${CSS.escape(diskKey)}"]`)).toBeNull();

    // Switch to area treemap
    fireEvent.click(screen.getByRole("radio", { name: "面积树图" }));
    expect(screen.queryByRole("group", { name: "400 格上下文方块图" })).toBeNull();
    const treemap = screen.getByRole("group", { name: "上下文面积树图" });
    const tiles = within(treemap).getAllByRole("button");
    expect(tiles).toHaveLength(3);
    expect(treemap.querySelector(`[data-context-item-key="${CSS.escape(diskKey)}"]`)).toBeNull();

    // Switch back to 400-cell grid
    fireEvent.click(screen.getByRole("radio", { name: "400 格方块图" }));
    expect(container.querySelectorAll(".conversation-context-cell")).toHaveLength(400);
  });

  it("links hover and click highlights bidirectionally between chart and item list via shared item keys", () => {
    const { container } = render(
      <ConversationContextManifestPanel
        manifest={cursorInjectedManifest}
        source="cursor_agent"
        sessionId="s-link"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));

    const mcpKey = contextItemKey("injected", "mcp_server", "docs");
    const ruleKey = contextItemKey("injected", "rule", ".cursor/rules/core.mdc");

    const grid = screen.getByRole("group", { name: "400 格上下文方块图" });
    const mcpCell = grid.querySelector<HTMLButtonElement>(
      `[data-context-item-key="${CSS.escape(mcpKey)}"]`,
    );
    const mcpRow = container.querySelector<HTMLLIElement>(
      `li[data-context-item-key="${CSS.escape(mcpKey)}"]`,
    );
    const ruleRow = container.querySelector<HTMLLIElement>(
      `li[data-context-item-key="${CSS.escape(ruleKey)}"]`,
    );
    expect(mcpCell).not.toBeNull();
    expect(mcpRow).not.toBeNull();
    expect(ruleRow).not.toBeNull();

    // Chart hover -> list row highlights
    fireEvent.mouseEnter(mcpCell!);
    expect(mcpRow?.className).toContain("is-linked-hover");
    fireEvent.mouseLeave(grid);
    expect(mcpRow?.className).not.toContain("is-linked-hover");

    // Chart click -> pins selection on both chart and list row (persists across treemap switch)
    fireEvent.click(mcpCell!);
    expect(mcpCell?.getAttribute("aria-pressed")).toBe("true");
    expect(mcpRow?.className).toContain("is-selected");

    fireEvent.click(screen.getByRole("radio", { name: "面积树图" }));
    const treemap = screen.getByRole("group", { name: "上下文面积树图" });
    const mcpTile = treemap.querySelector<HTMLButtonElement>(
      `[data-context-item-key="${CSS.escape(mcpKey)}"]`,
    );
    expect(mcpTile?.getAttribute("aria-pressed")).toBe("true");

    // List row hover -> treemap tile highlights
    const ruleTile = treemap.querySelector<HTMLButtonElement>(
      `[data-context-item-key="${CSS.escape(ruleKey)}"]`,
    );
    fireEvent.mouseEnter(ruleRow!);
    expect(ruleTile?.className).toContain("is-active");
    fireEvent.mouseLeave(ruleRow!);

    // List row click -> switches selection to rule item on both list and chart
    fireEvent.click(ruleRow!);
    expect(ruleTile?.getAttribute("aria-pressed")).toBe("true");
    expect(mcpTile?.getAttribute("aria-pressed")).toBe("false");
    expect(ruleRow?.className).toContain("is-selected");
  });

  it("never renders the allocation chart for disk-only sources without an injection snapshot", () => {
    render(
      <ConversationContextManifestPanel
        manifest={claudeDiskOnlyManifest}
        source="claude"
        sessionId="s-claude"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText("CLAUDE.md")).toBeTruthy();
    expect(screen.queryByRole("group", { name: "400 格上下文方块图" })).toBeNull();
    expect(screen.queryByRole("group", { name: "上下文面积树图" })).toBeNull();
    expect(screen.queryByText("已注入上下文构成")).toBeNull();
  });

  it("marks cached injected metrics honestly when rendering from cache", () => {
    render(
      <ConversationContextManifestPanel
        manifest={{
          items: [
            {
              layer: "injected",
              kind: "skill",
              id: "review",
              label: "review",
              char_count: 1_000,
            },
          ],
          has_injected_snapshot: true,
          metrics_from_cache: true,
          volume_is_estimate: true,
          injected_note: "注入快照已清理，下列度量结果来自缓存。",
        }}
        source="cursor_agent"
        sessionId="s-cached"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText("缓存度量")).toBeTruthy();
    expect(screen.getByRole("group", { name: "400 格上下文方块图" })).toBeTruthy();
  });

  it("opens collapsed editor-builtin group on chart click and clears selection cleanly", () => {
    const builtinKey = contextItemKey("injected", "skill", "editor_builtin:env-setup");
    const { container } = render(
      <ConversationContextManifestPanel
        manifest={{
          items: [
            {
              layer: "injected",
              kind: "instruction",
              id: "user_info",
              label: "环境信息",
              char_count: 1_000,
            },
            {
              layer: "injected",
              kind: "skill",
              id: "editor_builtin:env-setup",
              label: "env-setup",
              char_count: 1_000,
              meta: { config_scope: "editor_builtin" },
            },
          ],
          has_injected_snapshot: true,
          volume_is_estimate: true,
        }}
        source="cursor_agent"
        sessionId="s-builtin"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    const details = container.querySelector<HTMLDetailsElement>("details.conversation-context-builtin");
    expect(details?.open).toBe(false);

    const grid = screen.getByRole("group", { name: "400 格上下文方块图" });
    const builtinCell = grid.querySelector<HTMLButtonElement>(
      `[data-context-item-key="${CSS.escape(builtinKey)}"]`,
    );
    fireEvent.click(builtinCell!);
    expect(details?.open).toBe(true);

    const clearButton = screen.getByRole("button", { name: "清除锁定" });
    fireEvent.click(clearButton);
    expect(builtinCell?.getAttribute("aria-pressed")).toBe("false");
  });

  it("does not render a fake injected chart for expired Cursor rebuilds or disconnected-only Grok MCPs", () => {
    const { rerender } = render(
      <ConversationContextManifestPanel
        manifest={{
          items: [
            {
              layer: "on_disk_possible",
              kind: "rule",
              id: ".cursor/rules/core.mdc",
              label: "core.mdc",
              load_mode: "always",
              char_count: 5_000,
            },
          ],
          has_injected_snapshot: false,
          volume_is_estimate: true,
          injected_note: "注入快照已过期（Cursor 只保留约 40 天），以下为按当前磁盘状态重建",
        }}
        source="cursor_agent"
        sessionId="s-expired"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.queryByRole("group", { name: "400 格上下文方块图" })).toBeNull();

    rerender(
      <ConversationContextManifestPanel
        manifest={{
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
              layer: "on_disk_possible",
              kind: "instruction",
              id: "AGENTS.md",
              label: "AGENTS.md",
              char_count: 3_000,
            },
          ],
          has_injected_snapshot: true,
        }}
        source="grok"
        sessionId="s-grok-none"
      />,
    );
    expect(screen.queryByRole("group", { name: "400 格上下文方块图" })).toBeNull();
  });
});
