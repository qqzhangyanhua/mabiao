import { copyAdvancedRates } from "./priceAlias";
import type { PriceEntry } from "../types";

export function priceRowKey(model: string, provider: string | null): string {
  return `${model}\u001f${provider ?? ""}`;
}

function groupProvider(provider: string): string | null {
  return provider.trim() === "" ? null : provider;
}

function replaceRow(current: PriceEntry[], nextEntry: PriceEntry): PriceEntry[] {
  const key = priceRowKey(nextEntry.model, nextEntry.provider);
  const index = current.findIndex((row) => priceRowKey(row.model, row.provider) === key);
  if (index >= 0) {
    return current.map((row, i) => (i === index ? nextEntry : row));
  }
  return [...current, nextEntry];
}

/** 把诊断候选预填成手工单价草稿。不写 origin、别名、档位和输入窗口。 */
export function prefillCandidatePrice(
  current: PriceEntry[],
  group: { model: string; provider: string },
  candidate: PriceEntry,
): PriceEntry[] {
  const nextEntry: PriceEntry = {
    model: group.model,
    provider: groupProvider(group.provider),
    input: candidate.input,
    output: candidate.output,
    cache_read: candidate.cache_read,
    cache_creation: candidate.cache_creation,
    ...copyAdvancedRates(candidate),
  };
  return replaceRow(current, nextEntry);
}

/** 把诊断候选预填成别名草稿。整行替换，不带走目标上的数字。 */
export function prefillAliasPrice(
  current: PriceEntry[],
  group: { model: string; provider: string },
  candidate: PriceEntry,
): PriceEntry[] {
  const nextEntry: PriceEntry = {
    model: group.model,
    provider: groupProvider(group.provider),
    input: 0,
    output: 0,
    cache_read: 0,
    cache_creation: 0,
    alias_of: candidate.model,
  };
  return replaceRow(current, nextEntry);
}
