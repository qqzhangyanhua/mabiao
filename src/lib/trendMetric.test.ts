import { describe, expect, it } from "vitest";
import type { EChartsOption, LineSeriesOption } from "echarts";
import { setActiveLocale } from "../i18n/runtime";
import type { SeriesPoint } from "../types";
import { areaTrendOption } from "./chartTheme";
import { summarizeTrend } from "./trendStats";
import {
  metricMean,
  metricPeak,
  metricTableRows,
  metricTableRowsNewestFirst,
  metricTrendOption,
  metricValue,
} from "./trendMetric";

/** 推理 30 已含在输出 80 里。分项再加推理是 260，上报总量是 230。 */
const reasoningIncluded: SeriesPoint = {
  bucket: "2026-08-03",
  total_tokens: 230,
  input_tokens: 100,
  output_tokens: 80,
  cache_read_tokens: 40,
  cache_creation_tokens: 10,
  reasoning_tokens: 30,
  cost: 1.5,
  cache_savings_usd: null,
};

describe("metricValue", () => {
  it("reads reported total tokens and does not add reasoning on top of output", () => {
    expect(metricValue(reasoningIncluded, "total")).toBe(230);
    expect(metricValue(reasoningIncluded, "input")).toBe(100);
    expect(metricValue(reasoningIncluded, "output")).toBe(80);
    expect(metricValue(reasoningIncluded, "cache")).toBe(50);
    expect(metricValue(reasoningIncluded, "cost")).toBe(1.5);
    expect(
      reasoningIncluded.input_tokens +
        reasoningIncluded.output_tokens +
        reasoningIncluded.cache_read_tokens +
        reasoningIncluded.cache_creation_tokens +
        reasoningIncluded.reasoning_tokens,
    ).toBe(260);
  });

  it("keeps a known zero cost and leaves an unknown cost as null", () => {
    expect(metricValue(point("2026-08-01", { cost: 0 }), "cost")).toBe(0);
    expect(metricValue(point("2026-08-02", { cost: null }), "cost")).toBeNull();
  });
});

describe("metricMean", () => {
  it("divides by the number of buckets, not the calendar span", () => {
    const points = [
      point("2026-08-01", { total_tokens: 100 }),
      point("2026-08-15", { total_tokens: 300 }),
    ];
    expect(metricMean(points, "total")).toBe(200);
  });

  it("averages known costs only, counting zero and skipping null", () => {
    const points = [
      point("2026-08-01", { cost: 3 }),
      point("2026-08-02", { cost: 0 }),
      point("2026-08-15", { cost: null }),
      point("2026-08-16", { cost: 6 }),
    ];
    expect(metricMean(points, "cost")).toBe(3);
    expect(summarizeTrend(points).hasCost).toBe(true);
    expect(summarizeTrend(points).totalCost).toBe(9);
  });

  it("is missing when every cost is unknown", () => {
    const points = [point("2026-08-01", { cost: null }), point("2026-08-02", { cost: null })];
    expect(metricMean(points, "cost")).toBeNull();
    expect(summarizeTrend(points).hasCost).toBe(false);
    expect(summarizeTrend(points).totalCost).toBe(0);
  });
});

describe("metricPeak", () => {
  it("keeps the earlier bucket when two totals tie", () => {
    const points = [
      point("2026-08-01", { total_tokens: 80 }),
      point("2026-08-02", { total_tokens: 80 }),
      point("2026-08-03", { total_tokens: 10 }),
    ];
    expect(metricPeak(points, "total")).toEqual({ bucket: "2026-08-01", value: 80 });
  });

  it("ignores unknown cost and keeps the earlier tied known cost", () => {
    const points = [
      point("2026-08-01", { cost: null }),
      point("2026-08-02", { cost: 0 }),
      point("2026-08-15", { cost: 6 }),
      point("2026-08-16", { cost: 6 }),
    ];
    expect(metricPeak(points, "cost")).toEqual({ bucket: "2026-08-15", value: 6 });
  });

  it("is missing when every cost is unknown", () => {
    const points = [point("2026-08-01", { cost: null }), point("2026-08-02", { cost: null })];
    expect(metricPeak(points, "cost")).toBeNull();
  });
});

