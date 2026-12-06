import type { SpeedHist, SpeedHistBin } from "../types";

/** 与 Rust `SPEED_HIST_STEP` 相同。几何中心相对桶内任意值的误差不超过约 0.995%。 */
export const SPEED_HIST_STEP = 1.02;

type Hist = {
  bins: SpeedHistBin[];
  exact: number | null;
  count: number;
};

export function speedHistFromSamples(samples: readonly number[]): SpeedHist {
  let hist = empty();
  for (const speed of samples) {
    hist = insert(hist, speed);
  }
  return toDto(hist);
}

export function mergeSpeedHists(items: readonly (SpeedHist | null | undefined)[]): SpeedHist {
  let total = empty();
  for (const item of items) {
    total = merge(total, normalize(item));
  }
  return toDto(total);
}

/** 奇数个样本取中心桶心；偶数个样本平均两个中心估计。单样本返回原值；空样本返回 null。 */
export function pooledSpeedMedian(hist: SpeedHist | null | undefined): number | null {
  return medianOf(normalize(hist));
}

function empty(): Hist {
  return { bins: [], exact: null, count: 0 };
}

function normalize(hist: SpeedHist | null | undefined): Hist {
  return {
    bins: hist?.bins ?? [],
    exact: hist?.exact ?? null,
    count: hist?.count ?? 0,
  };
}

function toDto(hist: Hist): SpeedHist {
  const dto: SpeedHist = { count: hist.count };
  if (hist.bins.length > 0) {
    dto.bins = hist.bins;
  }
  if (hist.exact != null) {
    dto.exact = hist.exact;
  }
  return dto;
}

function binIndex(speed: number): number | null {
  if (!Number.isFinite(speed) || speed <= 0) {
    return null;
  }
  const index = Math.floor(Math.log(speed) / Math.log(SPEED_HIST_STEP));
  if (!Number.isFinite(index) || index < -2147483648 || index > 2147483647) {
    return null;
  }
  return index;
}

function binCenter(bin: number): number {
  return SPEED_HIST_STEP ** (bin + 0.5);
}

function addBin(bins: SpeedHistBin[], bin: number): SpeedHistBin[] {
  const next = bins.map((slot) => ({ ...slot }));
  const found = next.find((slot) => slot.bin === bin);
  if (found) {
    found.count += 1;
    return next;
  }
  next.push({ bin, count: 1 });
  next.sort((left, right) => left.bin - right.bin);
  return next;
}

function binsForMerge(hist: Hist): SpeedHistBin[] {
  if (hist.count !== 1) {
    return hist.bins;
  }
  const bin = hist.exact == null ? null : binIndex(hist.exact);
  return bin == null ? [] : [{ bin, count: 1 }];
}

function insert(hist: Hist, speed: number): Hist {
  const bin = binIndex(speed);
  if (bin == null) {
    return hist;
  }
  if (hist.count === 0) {
    return { bins: [], exact: speed, count: 1 };
  }
  if (hist.count === 1) {
    let bins: SpeedHistBin[] = [];
    const previous = hist.exact == null ? null : binIndex(hist.exact);
    if (previous != null) {
      bins = addBin(bins, previous);
    }
    return { bins: addBin(bins, bin), exact: null, count: 2 };
  }
  return { bins: addBin(hist.bins, bin), exact: null, count: hist.count + 1 };
}

function merge(left: Hist, right: Hist): Hist {
  if (right.count === 0) {
    return left;
  }
  if (left.count === 0) {
    return right;
  }
  const a = binsForMerge(left);
  const b = binsForMerge(right);
  const bins: SpeedHistBin[] = [];
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    if (a[i].bin < b[j].bin) {
      bins.push({ bin: a[i].bin, count: a[i].count });
      i += 1;
    } else if (a[i].bin > b[j].bin) {
      bins.push({ bin: b[j].bin, count: b[j].count });
      j += 1;
    } else {
      bins.push({ bin: a[i].bin, count: a[i].count + b[j].count });
      i += 1;
      j += 1;
    }
  }
  while (i < a.length) {
    bins.push({ bin: a[i].bin, count: a[i].count });
    i += 1;
  }
  while (j < b.length) {
    bins.push({ bin: b[j].bin, count: b[j].count });
    j += 1;
  }
  return { bins, exact: null, count: left.count + right.count };
}

function estimateAt(hist: Hist, target: number): number | null {
  let seen = 0;
  for (const slot of hist.bins) {
    const next = seen + slot.count;
    if (target < next) {
      return binCenter(slot.bin);
    }
    seen = next;
  }
  return null;
}

function medianOf(hist: Hist): number | null {
  if (hist.count === 0) {
    return null;
  }
  if (hist.count === 1) {
    return hist.exact != null && Number.isFinite(hist.exact) && hist.exact > 0 ? hist.exact : null;
  }
  const lower = Math.floor((hist.count - 1) / 2);
  const upper = Math.floor(hist.count / 2);
  const low = estimateAt(hist, lower);
  if (low == null) {
    return null;
  }
  if (lower === upper) {
    return low;
  }
  const high = estimateAt(hist, upper);
  return high == null ? null : (low + high) / 2;
}
