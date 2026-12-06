import { resolveBrowserStorage } from "./browserStorage";

/** 桌面 Token 展示口径。缺省含缓存，与入账、费用和报告保持一致。 */
export type TokenDisplayBasis = "with_cache" | "without_cache";

export const TOKEN_DISPLAY_BASIS_STORAGE_KEY = "mabiao:token-display-basis";

export function parseTokenDisplayBasis(raw: string | null | undefined): TokenDisplayBasis {
  return raw === "without_cache" ? "without_cache" : "with_cache";
}

export function loadTokenDisplayBasis(storage?: Storage | null): TokenDisplayBasis {
  const resolved = resolveBrowserStorage(storage);
  if (!resolved) {
    return "with_cache";
  }
  try {
    return parseTokenDisplayBasis(resolved.getItem(TOKEN_DISPLAY_BASIS_STORAGE_KEY));
  } catch {
    return "with_cache";
  }
}

export function saveTokenDisplayBasis(basis: TokenDisplayBasis, storage?: Storage | null): void {
  const resolved = resolveBrowserStorage(storage);
  if (!resolved) {
    return;
  }
  try {
    resolved.setItem(TOKEN_DISPLAY_BASIS_STORAGE_KEY, basis);
  } catch {
    // localStorage 不可用时只保留本次内存选择
  }
}

type TokenAmount = {
  total_tokens: number;
  non_cache_tokens?: number | null;
  cache_read_tokens?: number | null;
  cache_creation_tokens?: number | null;
};

/**
 * 不含缓存时优先用服务端按分组钳制后的值。
 * 缺字段时用 max(0, total - cache_read - cache_creation)，不减推理。
 */
export function displayedTokens(row: TokenAmount, basis: TokenDisplayBasis): number {
  if (basis === "with_cache") {
    return row.total_tokens;
  }
  if (row.non_cache_tokens != null) {
    return row.non_cache_tokens;
  }
  if (row.cache_read_tokens != null || row.cache_creation_tokens != null) {
    const total = Math.max(0, row.total_tokens);
    const cache = Math.max(0, row.cache_read_tokens ?? 0) + Math.max(0, row.cache_creation_tokens ?? 0);
    return total > cache ? total - cache : 0;
  }
  return row.total_tokens;
}

type ShareAmount = {
  share: number;
  non_cache_share?: number | null;
};

export function displayedShare(row: ShareAmount, basis: TokenDisplayBasis): number {
  if (basis === "without_cache" && row.non_cache_share != null) {
    return row.non_cache_share;
  }
  return row.share;
}

/** 不含缓存的平均会话用分组钳制后的 Token，不用含缓存总量。 */
export function displayedAverageSession(
  sessionCount: number,
  averageSessionTokens: number | null,
  nonCacheTokens: number | null | undefined,
  basis: TokenDisplayBasis,
): number | null {
  if (basis !== "without_cache" || nonCacheTokens == null) {
    return averageSessionTokens;
  }
  if (sessionCount <= 0) {
    return null;
  }
  return nonCacheTokens / sessionCount;
}
