import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BODYLESS_CONVERSATION_SOURCES, DISPLAY_NAMES } from "../generated/displayIdentity";
import { useFilterPresets } from "../hooks/useFilterPresets";
import { useKeyboardShortcuts } from "../hooks/useKeyboardShortcuts";
import { useOnboardingChecklist } from "../hooks/useOnboardingChecklist";
import { StatefulUsageBackendFake } from "../hooks/usage/usageBackendFake";
import { useUsageData } from "../hooks/useUsageData";
import { clearDimensionFilters } from "../lib/filterChips";
import type { FilterPreset } from "../lib/filterPresets";
import { PALETTE_BUILTIN_ACTION_KINDS } from "../lib/commandPaletteCommands";
import { NAV_VIEWS } from "../lib/nav";
import { SETTINGS_TABS } from "../lib/settingsTabs";
import { bindInvokeQueue, resolveAct } from "../lib/conversationHookTestSupport";
import type {
  ConversationPage,
  ConversationSessionRow,
  Filter,
  FilterOptions,
} from "../types";
import { CommandPalette } from "./CommandPalette";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

const queue = bindInvokeQueue(invokeMock);

const EMPTY_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-18T23:59:59.999Z",
  sources: ["claude"],
  models: [],
  projects: [],
  providers: [],
};

const SAMPLE_OPTIONS: FilterOptions = {
  projects: ["/Users/dev/mabiao", "/Users/dev/backend"],
  sources: ["codex", "claude", "cursor_agent"],
  models: ["gpt-5", "claude-opus-4-1"],
  providers: ["openai", "anthropic"],
};

const SAMPLE_PRESETS: FilterPreset[] = [
  {
    id: "preset-month",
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
    total_tokens: 1500,
    cost: 0.08,
    unpriced: false,
    generated_by_work_notes: false,
    ...overrides,
  };
}

