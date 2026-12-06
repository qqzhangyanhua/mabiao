import { describe, expect, it } from "vitest";
import type { Filter } from "../types";
import { customRangeFilter, rangeFromPreset } from "./format";
import {
  MAX_PINNED_RANGES,
  PINNED_RANGES_STORAGE_KEY,
  createPinnedCustomRange,
  createPinnedPreset,
  isPinnedRangeActive,
  parsePinnedRanges,
  pinnedRangeLabel,
  readPinnedRanges,
  togglePinnedRange,
  unpinRange,
  writePinnedRanges,
  type PinnedRangeItem,
} from "./pinnedRanges";

function makeStorage(initial: Record<string, string> = {}): Storage {
  const store = new Map<string, string>(Object.entries(initial));
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key) {
      return store.get(key) ?? null;
    },
    key(index) {
      return [...store.keys()][index] ?? null;
    },
    removeItem(key) {
      store.delete(key);
    },
    setItem(key, value) {
      store.set(key, value);
    },
  };
}

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

describe("pinnedRanges persistence and matching", () => {
  it("creates, pins, unpins, and persists named presets, rolling last:Nh, and custom spans", () => {
    const storage = makeStorage();
    const yesterday = createPinnedPreset("yesterday");
    const month = createPinnedPreset("month");
    const last24 = createPinnedPreset("LAST:24H");
    const ninety = createPinnedPreset("90");
    const custom = createPinnedCustomRange("2026-08-01", "2026-08-07");

    expect(yesterday).toEqual({ id: "yesterday", kind: "preset", preset: "yesterday" });
    expect(last24).toEqual({ id: "last:24h", kind: "preset", preset: "last:24h" });
    expect(ninety).toEqual({ id: "90", kind: "preset", preset: "90" });
    expect(custom).toEqual({
      id: "custom:2026-08-01..2026-08-07",
      kind: "custom",
      from: "2026-08-01",
      to: "2026-08-07",
    });
    expect(createPinnedPreset("custom")).toBeNull();
    expect(createPinnedPreset("invalid")).toBeNull();
    expect(createPinnedCustomRange("2026-08-10", "2026-08-01")).toBeNull();

    let items: PinnedRangeItem[] = [];
    for (const item of [yesterday!, month!, last24!, ninety!, custom!]) {
      items = togglePinnedRange(items, item);
    }
    expect(items).toHaveLength(5);

    writePinnedRanges(items, storage);
    expect(storage.getItem(PINNED_RANGES_STORAGE_KEY)).not.toBeNull();
    expect(readPinnedRanges(storage)).toEqual(items);

    // Toggling an existing item unpins it
    const afterToggleOff = togglePinnedRange(items, month!);
    expect(afterToggleOff.map((item) => item.id)).toEqual([
      "yesterday",
      "last:24h",
      "90",
      "custom:2026-08-01..2026-08-07",
    ]);

    // Direct unpin removes by id and returns original ref when absent
    const afterUnpin = unpinRange(afterToggleOff, "last:24h");
    expect(afterUnpin.map((item) => item.id)).toEqual([
      "yesterday",
      "90",
      "custom:2026-08-01..2026-08-07",
    ]);
    expect(unpinRange(afterUnpin, "missing")).toBe(afterUnpin);
  });

  it("drops corrupt or duplicate entries on parse and enforces MAX_PINNED_RANGES", () => {
    expect(parsePinnedRanges(null)).toEqual([]);
    expect(parsePinnedRanges("{broken")).toEqual([]);
    const parsed = parsePinnedRanges(
      JSON.stringify([
        { id: "yesterday", kind: "preset", preset: "yesterday" },
        { id: "yesterday", kind: "preset", preset: "yesterday" },
        { id: "bad", kind: "preset", preset: "custom" },
        { id: "bad-h", kind: "preset", preset: "last:0h" },
        { id: "good-h", kind: "preset", preset: "LAST:6H" },
        { id: "bad-custom", kind: "custom", from: "2026-08-09", to: "2026-08-01" },
        { id: "good-custom", kind: "custom", from: "2026-08-01", to: "2026-08-09" },
      ]),
    );
    expect(parsed).toEqual([
      { id: "yesterday", kind: "preset", preset: "yesterday" },
      { id: "last:6h", kind: "preset", preset: "last:6h" },
      {
        id: "custom:2026-08-01..2026-08-09",
        kind: "custom",
        from: "2026-08-01",
        to: "2026-08-09",
      },
    ]);

    let capped: PinnedRangeItem[] = [];
    for (let hours = 1; hours <= MAX_PINNED_RANGES + 3; hours += 1) {
      capped = togglePinnedRange(capped, createPinnedPreset(`last:${hours}h`)!);
    }
    expect(capped).toHaveLength(MAX_PINNED_RANGES);
  });

  it("matches active pinned items and formats readable labels", () => {
    const last24 = createPinnedPreset("last:24h")!;
    const yesterday = createPinnedPreset("yesterday")!;
    const ninety = createPinnedPreset("90")!;
    const custom = createPinnedCustomRange("2026-08-01", "2026-08-05")!;

    expect(pinnedRangeLabel(yesterday)).toBe("昨天");
    expect(pinnedRangeLabel(ninety)).toBe("近 90 天");
    expect(pinnedRangeLabel(last24)).toBe("最近 24 小时");
    expect(pinnedRangeLabel(custom)).toBe("2026-08-01 ~ 2026-08-05");

    const now = new Date("2026-08-15T12:00:00.000Z");
    const last24Filter = { ...EMPTY_FILTER, ...rangeFromPreset("last:24h", now) };
    expect(isPinnedRangeActive(last24, "last:24h", last24Filter)).toBe(true);
    expect(isPinnedRangeActive(last24, "last:12h", last24Filter)).toBe(false);

    const customFilter = { ...EMPTY_FILTER, ...customRangeFilter("2026-08-01", "2026-08-05") };
    expect(isPinnedRangeActive(custom, "custom", customFilter)).toBe(true);
    expect(
      isPinnedRangeActive(
        custom,
        "custom",
        { ...EMPTY_FILTER, ...customRangeFilter("2026-08-01", "2026-08-06") },
      ),
    ).toBe(false);
    expect(isPinnedRangeActive(custom, "7", customFilter)).toBe(false);
  });
});
