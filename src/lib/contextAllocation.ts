import { t } from "../i18n/index";
import type { ConversationContextItem, ConversationContextManifest } from "../types";
import {
  charsToTokens,
  contextHasInjectedSnapshot,
  contextItemKey,
  contextLacksInjectionSnapshot,
  contextMetricsFromCache,
  isDisconnectedMcp,
} from "./conversationContext";

export const CONTEXT_GRID_CELL_COUNT = 400;

export type ContextAllocationCategory =
  | "instruction"
  | "rule"
  | "skill"
  | "mcp_server"
  | "other"
  | "unrecognized";

const CATEGORY_ORDER: readonly ContextAllocationCategory[] = [
  "instruction",
  "rule",
  "skill",
  "mcp_server",
  "other",
  "unrecognized",
];

const CATEGORY_LABELS: Record<ContextAllocationCategory, string> = {
  instruction: "指令",
  rule: "规则",
  skill: "Skill",
  mcp_server: "MCP",
  other: "其他",
  unrecognized: "未识别",
};

export type ContextAllocationItem = {
  itemKey: string;
  item: ConversationContextItem;
  category: ContextAllocationCategory;
  charCount: number;
  estimatedTokens: number;
  share: number;
  cellCount: number;
  categoryOrdinal: number;
  isNoise: boolean;
};

export type ContextAllocationCategorySummary = {
  category: ContextAllocationCategory;
  itemCount: number;
  charCount: number;
  estimatedTokens: number;
  share: number;
  cellCount: number;
};

export type ContextGridCell = {
  index: number;
  itemKey: string;
  category: ContextAllocationCategory;
  categoryOrdinal: number;
  isNoise: boolean;
};

export type ContextTreemapRect = {
  itemKey: string;
  category: ContextAllocationCategory;
  categoryOrdinal: number;
  isNoise: boolean;
  left: number;
  top: number;
  width: number;
  height: number;
  share: number;
  charCount: number;
  estimatedTokens: number;
  label: string;
};

export type ContextAllocation = {
  items: ContextAllocationItem[];
  categories: ContextAllocationCategorySummary[];
  cells: ContextGridCell[];
  totalChars: number;
  totalEstimatedTokens: number;
  fromCache: boolean;
  volumeIsEstimate: boolean;
};

export function contextAllocationCategoryLabel(category: ContextAllocationCategory): string {
  return t(CATEGORY_LABELS[category]);
}

function classifyItem(item: ConversationContextItem): ContextAllocationCategory {
  if (item.id === "unrecognized") {
    return "unrecognized";
  }
  if (item.kind === "instruction") {
    return "instruction";
  }
  if (item.kind === "rule") {
    return "rule";
  }
  if (item.kind === "skill") {
    return "skill";
  }
  if (item.kind === "mcp_server") {
    return "mcp_server";
  }
  return "other";
}

function categoryRank(category: ContextAllocationCategory): number {
  return CATEGORY_ORDER.indexOf(category);
}

/**
 * 严格遵守 ADR 0022 证据分层红线：
 * 仅在具备真实 `injected` 快照（现场或缓存度量）且存在可量化正向字符体积的 `injected` 条目时生成分配模型；
 * 绝不把 `on_disk_possible` / `observed` 或未连上的 MCP 渲染为已注入占用。
 */
