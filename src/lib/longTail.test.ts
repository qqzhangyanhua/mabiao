import { describe, expect, it } from "vitest";
import type { ModelLatencyBenchmark, NamedAmount, ProviderRow } from "../types";
import { speedHistFromSamples } from "./speedHist";
import {
  foldLongTail,
  pooledSpeedAbsentReason,
  summarizeBreakdownOther,
  summarizeProviderOther,
} from "./longTail";

function modelRow(name: string, total: number, share: number, overrides: Partial<NamedAmount> = {}): NamedAmount {
  return {
    name,
    total_tokens: total,
    share,
    cost: 1,
    cache_savings_usd: 0.2,
    unpriced: false,
    priced_tokens: total,
    ...overrides,
  };
}

function modelBench(model: string, samples: number[], absentReason?: ModelLatencyBenchmark["speed_absent_reason"]): ModelLatencyBenchmark {
  const hist = speedHistFromSamples(samples);
  return {
    model,
    ttft_ms: { sample_count: 0, median: null, p95: null, mean: null },
    tokens_per_second: { sample_count: samples.length, median: samples[0] ?? null, p95: null, mean: null },
    speed_hist: hist,
    speed_absent_reason: absentReason ?? null,
  };
}

function provider(
  name: string,
  total: number,
  share: number,
  samples: number[],
  overrides: Partial<ProviderRow> = {},
): ProviderRow {
  const hist = speedHistFromSamples(samples);
  return {
    provider: name,
    display_name: name,
    channel: "relay",
    call_count: samples.length || 1,
    session_count: 1,
    model_count: 1,
    source_count: 1,
    input_tokens: Math.round(total * 0.4),
    output_tokens: Math.round(total * 0.2),
    cache_read_tokens: Math.round(total * 0.4),
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: total,
    share,
    cost: 0.5,
    cache_savings_usd: 0.1,
    unpriced: false,
    cache_hit_rate: 0.5,
    ttft_ms: null,
    tokens_per_second: samples[0] ?? null,
    speed_hist: hist,
    speed_absent_reason: samples.length === 0 ? "output_below_min" : null,
    top_models: [],
    sources: ["claude"],
    ...overrides,
  };
}

describe("foldLongTail", () => {
  it("does not fold short lists or a lone tail item", () => {
    const three = [
      modelRow("a", 600, 0.6),
      modelRow("b", 300, 0.3),
      modelRow("c", 100, 0.1),
    ];
    expect(foldLongTail(three, (row) => row.share)).toEqual({ head: three, tail: [] });

    const singleLow = [
      modelRow("a", 500, 0.5),
      modelRow("b", 300, 0.3),
      modelRow("c", 195, 0.195),
      modelRow("tiny", 5, 0.005),
    ];
    expect(foldLongTail(singleLow, (row) => row.share)).toEqual({ head: singleLow, tail: [] });
  });

  it("folds two or more low-share tail items and caps visible items at maxVisible", () => {
    const rows = [
      modelRow("a", 500, 0.5),
      modelRow("b", 300, 0.3),
      modelRow("c", 185, 0.185),
      modelRow("t1", 7, 0.007),
      modelRow("t2", 5, 0.005),
      modelRow("t3", 3, 0.003),
    ];
    const folded = foldLongTail(rows, (row) => row.share);
    expect(folded.head.map((r) => r.name)).toEqual(["a", "b", "c"]);
    expect(folded.tail.map((r) => r.name)).toEqual(["t1", "t2", "t3"]);

    const twelve = Array.from({ length: 12 }, (_, i) => modelRow(`m${i}`, 100, 1 / 12));
    const capped = foldLongTail(twelve, (row) => row.share, { maxVisible: 8 });
    expect(capped.head).toHaveLength(8);
    expect(capped.tail).toHaveLength(4);
  });

  it("keeps at least minHead items even when every item has tiny share", () => {
    const uniform200 = Array.from({ length: 200 }, (_, i) => modelRow(`m${i}`, 10, 0.005));
    const folded = foldLongTail(uniform200, (row) => row.share);
    expect(folded.head).toHaveLength(3);
    expect(folded.tail).toHaveLength(197);
  });
});