async function flushAsync() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("CommandPalette component seam", () => {
  beforeEach(() => {
    queue.reset();
    window.localStorage.clear();
    window.history.replaceState(null, "", "#overview");
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
    queue.reset();
    window.localStorage.clear();
  });

  it("renders all 13 views, 17 settings sub-anchors, common actions, saved presets, and up to 5 openable recent conversations on empty query", async () => {
    const bodylessSource = BODYLESS_CONVERSATION_SOURCES[0] ?? "aider";
    const recentReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");

    render(
      <CommandPalette
        open
        view="overview"
        filter={EMPTY_FILTER}
        options={SAMPLE_OPTIONS}
        filterPresets={SAMPLE_PRESETS}
        isMac
        onClose={vi.fn()}
        onNavigate={vi.fn()}
        onOpenSettingsAnchor={vi.fn()}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={vi.fn()}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={vi.fn()}
        onOpenConversation={vi.fn()}
      />,
    );

    const searchInput = screen.getByRole("combobox", { name: /搜索命令/ });
    expect(document.activeElement).toBe(searchInput);

    await resolveAct(recentReq, {
      rows: [
        makeConversation({ source: "codex", session_id: "r1", title: "最近会话一" }),
        makeConversation({
          source: "claude",
          session_id: "r-missing",
          title: "缺文件会话",
          file_available: false,
        }),
        makeConversation({
          source: "codex",
          session_id: "r-wn",
          title: "码表生成会话",
          generated_by_work_notes: true,
        }),
        makeConversation({
          source: bodylessSource,
          session_id: "r-bodyless",
          title: "无正文会话",
        }),
        makeConversation({ source: "claude", session_id: "r2", title: "最近会话二" }),
        makeConversation({ source: "cursor_agent", session_id: "r3", title: "最近会话三" }),
        makeConversation({ source: "codex", session_id: "r4", title: "最近会话四" }),
        makeConversation({ source: "claude", session_id: "r5", title: "最近会话五" }),
        makeConversation({ source: "codex", session_id: "r6", title: "最近会话六" }),
      ],
      total: 9,
    });

    const options = screen.getAllByRole("option");
    // 13 views + 17 settings anchors + builtin actions + 1 saved preset + 5 recent conversations
    const expectedAnchorCount = SETTINGS_TABS.flatMap((tab) => tab.anchors).length;
    expect(NAV_VIEWS).toHaveLength(13);
    expect(expectedAnchorCount).toBe(17);
    expect(options).toHaveLength(13 + 17 + PALETTE_BUILTIN_ACTION_KINDS.length + 1 + 5);

    expect(screen.getByRole("option", { name: /预算与提醒/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /刷新数据/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /清空当前维度筛选/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /显示快速上手检查卡/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /本月主力/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /最近会话一/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /最近会话五/ })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /最近会话六/ })).toBeNull();
    expect(screen.queryByRole("option", { name: /缺文件会话/ })).toBeNull();
    expect(screen.queryByRole("option", { name: /码表生成会话/ })).toBeNull();
    expect(screen.queryByRole("option", { name: /无正文会话/ })).toBeNull();
  });

  it("consumes Escape in capture phase so active topbar filters are never cleared while palette is open, and toggles via Cmd+K", async () => {
    const onClearFilters = vi.fn();

    function Harness() {
      const [open, setOpen] = useState(false);
      useKeyboardShortcuts({
        onNavigate: vi.fn(),
        onToggleCommandPalette: () => setOpen((value) => !value),
        onRefresh: vi.fn(),
        onClearFilters,
        isMac: true,
      });

      return (
        <div>
          <button type="button" data-testid="before-trigger">
            页面按钮
          </button>
          <CommandPalette
            open={open}
            view="overview"
            filter={EMPTY_FILTER}
            options={SAMPLE_OPTIONS}
            filterPresets={[]}
            isMac
            onClose={() => setOpen(false)}
            onNavigate={vi.fn()}
            onOpenSettingsAnchor={vi.fn()}
            onRefresh={vi.fn()}
            onClearFilters={onClearFilters}
            onRestoreOnboarding={vi.fn()}
            onApplyFilterPreset={vi.fn()}
            onApplyDimensionFilter={vi.fn()}
            onOpenConversation={vi.fn()}
          />
        </div>
      );
    }

    render(<Harness />);
    const triggerBtn = screen.getByTestId("before-trigger");
    triggerBtn.focus();

    const firstRecent = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.keyDown(triggerBtn, { key: "k", metaKey: true });
    expect(screen.getByRole("dialog", { name: "命令面板" })).toBeTruthy();
    await resolveAct(firstRecent, { rows: [], total: 0 });

    const input = screen.getByRole("combobox", { name: /搜索命令/ });
    expect(document.activeElement).toBe(input);

    // Pressing Escape closes ONLY the palette and does NOT call onClearFilters
    fireEvent.keyDown(input, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "命令面板" })).toBeNull();
    expect(onClearFilters).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(triggerBtn);

    // Once closed, Escape on window clears filters as before
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClearFilters).toHaveBeenCalledTimes(1);

    // Re-open with Cmd+K, then close with Cmd+K while input is focused
    const secondRecent = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.keyDown(triggerBtn, { key: "k", metaKey: true });
    await resolveAct(secondRecent, { rows: [], total: 0 });
    const reopenedInput = screen.getByRole("combobox", { name: /搜索命令/ });
    fireEvent.keyDown(reopenedInput, { key: "k", metaKey: true });
    expect(screen.queryByRole("dialog", { name: "命令面板" })).toBeNull();

    // Re-open and close via backdrop click
    const thirdRecent = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.keyDown(window, { key: "k", metaKey: true });
    await resolveAct(thirdRecent, { rows: [], total: 0 });
    fireEvent.click(screen.getByTestId("command-palette-backdrop"));
    expect(screen.queryByRole("dialog", { name: "命令面板" })).toBeNull();
  });

  it("supports ArrowUp/ArrowDown wrap-around, Enter execution, and mouse click execution", async () => {
    const onClose = vi.fn();
    const onNavigate = vi.fn();
    const onOpenSettingsAnchor = vi.fn();
    const onRestoreOnboarding = vi.fn();
    const recentReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");

    render(
      <CommandPalette
        open
        view="overview"
        filter={EMPTY_FILTER}
        options={SAMPLE_OPTIONS}
        filterPresets={[]}
        isMac
        onClose={onClose}
        onNavigate={onNavigate}
        onOpenSettingsAnchor={onOpenSettingsAnchor}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={onRestoreOnboarding}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={vi.fn()}
        onOpenConversation={vi.fn()}
      />,
    );
    await resolveAct(recentReq, { rows: [], total: 0 });

    const input = screen.getByRole("combobox", { name: /搜索命令/ });
    const options = screen.getAllByRole("option");
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");

    // ArrowUp from index 0 wraps to last item (显示快速上手检查卡)
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(options[options.length - 1]?.getAttribute("aria-selected")).toBe("true");

    // ArrowDown wraps back to index 0, then moves to index 1 ("使用统计")
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(options[1]?.getAttribute("aria-selected")).toBe("true");

    // Enter executes selected item ("trend") and closes palette
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onNavigate).toHaveBeenCalledWith("trend");
    expect(onClose).toHaveBeenCalledTimes(1);

    // Mouse click executes settings sub-anchor
    fireEvent.click(screen.getByRole("option", { name: /扫描路径/ }));
    expect(onOpenSettingsAnchor).toHaveBeenCalledWith("settings-scan-paths");

    // Mouse click executes restore onboarding
    fireEvent.click(screen.getByRole("option", { name: /显示快速上手检查卡/ }));
    expect(onRestoreOnboarding).toHaveBeenCalledTimes(1);
  });

  it("debounces conversation search by 150ms, drops stale responses, and opens selected conversation", async () => {
    vi.useFakeTimers();
    const onClose = vi.fn();
    const onOpenConversation = vi.fn();
    const recentReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");

    render(
      <CommandPalette
        open
        view="overview"
        filter={EMPTY_FILTER}
        options={SAMPLE_OPTIONS}
        filterPresets={[]}
        isMac
        onClose={onClose}
        onNavigate={vi.fn()}
        onOpenSettingsAnchor={vi.fn()}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={vi.fn()}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={vi.fn()}
        onOpenConversation={onOpenConversation}
      />,
    );
    await resolveAct(recentReq, { rows: [], total: 0 });
    expect(queue.calls).toHaveLength(1);

    const input = screen.getByRole("combobox", { name: /搜索命令/ });

    // Rapid typing coalesces — no IPC before 150ms
    fireEvent.change(input, { target: { value: "b" } });
    act(() => {
      vi.advanceTimersByTime(100);
    });
    expect(queue.calls).toHaveLength(1);

    const firstSearchReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.change(input, { target: { value: "bugfix" } });
    act(() => {
      vi.advanceTimersByTime(149);
    });
    expect(queue.calls).toHaveLength(1);

    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(queue.calls).toHaveLength(2);
    expect(queue.calls[1]).toEqual({
      cmd: "get_conversation_sessions_page",
      args: { query: { search: "bugfix", page: 1, page_size: 8 } },
    });

    // Type a newer query before firstSearchReq resolves
    const secondSearchReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.change(input, { target: { value: "refactor" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    expect(queue.calls).toHaveLength(3);
    expect(queue.calls[2]).toEqual({
      cmd: "get_conversation_sessions_page",
      args: { query: { search: "refactor", page: 1, page_size: 8 } },
    });

    // Stale response resolves after newer request -> must be ignored
    await resolveAct(firstSearchReq, {
      rows: [makeConversation({ source: "codex", session_id: "stale-1", title: "过期命中" })],
      total: 1,
    });
    expect(screen.queryByRole("option", { name: /过期命中/ })).toBeNull();

    // Current response resolves -> displayed and clickable
    await resolveAct(secondSearchReq, {
      rows: [
        makeConversation({
          source: "claude",
          session_id: "fresh-1",
          title: "重构命令面板",
          match_field: "body",
          match_snippet: "refactor command palette",
        }),
      ],
      total: 1,
    });

    const hitOption = screen.getByRole("option", { name: /重构命令面板/ });
    fireEvent.click(hitOption);
    expect(onOpenConversation).toHaveBeenCalledWith({ id: "fresh-1", source: "claude" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("restores cached recent conversations and drops pending search when clearing query, and tolerates search failures", async () => {
    vi.useFakeTimers();
    const recentReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");

    render(
      <CommandPalette
        open
        view="model"
        filter={EMPTY_FILTER}
        options={SAMPLE_OPTIONS}
        filterPresets={[]}
        isMac
        onClose={vi.fn()}
        onNavigate={vi.fn()}
        onOpenSettingsAnchor={vi.fn()}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={vi.fn()}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={vi.fn()}
        onOpenConversation={vi.fn()}
      />,
    );
    await resolveAct(recentReq, {
      rows: [makeConversation({ source: "codex", session_id: "recent-1", title: "缓存最近会话" })],
      total: 1,
    });
    expect(screen.getByRole("option", { name: /缓存最近会话/ })).toBeTruthy();

    const input = screen.getByRole("combobox", { name: /搜索命令/ });
    const pendingSearch = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.change(input, { target: { value: "pending-query" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });

    // Clear query via clear button before pendingSearch resolves
    fireEvent.click(screen.getByRole("button", { name: "清空搜索词" }));
    expect(screen.getByRole("option", { name: /缓存最近会话/ })).toBeTruthy();

    // Late resolution of cleared search must be ignored
    await resolveAct(pendingSearch, {
      rows: [makeConversation({ source: "codex", session_id: "late-1", title: "已取消搜索结果" })],
      total: 1,
    });
    expect(screen.queryByRole("option", { name: /已取消搜索结果/ })).toBeNull();
    expect(screen.getByRole("option", { name: /缓存最近会话/ })).toBeTruthy();

    // Search IPC failure should recover cleanly without staying in loading state
    const failingSearch = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.change(input, { target: { value: "zzzz-no-match" } });
    act(() => {
      vi.advanceTimersByTime(150);
    });
    expect(screen.getByRole("status").textContent).toContain("正在检索对话记录");
    await act(async () => {
      failingSearch.reject(new Error("sqlite busy"));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(screen.getByRole("status").textContent).toContain("没有匹配");
  });

  it("keeps the current view when applying a dimension quick filter from a shared-filter view", async () => {
    const onApplyDimensionFilter = vi.fn();
    const recentReq = queue.enqueue<ConversationPage>("get_conversation_sessions_page");

    render(
      <CommandPalette
        open
        view="model"
        filter={EMPTY_FILTER}
        options={SAMPLE_OPTIONS}
        filterPresets={[]}
        isMac
        onClose={vi.fn()}
        onNavigate={vi.fn()}
        onOpenSettingsAnchor={vi.fn()}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={vi.fn()}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={onApplyDimensionFilter}
        onOpenConversation={vi.fn()}
      />,
    );
    await resolveAct(recentReq, { rows: [], total: 0 });

    const input = screen.getByRole("combobox", { name: /搜索命令/ });
    fireEvent.change(input, { target: { value: "backend" } });
    fireEvent.click(screen.getByRole("option", { name: /backend.*项目/ }));

    expect(onApplyDimensionFilter).toHaveBeenCalledTimes(1);
    expect(onApplyDimensionFilter).toHaveBeenCalledWith(
      expect.objectContaining({ projects: ["/Users/dev/backend"] }),
      "model",
    );
  });

  it("integrates with useUsageData & useOnboardingChecklist for cross-view quick filters, settings anchors, and restoring onboarding", async () => {
    const backend = new StatefulUsageBackendFake();
    window.localStorage.setItem("mabiao:onboarding-dismissed", "1");

    function IntegrationHarness() {
      const data = useUsageData({ backend, initialPreset: "all" });
      const onboarding = useOnboardingChecklist();
      const filterPresets = useFilterPresets();
      const [open, setOpen] = useState(false);

      useKeyboardShortcuts({
        onNavigate: data.navigate,
        onOpenSettings: () => {
          setOpen(false);
          data.navigate("settings");
        },
        onToggleCommandPalette: () => setOpen((value) => !value),
        onRefresh: () => {
          void data.runIngest("刷新");
        },
        onClearFilters: () => data.applyFilter(clearDimensionFilters(data.filter)),
        isMac: true,
      });

      return (
        <div>
          <span data-testid="active-view">{data.view}</span>
          <span data-testid="active-sources">{data.filter.sources.join(",")}</span>
          <span data-testid="onboarding-dismissed">{String(onboarding.dismissed)}</span>
          <CommandPalette
            open={open}
            view={data.view}
            filter={data.filter}
            options={data.options}
            filterPresets={filterPresets.presets}
            isMac
            onClose={() => setOpen(false)}
            onNavigate={data.navigate}
            onOpenSettingsAnchor={data.openSettingsAnchor}
            onRefresh={() => {
              void data.runIngest("刷新");
            }}
            onClearFilters={() => data.applyFilter(clearDimensionFilters(data.filter))}
            onRestoreOnboarding={() => {
              onboarding.restore();
              data.navigate("overview");
            }}
            onApplyFilterPreset={data.applyFilterPreset}
            onApplyDimensionFilter={(nextFilter, targetView) => {
              if (targetView !== data.view) {
                data.applyFilterScope(data.preset, nextFilter, targetView);
              } else {
                data.applyFilter(nextFilter);
              }
            }}
            onOpenConversation={(session) => data.openConversations(session)}
          />
        </div>
      );
    }

    render(<IntegrationHarness />);
    await flushAsync();

    expect(screen.getByTestId("active-view").textContent).toBe("overview");
    expect(screen.getByTestId("onboarding-dismissed").textContent).toBe("true");

    // 1. Cmd+, navigates straight to settings, and picking a settings sub-anchor while already on settings dispatches hashchange
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    await flushAsync();
    expect(screen.getByTestId("active-view").textContent).toBe("settings");

    const hashChanges: string[] = [];
    const onHashChange = () => hashChanges.push(window.location.hash);
    window.addEventListener("hashchange", onHashChange);
    try {
      const recentReq0 = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
      fireEvent.keyDown(window, { key: "k", metaKey: true });
      await resolveAct(recentReq0, { rows: [], total: 0 });
      fireEvent.click(screen.getByRole("option", { name: /预算与提醒/ }));
      await flushAsync();
      expect(window.location.hash).toBe("#settings-budget");
      expect(hashChanges).toEqual(["#settings-budget"]);
    } finally {
      window.removeEventListener("hashchange", onHashChange);
    }

    // 2. Open Cmd+K on settings (non-shared-filter view), search source display name ("Claude Code"), apply quick filter -> jumps to overview & applies filter!
    const recentReq1 = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.keyDown(window, { key: "k", metaKey: true });
    await resolveAct(recentReq1, { rows: [], total: 0 });

    const input1 = screen.getByRole("combobox", { name: /搜索命令/ });
    fireEvent.change(input1, { target: { value: DISPLAY_NAMES.claude } });
    fireEvent.click(screen.getByRole("option", { name: new RegExp(`${DISPLAY_NAMES.claude}.*来源`) }));
    await flushAsync();

    expect(screen.getByTestId("active-view").textContent).toBe("overview");
    expect(window.location.hash).toBe("#overview");
    expect(screen.getByTestId("active-sources").textContent).toBe("claude");

    // 3. Navigate to settings, open Cmd+K, run "显示快速上手检查卡" -> restores onboarding & navigates back to overview
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    await flushAsync();
    expect(screen.getByTestId("active-view").textContent).toBe("settings");

    const recentReq2 = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    fireEvent.keyDown(window, { key: "k", metaKey: true });
    await resolveAct(recentReq2, { rows: [], total: 0 });

    fireEvent.click(screen.getByRole("option", { name: /显示快速上手检查卡/ }));
    await flushAsync();

    expect(screen.getByTestId("onboarding-dismissed").textContent).toBe("false");
    expect(screen.getByTestId("active-view").textContent).toBe("overview");
  });
});