export function buildContextAllocation(
  manifest: ConversationContextManifest,
): ContextAllocation | null {
  if (!contextHasInjectedSnapshot(manifest) || contextLacksInjectionSnapshot(manifest)) {
    return null;
  }

  const merged = new Map<
    string,
    {
      itemKey: string;
      item: ConversationContextItem;
      category: ContextAllocationCategory;
      charCount: number;
      isNoise: boolean;
    }
  >();

  for (const item of manifest.items) {
    if (item.layer !== "injected" || isDisconnectedMcp(item)) {
      continue;
    }
    const charCount = item.char_count;
    if (typeof charCount !== "number" || !Number.isFinite(charCount) || charCount <= 0) {
      continue;
    }
    const itemKey = contextItemKey(item.layer, item.kind, item.id);
    const existing = merged.get(itemKey);
    if (existing) {
      existing.charCount += charCount;
      existing.isNoise = existing.isNoise || item.is_noise === true;
    } else {
      merged.set(itemKey, {
        itemKey,
        item,
        category: classifyItem(item),
        charCount,
        isNoise: item.is_noise === true,
      });
    }
  }

  const rawItems = [...merged.values()];
  if (rawItems.length === 0) {
    return null;
  }

  rawItems.sort((left, right) => {
    const rankDiff = categoryRank(left.category) - categoryRank(right.category);
    if (rankDiff !== 0) {
      return rankDiff;
    }
    if (right.charCount !== left.charCount) {
      return right.charCount - left.charCount;
    }
    return left.itemKey.localeCompare(right.itemKey);
  });

  const totalChars = rawItems.reduce((sum, entry) => sum + entry.charCount, 0);
  if (totalChars <= 0) {
    return null;
  }

  const cellCounts = apportionCells(
    rawItems.map((entry) => entry.charCount),
    totalChars,
    CONTEXT_GRID_CELL_COUNT,
  );

  const ordinalByCategory = new Map<ContextAllocationCategory, number>();
  const items: ContextAllocationItem[] = rawItems.map((entry, index) => {
    const ordinal = ordinalByCategory.get(entry.category) ?? 0;
    ordinalByCategory.set(entry.category, ordinal + 1);
    return {
      itemKey: entry.itemKey,
      item: entry.item,
      category: entry.category,
      charCount: entry.charCount,
      estimatedTokens: charsToTokens(entry.charCount),
      share: entry.charCount / totalChars,
      cellCount: cellCounts[index] ?? 0,
      categoryOrdinal: ordinal,
      isNoise: entry.isNoise,
    };
  });

  const categoryBuckets = new Map<
    ContextAllocationCategory,
    { itemCount: number; charCount: number; cellCount: number }
  >();
  for (const item of items) {
    const bucket = categoryBuckets.get(item.category) ?? {
      itemCount: 0,
      charCount: 0,
      cellCount: 0,
    };
    bucket.itemCount += 1;
    bucket.charCount += item.charCount;
    bucket.cellCount += item.cellCount;
    categoryBuckets.set(item.category, bucket);
  }

  const categories: ContextAllocationCategorySummary[] = CATEGORY_ORDER.flatMap((category) => {
    const bucket = categoryBuckets.get(category);
    if (!bucket) {
      return [];
    }
    return [
      {
        category,
        itemCount: bucket.itemCount,
        charCount: bucket.charCount,
        estimatedTokens: charsToTokens(bucket.charCount),
        share: bucket.charCount / totalChars,
        cellCount: bucket.cellCount,
      },
    ];
  });

  const cells: ContextGridCell[] = [];
  for (const item of items) {
    for (let step = 0; step < item.cellCount; step += 1) {
      cells.push({
        index: cells.length,
        itemKey: item.itemKey,
        category: item.category,
        categoryOrdinal: item.categoryOrdinal,
        isNoise: item.isNoise,
      });
    }
  }

  return {
    items,
    categories,
    cells,
    totalChars,
    totalEstimatedTokens: charsToTokens(totalChars),
    fromCache: contextMetricsFromCache(manifest),
    volumeIsEstimate: manifest.volume_is_estimate === true,
  };
}

/** Hamilton 最大余数法分配 400 格；条目数 ≤ 400 时保证每个非零条目至少分得 1 格以便交互定位。 */
function apportionCells(weights: number[], totalWeight: number, totalCells: number): number[] {
  const exact = weights.map((weight) => (weight / totalWeight) * totalCells);
  const counts = exact.map((value) => Math.floor(value));
  const remainder = totalCells - counts.reduce((sum, count) => sum + count, 0);

  const byFraction = weights
    .map((weight, index) => ({
      index,
      fraction: (exact[index] ?? 0) - (counts[index] ?? 0),
      weight,
    }))
    .sort((left, right) => {
      if (right.fraction !== left.fraction) {
        return right.fraction - left.fraction;
      }
      if (right.weight !== left.weight) {
        return right.weight - left.weight;
      }
      return left.index - right.index;
    });

  for (let i = 0; i < remainder && i < byFraction.length; i += 1) {
    const target = byFraction[i];
    if (target) {
      counts[target.index] = (counts[target.index] ?? 0) + 1;
    }
  }

  if (weights.length <= totalCells) {
    for (let index = 0; index < counts.length; index += 1) {
      if ((counts[index] ?? 0) > 0) {
        continue;
      }
      let donor = -1;
      let bestSurplus = -Infinity;
      for (let candidate = 0; candidate < counts.length; candidate += 1) {
        const current = counts[candidate] ?? 0;
        if (current <= 1) {
          continue;
        }
        const surplus = current - (exact[candidate] ?? 0);
        if (
          donor === -1 ||
          surplus > bestSurplus ||
          (surplus === bestSurplus && current > (counts[donor] ?? 0))
        ) {
          donor = candidate;
          bestSurplus = surplus;
        }
      }
      if (donor !== -1) {
        counts[donor] = (counts[donor] ?? 0) - 1;
        counts[index] = 1;
      }
    }
  }

  return counts;
}

type Rect = { x: number; y: number; w: number; h: number };
type WeightedNode<T> = { value: number; payload: T };

