import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationContextSeries } from "../types";
import { ConversationContextChart } from "./ConversationContextChart";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="context-waterline-chart" />,
}));

describe("ConversationContextChart headroom overlay", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("renders estimated remaining turns and median growth when window and growth exist", async () => {
    const series: ConversationContextSeries = {
      turns: [
        {
          occurred_at: "2026-09-01T00:00:00Z",
          model: "claude-sonnet-4",
          active_tokens: 100_000,
          max_input_tokens: 200_000,
          percent: 50,
          service_tier: "",
        },
        {
          occurred_at: "2026-09-01T00:01:00Z",
          model: "claude-sonnet-4",
          active_tokens: 120_000,
          max_input_tokens: 200_000,
          percent: 60,
          service_tier: "",
        },
        {
          occurred_at: "2026-09-01T00:02:00Z",
          model: "claude-sonnet-4",
          active_tokens: 140_000,
          max_input_tokens: 200_000,
          percent: 70,
          service_tier: "",
        },
      ],
      compactions: [],
    };
    invokeMock.mockResolvedValue(series);

    render(<ConversationContextChart source="claude" sessionId="s-grow" refreshKey="r1" />);

    await waitFor(() => {
      expect(screen.getByText("约剩 3 轮触顶")).toBeTruthy();
    });
    expect(screen.getByText("剩余 60K tok · 中位增长 +20K/轮")).toBeTruthy();
    expect(screen.getByText("claude-sonnet-4")).toBeTruthy();
    expect(screen.getByTestId("context-waterline-chart")).toBeTruthy();
  });

  it("falls back to remaining tokens without inventing turns on a single-turn session", async () => {
    const series: ConversationContextSeries = {
      turns: [
        {
          occurred_at: "2026-09-01T00:00:00Z",
          model: "claude-sonnet-4",
          active_tokens: 40_000,
          max_input_tokens: 200_000,
          percent: 20,
          service_tier: "",
        },
      ],
      compactions: [],
    };
    invokeMock.mockResolvedValue(series);

    render(<ConversationContextChart source="claude" sessionId="s-one" refreshKey="r2" />);

    await waitFor(() => {
      expect(screen.getByText("剩余 160K tok")).toBeTruthy();
    });
    expect(screen.getByText("暂无正增长样本")).toBeTruthy();
    expect(screen.queryByText(/轮触顶/)).toBeNull();
  });

  it("shows honest unknown-window status without fabricating remaining tokens or turns", async () => {
    const series: ConversationContextSeries = {
      turns: [
        {
          occurred_at: "2026-09-01T00:00:00Z",
          model: "mystery-model",
          active_tokens: 25_000,
          max_input_tokens: null,
          percent: null,
          service_tier: "",
        },
        {
          occurred_at: "2026-09-01T00:01:00Z",
          model: "mystery-model",
          active_tokens: 40_000,
          max_input_tokens: null,
          percent: null,
          service_tier: "",
        },
      ],
      compactions: [],
    };
    invokeMock.mockResolvedValue(series);

    render(<ConversationContextChart source="codex" sessionId="s-unknown" refreshKey="r3" />);

    await waitFor(() => {
      expect(screen.getByText("模型输入上限未知")).toBeTruthy();
    });
    expect(screen.getByText("当前水位 40K tok · 中位增长 +15K/轮")).toBeTruthy();
    expect(screen.queryByText(/轮触顶/)).toBeNull();
    expect(screen.queryByText(/剩余/)).toBeNull();
  });

  it("renders nothing when the session has no turns", async () => {
    invokeMock.mockResolvedValue({ turns: [], compactions: [] } satisfies ConversationContextSeries);

    const { container } = render(
      <ConversationContextChart source="claude" sessionId="s-empty" refreshKey="r4" />,
    );

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledTimes(1);
    });
    expect(container.firstChild).toBeNull();
  });
});
