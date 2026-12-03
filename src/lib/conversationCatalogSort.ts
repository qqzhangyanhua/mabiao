import type { CatalogSortKey, SortDir } from "../types";

export function nextCatalogSort(
  currentKey: CatalogSortKey,
  currentDir: SortDir,
  column: CatalogSortKey,
  explicit: boolean,
): { sortBy: CatalogSortKey; sortDir: SortDir } {
  if (explicit && currentKey === column) {
    return { sortBy: column, sortDir: currentDir === "desc" ? "asc" : "desc" };
  }
  return { sortBy: column, sortDir: "desc" };
}

export function isDefaultCatalogSort(sortBy: CatalogSortKey, sortDir: SortDir): boolean {
  return sortBy === "ended_at" && sortDir === "desc";
}

/**
 * 还没点过表头时，结束时间降序沿用目录原排序。
 * 点过之后，结束时间降序也要传给后端，空的结束时间才会排在有效值后面。
 */
export function catalogSortFields(
  sortBy: CatalogSortKey,
  sortDir: SortDir,
  explicit: boolean,
): { sort_by: CatalogSortKey | null; sort_dir: SortDir | null } {
  if (!explicit && isDefaultCatalogSort(sortBy, sortDir)) {
    return { sort_by: null, sort_dir: null };
  }
  return { sort_by: sortBy, sort_dir: sortDir };
}
