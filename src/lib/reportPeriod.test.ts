import { describe, expect, it } from "vitest";
import {
  clampCustomRange,
  currentPeriodStart,
  CUSTOM_PERIOD_MAX_DAYS,
  customPickerBounds,
  inclusiveDayCount,
  lastCompletedMonthEnd,
  lastCompletedMonthStart,
  lastCompletedWeekEnd,
  lastCompletedWeekMonday,
  lastCompletedYearEnd,
  lastCompletedYearStart,
  latestSelectableDate,
  mondayOf,
  monthOffsetFromDate,
  monthStartFromOffset,
  periodEndFromOffset,
  periodOffsetFromDate,
  periodSelectionFromDate,
  periodStartFromOffset,
  reportPeriodPayload,
  shiftDateValue,
  weekOffsetFromDate,
  weekStartFromOffset,
  yearOffsetFromDate,
  yearStartFromOffset,
} from "./reportPeriod";
import { toDateValue } from "./calendar";

/** 2026-09-04 周五：本周周一 8/31，最近已结束周 8/24–8/30。 */
const TODAY = new Date(2026, 8, 4);

describe("mondayOf", () => {
  it("returns Monday for a Wednesday", () => {
    expect(toDateValue(mondayOf(new Date(2026, 7, 26)))).toBe("2026-08-24");
  });

  it("keeps Monday as Monday", () => {
    expect(toDateValue(mondayOf(new Date(2026, 7, 24)))).toBe("2026-08-24");
  });

  it("maps Sunday back to the preceding Monday", () => {
    expect(toDateValue(mondayOf(new Date(2026, 7, 30)))).toBe("2026-08-24");
  });
});

describe("lastCompletedWeek", () => {
  it("uses the week before the current in-progress week", () => {
    expect(toDateValue(lastCompletedWeekMonday(TODAY))).toBe("2026-08-24");
    expect(lastCompletedWeekEnd(TODAY)).toBe("2026-08-30");
  });
});

describe("weekOffsetFromDate", () => {
  it("maps any day in the last completed week to offset 0", () => {
    expect(weekOffsetFromDate("2026-08-24", TODAY)).toBe(0);
    expect(weekOffsetFromDate("2026-08-26", TODAY)).toBe(0);
    expect(weekOffsetFromDate("2026-08-30", TODAY)).toBe(0);
  });

  it("counts completed weeks backward", () => {
    expect(weekOffsetFromDate("2026-08-17", TODAY)).toBe(1);
    expect(weekOffsetFromDate("2026-08-10", TODAY)).toBe(2);
  });

  it("clamps the current week and future dates to offset 0", () => {
    expect(weekOffsetFromDate("2026-09-02", TODAY)).toBe(0);
    expect(weekOffsetFromDate("2026-09-10", TODAY)).toBe(0);
  });

  it("falls back to 0 for malformed dates", () => {
    expect(weekOffsetFromDate("not-a-date", TODAY)).toBe(0);
  });
});

describe("weekStartFromOffset", () => {
  it("returns the Monday of the addressed completed week", () => {
    expect(weekStartFromOffset(0, TODAY)).toBe("2026-08-24");
    expect(weekStartFromOffset(1, TODAY)).toBe("2026-08-17");
  });
});