describe("metricTableRows", () => {
  it("shares the reported total and compares each bucket with the previous one", () => {
    const rows = metricTableRows(
      [
        point("2026-08-01", { total_tokens: 100 }),
        point("2026-08-02", { total_tokens: 0 }),
        point("2026-08-15", { total_tokens: 50 }),
      ],
      "total",
    );
    expect(rows.map((row) => row.share)).toEqual([66.66666666666666, 0, 33.33333333333333]);
    expect(rows.map((row) => row.periodDelta)).toEqual([null, -100, null]);
  });

  it("treats a zero cost as data for share and the previous bucket", () => {
    const rows = metricTableRows(
      [point("2026-08-01", { cost: 3 }), point("2026-08-02", { cost: 0 })],
      "cost",
    );
    expect(rows.map((row) => row.share)).toEqual([100, 0]);
    expect(rows.map((row) => row.periodDelta)).toEqual([null, -100]);
  });

  it("skips an unknown cost when sharing and when finding the previous bucket", () => {
    const rows = metricTableRows(
      [
        point("2026-08-01", { cost: 2 }),
        point("2026-08-15", { cost: null }),
        point("2026-08-16", { cost: 4 }),
      ],
      "cost",
    );
    expect(rows.map((row) => row.share)).toEqual([33.33333333333333, null, 66.66666666666666]);
    expect(rows.map((row) => row.periodDelta)).toEqual([null, null, 100]);
    const newest = metricTableRowsNewestFirst(
      [
        point("2026-08-01", { cost: 2 }),
        point("2026-08-15", { cost: null }),
        point("2026-08-16", { cost: 4 }),
      ],
      "cost",
    );
    expect(newest.map((row) => row.point.bucket)).toEqual([
      "2026-08-16",
      "2026-08-15",
      "2026-08-01",
    ]);
    expect(newest[0]?.periodDelta).toBe(100);
    expect(newest[2]?.periodDelta).toBeNull();
  });

  it("leaves share and period delta empty when every cost is unknown", () => {
    const rows = metricTableRows(
      [point("2026-08-01", { cost: null }), point("2026-08-02", { cost: null })],
      "cost",
    );
    expect(rows.map((row) => row.share)).toEqual([null, null]);
    expect(rows.map((row) => row.periodDelta)).toEqual([null, null]);
  });
});

const reportedTotal = point("2026-08-03", {
  total_tokens: 230,
  input_tokens: 100,
  output_tokens: 80,
  cache_read_tokens: 40,
  cache_creation_tokens: 10,
  reasoning_tokens: 30,
  cost: 1.5,
});

const costSeries = [
  point("2026-08-01", {
    total_tokens: 10,
    input_tokens: 10,
    cost: 0,
  }),
  point("2026-08-15", {
    total_tokens: 70,
    input_tokens: 70,
    cost: null,
  }),
  point("2026-08-16", {
    total_tokens: 4,
    input_tokens: 4,
    cost: 4,
  }),
];

