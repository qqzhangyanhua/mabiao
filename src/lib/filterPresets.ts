import type { Filter, View } from "../types";
import { resolveBrowserStorage } from "./browserStorage";
import { parseDateValue, toDateValue } from "./calendar";
import {
  RANGE_PRESET_OPTIONS,
  customRangeFilter,
  parseRollingHoursPreset,
  projectLabel,
  rangeFromPreset,
  rangePresetLabel,
  rollingHoursPreset,
  sourceLabel,
  type RangePreset,
} from "./format";
import { t } from "../i18n/index";

export const FILTER_PRESETS_STORAGE_KEY = "mabiao:filter-presets";
export const MAX_FILTER_PRESETS = 20;

export const SHARED_FILTER_VIEWS: readonly View[] = [
  "overview",
  "trend",
  "application",
  "model",
  "provider",
  "project",
  "conversations",
];

const SHARED_FILTER_VIEW_SET: ReadonlySet<View> = new Set(SHARED_FILTER_VIEWS);
const VALID_RANGE_PRESETS: ReadonlySet<string> = new Set(
  RANGE_PRESET_OPTIONS.map((option) => option.value),
);

export function viewHasSharedFilters(view: View): boolean {
  return SHARED_FILTER_VIEW_SET.has(view);
}

export type FilterPreset = {
  id: string;
  name: string;
  preset: RangePreset;
  customFrom?: string;
  customTo?: string;
  projects: string[];
  sources: string[];
  models: string[];
  providers: string[];
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function normalizeRangePreset(value: unknown): RangePreset | null {
  if (typeof value !== "string") {
    return null;
  }
  if (VALID_RANGE_PRESETS.has(value)) {
    return value as RangePreset;
  }
  const rollingHours = parseRollingHoursPreset(value);
  if (rollingHours !== null) {
    return rollingHoursPreset(rollingHours);
  }
  return null;
}

function normalizeStringList(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of value) {
    if (typeof item !== "string" || seen.has(item)) {
      continue;
    }
    seen.add(item);
    out.push(item);
  }
  return out;
}

export function localDateFromIso(value: string | null | undefined): string | null {
  if (!value) {
    return null;
  }
  if (parseDateValue(value)) {
    return value;
  }
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) {
    return null;
  }
  return toDateValue(parsed);
}

export function parseFilterPresets(raw: string | null): FilterPreset[] {
  if (raw == null || raw === "") {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    const seenIds = new Set<string>();
    const seenNames = new Set<string>();
    const items: FilterPreset[] = [];
    for (const entry of parsed) {
      if (items.length >= MAX_FILTER_PRESETS) {
        break;
      }
      if (!isRecord(entry)) {
        continue;
      }
      const id = typeof entry.id === "string" ? entry.id.trim() : "";
      const name = typeof entry.name === "string" ? entry.name.trim() : "";
      if (!id || !name || seenIds.has(id) || seenNames.has(name)) {
        continue;
      }
      const normalizedPreset = normalizeRangePreset(entry.preset);
      if (!normalizedPreset) {
        continue;
      }
      const base = {
        id,
        name,
        preset: normalizedPreset,
        projects: normalizeStringList(entry.projects),
        sources: normalizeStringList(entry.sources),
        models: normalizeStringList(entry.models),
        providers: normalizeStringList(entry.providers),
      };
      if (normalizedPreset === "custom") {
        const customFrom =
          typeof entry.customFrom === "string" && parseDateValue(entry.customFrom)
            ? entry.customFrom
            : null;
        const customTo =
          typeof entry.customTo === "string" && parseDateValue(entry.customTo)
            ? entry.customTo
            : null;
        if (!customFrom || !customTo || customFrom > customTo) {
          continue;
        }
        items.push({ ...base, customFrom, customTo });
      } else {
        items.push(base);
      }
      seenIds.add(id);
      seenNames.add(name);
    }
    return items;
  } catch {
    return [];
  }
}

export function readFilterPresets(storage?: Storage | null): FilterPreset[] {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return [];
  }
  try {
    return parseFilterPresets(target.getItem(FILTER_PRESETS_STORAGE_KEY));
  } catch {
    return [];
  }
}

export function writeFilterPresets(
  presets: readonly FilterPreset[],
  storage?: Storage | null,
): void {
  const target = resolveBrowserStorage(storage);
  if (!target) {
    return;
  }
  try {
    const sanitized = parseFilterPresets(JSON.stringify(presets));
    target.setItem(FILTER_PRESETS_STORAGE_KEY, JSON.stringify(sanitized));
  } catch {
    /* quota / private mode */
  }
}

export type SaveFilterPresetInput = {
  name: string;
  preset: string;
  filter: Filter;
};

export type SaveFilterPresetFailureReason =
  "empty_name" | "invalid_preset" | "invalid_custom_range" | "limit_reached";

export type SaveFilterPresetResult = {
  presets: FilterPreset[];
  saved: FilterPreset | null;
  overwritten: boolean;
  reason?: SaveFilterPresetFailureReason;
};

function generatePresetId(existing: readonly FilterPreset[]): string {
  const used = new Set(existing.map((item) => item.id));
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    const candidate = crypto.randomUUID();
    if (!used.has(candidate)) {
      return candidate;
    }
  }
  let counter = existing.length + 1;
  while (used.has(`preset-${counter}`)) {
    counter += 1;
  }
  return `preset-${counter}`;
}

