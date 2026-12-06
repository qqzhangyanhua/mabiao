import { describe, expect, it } from "vitest";
import {
  displayedAverageSession,
  displayedShare,
  displayedTokens,
  loadTokenDisplayBasis,
  parseTokenDisplayBasis,
  saveTokenDisplayBasis,
  TOKEN_DISPLAY_BASIS_STORAGE_KEY,
} from "./tokenDisplayBasis";

function memoryStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear: () => data.clear(),
    getItem: (key) => data.get(key) ?? null,
    key: (index) => [...data.keys()][index] ?? null,
    removeItem: (key) => {
      data.delete(key);
    },
    setItem: (key, value) => {
      data.set(key, value);
    },
  };
}

describe("token display basis", () => {
  it("defaults to with cache and persists the selection", () => {
    expect(parseTokenDisplayBasis(null)).toBe("with_cache");
    expect(parseTokenDisplayBasis("other")).toBe("with_cache");
    expect(parseTokenDisplayBasis("without_cache")).toBe("without_cache");
    const storage = memoryStorage();
    expect(loadTokenDisplayBasis(storage)).toBe("with_cache");
    saveTokenDisplayBasis("without_cache", storage);
    expect(storage.getItem(TOKEN_DISPLAY_BASIS_STORAGE_KEY)).toBe("without_cache");
    expect(loadTokenDisplayBasis(storage)).toBe("without_cache");
    expect(loadTokenDisplayBasis(null)).toBe("with_cache");
  });

  it("subtracts only cache, keeps zero, and leaves reasoning inside output", () => {
    expect(
      displayedTokens(
        { total_tokens: 200, cache_read_tokens: 0, cache_creation_tokens: 0 },
        "without_cache",
      ),
    ).toBe(200);
    expect(
      displayedTokens(
        { total_tokens: 10, cache_read_tokens: 40, cache_creation_tokens: 5 },
        "without_cache",
      ),
    ).toBe(0);
    expect(displayedTokens({ total_tokens: 10, non_cache_tokens: 0 }, "without_cache")).toBe(0);
    expect(
      displayedTokens({ total_tokens: 10, cache_read_tokens: -4 }, "without_cache"),
    ).toBe(10);
    expect(displayedTokens({ total_tokens: 1000, non_cache_tokens: 100 }, "with_cache")).toBe(1000);
    expect(displayedTokens({ total_tokens: 1000 }, "without_cache")).toBe(1000);
  });

  it("uses the server non-cache share and average when present", () => {
    expect(displayedShare({ share: 0.5, non_cache_share: 0 }, "without_cache")).toBe(0);
    expect(displayedShare({ share: 0.5 }, "without_cache")).toBe(0.5);
    expect(displayedShare({ share: 0.5, non_cache_share: 2 / 3 }, "with_cache")).toBe(0.5);
    expect(displayedAverageSession(2, 500, 100, "without_cache")).toBe(50);
    expect(displayedAverageSession(2, 500, 100, "with_cache")).toBe(500);
    expect(displayedAverageSession(0, null, 100, "without_cache")).toBeNull();
  });
});
