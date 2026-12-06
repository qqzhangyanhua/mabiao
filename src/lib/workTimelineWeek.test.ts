import { describe, expect, it } from "vitest";
import type { WorkSegment } from "../types";
import {
  timelineDayCost,
  timelineDaySparks,
  timelineExportRows,
  weekDaysEnding,
} from "./workTimelineWeek";

function segment(cost: number | null): WorkSegment {
  return {
    session_id: "s",
    source: "codex",
    project: "/p",
    model: "m",
    start: "2026-08-15T01:00:00Z",
    end: "2026-08-15T02:00:00Z",
    total_tokens: 1,
    cost,
    unpriced: cost == null,
    tokens_per_second: null,
    ttft_ms: null,
  };
}

describe("weekDaysEnding", () => {
  it("returns seven local days ending on the anchor", () => {
    expect(weekDaysEnding("2026-08-15")).toEqual([
      "2026-08-09",
      "2026-08-10",
      "2026-08-11",
      "2026-08-12",
      "2026-08-13",
      "2026-08-14",
      "2026-08-15",
    ]);
  });
});

describe("timelineDayCost", () => {
  it("sums priced segments and returns null when every cost is missing", () => {
    expect(timelineDayCost([segment(1.5), segment(0.5), segment(null)])).toBe(2);
    expect(timelineDayCost([segment(null)])).toBeNull();
    expect(timelineDayCost([])).toBeNull();
  });
});

describe("timelineDaySparks", () => {
  it("buckets tokens and cost by the local start hour", () => {
    const early = "2026-08-15T01:00:00.000Z";
    const later = "2026-08-15T04:00:00.000Z";
    const series = timelineDaySparks([
      { ...segment(1.5), start: early, total_tokens: 10 },
      { ...segment(2), start: later, total_tokens: 30 },
    ]);
    expect(series.tokens.reduce((sum, value) => sum + value, 0)).toBe(40);
    expect(series.cost.reduce((sum, value) => sum + value, 0)).toBeCloseTo(3.5);
    expect(series.tokens.length).toBeGreaterThanOrEqual(2);
    expect(timelineDaySparks([segment(null)]).cost).toEqual([]);
    expect(timelineDaySparks([]).tokens).toEqual([]);
  });
});

describe("timelineExportRows", () => {
  it("includes the date and leaves a missing cost blank", () => {
    const [row] = timelineExportRows([{ day: "2026-08-15", segments: [segment(null)] }]);
    expect(row?.[0]).toBe("2026-08-15");
    expect(row?.[8]).toBe("");
    expect(row?.[9]).toBe("是");
  });
});
