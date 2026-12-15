import type { EChartsOption, LineSeriesOption } from "echarts";
import { describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/index";
import type { ConversationContextSeries, ConversationContextTurn } from "../types";
import {
  computeContextHeadroom,
  contextSeriesOption,
  formatContextHeadroom,
} from "./contextSeriesChart";

function turn(
  occurredAt: string,
  model: string,
  active: number,
  max: number | null,
  percent: number | null,
): ConversationContextTurn {
  return {
    occurred_at: occurredAt,
    model,
    active_tokens: active,
    max_input_tokens: max,
    percent,
    service_tier: "",
  };
}

function lines(option: EChartsOption): LineSeriesOption[] {
  const series = option.series;
  if (!Array.isArray(series)) {
    throw new Error("expected line series");
  }
  const drawn: LineSeriesOption[] = [];
  for (const item of series) {
    if (!item || item.type !== "line") {
      throw new Error("expected line series");
    }
    drawn.push(item);
  }
  return drawn;
}

function line(option: EChartsOption): LineSeriesOption {
  const drawn = lines(option);
  const first = drawn[0];
  if (!first || drawn.length !== 1) {
    throw new Error("expected one line series");
  }
  return first;
}

describe("contextSeriesOption", () => {
  it("returns null when the session has no turns", () => {
    expect(contextSeriesOption({ turns: [], compactions: [] })).toBeNull();
  });

  it("draws percent with 75 and 90 lines, compaction marks, and model switches", () => {
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "wide", 150_000, 200_000, 75),
        turn("2026-09-01T00:01:00Z", "narrow", 1_000, 8_000, 12.5),
      ],
      compactions: [{ occurred_at: "2026-09-01T00:00:30Z", name: "compact" }],
    };
    const option = contextSeriesOption(series);
    if (!option) {
      throw new Error("expected a chart");
    }
    const drawn = line(option);
    expect(drawn.data).toEqual([
      ["2026-09-01T00:00:00Z", 75],
      ["2026-09-01T00:01:00Z", 12.5],
    ]);
    const marks = drawn.markLine?.data;
    expect(marks).toEqual([
      { yAxis: 75, name: "预警 75%" },
      { yAxis: 90, name: "告警 90%" },
      { xAxis: "2026-09-01T00:00:30Z", name: "压缩" },
    ]);
    expect(drawn.markPoint?.data).toEqual([
      { name: "切换到 narrow", coord: ["2026-09-01T00:01:00Z", 12.5] },
    ]);
  });

  it("keeps windowed turns on the percent series when another turn has no window", () => {
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "wide", 150_000, 200_000, 75),
        turn("2026-09-01T00:01:00Z", "mystery", 42_000, null, null),
      ],
      compactions: [{ occurred_at: "2026-09-01T00:00:30Z", name: "compact" }],
    };
    const option = contextSeriesOption(series);
    if (!option) {
      throw new Error("expected a chart");
    }
    const [percent, raw] = lines(option);
    expect(lines(option)).toHaveLength(2);
    expect(percent?.data).toEqual([
      ["2026-09-01T00:00:00Z", 75],
      ["2026-09-01T00:01:00Z", null],
    ]);
    expect(raw?.data).toEqual([
      ["2026-09-01T00:00:00Z", null],
      ["2026-09-01T00:01:00Z", 42_000],
    ]);
    expect(percent?.yAxisIndex ?? 0).toBe(0);
    expect(raw?.yAxisIndex).toBe(1);
    expect(option.yAxis).toEqual([{ type: "value", name: "%" }, { type: "value" }]);
    expect(percent?.markLine?.data).toEqual([
      { yAxis: 75, name: "预警 75%" },
      { yAxis: 90, name: "告警 90%" },
      { xAxis: "2026-09-01T00:00:30Z", name: "压缩" },
    ]);
    expect(raw?.markLine).toBeUndefined();
    expect(percent?.markPoint).toBeUndefined();
    expect(raw?.markPoint?.data).toEqual([
      { name: "切换到 mystery", coord: ["2026-09-01T00:01:00Z", 42_000] },
    ]);
  });

  it("draws one raw series and no threshold lines when every turn lacks a window", () => {
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "mystery", 42_000, null, null),
        turn("2026-09-01T00:01:00Z", "other", 7_000, null, null),
      ],
      compactions: [{ occurred_at: "2026-09-01T00:00:30Z", name: "compact" }],
    };
    const option = contextSeriesOption(series);
    if (!option) {
      throw new Error("expected a chart");
    }
    const drawn = line(option);
    expect(drawn.data).toEqual([
      ["2026-09-01T00:00:00Z", 42_000],
      ["2026-09-01T00:01:00Z", 7_000],
    ]);
    expect(drawn.markLine?.data).toEqual([{ xAxis: "2026-09-01T00:00:30Z", name: "压缩" }]);
    expect(drawn.markPoint?.data).toEqual([
      { name: "切换到 other", coord: ["2026-09-01T00:01:00Z", 7_000] },
    ]);
  });
});

