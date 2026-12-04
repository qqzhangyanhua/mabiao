import type { EChartsOption, LineSeriesOption } from "echarts";
import { describe, expect, it } from "vitest";
import type { ConversationContextSeries, ConversationContextTurn } from "../types";
import { contextSeriesOption } from "./contextSeriesChart";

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
