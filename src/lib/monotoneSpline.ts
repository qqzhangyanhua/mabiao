import type { EChartsOption, LineSeriesOption } from "echarts";

export type SplinePoint = {
  x: number;
  y: number;
};

export type MonotoneSpline = {
  xs: number[];
  ys: number[];
  tangents: number[];
};

/**
 * Fritsch–Carlson (1980) 单调三次埃尔米特样条（配合 Fritsch–Butland 加权调和初值切线与
 * α² + β² ≤ 9 半径收敛），在任意子区间 [x_k, x_{k+1}] 上严格保持单调，数学保证无负值过冲或虚假尖峰。
 */
export function buildMonotoneSpline(points: readonly SplinePoint[]): MonotoneSpline {
  const n = points.length;
  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  const tangents = new Array<number>(n).fill(0);

  if (n < 2) {
    return { xs, ys, tangents };
  }

  const h = new Array<number>(n - 1);
  const delta = new Array<number>(n - 1);
  for (let k = 0; k < n - 1; k += 1) {
    h[k] = xs[k + 1] - xs[k];
    delta[k] = h[k] > 0 ? (ys[k + 1] - ys[k]) / h[k] : 0;
  }

  if (n === 2) {
    tangents[0] = delta[0];
    tangents[1] = delta[0];
    return { xs, ys, tangents };
  }

  tangents[0] = delta[0];
  tangents[n - 1] = delta[n - 2];

  for (let k = 1; k < n - 1; k += 1) {
    const dPrev = delta[k - 1];
    const dNext = delta[k];
    if (dPrev === 0 || dNext === 0 || dPrev * dNext <= 0) {
      tangents[k] = 0;
    } else {
      const w1 = 2 * h[k] + h[k - 1];
      const w2 = h[k] + 2 * h[k - 1];
      tangents[k] = (w1 + w2) / (w1 / dPrev + w2 / dNext);
    }
  }

  // Fritsch–Carlson 半径收敛：缩小切线只会减小相邻区间的 α/β，不会破坏前序区间的单调性。
  for (let k = 0; k < n - 1; k += 1) {
    const dk = delta[k];
    if (dk === 0) {
      tangents[k] = 0;
      tangents[k + 1] = 0;
      continue;
    }
    let alpha = tangents[k] / dk;
    let beta = tangents[k + 1] / dk;
    if (alpha < 0) {
      tangents[k] = 0;
      alpha = 0;
    }
    if (beta < 0) {
      tangents[k + 1] = 0;
      beta = 0;
    }
    const r2 = alpha * alpha + beta * beta;
    if (r2 > 9) {
      const tau = 3 / Math.sqrt(r2);
      tangents[k] = tau * alpha * dk;
      tangents[k + 1] = tau * beta * dk;
    }
  }

  return { xs, ys, tangents };
}

/** 在指定 x 处求单调三次埃尔米特样条值；越界夹到端点。 */
export function evaluateMonotoneSpline(spline: MonotoneSpline, x: number): number {
  const { xs, ys, tangents } = spline;
  const n = xs.length;
  if (n === 0) {
    return 0;
  }
  if (n === 1 || x <= xs[0]) {
    return ys[0];
  }
  if (x >= xs[n - 1]) {
    return ys[n - 1];
  }

  let lo = 0;
  let hi = n - 2;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (x < xs[mid]) {
      hi = mid - 1;
    } else if (x > xs[mid + 1]) {
      lo = mid + 1;
    } else {
      lo = mid;
      break;
    }
  }

  const k = Math.min(Math.max(lo, 0), n - 2);
  const y0 = ys[k];
  const y1 = ys[k + 1];
  if (y0 === y1) {
    return y0;
  }
  const hk = xs[k + 1] - xs[k];
  if (hk <= 0) {
    return y0;
  }
  const t = (x - xs[k]) / hk;
  const t2 = t * t;
  const t3 = t2 * t;
  const h00 = 2 * t3 - 3 * t2 + 1;
  const h10 = t3 - 2 * t2 + t;
  const h01 = -2 * t3 + 3 * t2;
  const h11 = t3 - t2;
  const raw = h00 * y0 + h10 * hk * tangents[k] + h01 * y1 + h11 * hk * tangents[k + 1];
  const loY = Math.min(y0, y1);
  const hiY = Math.max(y0, y1);
  const clamped = Math.min(Math.max(raw, loY), hiY);
  return clamped === 0 ? 0 : clamped;
}