export function saveFilterPreset(
  list: readonly FilterPreset[],
  input: SaveFilterPresetInput,
): SaveFilterPresetResult {
  const name = input.name.trim();
  if (!name) {
    return { presets: [...list], saved: null, overwritten: false, reason: "empty_name" };
  }
  const normalizedPreset = normalizeRangePreset(input.preset);
  if (!normalizedPreset) {
    return { presets: [...list], saved: null, overwritten: false, reason: "invalid_preset" };
  }

  let customDates: { customFrom: string; customTo: string } | null = null;
  if (normalizedPreset === "custom") {
    const customFrom = localDateFromIso(input.filter.from);
    const customTo = localDateFromIso(input.filter.to);
    if (!customFrom || !customTo || customFrom > customTo) {
      return {
        presets: [...list],
        saved: null,
        overwritten: false,
        reason: "invalid_custom_range",
      };
    }
    customDates = { customFrom, customTo };
  }

  const existingIndex = list.findIndex((item) => item.name.trim() === name);
  if (existingIndex === -1 && list.length >= MAX_FILTER_PRESETS) {
    return { presets: [...list], saved: null, overwritten: false, reason: "limit_reached" };
  }

  const id = existingIndex >= 0 ? list[existingIndex].id : generatePresetId(list);
  const entry: FilterPreset = {
    id,
    name,
    preset: normalizedPreset,
    ...(customDates ?? {}),
    projects: normalizeStringList(input.filter.projects),
    sources: normalizeStringList(input.filter.sources),
    models: normalizeStringList(input.filter.models),
    providers: normalizeStringList(input.filter.providers),
  };

  if (existingIndex >= 0) {
    const next = list.map((item, index) => (index === existingIndex ? entry : item));
    return { presets: next, saved: entry, overwritten: true };
  }
  return { presets: [...list, entry], saved: entry, overwritten: false };
}

export function deleteFilterPreset(list: FilterPreset[], id: string): FilterPreset[] {
  const index = list.findIndex((item) => item.id === id);
  if (index === -1) {
    return list;
  }
  return [...list.slice(0, index), ...list.slice(index + 1)];
}

export function resolveFilterPreset(
  item: FilterPreset,
  now = new Date(),
): { preset: RangePreset; filter: Filter } {
  const range =
    item.preset === "custom"
      ? customRangeFilter(item.customFrom ?? "", item.customTo ?? "")
      : rangeFromPreset(item.preset, now);
  return {
    preset: item.preset,
    filter: {
      from: range.from,
      to: range.to,
      projects: [...item.projects],
      sources: [...item.sources],
      models: [...item.models],
      providers: [...item.providers],
    },
  };
}

function sameStringSet(left: readonly string[], right: readonly string[]): boolean {
  const leftSet = new Set(left);
  const rightSet = new Set(right);
  if (leftSet.size !== rightSet.size) {
    return false;
  }
  for (const value of leftSet) {
    if (!rightSet.has(value)) {
      return false;
    }
  }
  return true;
}

export function matchesFilterPreset(
  item: FilterPreset,
  currentPreset: string,
  currentFilter: Filter,
): boolean {
  if (item.preset !== currentPreset) {
    return false;
  }
  if (item.preset === "custom") {
    const currentFrom = localDateFromIso(currentFilter.from);
    const currentTo = localDateFromIso(currentFilter.to);
    if (!item.customFrom || !item.customTo) {
      return false;
    }
    if (currentFrom !== item.customFrom || currentTo !== item.customTo) {
      return false;
    }
  }
  return (
    sameStringSet(item.projects, currentFilter.projects) &&
    sameStringSet(item.sources, currentFilter.sources) &&
    sameStringSet(item.models, currentFilter.models) &&
    sameStringSet(item.providers, currentFilter.providers)
  );
}

export function findMatchingFilterPreset(
  list: readonly FilterPreset[],
  currentPreset: string,
  currentFilter: Filter,
): FilterPreset | null {
  return list.find((item) => matchesFilterPreset(item, currentPreset, currentFilter)) ?? null;
}

function formatDimensionPart(
  values: readonly string[],
  singleLabel: (value: string) => string,
  pluralUnit: string,
): string | null {
  if (values.length === 0) {
    return null;
  }
  if (values.length === 1) {
    return singleLabel(values[0] ?? "");
  }
  return t("{v0} 个{v1}", { v0: values.length, v1: pluralUnit });
}

export function describeFilterPreset(item: FilterPreset): string {
  const timePart =
    item.preset === "custom" && item.customFrom && item.customTo
      ? `${item.customFrom} ~ ${item.customTo}`
      : rangePresetLabel(item.preset);
  const dimensions = [
    formatDimensionPart(item.projects, projectLabel, t("项目")),
    formatDimensionPart(item.sources, sourceLabel, t("来源")),
    formatDimensionPart(item.models, (value) => value || t("（未标注）"), t("模型")),
    formatDimensionPart(item.providers, (value) => value || t("（未标注）"), t("接口")),
  ].filter((part): part is string => part !== null);

  if (dimensions.length === 0) {
    return t("{v0} · 全部维度", { v0: timePart });
  }
  return [timePart, ...dimensions].join(" · ");
}