describe("month period", () => {
  it("uses the calendar month before the current in-progress month", () => {
    expect(toDateValue(lastCompletedMonthStart(TODAY))).toBe("2026-08-01");
    expect(lastCompletedMonthEnd(TODAY)).toBe("2026-08-31");
  });

  it("maps any day in the last completed month to offset 0", () => {
    expect(monthOffsetFromDate("2026-08-01", TODAY)).toBe(0);
    expect(monthOffsetFromDate("2026-08-15", TODAY)).toBe(0);
    expect(monthOffsetFromDate("2026-08-31", TODAY)).toBe(0);
  });

  it("counts completed months backward", () => {
    expect(monthOffsetFromDate("2026-07-20", TODAY)).toBe(1);
    expect(monthOffsetFromDate("2026-06-01", TODAY)).toBe(2);
  });

  it("clamps the current month and future dates to offset 0", () => {
    expect(monthOffsetFromDate("2026-09-02", TODAY)).toBe(0);
    expect(monthOffsetFromDate("2026-10-01", TODAY)).toBe(0);
  });

  it("returns the first of the addressed completed month", () => {
    expect(monthStartFromOffset(0, TODAY)).toBe("2026-08-01");
    expect(monthStartFromOffset(1, TODAY)).toBe("2026-07-01");
  });
});

describe("year period", () => {
  it("uses the calendar year before the current year for completed offsets", () => {
    expect(toDateValue(lastCompletedYearStart(TODAY))).toBe("2025-01-01");
    expect(lastCompletedYearEnd(TODAY)).toBe("2025-12-31");
    expect(yearStartFromOffset(0, TODAY)).toBe("2025-01-01");
    expect(yearStartFromOffset(1, TODAY)).toBe("2024-01-01");
    expect(yearOffsetFromDate("2025-06-15", TODAY)).toBe(0);
    expect(yearOffsetFromDate("2023-02-01", TODAY)).toBe(2);
    expect(yearOffsetFromDate("2026-03-01", TODAY)).toBe(0);
  });

  it("maps dates in the current period to includeCurrent and past dates to completed offsets", () => {
    expect(currentPeriodStart("week", TODAY)).toBe("2026-08-31");
    expect(currentPeriodStart("month", TODAY)).toBe("2026-09-01");
    expect(currentPeriodStart("year", TODAY)).toBe("2026-01-01");
    expect(periodSelectionFromDate("week", "2026-09-02", TODAY)).toEqual({
      offset: 0,
      includeCurrent: true,
    });
    expect(periodSelectionFromDate("week", "2026-08-26", TODAY)).toEqual({
      offset: 0,
      includeCurrent: false,
    });
    expect(periodSelectionFromDate("month", "2026-09-04", TODAY)).toEqual({
      offset: 0,
      includeCurrent: true,
    });
    expect(periodSelectionFromDate("month", "2026-07-10", TODAY)).toEqual({
      offset: 1,
      includeCurrent: false,
    });
    expect(periodSelectionFromDate("year", "2026-02-14", TODAY)).toEqual({
      offset: 0,
      includeCurrent: true,
    });
    expect(periodSelectionFromDate("year", "2024-11-20", TODAY)).toEqual({
      offset: 1,
      includeCurrent: false,
    });
  });
});

describe("periodOffsetFromDate", () => {
  it("dispatches week, month, and year", () => {
    expect(periodOffsetFromDate("week", "2026-08-10", TODAY)).toBe(2);
    expect(periodOffsetFromDate("month", "2026-07-04", TODAY)).toBe(1);
    expect(periodOffsetFromDate("year", "2024-05-01", TODAY)).toBe(1);
    expect(periodOffsetFromDate("custom", "2026-09-01", TODAY)).toBe(0);
    expect(latestSelectableDate("week", TODAY)).toBe("2026-08-30");
    expect(latestSelectableDate("month", TODAY)).toBe("2026-08-31");
    expect(latestSelectableDate("year", TODAY)).toBe("2025-12-31");
    expect(latestSelectableDate("year", TODAY, true)).toBe("2026-09-04");
    expect(latestSelectableDate("custom", TODAY)).toBe("2026-09-04");
  });
});

