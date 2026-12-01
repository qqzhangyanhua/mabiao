import { describe, expect, it } from "vitest";
import type { Filter } from "../types";
import { trendBucketSessionFilter } from "./trendBucketSessionFilter";

const openFilter: Filter = {
  from: null,
  to: null,
  sources: ["codex"],
  models: ["gpt-5.1"],
  projects: ["mabiao"],
  providers: ["openai"],
};

describe("trendBucketSessionFilter", () => {
  it("bounds a day bucket to that UTC day, including a 16:30Z event and excluding the next UTC midnight", () => {
    expect(trendBucketSessionFilter(openFilter, "day", "2026-08-01")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-01T00:00:00.000Z",
        to: "2026-08-01T23:59:59.999Z",
      },
    });
  });

  it("bounds an hour bucket to that UTC hour", () => {
    expect(trendBucketSessionFilter(openFilter, "hour", "2026-08-01T16")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-01T16:00:00.000Z",
        to: "2026-08-01T16:59:59.999Z",
      },
    });
  });

  it("bounds an ISO week from Monday through Sunday in UTC, including the cross-year week", () => {
    expect(trendBucketSessionFilter(openFilter, "week", "2026-W32")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-03T00:00:00.000Z",
        to: "2026-08-09T23:59:59.999Z",
      },
    });
    expect(trendBucketSessionFilter(openFilter, "week", "2026-W01")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2025-12-29T00:00:00.000Z",
        to: "2026-01-04T23:59:59.999Z",
      },
    });
    expect(trendBucketSessionFilter(openFilter, "week", "2027-W01")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2027-01-04T00:00:00.000Z",
        to: "2027-01-10T23:59:59.999Z",
      },
    });
  });

  it("bounds a month to the UTC month, including a non-leap and a leap February", () => {
    expect(trendBucketSessionFilter(openFilter, "month", "2026-08")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-01T00:00:00.000Z",
        to: "2026-08-31T23:59:59.999Z",
      },
    });
    expect(trendBucketSessionFilter(openFilter, "month", "2026-02")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-02-01T00:00:00.000Z",
        to: "2026-02-28T23:59:59.999Z",
      },
    });
    expect(trendBucketSessionFilter(openFilter, "month", "2024-02")).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2024-02-01T00:00:00.000Z",
        to: "2024-02-29T23:59:59.999Z",
      },
    });
  });

  it("clips a partial week and a partial month to the top-bar range and keeps the caller's timestamp text", () => {
    const week = trendBucketSessionFilter(
      {
        ...openFilter,
        from: "2026-08-05T08:00:00Z",
        to: "2026-08-06T21:00:00.000Z",
      },
      "week",
      "2026-W32",
    );
    expect(week).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-05T08:00:00Z",
        to: "2026-08-06T21:00:00.000Z",
      },
    });

    const month = trendBucketSessionFilter(
      { ...openFilter, from: "2026-02-10T00:00:00.000Z", to: null },
      "month",
      "2026-02",
    );
    expect(month).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-02-10T00:00:00.000Z",
        to: "2026-02-28T23:59:59.999Z",
      },
    });

    const openStart = trendBucketSessionFilter(
      { ...openFilter, from: null, to: "2026-08-01T12:00:00.000Z" },
      "day",
      "2026-08-01",
    );
    expect(openStart).toEqual({
      status: "ready",
      filter: {
        ...openFilter,
        from: "2026-08-01T00:00:00.000Z",
        to: "2026-08-01T12:00:00.000Z",
      },
    });
  });

  it("reports an empty intersection instead of the previous bucket", () => {
    const outside = trendBucketSessionFilter(
      {
        ...openFilter,
        from: "2026-08-02T00:00:00.000Z",
        to: "2026-08-02T23:59:59.999Z",
      },
      "day",
      "2026-08-01",
    );
    expect(outside).toEqual({ status: "empty" });

    const inverted = trendBucketSessionFilter(
      {
        ...openFilter,
        from: "2026-08-01T18:00:00.000Z",
        to: "2026-08-01T10:00:00.000Z",
      },
      "day",
      "2026-08-01",
    );
    expect(inverted).toEqual({ status: "empty" });
  });

  it("returns null for a malformed bucket and does not rewrite the input filter", () => {
    const filter: Filter = { ...openFilter, from: "2026-08-01T00:00:00.000Z" };
    expect(trendBucketSessionFilter(filter, "day", "08-01")).toBeNull();
    expect(trendBucketSessionFilter(filter, "day", "2026-02-30")).toBeNull();
    expect(trendBucketSessionFilter(filter, "hour", "2026-08-01")).toBeNull();
    expect(trendBucketSessionFilter(filter, "hour", "2026-08-01T24")).toBeNull();
    expect(trendBucketSessionFilter(filter, "week", "2026-W00")).toBeNull();
    expect(trendBucketSessionFilter(filter, "week", "2026-W54")).toBeNull();
    expect(trendBucketSessionFilter(filter, "month", "2026-13")).toBeNull();
    expect(filter.from).toBe("2026-08-01T00:00:00.000Z");
  });
});
