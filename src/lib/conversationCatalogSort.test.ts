import { describe, expect, it } from "vitest";
import { catalogSortFields, isDefaultCatalogSort, nextCatalogSort } from "./conversationCatalogSort";

describe("nextCatalogSort", () => {
  it("starts a new column at descending and flips the active column", () => {
    expect(nextCatalogSort("ended_at", "desc", "cost", false)).toEqual({
      sortBy: "cost",
      sortDir: "desc",
    });
    expect(nextCatalogSort("ended_at", "desc", "ended_at", false)).toEqual({
      sortBy: "ended_at",
      sortDir: "desc",
    });
    expect(nextCatalogSort("cost", "desc", "cost", true)).toEqual({
      sortBy: "cost",
      sortDir: "asc",
    });
    expect(nextCatalogSort("cost", "asc", "cost", true)).toEqual({
      sortBy: "cost",
      sortDir: "desc",
    });
  });

  it("treats ended-at descending as the default catalog order", () => {
    expect(isDefaultCatalogSort("ended_at", "desc")).toBe(true);
    expect(isDefaultCatalogSort("ended_at", "asc")).toBe(false);
    expect(isDefaultCatalogSort("tokens", "desc")).toBe(false);
  });

  it("omits sort fields only before the user picks a column", () => {
    expect(catalogSortFields("ended_at", "desc", false)).toEqual({ sort_by: null, sort_dir: null });
    expect(catalogSortFields("ended_at", "desc", true)).toEqual({
      sort_by: "ended_at",
      sort_dir: "desc",
    });
    expect(catalogSortFields("tokens", "asc", true)).toEqual({ sort_by: "tokens", sort_dir: "asc" });
  });
});
