import type { ReportCardId } from "../types";
import type { WrappedViewModel } from "./wrappedCopy";

/** 「精简分享」预设保留的高信噪比板块（去除明细表格与长文本故事）。 */
export const COMPACT_LONG_SECTIONS: ReadonlySet<ReportCardId> = new Set<ReportCardId>([
  "cover",
  "persona",
  "overview",
  "rhythm",
  "annual_moments",
  "circadian",
  "late_night",
  "vocabulary",
]);

/** 计算「精简分享」预设需要隐藏的板块列表；若全部已在核心集内，则额外收起生物钟以提供更短版本。 */
export function compactLongExcluded(enabledCards: readonly ReportCardId[]): ReportCardId[] {
  const optional = enabledCards.filter((id) => id !== "cover");
  const outside = optional.filter((id) => !COMPACT_LONG_SECTIONS.has(id));
  if (outside.length > 0) {
    return outside;
  }
  return optional.includes("circadian") ? ["circadian"] : [];
}

export function isSameCardExclusion(
  available: readonly ReportCardId[],
  currentExcluded: readonly ReportCardId[],
  targetExcluded: readonly ReportCardId[],
): boolean {
  const availSet = new Set<ReportCardId>(available.filter((id) => id !== "cover"));
  const cur = new Set(currentExcluded.filter((id) => availSet.has(id)));
  const tgt = new Set(targetExcluded.filter((id) => availSet.has(id)));
  if (cur.size !== tgt.size) {
    return false;
  }
  for (const id of cur) {
    if (!tgt.has(id)) {
      return false;
    }
  }
  return true;
}

/** 按排除列表过滤长图视图模型（封面 `cover` 始终保留），DOM 预览与矢量 SVG 导出共用。 */
export function filterLongPosterViewModel(
  data: WrappedViewModel,
  excluded: readonly ReportCardId[],
): WrappedViewModel {
  if (excluded.length === 0) {
    return data;
  }
  const excludedSet = new Set(excluded);
  excludedSet.delete("cover");
  if (excludedSet.size === 0) {
    return data;
  }
  return {
    ...data,
    enabledCards: data.enabledCards.filter((id) => id === "cover" || !excludedSet.has(id)),
  };
}