describe("computeContextHeadroom", () => {
  it("returns null when the session has no turns", () => {
    expect(computeContextHeadroom({ turns: [], compactions: [] })).toBeNull();
  });

  it("estimates remaining turns from median positive adjacent growth (odd count)", () => {
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 40_000, 200_000, 20),
        turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 50_000, 200_000, 25),
        turn("2026-09-01T00:02:00Z", "claude-sonnet-4", 70_000, 200_000, 35),
        turn("2026-09-01T00:03:00Z", "claude-sonnet-4", 80_000, 200_000, 40),
      ],
      compactions: [],
    };
    const headroom = computeContextHeadroom(series);
    expect(headroom).toEqual({
      kind: "estimated",
      tone: "ok",
      model: "claude-sonnet-4",
      currentTokens: 80_000,
      maxInputTokens: 200_000,
      currentPercent: 40,
      remainingTokens: 120_000,
      medianGrowthTokens: 10_000,
      growthSampleCount: 3,
      estimatedTurns: 12,
      belowOneTurn: false,
    });
    expect(formatContextHeadroom(headroom!)).toEqual({
      badge: "约剩 12 轮触顶",
      detail: "剩余 120K tok · 中位增长 +10K/轮",
      tone: "ok",
    });
  });

  it("ignores compaction drops and flat turns, and averages middle two positive deltas when even", () => {
    // Positive adjacent deltas: +10_000, +15_000, (drop -35_000 ignored), (flat 0 ignored), +30_000, +20_000
    // Sorted: [10_000, 15_000, 20_000, 30_000] -> median = 17_500
    // Remaining = 200_000 - 70_000 = 130_000 -> floor(130_000 / 17_500) = 7
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 30_000, 200_000, 15),
        turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 40_000, 200_000, 20),
        turn("2026-09-01T00:02:00Z", "claude-sonnet-4", 55_000, 200_000, 27.5),
        turn("2026-09-01T00:03:00Z", "claude-sonnet-4", 20_000, 200_000, 10),
        turn("2026-09-01T00:04:00Z", "claude-sonnet-4", 20_000, 200_000, 10),
        turn("2026-09-01T00:05:00Z", "claude-sonnet-4", 50_000, 200_000, 25),
        turn("2026-09-01T00:06:00Z", "claude-sonnet-4", 70_000, 200_000, 35),
      ],
      compactions: [{ occurred_at: "2026-09-01T00:02:30Z", name: "compact_boundary" }],
    };
    const headroom = computeContextHeadroom(series);
    expect(headroom?.kind).toBe("estimated");
    expect(headroom?.medianGrowthTokens).toBe(17_500);
    expect(headroom?.growthSampleCount).toBe(4);
    expect(headroom?.remainingTokens).toBe(130_000);
    expect(headroom?.estimatedTurns).toBe(7);
    expect(headroom?.belowOneTurn).toBe(false);
    expect(headroom?.tone).toBe("ok");
  });

  it("flags under-one-turn and at-limit sessions with alert tone", () => {
    const nearFull = computeContextHeadroom({
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 185_000, 200_000, 92.5),
        turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 195_000, 200_000, 97.5),
      ],
      compactions: [],
    });
    expect(nearFull?.kind).toBe("estimated");
    expect(nearFull?.estimatedTurns).toBe(0);
    expect(nearFull?.belowOneTurn).toBe(true);
    expect(nearFull?.tone).toBe("alert");
    expect(formatContextHeadroom(nearFull!).badge).toBe("不足 1 轮触顶");

    const atLimit = computeContextHeadroom({
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 180_000, 200_000, 90),
        turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 205_000, 200_000, 102.5),
      ],
      compactions: [],
    });
    expect(atLimit?.kind).toBe("at_limit");
    expect(atLimit?.remainingTokens).toBe(0);
    expect(atLimit?.estimatedTurns).toBe(0);
    expect(atLimit?.tone).toBe("alert");
    expect(formatContextHeadroom(atLimit!).badge).toBe("已触顶");
    expect(formatContextHeadroom(atLimit!).detail).toContain("剩余 0 tok");
  });

  it("falls back to remaining tokens without inventing turns on single-turn or non-growing sessions", () => {
    const single = computeContextHeadroom({
      turns: [turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 50_000, 200_000, 25)],
      compactions: [],
    });
    expect(single).toEqual({
      kind: "no_growth_sample",
      tone: "ok",
      model: "claude-sonnet-4",
      currentTokens: 50_000,
      maxInputTokens: 200_000,
      currentPercent: 25,
      remainingTokens: 150_000,
      medianGrowthTokens: null,
      growthSampleCount: 0,
      estimatedTurns: null,
      belowOneTurn: false,
    });
    const display = formatContextHeadroom(single!);
    expect(display.badge).toBe("剩余 150K tok");
    expect(display.detail).toBe("暂无正增长样本");
    expect(display.badge).not.toContain("轮");

    const shrinking = computeContextHeadroom({
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 170_000, 200_000, 85),
        turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 160_000, 200_000, 80),
      ],
      compactions: [],
    });
    expect(shrinking?.kind).toBe("no_growth_sample");
    expect(shrinking?.estimatedTurns).toBeNull();
    expect(shrinking?.remainingTokens).toBe(40_000);
    expect(shrinking?.tone).toBe("watch");
  });

  it("does not invent remaining tokens or turns when the current model window is unknown", () => {
    const switchedToUnknown = computeContextHeadroom({
      turns: [
        turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 30_000, 200_000, 15),
        turn("2026-09-01T00:01:00Z", "custom-local", 45_000, null, null),
      ],
      compactions: [],
    });
    expect(switchedToUnknown).toEqual({
      kind: "unknown_window",
      tone: "muted",
      model: "custom-local",
      currentTokens: 45_000,
      maxInputTokens: null,
      currentPercent: null,
      remainingTokens: null,
      medianGrowthTokens: 15_000,
      growthSampleCount: 1,
      estimatedTurns: null,
      belowOneTurn: false,
    });
    const display = formatContextHeadroom(switchedToUnknown!);
    expect(display.badge).toBe("模型输入上限未知");
    expect(display.detail).toBe("当前水位 45K tok · 中位增长 +15K/轮");
    expect(display.badge).not.toContain("轮");
  });

  it("translates headroom copy in English locale", () => {
    setActiveLocale("en");
    try {
      const headroom = computeContextHeadroom({
        turns: [
          turn("2026-09-01T00:00:00Z", "claude-sonnet-4", 150_000, 200_000, 75),
          turn("2026-09-01T00:01:00Z", "claude-sonnet-4", 160_000, 200_000, 80),
        ],
        compactions: [],
      });
      expect(formatContextHeadroom(headroom!)).toEqual({
        badge: "~4 turns left",
        detail: "40K tok left · median +10K/turn",
        tone: "watch",
      });
    } finally {
      setActiveLocale("zh-CN");
    }
  });
});
