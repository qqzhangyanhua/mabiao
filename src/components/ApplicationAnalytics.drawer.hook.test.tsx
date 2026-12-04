import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ApplicationAnalyticsDto, Filter, LowCacheHitSessionsDto } from "../types";
import { ApplicationAnalytics } from "./ApplicationAnalytics";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="application-chart" />,
}));

const BASE_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const ANALYTICS: ApplicationAnalyticsDto = {
  summary: {
    total_tokens: 1000,
    session_count: 5,
    cache_hit_rate: 0.45,
    average_session_tokens: 200,
    reasoning_share: 0.1,
    cache_savings_usd: null,
    priced_tokens: 1000,
    cost: null,
    unpriced: false,
  },
  by_application: [
    {
      source: "codex",
      application: "Codex",
      metrics: {
        total_tokens: 600,
        session_count: 3,
        cache_hit_rate: 0.3,
        average_session_tokens: 200,
        reasoning_share: 0.1,
        cache_savings_usd: null,
        priced_tokens: 600,
        cost: null,
        unpriced: false,
      },
    },
    {
      source: "claude",
      application: "Claude Code",
      metrics: {
        total_tokens: 400,
        session_count: 2,
        cache_hit_rate: 0.6,
        average_session_tokens: 200,
        reasoning_share: 0.05,
        cache_savings_usd: null,
        priced_tokens: 400,
        cost: null,
        unpriced: false,
      },
    },
  ],
  trend: [],
  projects: [],
};

function lowCacheDto(source: string, sessionId: string): LowCacheHitSessionsDto {
  return {
    source,
    computable: true,
    rows: [
      {
        session_id: sessionId,
        source,
        project: "/work/mabiao",
        model: "gpt-5.1",
        input_tokens: 100,
        cache_read_tokens: 20,
        cache_creation_tokens: 10,
        total_tokens: 130,
        cache_hit_rate: 0.166,
        started_at: "2026-08-01T01:00:00.000Z",
        ended_at: "2026-08-01T02:00:00.000Z",
      },
    ],
  };
}

function sourceRow(label: string): HTMLTableRowElement {
  const row = screen
    .getAllByText(label)
    .map((node) => node.closest("tr"))
    .find((node): node is HTMLTableRowElement => node instanceof HTMLTableRowElement);
  if (!row) {
    throw new Error(`missing source row ${label}`);
  }
  return row;
}

describe("来源统计低缓存命中抽屉", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((_cmd, args) => {
      const source = (args as { source?: string } | undefined)?.source ?? "codex";
      return Promise.resolve(lowCacheDto(source, `low-${source}`));
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("starts closed without rendering a below-table low-cache panel or querying sessions", () => {
    render(
      <ApplicationAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
      />,
    );

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("heading", { name: /低缓存命中会话/ })).toBeNull();
    expect(invokeMock).not.toHaveBeenCalled();
    expect(screen.getByText(/在右侧抽屉查看该来源命中率最低的会话/)).toBeTruthy();
  });

  it("opens in a right-side drawer on row click, switches sources, opens conversation, and closes back to row", async () => {
    const onOpenConversation = vi.fn();
    render(
      <ApplicationAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
        onOpenConversation={onOpenConversation}
      />,
    );

    const codexRow = sourceRow("Codex");
    fireEvent.click(codexRow);

    const drawer = screen.getByRole("dialog", { name: "Codex · 低缓存命中会话" });
    expect(drawer.getAttribute("aria-modal")).toBe("true");
    expect(codexRow.getAttribute("aria-expanded")).toBe("true");
    expect(await screen.findByText("low-codex")).toBeTruthy();

    fireEvent.click(screen.getByRole("row", { name: "打开对话记录：low-codex" }));
    expect(onOpenConversation).toHaveBeenCalledWith({ id: "low-codex", source: "codex" });

    // 切到下一来源（Claude Code）
    const prevBtn = screen.getByRole<HTMLButtonElement>("button", { name: "上一来源" });
    const nextBtn = screen.getByRole<HTMLButtonElement>("button", { name: "下一来源" });
    expect(prevBtn.disabled).toBe(true);
    expect(nextBtn.disabled).toBe(false);

    fireEvent.click(nextBtn);
    expect(screen.getByRole("dialog", { name: "Claude Code · 低缓存命中会话" })).toBeTruthy();
    expect(await screen.findByText("low-claude")).toBeTruthy();
    expect(sourceRow("Claude Code").getAttribute("aria-selected")).toBe("true");

    // 点击遮罩关闭并把焦点还给 Claude Code 行
    fireEvent.click(screen.getByTestId("low-cache-hit-backdrop"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(sourceRow("Claude Code"));
  });

  it("opens with Space and closes with Escape while restoring focus", async () => {
    render(
      <ApplicationAnalytics
        analytics={ANALYTICS}
        grain="day"
        setGrain={vi.fn()}
        theme="dark"
        filter={BASE_FILTER}
        revision="r1"
      />,
    );

    const claudeRow = sourceRow("Claude Code");
    claudeRow.focus();
    fireEvent.keyDown(claudeRow, { key: " " });
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Claude Code · 低缓存命中会话" })).toBeTruthy();
    });

    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    fireEvent(window, esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(claudeRow);
  });
});
