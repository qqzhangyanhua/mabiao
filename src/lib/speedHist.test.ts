import { describe, expect, it } from "vitest";
import { mergeSpeedHists, pooledSpeedMedian, speedHistFromSamples } from "./speedHist";

const SAMPLES = [1, 1.02, 10, 50, 100, 101, 250, 1000, 9999];

function upperMiddle(samples: readonly number[]): number {
  const sorted = [...samples].sort((left, right) => left - right);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
}

describe("speedHist", () => {
  it("returns null for an empty histogram and keeps a single exact value", () => {
    expect(pooledSpeedMedian({ count: 0 })).toBeNull();
    expect(pooledSpeedMedian(undefined)).toBeNull();
    const single = speedHistFromSamples([1.02]);
    expect(pooledSpeedMedian(single)).toBe(1.02);
    expect(pooledSpeedMedian(mergeSpeedHists([{ count: 0 }, single]))).toBe(1.02);
  });

  it("matches a split merge and stays within 1% of the upper-middle sample", () => {
    const whole = speedHistFromSamples(SAMPLES);
    const merged = mergeSpeedHists([
      speedHistFromSamples(SAMPLES.slice(0, 4)),
      speedHistFromSamples(SAMPLES.slice(4)),
    ]);
    const median = pooledSpeedMedian(whole);
    const raw = upperMiddle(SAMPLES);
    expect(median).toBe(pooledSpeedMedian(merged));
    expect(median).not.toBeNull();
    expect(Math.abs((median ?? 0) - raw) / raw).toBeLessThanOrEqual(0.01);
  });

  it("keeps a repeated sample's bin center within 1% of the raw speed", () => {
    for (let speed = 0.5; speed <= 10_000; speed *= 1.001) {
      const median = pooledSpeedMedian(speedHistFromSamples([speed, speed]));
      expect(Math.abs((median ?? 0) - speed) / speed).toBeLessThanOrEqual(0.01);
    }
  });
});
