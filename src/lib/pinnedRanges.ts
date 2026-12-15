import type { Filter } from "../types";
import { resolveBrowserStorage } from "./browserStorage";
import { parseDateValue } from "./calendar";
import { localDateFromIso } from "./filterPresets";
import {
  RANGE_PRESET_OPTIONS,
  parseRollingHoursPreset,
  rangePresetLabel,
  rollingHoursPreset,
} from "./format";

export const PINNED_RANGES_STORAGE_KEY = "mabiao:pinned-ranges";
export const MAX_PINNED_RANGES = 8;
export const QUICK_ROLLING_HOUR_OPTIONS = [6, 12, 24, 48] as const;

export type PinnedRangeItem =
  | { id: string; kind: "preset"; preset: string }
  | { id: string; kind: "custom"; from: string; to: string };

const PINNABLE_NAMED_PRESETS: ReadonlySet<string> = new Set(
  RANGE_PRESET_OPTIONS.map((option) => option.value).filter((value) => value !== "custom"),
);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function normalizePinnablePreset(preset: string): string | null {
  const trimmed = preset.trim();
  if (PINNABLE_NAMED_PRESETS.has(trimmed)) {
    return trimmed;
  }
  const rollingHours = parseRollingHoursPreset(trimmed);
  if (rollingHours !== null) {
    return rollingHoursPreset(rollingHours);
  }
  return null;
}

export function createPinnedPreset(preset: string): PinnedRangeItem | null {
  const normalized = normalizePinnablePreset(preset);
  if (!normalized) {
    return null;
  }
  return { id: normalized, kind: "preset", preset: normalized };
}

export function createPinnedCustomRange(from: string, to: string): PinnedRangeItem | null {
  if (!parseDateValue(from) || !parseDateValue(to) || from > to) {
    return null;
  }
  return { id: `custom:${from}..${to}`, kind: "custom", from, to };
}

export function parsePinnedRanges(raw: string | null): PinnedRangeItem[] {
  if (!raw) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    const seen = new Set<string>();
    const items: PinnedRangeItem[] = [];
    for (const entry of parsed) {
      if (items.length >= MAX_PINNED_RANGES) {
        break;
      }
      if (!isRecord(entry)) {
        continue;
      }
      let normalized: PinnedRangeItem | null = null;
      if (entry.kind === "preset" && typeof entry.preset === "string") {
        normalized = createPinnedPreset(entry.preset);
      } else if (
        entry.kind === "custom" &&
        typeof entry.from === "string" &&
        typeof entry.to === "string"
      ) {
        normalized = createPinnedCustomRange(entry.from, entry.to);
      }
      if (!normalized || seen.has(normalized.id)) {
        continue;
      }
      seen.add(normalized.id);
      items.push(normalized);
    }
    return items;
  } catch {
    return [];
  }
}

export function readPinnedRanges(storage?: Storage | null): PinnedRangeItem[] {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return [];
  }
  try {
    return parsePinnedRanges(target.getItem(PINNED_RANGES_STORAGE_KEY));
  } catch {
    return [];
  }
}

export function writePinnedRanges(
  items: readonly PinnedRangeItem[],
  storage?: Storage | null,
): void {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return;
  }
  try {
    const sanitized = parsePinnedRanges(JSON.stringify(items));
    target.setItem(PINNED_RANGES_STORAGE_KEY, JSON.stringify(sanitized));
  } catch {
    /* quota / private mode */
  }
}

export function isRangePinned(list: readonly PinnedRangeItem[], id: string): boolean {
  return list.some((item) => item.id === id);
}

export function togglePinnedRange(
  list: readonly PinnedRangeItem[],
  item: PinnedRangeItem,
): PinnedRangeItem[] {
  const index = list.findIndex((entry) => entry.id === item.id);
  if (index >= 0) {
    return [...list.slice(0, index), ...list.slice(index + 1)];
  }
  if (list.length >= MAX_PINNED_RANGES) {
    return [...list];
  }
  return [...list, item];
}

export function unpinRange(list: PinnedRangeItem[], id: string): PinnedRangeItem[] {
  const index = list.findIndex((entry) => entry.id === id);
  if (index === -1) {
    return list;
  }
  return [...list.slice(0, index), ...list.slice(index + 1)];
}

export function isPinnedRangeActive(
  item: PinnedRangeItem,
  currentPreset: string,
  currentFilter: Filter,
): boolean {
  if (item.kind === "preset") {
    return currentPreset === item.preset;
  }
  if (currentPreset !== "custom") {
    return false;
  }
  return (
    localDateFromIso(currentFilter.from) === item.from &&
    localDateFromIso(currentFilter.to) === item.to
  );
}

export function pinnedRangeLabel(item: PinnedRangeItem): string {
  if (item.kind === "custom") {
    return `${item.from} ~ ${item.to}`;
  }
  return rangePresetLabel(item.preset);
}