function defaultStepsPerSegment(length: number): number {
  if (length > 200) {
    return 2;
  }
  if (length > 64) {
    return 4;
  }
  return 8;
}

/**
 * 将带空洞（null）的离散序列按连续有效段拆分并做 Fritsch–Carlson 插值采样，
 * 在原始 null 索引处保留 `[index, null]` 以维持折线断开语义。
 */
export function sampleMonotoneSpline(
  values: readonly (number | null | undefined)[],
  stepsPerSegment = defaultStepsPerSegment(values.length),
): Array<[number, number | null]> {
  const steps = Math.max(1, Math.round(stepsPerSegment));
  const out: Array<[number, number | null]> = [];
  let run: SplinePoint[] = [];

  const flushRun = () => {
    if (run.length === 0) {
      return;
    }
    if (run.length === 1) {
      out.push([run[0].x, run[0].y]);
      run = [];
      return;
    }
    const spline = buildMonotoneSpline(run);
    for (let k = 0; k < run.length - 1; k += 1) {
      const x0 = run[k].x;
      const x1 = run[k + 1].x;
      out.push([x0, run[k].y]);
      for (let step = 1; step < steps; step += 1) {
        const x = x0 + ((x1 - x0) * step) / steps;
        out.push([x, evaluateMonotoneSpline(spline, x)]);
      }
    }
    const last = run[run.length - 1];
    out.push([last.x, last.y]);
    run = [];
  };

  for (let index = 0; index < values.length; index += 1) {
    const raw = values[index];
    if (typeof raw === "number" && Number.isFinite(raw)) {
      run.push({ x: index, y: raw });
    } else {
      flushRun();
      out.push([index, null]);
    }
  }
  flushRun();
  return out;
}

/**
 * 将 Fritsch–Carlson 埃尔米特样条精确转换为三次 Bézier SVG 路径（零近似误差）。
 * 由于 |m_k| ≤ 3|Δ_k|，每个控制点的 y 都严格落在局部端点 [min(y_k, y_{k+1}), max(y_k, y_{k+1})] 内。
 */
export function monotoneCubicSvgPaths(
  points: readonly SplinePoint[],
  baselineY: number,
): { stroke: string; area: string } {
  if (points.length === 0) {
    return { stroke: "", area: "" };
  }
  if (points.length === 1) {
    const p = points[0];
    const m = `M${p.x.toFixed(1)},${p.y.toFixed(1)}`;
    return { stroke: m, area: "" };
  }
  const spline = buildMonotoneSpline(points);
  const segments: string[] = [`M${spline.xs[0].toFixed(1)},${spline.ys[0].toFixed(1)}`];
  for (let k = 0; k < spline.xs.length - 1; k += 1) {
    const x0 = spline.xs[k];
    const y0 = spline.ys[k];
    const x1 = spline.xs[k + 1];
    const y1 = spline.ys[k + 1];
    const hk = x1 - x0;
    const cx1 = x0 + hk / 3;
    const cy1 = y0 + (hk * spline.tangents[k]) / 3;
    const cx2 = x1 - hk / 3;
    const cy2 = y1 - (hk * spline.tangents[k + 1]) / 3;
    segments.push(
      `C${cx1.toFixed(1)},${cy1.toFixed(1)} ${cx2.toFixed(1)},${cy2.toFixed(1)} ${x1.toFixed(1)},${y1.toFixed(1)}`,
    );
  }
  const stroke = segments.join(" ");
  const firstX = spline.xs[0].toFixed(1);
  const lastX = spline.xs[spline.xs.length - 1].toFixed(1);
  const base = baselineY.toFixed(1);
  const area = `${stroke} L${lastX},${base} L${firstX},${base} Z`;
  return { stroke, area };
}