describe("summarizeBreakdownOther with pooled speedHist median", () => {
  it("computes true pooled speed median from merged speedHist rather than averaging per-model medians", () => {
    // m1 has 100 samples at 30 tok/s; m2 has 1 sample at 300 tok/s.
    // Average of medians would be 165, whereas true pooled median across 101 samples is ~30 tok/s!
    const tail = [
      modelRow("m1", 50, 0.005, { cost: 0.4, cache_savings_usd: 0.1, non_cache_tokens: 20, non_cache_share: 0.004 }),
      modelRow("m2", 30, 0.003, { cost: 0.6, cache_savings_usd: null, unpriced: true, priced_tokens: 0, non_cache_tokens: 30, non_cache_share: 0.006 }),
    ];
    const latency = new Map<string, ModelLatencyBenchmark>([
      ["m1", modelBench("m1", Array.from({ length: 100 }, () => 30))],
      ["m2", modelBench("m2", [300])],
    ]);

    const withCache = summarizeBreakdownOther(tail, latency, "with_cache");
    expect(withCache.count).toBe(2);
    expect(withCache.shown_tokens).toBe(80);
    expect(withCache.shown_share).toBeCloseTo(0.008, 6);
    expect(withCache.cost).toBeCloseTo(1.0, 6);
    expect(withCache.cache_savings_usd).toBeCloseTo(0.1, 6);
    expect(withCache.unpriced).toBe(true);
    expect(withCache.speed_sample_count).toBe(101);
    expect(withCache.speed_median).not.toBeNull();
    expect(Math.abs(withCache.speed_median! - 30) / 30).toBeLessThan(0.015);
    expect(withCache.speed_absent_reason).toBeNull();

    const withoutCache = summarizeBreakdownOther(tail, latency, "without_cache");
    expect(withoutCache.shown_tokens).toBe(50);
    expect(withoutCache.shown_share).toBeCloseTo(0.01, 6);
  });

  it("preserves exact single-sample speed and falls back to priority absent reason when no speed samples exist", () => {
    const singleTail = [modelRow("m1", 20, 0.002), modelRow("m2", 10, 0.001)];
    const oneSample = new Map<string, ModelLatencyBenchmark>([
      ["m1", modelBench("m1", [73.4])],
      ["m2", modelBench("m2", [], "output_below_min")],
    ]);
    const summaryOne = summarizeBreakdownOther(singleTail, oneSample, "with_cache");
    expect(summaryOne.speed_sample_count).toBe(1);
    expect(summaryOne.speed_median).toBe(73.4);

    const noSamples = new Map<string, ModelLatencyBenchmark>([
      ["m1", modelBench("m1", [], "output_below_min")],
      ["m2", modelBench("m2", [], "decode_below_min")],
    ]);
    const summaryNone = summarizeBreakdownOther(singleTail, noSamples, "with_cache");
    expect(summaryNone.speed_sample_count).toBe(0);
    expect(summaryNone.speed_median).toBeNull();
    // decode_below_min has higher priority than output_below_min on a 1-1 tie
    expect(summaryNone.speed_absent_reason).toBe("decode_below_min");
  });
});

describe("summarizeProviderOther & pooledSpeedAbsentReason", () => {
  it("merges provider histograms, call counts, cache hit rate, and costs accurately", () => {
    // 2 samples at 40 and 2 samples at 80 -> standard even median averages center bins (~60)
    const p1 = provider("p1", 100, 0.005, [40, 40], {
      input_tokens: 60,
      cache_read_tokens: 40,
      cache_creation_tokens: 0,
      cost: 0.25,
    });
    const p2 = provider("p2", 100, 0.005, [80, 80], {
      input_tokens: 40,
      cache_read_tokens: 60,
      cache_creation_tokens: 0,
      cost: 0.75,
      unpriced: true,
    });
    const summary = summarizeProviderOther([p1, p2], "with_cache");
    expect(summary.count).toBe(2);
    expect(summary.call_count).toBe(4);
    expect(summary.shown_tokens).toBe(200);
    expect(summary.shown_share).toBeCloseTo(0.01, 6);
    expect(summary.cache_hit_rate).toBeCloseTo(0.5, 6);
    expect(summary.cost).toBeCloseTo(1.0, 6);
    expect(summary.unpriced).toBe(true);
    expect(summary.speed_sample_count).toBe(4);
    expect(summary.speed_median).not.toBeNull();
    expect(Math.abs(summary.speed_median! - 60) / 60).toBeLessThan(0.015);
    expect(summary.speed_absent_reason).toBeNull();
  });

  it("picks the most frequent absent reason and breaks ties by Rust priority order", () => {
    expect(
      pooledSpeedAbsentReason(["output_below_min", "output_below_min", "decode_below_min"]),
    ).toBe("output_below_min");
    expect(
      pooledSpeedAbsentReason(["output_below_min", "source_without_first_token_anchor"]),
    ).toBe("source_without_first_token_anchor");
    expect(pooledSpeedAbsentReason([null, undefined])).toBeNull();
  });
});
