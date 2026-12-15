import type { PriceEntry, PriceTable, UnpricedGroupDto } from "../types";
import { rawModelName } from "./filterChips";
import { copyAdvancedRates, normalizeAliasRow } from "./priceAlias";

export type InlinePriceTarget = {
  model: string;
  provider?: string | null;
};

export type ResolvedInlinePriceDraft = {
  entry: PriceEntry;
  existingIndex: number | null;
};

function normalizedProvider(provider: string | null | undefined): string | null {
  if (provider == null) {
    return null;
  }
  const trimmed = provider.trim();
  return trimmed === "" ? null : trimmed;
}

function modelKey(model: string): string {
  return model.trim().toLowerCase();
}

function samePriceTarget(
  left: { model: string; provider: string | null },
  right: { model: string; provider: string | null },
): boolean {
  return (
    modelKey(left.model) === modelKey(right.model) &&
    normalizedProvider(left.provider) === normalizedProvider(right.provider)
  );
}

export function canInlinePriceModel(model: string): boolean {
  return rawModelName(model).trim() !== "";
}

export function normalizeInlineTarget(target: InlinePriceTarget): {
  model: string;
  provider: string | null;
} {
  return {
    model: rawModelName(target.model).trim(),
    provider: normalizedProvider(target.provider),
  };
}

export function resolveInlinePriceDraft(
  table: PriceTable,
  target: InlinePriceTarget,
): ResolvedInlinePriceDraft {
  const normalized = normalizeInlineTarget(target);
  const index = table.prices.findIndex((row) => samePriceTarget(row, normalized));
  if (index >= 0) {
    return {
      entry: { ...table.prices[index] },
      existingIndex: index,
    };
  }
  return {
    entry: {
      model: normalized.model,
      provider: normalized.provider,
      input: 0,
      output: 0,
      cache_read: 0,
      cache_creation: 0,
    },
    existingIndex: null,
  };
}

export function matchUnpricedCandidate(
  groups: readonly UnpricedGroupDto[],
  target: InlinePriceTarget,
): UnpricedGroupDto | null {
  const normalized = normalizeInlineTarget(target);
  if (!normalized.model) {
    return null;
  }
  const candidates = groups.filter(
    (group) =>
      group.reason === "pricable" &&
      group.candidate != null &&
      modelKey(group.model) === modelKey(normalized.model),
  );
  if (candidates.length === 0) {
    return null;
  }
  if (normalized.provider !== null) {
    const exact = candidates.find(
      (group) => normalizedProvider(group.provider) === normalized.provider,
    );
    if (exact) {
      return exact;
    }
  }
  return candidates[0] ?? null;
}

export function applyCandidateToDraft(
  draft: PriceEntry,
  candidate: PriceEntry,
  mode: "alias" | "manual",
): PriceEntry {
  if (mode === "alias") {
    return normalizeAliasRow({
      model: draft.model,
      provider: draft.provider,
      input: 0,
      output: 0,
      cache_read: 0,
      cache_creation: 0,
      alias_of: candidate.model,
    });
  }
  return {
    model: draft.model,
    provider: draft.provider,
    input: candidate.input,
    output: candidate.output,
    cache_read: candidate.cache_read,
    cache_creation: candidate.cache_creation,
    ...copyAdvancedRates(candidate),
  };
}

export function upsertInlinePrice(
  table: PriceTable,
  draft: PriceEntry,
  existingIndex: number | null,
): PriceTable {
  const normalized = normalizeAliasRow({
    ...draft,
    model: draft.model.trim(),
    provider: normalizedProvider(draft.provider),
  });
  if (existingIndex != null && existingIndex >= 0 && existingIndex < table.prices.length) {
    return {
      prices: table.prices.map((row, index) => (index === existingIndex ? normalized : row)),
    };
  }
  const matchIndex = table.prices.findIndex((row) => samePriceTarget(row, normalized));
  if (matchIndex >= 0) {
    return {
      prices: table.prices.map((row, index) => (index === matchIndex ? normalized : row)),
    };
  }
  return { prices: [...table.prices, normalized] };
}

export function removeInlinePrice(table: PriceTable, existingIndex: number): PriceTable {
  if (existingIndex < 0 || existingIndex >= table.prices.length) {
    return table;
  }
  return {
    prices: table.prices.filter((_, index) => index !== existingIndex),
  };
}
