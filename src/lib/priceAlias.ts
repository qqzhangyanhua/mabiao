import type { PriceEntry, PriceTable } from "../types";

export const MAX_ALIAS_HOPS = 8;

const ADVANCED_KEYS = [
  "cache_creation_1h",
  "input_above_200k",
  "output_above_200k",
  "cache_read_above_200k",
  "cache_creation_above_200k",
  "cache_creation_1h_above_200k",
] as const;

export type AliasProblem = "empty" | "missing" | "cycle" | "too_long";

export type AliasInspection = {
  problem: AliasProblem | null;
  rates: PriceEntry | null;
};

export function hasAdvancedRates(entry: PriceEntry): boolean {
  return ADVANCED_KEYS.some((key) => (entry[key] ?? 0) > 0);
}

export function copyAdvancedRates(source: PriceEntry): Partial<PriceEntry> {
  const copied: Partial<PriceEntry> = {};
  for (const key of ADVANCED_KEYS) {
    const value = source[key];
    if (typeof value === "number" && value > 0) {
      copied[key] = value;
    }
  }
  return copied;
}

/** 别名行只留映射。手工行去掉 alias_of，数字原样保留。 */
export function normalizeAliasRow(row: PriceEntry): PriceEntry {
  if (row.alias_of == null) {
    if (!Object.prototype.hasOwnProperty.call(row, "alias_of")) {
      return row;
    }
    const next = { ...row };
    delete next.alias_of;
    return next;
  }
  const next: PriceEntry = {
    model: row.model,
    provider: row.provider,
    input: 0,
    output: 0,
    cache_read: 0,
    cache_creation: 0,
    alias_of: row.alias_of.trim(),
  };
  if (row.origin) {
    next.origin = row.origin;
  }
  return next;
}

export function normalizeAliasPrices(table: PriceTable): PriceTable {
  return { prices: table.prices.map(normalizeAliasRow) };
}

/**
 * 与计价查找同一套规则：用户 provider 为空的行优先于目录里的快照。
 * 目录还没加载时，不把「还没看到的目标」报成缺失；用户行之间的环可以马上报。
 */
export function inspectAlias(
  row: PriceEntry,
  userRows: PriceEntry[],
  catalog: PriceEntry[] | null,
): AliasInspection {
  if (row.alias_of == null) {
    return { problem: null, rates: null };
  }
  const first = row.alias_of.trim();
  if (first === "") {
    return { problem: "empty", rates: null };
  }
  const visited = new Set<string>([modelKey(row.model)]);
  let next = first;
  for (let hop = 0; hop < MAX_ALIAS_HOPS; hop += 1) {
    const key = modelKey(next);
    if (key === "") {
      return { problem: "empty", rates: null };
    }
    if (visited.has(key)) {
      return { problem: "cycle", rates: null };
    }
    visited.add(key);
    const found = findProviderNone(next, userRows, catalog);
    if (found === "pending") {
      return { problem: null, rates: null };
    }
    if (found == null) {
      return { problem: "missing", rates: null };
    }
    if (found.alias_of == null) {
      return { problem: null, rates: found };
    }
    next = found.alias_of;
  }
  return { problem: "too_long", rates: null };
}

function findProviderNone(
  name: string,
  userRows: PriceEntry[],
  catalog: PriceEntry[] | null,
): PriceEntry | "pending" | null {
  const user = pickProviderNone(userRows, name);
  if (user) {
    return user;
  }
  if (catalog == null) {
    return "pending";
  }
  return pickProviderNone(catalog, name);
}

function pickProviderNone(rows: PriceEntry[], name: string): PriceEntry | null {
  const want = modelKey(name);
  let snapshot: PriceEntry | null = null;
  for (const entry of rows) {
    if (entry.provider != null || modelKey(entry.model) !== want) {
      continue;
    }
    if (entry.origin == null || entry.origin === "user") {
      return entry;
    }
    if (snapshot == null) {
      snapshot = entry;
    }
  }
  return snapshot;
}

function modelKey(name: string): string {
  return name.trim().toLowerCase();
}

export function concreteModelNames(
  userRows: PriceEntry[],
  catalog: PriceEntry[] | null,
): string[] {
  const names = new Set<string>();
  for (const entry of userRows) {
    if (entry.provider == null && entry.alias_of == null && entry.model.trim() !== "") {
      names.add(entry.model.trim());
    }
  }
  for (const entry of catalog ?? []) {
    if (entry.provider == null && entry.alias_of == null && entry.model.trim() !== "") {
      names.add(entry.model.trim());
    }
  }
  return [...names].sort((left, right) => left.localeCompare(right));
}
