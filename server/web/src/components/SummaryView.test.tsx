import { describe, expect, it } from "vitest";
import { trendPoints } from "./SummaryView";

const range = { fromDay: "2026-03-01", toDay: "2026-03-03" };

describe("trendPoints", () => {
  it("uses the returned buckets for hour, week, and month instead of calendar days", () => {
    expect(trendPoints([{ key: "2026-03-02 09:00", value: 4 }], range, "hour")).toEqual([
      { label: "2026-03-02 09:00", value: 4 },
    ]);
    expect(trendPoints([{ key: "2026-W10", value: 8 }], range, "week")).toEqual([
      { label: "2026-W10", value: 8 },
    ]);
    expect(trendPoints([{ key: "2026-03", value: 3 }], range, "month")).toEqual([
      { label: "2026-03", value: 3 },
    ]);
  });

  it("still fills missing calendar days for the day grain", () => {
    expect(trendPoints([{ key: "2026-03-02", value: 5 }], range, "day")).toEqual([
      { label: "2026-03-01", value: 0 },
      { label: "2026-03-02", value: 5 },
      { label: "2026-03-03", value: 0 },
    ]);
  });
});
