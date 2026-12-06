import { describe, expect, it } from "vitest";
import { mergeSpeedHists, pooledSpeedMedian, speedHistFromSamples } from "./speedHist";

const SAMPLES = [1, 1.02, 10, 50, 100, 101, 250, 1000, 9999];

function standardMedian(samples: readonly number[]): number {
  const sorted = [...samples].sort((left, right) => left - right);
  const mid = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) {
    return sorted[mid] ?? 0;
  }
  return ((sorted[mid - 1] ?? 0) + (sorted[mid] ?? 0)) / 2;
}

describe("speedHist", () => {
  it("returns null for an empty histogram and keeps a single exact value", () => {
    expect(pooledSpeedMedian({ count: 0 })).toBeNull();
    expect(pooledSpeedMedian(undefined)).toBeNull();
    const single = speedHistFromSamples([1.02]);
    expect(pooledSpeedMedian(single)).toBe(1.02);
    expect(pooledSpeedMedian(mergeSpeedHists([{ count: 0 }, single]))).toBe(1.02);
  });

  it("matches a split merge and stays within 1% of the standard median", () => {
    const whole = speedHistFromSamples(SAMPLES);
    const merged = mergeSpeedHists([
      speedHistFromSamples(SAMPLES.slice(0, 4)),
      speedHistFromSamples(SAMPLES.slice(4)),
    ]);
    const median = pooledSpeedMedian(whole);
    const raw = standardMedian(SAMPLES);
    expect(median).toBe(pooledSpeedMedian(merged));
    expect(median).not.toBeNull();
    expect(Math.abs((median ?? 0) - raw) / raw).toBeLessThanOrEqual(0.01);
  });

  it("averages the two central estimates for an even sample", () => {
    const median = pooledSpeedMedian(speedHistFromSamples([10, 100]));
    expect(median).not.toBeNull();
    expect(Math.abs((median ?? 0) - 55) / 55).toBeLessThanOrEqual(0.01);
  });

  it("sums a shared bin and turns one exact value into a bin", () => {
    const single = speedHistFromSamples([10]);
    expect(single.bins).toBeUndefined();
    const merged = mergeSpeedHists([single, speedHistFromSamples([10, 100])]);
    expect(merged.exact).toBeUndefined();
    expect(merged.count).toBe(3);
    const bins = merged.bins ?? [];
    expect(bins).toHaveLength(2);
    expect(bins[0]?.count).toBe(2);
    expect(bins[0]?.bin).toBeLessThan(bins[1]?.bin ?? 0);

    const overlap = mergeSpeedHists([
      speedHistFromSamples([10, 100]),
      speedHistFromSamples([50, 100]),
    ]);
    const overlapBins = overlap.bins ?? [];
    expect(overlap.count).toBe(4);
    expect(overlapBins).toHaveLength(3);
    expect(overlapBins.filter((slot) => slot.count === 2)).toHaveLength(1);
    expect(overlapBins[0]?.bin).toBeLessThan(overlapBins[1]?.bin ?? 0);
    expect(overlapBins[1]?.bin).toBeLessThan(overlapBins[2]?.bin ?? 0);
    expect(pooledSpeedMedian(overlap)).toBe(
      pooledSpeedMedian(speedHistFromSamples([10, 50, 100, 100])),
    );
  });

  it("keeps a repeated sample's bin center within 1% of the raw speed", () => {
    for (let speed = 0.5; speed <= 10_000; speed *= 1.001) {
      const median = pooledSpeedMedian(speedHistFromSamples([speed, speed]));
      expect(Math.abs((median ?? 0) - speed) / speed).toBeLessThanOrEqual(0.01);
    }
  });
});
