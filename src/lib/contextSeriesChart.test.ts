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

function line(option: EChartsOption): LineSeriesOption {
  const series = option.series;
  if (!Array.isArray(series)) {
    throw new Error("expected one line series");
  }
  const first = series[0];
  if (!first || first.type !== "line") {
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

  it("draws raw tokens and keeps compaction marks when any model has no window", () => {
    const series: ConversationContextSeries = {
      turns: [
        turn("2026-09-01T00:00:00Z", "wide", 150_000, 200_000, 75),
        turn("2026-09-01T00:01:00Z", "mystery", 42_000, null, null),
      ],
      compactions: [{ occurred_at: "2026-09-01T00:00:30Z", name: "compact_boundary" }],
    };
    const option = contextSeriesOption(series);
    if (!option) {
      throw new Error("expected a chart");
    }
    const drawn = line(option);
    expect(drawn.data).toEqual([
      ["2026-09-01T00:00:00Z", 150_000],
      ["2026-09-01T00:01:00Z", 42_000],
    ]);
    const marks = drawn.markLine?.data;
    expect(marks).toEqual([{ xAxis: "2026-09-01T00:00:30Z", name: "压缩" }]);
    expect(JSON.stringify(marks)).not.toContain("75");
    expect(drawn.markPoint?.data).toEqual([
      { name: "切换到 mystery", coord: ["2026-09-01T00:01:00Z", 42_000] },
    ]);
  });
});
