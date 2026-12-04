import type { PriceEntry } from "../types";
import { matchObservedModel, presetToPriceEntry, type PricePreset } from "./pricePresets";
import { t } from "../i18n/index";

export type PriceImportResult = {
  additions: PriceEntry[];
  skipped: number;
  message: string;
};

export function mergePricePresets(
  current: PriceEntry[],
  chosen: PricePreset[],
  observedModels: string[],
): PriceImportResult {
  if (chosen.length === 0) {
    return { additions: [], skipped: 0, message: "" };
  }
  const existing = new Set(current.map((row) => `${row.model}::${row.provider ?? ""}`));
  const additions: PriceEntry[] = [];
  let skipped = 0;
  for (const preset of chosen) {
    const matched = matchObservedModel(preset, observedModels);
    const entry = presetToPriceEntry(preset, matched ?? undefined);
    const key = `${entry.model}::${entry.provider ?? ""}`;
    if (existing.has(key)) {
      skipped += 1;
      continue;
    }
    existing.add(key);
    additions.push(entry);
  }
  if (additions.length > 0) {
    return {
      additions,
      skipped,
      message:
        skipped > 0
          ? t("已添加 {v0} 条，跳过 {v1} 条已存在，别忘了点保存", { v0: additions.length, v1: skipped })
          : t("已添加 {v0} 条，别忘了点保存", { v0: additions.length }),
    };
  }
  return {
    additions: [],
    skipped,
    message: t("未添加新条目（{v0} 条已存在于当前单价表）", { v0: skipped }),
  };
}
