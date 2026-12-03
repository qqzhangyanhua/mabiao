import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { formatClock, formatCompact, formatRangeLabel, formatWindowClock, relativeTime } from "./format";

const open = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

describe("formatters follow the active locale", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("abbreviates thousands in English and keeps the Chinese 10,000 threshold", () => {
    expect(formatCompact(1500)).toBe("1,500");
    expect(formatCompact(9999)).toBe("9,999");
    setActiveLocale("en");
    expect(formatCompact(1500)).toBe("1.5K");
    expect(formatCompact(9999)).toBe("10K");
    expect(formatCompact(2_000_000_000)).toBe("2B");
    expect(formatCompact(-12500)).toBe("-12.5K");
  });

  it("uses English relative time and clocks", () => {
    const now = Date.parse("2026-08-17T12:00:00.000Z");
    setActiveLocale("en");
    expect(relativeTime("2026-08-17T12:00:00.000Z", now)).toBe("Just now");
    expect(relativeTime("2026-08-17T11:59:00.000Z", now)).toBe("1 minute ago");
    expect(relativeTime("2026-08-17T11:00:00.000Z", now)).toBe("1 hour ago");
    expect(relativeTime("2026-08-15T12:00:00.000Z", now)).toBe("2 days ago");
    expect(formatClock("2026-08-17T05:31:13.000Z")).toMatch(/^Aug 17, 2026 \d{2}:31:13$/);
    expect(formatWindowClock("2026-08-17T05:31:13.000Z")).toMatch(/^Aug 17, \d{2}:31$/);
  });

  it("translates named range presets", () => {
    setActiveLocale("en");
    expect(formatRangeLabel(open, "today")).toBe("Today");
    expect(formatRangeLabel(open, "all")).toBe("All history");
  });
});