/** 两级 Squarified 面积树图：先按分段类别聚类，再在类别矩形内按条目体积布局。 */
export function layoutContextTreemap(
  allocation: ContextAllocation,
  aspectRatio = 2.4,
): ContextTreemapRect[] {
  if (allocation.items.length === 0 || allocation.totalChars <= 0) {
    return [];
  }
  const safeAspect = Number.isFinite(aspectRatio) && aspectRatio > 0 ? aspectRatio : 2.4;
  const boxW = 100;
  const boxH = 100 / safeAspect;

  const grouped = new Map<ContextAllocationCategory, ContextAllocationItem[]>();
  for (const item of allocation.items) {
    const list = grouped.get(item.category);
    if (list) {
      list.push(item);
    } else {
      grouped.set(item.category, [item]);
    }
  }

  const categoryNodes: WeightedNode<ContextAllocationCategory>[] = allocation.categories
    .map((summary) => ({ value: summary.charCount, payload: summary.category }))
    .sort((left, right) => right.value - left.value);

  const categoryRects = squarify(categoryNodes, { x: 0, y: 0, w: boxW, h: boxH });
  const result: ContextTreemapRect[] = [];

  for (const catBox of categoryRects) {
    const items = (grouped.get(catBox.payload) ?? [])
      .map((item) => ({ value: item.charCount, payload: item }))
      .sort((left, right) => right.value - left.value);
    const itemRects = squarify(items, catBox.rect);
    for (const tile of itemRects) {
      const entry = tile.payload;
      result.push({
        itemKey: entry.itemKey,
        category: entry.category,
        categoryOrdinal: entry.categoryOrdinal,
        isNoise: entry.isNoise,
        left: (tile.rect.x / boxW) * 100,
        top: (tile.rect.y / boxH) * 100,
        width: (tile.rect.w / boxW) * 100,
        height: (tile.rect.h / boxH) * 100,
        share: entry.share,
        charCount: entry.charCount,
        estimatedTokens: entry.estimatedTokens,
        label: entry.item.label,
      });
    }
  }

  return result;
}

function squarify<T>(
  nodes: WeightedNode<T>[],
  bounds: Rect,
): Array<{ payload: T; rect: Rect }> {
  const positive = nodes.filter((node) => node.value > 0);
  if (positive.length === 0 || bounds.w <= 0 || bounds.h <= 0) {
    return [];
  }
  const totalValue = positive.reduce((sum, node) => sum + node.value, 0);
  const totalArea = bounds.w * bounds.h;
  const scaled = positive.map((node) => ({
    payload: node.payload,
    area: (node.value / totalValue) * totalArea,
  }));

  const placed: Array<{ payload: T; rect: Rect }> = [];
  let remaining: Rect = { ...bounds };
  let cursor = 0;

  while (cursor < scaled.length) {
    const shortSide = Math.min(remaining.w, remaining.h);
    const first = scaled[cursor];
    if (!first) {
      break;
    }
    const row = [first];
    cursor += 1;
    let rowSum = first.area;
    let rowMin = first.area;
    let rowMax = first.area;

    while (cursor < scaled.length) {
      const next = scaled[cursor];
      if (!next) {
        break;
      }
      const nextSum = rowSum + next.area;
      const nextMin = Math.min(rowMin, next.area);
      const nextMax = Math.max(rowMax, next.area);
      if (worstAspect(nextSum, nextMin, nextMax, shortSide) <= worstAspect(rowSum, rowMin, rowMax, shortSide)) {
        row.push(next);
        rowSum = nextSum;
        rowMin = nextMin;
        rowMax = nextMax;
        cursor += 1;
      } else {
        break;
      }
    }

    const isLast = cursor >= scaled.length;
    remaining = placeRow(row, rowSum, remaining, isLast, placed);
  }

  return placed;
}

function worstAspect(sum: number, min: number, max: number, shortSide: number): number {
  if (sum <= 0 || min <= 0 || shortSide <= 0) {
    return Infinity;
  }
  const sideSq = shortSide * shortSide;
  const sumSq = sum * sum;
  return Math.max((sideSq * max) / sumSq, sumSq / (sideSq * min));
}

function placeRow<T>(
  row: Array<{ payload: T; area: number }>,
  rowSum: number,
  bounds: Rect,
  isLast: boolean,
  out: Array<{ payload: T; rect: Rect }>,
): Rect {
  if (bounds.w >= bounds.h) {
    const stripW = isLast ? bounds.w : Math.min(bounds.w, bounds.h > 0 ? rowSum / bounds.h : 0);
    let y = bounds.y;
    for (let index = 0; index < row.length; index += 1) {
      const item = row[index];
      const lastInRow = index === row.length - 1;
      const h = lastInRow
        ? Math.max(0, bounds.y + bounds.h - y)
        : stripW > 0
          ? item.area / stripW
          : 0;
      out.push({ payload: item.payload, rect: { x: bounds.x, y, w: stripW, h } });
      y += h;
    }
    return {
      x: bounds.x + stripW,
      y: bounds.y,
      w: Math.max(0, bounds.w - stripW),
      h: bounds.h,
    };
  }

  const stripH = isLast ? bounds.h : Math.min(bounds.h, bounds.w > 0 ? rowSum / bounds.w : 0);
  let x = bounds.x;
  for (let index = 0; index < row.length; index += 1) {
    const item = row[index];
    const lastInRow = index === row.length - 1;
    const w = lastInRow
      ? Math.max(0, bounds.x + bounds.w - x)
      : stripH > 0
        ? item.area / stripH
        : 0;
    out.push({ payload: item.payload, rect: { x, y: bounds.y, w, h: stripH } });
    x += w;
  }
  return {
    x: bounds.x,
    y: bounds.y + stripH,
    w: bounds.w,
    h: Math.max(0, bounds.h - stripH),
  };
}