describe("metricTrendOption", () => {
  it("draws one total series equal to reported tokens, not the sum that adds reasoning again", () => {
    const option = metricTrendOption([reportedTotal], "total");
    const series = lineSeries(option);
    expect(series).toHaveLength(1);
    expect(series[0]?.name).toBe("总量");
    expect(series[0]?.stack).toBeUndefined();
    expect(series[0]?.data).toEqual([230]);
    expect(tooltipText(option, 0)).toContain("总量 230");
    expect(tooltipText(option, 0)).toContain("输入 100");
    expect(tooltipText(option, 0)).toContain("输出 80");
    expect(tooltipText(option, 0)).toContain("缓存 50");
    expect(tooltipText(option, 0)).toContain("推理 30");
    expect(tooltipText(option, 0)).not.toContain("费用");
    const format = yFormatter(option);
    expect(format(230)).toBe("230");
    expect(format(230)).not.toContain("$");
  });

  it("names the current series from the catalog", () => {
    setActiveLocale("en");
    try {
      expect(lineSeries(metricTrendOption([reportedTotal], "total"))[0]?.name).toBe("Total");
      expect(lineSeries(metricTrendOption([reportedTotal], "input"))[0]?.name).toBe("Input");
      expect(lineSeries(metricTrendOption([reportedTotal], "output"))[0]?.name).toBe("Output");
      expect(lineSeries(metricTrendOption([reportedTotal], "cache"))[0]?.name).toBe("Cache");
      expect(lineSeries(metricTrendOption(costSeries, "cost"))[0]?.name).toBe("Cost");
    } finally {
      setActiveLocale("zh-CN");
    }
  });

  it("breaks the cost line on unknown prices and draws zero on the axis", () => {
    const option = metricTrendOption(costSeries, "cost");
    const series = lineSeries(option);
    expect(series).toHaveLength(1);
    expect(series[0]?.name).toBe("费用");
    expect(series[0]?.stack).toBeUndefined();
    expect(series[0]?.connectNulls).toBe(false);
    expect(series[0]?.data).toEqual([0, null, 4]);
    expect(tooltipText(option, 0)).toContain("费用 $0.00");
    expect(tooltipText(option, 0)).toContain("输入 10");
    expect(tooltipText(option, 0)).toContain("输出 0");
    expect(tooltipText(option, 0)).toContain("缓存 0");
    expect(tooltipText(option, 0)).toContain("推理 0");
    expect(tooltipText(option, 1)).toContain("费用 —");
    expect(tooltipText(option, 1)).not.toContain("$0.00");
    expect(tooltipText(option, 1)).toContain("输入 70");
    expect(tooltipText(option, 1)).toContain("输出 0");
    expect(tooltipText(option, 1)).toContain("缓存 0");
    expect(tooltipText(option, 1)).toContain("推理 0");
    expect(tooltipText(option, 2)).toContain("费用 $4.00");
    const format = yFormatter(option);
    expect(format(0)).toBe("$0.00");
    expect(format(4)).toBe("$4.00");
  });

  it("keeps the overview area chart on input and output", () => {
    const option = areaTrendOption([reportedTotal]);
    expect(lineSeries(option).map((item) => item.name)).toEqual(["输入 Token", "输出 Token"]);
  });
});

function lineSeries(option: EChartsOption): LineSeriesOption[] {
  const series = option.series;
  if (!series) {
    return [];
  }
  return (Array.isArray(series) ? series : [series]) as LineSeriesOption[];
}

function tooltipText(option: EChartsOption, dataIndex: number): string {
  const tooltip = option.tooltip;
  if (!tooltip || Array.isArray(tooltip) || typeof tooltip.formatter !== "function") {
    throw new Error("expected a tooltip formatter");
  }
  const format = tooltip.formatter as (params: { dataIndex: number }[], ticket: string) => string;
  return format([{ dataIndex }], "");
}

function yFormatter(option: EChartsOption): (value: number) => string {
  const yAxis = option.yAxis;
  if (!yAxis || Array.isArray(yAxis)) {
    throw new Error("expected a y axis formatter");
  }
  const axisLabel = yAxis.axisLabel;
  if (!axisLabel || typeof axisLabel === "function" || typeof axisLabel.formatter !== "function") {
    throw new Error("expected a y axis formatter");
  }
  const format = axisLabel.formatter as (value: number) => string;
  return (value) => format(value);
}

function point(
  bucket: string,
  extras: Partial<
    Pick<
      SeriesPoint,
      | "total_tokens"
      | "input_tokens"
      | "output_tokens"
      | "cache_read_tokens"
      | "cache_creation_tokens"
      | "reasoning_tokens"
      | "cost"
    >
  > = {},
): SeriesPoint {
  const total = extras.total_tokens ?? 0;
  return {
    bucket,
    total_tokens: total,
    input_tokens: extras.input_tokens ?? 0,
    output_tokens: extras.output_tokens ?? 0,
    cache_read_tokens: extras.cache_read_tokens ?? 0,
    cache_creation_tokens: extras.cache_creation_tokens ?? 0,
    reasoning_tokens: extras.reasoning_tokens ?? 0,
    cost: extras.cost === undefined ? null : extras.cost,
    cache_savings_usd: null,
  };
}
