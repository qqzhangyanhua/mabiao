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

/** 多样本取上中位次序统计量所在桶的几何中心；单样本返回原值；空样本返回 null。 */
export function pooledSpeedMedian(hist: SpeedHist | null | undefined): number | null {
  return medianOf(normalize(hist));
}

function empty(): Hist {
  return { bins: [], exact: null, count: 0 };
}

function normalize(hist: SpeedHist | null | undefined): Hist {
  return {
    bins: [...(hist?.bins ?? [])].sort((left, right) => left.bin - right.bin),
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

function binCounts(hist: Hist): Map<number, number> {
  const bins = new Map<number, number>();
  if (hist.count === 1) {
    const bin = hist.exact == null ? null : binIndex(hist.exact);
    if (bin != null) {
      bins.set(bin, 1);
    }
    return bins;
  }
  for (const slot of hist.bins) {
    bins.set(slot.bin, slot.count);
  }
  return bins;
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
  const bins = binCounts(left);
  for (const [bin, count] of binCounts(right)) {
    bins.set(bin, (bins.get(bin) ?? 0) + count);
  }
  return {
    bins: [...bins.entries()]
      .sort((leftBin, rightBin) => leftBin[0] - rightBin[0])
      .map(([bin, count]) => ({ bin, count })),
    exact: null,
    count: left.count + right.count,
  };
}

function medianOf(hist: Hist): number | null {
  if (hist.count === 0) {
    return null;
  }
  if (hist.count === 1) {
    return hist.exact != null && Number.isFinite(hist.exact) && hist.exact > 0 ? hist.exact : null;
  }
  const target = Math.floor(hist.count / 2);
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
