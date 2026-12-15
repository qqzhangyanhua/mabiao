import type { EChartsOption, LineSeriesOption } from "echarts";
import { describe, expect, it } from "vitest";
import {
  areaTrendOption,
  codeVolumeDailyOption,
  cursorSessionDailyOption,
} from "./chartTheme";
import { metricTrendOption } from "./trendMetric";
import {
  buildMonotoneSpline,
  evaluateMonotoneSpline,
  monotoneCubicSvgPaths,
  sampleMonotoneSpline,
  type SplinePoint,
} from "./monotoneSpline";

function assertNoOvershoot(values: readonly number[], samplesPerInterval = 32) {
  const points: SplinePoint[] = values.map((y, x) => ({ x, y }));
  const spline = buildMonotoneSpline(points);

  for (let i = 0; i < points.length; i += 1) {
    expect(evaluateMonotoneSpline(spline, i)).toBeCloseTo(values[i], 10);
  }

  for (let k = 0; k < values.length - 1; k += 1) {
    const y0 = values[k];
    const y1 = values[k + 1];
    const lo = Math.min(y0, y1);
    const hi = Math.max(y0, y1);
    const increasing = y1 >= y0;
    let prev = y0;
    for (let step = 1; step <= samplesPerInterval; step += 1) {
      const x = k + step / samplesPerInterval;
      const y = evaluateMonotoneSpline(spline, x);
      expect(y).toBeGreaterThanOrEqual(0);
      expect(y).toBeGreaterThanOrEqual(lo - 1e-9);
      expect(y).toBeLessThanOrEqual(hi + 1e-9);
      if (increasing) {
        expect(y).toBeGreaterThanOrEqual(prev - 1e-9);
      } else {
        expect(y).toBeLessThanOrEqual(prev + 1e-9);
      }
      prev = y;
    }
  }
}

describe("Fritsch-Carlson monotone cubic spline", () => {
  it("never dips below zero or overshoots local extrema on sharp impulses, steps, valleys, and plateaus", () => {
    const cases: number[][] = [
      [0, 0, 1000, 0, 0],
      [0, 0, 100, 100, 0, 0],
      [100, 0, 100, 0, 100],
      [0, 1, 1000, 1001, 1001, 0],
      [50, 50, 50, 50],
      [0, 500, 500, 500, 1000, 0],
      [1000, 1, 0, 0, 2, 999],
      [0, 1e12, 0, 1e12, 0],
    ];
    for (const series of cases) {
      assertNoOvershoot(series, 40);
    }
  });

  it("produces genuinely smooth cubic curves on curved transitions rather than straight polylines", () => {
    // Concave-then-convex S-curve: at x=1.5 linear midpoint is 500.5, cubic tangent at x=1 is small so midpoint bends smoothly.
    const values = [0, 1, 1000, 1001];
    const spline = buildMonotoneSpline(values.map((y, x) => ({ x, y })));
    const quarter = evaluateMonotoneSpline(spline, 1.25);
    const linearQuarter = 1 + 0.25 * (1000 - 1);
    expect(quarter).toBeGreaterThan(1);
    expect(quarter).toBeLessThan(1000);
    expect(Math.abs(quarter - linearQuarter)).toBeGreaterThan(20);
  });

  it("handles non-uniform x spacing without overshoot", () => {
    const points: SplinePoint[] = [
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 2, y: 500 },
      { x: 10, y: 500 },
      { x: 11, y: 0 },
    ];
    const spline = buildMonotoneSpline(points);
    for (let k = 0; k < points.length - 1; k += 1) {
      const p0 = points[k];
      const p1 = points[k + 1];
      const lo = Math.min(p0.y, p1.y);
      const hi = Math.max(p0.y, p1.y);
      for (let s = 0; s <= 20; s += 1) {
        const x = p0.x + ((p1.x - p0.x) * s) / 20;
        const y = evaluateMonotoneSpline(spline, x);
        expect(y).toBeGreaterThanOrEqual(lo - 1e-9);
        expect(y).toBeLessThanOrEqual(hi + 1e-9);
      }
    }
  });

  it("splits across null gaps in sampleMonotoneSpline and keeps every sample within local bounds", () => {
    const values: Array<number | null> = [0, 0, 400, null, 200, 0, 800, 0];
    const samples = sampleMonotoneSpline(values, 8);

    const nullBreaks = samples.filter(([, y]) => y === null);
    expect(nullBreaks).toEqual([[3, null]]);

    const finite = samples.filter((pair): pair is [number, number] => pair[1] !== null);
    expect(finite.length).toBeGreaterThan(values.length);
    for (const [x, y] of finite) {
      expect(y).toBeGreaterThanOrEqual(0);
      const left = Math.floor(x);
      const right = Math.ceil(x);
      const y0 = values[left];
      const y1 = values[right];
      if (y0 != null && y1 != null) {
        expect(y).toBeGreaterThanOrEqual(Math.min(y0, y1) - 1e-9);
        expect(y).toBeLessThanOrEqual(Math.max(y0, y1) + 1e-9);
      }
    }
  });

  it("emits cubic Bezier SVG stroke and area paths whose control points stay inside local y bounds", () => {
    // Screen coordinates: smaller y is higher on canvas; test both increasing and decreasing segments.
    const pts: SplinePoint[] = [
      { x: 0, y: 33 },
      { x: 30, y: 33 },
      { x: 60, y: 3 },
      { x: 90, y: 33 },
      { x: 120, y: 33 },
    ];
    const paths = monotoneCubicSvgPaths(pts, 36);
    expect(paths.stroke.startsWith("M0.0,33.0")).toBe(true);
    expect(paths.stroke).toContain("C");
    expect(paths.area.endsWith("L120.0,36.0 L0.0,36.0 Z")).toBe(true);

    // Every C command's y coordinates must stay within [3, 33]
    const matches = [...paths.stroke.matchAll(/C([\d.-]+),([\d.-]+) ([\d.-]+),([\d.-]+) ([\d.-]+),([\d.-]+)/g)];
    expect(matches).toHaveLength(4);
    for (const match of matches) {
      const cy1 = Number(match[2]);
      const cy2 = Number(match[4]);
      const py = Number(match[6]);
      expect(cy1).toBeGreaterThanOrEqual(3 - 1e-6);
      expect(cy1).toBeLessThanOrEqual(33 + 1e-6);
      expect(cy2).toBeGreaterThanOrEqual(3 - 1e-6);
      expect(cy2).toBeLessThanOrEqual(33 + 1e-6);
      expect(py).toBeGreaterThanOrEqual(3 - 1e-6);
      expect(py).toBeLessThanOrEqual(33 + 1e-6);
    }
  });
});

