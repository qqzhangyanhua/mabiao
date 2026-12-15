import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Filter, ParameterTuningReport, SessionCheckupFinding } from "../types";
import { SessionCheckupPanel } from "./SessionCheckupPanel";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const filter: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const finding: SessionCheckupFinding = {
  kind: "tool_loop",
  source: "claude",
  session_id: "s1",
  session_title: "修构建",
  summary: "连续 5 次调用 Read",
  event_id: "e1",
  event_sequence: 4,
  context_item_key: null,
};

describe("SessionCheckupPanel", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
  });

  it("opens the matching session from a finding", async () => {
    invokeMock.mockResolvedValue({ findings: [finding] });
    const onOpen = vi.fn();
    render(
      <SessionCheckupPanel
        filter={filter}
        search=""
        toolNames={[]}
        toolFailed={false}
        onOpen={onOpen}
      />,
    );
    fireEvent.click(await screen.findByRole("button", { name: /连续 5 次调用 Read/ }));
    expect(onOpen).toHaveBeenCalledWith(finding);
    const args = invokeMock.mock.calls[0]?.[1];
    expect(args?.query).toMatchObject({ tool_failed: false });
    expect(screen.getAllByText("没有命中").length).toBe(3);
    expect(screen.queryByText("洞察")).toBeNull();
  });

  it("loads parameter tuning only after the replay button", async () => {
    const tuning: ParameterTuningReport = {
      cache_ttl: {
        lanes: [
          {
            role: "main",
            call_count: 12,
            pauses_within_5m: 1,
            pauses_5m_to_1h: 0,
            pauses_over_1h: 0,
            fallback_5m: true,
            fallback_1h: true,
            weighted_5m: 0,
            weighted_1h: 0,
            savings_ratio: 0,
            recommendation: "insufficient",
          },
          {
            role: "subagent",
            call_count: 50,
            pauses_within_5m: 49,
            pauses_5m_to_1h: 0,
            pauses_over_1h: 0,
            fallback_5m: false,
            fallback_1h: true,
            weighted_5m: 6150,
            weighted_1h: 6900,
            savings_ratio: 0.10869565217391304,
            recommendation: "use_5m",
          },
        ],
      },
      auto_compact: [
        {
          source: "claude",
          model: "opus",
          call_count: 51,
          base_context_tokens: 40000,
          median_growth_tokens: 0,
          compaction_peak_tokens: 40000,
          post_baseline_tokens: 10000,
          rework_tokens: 1800000,
          observed_compactions: 1,
          priced: false,
          window_tokens: 200000,
          points: [
            { threshold_tokens: 20000, weighted_cost: 4340000, compaction_count: 2 },
            { threshold_tokens: 200000, weighted_cost: 2600000, compaction_count: 1 },
          ],
          savings_ratio: 0.4009216589861751,
          recommended_threshold: 200000,
          recommendation: "threshold",
        },
      ],
    };
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_parameter_tuning_replay") {
        return Promise.resolve(tuning);
      }
      return Promise.resolve({ findings: [finding] });
    });
    render(
      <SessionCheckupPanel
        filter={filter}
        search=""
        toolNames={[]}
        toolFailed={false}
        onOpen={vi.fn()}
      />,
    );
    await screen.findByRole("button", { name: /连续 5 次调用 Read/ });
    expect(invokeMock.mock.calls.every((call) => call[0] === "get_session_checkup")).toBe(true);
    expect(screen.getByText(/不会改外部配置/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "计算回放" }));
    expect(await screen.findByText("有效调用 12 次，少于 50 次，样本不足")).toBeTruthy();
    expect(screen.getByText("5 分钟缓存写按 1.25× 回落")).toBeTruthy();
    expect(screen.getAllByText("1 小时缓存写按 2.0× 回落").length).toBeGreaterThan(0);
    expect(screen.getByText("建议改用 5 分钟缓存")).toBeTruthy();
    expect(screen.getByText(/建议把自动压缩阈值调到 200,000，比现状省 40\.1%/)).toBeTruthy();
    expect(screen.getByRole("img", { name: "加权成本与压缩次数" })).toBeTruthy();
    expect(invokeMock.mock.calls.some((call) => call[0] === "get_parameter_tuning_replay")).toBe(true);
  });
});