describe("periodStartFromOffset / periodEndFromOffset", () => {
  it("returns start and end for completed and in-progress periods", () => {
    expect(periodStartFromOffset("year", 0, TODAY)).toBe("2025-01-01");
    expect(periodStartFromOffset("year", 0, TODAY, true)).toBe("2026-01-01");
    expect(periodStartFromOffset("week", 0, TODAY, true)).toBe("2026-08-31");
    expect(periodStartFromOffset("month", 0, TODAY, true)).toBe("2026-09-01");
    expect(periodEndFromOffset("week", 0, TODAY)).toBe("2026-08-30");
    expect(periodEndFromOffset("week", 1, TODAY)).toBe("2026-08-23");
    expect(periodEndFromOffset("week", 0, TODAY, true)).toBe("2026-09-04");
    expect(periodEndFromOffset("month", 0, TODAY)).toBe("2026-08-31");
    expect(periodEndFromOffset("month", 1, TODAY)).toBe("2026-07-31");
    expect(periodEndFromOffset("year", 0, TODAY)).toBe("2025-12-31");
    expect(periodEndFromOffset("year", 1, TODAY)).toBe("2024-12-31");
    expect(periodEndFromOffset("year", 0, TODAY, true)).toBe("2026-09-04");
    expect(periodEndFromOffset("custom", 0, TODAY)).toBe("2026-09-04");
  });
});

describe("clampCustomRange", () => {
  it("keeps an inclusive in-month range such as 1-13 of last month", () => {
    expect(clampCustomRange("2026-08-01", "2026-08-13", TODAY)).toEqual({
      from: "2026-08-01",
      to: "2026-08-13",
    });
    expect(inclusiveDayCount("2026-08-01", "2026-08-13")).toBe(13);
  });

  it("clamps the end to today and swaps inverted bounds", () => {
    expect(clampCustomRange("2026-09-01", "2026-09-13", TODAY)).toEqual({
      from: "2026-09-01",
      to: "2026-09-04",
    });
    expect(clampCustomRange("2026-08-13", "2026-08-01", TODAY)).toEqual({
      from: "2026-08-01",
      to: "2026-08-13",
    });
  });

  it("caps the span at 366 days from the edited bound", () => {
    expect(CUSTOM_PERIOD_MAX_DAYS).toBe(366);
    expect(clampCustomRange("2025-09-04", "2026-09-04", TODAY, "to")).toEqual({
      from: "2025-09-04",
      to: "2026-09-04",
    });
    expect(clampCustomRange("2025-01-01", "2026-09-04", TODAY, "to")).toEqual({
      from: "2025-01-01",
      to: shiftDateValue("2025-01-01", CUSTOM_PERIOD_MAX_DAYS - 1),
    });
    expect(clampCustomRange("2025-01-01", "2026-09-04", TODAY, "from")).toEqual({
      from: shiftDateValue("2026-09-04", -(CUSTOM_PERIOD_MAX_DAYS - 1)),
      to: "2026-09-04",
    });
  });
});

describe("customPickerBounds", () => {
  it("keeps both pickers inside today and the 366-day window", () => {
    expect(customPickerBounds("2026-08-01", "2026-08-13", TODAY)).toEqual({
      fromMin: "2025-08-13",
      fromMax: "2026-08-13",
      toMin: "2026-08-01",
      toMax: "2026-09-04",
    });
  });
});

describe("reportPeriodPayload", () => {
  it("sends from/to only for custom and include_current when active", () => {
    expect(reportPeriodPayload("week", 2, "2026-08-01", "2026-08-13")).toEqual({
      kind: "week",
      offset: 2,
    });
    expect(reportPeriodPayload("week", 3, "2026-08-01", "2026-08-13", true)).toEqual({
      kind: "week",
      offset: 0,
      include_current: true,
    });
    expect(reportPeriodPayload("year", 0, "2026-08-01", "2026-08-13", true)).toEqual({
      kind: "year",
      offset: 0,
      include_current: true,
    });
    expect(reportPeriodPayload("custom", 9, "2026-08-01", "2026-08-13")).toEqual({
      kind: "custom",
      offset: 0,
      from: "2026-08-01",
      to: "2026-08-13",
    });
  });
});