function splineSeries(option: EChartsOption): LineSeriesOption[] {
  const list = Array.isArray(option.series) ? option.series : option.series ? [option.series] : [];
  return (list as LineSeriesOption[]).filter((item) => item.silent === true && item.xAxisIndex === 1);
}

function allSeries(option: EChartsOption): LineSeriesOption[] {
  const list = Array.isArray(option.series) ? option.series : option.series ? [option.series] : [];
  return list as LineSeriesOption[];
}

describe("trend chart ECharts monotone spline integration", () => {
  const impulseTrend = [0, 0, 1000, 0, 0].map((val, idx) => ({
    bucket: `2026-08-0${idx + 1}`,
    total_tokens: val,
    input_tokens: val,
    output_tokens: Math.round(val / 2),
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: val / 100,
    cache_savings_usd: null,
  }));

  it("replaces ECharts smooth Bezier with non-overshooting Fritsch-Carlson spline across trend charts", () => {
    const options: EChartsOption[] = [
      areaTrendOption(impulseTrend),
      metricTrendOption(impulseTrend, "total"),
      cursorSessionDailyOption(
        [0, 0, 12, 0, 0].map((v, i) => ({
          bucket: `2026-08-0${i + 1}`,
          session_count: v,
          turn_count: v * 3,
        })),
      ),
      codeVolumeDailyOption(
        [0, 0, 200, 0, 0].map((v, i) => ({
          bucket: `2026-08-0${i + 1}`,
          lines_added: v,
          lines_deleted: v / 2,
          composer_lines_added: v / 4,
          tab_lines_added: 0,
          human_lines_added: 0,
        })),
      ),
    ];

    for (const option of options) {
      const series = allSeries(option);
      for (const item of series) {
        expect(item.smooth).toBe(false);
      }
      const overlays = splineSeries(option);
      expect(overlays.length).toBeGreaterThan(0);
      for (const overlay of overlays) {
        const coords = (overlay.data ?? []) as Array<[number, number | null]>;
        expect(coords.length).toBeGreaterThan(5);
        for (const [, y] of coords) {
          if (y != null) {
            expect(y).toBeGreaterThanOrEqual(0);
          }
        }
      }
    }
  });
});