function numericSeriesValues(data: LineSeriesOption["data"]): Array<number | null> {
  if (!Array.isArray(data)) {
    return [];
  }
  return data.map((item) => {
    if (typeof item === "number" && Number.isFinite(item)) {
      return item;
    }
    if (item && typeof item === "object" && "value" in item) {
      const value = (item as { value?: unknown }).value;
      if (typeof value === "number" && Number.isFinite(value)) {
        return value;
      }
    }
    return null;
  });
}

function hasCurvableRun(values: readonly (number | null)[]): boolean {
  let run = 0;
  for (const value of values) {
    if (value != null) {
      run += 1;
      if (run >= 3) {
        return true;
      }
    } else {
      run = 0;
    }
  }
  return false;
}

/**
 * 用 Fritsch–Carlson 单调三次样条替换 ECharts 折线的默认 smooth（后者会产生负值过冲与假尖峰）。
 *
 * 原始 category xAxis 与主 series 数据保持原样，确保 tooltip、悬停、点击 dataIndex 和图例切换完全不变；
 * 当至少有一条折线存在 ≥3 个连续有效点时，在隐藏的 value 副轴上叠加精确单调样条曲线与面积填充。
 */
export function applyMonotoneSplineLines(option: EChartsOption): EChartsOption {
  const rawSeries = option.series;
  if (!rawSeries) {
    return option;
  }
  const seriesList = (Array.isArray(rawSeries) ? rawSeries : [rawSeries]) as LineSeriesOption[];
  const xAxis = Array.isArray(option.xAxis) ? option.xAxis[0] : option.xAxis;
  const xCount =
    xAxis && "data" in xAxis && Array.isArray(xAxis.data) ? xAxis.data.length : 0;

  const parsedValues = seriesList.map((series) =>
    series.type === "line" ? numericSeriesValues(series.data) : [],
  );
  const needsSpline =
    xCount >= 3 && parsedValues.some((values) => hasCurvableRun(values));

  if (!needsSpline) {
    return {
      ...option,
      series: seriesList.map((series) =>
        series.type === "line" ? { ...series, smooth: false } : series,
      ),
    };
  }

  const primarySeries: LineSeriesOption[] = [];
  const splineOverlays: LineSeriesOption[] = [];

  for (let i = 0; i < seriesList.length; i += 1) {
    const series = seriesList[i];
    if (series.type !== "line") {
      primarySeries.push(series);
      continue;
    }
    const values = parsedValues[i];
    const baseLineStyle = series.lineStyle ?? {};
    primarySeries.push({
      ...series,
      xAxisIndex: 0,
      smooth: false,
      areaStyle: undefined,
      lineStyle: { ...baseLineStyle, opacity: 0 },
      z: 3,
    });
    splineOverlays.push({
      name: series.name,
      type: "line",
      xAxisIndex: 1,
      yAxisIndex: series.yAxisIndex,
      smooth: false,
      symbol: "none",
      silent: true,
      connectNulls: series.connectNulls ?? false,
      tooltip: { show: false },
      emphasis: { disabled: true },
      data: sampleMonotoneSpline(values),
      lineStyle: baseLineStyle,
      itemStyle: series.itemStyle,
      areaStyle: series.areaStyle,
      z: 2,
    });
  }

  const nextLegend =
    option.legend && !Array.isArray(option.legend)
      ? {
          ...option.legend,
          lineStyle: { ...(option.legend.lineStyle ?? {}), opacity: 1 },
        }
      : option.legend;

  return {
    ...option,
    legend: nextLegend,
    xAxis: [
      xAxis as NonNullable<typeof xAxis>,
      {
        type: "value",
        min: 0,
        max: xCount - 1,
        show: false,
        axisPointer: { show: false },
      },
    ],
    series: [...primarySeries, ...splineOverlays],
  };
}
