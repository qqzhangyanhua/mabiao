import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { bindInvokeQueue, resolveAct } from "../lib/conversationHookTestSupport";
import type { ConversationPage, Filter, FilterOptions } from "../types";
import { CommandPalette } from "./CommandPalette";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const queue = bindInvokeQueue(invokeMock);

const FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const OPTIONS: FilterOptions = {
  projects: [],
  sources: [],
  models: [],
  providers: ["openai", "anthropic"],
};

describe("CommandPalette builtin actions", () => {
  afterEach(() => {
    cleanup();
    queue.reset();
  });

  it("runs range, theme, quota, share, and provider commands", async () => {
    const recent = queue.enqueue<ConversationPage>("get_conversation_sessions_page");
    const onApplyRangePreset = vi.fn();
    const onSetThemeMode = vi.fn();
    const onRefreshOfficialQuota = vi.fn();
    const onOpenReportShare = vi.fn();
    const onApplyDimensionFilter = vi.fn();

    render(
      <CommandPalette
        open
        view="overview"
        filter={FILTER}
        options={OPTIONS}
        filterPresets={[]}
        onClose={vi.fn()}
        onNavigate={vi.fn()}
        onOpenSettingsAnchor={vi.fn()}
        onRefresh={vi.fn()}
        onClearFilters={vi.fn()}
        onRestoreOnboarding={vi.fn()}
        onApplyFilterPreset={vi.fn()}
        onApplyDimensionFilter={onApplyDimensionFilter}
        onOpenConversation={vi.fn()}
        onApplyRangePreset={onApplyRangePreset}
        onSetThemeMode={onSetThemeMode}
        onRefreshOfficialQuota={onRefreshOfficialQuota}
        onOpenReportShare={onOpenReportShare}
      />,
    );
    await resolveAct(recent, { rows: [], total: 0 });

    fireEvent.click(screen.getByRole("option", { name: /时间范围：今天/ }));
    expect(onApplyRangePreset).toHaveBeenCalledWith("today");

    fireEvent.click(screen.getByRole("option", { name: /切换为浅色主题/ }));
    expect(onSetThemeMode).toHaveBeenCalledWith("light");

    fireEvent.click(screen.getByRole("option", { name: /刷新官方额度/ }));
    expect(onRefreshOfficialQuota).toHaveBeenCalledOnce();

    fireEvent.click(screen.getByRole("option", { name: /打开报告分享/ }));
    expect(onOpenReportShare).toHaveBeenCalledOnce();

    fireEvent.change(screen.getByRole("combobox", { name: /搜索命令/ }), {
      target: { value: "anthropic" },
    });
    fireEvent.click(screen.getByRole("option", { name: /anthropic/ }));
    expect(onApplyDimensionFilter).toHaveBeenCalledWith(
      expect.objectContaining({ providers: ["anthropic"] }),
      "overview",
    );
  });
});
